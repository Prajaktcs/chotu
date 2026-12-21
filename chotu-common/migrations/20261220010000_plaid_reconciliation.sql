-- Keep provider identity after a statement supersedes a Plaid ledger row.
-- A CSV occurrence can satisfy only one Plaid occurrence. Standalone CSV
-- imports also run this migration, so all DDL must be idempotent.
CREATE TABLE IF NOT EXISTS plaid_account_links (
    plaid_account TEXT PRIMARY KEY NOT NULL,
    csv_account TEXT UNIQUE NOT NULL
);
CREATE TABLE IF NOT EXISTS plaid_occurrences (
    plaid_id TEXT PRIMARY KEY NOT NULL,
    plaid_account TEXT NOT NULL,
    posted TEXT NOT NULL,
    authorized TEXT,
    description TEXT NOT NULL,
    csv_id TEXT UNIQUE
);
CREATE INDEX IF NOT EXISTS plaid_occurrences_account ON plaid_occurrences(plaid_account);
CREATE TABLE IF NOT EXISTS csv_posting_dates (
    ledger_id TEXT NOT NULL,
    posted TEXT NOT NULL,
    PRIMARY KEY(ledger_id,posted)
);
-- Existing connections may have been synced before source reconciliation.
INSERT OR IGNORE INTO plaid_occurrences(plaid_id,plaid_account,posted,description)
SELECT id,institution,date(timestamp),merchant FROM financial_ledger WHERE source_type='PLAID';
