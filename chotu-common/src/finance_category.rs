//! Fixed finance category taxonomy and the effective ledger every spending report reads.
//!
//! Raw ledger categories come from bank CSVs and from email triage, and the two vocabularies
//! differ ("Restaurants" vs "Food", "Subscriptions" vs "Subscription"). [`classify`] maps any raw
//! category to one canonical category inside a fixed group. Canonical names map to themselves,
//! so classifying twice is harmless. Budgets name either a group or a category.

use chrono::{DateTime, Utc};
use sqlx::SqlitePool;

use crate::FinancialLedgerEntry;

/// How a category counts in cash flow. Only `Expense` counts as spending.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CategoryKind {
    Expense,
    Income,
    Transfer,
    Investment,
}

/// A canonical category: its display name, group and cash-flow kind.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FinanceCategory {
    pub name: String,
    pub group: &'static str,
    pub kind: CategoryKind,
}

pub const UNCATEGORIZED: &str = "Uncategorized";
const OTHER_GROUP: &str = "Other";

/// (canonical name, group, kind, raw aliases). Matching ignores case and surrounding space.
const TAXONOMY: &[(&str, &str, CategoryKind, &[&str])] = {
    use CategoryKind::*;
    &[
        ("Groceries", "Food", Expense, &[]),
        ("Restaurants", "Food", Expense, &[]),
        ("Coffee", "Food", Expense, &[]),
        ("Bars and nightlife", "Food", Expense, &[]),
        (
            "Food and drink",
            "Food",
            Expense,
            &["food", "other food and drink"],
        ),
        (
            "Shopping",
            "Shopping",
            Expense,
            &["other shopping", "electronics"],
        ),
        ("Clothing", "Shopping", Expense, &[]),
        ("Beauty", "Shopping", Expense, &[]),
        ("Gas, parking, and tolls", "Transport", Expense, &[]),
        ("Taxis and rideshares", "Transport", Expense, &[]),
        ("Public transit", "Transport", Expense, &[]),
        ("Transport", "Transport", Expense, &["transportation"]),
        ("Utilities", "Bills", Expense, &[]),
        ("Subscriptions", "Bills", Expense, &["subscription"]),
        ("Insurance", "Bills", Expense, &[]),
        ("Home and auto", "Home", Expense, &[]),
        ("Maintenance", "Home", Expense, &[]),
        ("Services", "Home", Expense, &[]),
        ("Medical", "Health", Expense, &["health"]),
        ("Entertainment", "Entertainment", Expense, &[]),
        ("Travel", "Travel", Expense, &["other travel"]),
        ("Kids' activities", "Family", Expense, &[]),
        ("Education", "Family", Expense, &[]),
        ("Fees", "Fees and taxes", Expense, &[]),
        ("Taxes", "Fees and taxes", Expense, &[]),
        (UNCATEGORIZED, OTHER_GROUP, Expense, &["", "other"]),
        ("Income", "Income", Income, &[]),
        ("Transfer", "Transfers", Transfer, &[]),
        ("Investment", "Investments", Investment, &[]),
    ]
};

fn canonical(name: &str, group: &'static str, kind: CategoryKind) -> FinanceCategory {
    FinanceCategory {
        name: name.to_string(),
        group,
        kind,
    }
}

/// Map a raw category to its canonical category. Unknown names keep their own name in the
/// `Other` group, so nothing is silently merged into a wrong category.
pub fn canonical_category(raw: &str) -> FinanceCategory {
    let key = raw.trim().to_lowercase();
    for (name, group, kind, aliases) in TAXONOMY {
        if name.to_lowercase() == key || aliases.contains(&key.as_str()) {
            return canonical(name, group, *kind);
        }
    }
    canonical(raw.trim(), OTHER_GROUP, CategoryKind::Expense)
}

/// Classify one ledger row. Interac e-transfer notifications from email triage move money
/// between people and accounts; they are transfers, whatever the extraction model guessed.
pub fn classify(raw_category: &str, source_type: &str, institution: &str) -> FinanceCategory {
    let category = canonical_category(raw_category);
    let interac_email = source_type == "EMAIL_STREAM"
        && institution.to_lowercase().contains("@payments.interac.ca");
    if interac_email && category.kind == CategoryKind::Expense {
        return canonical_category("Transfer");
    }
    category
}

/// True when `name` is a group name (budgets on a group cover all its categories).
pub fn is_group(name: &str) -> bool {
    let key = name.trim();
    TAXONOMY
        .iter()
        .any(|(_, group, _, _)| group.eq_ignore_ascii_case(key))
}

/// Whether a budget named `budget` covers spending in `category`. A group name covers its
/// whole group; any other name covers the canonical category it resolves to.
pub fn budget_covers(budget: &str, category: &FinanceCategory) -> bool {
    if is_group(budget) {
        category.group.eq_ignore_ascii_case(budget.trim())
    } else {
        canonical_category(budget)
            .name
            .eq_ignore_ascii_case(&category.name)
    }
}

/// Email rows a CSV statement already covers: same absolute amount, within this many days.
/// Email-extracted currencies are unreliable, so the currency is not compared.
pub const EMAIL_MATCH_WINDOW_DAYS: f64 = 3.0;

/// The effective ledger in `[start, end)`: canonical categories, and email-triage rows that a
/// CSV statement row already covers left out, so a transfer or purchase is never counted twice.
pub async fn effective_ledger_entries(
    pool: &SqlitePool,
    start: DateTime<Utc>,
    end: DateTime<Utc>,
) -> Result<Vec<FinancialLedgerEntry>, sqlx::Error> {
    let rows: Vec<FinancialLedgerEntry> = sqlx::query_as(
        "SELECT l.id, l.timestamp, l.amount, l.currency, l.institution, l.merchant, \
                l.category, l.source_type \
         FROM financial_ledger l \
         WHERE julianday(l.timestamp) >= julianday(?) AND julianday(l.timestamp) < julianday(?) \
           AND NOT (l.source_type = 'EMAIL_STREAM' AND EXISTS ( \
               SELECT 1 FROM financial_ledger c \
               WHERE c.source_type = 'CSV_IMPORT' \
                 AND abs(abs(c.amount) - abs(l.amount)) < 0.005 \
                 AND abs(julianday(c.timestamp) - julianday(l.timestamp)) <= ?)) \
         ORDER BY l.timestamp DESC",
    )
    .bind(start.to_rfc3339())
    .bind(end.to_rfc3339())
    .bind(EMAIL_MATCH_WINDOW_DAYS)
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(|mut row| {
            row.category = classify(&row.category, &row.source_type, &row.institution).name;
            row
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn email_and_csv_vocabularies_meet_in_one_category() {
        for (raw, name, group) in [
            ("Food", "Food and drink", "Food"),
            ("restaurants", "Restaurants", "Food"),
            ("Subscription", "Subscriptions", "Bills"),
            ("Subscriptions", "Subscriptions", "Bills"),
            ("Other shopping", "Shopping", "Shopping"),
            ("Transportation", "Transport", "Transport"),
            ("", UNCATEGORIZED, "Other"),
            ("Other", UNCATEGORIZED, "Other"),
            ("  Uncategorized ", UNCATEGORIZED, "Other"),
            ("Pet supplies", "Pet supplies", "Other"),
        ] {
            let category = canonical_category(raw);
            assert_eq!(
                (category.name.as_str(), category.group),
                (name, group),
                "{raw:?}"
            );
        }
    }

    #[test]
    fn canonical_names_are_fixed_points() {
        for (name, _, _, _) in TAXONOMY {
            assert_eq!(canonical_category(name).name, *name);
        }
    }

    #[test]
    fn non_spending_kinds_are_preserved() {
        assert_eq!(canonical_category("income").kind, CategoryKind::Income);
        assert_eq!(canonical_category("Transfer").kind, CategoryKind::Transfer);
        assert_eq!(
            canonical_category("INVESTMENT").kind,
            CategoryKind::Investment
        );
    }

    #[test]
    fn interac_email_notifications_are_transfers() {
        let interac = "Bank <catch@payments.interac.ca>";
        assert_eq!(classify("Other", "EMAIL_STREAM", interac).name, "Transfer");
        assert_eq!(classify("", "EMAIL_STREAM", interac).name, "Transfer");
        assert_eq!(
            classify("Investment", "EMAIL_STREAM", interac).name,
            "Investment"
        );
        // Only email triage: CSV rows keep the bank's category.
        assert_eq!(classify("Other", "CSV_IMPORT", interac).name, UNCATEGORIZED);
        assert_eq!(
            classify("Food", "EMAIL_STREAM", "Uber <noreply@uber.com>").name,
            "Food and drink"
        );
    }

    #[test]
    fn budgets_name_a_group_or_a_category() {
        let restaurants = canonical_category("Restaurants");
        let subscriptions = canonical_category("Subscription");
        assert!(budget_covers("Food", &restaurants));
        assert!(budget_covers(" food ", &canonical_category("Food")));
        assert!(!budget_covers("Groceries", &restaurants));
        assert!(budget_covers("Subscription", &subscriptions));
        assert!(!budget_covers("Bills", &restaurants));
        assert!(budget_covers("Bills", &subscriptions));
        assert!(budget_covers(
            "Pet supplies",
            &canonical_category("pet supplies")
        ));
    }

    async fn ledger(rows: &[(&str, f64, &str, &str, &str)]) -> SqlitePool {
        let pool = sqlx::sqlite::SqlitePoolOptions::new()
            .max_connections(1)
            .connect("sqlite::memory:")
            .await
            .unwrap();
        sqlx::query(
            "CREATE TABLE financial_ledger (id TEXT, timestamp TEXT, amount REAL, currency TEXT,
             institution TEXT, merchant TEXT, category TEXT, source_type TEXT)",
        )
        .execute(&pool)
        .await
        .unwrap();
        for (i, (timestamp, amount, institution, category, source)) in rows.iter().enumerate() {
            sqlx::query("INSERT INTO financial_ledger VALUES (?, ?, ?, 'CAD', ?, 'm', ?, ?)")
                .bind(i.to_string())
                .bind(timestamp)
                .bind(amount)
                .bind(institution)
                .bind(category)
                .bind(source)
                .execute(&pool)
                .await
                .unwrap();
        }
        pool
    }

    #[tokio::test]
    async fn email_rows_covered_by_a_statement_are_left_out() {
        let interac = "Bank <catch@payments.interac.ca>";
        let pool = ledger(&[
            (
                "2026-05-10T12:00:00+00:00",
                -400.0,
                "Wealthsimple:X",
                "Transfer",
                "CSV_IMPORT",
            ),
            // Same transfer seen in email two days later, with an unreliable currency guess.
            (
                "2026-05-12T09:00:00+00:00",
                400.0,
                interac,
                "Other",
                "EMAIL_STREAM",
            ),
            // Same amount but outside the window: kept.
            (
                "2026-05-20T09:00:00+00:00",
                400.0,
                interac,
                "Other",
                "EMAIL_STREAM",
            ),
            // A receipt with no statement row: kept.
            (
                "2026-05-11T09:00:00+00:00",
                40.56,
                "Uber <noreply@uber.com>",
                "Food",
                "EMAIL_STREAM",
            ),
        ])
        .await;
        let start = "2026-05-01T00:00:00Z".parse().unwrap();
        let end = "2026-06-01T00:00:00Z".parse().unwrap();
        let rows = effective_ledger_entries(&pool, start, end).await.unwrap();
        let ids: Vec<&str> = rows.iter().map(|r| r.id.as_str()).collect();
        assert_eq!(ids, ["2", "3", "0"]);
        assert_eq!(rows[0].category, "Transfer");
        assert_eq!(rows[1].category, "Food and drink");
    }

    #[tokio::test]
    async fn window_is_half_open() {
        let pool = ledger(&[
            (
                "2026-05-01T00:00:00+00:00",
                -1.0,
                "x",
                "Coffee",
                "CSV_IMPORT",
            ),
            (
                "2026-06-01T00:00:00+00:00",
                -2.0,
                "x",
                "Coffee",
                "CSV_IMPORT",
            ),
        ])
        .await;
        let start = "2026-05-01T00:00:00Z".parse().unwrap();
        let end = "2026-06-01T00:00:00Z".parse().unwrap();
        let rows = effective_ledger_entries(&pool, start, end).await.unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].id, "0");
    }
}
