-- A member's edits to one ledger row. Importers never write here, so re-importing a
-- file can't undo an edit. NULL means "keep the imported value".
CREATE TABLE IF NOT EXISTS finance_txn_overrides (
    ledger_id TEXT PRIMARY KEY NOT NULL,
    category TEXT,
    merchant TEXT,
    notes TEXT,
    hidden INTEGER NOT NULL DEFAULT 0 CHECK (hidden IN (0, 1)),
    updated_by TEXT NOT NULL,
    updated_at TEXT NOT NULL
);
