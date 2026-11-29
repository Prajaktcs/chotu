-- One row per CSV Janitor processed, so import history and failures are queryable
-- (the app's import status and "last import" cards read this). Idempotent: Janitor
-- also runs it before imports.
CREATE TABLE IF NOT EXISTS finance_imports (
    id TEXT PRIMARY KEY NOT NULL,
    -- SHA-256 of the file bytes; NULL only when the file couldn't be read.
    sha256 TEXT,
    filename TEXT NOT NULL,
    -- 'drop' for a file put in the drop folder, or the member ID that uploaded it.
    uploader TEXT NOT NULL DEFAULT 'drop',
    -- Owner given by the drop folder: a member ID, 'joint', or NULL for the root folder.
    folder_owner TEXT,
    -- Parser profile that read the file, e.g. 'wealthsimple-card-statement'.
    format TEXT,
    status TEXT NOT NULL CHECK (status IN ('queued', 'imported', 'failed')),
    source_rows INTEGER NOT NULL DEFAULT 0,
    inserted INTEGER NOT NULL DEFAULT 0,
    matched INTEGER NOT NULL DEFAULT 0,
    updated INTEGER NOT NULL DEFAULT 0,
    skipped_rows INTEGER NOT NULL DEFAULT 0,
    error TEXT,
    created_at TEXT NOT NULL,
    finished_at TEXT
);
CREATE INDEX IF NOT EXISTS finance_imports_created_at ON finance_imports (created_at);
CREATE INDEX IF NOT EXISTS finance_imports_sha256 ON finance_imports (sha256);

-- Accounts each import touched (one file may hold several accounts).
CREATE TABLE IF NOT EXISTS finance_import_accounts (
    import_id TEXT NOT NULL,
    account_id TEXT NOT NULL,
    PRIMARY KEY (import_id, account_id)
);
CREATE INDEX IF NOT EXISTS finance_import_accounts_account ON finance_import_accounts (account_id);
