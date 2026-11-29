use super::*;
use crate::api::fixtures::{example, Examples};

fn transaction(
    id: &str,
    amount: f64,
    merchant: &str,
    category: &str,
    source: &'static str,
) -> TransactionBody {
    let canonical = canonical_category(category);
    TransactionBody {
        id: id.into(),
        date: "2026-05-10".into(),
        timestamp: "2026-05-10T16:00:00+00:00".into(),
        amount,
        currency: "CAD".into(),
        merchant: merchant.into(),
        group: canonical.group,
        kind: kind_name(canonical.kind),
        category: canonical.name,
        account: (source == "statement").then(|| "Examplebank:card-1".into()),
        source,
        notes: None,
        hidden: false,
    }
}

pub(in crate::api) fn examples() -> Examples {
    let mut edited = transaction("txn-1", -12.5, "Corner cafe", "Coffee", "statement");
    edited.notes = Some("synthetic note".into());
    vec![
        example(
            "finance-categories",
            CategoriesResponse {
                categories: all_categories().into_iter().map(Into::into).collect(),
            },
        ),
        example(
            "finance-accounts",
            AccountsResponse {
                accounts: vec![
                    AccountBody {
                        id: "Examplebank:card-1".into(),
                        institution: "Examplebank".into(),
                        name: "Example card".into(),
                        r#type: Some("credit".into()),
                        owner: "example-member".into(),
                        last_import_at: Some("2026-05-12T14:00:00+00:00".into()),
                        last_transaction_at: Some("2026-05-10T16:00:00+00:00".into()),
                    },
                    AccountBody {
                        id: "Examplebank:chequing-1".into(),
                        institution: "Examplebank".into(),
                        name: "chequing-1".into(),
                        r#type: None,
                        owner: "joint".into(),
                        last_import_at: None,
                        last_transaction_at: None,
                    },
                ],
            },
        ),
        example(
            "finance-transactions",
            TransactionsResponse {
                from: "2026-04-11".into(),
                to: "2026-05-10".into(),
                transactions: vec![
                    transaction("txn-1", -12.5, "Example cafe", "Coffee", "statement"),
                    transaction("txn-2", 25.0, "Example refund", "Shopping", "statement"),
                    transaction("txn-3", -40.0, "Example grocer", "Food", "email"),
                    transaction("txn-4", 2000.0, "Example employer", "Income", "statement"),
                ],
            },
        ),
        example("finance-transaction", edited),
        example(
            "finance-transaction-edit-request",
            EditRequest {
                category: Some(Some("Coffee".into())),
                merchant: Some(Some("Corner cafe".into())),
                notes: Some(Some("synthetic note".into())),
                hidden: None,
            },
        ),
        example(
            "finance-transaction-reset-request",
            EditRequest {
                category: Some(None),
                merchant: Some(None),
                notes: None,
                hidden: Some(false),
            },
        ),
        example(
            "finance-overview",
            OverviewResponse {
                month: "2026-05".into(),
                currency: "CAD".into(),
                income: 2000.0,
                spending: 812.4,
                net: 1187.6,
                spending_by_group: vec![
                    GroupSpendBody {
                        group: "Food",
                        amount: 520.1,
                    },
                    GroupSpendBody {
                        group: "Shopping",
                        amount: 292.3,
                    },
                ],
                budgets: vec![BudgetBody {
                    category: "Food".into(),
                    spent: 520.1,
                    limit: 800.0,
                    pct: 65.01,
                }],
            },
        ),
    ]
}
