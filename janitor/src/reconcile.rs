//! Reconcile inside the importing transaction, independently of source order.
use anyhow::{ensure, Result};
use sqlx::SqliteConnection;
use std::collections::{BTreeMap, HashSet};

#[derive(sqlx::FromRow)]
struct Candidate {
    plaid_account: String,
    csv_account: String,
    plaid_id: String,
    csv_id: String,
    posted: String,
    merchant: String,
    description: String,
    csv_merchant: String,
}

fn normalize(text: &str) -> String {
    text.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

async fn link(db: &mut SqliteConnection, plaid: &str, csv: &str) -> Result<()> {
    let result = sqlx::query(
        "INSERT INTO plaid_account_links(plaid_account,csv_account)
        SELECT p.id,c.id FROM finance_accounts p JOIN finance_accounts c ON p.owner=c.owner COLLATE NOCASE
        WHERE p.id=? AND c.id=? AND p.institution='Plaid' AND c.institution!='Plaid'
        AND trim(p.owner)!='' AND EXISTS(SELECT 1 FROM plaid_occurrences WHERE plaid_account=p.id)")
        .bind(plaid).bind(csv).execute(db).await?;
    ensure!(
        result.rows_affected() == 1,
        "Choose existing Plaid and CSV accounts with the same assigned owner"
    );
    Ok(())
}

/// Explicit pairing for sparse history. Both arguments are full local finance account keys.
pub async fn pair(pool: &sqlx::SqlitePool, plaid: &str, csv: &str) -> Result<usize> {
    let mut tx = pool.begin_with("BEGIN IMMEDIATE").await?;
    link(&mut tx, plaid, csv).await?;
    let count = run(&mut tx).await?;
    tx.commit().await?;
    Ok(count)
}

async fn reconcile_candidates(db: &mut SqliteConnection) -> Result<usize> {
    let rows = sqlx::query_as::<_,Candidate>(
        "SELECT o.plaid_account,c.institution AS csv_account,o.plaid_id,c.id AS csv_id,
            o.posted,p.merchant,o.description,c.merchant AS csv_merchant
         FROM plaid_occurrences o JOIN financial_ledger p ON p.id=o.plaid_id
         JOIN finance_accounts a ON a.id=o.plaid_account
         JOIN financial_ledger c ON c.amount=p.amount AND c.currency=p.currency
         JOIN finance_accounts b ON b.id=c.institution AND b.owner=a.owner COLLATE NOCASE
         WHERE o.csv_id IS NULL AND p.source_type='PLAID' AND c.source_type='CSV_IMPORT'
           AND trim(a.owner)!='' AND (date(c.timestamp) IN (o.posted,o.authorized)
             OR EXISTS (SELECT 1 FROM csv_posting_dates d WHERE d.ledger_id=c.id AND d.posted=o.posted))
           AND NOT EXISTS (SELECT 1 FROM plaid_occurrences x WHERE x.csv_id=c.id)
         ORDER BY CASE WHEN date(c.timestamp)=o.posted THEN 0 ELSE 1 END,o.plaid_id,c.id")
        .fetch_all(&mut *db).await?;
    let mut links: BTreeMap<String, String> =
        sqlx::query_as("SELECT plaid_account,csv_account FROM plaid_account_links")
            .fetch_all(&mut *db)
            .await?
            .into_iter()
            .collect();
    let mut evidence: BTreeMap<(&str, &str), Vec<&Candidate>> = BTreeMap::new();
    let mut matches = Vec::new();
    for row in &rows {
        let merchant = normalize(&row.csv_merchant);
        if merchant.is_empty()
            || (merchant != normalize(&row.merchant) && merchant != normalize(&row.description))
        {
            continue;
        }
        evidence
            .entry((&row.plaid_account, &row.csv_account))
            .or_default()
            .push(row);
        matches.push(row);
    }
    // A single purchase or repeated rows on one day cannot establish account identity.
    // Require an unambiguous pairing in both directions, never across household owners.
    for (&(p, c), hits) in &evidence {
        let first = hits[0];
        if !hits
            .iter()
            .any(|other| other.posted != first.posted && other.csv_id != first.csv_id)
            || links.contains_key(p)
            || links.values().any(|v| v == c)
            || evidence.keys().any(|&(a, b)| (p == a) != (c == b))
        {
            continue;
        }
        link(db, p, c).await?;
        links.insert(p.into(), c.into());
    }
    let mut claimed = HashSet::new();
    let mut count = 0;
    for row in matches {
        if links.get(&row.plaid_account) != Some(&row.csv_account)
            || claimed.contains(&row.plaid_id)
            || claimed.contains(&row.csv_id)
        {
            continue;
        }
        // Retain the original CSV identity, category and all CSV import keys.
        // Never silently discard an independent edit on either side.
        let edits: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM finance_txn_overrides WHERE ledger_id IN (?,?)",
        )
        .bind(&row.plaid_id)
        .bind(&row.csv_id)
        .fetch_one(&mut *db)
        .await?;
        if edits == 2 {
            continue;
        }
        if edits == 1 {
            sqlx::query("UPDATE finance_txn_overrides SET ledger_id=? WHERE ledger_id=?")
                .bind(&row.csv_id)
                .bind(&row.plaid_id)
                .execute(&mut *db)
                .await?;
        }
        sqlx::query("UPDATE plaid_occurrences SET csv_id=? WHERE plaid_id=?")
            .bind(&row.csv_id)
            .bind(&row.plaid_id)
            .execute(&mut *db)
            .await?;
        sqlx::query("DELETE FROM financial_ledger WHERE id=? AND source_type='PLAID'")
            .bind(&row.plaid_id)
            .execute(&mut *db)
            .await?;
        claimed.insert(&row.plaid_id);
        claimed.insert(&row.csv_id);
        count += 1;
    }
    Ok(count)
}

pub async fn run(db: &mut SqliteConnection) -> Result<usize> {
    if !sqlx::query_scalar::<_, bool>(
        "SELECT EXISTS(SELECT 1 FROM plaid_occurrences WHERE csv_id IS NULL)",
    )
    .fetch_one(&mut *db)
    .await?
    {
        return Ok(0);
    }
    reconcile_candidates(db).await
}
