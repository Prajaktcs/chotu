-- One row per financial account a CSV statement identifies. The id is the account key every
-- CSV ledger row stores in financial_ledger.institution ("<Bank>:<account id>"), so CSV rows
-- join to their account without a new ledger column. Email-triage rows have no account.
-- Idempotent: Janitor also runs this file before importing into a standalone database.
CREATE TABLE IF NOT EXISTS finance_accounts (
    id TEXT PRIMARY KEY NOT NULL,           -- financial_ledger.institution (logical reference)
    institution TEXT NOT NULL,              -- bank name, e.g. Wealthsimple
    external_id TEXT NOT NULL,              -- the bank's account id or card label
    name TEXT NOT NULL,                     -- display name; defaults to external_id
    account_type TEXT CHECK (account_type IN ('chequing', 'savings', 'credit', 'investment', 'loan')),
    owner TEXT,                             -- member id, 'joint', or NULL until assigned
    hidden INTEGER NOT NULL DEFAULT 0 CHECK (hidden IN (0, 1)),
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ', 'now'))
);

INSERT OR IGNORE INTO finance_accounts (id, institution, external_id, name, account_type)
SELECT DISTINCT
    institution,
    substr(institution, 1, instr(institution, ':') - 1),
    substr(institution, instr(institution, ':') + 1),
    substr(institution, instr(institution, ':') + 1),
    CASE WHEN institution LIKE '%:credit-card' THEN 'credit' END
FROM financial_ledger
WHERE source_type = 'CSV_IMPORT' AND instr(institution, ':') > 1;

CREATE INDEX IF NOT EXISTS financial_ledger_institution ON financial_ledger(institution);
