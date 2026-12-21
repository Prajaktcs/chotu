//! Fixed finance category taxonomy and the effective ledger every spending report reads.
//!
//! Raw ledger categories come from bank CSVs and from email triage, and the two vocabularies
//! differ ("Restaurants" vs "Food", "Subscriptions" vs "Subscription"). [`classify`] maps any raw
//! category to one canonical category inside a fixed group. Canonical names map to themselves,
//! so classifying twice is harmless. Budgets name either a group or a category.

use chrono::{DateTime, Utc};
use sqlx::SqlitePool;

use crate::finance_accounts::FinanceScope;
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

/// Email rows a bank statement already covers: same absolute amount, within this many days.
/// Email-extracted currencies are unreliable, so the currency is not compared.
pub const EMAIL_MATCH_WINDOW_DAYS: f64 = 3.0;

/// One ledger row as a reader sees it: the member's edits applied over the import.
#[derive(Debug, Clone)]
pub struct ScopedTransaction {
    /// Category and merchant are the effective ones (an edit wins over the import).
    pub entry: FinancialLedgerEntry,
    pub notes: Option<String>,
    pub hidden: bool,
}

#[derive(sqlx::FromRow)]
struct ScopedRow {
    id: String,
    timestamp: DateTime<Utc>,
    amount: f64,
    currency: String,
    institution: String,
    merchant: String,
    category: String,
    source_type: String,
    override_category: Option<String>,
    override_merchant: Option<String>,
    notes: Option<String>,
    hidden: bool,
}

impl From<ScopedRow> for ScopedTransaction {
    fn from(row: ScopedRow) -> Self {
        // An edited category is already canonical; only imported ones are classified.
        let category = row
            .override_category
            .unwrap_or_else(|| classify(&row.category, &row.source_type, &row.institution).name);
        Self {
            entry: FinancialLedgerEntry {
                id: row.id,
                timestamp: row.timestamp,
                amount: row.amount,
                currency: row.currency,
                institution: row.institution,
                merchant: row.override_merchant.unwrap_or(row.merchant),
                category,
                source_type: row.source_type,
            },
            notes: row.notes,
            hidden: row.hidden,
        }
    }
}

/// Ledger rows `scope` may see, newest first. `window` limits them to `[start, end)` and `id`
/// to one row. Email-triage rows that a bank statement row already covers are left out, so a
/// transfer or purchase is never counted twice; the statement match ignores scope, since it's
/// the same transaction, counted once under the account that made it. Hidden rows are left
/// out unless `include_hidden`.
async fn scoped_rows<'e>(
    db: impl sqlx::Executor<'e, Database = sqlx::Sqlite>,
    scope: &FinanceScope,
    window: Option<(DateTime<Utc>, DateTime<Utc>)>,
    id: Option<&str>,
    include_hidden: bool,
) -> Result<Vec<ScopedTransaction>, sqlx::Error> {
    let (member, sees_unlinked) = scope.filter_binds();
    let (start, end) = window
        .map(|(start, end)| (Some(start.to_rfc3339()), Some(end.to_rfc3339())))
        .unwrap_or((None, None));
    let rows: Vec<ScopedRow> = sqlx::query_as(
        "SELECT l.id, l.timestamp, l.amount, l.currency, l.institution, l.merchant, \
                l.category, l.source_type, o.category AS override_category, \
                o.merchant AS override_merchant, o.notes, COALESCE(o.hidden, 0) AS hidden \
         FROM financial_ledger l \
         LEFT JOIN finance_txn_overrides o ON o.ledger_id = l.id \
         WHERE (?1 IS NULL OR julianday(l.timestamp) >= julianday(?1)) \
           AND (?2 IS NULL OR julianday(l.timestamp) < julianday(?2)) \
           AND (?3 IS NULL OR l.id = ?3) \
           AND (?4 OR COALESCE(o.hidden, 0) = 0) \
           AND NOT (l.source_type = 'EMAIL_STREAM' AND EXISTS ( \
               SELECT 1 FROM financial_ledger c \
               WHERE c.source_type IN ('CSV_IMPORT','PLAID') \
                 AND abs(abs(c.amount) - abs(l.amount)) < 0.005 \
                 AND abs(julianday(c.timestamp) - julianday(l.timestamp)) <= ?5)) \
           AND ((l.source_type IN ('CSV_IMPORT','PLAID') AND EXISTS ( \
                   SELECT 1 FROM finance_accounts a WHERE a.id = l.institution \
                     AND (a.owner = 'joint' OR lower(a.owner) = lower(?6)))) \
                OR (l.source_type NOT IN ('CSV_IMPORT','PLAID') AND ?7)) \
         ORDER BY l.timestamp DESC, l.id",
    )
    .bind(start)
    .bind(end)
    .bind(id)
    .bind(include_hidden)
    .bind(EMAIL_MATCH_WINDOW_DAYS)
    .bind(member)
    .bind(sees_unlinked)
    .fetch_all(db)
    .await?;
    Ok(rows.into_iter().map(ScopedTransaction::from).collect())
}

/// The effective ledger in `[start, end)` that `scope` may see: canonical categories, member
/// edits applied, hidden rows and statement-covered email rows left out. Every report reads it.
pub async fn effective_ledger_entries(
    pool: &SqlitePool,
    start: DateTime<Utc>,
    end: DateTime<Utc>,
    scope: &FinanceScope,
) -> Result<Vec<FinancialLedgerEntry>, sqlx::Error> {
    Ok(scoped_rows(pool, scope, Some((start, end)), None, false)
        .await?
        .into_iter()
        .map(|row| row.entry)
        .collect())
}

/// Rows in `[start, end)` that `scope` may see, with notes and hidden flags, for listing.
pub async fn scoped_transactions(
    pool: &SqlitePool,
    start: DateTime<Utc>,
    end: DateTime<Utc>,
    scope: &FinanceScope,
    include_hidden: bool,
) -> Result<Vec<ScopedTransaction>, sqlx::Error> {
    scoped_rows(pool, scope, Some((start, end)), None, include_hidden).await
}

/// One row `scope` may see (hidden or not), or `None`, so a caller can't tell a row outside
/// its scope from one that doesn't exist.
pub async fn scoped_transaction(
    pool: &SqlitePool,
    id: &str,
    scope: &FinanceScope,
) -> Result<Option<ScopedTransaction>, sqlx::Error> {
    Ok(scoped_rows(pool, scope, None, Some(id), true)
        .await?
        .into_iter()
        .next())
}

/// A member's edit to one row. `None` leaves a field as it is; `Some(None)` resets it to the
/// imported value (or clears notes, or un-hides).
#[derive(Debug, Default, Clone, PartialEq)]
pub struct TransactionEdit {
    pub category: Option<Option<String>>,
    pub merchant: Option<Option<String>>,
    pub notes: Option<Option<String>>,
    pub hidden: Option<bool>,
}

/// The canonical category named `name`, if the taxonomy knows it (names and aliases match
/// ignoring case). Edits may only pick a known category.
pub fn known_category(name: &str) -> Option<FinanceCategory> {
    let key = name.trim().to_lowercase();
    TAXONOMY
        .iter()
        .find(|(canonical, _, _, aliases)| {
            canonical.to_lowercase() == key || (!key.is_empty() && aliases.contains(&key.as_str()))
        })
        .map(|(name, group, kind, _)| self::canonical(name, group, *kind))
}

/// Every canonical category, in taxonomy order, for pickers.
pub fn all_categories() -> Vec<FinanceCategory> {
    TAXONOMY
        .iter()
        .map(|(name, group, kind, _)| canonical(name, group, *kind))
        .collect()
}

/// Apply `edit` to row `id` as `member`, if `scope` may see it. Returns the updated row, or
/// `None` when the row is outside the scope or doesn't exist. Edits never touch the ledger.
pub async fn edit_transaction(
    pool: &SqlitePool,
    id: &str,
    scope: &FinanceScope,
    member: &str,
    edit: &TransactionEdit,
) -> Result<Option<ScopedTransaction>, sqlx::Error> {
    let mut tx = pool.begin_with("BEGIN IMMEDIATE").await?;
    if scoped_rows(&mut *tx, scope, None, Some(id), true)
        .await?
        .is_empty()
    {
        return Ok(None);
    }
    type Current = (Option<String>, Option<String>, Option<String>, bool);
    let current: Current = sqlx::query_as(
        "SELECT category, merchant, notes, hidden = 1 FROM finance_txn_overrides WHERE ledger_id = ?",
    )
    .bind(id)
    .fetch_optional(&mut *tx)
    .await?
    .unwrap_or((None, None, None, false));
    let pick = |change: &Option<Option<String>>, old: Option<String>| match change {
        Some(new) => new.clone(),
        None => old,
    };
    let category = pick(&edit.category, current.0);
    let merchant = pick(&edit.merchant, current.1);
    let notes = pick(&edit.notes, current.2);
    let hidden = edit.hidden.unwrap_or(current.3);
    if category.is_none() && merchant.is_none() && notes.is_none() && !hidden {
        sqlx::query("DELETE FROM finance_txn_overrides WHERE ledger_id = ?")
            .bind(id)
            .execute(&mut *tx)
            .await?;
    } else {
        sqlx::query(
            "INSERT INTO finance_txn_overrides \
                 (ledger_id, category, merchant, notes, hidden, updated_by, updated_at) \
             VALUES (?, ?, ?, ?, ?, ?, ?) \
             ON CONFLICT(ledger_id) DO UPDATE SET category = excluded.category, \
                 merchant = excluded.merchant, notes = excluded.notes, hidden = excluded.hidden, \
                 updated_by = excluded.updated_by, updated_at = excluded.updated_at",
        )
        .bind(id)
        .bind(&category)
        .bind(&merchant)
        .bind(&notes)
        .bind(hidden)
        .bind(member)
        .bind(Utc::now().to_rfc3339())
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await?;
    scoped_transaction(pool, id, scope).await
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

    fn alex() -> FinanceScope {
        FinanceScope::Member {
            id: "alex".into(),
            owns_mailbox: true,
        }
    }

    #[tokio::test]
    async fn each_scope_sees_only_its_accounts() {
        let day = "2026-05-10T12:00:00+00:00";
        let pool = ledger(&[
            (day, -1.0, "Wealthsimple:X", "Coffee", "CSV_IMPORT"),
            (day, -2.0, "Bank:sam", "Coffee", "CSV_IMPORT"),
            (day, -3.0, "Bank:joint", "Coffee", "CSV_IMPORT"),
            (day, -6.0, "Bank:sam", "Coffee", "PLAID"),
            (day, -4.0, "Bank:unowned", "Coffee", "CSV_IMPORT"),
            (day, 5.0, "Shop <a@shop.example>", "Food", "EMAIL_STREAM"),
        ])
        .await;
        let start = "2026-05-01T00:00:00Z".parse().unwrap();
        let end = "2026-06-01T00:00:00Z".parse().unwrap();
        let sam = FinanceScope::Member {
            id: "SAM".into(),
            owns_mailbox: false,
        };
        for (scope, expected) in [
            (alex(), vec![-3.0, -1.0, 5.0]),
            (sam, vec![-6.0, -3.0, -2.0]),
            (FinanceScope::Joint, vec![-3.0]),
        ] {
            let mut amounts: Vec<f64> = effective_ledger_entries(&pool, start, end, &scope)
                .await
                .unwrap()
                .iter()
                .map(|r| r.amount)
                .collect();
            amounts.sort_by(f64::total_cmp);
            assert_eq!(amounts, expected, "{scope:?}");
        }
    }

    async fn ledger(rows: &[(&str, f64, &str, &str, &str)]) -> SqlitePool {
        let pool = sqlx::sqlite::SqlitePoolOptions::new()
            .max_connections(1)
            .connect("sqlite::memory:")
            .await
            .unwrap();
        sqlx::raw_sql(
            "CREATE TABLE financial_ledger (id TEXT, timestamp TEXT, amount REAL, currency TEXT,
             institution TEXT, merchant TEXT, category TEXT, source_type TEXT);
             CREATE TABLE finance_accounts (id TEXT PRIMARY KEY, owner TEXT);
             CREATE TABLE finance_txn_overrides (ledger_id TEXT PRIMARY KEY, category TEXT,
                 merchant TEXT, notes TEXT, hidden INTEGER NOT NULL DEFAULT 0,
                 updated_by TEXT NOT NULL, updated_at TEXT NOT NULL);
             INSERT INTO finance_accounts VALUES ('Wealthsimple:X', 'alex'), ('x', 'alex'),
                 ('Bank:sam', 'sam'), ('Bank:joint', 'joint'), ('Bank:unowned', NULL);",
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
        let rows = effective_ledger_entries(&pool, start, end, &alex())
            .await
            .unwrap();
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
        let rows = effective_ledger_entries(&pool, start, end, &alex())
            .await
            .unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].id, "0");
    }

    #[tokio::test]
    async fn edits_win_over_imports_and_stay_in_scope() {
        let interac = "Bank <catch@payments.interac.ca>";
        let day = "2026-05-10T12:00:00+00:00";
        let pool = ledger(&[
            (day, -12.0, "Wealthsimple:X", "Uncategorized", "CSV_IMPORT"),
            (day, 50.0, interac, "Other", "EMAIL_STREAM"),
            (day, -2.0, "Bank:sam", "Coffee", "CSV_IMPORT"),
        ])
        .await;
        let start = "2026-05-01T00:00:00Z".parse().unwrap();
        let end = "2026-06-01T00:00:00Z".parse().unwrap();
        let edit = |category: &str| TransactionEdit {
            category: Some(Some(category.to_string())),
            merchant: Some(Some("Corner cafe".into())),
            notes: Some(Some("with friends".into())),
            ..TransactionEdit::default()
        };

        let row = edit_transaction(&pool, "0", &alex(), "alex", &edit("Coffee"))
            .await
            .unwrap()
            .unwrap();
        assert_eq!(
            (row.entry.category.as_str(), row.entry.merchant.as_str()),
            ("Coffee", "Corner cafe")
        );
        assert_eq!(row.notes.as_deref(), Some("with friends"));
        // An edited category is kept as chosen, even on an Interac email.
        let paid = edit_transaction(&pool, "1", &alex(), "alex", &edit("Restaurants"))
            .await
            .unwrap()
            .unwrap();
        assert_eq!(paid.entry.category, "Restaurants");
        // Someone else's row reads as missing, and stays unedited.
        assert!(
            edit_transaction(&pool, "2", &alex(), "alex", &edit("Travel"))
                .await
                .unwrap()
                .is_none()
        );
        assert!(
            edit_transaction(&pool, "nope", &alex(), "alex", &edit("Travel"))
                .await
                .unwrap()
                .is_none()
        );

        let hide = TransactionEdit {
            hidden: Some(true),
            ..TransactionEdit::default()
        };
        edit_transaction(&pool, "0", &alex(), "alex", &hide)
            .await
            .unwrap()
            .unwrap();
        let effective = effective_ledger_entries(&pool, start, end, &alex())
            .await
            .unwrap();
        assert_eq!(
            effective.iter().map(|r| r.id.as_str()).collect::<Vec<_>>(),
            ["1"]
        );
        let listed = scoped_transactions(&pool, start, end, &alex(), true)
            .await
            .unwrap();
        assert!(listed.iter().any(|r| r.entry.id == "0" && r.hidden));

        // Resetting every field removes the edit entirely.
        let reset = TransactionEdit {
            category: Some(None),
            merchant: Some(None),
            notes: Some(None),
            hidden: Some(false),
        };
        let row = edit_transaction(&pool, "0", &alex(), "alex", &reset)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(
            (
                row.entry.category.as_str(),
                row.entry.merchant.as_str(),
                row.hidden
            ),
            (UNCATEGORIZED, "m", false)
        );
        let left: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM finance_txn_overrides")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(left, 1);
    }

    #[test]
    fn only_known_categories_can_be_chosen() {
        assert_eq!(
            known_category("subscription").unwrap().name,
            "Subscriptions"
        );
        assert_eq!(known_category(" coffee ").unwrap().group, "Food");
        assert!(known_category("Pet supplies").is_none());
        assert!(known_category("").is_none());
        assert_eq!(all_categories().len(), TAXONOMY.len());
    }
}
