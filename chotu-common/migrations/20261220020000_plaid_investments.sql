-- All existing Items remain transaction-only until explicitly opted in.
ALTER TABLE plaid_connections ADD COLUMN investments INTEGER NOT NULL DEFAULT 0
    CHECK (investments IN (0,1));

-- A security may have several lots, including lots in different accounts.
-- These snapshots are separate from the household's ticker-only manual portfolio.
CREATE TABLE plaid_holdings (
    connection_id TEXT NOT NULL,
    account_id TEXT NOT NULL,
    security_key TEXT NOT NULL,
    ticker TEXT,
    quantity REAL NOT NULL,
    market_value REAL NOT NULL,
    currency TEXT NOT NULL,
    cost_basis REAL,
    price_date TEXT,
    fetched_at TEXT NOT NULL
);
CREATE INDEX plaid_holdings_connection ON plaid_holdings(connection_id);

-- Keep non-cash movements and trade details even when a CSV owns the ledger row.
CREATE TABLE plaid_investment_activity (
    id TEXT PRIMARY KEY NOT NULL,
    connection_id TEXT NOT NULL,
    account_id TEXT NOT NULL,
    posted TEXT NOT NULL,
    kind TEXT NOT NULL,
    subtype TEXT,
    ticker TEXT,
    quantity REAL,
    price REAL,
    fees REAL,
    cash_flow REAL,
    currency TEXT
);
CREATE INDEX plaid_activity_window ON plaid_investment_activity(connection_id,posted);
