# Spec: Finance section (CSV-first personal finance)

Turn the existing ledger into a household finance section in the app. It should feel like a modern budgeting app: accounts, a clean transaction list, budgets, cash flow, net worth, recurring bills and goals. CSV exports remain the default. The optional [Plaid connector](plaid.md) can also import posted transactions.

**Status:** Draft, planning · **Parent:** reserved Finance section in [#169](https://github.com/Prajaktcs/chotu/issues/169) · **Owner agents:** Janitor (import), Coordinator (API, Signal), app

---

## Decisions so far (2026-11-28)

| Question | Decision |
| --- | --- |
| Bank link | None. CSV exports only. |
| Who sees what | **Per-account owners.** Each account belongs to one member or is joint. A profile sees its own accounts plus joint ones. |
| Institutions | Wealthsimple (already parsed), plus more Canadian banks and cards, one parser profile each. |
| Import path | Drop folder **and** upload from the app. |
| First release | Transactions, budgets, cash flow and trends, plus net worth with balances, recurring bills, rules and recategorize, and goals. |

## What already exists

Most of the import plumbing has shipped. Build on it.

- **Janitor** watches `~/chotu_drop/`, imports each CSV in one transaction, and archives it. Re-imports reconcile through `csv_import_keys`, so dropping the same file twice is safe (`janitor/src/csv_import.rs`).
- **Parsers** handle four Wealthsimple formats: chequing/TFSA/RRSP monthly statements, the credit-card statement, credit-card activities, and the account activities export (`janitor/src/parser.rs`). The account ID comes from the filename.
- **`financial_ledger`** holds both CSV-imported rows and email-triage rows. Rows have no account or owner column. `institution` carries `Wealthsimple:<account id>`.
- **Spending rules**: `expense_contribution` excludes Income, Transfer and Investment and signs CSV rows by cash flow (`chotu-common/src/ledger.rs`).
- **Budgets**: YAML `spend_budgets`, `/budget set` overrides in `spend_budget_overrides`, and 80%/100% Signal alerts. Amounts are converted to the base currency with `fetch_exchange_rates`.
- **Net worth**: `portfolio_holdings` (ticker, shares, cost) with Yahoo quotes. Cash is not tracked. Holdings have no account or owner.
- **Signal**: `/status`, `/monthly`, `/budget`, `/networth`, `/research`. Everything is household-wide today.

## Problems the current data already shows

1. **Budget categories don't match imported categories.** Config budgets use `Food`, `Shopping` and `Entertainment`. Imported rows use `Restaurants`, `Groceries`, `Other shopping` and `Coffee`. Most real spending never reaches a budget.
2. **The categories are messy.** Many rows are `Uncategorized`, `Other` or blank.
3. **Email rows double-count CSV rows.** Email rows that fall inside an imported statement's date range are counted again, and their sign convention differs. Interac e-transfers between family members show up as `Other`, which counts as spending.
4. **No account identity outside the filename.** The Wealthsimple credit card is just `credit-card`. Other banks' files may carry no account number at all. *Fixed:* every CSV row now stores an account key, `<Bank>:<account id>`, in `institution`, and `finance_accounts` has one row per key. Files without an account identity are still rejected.

Problems 1–3 are fixed in reports ([#203](https://github.com/Prajaktcs/chotu/pull/203)). Budgets name a group or a category from a fixed list, and email and statement categories map onto it. Email rows a statement covers, and Interac notifications, no longer count as spending. Problem 4 is fixed by account identity ([#204](https://github.com/Prajaktcs/chotu/pull/204)).

---

## Design principles

1. **The CSV is the source of truth for an account.** Email-triage rows are a stopgap for accounts without a statement. Once a CSV covers that date, the matching email row is linked to the CSV row and hidden.
2. **Your edits beat every re-import.** Category, merchant, notes and hidden flags you set live in a separate overrides table. The importer never writes to it, so re-dropping a file can't undo your work.
3. **Ownership is checked on the server, on every read.** Every finance query is scoped by the accounts the chosen profile may see. Signal follows the same rule: a member's DM sees that member's scope, and the household group sees joint accounts only.
4. **One import path.** An app upload writes the file into the drop folder, and Janitor imports it exactly like a dropped file. There's no second parser or second write path.
5. **Fixed category taxonomy.** Categories belong to groups, and each has a type: expense, income or transfer. Budgets, cash flow and trends all read the type, never a hardcoded category name.
6. **No raw financial data in git.** Test fixtures are synthetic and copy only real header rows. Real CSVs stay in `~/chotu_drop/` and `chotu.db`.

## Non-goals (first release)

- Any bank, Plaid-style or screen-scraping connection.
- Split transactions, receipts attached to transactions, tax reports.
- Investment performance analytics: returns, cost basis per lot, asset allocation drift. `/research` stays in Signal.
- Bill-pay reminders sent to Signal. Recurring bills show in the app only, until a separate decision.
- Finance on the Signal household group beyond joint-account summaries.
- Editing transaction amounts or dates. Those come from the bank. A wrong row gets hidden, not rewritten.

---

## Data model

New tables are additive, created by migrations in `chotu-common/migrations/`. `financial_ledger` keeps its rows and IDs.

| Table | Purpose |
| --- | --- |
| `finance_accounts` | Shipped. `id` is the account key, `<Bank>:<account id>`, that every CSV row stores in `financial_ledger.institution`. Also `institution`, `external_id`, `name`, `account_type` (chequing, savings, credit, investment, loan), `owner` (a member ID, `joint`, or null until assigned), `hidden`, `created_at`. Janitor adds an account the first time a file names it. |
| `finance_imports` | Shipped. One row per file: `sha256`, filename, uploader (`drop` or a member ID), detected format, account, status (`queued`, `imported`, `failed`), row counts, error, timestamps. The app reads import history from here. Today `ImportStats` is only logged. |
| `finance_balances` | Balance snapshots: `account_id`, `as_of` date, `amount`, `source` (`csv`, `manual` or `holdings`). Net-worth history is built from these. |
| `finance_categories` | Taxonomy: `name`, `group`, `type` (expense, income, transfer). Seeded with a fixed set; members can add categories inside existing groups. |
| `finance_txn_overrides` | Shipped. Per-transaction user edits: `category`, `merchant`, `notes`, `hidden`, `updated_by`, `updated_at`. |
| `finance_rules` | "Always categorize": a merchant match (equals or contains), optional account, and the category and merchant rename to apply. Rules apply at import and, if you choose, to past rows. Each rule has an owner scope. |
| `finance_budgets` | Replaces `spend_budget_overrides` and YAML budgets: scope (a member or `joint`), category or group, monthly amount, optional rollover. YAML budgets are imported once, then the database owns them. |
| `finance_recurring` | Detected or confirmed recurring series: merchant, account, cadence, expected amount and day, status (`suggested`, `confirmed`, `dismissed`). |
| `finance_goals` | Scope, name, target amount, target date, linked accounts. |

**Effective transaction** = the ledger row, with category and merchant taken from the first match among: (1) a transaction override, (2) a rule, (3) the import. A single SQL view or a function in `chotu-common` computes this. Signal and the API both use it.

### Ownership rules

- **New accounts take their owner from the folder they were found in.** `~/chotu_drop/<member>/` sets that member and `~/chotu_drop/joint/` sets joint. An app upload goes into the uploading profile's folder, or into `joint/` if the user picks Joint.
- **Files in the root folder** (today's behavior) create accounts with no owner. Nobody sees them until an owner is set in `config.yaml` under `finance.accounts`. This keeps the existing drop path working without leaking anything.
- **Existing accounts** get their owners from the `finance.accounts` mapping in `config.yaml`, applied at every startup. Config wins over a folder owner. A folder never replaces an owner the account already has.
- **An account's owner can change it in the app** to themselves or to joint. Nobody can take another member's private account from the app.
- **Budgets, rules and goals have a scope.** A member's budget counts that member's accounts plus joint ones. A joint budget counts joint accounts only. That way a joint total never reveals a member's private spending.
- **Email-triage and receipt rows** have no account. They belong to the member whose calendar address is the triaged mailbox, and stay hidden once they're matched to a CSV row.

---

## Import

### Formats

Each institution gets a named parser profile in `janitor/src/parser.rs`. A profile detects the format from the exact header row, plus the filename where that helps. It never guesses from a partial match. Each profile has a synthetic fixture test.

| Institution | Status | Needs |
| --- | --- | --- |
| Wealthsimple (4 formats) | Shipped | An account ID for the credit card (from config or the folder). |
| Other Canadian banks and cards | New | **A real header row and 2–3 redacted rows from each one.** |
| Unknown format | — | Rejected with a clear error in `finance_imports`. The file moves to `~/chotu_drop/failed/` and is never partly imported. |

**Account identity:** use the account number in the file or filename when there is one. Otherwise use the folder plus a `finance.accounts` filename pattern, for example `bank-visa-*.csv → bank_visa`. If neither identifies the account, reject the file. Never attach rows to the wrong account.

**Balances:** take them from statement CSVs that carry a balance column (Wealthsimple chequing already does). Accounts without one get a manual balance entry in the app. Investment accounts use holdings × quotes once holdings carry an account.

### App upload

`POST /v1/finance/imports` (multipart):

- CSV only, at most 5 MB, UTF-8 or Latin-1. An `Idempotency-Key` is required, and the file's SHA-256 deduplicates repeat uploads.
- The handler checks that the chosen profile may write to the target scope. It writes the file to a temp name, then renames it atomically into the target folder, so Janitor never sees a partial file.
- It returns `202` with the import ID. The app polls `GET /v1/finance/imports/{id}` until the import finishes, then shows the result: rows imported, matched or failed.
- Upload is the only new way in from outside. It runs behind the existing Tailscale boundary and device-token authorization.

---

## App screens

These are the four tabs agreed in #169. Accounts, recurring and goals are sub-screens, so the four-tab rule holds.

| Tab | Content |
| --- | --- |
| **Overview** | Net worth and its 30-day change. This month's cash flow (income, spending, net). Budget health. Upcoming recurring bills. Goals progress. A card for import status and stale accounts, for example "Visa: last import 41 days ago". Links to **Accounts** (list, balances, owner, manual balance, import history and upload) and **Goals**. |
| **Transactions** | Search and filters (account, category, date range, hidden). Rows grouped by day. Tap a row to edit its category, merchant, notes or hidden flag, with an offer to **Create rule** and apply it to past rows. Shows "from email, not yet on a statement" rows separately. |
| **Budgets** | Monthly budgets by category or group, progress against spending, and rollover. Edit amounts. **Recurring** sub-screen: confirm or dismiss suggested series, upcoming this month. |
| **Trends** | Spending by category or group over months, income vs spending, and net-worth history from balance snapshots. Same range rules as the other trend screens (at most 90 days per request; months are aggregated on the server). |

All amounts show in the base currency, with the original amount next to them for foreign-currency rows. Conversion uses the same `fetch_exchange_rates` path as `/monthly`.

## API

Add these under `/v1/finance/...`, following the [shared contracts](app-parity.md#contracts-for-new-workflows): device token plus `X-Chotu-Member`, `Idempotency-Key` on every write, household-timezone dates, additive only. Every handler resolves the profile's visible accounts first and filters by them. A row outside that scope returns `404`, not `403`, so the response never confirms that someone else's account exists.

- `GET /v1/finance/overview?month=`
- `GET /v1/finance/accounts` · `PATCH /v1/finance/accounts/{id}` (name, owner, hidden) · `POST /v1/finance/accounts/{id}/balances`
- `GET /v1/finance/transactions?from=&to=&account=&category=&q=&cursor=` · `PATCH /v1/finance/transactions/{id}`
- `GET/POST/PATCH/DELETE /v1/finance/rules` (POST takes `apply_to_past`)
- `GET/PUT /v1/finance/budgets?month=`
- `GET /v1/finance/recurring` · `PATCH /v1/finance/recurring/{id}`
- `GET/POST/PATCH/DELETE /v1/finance/goals`
- `GET /v1/finance/trends?from=&to=&group_by=`
- `POST /v1/finance/imports` · `GET /v1/finance/imports` · `GET /v1/finance/imports/{id}`

## Signal changes

- `/monthly`, `/budget`, `/status` and `/networth` read the same effective transactions and budgets as the app, scoped like the app. In a member's DM that means the member's scope; in the household group, joint accounts only.
- **Behavior change:** today a household-wide summary goes to the group. After this, private accounts disappear from group summaries. Budget alerts go to the DMs of everyone in the budget's scope.
- Shipped in F1 for `/monthly`, `/budget`, `/status`, the evening journal and budget alerts (each linked member's DM, on that member's scope). `/networth` stays household-wide until holdings belong to accounts (F2 balances).
- `/budget set` writes `finance_budgets` in the caller's scope.
- An app action never sends a Signal confirmation.

---

## Phases

Each phase is a separate issue with its own tests and doc updates, delivered in order.

1. **F0 · Contracts and data audit.** Collect sample headers for each bank. Finalize the category taxonomy and the mapping from today's categories. Write the `finance.accounts` ownership mapping. Decide how to backfill email-to-CSV matches. Document the API contracts in `docs/app-api.md`.
2. **F1 · Data foundation.** Account owners, per-member drop folders, scoped Signal reads, `finance_imports` and the `failed/` folder have shipped. The category taxonomy and email/CSV matching are applied when reports are built ([#203](https://github.com/Prajaktcs/chotu/pull/203)). Transaction overrides shipped with the transactions API (F3).
3. **F2 · Importers and upload.** Parser profiles for the new banks, balance capture, the `failed/` folder, and the upload endpoint with import status.
4. **F3 · Transactions and Overview.** Server side shipped: transaction overrides, and `GET` categories, accounts, transactions and overview plus `PATCH` transactions (see [App API](app-api.md#finance)). The app's Overview (with account import status), Transactions (with editing) and Budgets tabs have shipped. Still to do: rules, and an Accounts sub-screen with owner changes and upload.
5. **F4 · Budgets and Trends.** Move YAML and override budgets into `finance_budgets`. Budgets tab, Trends tab, scoped alerts.
6. **F5 · Net worth, recurring and goals.** Balance snapshots and manual balances. Holdings gain an account. Net-worth history, recurring detection and confirmation, goals.
7. **F6 · Verification.** Two profiles with private and joint accounts: confirm neither profile can see the other's private rows through any endpoint, trend or Signal command. Re-importing a file changes nothing. App edits show up in Signal summaries. Uploading the same file twice imports it once. Check on the device.

## Open questions

- [ ] Which institutions get parser profiles first? Each needs a header sample before F2.
- [ ] Should each member's existing accounts start as private, joint, or a mix? This decides the initial `finance.accounts` mapping.
- [ ] Should goals track the linked accounts' total balance (simple), or money set aside within an account (closer to budgeting apps, more work)? Recommendation: total balance for the first release.
- [ ] Should Signal get recurring-bill reminders later, or stay app-only?
