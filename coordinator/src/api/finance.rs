//! Finance endpoints: the chosen profile's accounts, transactions, edits and
//! monthly overview. Every read is scoped like Signal's DM replies: the
//! member's own accounts plus joint ones (see `docs/finance-spec.md`). A row
//! outside that scope reads as `404`, so a response never confirms that
//! someone else's account or transaction exists.

use super::idempotency::Idempotency;
use super::workout::member_id;
use super::{ApiError, Caller};
use axum::extract::rejection::{JsonRejection, QueryRejection};
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use chotu_common::finance_accounts::FinanceScope;
use chotu_common::finance_category::{
    all_categories, canonical_category, edit_transaction, is_group, known_category,
    scoped_transactions, CategoryKind, FinanceCategory, ScopedTransaction, TransactionEdit,
};
use chotu_common::{
    civil_day_bounds_utc, civil_month_bounds_utc, compute_budget_progress, expense_contribution,
    fetch_exchange_rates, AppConfig,
};
use chrono::{Duration, NaiveDate, Utc};
use serde::{Deserialize, Deserializer, Serialize};
use sqlx::SqlitePool;
use std::sync::Arc;

#[cfg(test)]
#[path = "fixtures/finance.rs"]
pub(super) mod fixture_examples;

/// Longest `/transactions` range, as the other trend and history endpoints.
const MAX_RANGE_DAYS: i64 = 90;
const DEFAULT_RANGE_DAYS: i64 = 30;
const MAX_MERCHANT_CHARS: usize = 100;
const MAX_NOTES_CHARS: usize = 500;

fn scope(config: &AppConfig, caller: Caller) -> Result<(String, FinanceScope), ApiError> {
    let member = member_id(caller)?;
    let scope = FinanceScope::for_member(config, &member);
    Ok((member, scope))
}

fn rejected(message: impl ToString) -> ApiError {
    ApiError::Rejected(StatusCode::UNPROCESSABLE_ENTITY, message.to_string())
}

fn not_found() -> ApiError {
    ApiError::Rejected(StatusCode::NOT_FOUND, "transaction not found".into())
}

fn internal(error: impl std::fmt::Debug) -> ApiError {
    eprintln!("api_finance failed: {error:?}");
    ApiError::Internal
}

fn today(config: &AppConfig) -> NaiveDate {
    Utc::now().with_timezone(&config.resolved_tz()).date_naive()
}

fn parse_date(raw: &str) -> Result<NaiveDate, ApiError> {
    NaiveDate::parse_from_str(raw.trim(), "%Y-%m-%d")
        .map_err(|_| rejected("date must be YYYY-MM-DD"))
}

fn kind_name(kind: CategoryKind) -> &'static str {
    match kind {
        CategoryKind::Expense => "expense",
        CategoryKind::Income => "income",
        CategoryKind::Transfer => "transfer",
        CategoryKind::Investment => "investment",
    }
}

/// `GET /v1/finance/categories`: the fixed taxonomy, for the category picker.
#[derive(Debug, Serialize)]
pub(super) struct CategoriesResponse {
    categories: Vec<CategoryBody>,
}

#[derive(Debug, Serialize)]
struct CategoryBody {
    name: String,
    group: &'static str,
    kind: &'static str,
}

impl From<FinanceCategory> for CategoryBody {
    fn from(category: FinanceCategory) -> Self {
        Self {
            name: category.name,
            group: category.group,
            kind: kind_name(category.kind),
        }
    }
}

pub(super) async fn get_categories(caller: Caller) -> Result<Json<CategoriesResponse>, ApiError> {
    member_id(caller)?;
    Ok(Json(CategoriesResponse {
        categories: all_categories().into_iter().map(Into::into).collect(),
    }))
}

/// `GET /v1/finance/accounts`: the caller's accounts and joint ones.
#[derive(Debug, Serialize)]
pub(super) struct AccountsResponse {
    accounts: Vec<AccountBody>,
}

#[derive(Debug, Serialize, sqlx::FromRow)]
struct AccountBody {
    id: String,
    institution: String,
    name: String,
    /// chequing, savings, credit, investment or loan; null until known.
    #[sqlx(rename = "account_type")]
    r#type: Option<String>,
    /// The member ID or `joint`.
    owner: String,
    /// When a CSV for this account was last imported (RFC 3339), if ever.
    last_import_at: Option<String>,
    /// The newest transaction's timestamp (RFC 3339), if any.
    last_transaction_at: Option<String>,
}

pub(super) async fn get_accounts(
    caller: Caller,
    State(pool): State<SqlitePool>,
    State(config): State<Arc<AppConfig>>,
) -> Result<Json<AccountsResponse>, ApiError> {
    let (member, _) = scope(&config, caller)?;
    let accounts = sqlx::query_as(
        "SELECT a.id, a.institution, a.name, a.account_type, a.owner, \
             (SELECT MAX(i.finished_at) FROM finance_import_accounts ia \
                JOIN finance_imports i ON i.id = ia.import_id \
              WHERE ia.account_id = a.id AND i.status = 'imported') AS last_import_at, \
             (SELECT MAX(l.timestamp) FROM financial_ledger l \
              WHERE l.institution = a.id AND l.source_type IN ('CSV_IMPORT','PLAID')) AS last_transaction_at \
         FROM finance_accounts a \
         WHERE a.hidden = 0 AND (a.owner = 'joint' OR lower(a.owner) = lower(?)) \
         ORDER BY a.owner = 'joint', a.institution, a.name",
    )
    .bind(&member)
    .fetch_all(&pool)
    .await
    .map_err(internal)?;
    Ok(Json(AccountsResponse { accounts }))
}

/// One transaction as the app shows it.
#[derive(Debug, Serialize)]
struct TransactionBody {
    id: String,
    /// The household-timezone day.
    date: String,
    timestamp: String,
    /// Signed cash flow in `currency`: negative is money out.
    amount: f64,
    currency: String,
    merchant: String,
    category: String,
    group: &'static str,
    kind: &'static str,
    /// The account ID for statement rows; null for email and receipt rows.
    #[serde(skip_serializing_if = "Option::is_none")]
    account: Option<String>,
    /// `statement`, `email` (not yet on a statement) or `receipt`.
    source: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    notes: Option<String>,
    hidden: bool,
}

fn transaction_body(config: &AppConfig, row: ScopedTransaction) -> TransactionBody {
    let entry = row.entry;
    let category = canonical_category(&entry.category);
    let statement = chotu_common::ledger::is_statement(&entry.source_type);
    // CSV rows are signed cash flow; email and receipt rows store spending as positive.
    let amount = if statement {
        entry.amount
    } else if category.kind == CategoryKind::Income {
        entry.amount.abs()
    } else {
        -entry.amount.abs()
    };
    TransactionBody {
        id: entry.id,
        date: entry
            .timestamp
            .with_timezone(&config.resolved_tz())
            .date_naive()
            .to_string(),
        timestamp: entry.timestamp.to_rfc3339(),
        amount,
        currency: entry.currency,
        merchant: entry.merchant,
        group: category.group,
        kind: kind_name(category.kind),
        category: category.name,
        account: statement.then_some(entry.institution),
        source: match entry.source_type.as_str() {
            "CSV_IMPORT" | "PLAID" => "statement",
            "EMAIL_STREAM" => "email",
            _ => "receipt",
        },
        notes: row.notes,
        hidden: row.hidden,
    }
}

/// `GET /v1/finance/transactions?from=&to=&account=&category=&q=&hidden=`
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct TransactionsQuery {
    from: Option<String>,
    to: Option<String>,
    account: Option<String>,
    /// A category or a group name.
    category: Option<String>,
    /// Text the merchant contains, ignoring case.
    q: Option<String>,
    /// Include hidden rows.
    #[serde(default)]
    hidden: bool,
}

#[derive(Debug, Serialize)]
pub(super) struct TransactionsResponse {
    from: String,
    to: String,
    transactions: Vec<TransactionBody>,
}

pub(super) async fn get_transactions(
    caller: Caller,
    State(pool): State<SqlitePool>,
    State(config): State<Arc<AppConfig>>,
    query: Result<Query<TransactionsQuery>, QueryRejection>,
) -> Result<Json<TransactionsResponse>, ApiError> {
    let (_, scope) = scope(&config, caller)?;
    let Query(query) = query?;
    let to = match query.to.as_deref() {
        Some(to) => parse_date(to)?,
        None => today(&config),
    };
    let from = match query.from.as_deref() {
        Some(from) => parse_date(from)?,
        None => to - Duration::days(DEFAULT_RANGE_DAYS - 1),
    };
    if from > to || (to - from).num_days() >= MAX_RANGE_DAYS {
        return Err(rejected(format!(
            "from must be on or before to, at most {MAX_RANGE_DAYS} days"
        )));
    }
    let tz = config.resolved_tz();
    let (start, _) = civil_day_bounds_utc(&from.to_string(), tz).map_err(internal)?;
    let (_, end) = civil_day_bounds_utc(&to.to_string(), tz).map_err(internal)?;
    let rows = scoped_transactions(&pool, start, end, &scope, query.hidden)
        .await
        .map_err(internal)?;
    let needle = query.q.as_deref().map(str::trim).filter(|q| !q.is_empty());
    let needle = needle.map(str::to_lowercase);
    let category = query
        .category
        .as_deref()
        .map(str::trim)
        .filter(|c| !c.is_empty());
    let transactions = rows
        .into_iter()
        .map(|row| transaction_body(&config, row))
        .filter(|row| {
            query
                .account
                .as_ref()
                .is_none_or(|a| row.account.as_ref() == Some(a))
        })
        .filter(|row| {
            category.is_none_or(|c| {
                if is_group(c) {
                    row.group.eq_ignore_ascii_case(c)
                } else {
                    row.category
                        .eq_ignore_ascii_case(&canonical_category(c).name)
                }
            })
        })
        .filter(|row| {
            needle
                .as_ref()
                .is_none_or(|q| row.merchant.to_lowercase().contains(q.as_str()))
        })
        .collect();
    Ok(Json(TransactionsResponse {
        from: from.to_string(),
        to: to.to_string(),
        transactions,
    }))
}

/// A field that distinguishes "absent" (leave it) from `null` (reset it).
fn present<'de, D: Deserializer<'de>>(d: D) -> Result<Option<Option<String>>, D::Error> {
    Option::<String>::deserialize(d).map(Some)
}

/// `PATCH /v1/finance/transactions/{id}`. Absent fields are left as they are;
/// `null` resets category or merchant to the imported value and clears notes.
#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct EditRequest {
    #[serde(
        default,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    category: Option<Option<String>>,
    #[serde(
        default,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    merchant: Option<Option<String>>,
    #[serde(
        default,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    notes: Option<Option<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    hidden: Option<bool>,
}

fn validate_edit(body: EditRequest) -> Result<TransactionEdit, ApiError> {
    let category = match body.category {
        Some(Some(name)) => Some(Some(
            known_category(&name)
                .ok_or_else(|| rejected(format!("unknown category {name:?}")))?
                .name,
        )),
        other => other,
    };
    let text = |value: Option<Option<String>>, label: &str, max: usize| match value {
        Some(Some(raw)) => {
            let trimmed = raw.trim().to_string();
            if trimmed.chars().count() > max {
                Err(rejected(format!(
                    "{label} must be at most {max} characters"
                )))
            } else {
                // Blank text resets, like null.
                Ok(Some((!trimmed.is_empty()).then_some(trimmed)))
            }
        }
        other => Ok(other),
    };
    let edit = TransactionEdit {
        category,
        merchant: text(body.merchant, "merchant", MAX_MERCHANT_CHARS)?,
        notes: text(body.notes, "notes", MAX_NOTES_CHARS)?,
        hidden: body.hidden,
    };
    if edit == TransactionEdit::default() {
        return Err(rejected(
            "send at least one of category, merchant, notes, hidden",
        ));
    }
    Ok(edit)
}

pub(super) async fn patch_transaction(
    idempotency: Idempotency,
    caller: Caller,
    State(pool): State<SqlitePool>,
    State(config): State<Arc<AppConfig>>,
    Path(id): Path<String>,
    body: Result<Json<EditRequest>, JsonRejection>,
) -> Result<Response, ApiError> {
    let (member, scope) = scope(&config, caller)?;
    let Json(body) = body?;
    let edit = validate_edit(body)?;
    Ok(idempotency
        .run(async move {
            let result: Result<_, ApiError> = async {
                let row = edit_transaction(&pool, &id, &scope, &member, &edit)
                    .await
                    .map_err(internal)?
                    .ok_or_else(not_found)?;
                Ok(Json(transaction_body(&config, row)))
            }
            .await;
            result.into_response()
        })
        .await)
}

/// `GET /v1/finance/overview?month=YYYY-MM`: the month's cash flow, spending
/// by group and budget progress, in the base currency.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct OverviewQuery {
    month: Option<String>,
}

#[derive(Debug, Serialize)]
pub(super) struct OverviewResponse {
    month: String,
    currency: String,
    income: f64,
    spending: f64,
    /// Income minus spending.
    net: f64,
    /// Spending per group, largest first.
    spending_by_group: Vec<GroupSpendBody>,
    budgets: Vec<BudgetBody>,
}

#[derive(Debug, Serialize)]
struct GroupSpendBody {
    group: &'static str,
    amount: f64,
}

#[derive(Debug, Serialize)]
struct BudgetBody {
    /// The group or category the budget names.
    category: String,
    spent: f64,
    limit: f64,
    pct: f64,
}

fn round2(value: f64) -> f64 {
    (value * 100.0).round() / 100.0
}

pub(super) async fn get_overview(
    caller: Caller,
    State(pool): State<SqlitePool>,
    State(config): State<Arc<AppConfig>>,
    query: Result<Query<OverviewQuery>, QueryRejection>,
) -> Result<Json<OverviewResponse>, ApiError> {
    let (_, scope) = scope(&config, caller)?;
    let Query(query) = query?;
    let month = match query.month {
        Some(month) => month.trim().to_string(),
        None => today(&config).format("%Y-%m").to_string(),
    };
    let (start, end) = civil_month_bounds_utc(&month, config.resolved_tz())
        .map_err(|_| rejected("month must be YYYY-MM"))?;
    let base = config.currency().to_string();
    let rows = scoped_transactions(&pool, start, end, &scope, false)
        .await
        .map_err(internal)?;
    // Rates come from the network; skip the call when every row is already in base.
    let rates = if rows
        .iter()
        .all(|row| row.entry.currency.eq_ignore_ascii_case(&base))
    {
        Default::default()
    } else {
        fetch_exchange_rates(&base).await
    };
    let (mut income, mut spending) = (0.0, 0.0);
    let mut by_group: Vec<GroupSpendBody> = Vec::new();
    for row in rows {
        let entry = row.entry;
        let category = canonical_category(&entry.category);
        let amount = config.convert_to_base(entry.amount, &entry.currency, &rates);
        match category.kind {
            CategoryKind::Income => income += amount.abs(),
            CategoryKind::Expense => {
                let spend = expense_contribution(amount, &entry.source_type, &entry.category);
                spending += spend;
                match by_group.iter_mut().find(|g| g.group == category.group) {
                    Some(group) => group.amount += spend,
                    None => by_group.push(GroupSpendBody {
                        group: category.group,
                        amount: spend,
                    }),
                }
            }
            CategoryKind::Transfer | CategoryKind::Investment => {}
        }
    }
    by_group.retain(|g| g.amount.abs() >= 0.005);
    by_group
        .iter_mut()
        .for_each(|g| g.amount = round2(g.amount));
    by_group.sort_by(|a, b| b.amount.total_cmp(&a.amount));
    let budgets = compute_budget_progress(&pool, &config, &month, &scope)
        .await
        .map_err(internal)?
        .into_iter()
        .map(|row| BudgetBody {
            category: row.category,
            spent: round2(row.spent),
            limit: row.limit,
            pct: round2(row.pct),
        })
        .collect();
    Ok(Json(OverviewResponse {
        month,
        currency: base,
        income: round2(income),
        spending: round2(spending),
        net: round2(income - spending),
        spending_by_group: by_group,
        budgets,
    }))
}

#[cfg(test)]
mod tests {
    use super::super::idempotency::IDEMPOTENCY_KEY;
    use super::super::tests::{
        get_json, request, serve_router, test_pool, ALEX_PHONE, KITCHEN_IPAD,
    };
    use super::*;
    use reqwest::Method;
    use serde_json::{json, Value};

    async fn seed(pool: &SqlitePool, config: &AppConfig) -> String {
        let day = today(config).to_string();
        let noon = format!("{day}T12:00:00Z");
        sqlx::raw_sql(
            "INSERT INTO finance_accounts (id, institution, external_id, name, account_type, owner) VALUES
                 ('Bank:alex', 'Bank', 'alex', 'Alex card', 'credit', 'alex'),
                 ('Bank:jordan', 'Bank', 'jordan', 'Jordan card', 'credit', 'jordan'),
                 ('Bank:joint', 'Bank', 'joint', 'Joint chequing', 'chequing', 'joint'),
                 ('Bank:unowned', 'Bank', 'unowned', 'Unowned', NULL, NULL);",
        )
        .execute(pool)
        .await
        .unwrap();
        for (id, account, amount, merchant, category) in [
            ("a1", "Bank:alex", -12.5, "Cafe", "Coffee"),
            ("a2", "Bank:alex", 2000.0, "Employer", "Income"),
            ("j1", "Bank:jordan", -99.0, "Jordan secret shop", "Shopping"),
            ("s1", "Bank:joint", -60.0, "Grocer", "Groceries"),
            ("u1", "Bank:unowned", -5.0, "Nobody", "Coffee"),
        ] {
            sqlx::query(
                "INSERT INTO financial_ledger (id, timestamp, amount, currency, institution, merchant, category, source_type) \
                 VALUES (?, ?, ?, ?, ?, ?, ?, 'CSV_IMPORT')",
            )
            .bind(id)
            .bind(&noon)
            .bind(amount)
            .bind(config.currency())
            .bind(account)
            .bind(merchant)
            .bind(category)
            .execute(pool)
            .await
            .unwrap();
        }
        day
    }

    async fn patch(
        base: &str,
        token: &str,
        member: &str,
        id: &str,
        key: &str,
        body: Value,
    ) -> (u16, Value) {
        let response = request(
            &reqwest::Client::new(),
            Method::PATCH,
            format!("{base}/v1/finance/transactions/{id}"),
            Some(token),
            Some(member),
        )
        .header(IDEMPOTENCY_KEY, key)
        .json(&body)
        .send()
        .await
        .unwrap();
        (response.status().as_u16(), response.json().await.unwrap())
    }

    fn ids(body: &Value) -> Vec<String> {
        let mut ids: Vec<String> = body["transactions"]
            .as_array()
            .unwrap()
            .iter()
            .map(|t| t["id"].as_str().unwrap().to_string())
            .collect();
        ids.sort();
        ids
    }

    #[tokio::test]
    async fn each_profile_sees_only_its_own_and_joint_money() {
        let (_dir, pool) = test_pool().await;
        let config = crate::status::fixtures::config();
        seed(&pool, &config).await;
        let (_server, base) = serve_router(pool.clone(), config).await;

        let (status, body) = get_json(
            &base,
            "/v1/finance/accounts",
            Some(ALEX_PHONE),
            Some("alex"),
        )
        .await;
        assert_eq!(status, 200);
        let accounts: Vec<&str> = body["accounts"]
            .as_array()
            .unwrap()
            .iter()
            .map(|a| a["id"].as_str().unwrap())
            .collect();
        assert_eq!(accounts, ["Bank:alex", "Bank:joint"]);

        let (status, alex) = get_json(
            &base,
            "/v1/finance/transactions",
            Some(ALEX_PHONE),
            Some("alex"),
        )
        .await;
        assert_eq!(status, 200);
        assert_eq!(ids(&alex), ["a1", "a2", "s1"]);
        let cafe = alex["transactions"]
            .as_array()
            .unwrap()
            .iter()
            .find(|t| t["id"] == "a1")
            .unwrap();
        assert_eq!(
            (
                &cafe["amount"],
                &cafe["group"],
                &cafe["kind"],
                &cafe["source"]
            ),
            (
                &json!(-12.5),
                &json!("Food"),
                &json!("expense"),
                &json!("statement")
            )
        );
        let (_, jordan) = get_json(
            &base,
            "/v1/finance/transactions",
            Some(KITCHEN_IPAD),
            Some("jordan"),
        )
        .await;
        assert_eq!(ids(&jordan), ["j1", "s1"]);

        for (query, expected) in [
            ("?category=Food", vec!["a1", "s1"]),
            ("?category=coffee", vec!["a1"]),
            ("?q=GROC", vec!["s1"]),
            ("?account=Bank:alex", vec!["a1", "a2"]),
        ] {
            let (status, body) = get_json(
                &base,
                &format!("/v1/finance/transactions{query}"),
                Some(ALEX_PHONE),
                Some("alex"),
            )
            .await;
            assert_eq!(
                (status, ids(&body)),
                (
                    200,
                    expected.iter().map(|s| s.to_string()).collect::<Vec<_>>()
                ),
                "{query}"
            );
        }
        let (status, _) = get_json(
            &base,
            "/v1/finance/transactions?from=2026-01-01&to=2026-06-01",
            Some(ALEX_PHONE),
            Some("alex"),
        )
        .await;
        assert_eq!(status, 422);

        let (status, overview) = get_json(
            &base,
            "/v1/finance/overview",
            Some(ALEX_PHONE),
            Some("alex"),
        )
        .await;
        assert_eq!(status, 200);
        assert_eq!(
            (&overview["income"], &overview["spending"], &overview["net"]),
            (&json!(2000.0), &json!(72.5), &json!(1927.5))
        );
        assert_eq!(
            overview["spending_by_group"][0],
            json!({"group": "Food", "amount": 72.5})
        );
    }

    #[tokio::test]
    async fn edits_apply_to_visible_rows_only() {
        let (_dir, pool) = test_pool().await;
        let config = crate::status::fixtures::config();
        seed(&pool, &config).await;
        let (_server, base) = serve_router(pool.clone(), config).await;

        let edit =
            json!({"category": "restaurants", "merchant": " Corner cafe ", "notes": "lunch"});
        let (status, row) = patch(&base, ALEX_PHONE, "alex", "a1", "e1", edit.clone()).await;
        assert_eq!(status, 200);
        assert_eq!(
            (&row["category"], &row["merchant"], &row["notes"]),
            (
                &json!("Restaurants"),
                &json!("Corner cafe"),
                &json!("lunch")
            )
        );
        // Jordan's row and an unowned row read as missing.
        for id in ["j1", "u1", "missing"] {
            let (status, _) = patch(
                &base,
                ALEX_PHONE,
                "alex",
                id,
                &format!("x-{id}"),
                edit.clone(),
            )
            .await;
            assert_eq!(status, 404, "{id}");
        }
        for (body, key) in [
            (json!({"category": "Pet supplies"}), "bad1"),
            (json!({}), "bad2"),
            (json!({"amount": 1}), "bad3"),
        ] {
            let (status, _) = patch(&base, ALEX_PHONE, "alex", "a1", key, body.clone()).await;
            assert!(status == 422 || status == 400, "{body}: {status}");
        }

        // Hidden rows leave reports and the default list, but `hidden=true` shows them.
        let (status, row) = patch(
            &base,
            ALEX_PHONE,
            "alex",
            "s1",
            "h1",
            json!({"hidden": true}),
        )
        .await;
        assert_eq!((status, &row["hidden"]), (200, &json!(true)));
        let (_, list) = get_json(
            &base,
            "/v1/finance/transactions",
            Some(ALEX_PHONE),
            Some("alex"),
        )
        .await;
        assert_eq!(ids(&list), ["a1", "a2"]);
        let (_, all) = get_json(
            &base,
            "/v1/finance/transactions?hidden=true",
            Some(ALEX_PHONE),
            Some("alex"),
        )
        .await;
        assert_eq!(ids(&all), ["a1", "a2", "s1"]);
        // Jordan sees the joint row as hidden too: an edit belongs to the row.
        let (_, jordan) = get_json(
            &base,
            "/v1/finance/transactions",
            Some(KITCHEN_IPAD),
            Some("jordan"),
        )
        .await;
        assert_eq!(ids(&jordan), ["j1"]);

        // null resets to the imported values.
        let (status, row) = patch(
            &base,
            ALEX_PHONE,
            "alex",
            "a1",
            "r1",
            json!({"category": null, "merchant": null, "notes": null}),
        )
        .await;
        assert_eq!(status, 200);
        assert_eq!(
            (&row["category"], &row["merchant"]),
            (&json!("Coffee"), &json!("Cafe"))
        );
        assert!(row.get("notes").is_none());
    }
}
