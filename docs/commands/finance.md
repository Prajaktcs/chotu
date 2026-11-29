# Finance commands

Ledger summaries, category budgets, portfolio net worth, and multi-model stock research.

Ledger rows come from email triage (Streamer) and `~/chotu_drop/` imports (Janitor). Portfolio holdings sync from dropped statements.

## Who sees what

Every finance reply is scoped by account owner:

| Where | Sees |
| :--- | :--- |
| A member's DM | That member's accounts and joint accounts. The member who owns the triaged mailbox also sees email-triage and receipt rows. |
| Household group | Joint accounts only. |

An account gets its owner from the folder its first CSV was dropped in:

| Folder | Owner |
| :--- | :--- |
| `~/chotu_drop/<member id>/` | That member |
| `~/chotu_drop/joint/` | Joint |
| `~/chotu_drop/` | None. Nobody sees the account until an owner is set. |

A folder never replaces an owner the account already has. To set or change one, list the account under `finance.accounts` in `config.yaml` (see `config.yaml.example`) and restart. `sqlite3 chotu.db "SELECT id FROM finance_accounts WHERE owner IS NULL"` lists the accounts that still need one. Config wins over the folder. While any account has no owner, `/monthly` and `/budget` end with a note saying how many.

Every CSV Janitor reads is recorded in `finance_imports` with its row counts. A CSV that can't be imported is left out entirely, recorded with the error, and moved to `~/chotu_drop/failed/`; fix it and drop it again.

Reports never count a transaction twice. An email-triage row is left out when an imported statement has a row with the same amount within 3 days. Interac e-transfer notifications from email count as transfers, not spending.

---

## `/status`

Today's financial ledger report, with **Total Spend** converted to your configured base currency. CSV purchases count as spend and refunds reduce it; transfers, card payments, income, and investment movements are excluded.

CSV spend rows display signed cash flow (`-12.50` for a purchase, `refund +11.88` for a refund). Excluded CSV rows are omitted from the itemization. Email and receipt row descriptions are unchanged.

---

## `/monthly [YYYY-MM]`

```text
/monthly
/monthly 2026-07
```

Spend summary for the month in your `config.yaml` base currency. Includes budget progress when `spend_budgets` (or `/budget set` overrides) exist.

CSV spending is purchases minus refunds. Credit-card payments, account transfers, FX exchanges, and investment trades are excluded from household spending; income is reported separately. Email and receipt entries retain their existing positive-expense convention.

Plain text: `monthly spend`.

---

## `/budget`

| Command | Effect |
| :--- | :--- |
| `/budget` | This month’s category progress |
| `/budget set Food 800` | Override / set a category cap |
| `/budget clear Entertainment` | Remove a `/budget set` override |

YAML `spend_budgets` are the baseline; `/budget set` overrides merge on top.

A budget names either a **group** or a **category**. A group covers every category in it, so `Food` counts groceries, restaurants, coffee and bars together.

| Group | Categories |
| :--- | :--- |
| Food | Groceries, Restaurants, Coffee, Bars and nightlife, Food and drink |
| Shopping | Shopping, Clothing, Beauty |
| Transport | Gas, parking, and tolls; Taxis and rideshares; Public transit; Transport |
| Bills | Utilities, Subscriptions, Insurance |
| Home | Home and auto, Maintenance, Services |
| Health | Medical |
| Entertainment | Entertainment |
| Travel | Travel |
| Family | Kids' activities, Education |
| Fees and taxes | Fees, Taxes |
| Other | Uncategorized, and any category the list doesn't know |

Bank and email categories are mapped onto this list when reports are built, so email's `Food` and a statement's `Restaurants` land in the same group. Income, Transfer and Investment never count as spending.

Budgets are household-wide, but progress counts only the spending the conversation can see. In a DM that's your accounts plus joint ones; in the group, joint accounts only. Mid-month alerts at **80%** and **100%** go to each linked member's DM, once per member, on that member's spending. The group gets no alerts.

Plain text: `how's food budget`.

---

## `/networth`

Invested net worth from `portfolio_holdings` (live quotes via Yahoo when holdings exist). **Cash balances are not tracked yet** — the email ledger is spend history, not account balances. A scheduled overview uses `schedules.portfolio` (blank = off).

**Looks like**

```text
🔍 Fetching live quotes via Yahoo Finance...

💰 Project Chotu Net Worth Summary (CAD)

• 💵 Liquid Cash: not tracked yet …
• 📈 Stock Portfolio: …
━━━━━━━━━━━━━━━━━━━━━━━━
✨ Invested Net Worth: …
```

Empty holdings → $0 invested with a hint to drop a portfolio statement.

Plain text: `net worth`.

Optional target allocation buckets live in `config.yaml` (see example file).

---

## `/research [companies]`

Shared-universe research via **OpenRouter** (not Gemini):

1. Propose (skipped if you pass seed companies)
2. Finnhub market-cap filter (optional key)
3. Score panel (configurable models)
4. Judge synthesizes shortlist
5. Report saved under the brain/research path

```text
/research
/research Apple, Nvidia
```

**Looks like (progress stream)**

```text
🔎 [1/…] Proposing universe…
📏 [2/…] Filtering by market cap…
🧪 [3/…] Scoring (model …)…
🧠 [4/…] Judge synthesizing shortlist…
💾 [5/…] Saving report…
<final shortlist / rationale>
```

Without `OPENROUTER_API_KEY`:

```text
❌ Stock research requires OPENROUTER_API_KEY in .env. Gemini is not used for /research.
```

Model overrides and laptop-only benches: root README + `evals/research/README.md`.
