-- One cursor per Item. Access tokens live in the local Keychain only.
CREATE TABLE plaid_connections (
    alias TEXT PRIMARY KEY NOT NULL,
    connection_id TEXT NOT NULL UNIQUE,
    owner TEXT NOT NULL,
    since TEXT NOT NULL,
    cursor TEXT,
    environment TEXT NOT NULL CHECK (environment IN ('sandbox','production'))
);
