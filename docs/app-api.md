# App API

The coordinator can serve an HTTP API for the Chotu app. It is off unless `api.bind` is set in `config.yaml`. The API listens on loopback only, and `tailscale serve` puts HTTPS in front of it. The API is never reachable from the LAN or the internet.

## Why `tailscale serve`

- **Certificates renew themselves.** A `tailscale cert` certificate expires after 90 days and does not renew on its own. `tailscale serve` renews it for you.
- **Only tailnet devices can connect.** The port is exposed on the tailnet only.
- **It identifies the caller.** Each request carries the caller's Tailscale login in the `Tailscale-User-Login` header.

## Setup

1. Enable the API in `config.yaml`:

   ```yaml
   api:
     bind: 127.0.0.1:8787
   ```

   Startup refuses any address that is not loopback (`127.0.0.0/8` or `::1`). That includes `0.0.0.0`, LAN addresses and Tailscale `100.x` addresses. The only way in is through `tailscale serve`.

2. Restart Chotu (`just run`). The log shows:

   ```text
   API server listening on http://127.0.0.1:8787 (expose with `tailscale serve`)
   ```

3. Put HTTPS in front of it, once, on the Mac mini:

   ```sh
   tailscale serve --bg --https=8787 http://127.0.0.1:8787
   ```

   `--bg` keeps the setting across reboots. Check it with `tailscale serve status`. Remove it with `tailscale serve --https=8787 off`.

4. From a phone on the tailnet, open `https://<mini>.<tailnet>.ts.net:8787/v1/health`. The response looks like:

   ```json
   {"status":"ok","server_version":"0.1.0+87dd739","min_app_version":"0.2.0"}
   ```

   `<mini>.<tailnet>.ts.net` is the mini's MagicDNS name. `tailscale status` shows it. The app uses this same URL as its server address.

## Check that only the tailnet can reach it

- From a device on the tailnet, the health check URL above should answer.
- From a LAN device that is not on the tailnet, `curl http://<mini-lan-ip>:8787/v1/health` should fail to connect.

## Endpoints

| Method | Path | Auth | Returns |
| --- | --- | --- | --- |
| GET | `/v1/health` | none | `status`, `server_version` and `min_app_version`. Holds no household data. |
| GET | `/v1/me` | device token; `X-Chotu-Member` optional | The device, the chosen profile (or `null`), and the profiles it may use. |
| GET | `/v1/workout` | device token + `X-Chotu-Member` | The member's open workout today, or `null`. See [Workout](#workout). |
| POST | `/v1/workout/sets` | device token + `X-Chotu-Member` + `Idempotency-Key` | Logs one set. |
| POST | `/v1/workout/done` | device token + `X-Chotu-Member` + `Idempotency-Key` | Closes today's workout and summarizes it. |
| GET | `/v1/workout/history` | device token + `X-Chotu-Member` | Past workouts with their sets, newest first; `?before=YYYY-MM-DD&days=N`. See [Workout history and trends](#workout-history-and-trends). |
| GET | `/v1/workout/trends` | device token + `X-Chotu-Member` | Training volume and per-exercise working sets over `?days=7..90`. |
| DELETE | `/v1/workout/sets/{id}` | device token + `X-Chotu-Member` + `Idempotency-Key` | Removes one of the member's owned sets, including historical workouts without an age expiry. |
| GET | `/v1/tasks` | device token + `X-Chotu-Member` | All open and snoozed tasks assigned to the member, plus unassigned tasks. |
| POST | `/v1/tasks/{id}/complete` | device token + `X-Chotu-Member` + `Idempotency-Key` | Completes one task by its full id. |
| POST | `/v1/tasks/{id}/snooze` | device token + `X-Chotu-Member` + `Idempotency-Key` | Snoozes one task by its full id. |
| POST | `/v1/tasks` | device token + `X-Chotu-Member` + `Idempotency-Key` | Creates a task for the member, as Signal's `/task`. |
| POST | `/v1/tasks/{id}/reopen` | device token + `X-Chotu-Member` + `Idempotency-Key` | Unsnoozes or reopens one task. |
| POST | `/v1/tasks/{id}/assign` | device token + `X-Chotu-Member` + `Idempotency-Key` | Takes an unassigned household task for the member. |
| GET | `/v1/tasks/completed` | device token + `X-Chotu-Member` | Done tasks, most recently completed first; `?before=&limit=`. |
| GET | `/v1/tasks/trends` | device token + `X-Chotu-Member` | Tasks added and completed per week over `?days=7..90`. |
| GET | `/v1/food` | device token + `X-Chotu-Member` | One day's meals; `?date=YYYY-MM-DD`, today by default. See [Food](#food). |
| POST | `/v1/food` | device token + `X-Chotu-Member` + `Idempotency-Key` | Estimates and logs one described meal. |
| PATCH | `/v1/food/{id}` | device token + `X-Chotu-Member` + `Idempotency-Key` | Replaces a meal's description and re-estimates it. |
| POST | `/v1/food/{id}/correct` | device token + `X-Chotu-Member` + `Idempotency-Key` | Signal's meal correction: changes only what it names, or asks. |
| DELETE | `/v1/food/{id}` | device token + `X-Chotu-Member` + `Idempotency-Key` | Deletes one of the member's meals. |
| POST | `/v1/food/clear` | device token + `X-Chotu-Member` + `Idempotency-Key` | Signal's `/clearfood`: removes today's meals. |
| POST | `/v1/food/adjust` | device token + `X-Chotu-Member` + `Idempotency-Key` | Signal's `/adjustfood`: replaces today's meals with set totals. |
| GET | `/v1/food/trends` | device token + `X-Chotu-Member` | Daily nutrition summaries and configured goals over `?days=7..90`. |
| GET | `/v1/health/conditions` | device token + `X-Chotu-Member` | The caller's conditions with their watchlists, and the food tags. See [Wellbeing](#wellbeing). |
| PUT, DELETE | `/v1/health/conditions/{id}/watchlist/{tag}` | device token + `X-Chotu-Member` + `Idempotency-Key` | Signal's `/watch add` and `/watch remove`. |
| GET | `/v1/health/checkins` | device token + `X-Chotu-Member` | The caller's 0-5 scores over `?from=&to=`. |
| PUT, DELETE | `/v1/health/checkins/{date}/{condition_id}` | device token + `X-Chotu-Member` + `Idempotency-Key` | Records, replaces or removes one day's score. |
| GET | `/v1/health/trends` | device token + `X-Chotu-Member` | Signal's condition timelines over `?days=7..90`. |
| GET | `/v1/finance/categories` | device token + `X-Chotu-Member` | The fixed category taxonomy. See [Finance](#finance). |
| GET | `/v1/finance/accounts` | device token + `X-Chotu-Member` | The member's accounts and joint ones, with last import. |
| GET | `/v1/finance/transactions` | device token + `X-Chotu-Member` | Transactions over `?from=&to=` (at most 90 days), filterable. |
| PATCH | `/v1/finance/transactions/{id}` | device token + `X-Chotu-Member` + `Idempotency-Key` | Edits a row's category, merchant, notes or hidden flag. |
| GET | `/v1/finance/overview` | device token + `X-Chotu-Member` | A month's income, spending, spending by group and budgets. |
| GET | `/v1/status` | device token + `X-Chotu-Member` | Today's activity, exercises, nutrition and goals. See [Status](#status). |
| GET | `/v1/status/tip` | device token + `X-Chotu-Member` | A fresh coach tip from the local model, as `/status` ends with. See [Coach tip](#coach-tip). |
| GET | `/v1/calendar` | device token + `X-Chotu-Member` | Today's events on the member's own calendar. See [Calendar](#calendar). |
| GET | `/v1/plan` | device token + `X-Chotu-Member` | This week's training plan, today's targets and progress. See [Plan](#plan). |
| GET, HEAD | `/v1/exercise-media/{sha256}/{video\|poster}` | none; still tailnet-only | Only configured, public exercise media bytes. See [Exercise demos](#exercise-demos). |

`/v1/me` for a shared iPad that picked Jordan:

```json
{
  "device": "kitchen_ipad",
  "member": {"id": "jordan", "name": "Jordan", "weight_unit": "kg"},
  "profiles": [{"id": "alex", "name": "Alex", "weight_unit": "lb"}, {"id": "jordan", "name": "Jordan", "weight_unit": "kg"}]
}
```

Without `X-Chotu-Member`, `member` is `null`. The app calls it that way to fill its profile picker.

## Versions

`/v1/health` reports two versions:

- `server_version` is the coordinator crate version plus the git commit it was built from, such as `0.1.0+87dd739`. The commit is `unknown` when the build had no git checkout.
- `min_app_version` is the oldest app the server supports. It is the `MIN_APP_VERSION` constant in `coordinator/src/api.rs`.

The app sends its own version on every request:

```text
X-Chotu-App-Version: 1.4.2
```

The version is `major.minor.patch`, compared numerically. A pre-release or build suffix (`1.4.2-beta`, `1.4.2+7`) is ignored.

| `X-Chotu-App-Version` | Result |
| --- | --- |
| Below `min_app_version` | `426`, with `{"error":"app update required","min_app_version":"0.2.0"}` |
| At or above `min_app_version` | The normal response |
| Not `major.minor.patch` | `400` |
| Missing | The normal response. The app always sends it; curl and scripts need not. |

The version is checked before the device token, so an outdated app is told to update even if its token is wrong. `/v1/health` skips the check. An outdated app can always read the minimum it needs.

The app checks health when a saved connection loads and whenever it returns to the foreground.
It compares the reported minimum locally because health intentionally remains open to outdated
clients. A higher minimum opens the blocking **Update Chotu** screen with installed and required
versions; network failures do not prevent offline use. After installing a compatible APK over the
existing app, **Check again** checks health and the saved token before returning to the selected
profile. Neither the compatibility check nor update recovery clears the persisted set queue.

### API compatibility rule

Sideloaded app builds lag the server, so the server must keep serving older apps:

- **Within `/v1`, changes are additive only.** New endpoints and new optional fields are fine. Removing or renaming a field, changing its type or meaning, or making a request field required is a breaking change.
- **A breaking change goes under `/v2`,** or it bumps `MIN_APP_VERSION` to the first app release that handles it. Apps below the new minimum then get `426` and an update prompt instead of a broken screen.
- Bump `MIN_APP_VERSION` only when the server drops something an older app needs.

### Shared wire fixtures

`app/src/api/fixtures/*.json` contains synthetic examples of every JSON request
and response body: health, profile selection, workout before/open/no-plan,
set logging/deletion, workout completion, task listing/completion/snoozing,
status, plan, and errors including `426`. Bodyless writes have response fixtures
only. Nullable values and omitted/present optional fields have separate examples.
The examples contain no household data and require no running server or database.
Plan examples cover all four day kinds, and status examples cover every fitness
focus through the production domain-to-response conversion. Weight examples cover
both profile units, bodyweight, canonical pounds and converted display weights.
Curated media is present and absent across planned exercises, logged sets,
summaries and the week plan, using synthetic asset hashes and production
conversion helpers without fetching external assets.

Rust serializes the **actual handler DTOs**, not a second set of example structs.
The freshness test compares their output and fixture inventory with the checked-in
files. Regeneration removes obsolete regular `.json` files only from the owned
fixture directory; non-JSON files, symlinks and subdirectories are not deleted.
After an intentional API change, update the synthetic constructors and app types
as needed, then regenerate and check:

```sh
just api-fixtures
cargo test -p coordinator --bin coordinator api::fixtures::api_fixtures_are_current -- --exact
cd app
npm test -- --runInBand src/api/fixtures.test.js
npx tsc --noEmit
```

The Jest test invokes the installed TypeScript compiler on fixture JSON imports
and freshly parsed JSON literals against the app's existing `types.ts` (the snooze
request uses the actual client's parameter type). It checks names, nested types,
literal unions and optional fields without a hand-maintained schema mirror.
Fresh literals deliberately reject unknown fixture fields, so even additive
server fields need corresponding app types; the production client still accepts
extra server fields. Negative cases cover malformed names/types, enums, nullable
values and optional fields, including media URLs and display units/weights.
Positive legacy responses without `date`, unit metadata or media guard those
fields' optional compatibility contracts; their bodies are derived from actual
fixtures rather than maintained as a legacy DTO mirror. Test-generated TypeScript
lives in a temporary directory and is removed afterward.

## Devices and profiles

Each app install is a **device** with its own bearer token. A device lists the household members (profiles) it may act as. The app's profile picker chooses one of them, and the app sends it on every request.

1. Mint a token on the Mac mini:

   ```sh
   just api-token alex_phone
   ```

   It prints the token once, followed by a line like `API_TOKEN_ALEX_PHONE='$argon2id$v=19$...'`. The token looks like `alex_phone.<64 hex chars>`: the device name, then 256 random bits. Device names use ASCII letters, digits and `_`.

2. Add that line to `.env`, single quotes included (the hash contains `$`). Only the Argon2id hash is stored, using OWASP's recommended parameters (19 MiB, 2 passes). The raw token lives only on the device.

3. List the device in `config.yaml`:

   ```yaml
   api:
     bind: 127.0.0.1:8787
     devices:
       - name: alex_phone
         members: [alex]
       - name: kitchen_ipad
         members: [alex, jordan]
   ```

   Every member must be a `family.members[].id`. Startup fails on an unknown member, an empty list, a duplicate name, or a hash that is not an Argon2id PHC string.

4. Restart Chotu, then enter the token in the app.

Requests send:

```text
Authorization: Bearer <token>
X-Chotu-Member: alex
X-Chotu-App-Version: 1.4.2
```

| Request | Status |
| --- | --- |
| `X-Chotu-App-Version` below `min_app_version` | `426` |
| No token, or a token that matches no device | `401` |
| `X-Chotu-Member` names a member the device may not use | `403` |
| A member-data route without `X-Chotu-Member` | `400` |

Every authenticated request acts for exactly one member, the same way a linked Signal DM does. The app never acts for the household group.

**Revoke a device:** remove its `API_TOKEN_<DEVICE>` line from `.env` and restart. A configured device with no token line logs a warning at startup and cannot sign in. To rotate, mint a new token and replace the line.

## Writes are idempotent

Every `POST`, `PATCH` and `DELETE` sends a client-generated `request_id` in the `Idempotency-Key` header. A retry with the same id gets the original response back, and the write is not applied a second time. The app generates a fresh UUIDv4 per write and keeps it when it retries or replays a queued write.

```text
Authorization: Bearer <token>
X-Chotu-Member: alex
Idempotency-Key: 3f2b9c4e-8a1d-4c55-9a8e-2b7f0c1d9e6a
```

- The id is a header rather than a body field, so writes without a body (`DELETE`, `POST /v1/workout/done`) carry it the same way.
- Ids are scoped to the member, not the device. The same id from Alex's phone and the kitchen iPad acting as Alex is one write. Jordan's writes never collide with Alex's.
- A repeat returns the stored status, `Content-Type` and body. Generic responses are kept for 7 days; after that, the same id applies again. Successful `POST /v1/workout/sets` (`201`) and `DELETE /v1/workout/sets/{id}` (`200`) responses are retained beyond this window. Their request-to-set identity and deletion confirmation are needed to recover lost replies, including manually recovered Undo, after a long offline period. Refused set writes and unrelated endpoint responses still expire normally.
- A `5xx` response is not stored, so the client can retry it with the same id.

| Request | Status |
| --- | --- |
| A write without `Idempotency-Key`, or with one that is not 1–128 visible ASCII characters | `400` |
| The same id while its first attempt is still running | `409`; retry shortly |
| The same id on a different method or path | `422` |

Server side, every write handler extracts `Idempotency` and wraps its write in `Idempotency::run` (`coordinator/src/api/idempotency.rs`). Responses are stored in `api_write_requests`, keyed by `(member_id, request_id)`. Two concurrent attempts race on that primary key, and only the winner applies. Ids still in flight when the coordinator stopped are released at the next startup.

## Tasks

Task endpoints use the same typed core as Signal's `/tasks`, with the same member scope: your assigned tasks and unassigned tasks. Tasks assigned to another member look absent (`404`) for both completion and snooze. API paths require the **full id**; Signal's short-prefix lookup and formatted replies are unchanged.

### `GET /v1/tasks`

Returns `{"date": "2026-10-27", "tasks": [...]}`. `date` is the household-timezone day; a task whose `due_date` is on or before it is due, the morning brief's rule (`due_date` is a household day, also for timed tasks). Older servers omit `date`. `tasks` contains every open or snoozed task in scope, ordered by due date (undated tasks last), then newest creation first. Unlike Signal's 25-row display, the API does not truncate the list. Done and ignored tasks are omitted.

Each task has this shape:

```json
{
  "id": "6c1d4f0e-2b9a-4f7e-9d1c-0a5e3b7c2f18",
  "title": "Call dentist",
  "status": "open",
  "due_date": "2026-10-27",
  "due_at": "2026-10-27T13:00:00+00:00",
  "due_has_time": false,
  "assigned_to": "alex",
  "email_subject": null
}
```

`due_date`, `due_at`, `assigned_to`, and `email_subject` may be `null`. `due_has_time` distinguishes an explicitly timed task from a date-only reminder. Status is `open`, `snoozed`, or `done` (the latter occurs in completion responses).

### `POST /v1/tasks/{id}/complete`

No body. Returns `{"task": {...}}` with status `done`. Completing an already-done task is safe. Completion removes the task from active listings and stops its due-reminder eligibility immediately.

The linked Google Calendar event is deleted using the assigned member's existing calendar credentials. A missing event (`404`) counts as deleted. As in Signal, calendar synchronization and memory reindexing are best effort after the database write: a calendar failure is logged, does not roll back completion, and keeps the stored event id. Complete again with a **new** `Idempotency-Key` to retry deleting a retained link, even for an already-done task. A replay with the same key returns its stored response without retrying any side effect.

### `POST /v1/tasks/{id}/snooze`

Body: `{"days": 2}`. `days` must be an integer from 1 through 90; missing, fractional, or out-of-range values return `422` with `{"error":"..."}`.

Returns `{"task": {...}}` with status `snoozed`. The new date is **today in the household timezone plus `days`**, not the old due date plus `days`. Like Signal, snooze resets the explicit time (`due_has_time: false`), sets the date-only reminder instant, clears `reminded_at`, and starts a new per-recipient reminder-delivery cycle atomically.

Snoozed tasks become eligible for Signal reminders at the new deadline, not before. A successful delivery is recorded once per recipient in that cycle; completed tasks remain ineligible.

An existing calendar event is rescheduled in place with its original duration, never replaced by a new event. A stale event (`404`) clears the stored link. If calendar rescheduling fails, snooze still succeeds, keeps the event id for a later attempt, and includes an optional warning:

```json
{"task": {"id": "...", "status": "snoozed"}, "calendar_warning": "calendar update failed"}
```

The example abbreviates the task; responses always contain all task fields. A warning is not a failed task mutation and must not trigger an optimistic rollback. The same `Idempotency-Key` replays the original result, including any warning, without rescheduling or resetting the reminder cycle again. A new snooze request uses today's date again.

### `POST /v1/tasks`

Body: `{"title": "Call dentist", "due": "tomorrow 3pm", "details": "Ask about the crown"}`; `due` and `details` are optional. The task is always assigned to the caller: like a linked Signal DM, the app cannot create tasks for another member or unassigned ones.

Creation is Signal's `/task` path (`crate::tasks::create_manual_task`): the local model may tidy the title and move context into details; if it fails or times out (30 s), the original text is kept and `note` says so. `due` is parsed with Signal's household-timezone rules; a time makes it a timed task with a Signal reminder. The task row commits first, together with the request's identity (`api_task_creations`); then, when the assignee's Google Calendar is linked, a dated task is added to it. A calendar failure never blocks the task, and an event that couldn't be linked to the row is deleted. A retry of the same request, even after a restart released its pending claim, returns the committed task instead of creating another. The description keeps `Original text:` with the title, due and details as sent.

`201`:

```json
{"task": {"id": "…", "title": "Call dentist", "status": "open", "due_date": "2026-11-03", "due_at": "2026-11-03T20:00:00+00:00", "due_has_time": true, "assigned_to": "alex", "email_subject": null},
 "details": null, "note": null, "calendar": "scheduled"}
```

`calendar` is `scheduled`, `not_linked`, `failed`, or `null` without a due time. `422` codes: `empty_title`, `too_long` (title or due over 200 characters, details over 2000), `due_unparsed`, `due_in_past`. The `Idempotency-Key` makes a retry return the same task; the app keeps the key until the save is confirmed or explicitly discarded.

### `POST /v1/tasks/{id}/reopen` and `POST /v1/tasks/{id}/assign`

`reopen` sets a snoozed, done or ignored task back to `open` and keeps its due date, like Signal's `/tasks open <id>`. Reopening an open task is a no-op. `assign` assigns the task to the caller; a linked profile can only take its own or unassigned tasks (Signal's DM rule), so another member's task is `404`. Both return `{"task": {...}}`.

### `GET /v1/tasks/completed`

`{"tasks": [{...task, "completed_at": "2026-10-27T13:00:00+00:00"}], "next_before": "…"}` for done tasks in scope, most recently completed first. `limit` is 1–50 (default 20); pass `next_before` (opaque) as `before` for the next page. `completed_at` (always RFC 3339) is the last change while done: the tasks table keeps no separate completion time. Ordering and paging compare instants, so legacy `datetime()` rows sort correctly.

### `GET /v1/tasks/trends`

`days` 7–90 (default 28), ending on today's household date. `created` and `completed` count tasks in scope by household day, also per Monday-start week in `weeks`; `open` and `overdue` (open with `due_date` before today) are counts now.

## Workout

The workout endpoints share one workout per member with Signal's `/log`. A workout started in Signal shows up in `GET /v1/workout`, and a set logged in the app shows up in Signal's `/log` status. Both go through the same `health_coach` functions, so "today" is the household timezone's day for both.

Weight-bearing responses include `weight` and `unit` (`lb` or `kg`) in the selected member's configured `family.members[].weight_unit` (default `lb`). The existing `weight_lb` field remains the exact unrounded storage value for v1 compatibility. `null` means bodyweight in both fields; `unit` is still present. `/v1/me` profiles and selected member, and `/v1/status` member, carry `weight_unit`. Signal implicit loads use this same member unit; progression rounds targets to 5 lb or 2.5 kg. Errors are JSON: `{"error": "..."}`. The message is for people and may change. Refusals the app must act on also have a stable `code`: `too_old` for ambiguous upload replay and `set_absent` for a DELETE target not present in the caller's owned sets (below).

### `GET /v1/workout`

Returns the open workout for today, or `{"workout": null}` when none is open (plus today's `plan`, see below). A workout idle for 3 hours, or left open from an earlier day, is closed on read.

Every response also has `date`, the household-timezone day it answers for (`"2026-10-24"`). The app uses it to tell whether a cached plan is for today. Older apps ignore it.

```json
{
  "workout": {
    "session_id": "6c1d4f0e-2b9a-4f7e-9d1c-0a5e3b7c2f18",
    "current_exercise": "Bench press",
    "plan_day": {"weekday": "Tuesday", "kind": "strength", "notes": "Push"},
    "exercises": [
      {
        "name": "Bench press",
        "sets": 3,
        "reps": "8-10",
        "target": {"weight_lb": 135.0, "weight": 135.0, "unit": "lb", "reps": [9, 9, 8], "note": null}
      }
    ],
    "sets": [
      {"id": "b0a7e5c2-1f3d-4e8a-9b6c-7d2e4f1a3c59", "exercise": "Bench press", "weight_lb": 135.0, "weight": 135.0, "unit": "lb", "reps": 8}
    ]
  }
}
```

- `current_exercise` can be `null`, for example before any lift is chosen.
- `plan_day` is `null` without a weekly plan covering today. `exercises` is empty on rest days and without a plan.
- `target` is the next prescription for a planned lift, or `null`.
- `sets` are oldest first, including lifts outside the plan.

#### Today's plan before a workout is open

When no workout is open and today's plan has lifts, the response also has a top-level `plan` with the same `plan_day` and `exercises` (with targets) that the workout will carry once it opens:

```json
{
  "workout": null,
  "plan": {
    "plan_day": {"weekday": "Tuesday", "kind": "strength", "notes": "Push"},
    "exercises": [
      {
        "name": "Bench press",
        "sets": 3,
        "reps": "8-10",
        "target": {"weight_lb": 135.0, "weight": 135.0, "unit": "lb", "reps": [9, 9, 8], "note": null}
      }
    ]
  }
}
```

- Reading the plan never opens a workout. The first `POST /v1/workout/sets` does.
- `plan` is omitted while a workout is open, since `workout` carries the plan then.
- `plan` is also omitted once the member has logged a set today (household-timezone date), in an open or a closed workout: after Done, or after the 3-hour idle close, the response is `{"workout": null}`, so the app doesn't offer to start a second workout. A set logged after that still starts a new one.
- `plan` is also omitted on rest days and without a weekly plan, so those responses are `{"date": ..., "workout": null}`. Apps that only read `workout` see no change. A workout opened with no sets and then idle-closed doesn't count, so the plan stays.

### `POST /v1/workout/sets`

Logs one set and starts today's workout if none is open.

```json
{"exercise": "bench press", "weight": 60, "unit": "kg", "reps": 8, "performed_at": "2026-10-24T18:05:00-04:00"}
```

| Field | Required | Meaning |
| --- | --- | --- |
| `exercise` | yes | A planned lift (matched loosely, so `bench` finds `Bench press`) or any other lift. |
| `weight` | yes, may be `null` | The load in `unit`. `null` is bodyweight. |
| `unit` | yes | `lb` or `kg`. A `kg` weight is converted to pounds before it is stored. |
| `reps` | yes | 1–100. |
| `performed_at` | no | When the set was done, RFC 3339 **with an offset**. Defaults to server time. |

`performed_at` lets a set queued offline land when it was done:

- Within 5 minutes of server time, the set counts as live and joins the open workout, as a Signal set would.
- Earlier, it joins that day's latest workout in the household timezone, even one already closed. If that day has none, a closed one is created.
- More than 5 minutes in the future or more than 7 days old is refused with `422`.

The response is `201` with the stored set and the workout it joined. For an earlier set, that can be a closed workout from that day.

```json
{
  "set": {"id": "b0a7e5c2-1f3d-4e8a-9b6c-7d2e4f1a3c59", "exercise": "Bench press", "weight_lb": 132.277357308, "weight": 60.0, "unit": "kg", "reps": 8},
  "workout": {"session_id": "6c1d4f0e-2b9a-4f7e-9d1c-0a5e3b7c2f18", "current_exercise": "Bench press", "plan_day": null, "exercises": [], "sets": ["..."]}
}
```

This example selects a kg-configured member. `weight_lb` is the exact conversion, unrounded; Signal and the app show `60 kg`. Input `unit` remains explicit and may differ from the member's display unit.

### `POST /v1/workout/done`

Closes today's workout. No body. Returns `200` with what was done per exercise and the next target for planned lifts:

```json
{
  "exercises": [
    {
      "name": "Bench press",
      "sets": [{"weight_lb": 135.0, "weight": 135.0, "unit": "lb", "reps": 9}, {"weight_lb": 135.0, "weight": 135.0, "unit": "lb", "reps": 8}],
      "next": {"weight_lb": 135.0, "weight": 135.0, "unit": "lb", "reps": [10, 9, 9], "note": null}
    }
  ]
}
```

### `DELETE /v1/workout/sets/{id}`

Removes one of the member's sets, for example a mistyped one. No body. Returns `200` with the removed set and the updated workout, in the same shape as `POST /v1/workout/sets`.

- A set in the open workout: that set's lift becomes the current exercise.
- A set in a closed workout or an earlier day's: the workout is returned as it stands and stays closed. Deletion has **no performed-date expiry**: an offline set uploaded at the seven-day limit can still be compensated tomorrow or after a longer outage. The member-scoped lookup and DELETE enforce ownership; knowing another member's set ID grants no access.

### Workout errors

| Request | Status |
| --- | --- |
| Malformed JSON | `400` |
| A body without `Content-Type: application/json` | `415` |
| A missing field, a wrong type, or an unknown `unit` | `422` |
| `reps` or the weight out of range, or a blank `exercise` | `422` |
| `performed_at` without an offset, more than 5 minutes ahead, or more than 7 days old | `422` (more than 7 days old also has `"code": "too_old"`) |
| `POST /v1/workout/done` with no open workout | `409` |
| `DELETE` of another member's set or an unknown id | `404` with `"code": "set_absent"`; the same answer avoids leaking ownership |

`too_old` is also what a resend gets if an older server already pruned its `Idempotency-Key`, even when the first send was saved. Successful uploads are now retained, but previously deleted identities cannot be reconstructed automatically. The app preserves ambiguous compensation and the original request ID; an administrator can locate the verified owned set in history and use its server set ID for authorized deletion. A legacy historical `404` without `set_absent` is not treated as confirmed absence. For manually recovered IDs even `set_absent` remains unresolved (it could be a mistyped ID); only a successful DELETE completes that recovery.

## Workout history and trends

Both are read-only views of the same set log Signal's `/log` and the app write, for the caller's member only. Days are household-timezone dates. Weights come as `weight_lb` plus `weight` in the member's `unit`; `null` is bodyweight.

### `GET /v1/workout/history`

Workouts on the `days` most recent workout days (default 10, 1–30) before `before` (`YYYY-MM-DD`, optional). Paging by day keeps a day's workouts together. Pass `next_before` as the next page's `before`; it is `null` on the last page. Workouts without sets are omitted. Today's open workout is included with `closed: false`; a workout left without Done reads as closed once Signal's rules would close it (another day, or 3 hours idle), without changing it. A malformed `days` or `before` is `422`.

```json
{
  "workouts": [
    {
      "session_id": "…",
      "date": "2026-10-26",
      "closed": false,
      "set_count": 2,
      "exercises": [
        {"name": "Bench press", "sets": [
          {"id": "…", "weight_lb": 135.0, "weight": 135.0, "unit": "lb", "reps": 8, "performed_at": "2026-10-26T13:05:00+00:00"}
        ]}
      ]
    }
  ],
  "next_before": "2026-10-23"
}
```

`performed_at` is the app's `performed_at` for app sets and the log time for Signal sets, in UTC. Exercises are grouped by normalized name (as in the set log), in first-logged order.

### `GET /v1/workout/trends`

The last `days` household days ending today (default 28, 7–90). `workout_days` counts days with logged sets or a synced strength session, like `/plan`'s progress; `sets` counts logged sets. `weeks` lists every Monday-start week touching the range. Each exercise has one point per logged day: the top load and the reps done at it (`reps`), the same working-set reading the next-target progression uses, plus that day's total `sets`. Exercises are most-trained first. Synced sessions have no sets, so they count as workout days but add no points.

```json
{
  "from": "2026-10-05", "to": "2026-11-01", "days": 28,
  "workout_days": 9, "sets": 72,
  "weeks": [{"week_start": "2026-09-29", "workout_days": 1, "sets": 8}],
  "exercises": [
    {"name": "Bench press", "points": [
      {"date": "2026-10-06", "top_weight_lb": 135.0, "top_weight": 135.0, "unit": "lb", "reps": [8, 8, 7], "sets": 4}
    ]}
  ]
}
```

A `days` or `before` outside these limits is `422`. Fixtures: `workout-history`, `workout-history-empty`, `workout-trends`.

## Exercise demos

Demos have two tagged providers: curated YouTube embeds and operator-hosted MP4/poster pairs. Built-in YouTube mappings cover about 40 common strength and core exercises (no cardio); the catalog is `coordinator/src/api/exercise_demos.rs`. Unknown exercises omit media. Signal remains supported. No video files ship with Chotu.

Configure overrides in the top-level `exercise_media` map in `config.yaml`; a configured entry wins over the bundled catalog. Media keys lowercase the name **before** removing everything except Unicode letters and numbers (`Bench press` → `benchpress`, `Pull-ups` → `pullups`, `İP press` → `ippress`). Lookup tries the whole name first, then the name with parenthesized qualifiers removed, then each alternative of an “A or B” name (`Seated Row (cable or machine)` → `seatedrow`; `Pull-up or Lat Pulldown` → `pullup`, then `latpulldown`). At each key a configured entry wins over the bundled catalog. This media-only normalization does not change persisted strength-log identities or history. YouTube entries accept an eleven-character video ID, never a watch URL or arbitrary embed HTML. Hosted entries require assets you have permission to cache and redistribute:

```yaml
exercise_media:
  benchpress:
    type: hosted
    video_url: https://media.example.org/bench-press.mp4
    poster_url: https://media.example.org/bench-press.jpg
    video_sha256: <64 lowercase hexadecimal characters>
    poster_sha256: <64 lowercase hexadecimal characters>
  latpulldown:
    type: youtube
    video_id: qMLOzlpHvDk
```

Before configuring a hosted asset:

1. Retain its source, license/permission, and any required attribution. Do not use private/signed household media URLs or assets without redistribution permission. These hosted-asset requirements do not authorize downloading YouTube streams.
2. Prepare a muted H.264 MP4, at most 10 seconds and 720p (1280×720 landscape or 720×1280 portrait), at most 2 MiB, with its `moov` atom at the front (`-movflags +faststart`). Prefer removing the audio track entirely. Use a JPEG, PNG, or WebP poster at most 50 KiB. Check decoding, duration, dimensions, audio, and size with `ffprobe` and play the result on Android and web:

   ```sh
   ffprobe -v error -show_entries stream=codec_name,codec_type,width,height \
     -show_entries format=duration,size -of json demo.mp4
   wc -c poster.jpg
   shasum -a 256 demo.mp4 poster.jpg
   ```

3. Host those exact bytes at public HTTPS URLs on port 443 with the matching `video/mp4`, `image/jpeg`, `image/png`, or `image/webp` Content-Type, without redirects, authentication, or content encoding. Pin the two SHA256 digests, then restart Chotu. Changing bytes requires new digests, giving the app new immutable URLs.

The server enforces the byte limits, digest, MIME type, and MP4/image signatures. It deliberately does **not** decode arbitrary media: codec, duration, dimensions, licensing, and visual correctness must be checked during curation. A correctly pinned but unsuitable file will not become a valid demo merely because its signature passes.

### Wire format and privacy

Mapped exercises in `/v1/plan` (weekly days and today) and `/v1/workout` gain an optional `media` object. Logged sets and workout write/delete/completion responses carry the same optional mapping, including logged lifts outside the plan. Unmapped entries omit the field:

```json
{
  "media": {
    "type": "hosted",
    "video_url": "/v1/exercise-media/<video-sha256>/video",
    "poster_url": "/v1/exercise-media/<poster-sha256>/poster"
  }
}
```

For hosted media, the app appends these validated paths to its configured Chotu API base URL, preserving deployment prefixes such as `/chotu`; it rejects external URLs and non-media paths. It sends no bearer token or member header on media requests. The upstream host sees only Chotu's request for a curated public asset, never a member, workout, set, token, forwarded caller header, or household response. The server disables redirects, proxies, cookies and decompression, resolves and rejects private/special-use IPs (including tailnet and metadata addresses), then pins the checked addresses for HTTPS to prevent DNS rebinding. At most two downloads run together, with bounded waits and a 20-second DNS/download deadline.

The media route intentionally skips device authentication and the app-version gate so HTML video can make normal range requests without custom auth headers. **Only configured public content hashes are served; there is no URL parameter, household metadata, listing, or arbitrary file path.** Unknown hashes return `404`, and unsafe/unavailable/mismatched upstream media returns `502` without disclosing its URL. The API's loopback bind and tailnet-only ingress are unchanged.

YouTube media instead has the shape `{"type":"youtube","video_id":"SCVCLChPQFY"}`. **Watch demo** opens a player only after a tap; it makes no YouTube script, thumbnail, or player request beforehand. The player uses YouTube's privacy-enhanced host and normal visible controls, with a separate playback gesture. It sends no Chotu token/member headers or household API response to YouTube. YouTube still observes network/device information and may observe the web app's origin/page URL through its own player API; privacy-enhanced mode is not tracking-free. It may show ads, consent prompts, related videos, or region restrictions. An explicit **Open in YouTube** action remains available if embedding fails.

Native WebViews identify the app as `https://io.github.prajaktcs.chotu`; web uses the page origin and an origin-only HTTP referrer policy. See [YouTube's client-identity and player requirements](https://developers.google.com/youtube/terms/required-minimum-functionality). YouTube media bypasses Chotu's download registry, asset proxy and disk cache; do not extract, proxy, or cache its streams.

The tagged media contract requires app `0.2.0` or later. Upgrade the installed app before the server, and add `type: hosted` to existing hosted configuration entries. Older apps receive `426`; no untagged compatibility variant remains. Keep the previous app/server/configuration together for rollback; workout data is unchanged.

### Caching and ranges

For hosted media only, verified bytes live in `$HOME/.cache/chotu/exercise-media/{sha256}.{video|poster}` after the first request. Each read reverifies the hash and bounds; invalid entries are removed, not served. The directory holds exercise bytes only, never household data. It can be deleted while the server is stopped to reclaim old assets; the next view fetches configured assets again. No cache directory is created for YouTube-only use.

GET/HEAD responses advertise `Cache-Control: public, max-age=31536000, immutable`, a strong hash `ETag`, and `Accept-Ranges: bytes`. Matching `If-None-Match` returns `304`; single byte ranges (including suffix/open-ended ranges) return `206` plus `Content-Range`; malformed, multiple, or unsatisfiable ranges return `416`. `If-Range` requires the current strong ETag. HEAD returns full metadata without a body.

For hosted media, native uses `expo-video`'s device cache and web uses the browser's HTTP cache; posters use `expo-image` memory-and-disk caching. These caches are evictable, not guaranteed offline storage. YouTube requires internet and offers no Chotu-managed offline cache. See [app verification](./app.md#exercise-demos-and-verification) before claiming device-cache startup or scrolling performance.

## Status and plan

`GET /v1/status` and `GET /v1/plan` are read-only. They read the same typed functions as Signal's `/status` and `/plan` (`coordinator/src/status.rs` and `health_coach::plan_week`), for the caller's member only, the same way a linked DM sees only its own health. "Today" is the household timezone's day, and every response carries it as `date`.

### Status

`GET /v1/status` returns the member's health day so far:

```json
{
  "date": "2026-10-26",
  "member": {"id": "alex", "name": "Alex", "weight_unit": "lb"},
  "activity": {"steps": 8432, "active_calories": 415, "sleep_hours": 7.2, "energy": 7},
  "exercises": ["Running (32 min, 310 kcal)", "Walking (20 min)"],
  "fitness": {"intent": "Run a 10k", "target_date": "2026-12-01", "days_to_target": 36, "focus": "endurance"},
  "nutrition": [
    {"key": "calories", "label": "Calories", "amount": 1840.0, "unit": "kcal", "sub": false},
    {"key": "protein", "label": "Protein", "amount": 121.2, "unit": "g", "sub": false},
    {"key": "saturated_fat", "label": "Saturated", "amount": 18.5, "unit": "g", "sub": true}
  ],
  "goals": [
    {"key": "calories", "label": "Calories", "actual": 1840.0, "goal": 2200.0, "percent": 84.0, "unit": "kcal"},
    {"key": "steps", "label": "Steps", "actual": 8432.0, "goal": 10000.0, "percent": 84.0, "unit": ""}
  ]
}
```

- **Numbers come rounded the way Signal prints them:** whole kcal for calories, one decimal for other nutrients and sleep, and whole numbers for goals. Signal rounds a tie to even (`121.25` shows as `121.2`), and JavaScript's `toFixed` would not, so the server rounds. The app prints `amount` with `toFixed(1)` and goal numbers as integers, and shows the same digits as Signal.
- `activity` is always present. `steps` and `active_calories` are `0` until a health sync; `sleep_hours` and `energy` are `null` until reported.
- `exercises` lists every synced exercise. Signal shows the first six.
- `fitness` is `null` without `fitness_goals`. Its fields are `null` when not configured; `target_date` is set only with `days_to_target`, which is negative once the date has passed.
- `nutrition` is empty until calories or a macro is logged. Calories, protein, carbs and fat always appear then; every other nutrient appears only above zero, in Signal's table order. `sub: true` marks a breakdown of fat (saturated, unsaturated, trans fat, cholesterol, triglycerides, omega-3 DHA), indented under it.
- `goals` lists only configured `nutrition_goals`, in the order calories, protein, carbs, fat, fiber, steps.
- The coach tip is [`GET /v1/status/tip`](#coach-tip), so the local model never delays these numbers. The household finance part of `/status` is not member data and stays in Signal.

### Coach tip

`GET /v1/status/tip` asks the local model for the tip Signal's `/status` ends with, built by the same `status::coach_context` from the member's day, goals and plan. The member's own condition watchlists are included, as in their linked DM; no other member's data is.

```json
{"date": "2026-10-26", "tip": "Add a protein snack after your walk."}
```

- `tip` is `null` when nothing is logged or planned yet. No model is asked then, and Signal says "No health telemetry logged today".
- Each call is a new model call and takes seconds. It writes nothing. The app loads it once per household day and again only when asked (**New tip**), never on pull to refresh.
- `503` with `code: "coach_unavailable"` when the model fails or returns nothing.

## Calendar

`GET /v1/calendar` returns today's events on the chosen member's own Google Calendar, through the same `fetch_family_events` as Signal's `/cal` and the morning brief, limited to that member as in a linked DM. Signal's household `/cal` merges every member's calendar; this endpoint never does. Linking stays in Signal (`/login calendar`).

```json
{
  "date": "2026-10-26",
  "linked": true,
  "events": [
    {"id": "abc", "title": "Holiday", "start": "2026-10-26T00:00:00Z", "end": "2026-10-27T00:00:00Z", "all_day": true, "when": "all day", "location": null},
    {"id": "def", "title": "Dentist", "start": "2026-10-26T13:30:00Z", "end": "2026-10-26T14:00:00Z", "all_day": false, "when": "09:30–10:00", "location": "Main St clinic"}
  ]
}
```

- The day is the household timezone's, and `when` is in household time: `all day`, `09:30–10:00`, or with the weekday on an end outside the day (`Sun 23:00–08:00`, `22:00–Tue 01:00`), so an overnight event never reads as ending this morning. Google gets 15 seconds for the whole fetch, token refresh included. Declined events are left out, as in Signal. All-day events come first, then by start.
- `linked: false` (with no events) when the member has no calendar linked. `linked: true` with an empty list is a day with no events.
- `502` with `code: "calendar_failed"` when Google fails; nothing is returned as if the day were empty.

### Plan

`GET /v1/plan` returns this week's plan, today's session with a target per exercise, and the week's progress:

```json
{
  "date": "2026-10-28",
  "week_start": "2026-10-26",
  "plan": {
    "theme": "Build the base",
    "days": [
      {
        "date": "2026-10-26",
        "weekday": "Monday",
        "kind": "strength",
        "notes": "lower body",
        "is_today": false,
        "exercises": [{"name": "Leg press", "sets": 3, "reps": "10-12"}]
      }
    ],
    "today": {
      "weekday": "Wednesday",
      "kind": "strength",
      "notes": "full body, RPE 7",
      "exercises": [
        {
          "name": "Leg press",
          "sets": 3,
          "reps": "10-12",
          "target": {"weight_lb": 190.0, "weight": 190.0, "unit": "lb", "reps": [10, 10, 10], "note": "+10 lb"}
        }
      ]
    },
    "progress": {"sessions_matched": 2, "sessions_planned": 3, "cardio_minutes": 30, "planned_cardio_minutes": 30}
  }
}
```

- `days` always has Monday through Sunday; the example shows one. `kind` is `rest`, `strength`, `cardio` or `mixed`. Rest days have no exercises.
- `today` uses the same exercise and `target` shape as [`GET /v1/workout`](#get-v1workout), so the targets match the workout screen's. It is present on rest days too, with no exercises.
- `progress` matches Signal's `📊 This week so far` line: planned sessions so far that a logged activity matched, cardio minutes logged this week, and cardio minutes on planned cardio or mixed days. It is `null` if the week's logs cannot be read.
- Reading never generates a plan. Without one, `plan` is `null` and `reason` says why:

| `reason` | Meaning |
| --- | --- |
| `no_fitness_goals` | The member has no `fitness_goals` in `config.yaml`. |
| `not_generated` | No plan for this week yet. Use **Generate plan** in the app or `/plan` in Signal. |
| `unreadable` | This week's stored plan can't be read (its data no longer parses). Signal's `/plan` still shows it as text. |

`reason` is omitted when `plan` is present.

### Generate or replace a plan

`POST /v1/plan` generates this week's plan if absent, otherwise returns the saved plan unchanged. `POST /v1/plan/regenerate` explicitly replaces it. Both take no body, require the selected member and `Idempotency-Key`, and return `200` with the same plan representation as GET. The separate paths prevent a retry from changing a generation request into a replacement.

Both use the existing local Ollama model, saved `fitness_goals`, and member history. Generation is serialized with Signal; concurrent generate requests reuse the saved result. Regeneration changes only the saved member/week plan, never logged workouts or sets. Model failure leaves the existing plan intact. An unreadable saved plan stays unchanged until explicitly regenerated.

Missing goals return `422` with code `no_fitness_goals`; generation failures return `502`. Same-key retries replay a completed result, while an in-flight key returns `409`. The app keeps the operation's key for explicit retries and does not queue generation offline or retry automatically. GET and pull-to-refresh remain read-only.

## Food

The food endpoints use the same `health_coach` operations as Signal: `/food` inserts, meal-reply corrections (revisions) and deletions. A meal added in the app shows up in Signal's `/status`, and a Signal meal can be edited in the app. Days are household-timezone civil days.

### `GET /v1/food`

`?date=YYYY-MM-DD` picks the day; without it, today. A future or malformed date is `422`. Every food write returns this same shape for the meal's day, so the app replaces its cached day without another request:

```json
{
  "date": "2026-10-27",
  "meals": [
    {"id": "6c1d4f0e-...", "revision": 0, "eaten_at": "2026-10-27T12:30:00Z", "description": "Dal and rice", "calories": 450, "protein_g": 18.5, "carbs_g": 70.0, "fat_g": 9.0}
  ]
}
```

Meals are oldest first. Meals whose deletion is still pending are hidden. Macros are unrounded.

### `POST /v1/food`

Body: `{"description": "two eggs and toast", "date": "2026-10-27"}`. The description is 1-500 characters; the date is today or earlier. Nutrition is estimated with the same Gemini prompt as `/food` (OpenRouter fallback). A meal word (`breakfast`, `lunch`, `dinner`, `snack`) sets the household meal time; otherwise today means now and an earlier day means noon. Returns `201` with the day.

With a photo, the body adds `"photo": {"content_type": "image/jpeg", "data": "<base64>"}` and `description` becomes an optional caption (0-500 characters, for portions or what the photo doesn't show). The photo is analyzed like a Signal food photo: a readable barcode is looked up in Open Food Facts, anything else gets the Gemini vision estimate (OpenRouter fallback). The logged description comes from the photo, and the photo is not stored. `content_type` is `image/jpeg`, `image/png`, `image/webp`, `image/heic` or `image/heif`, and the decoded image is at most 8 MB. This route accepts bodies up to about 11 MB; other routes keep the 2 MB default.

### `PATCH /v1/food/{id}`

Body: `{"description": "two eggs, no toast", "revision": 0}`. Re-estimates the description and replaces the meal's nutrition and tags, keeping its time. `revision` is the value from the list; a meal changed since (for example corrected in Signal) is `409` with code `meal_changed`, and nothing is written. For a Signal meal, the edit is appended to its conversation facts, so a later Signal reply correction builds on it. Returns `200` with the day.

### `POST /v1/food/{id}/correct`

Signal's meal-reply correction and `/correctfood`, through the same `health_coach::meal_updates` and `revise_food_log`. Body: `{"revision": 2, "correction": "paneer, not eggs; half the bowl"}`, optionally with `"photo"` as in `POST /v1/food` (then `correction` is an optional 0-500 character caption; without a photo it is required, 1-500).

- The meal keeps its id, member and eaten time, and stays on its day. A text correction goes to Gemini's correction prompt with the meal's description and its user facts (a Signal meal's conversation facts, or for an app meal the facts kept in `food_log_facts`): it changes only the ingredient or portion it names, keeps the rest, and the correction is appended to the facts in the same transaction as the revision. A photo fills in details without overriding stated facts.
- `200` `{"status": "updated", "day": {…}}` with the day, as `GET /v1/food`. For a member linked to Google Health it adds `"remote": "synced"`, or `"pending"` when the local revision is saved but the Google replacement isn't; `/sync` finishes it.
- `200` `{"status": "clarify", "question": "Which part is paneer?"}` when the correction is ambiguous or contradicts itself. Nothing is written; send a new correction with a new key.
- `409 meal_changed` for a stale `revision`; `422 barcode_update` for a barcode photo (a barcode is one product, not the meal); `422` for a photo that isn't food or doesn't describe the meal; `502` when the estimate fails (nothing written). The route accepts bodies up to about 11 MB, like `POST /v1/food`.

### Watchlist flags

`POST /v1/food` and `POST /v1/food/{id}/correct` add `"watchlist_flags": [{"condition": "Skin symptoms", "tags": ["dairy"]}]` to the day when the meal has a tag on one of the caller's condition watchlists, as Signal's food confirmation does. Each tag is flagged once per member and day, and counts as delivered with the response (a replay returns the same flags). Only the caller's own conditions are checked; the field is absent otherwise.

### `DELETE /v1/food/{id}`

No body. Removes the meal from its day's totals. Returns `200` with the day.

### `POST /v1/food/clear` and `POST /v1/food/adjust`

Signal's `/clearfood` and `/adjustfood`, through the same `health_coach::clear_food_day` and `replace_food_day_totals`. Both act on **today only**: `date` must be the household's today, else `422` with `code: "not_today"`.

- `clear`, body `{"date": "2026-10-27"}`: removes the meals logged on that day when the request starts (and their Google Health logs). A meal logged afterwards is kept. External nutrition and activity stay. While an earlier clear's deletion is unfinished, a retry (or Signal's `/clearfood`) resumes exactly the meals it recorded instead of selecting again.
- `adjust`, body `{"date": …, "calories": 2000, "protein_g": 150, "carbs_g": 200, "fat_g": 60}`: clears the same way, then records one `Manual adjustment: …` entry so the day's macros equal those totals. Calories 0–20000 (whole), grams 0–2000, else `422`. Micronutrients and activity stay.

Both return `200` with the requested day; the today check runs inside the idempotent write, so a saved request replays after midnight. A `502` says what state it left: `code: "not_changed"` (nothing changed), `"deletion_pending"` (meals kept, deletion recorded; retry the same request or let `/sync` finish it; an adjust is not applied) or `"adjustment_failed"` (meals removed, totals not saved). Retry with the same `Idempotency-Key`. Known limit: an adjust whose meals were already removed reselects on retry, so a meal logged in between would be replaced too; Signal's `/adjustfood` behaves the same.

### `GET /v1/food/trends`

`days` 7–90 (default 28), Signal's `/trends` window. `summaries` are the member's `health_family_summary` rows in the window, oldest first: `{date, calories, protein_g, carbs_g, fat_g, fiber_g}`. Days without a summary are absent; the app averages only days that have one. `goals` holds the member's `nutrition_goals` from `config.yaml` (`calories`, `protein_g`, `carbs_g`, `fat_g`, `fiber_g`; `null` when unset). Goals are read-only: there is no write endpoint.

### Food errors

- Another member's meal id is `404`, the same as a missing one.
- A failed nutrition estimate or photo analysis is `502` and writes nothing; retry with the same key.
- A photo that isn't food, or has an unsupported type, bad base64 or more than 8 MB, is `422`.
- With Google Health credentials, adds and edits are pushed as Signal pushes them. A failed push keeps the local meal and is retried on the next sync. A delete whose Google cleanup fails is `502`: the deletion stays recorded and the meal hidden, and a retry or the next sync finishes it.

## Wellbeing

The chosen profile's own conditions, watchlists and check-ins, through the same `health_coach::conditions` and `condition_trends` services as Signal's `/watch`, evening check-in and `/trends`. Only that member's rows are read or written; there is no household view, and a member without `health_conditions` gets empty lists. Dates are household-timezone days.

### `GET /v1/health/conditions`

`{"conditions": [{"id": "skin", "label": "Skin symptoms", "check_in": true, "lag_window": [1, 3], "notes"?: "…", "watchlist": ["dairy"]}], "tags": [{"tag": "dairy", "label": "Dairy", "description": "…"}]}`. Conditions come from `config.yaml` and can't be edited through the API.

### `PUT` and `DELETE /v1/health/conditions/{id}/watchlist/{tag}`

No body. Adds or removes the tag on that condition's watchlist; a repeat is a no-op. Returns `200` with the `GET /v1/health/conditions` body. An unknown condition is `422 unknown_condition`, an unknown tag `422 unknown_tag`.

### `GET /v1/health/checkins`

`?from=YYYY-MM-DD&to=YYYY-MM-DD`, inclusive, at most 90 days. By default it covers the days a check-in can still be written for: today and the 7 before. Returns `{"today", "from", "to", "checkins": [{"date", "condition_id", "score", "note"?}]}`. A skipped day has no entry.

### `PUT` and `DELETE /v1/health/checkins/{date}/{condition_id}`

`PUT` body: `{"score": 0-5, "note"?: "…"}` (note at most 200 characters). It upserts that day's score and note, as the evening check-in does; `DELETE` removes it, so the day reads as skipped. The date must be today or up to 7 days back (`422 date_out_of_range`), checked inside the idempotent write so a saved request replays later. An unknown condition is `422 unknown_condition`. Both return `200` with the `GET /v1/health/checkins` body for that one day.

### `GET /v1/health/trends`

`days` 7–90 (default 28), ending today. Each condition has `checkins`, its `watchlist`, every day of the window (`date`, `score` or `null`, `sleep_hours` or `null`, `watch_hits`: watchlist tags logged in the lag window before that day, and `food_covered`), and `comparisons`: `{tag, difference, pairs}` only when at least `thresholds.comparison_pairs` sleep-matched day pairs exist. `thresholds` carries Signal's minimums (`timeline_checkins` 7, `comparison_pairs` 10, `sleep_caliper_hours` 0.5). The numbers are descriptive; clients must not word them as causes.

## Finance

The chosen profile's money: its own accounts plus joint ones, the same scope as Signal's DM replies (see [Finance commands](commands/finance.md#who-sees-what)). Rows from email triage and receipts belong to the member who owns the triaged mailbox. An account with no owner is visible to nobody. A row outside the scope reads as `404`, never `403`, so a response can't confirm that someone else's account or transaction exists. Dates are household-timezone days.

### `GET /v1/finance/categories`

`{"categories": [{"name": "Groceries", "group": "Food", "kind": "expense"}]}`, in display order. `kind` is `expense`, `income`, `transfer` or `investment`; only `expense` counts as spending. The list is fixed; budgets name a group or a category from it.

### `GET /v1/finance/accounts`

`{"accounts": [{"id", "institution", "name", "type", "owner", "last_import_at", "last_transaction_at"}]}`, the member's accounts first, then joint ones. `type` is `chequing`, `savings`, `credit`, `investment`, `loan` or `null`. `owner` is the member ID or `joint`. `last_import_at` is the newest successful CSV import for the account; both timestamps are RFC 3339 or `null`.

### `GET /v1/finance/transactions`

`?from=YYYY-MM-DD&to=YYYY-MM-DD`, inclusive, at most 90 days (the last 30 by default). Optional filters: `account` (an account ID), `category` (a category or group name), `q` (text the merchant contains, ignoring case) and `hidden=true` (include hidden rows). Returns `{"from", "to", "transactions": [...]}`, newest first. Each row has `id`, `date`, `timestamp`, `amount` (signed cash flow in `currency`: negative is money out), `currency`, `merchant`, `category`, `group`, `kind`, `account` (statement rows only), `source` (`statement`, `email` or `receipt`), `notes` (when set) and `hidden`.

Edits are already applied. An email row that a statement row covers (same amount within 3 days) is left out, so nothing appears twice; the `email` rows that remain are not on a statement yet.

### `PATCH /v1/finance/transactions/{id}`

Body: any of `category` (a name or alias from the taxonomy), `merchant` (at most 100 characters), `notes` (at most 500) and `hidden`. An absent field stays as it is. `null`, or blank text, resets category or merchant to the imported value and clears notes. Returns `200` with the updated row. An unknown category or an empty body is `422`; a row outside the scope is `404`. Edits are stored apart from the ledger, so re-importing a file never undoes them, and they apply to every report, including Signal's `/monthly`, `/budget` and budget alerts. Hidden rows leave every report. An edit belongs to the row, so an edit to a joint row shows for both members.

### `GET /v1/finance/overview`

`?month=YYYY-MM`, this month by default. Returns `{"month", "currency", "income", "spending", "net", "spending_by_group": [{"group", "amount"}], "budgets": [{"category", "spent", "limit", "pct"}]}` in the base currency, rounded to cents. Spending is purchases minus refunds; transfers and investments are left out, as in `/monthly`. Budgets are household-wide but count only the member's visible spending.

## Request logs

Every request logs one line:

```text
api_request method=GET route=/v1/me status=200 duration_ms=0 device=kitchen_ipad member_id=jordan tailscale_user="alex@example.com"
```

- `route` is the route pattern, not the raw path. Requests that match no route log `<unmatched>`.
- `device` is `-` when the token is missing or matches no device. A `403` still logs the device that asked.
- `member_id` is `-` when the request names no profile or its profile was rejected.
- `tailscale_user` is the `Tailscale-User-Login` header, or `-` if it is missing. It is logged only and does not affect authorization.
- Tokens and request bodies are never logged.

## Shutdown

On Ctrl-C, or when another coordinator task exits, the API stops accepting connections. It then waits up to 5 seconds for in-flight requests to finish.
