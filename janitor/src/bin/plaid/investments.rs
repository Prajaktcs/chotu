//! Plaid Investments returns full snapshots rather than Transactions sync cursors.
use super::{
    client::Client,
    sync::{remove, store_cash, CashRow, Connection},
};
use anyhow::{ensure, Result};
use chrono::{Days, NaiveDate, Utc};
use chrono_tz::Tz;
use serde::Deserialize;
use serde_json::json;
use sqlx::{Row, SqlitePool};
use std::collections::{HashMap, HashSet};

#[derive(Deserialize)]
struct Security {
    security_id: String,
    ticker_symbol: Option<String>,
}

#[derive(Deserialize)]
struct Holding {
    account_id: String,
    security_id: String,
    quantity: f64,
    institution_value: f64,
    iso_currency_code: Option<String>,
    unofficial_currency_code: Option<String>,
    cost_basis: Option<f64>,
    institution_price_as_of: Option<NaiveDate>,
}

#[derive(Deserialize)]
struct Account {
    account_id: String,
    #[serde(rename = "type")]
    kind: String,
}

#[derive(Deserialize)]
struct Snapshot {
    accounts: Vec<Account>,
    holdings: Vec<Holding>,
    securities: Vec<Security>,
}

#[derive(Deserialize)]
struct Activity {
    investment_transaction_id: String,
    account_id: String,
    security_id: Option<String>,
    date: NaiveDate,
    name: String,
    #[serde(rename = "type")]
    kind: String,
    subtype: Option<String>,
    quantity: Option<f64>,
    price: Option<f64>,
    fees: Option<f64>,
    amount: Option<f64>,
    iso_currency_code: Option<String>,
}

impl Activity {
    fn category(&self) -> &'static str {
        match (self.kind.as_str(), self.subtype.as_deref()) {
            ("fee", _) => "Fees",
            ("transfer", _)
            | ("cash", Some("deposit" | "withdrawal" | "contribution" | "distribution")) => {
                "Transfer"
            }
            (
                "cash",
                Some("dividend" | "interest" | "qualified dividend" | "non-qualified dividend"),
            ) => "Income",
            _ => "Investment",
        }
    }
}

#[derive(Deserialize)]
struct Page {
    investment_transactions: Vec<Activity>,
    total_investment_transactions: usize,
    securities: Vec<Security>,
}

pub async fn sync(
    job: &Connection,
    db: &SqlitePool,
    client: &Client,
    token: &str,
    tz: Tz,
) -> Result<()> {
    let end = Utc::now().with_timezone(&tz).date_naive();
    let start = job.since.max(end - Days::new(729));
    ensure!(start <= end, "Investment start date is in the future");
    let snapshot: Snapshot = client
        .post("/investments/holdings/get", json!({"access_token":token}))
        .await?;
    let accounts: HashSet<_> = snapshot
        .accounts
        .into_iter()
        .filter(|a| matches!(a.kind.as_str(), "investment" | "brokerage"))
        .map(|a| a.account_id)
        .collect();
    ensure!(
        !accounts.is_empty() && !accounts.contains(""),
        "No authorized investment accounts. Check bank support or disable investment sync"
    );
    let mut securities = snapshot.securities;
    let mut trades = Vec::new();
    let mut seen = HashSet::new();
    let mut total = None;
    loop {
        let page: Page = client
            .post(
                "/investments/transactions/get",
                json!({
                    "access_token":token,"start_date":start,"end_date":end,
                    "options":{"count":500,"offset":trades.len()}
                }),
            )
            .await?;
        let expected = page.total_investment_transactions;
        ensure!(
            *total.get_or_insert(expected) == expected && expected <= 100_000,
            "Investment history changed or exceeded the import limit"
        );
        ensure!(
            expected == 0 || !page.investment_transactions.is_empty(),
            "Incomplete investment history"
        );
        for trade in page.investment_transactions {
            ensure!(
                accounts.contains(&trade.account_id)
                    && (start..=end).contains(&trade.date)
                    && !trade.investment_transaction_id.is_empty()
                    && seen.insert(trade.investment_transaction_id.clone()),
                "Invalid or repeated investment activity. Retry sync"
            );
            trades.push(trade);
        }
        securities.extend(page.securities);
        ensure!(trades.len() <= expected, "Inconsistent investment history");
        if trades.len() == expected {
            break;
        }
    }
    let symbols: HashMap<_, _> = securities
        .into_iter()
        .filter_map(|s| s.ticker_symbol.map(|t| (s.security_id, t)))
        .collect();
    let mut tx = db.begin_with("BEGIN IMMEDIATE").await?;
    let key = &job.connection_id;
    // Reject a stale response if another sync or an unlink completed while fetching pages.
    ensure!(sqlx::query_scalar::<_,bool>("SELECT EXISTS(SELECT 1 FROM plaid_connections WHERE connection_id=? AND investments=1 AND cursor IS ?)")
        .bind(key).bind(&job.cursor).fetch_one(&mut *tx).await?,"Connection changed during investment sync");
    let local_accounts: HashSet<_> = accounts.iter().map(|a| job.key("account", a)).collect();
    for account in &local_accounts {
        job.ensure_account(&mut tx, account, true).await?;
    }
    sqlx::query("DELETE FROM plaid_holdings WHERE connection_id=?")
        .bind(key)
        .execute(&mut *tx)
        .await?;
    let now = Utc::now();
    for h in &snapshot.holdings {
        ensure!(
            accounts.contains(&h.account_id) && !h.security_id.is_empty(),
            "Unknown holding account or security"
        );
        let currency = h
            .iso_currency_code
            .as_deref()
            .or(h.unofficial_currency_code.as_deref())
            .unwrap_or("unknown");
        sqlx::query("INSERT INTO plaid_holdings(connection_id,account_id,security_key,ticker,quantity,market_value,currency,cost_basis,price_date,fetched_at)
            VALUES(?,?,?,?,?,?,?,?,?,?)")
            .bind(key).bind(job.key("account",&h.account_id)).bind(job.key("security",&h.security_id))
            .bind(symbols.get(&h.security_id)).bind(h.quantity).bind(h.institution_value).bind(currency)
            .bind(h.cost_basis).bind(h.institution_price_as_of).bind(now).execute(&mut *tx).await?;
    }
    // Plaid omits cancelled trades. Retire only missing rows in this complete window.
    // Loss of access to an account is not a cancellation of its entire history.
    let mut previous: HashSet<String> = sqlx::query_as::<_, (String, String)>(
        "SELECT id,account_id FROM plaid_investment_activity
        WHERE connection_id=? AND posted BETWEEN ? AND ?",
    )
    .bind(key)
    .bind(start)
    .bind(end)
    .fetch_all(&mut *tx)
    .await?
    .into_iter()
    .filter_map(|(id, account)| local_accounts.contains(&account).then_some(id))
    .collect();
    for trade in &trades {
        let id = job.key("investment", &trade.investment_transaction_id);
        let account = job.key("account", &trade.account_id);
        let ticker = trade.security_id.as_ref().and_then(|s| symbols.get(s));
        let cash = trade.amount.map(|v| -v);
        previous.remove(&id);
        sqlx::query("INSERT OR REPLACE INTO plaid_investment_activity(id,connection_id,account_id,posted,kind,subtype,ticker,quantity,price,fees,cash_flow,currency)
            VALUES(?,?,?,?,?,?,?,?,?,?,?,?)")
            .bind(&id).bind(key).bind(&account).bind(trade.date).bind(&trade.kind).bind(&trade.subtype).bind(ticker)
            .bind(trade.quantity).bind(trade.price).bind(trade.fees).bind(cash).bind(&trade.iso_currency_code)
            .execute(&mut *tx).await?;
        if let (Some(amount), Some(currency)) = (
            cash.filter(|v| *v != 0.),
            trade.iso_currency_code.as_deref(),
        ) {
            store_cash(
                &mut tx,
                tz,
                CashRow {
                    id: &id,
                    account: &account,
                    date: trade.date,
                    authorized: None,
                    amount,
                    currency,
                    description: &trade.name,
                    merchant: &trade.name,
                    category: trade.category(),
                },
            )
            .await?;
        } else {
            remove(&mut tx, &id).await?;
        }
    }
    for id in previous {
        remove(&mut tx, &id).await?;
        sqlx::query("DELETE FROM plaid_investment_activity WHERE id=?")
            .bind(id)
            .execute(&mut *tx)
            .await?;
    }
    let matched = janitor::reconcile::run(&mut tx).await?;
    tx.commit().await?;
    println!(
        "{} holding lots, {} investment activities, {matched} statement matches.",
        snapshot.holdings.len(),
        trades.len()
    );
    Ok(())
}

pub async fn list(db: &SqlitePool) -> Result<()> {
    let rows = sqlx::query(
        "SELECT a.name, h.ticker, SUM(h.quantity) AS units, SUM(h.market_value) AS value,
        h.currency,h.fetched_at FROM plaid_holdings h JOIN finance_accounts a ON a.id=h.account_id
        JOIN plaid_connections c ON c.connection_id=h.connection_id AND c.investments=1
        GROUP BY h.account_id,h.security_key,h.currency ORDER BY a.name,h.ticker",
    )
    .fetch_all(db)
    .await?;
    if rows.is_empty() {
        println!("No active Plaid holdings. Check account selection and sync status.");
    }
    for row in rows {
        println!(
            "{:?} {:?} {} units, {:.2} {:?}, fetched {}",
            row.try_get::<String, _>("name")?,
            row.try_get::<Option<String>, _>("ticker")?,
            row.try_get::<f64, _>("units")?,
            row.try_get::<f64, _>("value")?,
            row.try_get::<String, _>("currency")?,
            row.try_get::<String, _>("fetched_at")?
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::client::tests::mock;
    use axum::{routing::post, Json, Router};
    use serde_json::Value;

    async fn fixture(version: u8) -> Client {
        let holdings = if version == 0 {
            json!([])
        } else {
            json!([
                {"account_id":"a","security_id":"s","quantity":2.5,"institution_value":50,"iso_currency_code":"CAD"},
                {"account_id":"a","security_id":"s","quantity":1,"institution_value":20,"iso_currency_code":"CAD"},
                {"account_id":"b","security_id":"s","quantity":1,"institution_value":20,"iso_currency_code":"CAD"}
            ])
        };
        mock(Router::new()
            .route("/investments/holdings/get",post(move ||async move {
                Json(json!({"accounts":[{"account_id":"a","type":"investment"},{"account_id":"b","type":"investment"}],
                    "holdings":holdings,"securities":[{"security_id":"s","ticker_symbol":"TEST"}]}))
            }))
            .route("/investments/transactions/get",post(move |Json(req):Json<Value>|async move {
                let index=req["options"]["offset"].as_u64().unwrap();
                let date=req["end_date"].as_str().unwrap();
                let mut activities=json!([]);
                if version!=0 {
                    let (id,kind,subtype,amount)=match index {
                        0=>("one","buy","buy",Some(10.0)),
                        1=>("two","cash","dividend",Some(-4.0)),
                        _=>("three","transfer","transfer",None)
                    };
                    activities=json!([{"investment_transaction_id":if version==2 {"one"}else{id},
                        "account_id":"a","security_id":"s","name":"Test","type":kind,
                        "subtype":subtype,"amount":amount,"iso_currency_code":"CAD","date":date}]);
                }
                Json(json!({"total_investment_transactions":if version==0 {0}else{3},
                    "investment_transactions":activities,"securities":[]}))
            }))).await
    }

    #[tokio::test]
    async fn investments_replay_paginate_cancel_and_keep_manual_portfolio() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let db = chotu_common::init_db(dir.path().join("test.db").to_str().unwrap()).await?;
        sqlx::raw_sql(
            "INSERT INTO plaid_connections(alias,connection_id,owner,since,environment,investments)
            VALUES('test','item','sam','2019-01-01','sandbox',1);
            INSERT INTO portfolio_holdings(ticker,shares_owned,average_cost,last_updated)
            VALUES('TEST',8,10,'2026-01-01');",
        )
        .execute(&db)
        .await?;
        let job = sqlx::query_as::<_, Connection>("SELECT * FROM plaid_connections")
            .fetch_one(&db)
            .await?;
        let api = fixture(1).await;
        for _ in 0..2 {
            sync(&job, &db, &api, "fake", chrono_tz::UTC).await?;
        }
        assert!(sync(&job, &db, &fixture(2).await, "fake", chrono_tz::UTC)
            .await
            .is_err());
        let lots: (i64, i64, f64) = sqlx::query_as(
            "SELECT count(*),count(DISTINCT account_id),sum(market_value) FROM plaid_holdings",
        )
        .fetch_one(&db)
        .await?;
        assert_eq!(lots, (3, 2, 90.));
        assert_eq!(
            sqlx::query_scalar::<_, i64>("SELECT count(*) FROM plaid_investment_activity")
                .fetch_one(&db)
                .await?,
            3
        );
        let rows: Vec<(String, f64)> =
            sqlx::query_as("SELECT category,amount FROM financial_ledger ORDER BY amount")
                .fetch_all(&db)
                .await?;
        assert_eq!(
            rows,
            vec![("Investment".into(), -10.), ("Income".into(), 4.)]
        );
        sync(&job, &db, &fixture(0).await, "fake", chrono_tz::UTC).await?;
        for query in [
            "SELECT count(*) FROM plaid_holdings",
            "SELECT count(*) FROM financial_ledger",
            "SELECT count(*) FROM plaid_investment_activity",
        ] {
            assert_eq!(sqlx::query_scalar::<_, i64>(query).fetch_one(&db).await?, 0);
        }
        assert_eq!(
            sqlx::query_scalar::<_, f64>("SELECT shares_owned FROM portfolio_holdings")
                .fetch_one(&db)
                .await?,
            8.
        );
        Ok(())
    }
}
