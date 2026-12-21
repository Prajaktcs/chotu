use super::client::Client;
use anyhow::{ensure, Context, Result};
use chrono::{NaiveDate, TimeZone, Utc};
use chrono_tz::Tz;
use serde::Deserialize;
use serde_json::json;
use sha2::{Digest, Sha256};
use sqlx::SqlitePool;

#[derive(sqlx::FromRow)]
pub struct Connection {
    pub connection_id: String,
    pub alias: String,
    pub owner: String,
    pub since: NaiveDate,
    pub cursor: Option<String>,
    pub investments: bool,
}

#[derive(Deserialize)]
struct Page {
    added: Vec<Entry>,
    modified: Vec<Entry>,
    removed: Vec<Removed>,
    next_cursor: String,
    has_more: bool,
}

#[derive(Deserialize)]
struct Removed {
    transaction_id: String,
}

#[derive(Deserialize)]
struct Entry {
    transaction_id: String,
    account_id: String,
    pending: bool,
    date: NaiveDate,
    authorized_date: Option<NaiveDate>,
    amount: f64,
    iso_currency_code: Option<String>,
    name: String,
    merchant_name: Option<String>,
    personal_finance_category: Option<Category>,
}

#[derive(Deserialize)]
struct Category {
    primary: String,
    detailed: String,
}

fn category(raw: Option<&Category>) -> &'static str {
    let Some(c) = raw else { return "Uncategorized" };
    match c.detailed.as_str() {
        "LOAN_PAYMENTS_CREDIT_CARD_PAYMENT" => "Transfer",
        "FOOD_AND_DRINK_GROCERIES" => "Groceries",
        "FOOD_AND_DRINK_RESTAURANTS" => "Restaurants",
        "FOOD_AND_DRINK_COFFEE" => "Coffee",
        _ => match c.primary.as_str() {
            "TRANSFER_IN" | "TRANSFER_OUT" => "Transfer",
            "INCOME" => "Income",
            "BANK_FEES" => "Fees",
            "FOOD_AND_DRINK" => "Food and drink",
            "GENERAL_MERCHANDISE" => "Shopping",
            "TRANSPORTATION" => "Transport",
            "TRAVEL" => "Travel",
            "ENTERTAINMENT" => "Entertainment",
            "MEDICAL" => "Medical",
            _ => "Uncategorized",
        },
    }
}

impl Connection {
    // Do not expose provider identifiers in the household API.
    pub(super) fn key(&self, kind: &str, remote: &str) -> String {
        let digest = Sha256::digest(format!("{}:{kind}:{remote}", self.connection_id));
        let hex: String = digest.iter().map(|b| format!("{b:02x}")).collect();
        format!("Plaid:{hex}")
    }

    pub async fn sync(
        &self,
        db: &SqlitePool,
        client: &Client,
        token: &str,
        tz: Tz,
    ) -> Result<Option<String>> {
        // Fetch outside SQLite's write lock. On any error the next run starts at the original cursor.
        let mut pages = Vec::new();
        let mut cursor = self.cursor.clone();
        loop {
            let mut request = json!({"access_token":token,"count":500});
            if let Some(c) = &cursor {
                request["cursor"] = json!(c);
            }
            let page: Page = client.post("/transactions/sync", request).await?;
            let more = page.has_more;
            ensure!(
                !more || (pages.len() < 200 && cursor.as_ref() != Some(&page.next_cursor)),
                "Invalid Plaid pagination"
            );
            cursor = Some(page.next_cursor.clone());
            pages.push(page);
            if !more {
                break;
            }
        }
        self.apply(db, pages, tz).await?;
        Ok(cursor)
    }

    async fn apply(&self, db: &SqlitePool, pages: Vec<Page>, tz: Tz) -> Result<()> {
        let mut tx = db.begin_with("BEGIN IMMEDIATE").await?;
        let cursor = &pages.last().context("Missing sync page")?.next_cursor;
        let updated = sqlx::query(
            "UPDATE plaid_connections SET cursor=? WHERE connection_id=? AND cursor IS ?",
        )
        .bind(cursor)
        .bind(&self.connection_id)
        .bind(&self.cursor)
        .execute(&mut *tx)
        .await?;
        ensure!(
            updated.rows_affected() == 1,
            "Connection changed during sync. Retry"
        );
        for page in pages {
            for entry in page.added.into_iter().chain(page.modified) {
                ensure!(
                    !entry.transaction_id.is_empty() && !entry.account_id.is_empty(),
                    "Missing Plaid identifier"
                );
                let id = self.key("txn", &entry.transaction_id);
                if entry.pending || entry.date < self.since {
                    remove(&mut tx, &id).await?;
                    continue;
                }
                let account = self.key("account", &entry.account_id);
                self.ensure_account(&mut tx, &account, false).await?;
                store_cash(
                    &mut tx,
                    tz,
                    CashRow {
                        id: &id,
                        account: &account,
                        date: entry.date,
                        authorized: entry.authorized_date,
                        amount: -entry.amount,
                        currency: entry
                            .iso_currency_code
                            .as_deref()
                            .context("Missing ISO currency")?,
                        description: &entry.name,
                        merchant: entry
                            .merchant_name
                            .as_deref()
                            .filter(|s| !s.trim().is_empty())
                            .unwrap_or(&entry.name),
                        category: category(entry.personal_finance_category.as_ref()),
                    },
                )
                .await?;
            }
            for removed in page.removed {
                remove(&mut tx, &self.key("txn", &removed.transaction_id)).await?;
            }
        }
        let matched = janitor::reconcile::run(&mut tx).await?;
        tx.commit().await?;
        println!("Reconciled {matched} statement transactions.");
        Ok(())
    }
    pub(super) async fn ensure_account(
        &self,
        db: &mut sqlx::SqliteConnection,
        account: &str,
        investment: bool,
    ) -> Result<()> {
        let label = format!("{} {}", self.alias, &account[account.len() - 6..]);
        sqlx::query(
                    "INSERT INTO finance_accounts(id,institution,external_id,name,owner,account_type)
                    VALUES (?, 'Plaid', ?, ?, ?, ?) ON CONFLICT(id) DO UPDATE SET account_type=COALESCE(finance_accounts.account_type,excluded.account_type)",
                )
                .bind(account)
                .bind(account)
                .bind(label)
                .bind(&self.owner).bind(investment.then_some("investment"))
                .execute(&mut *db)
                .await?;
        Ok(())
    }
}

pub(super) struct CashRow<'a> {
    pub id: &'a str,
    pub account: &'a str,
    pub date: NaiveDate,
    pub authorized: Option<NaiveDate>,
    pub amount: f64,
    pub currency: &'a str,
    pub description: &'a str,
    pub merchant: &'a str,
    pub category: &'a str,
}

pub(super) async fn store_cash(
    db: &mut sqlx::SqliteConnection,
    tz: Tz,
    row: CashRow<'_>,
) -> Result<()> {
    let CashRow {
        id,
        account,
        date,
        authorized,
        amount,
        currency,
        description,
        merchant,
        category,
    } = row;
    ensure!(
        currency.len() == 3 && currency.bytes().all(|b| b.is_ascii_uppercase()),
        "Invalid ISO currency"
    );
    ensure!(
        amount.is_finite() && amount.abs() <= chotu_common::ledger::LEDGER_ABS_AMOUNT_HARD_MAX,
        "Invalid Plaid amount"
    );
    // Matched statements are authoritative even after a provider revision.
    let active = sqlx::query(
        "INSERT INTO plaid_occurrences(plaid_id,plaid_account,posted,authorized,description)
                    VALUES (?,?,?,?,?) ON CONFLICT(plaid_id) DO UPDATE SET
                    plaid_account=excluded.plaid_account,posted=excluded.posted,
                    authorized=excluded.authorized,description=excluded.description
                    WHERE plaid_occurrences.csv_id IS NULL",
    )
    .bind(id)
    .bind(account)
    .bind(date)
    .bind(authorized)
    .bind(description)
    .execute(&mut *db)
    .await?;
    if active.rows_affected() == 0 {
        return Ok(());
    }
    // Plaid supplies a posting date, not a UTC timestamp. Preserve the local calendar day.
    let timestamp = tz
        .from_local_datetime(&date.and_hms_opt(12, 0, 0).context("Invalid date")?)
        .single()
        .context("Ambiguous posting date")?
        .with_timezone(&Utc);
    sqlx::query("INSERT INTO financial_ledger(id,timestamp,amount,currency,institution,merchant,category,source_type)
                    VALUES(?,?,?,?,?,?,?,'PLAID') ON CONFLICT(id) DO UPDATE SET
                    timestamp=excluded.timestamp, amount=excluded.amount, currency=excluded.currency,
                    institution=excluded.institution, merchant=excluded.merchant, category=excluded.category
                    WHERE financial_ledger.source_type='PLAID'")
                    .bind(id).bind(timestamp).bind(amount).bind(currency).bind(account)
                    .bind(merchant).bind(category).execute(&mut *db).await?;
    Ok(())
}
pub(super) async fn remove(tx: &mut sqlx::SqliteConnection, id: &str) -> Result<()> {
    sqlx::query("DELETE FROM plaid_occurrences WHERE plaid_id=? AND csv_id IS NULL")
        .bind(id)
        .execute(&mut *tx)
        .await?;
    sqlx::query("DELETE FROM financial_ledger WHERE id=? AND source_type='PLAID'")
        .bind(id)
        .execute(tx)
        .await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use janitor::csv_import::import_csv_file;

    fn page() -> Page {
        let rows: Vec<_> = [
            ("one", "2026-01-02", 10.),
            ("two", "2026-01-02", 10.),
            ("three", "2026-01-03", 15.),
        ]
        .into_iter()
        .map(|(id, day, amount)| {
            json!({"account_id":"acct","transaction_id":id,"pending":false,
                "name":"Coffee Shop","date":day,"authorized_date":"2026-01-01",
                "amount":amount,"iso_currency_code":"CAD"})
        })
        .collect();
        serde_json::from_value(json!({"added":rows,"modified":[],"removed":[],
            "next_cursor":"cursor","has_more":false}))
        .unwrap()
    }

    #[tokio::test]
    async fn statement_and_sync_converge_in_either_order() -> Result<()> {
        for csv_first in [true, false] {
            let dir = tempfile::tempdir()?;
            let db = chotu_common::init_db(dir.path().join("test.db").to_str().unwrap()).await?;
            sqlx::query(
                "INSERT INTO plaid_connections(alias,connection_id,owner,since,environment)
                VALUES ('bank','id','sam','2019-01-01','sandbox')",
            )
            .execute(&db)
            .await?;
            let job = || {
                sqlx::query_as::<_, Connection>("SELECT * FROM plaid_connections").fetch_one(&db)
            };
            let file = dir.path().join("history.csv");
            std::fs::write(&file,"date,merchant,amount,account_id,currency,category\n2019-01-01,Old,-7,card,CAD,Shopping\n2026-01-01,COFFEE-SHOP,-10,card,CAD,Coffee\n2026-01-03,Coffee Shop,-15,card,CAD,Coffee\n")?;
            let tz = chrono_tz::America::Toronto;
            if csv_first {
                import_csv_file(&file, &db, "CAD", Some("sam")).await?;
            } else {
                job().await?.apply(&db, vec![page()], tz).await?;
            }
            sqlx::query(
                "INSERT INTO finance_txn_overrides(ledger_id,notes,updated_by,updated_at)
                SELECT id,'saved','sam','2026-01-04' FROM financial_ledger WHERE amount=-15",
            )
            .execute(&db)
            .await?;
            import_csv_file(&file, &db, "CAD", Some("sam")).await?;
            for _ in 0..2 {
                job().await?.apply(&db, vec![page()], tz).await?;
                import_csv_file(&file, &db, "CAD", Some("sam")).await?;
            }
            let amounts =
                sqlx::query_scalar::<_, f64>("SELECT amount FROM financial_ledger ORDER BY amount")
                    .fetch_all(&db)
                    .await?;
            assert_eq!(amounts, [-15., -10., -10., -7.]);
            let saved:(String,String,String)=sqlx::query_as("SELECT l.category,o.notes,a.owner FROM financial_ledger l
                JOIN finance_txn_overrides o ON o.ledger_id=l.id JOIN finance_accounts a ON a.id=l.institution")
                .fetch_one(&db).await?;
            assert_eq!(saved, ("Coffee".into(), "saved".into(), "sam".into()));
            let mut removal = page();
            removal.added.clear();
            removal.removed.push(Removed {
                transaction_id: "three".into(),
            });
            job().await?.apply(&db, vec![removal], tz).await?;
            assert_eq!(
                sqlx::query_scalar::<_, i64>(
                    "SELECT count(*) FROM financial_ledger WHERE amount=-15"
                )
                .fetch_one(&db)
                .await?,
                1
            );
        }
        Ok(())
    }

    #[tokio::test]
    async fn ambiguous_accounts_require_same_owner_confirmation() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let db = chotu_common::init_db(dir.path().join("test.db").to_str().unwrap()).await?;
        sqlx::query(
            "INSERT INTO plaid_connections(alias,connection_id,owner,since,environment)
            VALUES ('bank','id','sam','2019-01-01','sandbox')",
        )
        .execute(&db)
        .await?;
        let job = sqlx::query_as::<_, Connection>("SELECT * FROM plaid_connections")
            .fetch_one(&db)
            .await?;
        let file = dir.path().join("bank.csv");
        for (account, owner) in [("a", "sam"), ("b", "sam"), ("c", "alex")] {
            std::fs::write(&file,format!("date,merchant,amount,account_id,currency\n2026-01-02,Coffee Shop,-10,{account},CAD\n2026-01-03,Coffee Shop,-15,{account},CAD\n"))?;
            import_csv_file(&file, &db, "CAD", Some(owner)).await?;
        }
        job.apply(&db, vec![page()], chrono_tz::UTC).await?;
        let key = job.key("account", "acct");
        assert_eq!(
            sqlx::query_scalar::<_, i64>("SELECT count(*) FROM plaid_account_links")
                .fetch_one(&db)
                .await?,
            0
        );
        assert!(janitor::reconcile::pair(&db, &key, "Dropped CSV:c")
            .await
            .is_err());
        assert_eq!(
            janitor::reconcile::pair(&db, &key, "Dropped CSV:a").await?,
            2
        );
        Ok(())
    }
}
