//! Explicit local operator command. No credentials enter the coordinator or its model context.
mod client;
mod investments;
mod sync;

use anyhow::{bail, ensure, Context, Result};
use chrono::NaiveDate;
use client::Client;
use serde_json::json;
use sqlx::SqlitePool;
use sync::Connection;

#[cfg(target_os = "macos")]
use security_framework::passwords as vault;

#[cfg(not(target_os = "macos"))]
mod vault {
    pub fn get_generic_password(_: &str, _: &str) -> anyhow::Result<Vec<u8>> {
        anyhow::bail!("Plaid requires macOS Keychain")
    }
    pub fn set_generic_password(_: &str, _: &str, _: &[u8]) -> anyhow::Result<()> {
        anyhow::bail!("Plaid requires macOS Keychain")
    }
    pub fn delete_generic_password(_: &str, _: &str) -> anyhow::Result<()> {
        anyhow::bail!("Plaid requires macOS Keychain")
    }
}

fn read_key(service: &str, key: &str) -> Result<String> {
    let bytes = vault::get_generic_password(service, key)
        .context("Check Plaid login Keychain entries and access permissions")?;
    String::from_utf8(bytes)
        .ok()
        .filter(|s| !s.trim().is_empty())
        .context("Invalid Keychain entry")
}

const USAGE: &str = "plaid sandbox|production link ALIAS OWNER [YYYY-MM-DD] [--investments] | enable-investments ALIAS | disable-investments ALIAS | holdings | accounts | pair PLAID_ACCOUNT CSV_ACCOUNT | sync [ALIAS] | repair ALIAS | unlink ALIAS";

#[tokio::main]
async fn main() -> Result<()> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    let [environment, action, rest @ ..] = args.as_slice() else {
        bail!(USAGE)
    };
    ensure!(
        matches!(environment.as_str(), "sandbox" | "production"),
        USAGE
    );
    if action == "link" && rest.iter().any(|arg| arg == "--investment") {
        bail!("Use --investments (plural) to request investment access");
    }
    let investments = action == "link" && rest.last().is_some_and(|s| s == "--investments");
    let rest = if investments {
        &rest[..rest.len() - 1]
    } else {
        rest
    };
    match (action.as_str(), rest.len()) {
        ("link", 2..=3)
        | ("accounts" | "holdings", 0)
        | ("pair", 2)
        | ("sync", 0..=1)
        | ("repair" | "unlink" | "enable-investments" | "disable-investments", 1) => (),
        _ => bail!(USAGE),
    }
    let config = chotu_common::family::load_config(
        std::env::var("CHOTU_CONFIG_PATH").unwrap_or_else(|_| "config.yaml".into()),
    )
    .map_err(|_| anyhow::anyhow!("Check Chotu configuration"))?;
    let db = if environment == "sandbox" {
        chotu_common::init_db(".plaid-sandbox.sqlite").await?
    } else {
        // Only the coordinator runs migrations and household-wide backfills.
        let path = std::env::var("DATABASE_PATH").unwrap_or_else(|_| "chotu.db".into());
        let options = sqlx::sqlite::SqliteConnectOptions::new()
            .filename(path)
            .create_if_missing(false)
            .busy_timeout(std::time::Duration::from_secs(30));
        let db = SqlitePool::connect_with(options)
            .await
            .context("Open existing Chotu database")?;
        sqlx::query("SELECT investments FROM plaid_connections LIMIT 0")
            .execute(&db)
            .await
            .context("Start the updated coordinator once to apply migrations")?;
        db
    };
    if action == "holdings" {
        return investments::list(&db).await;
    }
    if action == "disable-investments" {
        let result = sqlx::query(
            "UPDATE plaid_connections SET investments=0 WHERE alias=? AND environment=?",
        )
        .bind(&rest[0])
        .bind(environment)
        .execute(&db)
        .await?;
        ensure!(result.rows_affected() == 1, "Unknown connection");
        println!("Investment sync disabled locally. Existing records remain.");
        return Ok(());
    }
    if action == "accounts" {
        let rows: Vec<(String, String, Option<String>, Option<String>)> = sqlx::query_as(
            "SELECT a.id,a.name,a.owner,m.csv_account FROM finance_accounts a
             LEFT JOIN plaid_account_links m ON m.plaid_account=a.id ORDER BY a.name",
        )
        .fetch_all(&db)
        .await?;
        for (id, name, owner, csv) in rows {
            println!("{id:?}  {name:?}  owner={owner:?}  paired_csv={csv:?}");
        }
        return Ok(());
    }
    if action == "pair" {
        let count = janitor::reconcile::pair(&db, &rest[0], &rest[1]).await?;
        println!("Reconciled {count} statement transactions.");
        return Ok(());
    }
    let service = format!("chotu.plaid.{environment}");
    let api = Client::new(
        environment,
        read_key(&service, "client_id")?,
        read_key(&service, "secret")?,
    )?;
    if action == "link" {
        let (alias, owner) = (&rest[0], &rest[1]);
        let since = rest.get(2).map(String::as_str).unwrap_or("2019-01-01");
        ensure!(
            alias.len() <= 40
                && !alias.is_empty()
                && alias
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b == b'-' || b.is_ascii_digit()),
            "Use a short lowercase alphanumeric alias with optional hyphens"
        );
        ensure!(
            owner == "joint" || config.family.members.iter().any(|m| m.id == *owner),
            "Unknown owner"
        );
        let since = since.parse::<NaiveDate>().context("Expected YYYY-MM-DD")?;
        ensure!(
            sqlx::query("SELECT 1 FROM plaid_connections WHERE alias=?")
                .bind(alias)
                .fetch_optional(&db)
                .await?
                .is_none(),
            "Already linked. Use repair to avoid consuming a new Item"
        );
        let id = uuid::Uuid::new_v4().to_string();
        println!("One new Plaid Item. All selected accounts will belong to {owner} from {since} inclusive.");
        let token = api
            .link(&id, None, investments)
            .await?
            .context("No access token")?;
        let result = save(
            &db,
            &service,
            environment,
            &id,
            &token,
            (alias, owner, since, investments),
        )
        .await;
        if result.is_err() {
            revoke(&api, &token)
                .await
                .context("Could not save or revoke Item. Check the Plaid dashboard")?;
            let _ = vault::delete_generic_password(&service, &id);
        }
        result?;
        println!("Linked. Run sync when transaction history is ready.");
        return Ok(());
    }
    let jobs = sqlx::query_as::<_, Connection>(
        "SELECT connection_id,alias,owner,since,cursor,investments FROM plaid_connections
        WHERE environment=? AND (?2 IS NULL OR alias=?2) ORDER BY alias",
    )
    .bind(environment)
    .bind(rest.first())
    .fetch_all(&db)
    .await?;
    ensure!(!jobs.is_empty(), "No matching Plaid connections");
    let mut failed = false;
    for mut job in jobs {
        let result: Result<()> = async {
            let token = read_key(&service, &job.connection_id)?;
            match action.as_str() {
                "sync" => {
                    let tz=config.resolved_tz();
                    job.cursor=job.sync(&db,&api,&token,tz).await?;
                    if job.investments {
                        investments::sync(&job,&db,&api,&token,tz).await
                            .map_err(|e|anyhow::anyhow!("Bank sync committed. Investment sync failed: {e}"))?;
                    }
                }
                "enable-investments" => {
                    api.link(&job.connection_id,Some(&token),true).await?;
                    println!("After approving investment access in the browser, type enable to start syncing it on the next run.");
                    let mut answer=String::new();
                    std::io::stdin().read_line(&mut answer)?;
                    ensure!(answer.trim()=="enable","Local investment setting unchanged");
                    sqlx::query("UPDATE plaid_connections SET investments=1 WHERE connection_id=?")
                        .bind(&job.connection_id).execute(&db).await?;
                }
                "repair" => {
                    api.link(&job.connection_id, Some(&token),false).await?;
                    println!("Run sync after completing reauthentication.");
                }
                "unlink" => {
                    revoke(&api, &token).await?;
                    sqlx::query("DELETE FROM plaid_connections WHERE connection_id=?")
                        .bind(&job.connection_id)
                        .execute(&db)
                        .await?;
                    vault::delete_generic_password(&service, &job.connection_id)?;
                }
                _ => bail!(USAGE),
            }
            Ok(())
        }
        .await;
        match result {
            Ok(()) => println!("{}: {action} OK", job.alias),
            Err(e) => {
                failed = true;
                eprintln!("{}: {e}", job.alias);
            }
        }
    }
    ensure!(!failed, "One or more Plaid operations failed");
    Ok(())
}

async fn save(
    db: &SqlitePool,
    service: &str,
    environment: &str,
    id: &str,
    token: &str,
    (alias, owner, since, investments): (&str, &str, NaiveDate, bool),
) -> Result<()> {
    vault::set_generic_password(service, id, token.as_bytes())?;
    sqlx::query("INSERT INTO plaid_connections(alias,connection_id,owner,since,environment,investments) VALUES(?,?,?,?,?,?)")
        .bind(alias).bind(id).bind(owner).bind(since).bind(environment).bind(investments).execute(db).await?;
    Ok(())
}

async fn revoke(api: &Client, token: &str) -> Result<()> {
    api.post::<serde_json::Value>("/item/remove", json!({"access_token":token}))
        .await?;
    Ok(())
}
