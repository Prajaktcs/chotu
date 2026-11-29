//! Who owns each finance account, and which ledger rows a reader may see.

use crate::family::{mailbox_owner, AppConfig, JOINT_OWNER};
use sqlx::SqlitePool;

/// The ledger rows a reader may see.
///
/// A member sees their own accounts and joint ones. The member who owns the triaged mailbox
/// also sees rows with no account (email triage and receipts). The household group chat sees
/// joint accounts only, so a shared view never reveals a member's private spending. Accounts
/// with no owner are visible to nobody.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FinanceScope {
    Member { id: String, owns_mailbox: bool },
    Joint,
}

impl FinanceScope {
    /// The scope of `member_id`, matched to a configured member ignoring case.
    pub fn for_member(config: &AppConfig, member_id: &str) -> Self {
        let id = config
            .family
            .members
            .iter()
            .find(|m| m.id.eq_ignore_ascii_case(member_id))
            .map_or(member_id, |m| m.id.as_str())
            .to_string();
        let owns_mailbox = mailbox_owner(config).is_some_and(|m| m.id.eq_ignore_ascii_case(&id));
        Self::Member { id, owns_mailbox }
    }

    /// Stable name for this scope, used to send each budget alert once per scope.
    pub fn key(&self) -> String {
        match self {
            Self::Member { id, .. } => format!("member:{}", id.to_lowercase()),
            Self::Joint => JOINT_OWNER.to_string(),
        }
    }

    /// Bind values for the scope condition in `effective_ledger_entries`: the member id
    /// (NULL for the joint scope) and whether rows with no account are visible.
    pub(crate) fn filter_binds(&self) -> (Option<&str>, bool) {
        match self {
            Self::Member { id, owns_mailbox } => (Some(id.as_str()), *owns_mailbox),
            Self::Joint => (None, false),
        }
    }
}

/// Write the `finance.accounts` owners from config onto `finance_accounts`. Config wins for
/// every account it lists. Returns the listed account IDs that don't exist yet.
pub async fn apply_account_owners(
    pool: &SqlitePool,
    config: &AppConfig,
) -> Result<Vec<String>, sqlx::Error> {
    let Some(finance) = config.finance.as_ref() else {
        return Ok(Vec::new());
    };
    let mut missing = Vec::new();
    for (account, owner) in &finance.accounts {
        let owner = config
            .family
            .members
            .iter()
            .find(|m| m.id.eq_ignore_ascii_case(owner))
            .map_or(owner.as_str(), |m| m.id.as_str());
        let updated = sqlx::query("UPDATE finance_accounts SET owner = ? WHERE id = ?")
            .bind(owner)
            .bind(account)
            .execute(pool)
            .await?
            .rows_affected();
        if updated == 0 {
            missing.push(account.clone());
        }
    }
    Ok(missing)
}

/// Number of accounts nobody can see yet, because they have no owner.
pub async fn unowned_account_count(pool: &SqlitePool) -> Result<i64, sqlx::Error> {
    sqlx::query_scalar("SELECT COUNT(*) FROM finance_accounts WHERE owner IS NULL")
        .fetch_one(pool)
        .await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::family::FinanceConfig;

    #[tokio::test]
    async fn config_owners_win_and_unknown_accounts_are_reported() {
        let pool = SqlitePool::connect("sqlite::memory:").await.unwrap();
        sqlx::raw_sql(
            "CREATE TABLE finance_accounts (id TEXT PRIMARY KEY, owner TEXT);
             INSERT INTO finance_accounts VALUES ('Bank:1', NULL), ('Bank:2', 'alex'), ('Bank:3', NULL);",
        )
        .execute(&pool)
        .await
        .unwrap();
        let config = AppConfig {
            finance: Some(FinanceConfig {
                accounts: [
                    ("Bank:1".to_string(), "ALEX".to_string()),
                    ("Bank:2".to_string(), "joint".to_string()),
                    ("Bank:9".to_string(), "alex".to_string()),
                ]
                .into(),
            }),
            ..AppConfig::default()
        };

        let missing = apply_account_owners(&pool, &config).await.unwrap();

        assert_eq!(missing, vec!["Bank:9".to_string()]);
        let owners: Vec<(String, Option<String>)> =
            sqlx::query_as("SELECT id, owner FROM finance_accounts ORDER BY id")
                .fetch_all(&pool)
                .await
                .unwrap();
        assert_eq!(
            owners,
            vec![
                ("Bank:1".into(), Some("alex".into())),
                ("Bank:2".into(), Some("joint".into())),
                ("Bank:3".into(), None),
            ]
        );
        assert_eq!(unowned_account_count(&pool).await.unwrap(), 1);
    }

    #[test]
    fn scope_keys_are_stable() {
        let config = AppConfig::default();
        assert_eq!(
            FinanceScope::for_member(&config, "ALEX").key(),
            "member:alex"
        );
        assert_eq!(FinanceScope::Joint.key(), "joint");
    }
}
