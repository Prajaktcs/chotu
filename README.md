# Project Chotu

A household agent that lives on your machine: track money, health, and the calendar without handing that life to a third-party app.

📖 **Docs:** [prajaktcs.github.io/chotu](https://prajaktcs.github.io/chotu/)

## Why

I am bad at keeping tasks and at tracking things by hand. I have missed payments even when the money was sitting in another account.

So I started building something to watch finances across accounts and to keep a handle on net worth. Once that was moving, health and calendars were the same problem in different clothes — things I lose if I have to remember them myself.

I did not want to store that, or give it, to a third-party app. I also wanted the freedom to tweak any workflow when it stopped fitting. That is why this is not a cloud assistant.

V1 was only the money. I like calling it Chotu.

## Humans, AI, and where this stops

Two lines I will not cross: **privacy**, and **how far AI is allowed to go**.

AI is good at a targeted job. It is bad at knowing when to stop, and at noticing it does not have enough information and should ask. That is the human part. If you need real financial advice, medical advice, or a coach for your own life, go to a person who does that work. This system is here to help you track, and to offer suggestions. It is not here to steer you, or to replace those people — or the rest of human connection.

The same split applies to how the code gets written. This repo is built with heavy coding assistance. That is not an autonomous agent shipping unreviewed diffs.

| Who | Owns |
| :--- | :--- |
| **Human** | Product goals, architecture, integrations, privacy posture, reviewing diffs, deciding what ships — and the judgment calls the models should not make |
| **AI** | A large share of implementation drafts, refactors, tests, docs, and bug-fix scaffolding — always under human direction |

Nothing here runs or deploys without human review. Treat the codebase as **human-directed, AI-assisted**. The models that run *inside* the household agent are a different story — and they are why privacy has a sharp edge, not a slogan.

## What stays here, what leaves

The important line: **historical data stays local.** Mail is parsed by a local LLM. Notes are parsed by a local LLM. Memory indexing and retrieval are local; `/memory` answers prefer local Ollama, with an optional Gemini fallback if Ollama fails. The corpus — ledger, journals, embeddings, goals — lives on this machine (a Mac mini), not in someone else’s product.

Email triage and Signal intent routing start with a local Jev-compatible decision model (`OLLAMA_DECISION_MODEL`, default `tev1:0.8b`). Uncertain classifications and extraction of details stay with the local Ollama chat model; neither classifier uses a hosted service.

**Optional exception for bank sync.** [Plaid](docs/plaid.md) processes and may retain linked financial data. It is disabled by default. CSV imports remain local.

For the default setup, what leaves is temporary: processing and extraction the mini cannot do yet. A food photo or a scanned PDF, a barcode lookup, a research panel, a live quote. That is an API call for a job, not a standing copy of the household. When the call is done, the record that remains is here.

The Android app sends the selected profile, workout sets (exercise, weight, reps,
time and request ID), undo/Done and task complete/snooze actions to the mini's
private API over Tailscale HTTPS. Status and plans come back from that API; the
app does not generate them or send them to a hosted model. Unsent sets stay in a
profile/server-scoped queue on the phone until delivered. Connection credentials
use secure storage; cached plans/status and the queue are private app data, not a
backup. Exercise demo media is public reference content, not household content:
the phone fetches it only from the mini's first-party API. The mini may fetch
configured curated public media URLs, without forwarding household metadata,
device credentials or caller headers. Cached posters/videos stay on the phone;
uninstalling or clearing storage loses unsent sets and cached data.

## How it runs

The baseline this was built for is a Mac mini: local Ollama, SQLite, a Signal interface via `signal-cli`, optional API calls for the jobs the mini cannot do. Run `just setup`, fill `.env` and `config.yaml`, link signal-cli once, then use `just run`; it reuses a Signal daemon that passes the health check (and leaves that externally managed process running), or starts one when no socket exists and stops only the daemon it started when the coordinator exits. If an existing socket fails the health check, startup exits and leaves the socket intact. On macOS it keeps the machine awake (`caffeinate -ims`) so sleep does not drop the Signal websocket while the display may still sleep. How each command behaves is in [`docs/README.md`](docs/README.md). The Android app is built, signed and sideloaded with `just app-apk`; see [`docs/app.md`](docs/app.md). How the process is shaped is in [`ARCHITECTURE.md`](ARCHITECTURE.md). Daemon ownership details are in [`docs/services-and-credentials.md`](docs/services-and-credentials.md).

The optional Android app complements Signal with workout logging, task actions,
status and plans over a loopback API behind `tailscale serve`. Signal remains
supported for chat, food, coaching and plan generation. Follow the
[API setup](docs/app-api.md#setup), then the [APK guide](docs/app.md).

## If you want to contribute

Two things this project will not do:

1. **Give up privacy.** Historical data stays local. Mail, notes, and RAG stay on the machine. PRs do not include live household data, real `config.yaml`, or `.env`.
2. **Hand the wheel to AI.** Targeted jobs, not autonomy that cannot tell when to stop or when to ask. Tracking and suggestions — not a stand-in for an advisor, a doctor, a coach, or a human review of what ships.

Everything else is open. Talk it through on GitHub issues. Pull requests are welcome. Harden what already ships if you can (`STRENGTHEN.md`, `just test`, `ARCHITECTURE.md`); fork and tweak workflows if your household needs something different. Contributor linting requires Node.js with `npx`. `just setup` (or `just hooks`) installs local git hooks that check only what changed: **pre-commit** runs `just markdownlint` for Markdown, `just rust-lint` (`fmt` + `clippy`) for Rust and `just app-lint` for `app/`; **pre-push** runs `just signal-test`, `just rust-test` and `just app-test` the same way.

Rust checks also run for `prompts/` (compiled into the classifier with `include_str!`) and `app/src/api/fixtures/` (shared API contract checks). SQL inputs already select Rust checks. Keep these groups current when adding non-Rust inputs to compiled code or Rust tests.
