# Optional Plaid transaction sync (macOS)

The Janitor `plaid` binary runs separately from Chotu. It is off by default. Use the existing CSV workflow for any account you want to keep out of Plaid.

## Before connecting

- Check the [Trial plan](https://support.plaid.com/hc/en-us/articles/39994173227159-What-is-the-Plaid-Trial-plan) in your Plaid Dashboard. Only proceed on a free team. The client cannot verify your billing plan. Production calls on paid teams may cost money. There is no code to upgrade plans. Each new production Item uses one of ten trial slots, including duplicates. Unlinking does not restore slots.
- Plaid receives a random connection identifier and requests Transactions access. Investment access is opt-in. Plaid may retain financial data. Some institutions [share credentials with Plaid](https://support-my.plaid.com/hc/en-us/articles/4410324401047-Does-Plaid-have-access-to-my-credentials). If passwords must stay between you and the bank, cancel unless you sign in directly on the bank's own domain. Verify each Canadian institution, card and permission in Link. Coverage varies.
- Authenticate privately outside any AI session. Never paste passwords, Link URLs, API secrets or tokens into chat. The helper has no model integration. Imported ledger rows follow Chotu's existing reporting and model-processing rules. Keychain access depends on local macOS permissions. Do not grant unrestricted access to other apps.

## Test with fake bank data first

Sandbox is separate from the production Trial. You can test Chotu before applying for production access. No real bank login is needed.

### 1. Get the two developer values

[Sign up for Plaid](https://dashboard.plaid.com/signup) or sign in to the [Dashboard](https://dashboard.plaid.com/). Open **API Keys** and locate your team's **client ID** and **Sandbox secret**. Keep both private. [Plaid's Quickstart](https://plaid.com/docs/quickstart/) explains where to find them. Skip its sample app and .env instructions.

### 2. Save them in Keychain Access

On the Mac that runs Chotu, open **Keychain Access** via Spotlight. Select the **login** keychain and choose **File → New Password Item** once per row. The two items have the same name and different accounts.

| Keychain Item Name | Account Name | Password field |
| --- | --- | --- |
| `chotu.plaid.sandbox` | `client_id` | Your Plaid client ID |
| `chotu.plaid.sandbox` | `secret` | Your Plaid Sandbox secret |

Only approve Keychain prompts for the binary you built. The Rust command looks up both entries by the exact name and account above. It does not read Plaid keys from .env.

### 3. Link a simulated institution

Open a private terminal in the repository root with your existing `config.yaml`. If your config lives elsewhere, export `CHOTU_CONFIG_PATH` first. Run each step separately. The example uses the built-in owner `joint` in the isolated test database only.

```sh
cargo build --locked -p janitor --bin plaid --target-dir target
target/debug/plaid sandbox link demo joint
```

Leave the terminal open. In [Hosted Link](https://plaid.com/docs/link/hosted-link/), choose a simulated Canadian institution. If it prompts for a bank username and password, use Plaid's public [Sandbox test login](https://plaid.com/docs/sandbox/) **`user_good`** and **`pass_good`**. Never enter real bank credentials or developer keys in this test. A simulated OAuth screen may offer its own approval flow.

Wait for **Linked** in Terminal before syncing. Chotu polls for up to ten minutes and stores the new access token in Keychain. If Link times out, check the Dashboard before retrying.

### 4. Verify the import

```sh
target/debug/plaid sandbox sync demo
sqlite3 -readonly .plaid-sandbox.sqlite "SELECT count(*) FROM financial_ledger WHERE source_type='PLAID';"
```

The count shows posted test transactions. If it is zero, wait for Plaid to prepare history and repeat this step. Sandbox rows never appear in the production Chotu dashboard. If you see a Keychain error, check both account names, the environment suffix and access permissions.

### 5. Optional cleanup

Only after verification, run `target/debug/plaid sandbox unlink demo` to revoke the test connection. This keeps the test ledger. Leave it linked if you want to repeat sync without creating another Item.

## Switch one institution at a time

Back up the ledger first. Confirm your team is on the free Trial and has production access. Build with `cargo build --release --locked -p janitor --bin plaid --target-dir target`. Create two additional login Keychain items named `chotu.plaid.production`, one with account `client_id` and your client ID, the other with account `secret` and your **Production secret**. Production requires an existing `chotu.db` or an exported `DATABASE_PATH`. Start the updated coordinator once to apply migrations before linking.

Replace `sam` below with the exact `family.members[].id` from your active config. The alias `wealthsimple` is only a local label. Select the actual institution in the browser. Choose one unique alias per login. Every account on that connection gets the same initial owner. Use a member ID for private accounts and `joint` only for shared accounts. Avoid mixing ownership under one connection, including institutions that automatically include all accounts.

New links request [730 days of transactions](https://plaid.com/docs/api/products/transactions/), the maximum initial window. Institutions can supply less. The default local start date is January 1, 2019. You can still append an inclusive YYYY-MM-DD to the link command to limit imports. Existing links keep their original start date and available history. Do not relink to extend history. That can use another Trial slot and duplicate Plaid rows.

```sh
target/release/plaid production link wealthsimple sam
target/release/plaid production sync wealthsimple
```

[Transactions sync](https://plaid.com/docs/api/products/transactions/) imports posted rows, corrections and removals. The first sync may be empty until history is ready. Re-run later and check the ledger before scheduling. Confirm amounts, account ownership and transfers. This default import excludes balances, holdings and pending authorizations. Account labels use the alias and a short local identifier.

- For expired authorization run `target/release/plaid production repair wealthsimple`, finish the browser flow and run sync again. Repair opens Link in update mode and does not wait for browser completion.
- To revoke a connection run `target/release/plaid production unlink wealthsimple`. This removes the local connection and access token. Existing imported history remains.
- A failed sync returns a nonzero exit status. Other connections are still attempted. Retry after resolving the issue. A connection's cursor advances only when its whole batch commits.

## Optional investment accounts

Check that the team has free Investments access and that the bank offers the accounts in Link. Wealthsimple coverage is unverified. Choose **one** of the following paths. Select only accounts that should have the same Chotu owner.

- **New login** — use `target/release/plaid production link wealthsimple sam --investments` **instead of** the ordinary link command. Replace `sam` with your member ID. This asks for Investments as an [optional product](https://plaid.com/docs/api/link/), so a successful bank link does not guarantee investment coverage.
- **Already linked** — run `target/release/plaid production enable-investments wealthsimple`. Complete [update mode](https://plaid.com/docs/link/update-mode/) in the browser, approve the extra permission and select the investment accounts. Only then type `enable` in Terminal. This reuses your Item. The confirmation enables local sync, and the first successful fetch verifies access.

After either path, run the following in your private terminal.

```sh
target/release/plaid production sync wealthsimple
target/release/plaid production holdings
```

The holdings command lists active Plaid positions across the local database, including account labels, quantities, values and currencies. Keep its output private. Signal `/networth` and scheduled portfolio reports show linked totals by currency for the recipient's accounts and joint accounts. Group messages include only joint Plaid holdings. Uploaded portfolio statements are shown separately because their ticker-only records can overlap linked accounts. The dates indicate when Chotu fetched the snapshot. Bank prices can be older.

The regular sync command also refreshes enabled [Investment holdings and activity](https://plaid.com/docs/api/products/investments/). It reads up to 730 calendar days subject to the configured start date and bank availability. Cash movements with an ISO currency enter the ledger and use the same CSV reconciliation rules. Non-cash activity stays in the local investment history. A failed investment fetch leaves the previous snapshot intact and reports an error. The ordinary account sync commits independently.

If investment access is unavailable or unwanted, run `target/release/plaid production disable-investments wealthsimple`. This stops future investment requests and hides the snapshot from portfolio reports. It keeps imported records and does not revoke provider consent. Use unlink to revoke the entire connection.

## Bring in older statements and check overlaps

Use CSV exports for 2019 and any dates the bank did not supply through Plaid. Drop the original CSVs into `~/chotu_drop/<member id>/` or `~/chotu_drop/joint/` while Chotu is running. Use the same owner as the linked account. Import order does not matter. Reimporting older files can also recover alternate posting dates for matching.

Chotu compares signed amounts, currency, normalized merchant or description, and posting or authorization dates. A unique account pairing requires matches on at least two Plaid posting dates against different CSV rows with the same assigned owner. Each CSV occurrence matches at most one Plaid occurrence. The CSV entry retains its identity, category and edits. A manual edit on the Plaid side follows the statement when the statement has no edit. Later provider revisions and removals leave a matched statement intact.

Check the ledger after the historical sync. Account records remain separate. Different merchant descriptions, conflicting manual edits or insufficient evidence can leave overlaps. Automatic matches are heuristic. Run `target/release/plaid production accounts` privately to see local account keys, owners and pairings. For an unpaired account you recognize, use the full keys from that list in place of both placeholders below. This commits the pairing immediately and retries matching eligible transactions. Never share that output in chat.

```sh
target/release/plaid production pair 'PLAID_ACCOUNT_KEY' 'CSV_ACCOUNT_KEY'
```

If a release build on macOS fails with `mis-aligned LINKEDIT string pool` for sqlx-macros, retry with `cargo build --config 'profile.release.package.sqlx-macros.strip="none"' --locked -p janitor --bin plaid --release --target-dir target`.

## Optional daily schedule

After successful manual sync, run the following once from the repository root for 08:00 local time. This example uses the default configuration and database paths. If you use custom paths, set those environment variables in the LaunchAgent too. Keep secrets out of the plist. The Mac needs the user's login session, access to the working directory and an unlocked Keychain.

```sh
mkdir -p "$HOME/Library/LaunchAgents"
agent="$HOME/Library/LaunchAgents/local.chotu.plaid.plist"
plutil -create xml1 "$agent"
plutil -insert Label -string local.chotu.plaid "$agent"
plutil -insert WorkingDirectory -string "$PWD" "$agent"
plutil -insert ProgramArguments -array "$agent"
plutil -insert ProgramArguments.0 -string "$PWD/target/release/plaid" "$agent"
plutil -insert ProgramArguments.1 -string production "$agent"
plutil -insert ProgramArguments.2 -string sync "$agent"
plutil -insert StartCalendarInterval -dictionary "$agent"
plutil -insert StartCalendarInterval.Hour -integer 8 "$agent"
plutil -insert StartCalendarInterval.Minute -integer 0 "$agent"
launchctl bootstrap "gui/$(id -u)" "$agent"
```

Check the last exit code with `launchctl print "gui/$(id -u)/local.chotu.plaid"`. To stop, run `launchctl bootout "gui/$(id -u)/local.chotu.plaid"` and move the plist out of LaunchAgents. After rebuilding, run a manual sync to confirm Keychain access again.
