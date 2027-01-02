# UAT — User Acceptance Test Script (chat + suite apps)

This is the acceptance script for the chat experience, the apps it drives, and
the multi-user collaboration surfaces. It answers two questions: **does a real
person, typing a normal sentence, get the result they asked for, in an app they
can then use?** and **can two or more people work on the same object without
losing each other's work?**

- **Part I — 100 chat scenarios**, ten per vertical. Every phrase is written the
  way a user types it (Portuguese and English mixed, typos included where they
  are part of the phrase).
- **Part II — collaboration UAT** (Docs, Sheet, Slides, Canvas, Plan, Tasks,
  Notes, notifications, desktop standalone, peer network, accessibility). Part II
  covers **only behaviour implemented on `ci-fast`**; every vertical cites the
  modules that make it real. Features with no implementation are listed in
  [II.9 Out of scope](#ii9-out-of-scope--no-implementation-on-ci-fast) and must not
  be filed as failures.
- Each step ends in an explicit **OK** condition. A step is `PASS` only when the
  condition is observed; anything else is a failure with evidence.
- Where a scenario is **known to fail today**, it carries a `Reported` line with
  the date and the symptom. That line is the evidence to beat, not a waiver: the
  scenario still has to pass.

## How to run

1. Open the bot's chat (`https://<bot>.<platform>/`) and log in.
2. Send the phrase exactly as written. Do not "help" the bot.
3. Follow the numbered steps. Mark each `PASS` / `FAIL`, screenshot the failure
   and copy the console/network error.
4. A vertical passes when all ten scenarios pass. A release needs all ten
   verticals.
5. File one issue per failed scenario using its ID in the title
   (`UAT DOC-03: …`).

### Production direct app URLs and org sessions

Production browser UAT opens each app through its direct route
`https://<bot>.<platform>/<appname>` (for example
`https://pragmatismo.generalbots.org/hr` or `/pos`, `/store`, `/calendar`),
not the legacy desktop query form `/suite/desktop.html?app=...`. The suite app
route resolves the app shell and signed-in workspace directly and must remain
usable on reload and direct navigation.

Use the target organization's two production identities from the private
`~/.prod` file (`PROD_USER1_*` and `PROD_USER2_*`, typically the organization's
two named users, such as the `rodriguez` and `eric` accounts for Pragmatismo).
Sign in through `https://login.generalbots.org/` and
`POST /api/cloud/auth/login`; reuse the resulting signed-in cookie session or
owner-only cookie file
(`~/.cache/vibe/tmp/lp_session_cookies.json`) read-only across lanes. Never
print passwords, tokens or cookie values in logs, evidence, comments or
repository files. If a session expires, refresh it once through the login
origin; do not switch to `/api/auth/login` or hardcode another tenant.

### Local Alice and Bob sessions

Use this on a private Linux development machine with the rootless stack
running Obscura, Python 3 with `websockets>=15`, and the
Rust toolchain from `./DEV-DEPENDENCIES.sh --user`. The launcher uses the
suite on localhost port 3000 and the local directory on port 8300. Set
`BOTSERVER_STACK_PATH` for a non-default stack.

| Explicit command | Result |
| --- | --- |
| `./scripts/local-uat.sh --check` | Start two isolated Obscura browser sessions, sign in, verify both desktop identities after reload and exit. A failure returns a nonzero status. |
| `./scripts/local-uat.sh --cdp` | Run the same checks and keep both browsers open. The last two endpoint lines identify Alice and Bob. Stop the launcher with Ctrl+C after testing. |
| `./scripts/local-uat.sh --status` | Show the active browser endpoints for this checkout without signing in. |
| `./scripts/local-uat.sh --stop` | Close the local CDP sessions created by this launcher. The stack, accounts and saved files remain available. |
| `./scripts/local-uat.sh --restart` | Stop those sessions and run `--cdp` again with fresh profiles and the same test accounts. |

Save any browser-only drafts before stopping. The lifecycle commands use Linux
process handles and require Python 3.9 or later. If the stack is stopped, start
`./restart.sh --user` first and wait for the services to become ready.

The first run creates two uniquely named test users. Subsequent runs reuse
their owner-only credentials in `~/.cache/vibe/tmp/gb-uat-*/`. Keep this
directory private and out of artifacts. The browser uses the normal
`/api/auth/login` endpoint and its session cookie. Each `/api/auth/me` result
must match the authenticated email, ID and organization. After both first
logins the launcher uses the local stack’s OpenBao and PostgreSQL clients to
assign ordinary membership in a dedicated UAT tenant, organization and active
branch. Alice and Bob share a local allowance of 1,000,000 API calls per day
for desktop polling. The launcher raises smaller finite limits on existing UAT
branches and preserves higher or unlimited settings. The launcher renews the sessions after adding memberships and checks Drive before and after
reload. It refuses an account already bound to another organization.

Anyone who can
connect to a debugging port can control that session. Never forward these
loopback endpoints or publish them as service previews.

The browser check covers an already provisioned stack. Run it explicitly
after startup. `./restart.sh --user --uat` verifies directory logins only.
Use a separate UAT case for the interactive login form or a fresh installation.

## Progressive UAT — CI first, visible browser, parallel lanes

UAT is a continuous evidence loop, not a final gate. The fastest reliable model
is **CI builds and tests while visible browser lanes verify production and
offline agents prepare the next issues in parallel**. Never sit idle waiting for
CI or a deploy: start or continue non-overlapping work, then attach the browser
evidence when the deployed commit is ready.

### 1. CI and deploy are the first lane

- Push the focused commit and let CI/`srv1-bot-deploy` run the build, guards and
  tests. Do not duplicate local Rust builds on the workstation; run only the
  cheap checks locally (`node --check`, focused offline JS tests,
  `git diff --check`, and targeted Rust syntax/format checks when available).
- Before any production browser assertion, read `/api/product` and require the
  deployed `commit` prefix to match the pushed commit. A stale UI synced with a
  direct static push is not evidence for backend changes.
- Static-only `botui/ui/*` fixes may be synced to production after commit, but
  backend/API changes wait for the normal deploy. Never bypass a red guard or
  hand-sync a stale UI tree while CI is red.

### 2. Reuse Obscura processes and the Python CDP driver on this machine

- Keep **one dedicated Obscura process per simultaneous user** and reuse
  each process with its Python CDP driver across scenarios. For an Alice/Bob
  test, run exactly two isolated Obscura processes and one authenticated
  page per process; never share a browser profile, cookie jar, or debugging
  endpoint between identities.
- Use a **tab pool** (maximum 4 tabs, one per active issue). Recycle a finished
  issue's tab immediately; never launch a fresh browser per assertion or per
  agent. One short Python script = one action; print compact JSON state and stop.
- Recycle worker state per run: use a per-run download/profile directory, wait
  for downloads by comparing the directory before/after (unique fixture titles
  avoid filename collisions), and remove disposable profiles and orphan
  worker processes after the run.
- Reuse the shared CDP helper rather than duplicating login/navigation code in
  each script. Credentials come only from the machine's ignored secret files;
  never print or persist passwords/tokens.

#### Browser persistence and tool recovery

- Treat each existing browser session as a shared UAT resource. Keep the
  currently running Obscura processes and the Alice/Bob sessions open
  between actions and issue checks; do not stop, replace, or relaunch them
  just because a tool call or UI bridge failed.
- Reuse the existing CDP endpoint and pages first. Check the endpoint and
  `./scripts/local-uat.sh --status` before creating anything new. A new page is
  allowed only when an active issue has no reusable page and the tab pool limit
  is still respected.
- If the desktop/UI automation bridge is unavailable, record the exact bridge
  error, preserve the running browser and Obscura processes, and continue
  with the supported Python-over-CDP helper or other non-destructive checks.
  Do not claim browser PASS from an offline-only check, and do not close the
  UAT session merely to recover a tool.
- Only `./scripts/local-uat.sh --stop` or an explicit operator request may
  close the UAT browser sessions. Never close either Obscura process as
  part of routine cleanup or tool recovery.

### 3. Parallelism without collisions

- While CI/deploy runs, fan out up to 8 **offline** code agents on disjoint files
  and different issues (one issue per agent, explicit file ownership, no
  browser, no commit/push). License/integration maps and UI/app areas stay
  disjoint so the driver can commit per area later.
- Run browser UAT as a separate lane from offline edits: interactive production
  checks wait for the deployed commit, while offline regression tests, locale
  parity checks and fixture prep continue in parallel.
- When an agent returns, verify its focused offline output before committing.
  Commit per issue/area with explicit paths; rebase/push once the worktree is
  quiet so in-flight edits are never autostashed or mixed into another batch.
- Keep lanes moving in waves: **build in CI → offline agents + fixture prep →
  visible browser evidence → cleanup/fix → repeat**. A blocked step in one lane
  must not stop the others.

### 4. Progressive evidence and closure

- Every browser run records: `/api/product` commit prefix, the reused
  Obscura process, a compact `criterion | observed | PASS/FAIL` table, JSON evidence
  under the run directory, screenshot paths, and real artifact validation
  (ZIP/OOXML package inspection and LibreOffice substitution when native
  Microsoft Office is unavailable).
- Clean up every disposable document/sheet/deck/fixture produced by the run and
  record the cleanup HTTP statuses. Treat leaked fixtures as a failed cleanup,
  not as accepted noise.
- Close an issue only when every acceptance criterion has observed PASS; otherwise
  leave it open with the exact FAIL/GAP and continue the loop with the next
  issue. Do not wait for a perfect batch to advance the other lanes.

## Sample data layers (#4662)

The demo data has one common app package in `botsampledata`
(`botserver/crates/botsampledata/src/branch/`) with the ten UAT verticals as
overlays composed over it — no eleventh vertical for app coverage. `APP_LAYERS`
classifies every registry app as `common`, `overlay`, `client_fixture` or
`blocked`; `sampledata preview` separates common-pack rows from vertical-overlay
rows; `sampledata enable --overlay <name|all>` composes overlays atomically and
`sampledata disable --overlay <name>` removes only overlay ledger rows. Blocked
surfaces (mail sends, campaigns, social posts, checkout/payments,
vault secrets, operator-owned connections/config, VM provisioning, live
monitors and live external data) never write sample rows. Settings → Sample
(#4244) keeps the ten industry/locale workday packs and their Drive files; see
`botbook/src/07-user-interface/apps/sample.md` for the contract.

On a clean, dedicated sample branch, compare preview with the ledger after
two enables with all overlays. Expect 330 common entries in 35 modules and
one entry per overlay (340 total). Disable only `documents` and verify that
its count falls to zero while every other count stays unchanged. Re-enable
it and compare all 45 counts with the first run. Check actual app visibility
separately with both members. Translation fixtures must leave account
spending untouched.

Representative layer checks for the shared fixtures:
`node scripts/tests/issue_4662_sample_layers_offline.js` (common/overlay/
blocked ownership, inactive Automations, Meet/workspace/tasks fixtures and
preview sections), `node scripts/tests/issue_4662_office_drive_offline.js`
(personal Drive bucket/keys, share/star paths, retry and retention docs),
`node botui/ui/suite/tests/issue_4725_automations_retry_offline.js`,
`node botui/ui/suite/tests/issue_4754_meet_fixture_offline.js`,
`node botui/ui/suite/tests/issue_4542_org_home_offline.js`,
`node botui/ui/suite/tests/issue_4301_tasks_release_checklist_offline.js` and
`node botui/ui/suite/tests/issue_4311_tasks_redistribution_checklist_offline.js`.
These are offline source checks, not browser UAT evidence.

Live UAT fixture prep now also includes: the Tasks redistribution fixture
(`Sample six-hour task with two hours logged` assigned to the Timeclock-linked
sample actor, backups with 5h/3h capacity and `safety` skill, one approved
leave and one missing-skill candidate); the Meet ready-media recording and
saved transcript (`recording-ready` / `transcript-ready` plus deterministic
`meet_ready_media.webm` bytes in the sample Drive bucket); the Automations
paused non-email webhook delivery schedule/run (`schedule-local-webhook` /
`run-local-webhook`) with a simulated local outcome; the Chat delayed-reply
fixture (`delayed_reply` in `sample-chat.json` and the 1500 ms
`chat-fixture-delay-ms` config); and the Organization Home admin owner
membership plus employee/admin `organization_home` landing settings for the
seeded Product Workspace. Their offline checks are
`node scripts/tests/issue_4311_tasks_redistribution_fixture_offline.js`,
`node scripts/tests/issue_4754_meet_ready_media_offline.js`,
`node scripts/tests/issue_4725_automations_delivery_fixture_offline.js`,
`node scripts/tests/issue_4375_chat_delayed_reply_fixture_offline.js` and
`node scripts/tests/issue_4542_org_home_admin_seed_offline.js`.

## Two-user offline readiness matrix (#2996)

This matrix is the offline preparation for the day-by-day, two-identity UAT
across **Chat, Drive, Goals, Email/Mail, Calendar and Meet** on branch
`integrate-mpp`. It records fixtures, deterministic IDs, offline tests,
localization and documentation; it is **not** live UAT evidence. Every row
still needs browser evidence from two distinct identities in two browsers
(`./scripts/local-uat.sh --cdp`, browser A = Alice, browser B = Bob) before the
epic or its child cases can close.

The two-user workspace provisioner (`scripts/uat_workspace.py`) creates a
fixture-keyed `uat-<hash>` tenant/organization/branch and assigns both Directory
identities as ordinary members. It also creates a private bot with model and
context providers disabled when the branch has no bot. The Workspace app checks
the bot's organization and branch. Verify that both signed-in sessions receive
HTTP 200 from `/api/ui/workspaces/current/pages`. Branch-scoped sample rows come from the common
sample pack in `botsampledata` (`botserver sampledata enable --branch <uuid>
--yes --overlay all`; `preview` is read-only) or from the sample tenant seeded
on boot. There is no dedicated `POST /api/<app>/fixture` route for these six
apps in the current tree: Drive, Goals, Calendar and Meet use their common-pack
modules, Chat is a client fixture and Mail is blocked for outbound data but
ships a deterministic read-only sample mailbox. Adding per-app fixture routes
would need shared route registration in `botserver/src/main_module/routes/`
(not changed by this offline lane).

| App | Deterministic fixture / isolation contract | Offline tests | Localized strings | BotBook | Live two-user evidence still required |
|---|---|---|---|---|---|
| **Chat** | `PackLayer::ClientFixture` in the common pack (`branch/layers.rs`, no real-tenant rows). The sample branch boot seed (`botsampledata/src/db/seed_chat.rs`, #4734/#4375) adds two deterministic localized conversations for the sample user, the `sample-chat-notes.txt` attachment reference plus its Drive object and encrypted owner marker, the sample bot's `chat-fixture` config and deterministic delayed-reply fixture (`delayed_reply.delay_ms` = 1500 / `chat-fixture-delay-ms`); the gated fixture provider (`botserver/src/llm/sample_chat_fixture.rs`) streams deterministic no-paid-LLM replies and localized suggestion/tool chips only for that sample bot. Sample bot prompt stays at `sample.gborg/sample.gbai/sample.gbot/PROMPT.md` (`botsampledata/drive.rs`); history/ownership is enforced per identity (`chat_history/*`, `core/bot/ws/handler.rs`). | `botui/ui/suite/tests/issue_4344_chat_ws_legacy_account_offline.js`, `issue_4554_chat_workshop_browser_plugin_offline.js`, `issue_4620_mail_followup_handoff_offline.js`, `issue_4634_taskbar_mail_chat_search_offline.js`, `issue_4375_chat_tabs_preserve_offline.js`, `issue_4734_chat_error_localization_offline.js`, `issue_4734_chat_fixture_runtime_offline.js`; `botserver/src/core/bot/ws/suggestions.rs` tests; `botsampledata/src/db/seed_chat.rs` and `botserver/src/llm/sample_chat_fixture.rs` tests; `botui/ui/suite/chat/projector-inline-state.js` key coverage. | `ui-app-strings.ftl`, `ui-chat.ftl` (projector + conversation + fixture suggestion keys all ten locales), `errors.ftl` (chat/model/attachment/Drive errors all ten locales). | `botbook/src/07-user-interface/apps/chat.md` (Sample workspace) | Day 1: greeting + suggestions, normal turn, TOOL_EXEC type 6, multi-turn history; fixture attachment send/reload and resume without duplicates; Alice and Bob see only their own sessions/history. |
| **Drive** | Common-pack `office` module (`branch/common/office.rs`) owns `drive_files`, `drive_shares`, `drive_starred`: four base files plus five `GB-COLLAB-*` files, shares and a star, all `row_id(branch, module, key)` UUIDv5, branch-bound, `ON CONFLICT (id) DO NOTHING`. Fixture bytes, metadata rows, share grants and star paths use the dedicated sample user's personal Drive (`user-<id>` bucket, `users/<id>/` keys); bytes are written only for the dedicated sample branch and sample user, re-enable fills missing objects without overwriting edits, and disable retains uploaded bytes. | `scripts/tests/issue_4662_office_drive_offline.js`, `botui/ui/suite/drive/tests/issue_4663_archive_preview.test.js`, `issue_4663_compress_api.test.js`, `issue_4620_mail_followup_handoff_offline.js`; `botdrive` `drive_handlers/{read_scope_tests,share_guard,version_restore_tests,public_link_tests}.rs`; `botsampledata` branch tests. | `ui-app-strings.ftl`, `ui-drive.ftl`, `drive-intake.ftl`, `drive-archive.ftl`, `errors.ftl` (`chat-drive-*` all ten locales). | `botbook/src/07-user-interface/apps/drive.md` (maintained in its own lane), `sample.md` | Day 2: upload/download/preview, share Alice→Bob, private vs shared visibility, move/rename/delete; cross-user visibility rules. Issues #3031 and #3033 are closed; verify their fixes in the day-2 live sweep. |
| **Integrations** | With debug sample data enabled, verify the dedicated sample bot shows the disabled source and destination and Sample ETL sync. As the primary sample user check inactive key metadata and 200 and 502 delivery history. Run a local preview and restart to check for duplicates. | `botui/ui/suite/integrations/tests/issue_4746_integrations_mvp_offline.js` and `integration_catalog/fixture_db_tests.rs` | `integrations.ftl` | `botbook/src/07-user-interface/apps/integrations.md` | Check that another member sees the shared job but cannot read the owner’s webhook history. |
| **Goals** | Common-pack `goals` module (`branch/common/workplace.rs:seed_goals`) seeds one objective and one key result with deterministic branch IDs and `gb-sample` tag; sample tenant also carries the clothing-retailer pack + check-ins/comments/task/project links (`db/goals_pack/fixture.rs`, #4744). | `botui/ui/suite/tests/issue_4294_goals_chat_goal_offline.js`, `issue_4299_goals_initiatives_ui_offline.js`, `botui/ui/suite/goals/tests/issue_4297_growth_plan_review_retry_offline.js`; `botsampledata` `db/goals_pack/fixture_tests.rs`; branch fixture tests. | `goals.ftl`, `errors.ftl` (`error-goals-automation-*` all ten locales). | `botbook/src/07-user-interface/apps/goals.md` (Sample workspace) | Day 3: create/edit/complete per user, progress/history, list/filter, no cross-user leakage; verify the closed #3037 private-visibility fix live. |
| **Email / Mail** | `PackLayer::Blocked` for outbound rows; sample mailbox fixture attaches only to sample-org users (`botsampledata/email.rs`, `email_fixture.rs`, `email_objects.rs`): deterministic UUIDv5 messages/folders/labels/draft/rule/signature, no SMTP/IMAP send; local sends are recorded locally with explicit no-external-send state. | `botui/ui/suite/tests/issue_3680_mail_narrow_offline.js`, `issue_4620_mail_followup_handoff_offline.js`, `issue_4634_taskbar_mail_chat_search_offline.js`; `botsampledata/src/email_fixture.rs` tests (including per-user fixture IDs); `botemail` crate tests. | `email.ftl`, `ui-productivity.ftl` (mail keys), `errors.ftl` (`mail-ui-*`/model/attachment keys all ten locales). | `botbook/src/07-user-interface/apps/mail.md` (Sample mailbox fixture) | Day 4: compose/send/reply/forward/attachments/folders/search between Alice and Bob on a live stack (requires configured transport for real delivery or documented local delivery state). |
| **Calendar** | Common-pack `calendar` module (`branch/seed.rs:seed_calendar` + `branch/common/extras.rs:calendar`) seeds calendar, two private events, room resource and attendee with branch-bound UUIDv5 IDs and `ON CONFLICT`; invitations/RSVP rows persist through `calendar_event_attendees` (`botcalendar/src/invitations.rs`). | `botui/ui/suite/tests/issue_4656_contact_calendar_events_scope_offline.js`, `issue_4620_mail_followup_handoff_offline.js`; `botcalendar` tests (`tests.rs`, `invitations.rs`, `imip*_tests.rs`, `scope.rs`, `free_slots_tests.rs`); branch fixture tests. | `ui-productivity.ftl` (calendar keys; `calendar-tasks.ftl` in es/pt-BR), `errors.ftl` calendar errors (all ten locales). | `botbook/src/07-user-interface/apps/calendar.md` | Day 5: create event, invite Bob, accept/decline, edit/delete, timezone/recurrence; no cross-user leakage. |
| **Meet** | Common-pack `meet` module (`branch/common/platform.rs:seed_meet`) seeds a branch-scoped room `SAMPLE-ROOM-<branch_suffix>`, published minutes, open action and the #4754 fixture (two branch-scoped scheduled rooms `GB4754-<suffix>-A/B`, participants, chat, polls, metadata-only recordings, transcripts and one ready-media recording/transcript backed by deterministic `meet_ready_media.webm` fixture bytes) with branch-bound UUIDv5 IDs and `ON CONFLICT`; meeting rooms are branch-scoped `meeting_rooms` and the boot and branch paths share the same canonical fixture. No live call, invite or paid provider is created. | `botui/ui/suite/tests/issue_4620_mail_followup_handoff_offline.js`; `botmeet` tests (`secret_resolution_tests.rs`, signaling/room/store/webinar suites); branch fixture tests. | `meet.ftl`, `minutes.ftl`, `webinar.ftl`, `errors.ftl` (all ten locales). | `botbook/src/07-user-interface/apps/meet.md` | Day 6: Alice creates room, Bob joins from second browser, media controls, participant list, in-meeting chat, end session; live WebRTC/TURN requires two real browser sessions. |
| **Photos** | Sample fixture owns three deterministic 64×64 PNG objects plus `drive_files` rows under the sample user's user-scoped bucket; the album membership fixture is browser-local and idempotent. The editor keeps crop/adjust/save-copy/wallpaper explicit and never changes the source until the user confirms. | `issue_4763_photos_fixture_offline.js`, `issue_4763_photos_editor_bridge_offline.js`, `issue_4763_photos_editor_crop_offline.js`, `issue_4763_photos_decode_state_offline.js`, existing `issue_4763_*offline.js`; `botsampledata` Photos fixture tests. | `photos.ftl` fixture/editor keys in all ten locales. | `botbook/src/07-user-interface/apps/photos.md` | Day 7: Alice browses the three Drive photos, opens lightbox, selects all three, saves/reopens an album, edits crop/adjustment, saves a copy, and explicitly applies that copy as wallpaper. Bob uses an isolated Obscura process; no album or private object crosses users. Obscura image decoding must be recorded as a limitation if it reports zero natural dimensions. |

### Identity isolation checks (both browser sessions)

These checks are part of every live day and are **not** satisfied by the
offline source/fixture guards below. Alice (browser A) and Bob (browser B) must
use two isolated browser profiles and debugging endpoints; never share cookies,
localStorage or a browser profile between identities. Both identities resolve
distinct `/api/auth` ids inside the same fixture-keyed `uat-<hash>` workspace.
Record in the live evidence that both `/api/auth` ids are distinct and include
the negative cross-user check for each day:

- **Chat:** Alice and Bob see only their own sessions/history; a socket welcome
  with a mismatched account/user identity is closed with 4008.
- **Drive:** unshared private files stay hidden; explicit shares grant only the
  shared bucket/path; write actions require a matching write grant and a read
  grant or another path/bucket is refused.
- **Goals:** private objectives, links, comments and activity stay owner-scoped;
  Bob cannot see Alice's private objective in lists, search, links or activity
  (closed #3037 fix must be verified live).
- **Mail:** per-user fixture IDs never overlap between Alice and Bob and the
  sample mailbox attaches only to sample-org members; account-scoped search and
  folders stay isolated.
- **Calendar:** private events and attendee/RSVP rows stay scoped to the
  owner/invited users; the uninvited identity cannot list or edit them.
- **Meet:** Alice and Bob join the same room from two isolated profiles; the
  participant list shows distinct identities and in-meeting chat/room membership
  stays scoped to that room/branch.

### Day 7 regression sweep criteria (not yet run in this offline lane)

The day-7 sweep is the closure gate for this matrix and is not waived by any
offline check. It must:

- re-run every defect case from days 1-6 with both identities
- confirm each fix with browser evidence and issue links
- leave remaining defects open and documented
- re-verify closed issues #3031, #3033 and #3037 in the live two-browser sweep
- re-verify live Docs collaboration defects from the 2026-12-24 slice without
  waiving them
- produce per-criterion PASS/FAIL table with screenshot and API/session evidence
  for Alice and Bob
- do not mark #2996 or the day-7 sweep PASS until every criterion has live
  evidence

Each defect/regression row uses the issue record format
`app | day | user(s) | steps | expected | observed | PASS/FAIL | screenshot path`.

### Offline check commands (no browser, no server)

```bash
# Readiness manifest/guard and day-flow contract tests
node scripts/tests/issue_2996_two_user_readiness_offline.js
node scripts/tests/issue_2996_two_user_day_flows_offline.js
node scripts/tests/issue_2996_two_user_isolation_offline.js

# Existing JS source/offline suites for the six apps
node botui/ui/suite/tests/issue_4344_chat_ws_legacy_account_offline.js
node botui/ui/suite/tests/issue_4375_chat_tabs_preserve_offline.js
node botui/ui/suite/tests/issue_4734_chat_error_localization_offline.js
node botui/ui/suite/tests/issue_4734_chat_fixture_runtime_offline.js
node botui/ui/suite/tests/chat_error_history_and_suggestions_offline.js
node botui/ui/suite/tests/automations_run_csrf_and_fixture_offline.js
node botui/ui/suite/tests/issue_4554_chat_workshop_browser_plugin_offline.js
node botui/ui/suite/tests/issue_4620_mail_followup_handoff_offline.js
node botui/ui/suite/tests/issue_4634_taskbar_mail_chat_search_offline.js
node botui/ui/suite/tests/issue_4656_contact_calendar_events_scope_offline.js
node botui/ui/suite/tests/issue_3680_mail_narrow_offline.js
node botui/ui/suite/tests/issue_4294_goals_chat_goal_offline.js
node botui/ui/suite/tests/issue_4299_goals_initiatives_ui_offline.js
node botui/ui/suite/tests/issue_4296_baseline_offline.js
node botui/ui/suite/goals/tests/issue_4297_growth_plan_review_retry_offline.js
node botui/ui/suite/drive/tests/issue_4663_archive_preview.test.js
node botui/ui/suite/drive/tests/issue_4663_compress_api.test.js

# Rust fixture/branch guards (CI)
cargo test -p botsampledata branch::tests
cargo test -p botsampledata email_fixture
cargo test -p botcalendar
cargo test -p botmeet
```

### Day-by-day live UAT checklist (not yet run in this offline lane)

| Day | App | Two-browser cases (Alice = user1, Bob = user2) | Evidence to attach |
|---|---|---|---|
| 1 | Chat | greeting/suggestions; multi-turn; TOOL_EXEC type 6; own-history isolation | screenshots + session/identity JSON per user |
| 2 | Drive | folder nav; upload/download/preview; share Alice↔Bob; private vs shared; move/rename/delete | before/after listing per user + HTTP status |
| 3 | Goals | create/edit/complete each user; progress; list/filter; no cross-user leakage | objective IDs per owner + per-user list JSON |
| 4 | Mail | compose/send Alice↔Bob; inbox/reply/forward; attachments; folders/search | message IDs/subjects per mailbox + API status |
| 5 | Calendar | create event; invite Bob; accept/decline; edit/delete; timezone/recurrence | event IDs, attendee RSVP rows, both calendars |
| 6 | Meet | create/join room from both browsers; A/V controls; participants; in-meeting chat; end | both-browser room/participant evidence |
| 7 | Regression | re-run every defect case from days 1–6; confirm fixes; leave open defects documented | per-criterion PASS/FAIL table + issue links |

Previously tracked issues #3031 (Drive write permission), #3033 (Drive drop-box)
and #3037 (Goals private visibility) are closed in code and must still be
verified in the live sweep rather than treated as open gaps. Live Docs
collaboration defects from the 2026-12-24 slice remain tracked separately and
are not waived by this matrix. Do not mark this matrix as a UAT PASS; close
#2996 only after the day-7 browser sweep has evidence for both identities.

## Office collaboration offline readiness matrix (#3060)

Epic #3060 batches **50 two-user Office collaboration UAT cases** under #2996:
Calendar #3040, #3041, #3043, #3044; Docs #3010, #3011, #3012, #3013, #3014,
#3015, #3016, #3017, #3018, #3019; Drive #3030, #3031, #3032, #3033, #3034;
Goals #3037; Mail #3020, #3021, #3022, #3023, #3024, #3025, #3026, #3027,
#3028, #3029; Meet #3045, #3046, #3047, #3048, #3049 (with Minutes #3042);
Notes #3038; Recycle #3039; Sheet #3050, #3051, #3052, #3053, #3054;
Slides #3055, #3056, #3057, #3058, #3059; Tasks #3035, #3036.
This matrix is **offline preparation only, not live UAT evidence**. Every child
still needs its own two-browser `criterion | observed | PASS/FAIL | screenshot`
table before any case or child issue can close.

Fixture IDs are deterministic and branch-scoped: `GB-COLLAB-DOCS-001`,
`GB-COLLAB-SHEET-001`, `GB-COLLAB-SLIDES-001`, `GB-COLLAB-DRIVE-001`,
`GB-COLLAB-DRIVE-EDIT-001`, `GB-COLLAB-CALENDAR-001`, `GB-COLLAB-TASKS-001`,
`GB-COLLAB-NOTES-001`, `GB-COLLAB-GOALS-001`, `GB-COLLAB-MEET-001`,
`GB-COLLAB-MINUTES-001` and the client-created canvas name
`GB-COLLAB-P2P-001`. The seeded rows live in
`botserver/crates/botsampledata/src/branch/common/collab.rs` (UUIDv5
`row_id(branch, …)`, `ON CONFLICT (id) DO NOTHING`, recorded in the branch
ledger) and are wired through the common `office`, `calendar`, `tasks`, `notes`,
`goals` and `meet` modules. `branch/collab_fixture_tests.rs` guards their IDs,
scope and idempotency. Mail remains deliberately blocked for outbound writes
(`PackLayer::Blocked`) and Recycle remains a client fixture; those cases use
disposable live test accounts/deleted rows, not sample outbound data.

| Surface / child cases | Deterministic fixture & contract | Offline tests | Localized strings & BotBook | Live two-user evidence still required |
|---|---|---|---|---|
| **Calendar** — #3040, #3041, #3043, #3044 | `GB-COLLAB-CALENDAR-001` weekly recurring event with 15-minute reminder, pending attendee and write calendar share; `calendar_event_reminders` and `calendar_shares` recorded under the `calendar` module. | `scripts/botcheck/tests/regressions/apps-ui/batch_15/{calendar_invites,calendar_select}.rs`, `batch_09/invite_draft.rs`, `botui/ui/suite/tests/issue_4656_contact_calendar_events_scope_offline.js`; `botcalendar` invitation/RSVP/iCal tests. | `calendar-tasks.ftl` + office prefix parity in all ten locales; `botbook/src/07-user-interface/apps/calendar.md`. | Shared event appears for User2; invite/RSVP; popup edit/delete; reminder and recurrence survive save; no cross-user leak. |
| **Docs** — #3010–#3019 | `GB-COLLAB-DOCS-001` shared document with collaborator write grant and deterministic Drive id; Paper stays a Drive metadata fixture only. | `issue_3012_collab_cursor_presence_offline.js`, `issue_3855`/`issue_3867` regressions, `issue_4685`* save/conflict/restore suites, `batch_105/sharing_gaps.rs`, `botdocs` collaboration/presence/replay/export ACL tests. | `docs-*.ftl` keys (including the 18 previously missing in fr/de/ja/zh-CN and 5 in es); `botbook/src/07-user-interface/apps/docs.md` and `office-release.md`. | Share/commenter, public link revoke, presence avatars/caret/selection/typing, simultaneous edit, comments/reactions/mentions, versions/activity, export gate, templates. |
| **Drive** — #3030–#3034 | `GB-COLLAB-DRIVE-001` (read share) and `GB-COLLAB-DRIVE-EDIT-001` (write share); Docs/Sheet/Slides fixtures carry editor shares. Shares are branch-bucket scoped with a synthetic branch collaborator. | `issue_4663_archive_preview.test.js`, `issue_4663_compress_api.test.js`, `drive` `share_guard.rs`, `read_scope_tests.rs`, `public_link_tests.rs`, `version_restore_tests.rs`; `batch_105/sharing_gaps.rs`. | `ui-drive.ftl`, `drive-intake.ftl`, `errors.ftl` parity in all ten locales; `botbook/src/07-user-interface/apps/drive.md`. | Shared-tab visibility by email, view→edit permission change, rename/delete follow, drop-box refusal, public-link revoke; verify the closed #3031/#3033 fixes live. |
| **Goals** — #3037 | `GB-COLLAB-GOALS-001` private-visibility objective owned by the branch sample user, alongside the existing `gb-sample` objective/key result. | `issue_4294_goals_chat_goal_offline.js`, `issue_4299_goals_initiatives_ui_offline.js`, `goals/issue_4297_growth_plan_review_retry_offline.js`; `goals` visibility/list/activity tests. | `goals.ftl` parity; `botbook/src/07-user-interface/apps/goals.md`. | User1 assigns a private objective to User2; owner renders correctly and User2 sees the expected private/shared boundary (closed #3037, verify live). |
| **Mail** — #3020–#3029 | Outbound sample rows blocked (`PackLayer::Blocked`); deterministic read-only sample mailbox only for sample-org users (`botsampledata/email_fixture.rs`, `email_objects.rs`), no SMTP/IMAP send. | `issue_3680_mail_narrow_offline.js`, `issue_4620_mail_followup_handoff_offline.js`, `issue_4634_taskbar_mail_chat_search_offline.js`; `email_fixture` tests; `botemail` crate tests. | `email.ftl`, `errors.ftl`, mail keys in `ui-navigation.ftl` parity; `botbook/src/07-user-interface/apps/mail.md`. | Separate mail accounts, send/receive Alice↔Bob, reply/forward, CC/BCC, account-scoped search, unified inbox, labels isolation, read receipt. |
| **Meet / Minutes** — #3042, #3045–#3049 | `GB-COLLAB-MEET-001` room and `GB-COLLAB-MINUTES-001` published minutes with open action plus the #4754 two-room fixture with participants, chat, polls, metadata-only recordings and transcripts; all branch-scoped under the `meet` module. | `scripts/botcheck/tests/regressions/apps-ui/minutes_4498_locale_workflow.rs`; `botmeet` room/participant/signaling/minutes tests; `botminutes` form/action tests. | `meet.ftl`, `minutes.ftl`, `errors.ftl` parity; `botbook/src/07-user-interface/apps/meet.md`. | Room visible to both, both join and see each other, participant mute state, in-room chat, recording/transcription/shared minutes. |
| **Notes** — #3038 | `GB-COLLAB-NOTES-001` persisted `app_notes` row owned by the branch user; sharing uses `resource_permissions` (`resource_type = 'note'`). | `issue_3684_notepad_more_offline.js`; `notes_routes` access/share tests; `notes-sync` locale checks. | `notes-board` added to es/fr/de/ja/zh-CN; note keys parity; `botbook/src/07-user-interface/apps/notes.md`. | User1 note is not visible to User2 by default; share dialog grant/read-only behavior (#3038 stays open until live). |
| **Recycle** — #3039 | Client fixture only (`PackLayer::ClientFixture` in `branch/layers.rs`): restore/delete reflect real per-user rows, never sample rows. | `botdrive` `trash_folder_tests.rs`, `trash_preview_tests.rs`, `list_trash` tests, `issue_4663` archive cleanup coverage. | `recycle-empty-failed`/`recycle-restore-failed` added to es/fr/de/ja/zh-CN; `botbook/src/07-user-interface/apps/recycle.md`. | User1 deletes and restores; User2 cannot see/restore User1's item (#3039 stays open until live). |
| **Sheet** — #3050–#3054 | `GB-COLLAB-SHEET-001` shared workbook metadata with collaborator write grant and deterministic Drive id. | `issue_3012_collab_cursor_presence_offline.js`, `scripts/botcheck/tests/regressions/apps-ui/batch_38/issue_3705_{harness,model,client,world,hub,offline}.rs`, `botui/ui/suite/tests/issue_3705_sheet_collab_ui_offline.js`, `issue_3716_collab_reconnect_resync_offline.js`, `issue_4834_sheet_validation_offline.js`, `issue_4690`* save-status suites; `botsheet` collaboration merge/undo/anchors/offline tests. | `sheet-*.ftl` keys added for fr/de/ja/zh-CN in `ui-apps-runtime.ftl`; `botbook/src/07-user-interface/apps/sheet.md`. | Presence avatars/cell cursor, simultaneous edits converge, comments aggregation, commenter enforcement, XLSX export/import between browsers. |
| **Slides** — #3055–#3059 | `GB-COLLAB-SLIDES-001` shared deck metadata with collaborator write grant and deterministic Drive id. | `issue_3012_collab_cursor_presence_offline.js`, `issue_3055_slides_csrf_offline.js`, `issue_4776`/`issue_4187`/`issue_4193`/`issue_4202`/`issue_4842`/`issue_4846`/`issue_4850`/`issue_4851`/`issue_4853` offline suites; `botslides` collaboration/shared-link tests. | `slides-ai-failed`, `slides-ai-generating`, `slides-ai-prompt-required`, `slides-input-destination` added to all ten locales; `slides-shared-save-failed` added to ru/pt-BR; `botbook/src/07-user-interface/apps/slides.md`. | Presence/element cursor/follow, geometry live + text behavior documented, element comments, versions/activity/restore, share role enforcement/link limit (#3056/#3059 gaps confirmed live). |
| **Tasks** — #3035, #3036 | `GB-COLLAB-TASKS-001` deterministic task assigned to the branch sample user, plus the redistribution fixture task and candidate capacity/skills/leave rows linked to the Timeclock sample actor. | `issue_4301_tasks_standalone_offline.js`, `issue_4302_tasks_chat_offline.js`, `issue_4304_tasks_deadline_load_offline.js`, `issue_4311_tasks_redistribution_offline.js`; `bottasks` assignee/deadline API tests. | `tasks-*.ftl` keys added for es/fr/de/ja/zh-CN in `ui-apps-runtime.ftl` and `ui-productivity.ftl`; `botbook/src/07-user-interface/apps/tasks.md`. | Assignee visible to both users; task comment thread through the collaboration grant gate (#3036 gap confirmed live). |

### Offline check commands for #3060 (no browser, server, network or cargo)

```bash
node botui/ui/suite/tests/issue_3060_office_collab_offline.js
node botui/ui/suite/tests/issue_3012_collab_cursor_presence_offline.js
node botui/ui/suite/tests/issue_3055_slides_csrf_offline.js
node botui/ui/suite/tests/issue_3705_sheet_collab_ui_offline.js
# #3705 Rust ports (batch_38/issue_3705_*.rs) run via apps-ui in CI.
node botui/ui/suite/tests/issue_3716_collab_reconnect_resync_offline.js
# Rust branch/fixture and domain tests run in CI (this lane is offline-only):
#   cargo test -p botsampledata branch::collab_fixture_tests
#   cargo test -p botcalendar -p botmeet -p botminutes -p botdrive
```

Each child issue keeps its own evidence table and screenshot paths
(`~/.cache/vibe/opencode/uat<issue>_<case>.png`). Live UAT must open apps
through the desktop shell with two distinct identities, never direct fragments
or raw WebSocket scripts, and must not close #3060 until all children have
browser evidence.

## Office editing and native-save readiness (#4828)

This is the epic-level offline readiness contract for the Docs, Sheets and
Slides editing/native-save children. Each child has deterministic offline
evidence; the live browser checks below are still required before closing the
epic or any child whose acceptance criteria touch the visible save, export or
reload path.

```bash
# Docs — body operation, collab block rebase, virtual save, pagination, revisions
node botui/ui/suite/docs/docs-body-edit-offline.test.js
node botui/ui/suite/docs/docs-collab-block-replace-offline.test.js
node botui/ui/suite/docs/docs-virtual-save-offline.test.js
node botui/ui/suite/docs/docs-layout-pagination-offline.test.js
node botui/ui/suite/docs/docs-revisions-offline.test.js
node botui/ui/suite/tests/issue_4828_docs_block_patch_save_offline.js
# Sheets — validation, sort, scenarios, scheduled report contracts
node botui/ui/suite/sheet/tests/issue_4834_sheet_validation_offline.js
node botui/ui/suite/sheet/tests/issue_4835_sheet_sort_offline.js
node botui/ui/suite/tests/issue_4840_sheet_scenarios_offline.js
node botui/ui/suite/tests/issue_4841_sheet_scheduled_reports_offline.js
# Slides — binding, chart insert, formatted range, merged tables, timing,
# diagrams, sections and verified analytics
node botui/ui/suite/tests/issue_4842_slides_chart_binding_offline.js
node botui/ui/suite/tests/issue_4843_slides_chart_insert_offline.js
node botui/ui/suite/tests/issue_4845_slides_formatted_range_offline.js
node botui/ui/suite/tests/issue_4847_slides_group_move_offline.js
node botui/ui/suite/tests/issue_4846_slides_merged_table_offline.js
node botui/ui/suite/tests/issue_4849_slides_pptx_timing_offline.js
node botui/ui/suite/tests/issue_4850_slides_diagram_offline.js
node botui/ui/suite/tests/issue_4851_slides_sections_offline.js
node botui/ui/suite/tests/issue_4853_slides_verified_analytics_offline.js
```

The offline runs above are not live UAT. Browser evidence must reuse the
`./scripts/local-uat.sh --cdp` profile, keep one tab per case, capture the
artifact/package validation and record the `/api/product` commit prefix.

| Area | Live browser case | Required observed evidence |
|---|---|---|
| Docs | Edit a virtualized document, trigger save/autosave and force a 409, then reload | Save request carries `block_patch` without the whole body; the 409 retry sends the merged whole body on the new revision; reload shows the merged edit and no stale block marker |
| Docs | Insert/delete one DOCX body paragraph, accept/reject a tracked revision, and inspect pagination | One explicit operation is saved and reopens once; unchanged package parts stay byte-identical; page breaks and keep-with-next agree between preview and PDF |
| Sheets | Enter invalid validation, sort with moved-record references, save/apply a scenario, then export a scheduled PDF policy | Refusals leave the grid and undo stack unchanged; sort moves formulas/dependents atomically; scenario batch and PDF policy respect ACL/policy and survive reload; repeat sort copies are deterministic |
| Sheets | Import an XLSB layout sample and regenerate an XLSX workbook with a pivot cache | Row heights, widths and hidden flags import; text IDs such as `001` stay distinct from `1` and number `1`; repeated pivot exports are byte-identical |
| Slides | Insert a native chart, edit a linked chart/workbook cell, edit across adjacent formatted runs and move a slide group | Inserted chart reopens editable; linked cache/workbook parts update atomically or refuse typed; adjacent-run formatting stays per-run; group move preserves child/connector/timing geometry and reopens |
| Slides | Add/delete a table row next to a merged span, author timing, add a diagram, rename sections, then reload and export PPTX | Safe row insert preserves spans; authored timing exports as native transition/effect XML; diagram nodes/connectors and section alignment survive; share-link views stay separate from demo analytics; unsupported cases refuse without touching the source |
| All | Cleanup every disposable document/workbook/deck/fixture | Record removal HTTP statuses and leave no leaked fixture in the sample tenant |

## Conventions

| Token | Meaning |
|-------|---------|
| **App** | The suite app that must open for the scenario |
| **OK** | The observable condition that makes the step pass |
| **Reported** | A defect observed on production before this script existed |
| `pt-BR` / `en` | Language the phrase is typed in |

## Index

| # | Vertical | Apps exercised |
|---|----------|----------------|
| 1 | Documents | Docs, Drive |
| 2 | Spreadsheets | Sheet, Drive |
| 3 | Presentations | Slides, Drive |
| 4 | Canvas and design | Canvas, Designer |
| 5 | Data and database | Database, Sheet |
| 6 | Media | Player, Photos, Video, Jukebox |
| 7 | Personal productivity | Notes, Goals, Calculator, Timer, Clock, Calendar, Tasks |
| 8 | Research and news | Research, Browser |
| 9 | Code and automation | Terminal, Vibe, Browser, Editor |
| 10 | Business | Mail, CRM, Tickets, Billing, Tax, Compliance, HR, KYC, POS, Store |

### Part II index

| # | Vertical | Apps / surface exercised |
|---|----------|--------------------------|
| C1 | Docs collaboration | Docs, Drive |
| C2 | Sheet collaboration | Sheet, Drive |
| C3 | Slides collaboration | Slides, shared viewer |
| C4 | Canvas, Plan, Tasks and Notes | Canvas, Plan, Tasks, Notes |
| C5 | Notifications | Desktop bell, deep links |
| C6 | Desktop standalone | Tauri app, first-run wizard, network mode |
| C7 | Peer network (P2P) | `/api/peer/*`, share-link viability |
| C8 | Collaboration accessibility and responsive layout | All collaboration panels |

---

## 1. Documents — 10 scenarios

### DOC-01 · "Create a .docx sample resume very futuristic show to me" · en
**App:** Docs

1. Send the phrase as-is. — **OK** the bot replies and a Docs card opens in the chat with a title.
2. The editor shows **three A4 pages** (210 × 297 mm) with a visible page rail. — **OK**
3. The first page has a name, a headline and a contact block; pages 2–3 continue the content. — **OK**
4. Toolbar → page background → yellow: **every page** turns yellow, not just the first. — **OK**
5. Toolbar → Download → PDF: a three-page PDF downloads and opens with the same yellow pages. — **OK**
6. Close the card, reopen the document from Drive: content and yellow background are still there. — **OK**

**Reported 2026-11-09:** only the first A4 page renders; the rest of the document is invisible.

### DOC-02 · "Gera um currículo de gerente de projetos em português, 2 páginas" · pt-BR
**App:** Docs

1. Send the phrase. — **OK** a Docs card opens with a Portuguese document titled as a resume.
2. Two A4 pages, Portuguese headings ("Experiência", "Formação"). — **OK**
3. Edit a bullet in page 2, press Ctrl+B. — **OK** the bold applies only to the selection.
4. Export PDF: two pages, no clipped text at the page break. — **OK**

### DOC-03 · "Escreva um contrato de prestação de serviços com cláusulas numeradas e baixe em PDF" · pt-BR
**App:** Docs

1. Send the phrase. — **OK** the document opens with numbered clauses 1…N.
2. Page 1 shows the parties and the object of the contract. — **OK**
3. Add a clause in the middle; numbering re-flows without duplicates. — **OK**
4. Download → PDF: the numbering matches the editor exactly. — **OK**

### DOC-04 · "Create a 4-page project proposal with a table of contents and download it as PDF" · en
**App:** Docs

1. Send the phrase. — **OK** a Docs card opens.
2. A table of contents exists and its entries match the section headings. — **OK**
3. Click a TOC entry. — **OK** the editor scrolls to that heading.
4. Export PDF: four pages, TOC links intact. — **OK**

### DOC-05 · "Open my last document about the Q3 report" · en
**App:** Docs / Drive

1. Send the phrase. — **OK** the bot names the document it found (or asks which one if ambiguous).
2. The document opens in a Docs card with its saved content. — **OK**
3. No duplicate cards are created while the document loads. — **OK**

### DOC-06 · "Import this PDF and turn it into an editable document" (attach a PDF) · en
**App:** Docs

1. Attach a 3-page text PDF and send the phrase. — **OK** the bot acknowledges the attachment by name.
2. A Docs card opens with the extracted text in editable paragraphs. — **OK**
3. Text selection and formatting work on the extracted content. — **OK**

### DOC-07 · "Traduza este documento para o inglês mantendo a formatação" · pt-BR
**App:** Docs

1. Send the phrase after DOC-01 exists. — **OK** the bot targets that document.
2. The document comes back in English with headings, bold and lists preserved. — **OK**
3. Undo restores the Portuguese version. — **OK**

### DOC-08 · "Add a header with the company name and page numbers on all pages" · en
**App:** Docs

1. Send the phrase. — **OK** the bot applies a header.
2. Every page shows the header, including page 1. — **OK**
3. Page numbers read 1…N and update after inserting a page. — **OK**

### DOC-09 · "Esse texto está bom? Revise a ortografia e me mostre as mudanças" · pt-BR
**App:** Docs

1. Send the phrase with a document open. — **OK** the bot lists the corrections.
2. Accepting them changes only the flagged words. — **OK**
3. The change is undoable in one step. — **OK**

### DOC-10 · "Share this document with my team as a read-only link" · en
**App:** Docs

1. Send the phrase. — **OK** the bot produces a link.
2. Opening the link in a private window shows the document read-only (no toolbar edit). — **OK**
3. The Toolbar → Share control reflects the same state. — **OK**

---

## 2. Spreadsheets — 10 scenarios

### SHEET-01 · "Gera uma planilha com PIB do Brasil nos últimos anos e gráfico" · pt-BR
**App:** Sheet

1. Send the phrase. — **OK** a Sheet card opens with a header row (`Ano`, `PIB`).
2. At least ten data rows, one per year, with non-empty numbers. — **OK**
3. A chart is rendered next to the data and its bars/lines match the numbers. — **OK**
4. Double-click the chart → the editor opens and changing the type (bar → line) redraws it. — **OK**
5. Sum of the PIB column appears in the toolbar status when the column is selected. — **OK**
6. Download → XLSX: the file opens with data **and** chart. — **OK**

**Reported 2026-11-09:** the sheet opens, typing works, but no cell content is displayed; the chart renders but cannot be edited.

### SHEET-02 · "Create a sheet with brazilian pib data and chart" · en
Same as SHEET-01 in English; **OK** the column headers are English and the chart axis is labelled.

### SHEET-03 · "Create a spreadsheet with 5 cell each one with a different color here" · en
**App:** Sheet

1. Send the phrase. — **OK** a Sheet card opens with five filled cells.
2. The five cells have five distinct background colours, visible immediately. — **OK**
3. Clicking a cell shows its colour in the fill picker. — **OK**
4. Reload the page: colours persist. — **OK**

**Reported 2026-11-09:** the sheet opens and accepts the request but no content is shown.

### SHEET-04 · "Monte uma planilha de despesas do mês com soma e média" · pt-BR
**App:** Sheet

1. Send the phrase. — **OK** columns `Data`, `Descrição`, `Valor`.
2. A `SOMA` row and a `MÉDIA` row evaluate to numbers, not text. — **OK**
3. Type a new value in the range: both totals update. — **OK**

### SHEET-05 · "Import this CSV and give me a pivot by category" (attach CSV) · en
**App:** Sheet

1. Attach a CSV with ≥50 rows and send the phrase. — **OK** the sheet opens with the CSV content.
2. A pivot/second sheet groups by category with totals. — **OK**
3. The totals equal the sum computed by hand for one category. — **OK**

### SHEET-06 · "Make a cash-flow forecast for 12 months with conditional formatting" · en
**App:** Sheet

1. Send the phrase. — **OK** 12 month columns and a balance row.
2. Negative balances are red, positive green. — **OK**
3. Editing a month re-evaluates the balance row. — **OK**

### SHEET-07 · "Coloque uma fórmula que calcule o imposto de 15% sobre a coluna B" · pt-BR
**App:** Sheet

1. Send the phrase. — **OK** column C shows `=B*0.15` results.
2. The formula bar shows the formula (not just the value) when C is selected. — **OK**
3. Changing B updates C. — **OK**

### SHEET-08 · "Crie uma tabela de horários de aula com cores por matéria" · pt-BR
**App:** Sheet

1. Send the phrase. — **OK** a 5×6 grid (days × periods).
2. Each subject has its own colour and a legend. — **OK**

### SHEET-09 · "Merge the title across A1:E1, make it bold and 16pt" · en
**App:** Sheet

1. Send the phrase. — **OK** A1:E1 is one merged cell with bold 16pt text.
2. Unmerge from the toolbar restores five cells without losing the text. — **OK**

### SHEET-10 · "Export this sheet to CSV and to PDF" · en
**App:** Sheet

1. Send the phrase. — **OK** two files are offered.
2. CSV round-trips in a spreadsheet app with the same values. — **OK**
3. PDF shows the same columns and formatting. — **OK**

---

## 3. Presentations — 10 scenarios

### SLIDE-01 · "Crie uma apresentação de 5 slides sobre energia solar com imagens" · pt-BR
**App:** Slides

1. Send the phrase. — **OK** a Slides card opens on slide 1 of 5.
2. Each slide has a title and at least one visual element. — **OK**
3. The slide rail lists 1…5 and clicking a thumbnail navigates. — **OK**
4. Presenter mode opens and advances with the arrow keys. — **OK**
5. Export PPTX: opens with five slides and the same text. — **OK**

### SLIDE-02 · "Insert a new slide after slide 3 with a two-column layout" · en
**App:** Slides

1. Send the phrase with SLIDE-01 open. — **OK** a sixth slide appears between 3 and 4.
2. The two-column placeholder is editable and accepts text in both columns. — **OK**
3. The rail renumbers 1…6. — **OK**

**Reported 2026-11-09:** the deck opens but inserting a new slide does nothing.

### SLIDE-03 · "Troque o tema para escuro e coloque o logo na capa" · pt-BR
**App:** Slides

1. Send the phrase. — **OK** all slides switch to the dark theme.
2. The logo appears on slide 1 only, scaled without distortion. — **OK**
3. Undo returns to the previous theme in one step. — **OK**

### SLIDE-04 · "Make a 10-slide investor pitch: problem, solution, market, traction, team, ask" · en
**App:** Slides

1. Send the phrase. — **OK** ten slides with those section titles.
2. Slide 1 is a title slide with the company name. — **OK**
3. Speaker notes exist for at least three slides. — **OK**

### SLIDE-05 · "Adicione um gráfico de barras no slide 4 com os dados da planilha" · pt-BR
**App:** Slides + Sheet

1. Send the phrase with SHEET-01 available. — **OK** the chart lands on slide 4.
2. The chart values match the sheet. — **OK**
3. Changing the sheet updates the slide after a refresh. — **OK**

### SLIDE-06 · "Export the deck as PDF with one slide per page" · en
**App:** Slides

1. Send the phrase. — **OK** the PDF downloads.
2. Page count equals slide count, one slide per page, no clipping. — **OK**

### SLIDE-07 · "Coloque uma transição de fade entre todos os slides" · pt-BR
**App:** Slides

1. Send the phrase. — **OK** the transition is set for all slides.
2. Presenter mode applies the fade between slides. — **OK**

### SLIDE-08 · "Duplicate slide 2 and change the title to Roadmap" · en
**App:** Slides

1. Send the phrase. — **OK** a new slide 3 is a copy of 2 with the new title.
2. Images and layout are preserved in the copy. — **OK**

### SLIDE-09 · "Start the presentation and show me the presenter view" · en
**App:** Slides

1. Send the phrase. — **OK** presenter view opens with current slide, next slide and notes.
2. The timer runs and the current slide number is visible. — **OK**

### SLIDE-10 · "Traduza a apresentação para inglês mantendo o layout" · pt-BR
**App:** Slides

1. Send the phrase with SLIDE-01 open. — **OK** text becomes English, layout unchanged.
2. Charts and images stay in place. — **OK**

---

## 4. Canvas and design — 10 scenarios

### CANVAS-01 · "Gere um wireframe de site de restaurante em canvas" · pt-BR
**App:** Canvas

1. Send the phrase. — **OK** a Canvas card opens with hero, menu and contact blocks.
2. Blocks are selectable and movable. — **OK**
3. Export PNG produces a readable image at 1× and 2×. — **OK**

### CANVAS-02 · "Design a landing page mockup and give me a .fig file" · en
**App:** Canvas / Designer

1. Send the phrase. — **OK** the frame is drawn in the design canvas.
2. A `.fig` file is offered for download (generated with a real library, not a renamed image). — **OK**
3. Re-importing the `.fig` restores the frames and layers. — **OK**

### CANVAS-03 · "Crie um fluxograma de aprovação de compras" · pt-BR
**App:** Canvas

1. Send the phrase. — **OK** nodes and arrows are drawn left-to-right.
2. Adding a node keeps the arrows connected. — **OK**
3. Export SVG keeps the text selectable. — **OK**

### CANVAS-04 · "Open the canvas and draw a red circle with a blue label below it" · en
**App:** Canvas

1. Send the phrase. — **OK** the circle and label appear.
2. Selecting the circle shows its fill colour in the toolbar. — **OK**
3. Changing the fill updates only the circle. — **OK**

### CANVAS-05 · "Share this canvas so a teammate can edit it with me" · en
**App:** Canvas

1. Send the phrase. — **OK** the toolbar's Share control reports the connection state (not a static hint).
2. In a second browser, moving an element is reflected on the first within ~2 s. — **OK**

**Reported 2026-11-09:** Share only shows "Real-time collaboration needs a canvas session…".

### CANVAS-06 · "Gere um organograma da minha equipe de 12 pessoas" · pt-BR
**App:** Canvas

1. Send the phrase. — **OK** a three-level tree is drawn.
2. Names are legible at default zoom; zoom 200% keeps them sharp. — **OK**

### CANVAS-07 · "Turn this screenshot into an editable wireframe" (attach PNG) · en
**App:** Canvas

1. Attach a screenshot and send the phrase. — **OK** the canvas shows shapes over the layout.
2. Moving a shape does not move the background image. — **OK**

### CANVAS-08 · "Crie um ícone de carrinho de compras e exporte em SVG" · pt-BR
**App:** Canvas

1. Send the phrase. — **OK** the icon is drawn and selected.
2. The SVG downloads and opens with paths (not embedded bitmap). — **OK**

### CANVAS-09 · "Desenhe um mapa mental com 6 ramos sobre marketing digital" · pt-BR
**App:** Canvas

1. Send the phrase. — **OK** a central node with six labelled branches.
2. Adding a seventh branch re-balances the layout without overlapping. — **OK**

### CANVAS-10 · "Undo the last three changes and export the canvas as PDF" · en
**App:** Canvas

1. Send the phrase after several edits. — **OK** three undos apply in order.
2. The PDF matches what is on screen. — **OK**

---

## 5. Data and database — 10 scenarios

### DB-01 · "Show me the tables in the database and the row counts" · en
**App:** Database

1. Send the phrase. — **OK** a table list with counts appears.
2. Clicking a table opens the first rows. — **OK**
3. Sorting a column reorders the rows client-side. — **OK**

### DB-02 · "Importe este CSV e crie a tabela clientes com tipos corretos" (attach CSV) · pt-BR
**App:** Database

1. Attach the CSV and send the phrase. — **OK** the table is created and listed.
2. Column types are inferred (dates as dates, money as numeric). — **OK**
3. Row count matches the CSV. — **OK**

### DB-03 · "Quais foram os 10 produtos mais vendidos no último mês?" · pt-BR
**App:** Database

1. Send the phrase. — **OK** the answer is a table with product and quantity.
2. The SQL/query used is shown on request. — **OK**

### DB-04 · "Create a dashboard with sales by month and top 5 customers" · en
**App:** Database

1. Send the phrase. — **OK** two visual blocks render with real numbers.
2. Changing the date range refreshes both blocks. — **OK**

### DB-05 · "Descreva o esquema das tabelas de pedidos e mostre o diagrama" · pt-BR
**App:** Database

1. Send the phrase. — **OK** an ER diagram shows `pedidos` with its relations.
2. Foreign keys are labelled with the target table. — **OK**

### DB-06 · "Export the customers table to XLSX" · en
**App:** Database

1. Send the phrase. — **OK** the file downloads with a header row.
2. Row count equals the table count. — **OK**

### DB-07 · "Apague os registros de teste criados hoje" · pt-BR
**App:** Database

1. Send the phrase. — **OK** the bot shows what will be deleted and asks for confirmation.
2. Confirming deletes only the matching rows and reports the count. — **OK**

### DB-08 · "Quanto vendemos por estado em 2025?" · pt-BR
**App:** Database

1. Send the phrase. — **OK** a table or chart grouped by state.
2. The total equals the sum of the groups. — **OK**

### DB-09 · "Create an index on customer email and tell me if it helps the query" · en
**App:** Database

1. Send the phrase. — **OK** the index is created and the query plan before/after is shown.
2. A rollback option is offered. — **OK**

### DB-10 · "Gere um relatório em planilha com os KPIs do mês" · pt-BR
**App:** Database + Sheet

1. Send the phrase. — **OK** a Sheet card opens with the KPI table.
2. Each KPI has a value and a comparison against the previous month. — **OK**

## 6. Media — 10 scenarios

### MEDIA-01 · "Me gere um mp3 de uma música calma de piano, 30 segundos" · pt-BR
**App:** Player

1. Send the phrase. — **OK** the bot reports the file and a Player card appears in the chat.
2. Press play: audio starts, the progress bar moves, the timer counts 30 s. — **OK**
3. The card offers **Download**; the downloaded file is a valid `.mp3` (`ffprobe` reads it). — **OK**
4. "Open in player" from the card keeps playing the same track. — **OK**

### MEDIA-02 · "Generate a 20-second mp3 of ocean waves and play it here" · en
**App:** Player

1. Send the phrase. — **OK** a Player card appears with the generated track.
2. It plays without leaving the chat; volume control works. — **OK**
3. Closing the card stops playback (no ghost audio). — **OK**

### MEDIA-03 · "Notícias do Lula" · pt-BR
**App:** Research

1. Send the phrase. — **OK** the answer is a list of recent items, each with a source and a date.
2. Opening the first source shows an article that matches the headline. — **OK**
3. The bot states the retrieval date; nothing is presented as live if it is cached. — **OK**

### MEDIA-04 · "Me dá as capas dos jornais brasil247 e o globo hoje" · pt-BR
**App:** Research / Photos

1. Send the phrase. — **OK** two images are shown with the outlet name and the date.
2. Clicking an image opens it full size with its source URL. — **OK**
3. If today's cover is not published yet, the bot says so instead of showing yesterday's. — **OK**

### MEDIA-05 · "Edite esta foto: fundo desfocado e brilho +20%" (attach JPG) · pt-BR
**App:** Photos

1. Attach the photo and send the phrase. — **OK** an edited preview appears next to the original.
2. The blur respects the subject outline (no halo around the face). — **OK**
3. Download keeps the original resolution. — **OK**

### MEDIA-06 · "Create a 15-second video from these 5 photos with music" (attach 5 JPG) · en
**App:** Video

1. Attach the photos and send the phrase. — **OK** a Video card shows the render progress.
2. The result plays in the card and downloads as `.mp4`. — **OK**
3. Duration is ~15 s and the music is audible. — **OK**

### MEDIA-07 · "Faça um resumo em áudio deste documento" (attach PDF) · pt-BR
**App:** Player

1. Attach the PDF and send the phrase. — **OK** an audio track is produced (not a text reply).
2. The summary covers the document's main points. — **OK**
3. Download and playback both work. — **OK**

### MEDIA-08 · "Crie uma playlist com 5 músicas relaxantes e toque a primeira" · pt-BR
**App:** Jukebox

1. Send the phrase. — **OK** five tracks are listed with play buttons.
2. Play starts track 1; next/previous move through the list. — **OK**

### MEDIA-09 · "Convert this audio to 128 kbps mono and give me the file" (attach MP3) · en
**App:** Player

1. Attach the audio and send the phrase. — **OK** the converted file is offered.
2. `ffprobe` reports 128 kbps, mono. — **OK**

### MEDIA-10 · "Mostre minhas fotos de viagem e crie um álbum com as melhores" · pt-BR
**App:** Photos

1. Send the phrase. — **OK** a grid of photos appears from Drive.
2. An album is created and opening it shows the selected photos only. — **OK**

---

## 7. Personal productivity — 10 scenarios

### NOTE-01 · "Crie uma nota adesiva amarela com 'comprar café'" · pt-BR
**App:** Notes

1. Send the phrase. — **OK** a yellow sticky note appears with the text.
2. Drag it to another position and reload: position persists. — **OK**
3. Edit the text; the change is saved without a separate "save" click. — **OK**

### NOTE-02 · "Add a sticky note: call the accountant on Friday" · en
**App:** Notes

1. Send the phrase. — **OK** the note exists with that text.
2. The note is visible after closing and reopening the app. — **OK**

### GOALS-01 · "Defina uma meta de correr 30 km por mês e acompanhe" · pt-BR
**App:** Goals

1. Send the phrase. — **OK** the goal exists with target 30 and current 0.
2. Register 5 km: the progress bar shows 5/30 (16%). — **OK**

### GOALS-02 · "Create a goal to read 12 books this year" · en
**App:** Goals

1. Send the phrase. — **OK** target 12, unit "books".
2. Mark one book done: progress 1/12 and the percentage updates. — **OK**

### CALC-01 · "Quanto é 17,5% de 4.320?" · pt-BR
**App:** Calculator (inline)

1. Send the phrase. — **OK** the answer is 756.
2. The calculation is shown step by step, not only the result. — **OK**

### CALC-02 · "Open the calculator and split 480 by 7 people" · en
**App:** Calculator

1. Send the phrase. — **OK** the Calculator app opens with 480 ÷ 7.
2. The display shows 68.57 and the history shows the operation. — **OK**

### TIMER-01 · "Coloque um timer de 5 minutos e me avise" · pt-BR
**App:** Timer

1. Send the phrase. — **OK** a Timer card counts down from 5:00.
2. At zero the bot posts a message/notification. — **OK**
3. Pause and resume keep the remaining time. — **OK**

### CLOCK-01 · "Que horas são em Tóquio agora?" · pt-BR
**App:** Clock

1. Send the phrase. — **OK** the time is correct for Asia/Tokyo (checked against a reference).
2. The bot states the timezone and the difference to the user's zone. — **OK**

### CALENDAR-01 · "Marque uma reunião com o time amanhã às 15h por 45 minutos" · pt-BR
**App:** Calendar

1. Send the phrase. — **OK** the bot confirms date, time and duration before saving.
2. Confirming creates one event, visible in the calendar view. — **OK**
3. The event has a 45-minute duration, not a default hour. — **OK**

### TASK-01 · "Create a task list for launching the site: content, design, QA, deploy" · en
**App:** Tasks

1. Send the phrase. — **OK** four tasks appear in order.
2. Checking one moves it to done and the counter updates. — **OK**
3. Deleting a task asks for confirmation. — **OK**

---

## 8. Research and news — 10 scenarios

### RES-01 · "Pesquise os preços de passagens Rio–Lisboa em março e compare" · pt-BR
**App:** Research

1. Send the phrase. — **OK** at least three options with price, airline and date.
2. Each price links to its source page. — **OK**
3. The bot states the search date and does not invent prices when a source is missing. — **OK**

### RES-02 · "What changed in the EU AI Act in the last 30 days?" · en
**App:** Research

1. Send the phrase. — **OK** a dated summary with sources from the last 30 days.
2. Each claim cites a link; opening it contains the quoted text. — **OK**

### RES-03 · "Quem é o prefeito de São Paulo e qual o orçamento de 2026?" · pt-BR
**App:** Research

1. Send the phrase. — **OK** the name and the budget figure with a source.
2. The bot flags if the figure is a proposal rather than the approved budget. — **OK**

### RES-04 · "Compare o PIB do Brasil e do México nos últimos 5 anos" · pt-BR
**App:** Research + Sheet

1. Send the phrase. — **OK** a comparison table with five years for both countries.
2. The bot offers to open it as a sheet with a chart. — **OK**
3. Accepting produces a Sheet with the same numbers. — **OK**

### RES-05 · "Find 5 open-source Rust libraries for PDF generation and compare licenses" · en
**App:** Research

1. Send the phrase. — **OK** five libraries with repository link, stars and licence.
2. Each link resolves to the real repository. — **OK**

### RES-06 · "Abra o site do G1 e me mostre as manchetes de economia" · pt-BR
**App:** Browser

1. Send the phrase. — **OK** the browser opens g1.globo.com and lists economy headlines.
2. The headlines correspond to what the page shows at that moment. — **OK**

### RES-07 · "Summarize this page" (with a URL) · en
**App:** Research

1. Send the phrase with a news URL. — **OK** the summary names the page and its publication date.
2. The summary does not add facts that are absent from the page. — **OK**

### RES-08 · "Quais foram os resultados do último Censo do IBGE para Natal?" · pt-BR
**App:** Research

1. Send the phrase. — **OK** population and year with an ibge.gov.br source.
2. The number matches the source table. — **OK**

### RES-09 · "Monitor the price of the iPhone 17 and warn me if it drops 10%" · en
**App:** Automations (research)

1. Send the phrase. — **OK** the bot states the current price, the threshold and when it will check.
2. The automation appears in the list with the next run time. — **OK**

### RES-10 · "Explique as notícias de hoje sobre inteligência artificial em 5 bullets" · pt-BR
**App:** Research

1. Send the phrase. — **OK** five bullets, each with a source and a date.
2. Opening the sources confirms the claims. — **OK**

---

## 9. Code and automation — 10 scenarios

### CODE-01 · "Crie um script em Python que baixa as cotações do dólar e salva em CSV" · pt-BR
**App:** Editor / Terminal

1. Send the phrase. — **OK** a code block appears and an Editor card opens with the script.
2. Running it in the terminal produces `cotacoes.csv` with at least one row. — **OK**
3. The file is offered for download. — **OK**

### CODE-02 · "Build a landing page for my bakery with Node and deploy a preview" · en
**App:** Vibe

1. Send the phrase. — **OK** the bot reports the stack and shows a preview window.
2. The preview renders the page (not a blank frame) and the CSS loads. — **OK**
3. The preview URL stays reachable after closing and reopening the card. — **OK**

### CODE-03 · "Leia este CSV e gere um gráfico com matplotlib" (attach CSV) · pt-BR
**App:** Terminal

1. Attach the CSV and send the phrase. — **OK** the script runs and a PNG is produced.
2. The PNG is displayed in the chat and downloadable. — **OK**

### CODE-04 · "Automate a daily 8am email with the sales total" · en
**App:** Automations

1. Send the phrase. — **OK** the automation is created with the schedule 08:00 and the recipients shown for confirmation.
2. Confirming lists it with the next run time. — **OK**
3. "Run now" produces the email preview. — **OK**

### CODE-05 · "Abra um navegador e faça login no meu e-mail de teste" · pt-BR
**App:** Browser (computer as a service)

1. Send the phrase. — **OK** the browser window opens on the login page.
2. Typing and clicking happen in the live browser, visible to the user. — **OK**
3. Credentials are never echoed in the chat history. — **OK**

### CODE-06 · "Extraia a tabela desta página e me dê um JSON" (URL) · pt-BR
**App:** Browser / Terminal

1. Send the phrase with a URL that contains a table. — **OK** the JSON matches the table rows and headers.
2. Row count equals the page's row count. — **OK**

### CODE-07 · "Write a Node script that resizes every image in this folder" (attach folder) · en
**App:** Terminal

1. Attach the folder and send the phrase. — **OK** the script is shown and executed.
2. Every output image has the requested dimensions. — **OK**

### CODE-08 · "Crie uma planilha a partir deste JSON" (attach JSON) · pt-BR
**App:** Sheet

1. Attach the JSON and send the phrase. — **OK** a Sheet opens with one column per key.
2. Nested objects are flattened with a readable header. — **OK**

### CODE-09 · "Converta estas planilhas em um site HTML estático" (attach XLSX) · pt-BR
**App:** Vibe

1. Attach the file and send the phrase. — **OK** a site preview is produced.
2. The tables on the site match the spreadsheet values. — **OK**

### CODE-10 · "Agende um backup diário do Drive às 2h" · pt-BR
**App:** Automations

1. Send the phrase. — **OK** the automation appears with the cron 02:00 and the target.
2. Running it manually produces a backup artefact listed in the run history. — **OK**

---

## 10. Business — 10 scenarios

### BIZ-01 · "Adicione o cliente João Silva, e-mail joao@exemplo.com e telefone" · pt-BR
**App:** CRM

1. Send the phrase (phone omitted on purpose). — **OK** the bot asks only for the missing field.
2. Confirming creates one contact with the given data. — **OK**
3. Searching "João" finds it. — **OK**

### BIZ-02 · "Open a support ticket for customer 42: login fails after password reset" · en
**App:** Tickets

1. Send the phrase. — **OK** a ticket is created with a title, the customer and the description.
2. The ticket appears in the list with status open and a priority. — **OK**

### BIZ-03 · "Envie e-mail para todos os clientes do plano ouro avisando do novo preço" · pt-BR
**App:** Mail

1. Send the phrase. — **OK** the bot shows the recipient count and the draft before sending.
2. Confirming sends only after explicit approval; the campaign is listed as sent. — **OK**
3. No duplicate email per contact. — **OK**

### BIZ-04 · "Quanto faturamos este mês e qual a variação sobre o mês passado?" · pt-BR
**App:** Billing / Analytics

1. Send the phrase. — **OK** the revenue figure and the percentage variation, with the period stated.
2. The number matches the Billing dashboard. — **OK**

### BIZ-05 · "Gerar uma NF-e de teste para o cliente 42 no valor de R$ 350" · pt-BR
**App:** Tax

1. Send the phrase. — **OK** the bot shows the invoice preview with the tax breakdown.
2. In test mode the document is marked as test and never sent to the tax authority. — **OK**

### BIZ-06 · "What is our compliance score and what is failing?" · en
**App:** Compliance

1. Send the phrase. — **OK** the score plus the failing checks, each with its control id.
2. The list matches the Checks tab of the Compliance app. — **OK**

### BIZ-07 · "Onboard Maria as a developer: contract, laptop request and access" · en
**App:** HR

1. Send the phrase. — **OK** the bot lists the three items and asks for confirmation.
2. Confirming creates the onboarding record with the three steps pending. — **OK**

### BIZ-08 · "Verifique a identidade deste cliente e o score de risco" (attach document) · pt-BR
**App:** KYC

1. Attach an ID image and send the phrase. — **OK** the extracted name and document number are shown for confirmation.
2. The risk score appears with the reasons, and nothing is auto-approved without confirmation. — **OK**

### BIZ-09 · "Abra o caixa, registre R$ 89,90 em 2 itens e feche com cartão" · pt-BR
**App:** POS

1. Send the phrase. — **OK** the POS shows two line items totalling R$ 89,90.
2. Closing with card produces a receipt and a cash-register entry for the day. — **OK**

### BIZ-10 · "Coloque o plano privado em promoção de 20% por 7 dias" · pt-BR
**App:** Store

1. Send the phrase. — **OK** the product shows the promo price and the end date.
2. The public store page reflects the same price while the promo lasts. — **OK**
3. After the end date the original price returns (check the scheduled job). — **OK**

### Store / HR lifecycle and authorization live UAT (offline checks exist; live evidence still required)

**Apps:** POS / Retail / HR
**Live preconditions:** signed-in branch admin session (User1), a non-admin
branch member session (User2), a second branch/workspace for the isolation
check, and the deterministic sample branch or a branch with one XRM contact, a
Product and a Billing invoice table available.

1. **Named sale and trace** — In POS, select the XRM contact, add a product,
   choose `card` and confirm. Open the receipt and wait for **Lifecycle trace**.
   Verify the trace lists sale, customer, handoff, settlement, receipt, invoice,
   banking, fiscal, returns, reversals and shift close, and check
   `GET /api/pos/orders/:id/lifecycle` returns `settlement_status:
   method_recorded`, `settlement_confirmed: false`, invoice `amount_paid: 0.00`
   (or the unchanged balance), `banking.status: not_posted` and
   `fiscal.status: not_integrated`. Confirm no `banking_transactions` credit
   row was inserted by the sale.
2. **Return boundary** — Click **Record full return** (or POST
   `POST /api/pos/orders/:id/returns` with an idempotent `client_reference`).
   Verify the order becomes `returned`, the trace shows one recorded local
   return, Billing `amount_paid` is unchanged, and the response boundaries say
   Billing credit note, payment refund, bank and fiscal are `not_posted` /
   `not_integrated_no_fiscal_document`. Repeating the same `client_reference`
   returns the same return and does not double-count.
3. **Reversal boundary** — On a second completed sale click **Record reversal**
   (or POST `POST /api/pos/orders/:id/reversals`). Verify cash records
   `recorded` and card/Pix records `pending_settlement`; the invoice balance and
   Billing payment status remain unchanged, bank posting is `bank_not_posted`,
   and no fiscal document is issued.
4. **Shift close** — Click **Close shift** (or POST `POST /api/pos/shifts/close`
   with a `client_reference`). Verify the response summarizes orders, gross,
   unreversed completed net and totals by method, links orders via `shift_id`,
   and reports `banking_deposit: not_posted` and `fiscal_receipt: not_posted`.
   Repeating the same reference returns the same summary.
5. **Sale and HR authorization trace** — Using User2 (non-admin member), verify
   POS creates a named sale in the branch, `GET .../lifecycle` works only for
   that branch and returns 404 for a cross-branch order id. Verify User2 gets
   `403` for `POST /api/hr/recruitment`,
   `POST /api/hr/recruitment/:id/applications/:application_id/stage` and
   `PUT /api/hr/onboarding/:id`. Using
   User1 (admin), create an internal vacancy, advance an application from
   screening to hired, and mark the onboarding task done; verify each appears in
   the HR UI after reload. In a signed-out browser profile, verify a
   `/careers/<organization>/<vacancy>` page and application submission remain
   reachable without the internal HR session, and `/api/hr/employees` returns
   `401` without a session.
6. **Touch targets** — At 360–390px in the suite shell, verify the GB frame
   collapse toggle, navigation select and rail items, HR tabs/small actions,
   POS history/shift/trace actions and Retail controls are at least 44px tall.
   Record any control below 44px with its selector and screenshot.

---

# Part II — Collaboration UAT (multi-user)

**Scope rule.** This part is an acceptance script, not a wish list. Every
scenario exercises code that exists on `ci-fast`; the modules that implement the
behaviour are cited under each vertical. Behaviour the product does not
implement is listed in [II.9 Out of scope](#ii9-out-of-scope--no-implementation-on-ci-fast)
and is **not** a test — do not open a UAT issue asking for it.

**Lab setup (per run).**

- Two independent browser profiles: **User1** (owner) and **User2**
  (collaborator). A third profile may act as viewer/commenter; a standalone
  desktop instance may act as a second collaborator. Scenarios never record
  real names; the collaborator account is always **User2**.
- The chat window is opened at the suite desktop (`/`), then the app route
  (`/docs`, `/sheet`, `/slides`), never the raw HTML fragment.
- Synthetic fixtures only, named `GB-COLLAB-DOCS-001`, `GB-COLLAB-SHEET-001`,
  `GB-COLLAB-SLIDES-001`, `GB-COLLAB-TASKS-001`, `GB-COLLAB-NOTES-001`,
  `GB-COLLAB-P2P-001`. Do not delete pre-existing files.
- Each scenario passes only when observed in **both** clients. Screenshot each
  client at `/tmp/`; record the object, roles, operation and outcome.
- Record a row per criterion: `criterion | observed | PASS/FAIL`.

## C1 — Docs collaboration — 11 scenarios

**Evidence of implementation:** `botui/ui/suite/js/collab.js`,
`collab-socket.js`, `collab-share.js`, `collab-comments/`,
`collab-versions.js`, `collab-activity.js`, `collab-conflict.js`,
`collab-follow.js`, `collab-a11y.js`, `docs/modules/05_collab.js`,
`07_presence.js`, `docs/docs-export-helpers.js`,
`botserver/crates/botdocs/src/collaboration/` and `collab_state/`.

### COL-DOC-01 · Share a document with an editor

**App:** Docs / Drive
**Preconditions:** User1 owns `GB-COLLAB-DOCS-001` with two paragraphs; User2
is signed in on a second profile.

1. User1 opens the document and presses **Share**.
2. Invites User2's synthetic address with role **Editor**; presses **Add**.
3. User2 opens the share notification in the bell and clicks it.
4. User2 types `BETA-1` in the last paragraph and saves.
5. User1 reloads the document.

**OK:** the grant list shows User2 with the editor role; the notification
deep-links to the same document (same title and content); User2's edit persists
after User1 reloads; the owner and role are visible; no duplicate document is
created.

### COL-DOC-02 · Roles and the read-only shared link

**App:** Docs / Drive
**Preconditions:** The document from COL-DOC-01 is saved.

1. Share with User2 as **Viewer**; open the document in User2's profile and try to
   type or format.
2. Switch User2 to **Commenter**; retry editing; add a comment.
3. User1 creates a **viewer link**; open it in a private window.
4. Revoke the link; reopen it.

**OK:** the Viewer's save is refused with the permission message (the document
stays unchanged); the Commenter can post comments but not save edits; the link
opens the document read-only with the shared badge and no editing controls; the
revoked link reports that it is no longer available. On localhost the Share
dialog shows the "Shared links are not reachable yet" warning instead of minting
a dead link.

### COL-DOC-03 · Presence, avatars and typing

**App:** Docs

1. Both open the same document; User1 types in paragraph 1, User2 in
   paragraph 2.
2. User2 stops typing and waits five seconds.
3. User2 closes the document.

**OK:** each client shows the other participant's avatar (initials and colour)
without a reload; the typing indicator appears for the other participant and
clears after inactivity; closing removes the avatar from the other client.

### COL-DOC-04 · Remote cursor, selection and name tag

**App:** Docs

1. User1 places the caret at the start of paragraph 1; User2 at the end of
   paragraph 3.
2. User2 selects a full sentence.
3. User2 moves the caret into a table cell, then into a list item.
4. User2 leaves the document.

**OK:** each client renders the other's caret with the participant colour and a
name tag; the selection is highlighted in the same colour with a tag; the
position follows text edits, scroll and resize without moving the local caret;
the caret/selection disappears when the participant leaves; no caret is drawn in
another document.

### COL-DOC-05 · Simultaneous editing in different paragraphs

**App:** Docs

1. Create ten paragraphs. User1 edits paragraph 1; User2 paragraph 10; type
   for at least 30 seconds.
2. Both save (Ctrl+S and autosave).
3. Close and reopen the document in both clients.

**OK:** both clients converge on identical text; both edits survive the reopen;
no paragraph is duplicated or reordered; the save notice names the saved object,
not a different one.

### COL-DOC-06 · Simultaneous editing in the same paragraph

**App:** Docs

For each pair — insert+insert, insert+delete, delete+delete, replace+replace,
paste+typing:

1. Start from the known paragraph `ALPHA BETA GAMMA`.
2. Both edit the same sentence at the same time.
3. Both save and reload.

**OK:** both clients reach the same final text; no participant's insertion is
silently lost; no character is duplicated; no HTML is corrupted; the result is
deterministic (repeat the run once and compare).

### COL-DOC-07 · Save status tells the truth

**App:** Docs

1. User1 saves while User2 keeps typing.
2. Force a save failure (disconnect the network briefly during a save).
3. Restore the network and save again.

**OK:** the status region shows the real state (saving → saved / saved locally /
failed → retry); it never shows a green "saved" while the write failed; a
degraded save shows a warning naming the written object; the editor stays usable
while saving.

### COL-DOC-08 · Comments, replies, reactions and mentions

**App:** Docs

1. User1 selects a sentence; the comment chip appears; add
   `Please review ALPHA`.
2. User2 opens **Comments**, replies and adds a reaction.
3. User1 types `@` in a comment and picks User2; post it.
4. Resolve the thread; switch the **Open/Resolved** filter; reopen it.
5. Check the comments badge and unread count.

**OK:** the comment is bound to the selected range; the reply nests under the
thread; the reaction toggles; the mention autocomplete lists participants and the
mention is highlighted; resolve/reopen changes the filter result; the badge
reflects unread comments; the panel shows viewing/typing presence.

### COL-DOC-09 · Review status is server-owned and role-gated

**App:** Docs

1. User1 moves **Draft → In review**.
2. User2 (in a role that grants **Review**) moves **In review → Changes
   requested**, then back to **In review**.
3. User2 moves **In review → Approved**; then attempts an illegal transition
   (Approved → Draft).
4. User1 signs off.
5. Reload both clients.

**OK:** every legal transition appears in both clients after reload; the illegal
transition is refused with a clear message and the status does not change;
sign-off requires the sign-off capability; the permissions matrix persists on the
server.

### COL-DOC-10 · Versions, activity, conflict and follow

**App:** Docs

1. Save twice with different content.
2. Open **Version history**; name a version; restore the previous one.
3. Open **Activity**.
4. Create a concurrent-operation conflict (two clients submit the same document
   version through the collab ops API); open the conflict banner.
5. Press **Follow** for User2, then scroll in User2's client.

**OK:** history lists both snapshots with author and time; restore applies and
reports the save result; activity lists the edit events; the conflict banner
names the other actor and offers "keep server" / "keep mine"; resolving clears
it; Follow scrolls the local view to the collaborator's caret and can be stopped
immediately.

### COL-DOC-11 · Reconnect and offline draft

**App:** Docs

1. Open the document in both clients; take User2's client offline (devtools or
   interface down).
2. User2 keeps typing; User1 keeps editing.
3. Restore User2's network.
4. Close and reopen User2's client before reconnecting.

**OK:** User2 sees the collaboration unavailable/retry state instead of a silent
dead socket; User2's edits are kept as a local draft with a visible banner; after
reconnect the draft is restored; both clients converge or the conflict is
surfaced explicitly; no draft is cleared before the save is confirmed.

## C2 — Sheet collaboration — 7 scenarios

**Evidence of implementation:** `sheet/js/constants/06_boot.js`,
`06a_offline_replay.js`, `04b_collab_version.js`,
`sheet/js/modules-sheet-advanced/21_presence.js`, `04_undo.js`,
`04a_undo_keys.js`, `04b_undo_preview.js`, `js/collab-undo.js`,
`js/collab-anchors.js`,
`botserver/crates/botsheet/src/collaboration/{merge,undo,anchors,offline}.rs`;
feature documentation: `botbook/src/07-user-interface/apps/sheet.md`.

### COL-SHEET-01 · Presence, active cell and typing

**App:** Sheet

1. Both open the same saved workbook.
2. User1 selects A1; User2 selects C3; each types.
3. User2 stops typing; User2 closes the workbook.

**OK:** each client draws the other's active cell with a coloured border and name
tag; typing shows "is typing…" near the cell; the collaborator area shows both
users; the indicator disappears when the peer stops typing or leaves; a cell
indicator does not survive the peer disconnecting.

### COL-SHEET-02 · Concurrent writes to different cells

**App:** Sheet

1. User1 writes `ALPHA` to A1; User2 writes `BETA` to B1 at the same time.
2. Reload both clients.

**OK:** both cells keep their values in both clients; neither write overwrites
the other; row and column rendering is unchanged.

### COL-SHEET-03 · Concurrent write to the same cell

**App:** Sheet

1. User1 and User2 both type into A1 at the same time with different values.
2. Save both.
3. Inspect the losing client.

**OK:** the winner is deterministic (server sequence/actor/op id); the loser sees
"Another author saved this cell first — showing their value"; both clients show
the winning value after reload; no silent local overwrite.

### COL-SHEET-04 · Per-user undo and redo

**App:** Sheet

1. User1 sets A1=`ALPHA`; User2 sets B1=`BETA`.
2. User1 presses Ctrl+Z, then Ctrl+Y.
3. User2 presses Ctrl+Z.
4. User2 overwrites A1; User1 then undoes the older A1 edit.

**OK:** User1's undo reverts only A1 and leaves BETA intact; redo reapplies
only the caller's step; User2's undo reverts only B1; an undo whose target was
overwritten is refused with the "skipped/partial" message and does not erase the
peer's value; both clients converge.

### COL-SHEET-05 · Anchors follow structural shifts

**App:** Sheet

1. Create an undo step that targets C5.
2. Insert a row above it and a column to its left.
3. Delete the anchored row.

**OK:** the undo anchor resolves to the shifted coordinates after the insert; the
undo target follows the cell; deleting the anchored cell reports "that cell is no
longer on the sheet — nothing was undone" rather than writing to another cell.
(Cell comments use a fixed `sheetId:worksheet:cell` key; re-anchoring is not part
of this scenario.)

### COL-SHEET-06 · Offline replay

**App:** Sheet

1. Disconnect User2; User2 edits A1, B2 and a formula cell.
2. User1 edits A1 and C3 while online.
3. Reconnect User2.

**OK:** User2's offline edits are replayed as one merged batch; the toast reports
the number of merged edits; User1's newer A1 wins or the conflict is
surfaced; both clients converge after reload; no offline intent is lost.

### COL-SHEET-07 · Comments and sharing

**App:** Sheet / Drive

1. Select a cell; open comments; add, reply and resolve.
2. Share the workbook with User2 as editor; open it from **Drive → Shared**.

**OK:** the cell thread persists; resolve/reopen works; the shared workbook opens
for User2 and remains editable; a non-owner trying to share is refused by the
owner-only rule.

## C3 — Slides collaboration — 6 scenarios

**Evidence of implementation:** `slides/modules/03_canvas.js`, `04_events.js`,
`05_presence.js`, `06_comments.js`, `07_presenter.js`, `slides-collab.js`,
`slides/slides-shared.js`, `botserver/crates/botslides/src/{collab,presenter,shared_link}.rs`.

### COL-SLIDES-01 · Presence and object selection

**App:** Slides

1. Both open the same deck and slide; select different objects; type in a text
   box.
2. User2 moves to slide 3.

**OK:** the remote selection draws an outline and name tag on the object; a
typing pill appears on the element; collaborator avatars are shown; moving
slides clears the old outline and shows the peer's current slide.

### COL-SLIDES-02 · Object edits synchronise

**App:** Slides

1. User1 moves an element; User2 edits its text; both change another slide's
   background.
2. Reload both clients.

**OK:** both clients receive the element/slide updates; no element jumps to
another slide or duplicates; after reload both decks match.

### COL-SLIDES-03 · Per-user undo, redo and offline draft

**App:** Slides

1. User1 changes an element; User2 changes another; each presses undo/redo.
2. Disconnect User2; edit; reconnect.

**OK:** undo reverts only the caller's change; the other author's change stays;
redo reapplies only the caller's step; the offline draft is stored per deck and
published as a version snapshot on reconnect with the merged-count toast.

### COL-SLIDES-04 · Comments, versions, activity, share and conflict

**App:** Slides

1. Add a comment to an element; reply; resolve.
2. Save twice; open versions; restore.
3. Open activity.
4. Share with User2; create a viewer link; open the link.

**OK:** the comment is keyed to the presentation (plus element context when
opened from the element); versions list snapshots and restore writes the deck
with a save notice; activity lists edits; the shared link opens
`/suite/slides/shared.html?link=…` read-only; the conflict banner appears for
concurrent ops.

### COL-SLIDES-05 · Presenter mode

**App:** Slides

1. Start presenting; enable the laser; move the pointer.
2. The audience asks a question; upvote it; the presenter answers.
3. The audience navigates remotely; the presenter takes/releases control.

**OK:** the laser dot is broadcast to the audience; the question shows its
upvote count and can be answered; remote navigation changes the presented slide;
take/assign/release updates the presenter badge on both sides.

### COL-SLIDES-06 · Shared viewer and revoked link

**App:** Slides

1. Create a viewer link; open it in a private window.
2. Revoke it; reopen it.

**OK:** the viewer renders the deck read-only with no editing controls; the
revoked link reports unavailable and the shared-link guard stops polling.

## C4 — Canvas, Plan, Tasks and Notes — 4 scenarios

**Evidence of implementation:** `canvas/modules/04_canvas_export_api.js`
(`GBCollab` connect and full element-state sync, `/api/canvas/collaborators`),
`plan/modules/03_editor_actions.js`, `tasks/tasks-collab.js`,
`notes/modules/12_actions.js`.

### COL-CANVAS-01 · Collaborators and live canvas state

**App:** Canvas

1. Save `GB-COLLAB-P2P-001` as a `.draw` canvas; open it in both clients.
2. Add and move an element as User1; observe it as User2.
3. Open the collaborator list; share the canvas.

**OK:** User2 receives the updated element list and redraws; the collaborator
list is populated from `/api/canvas/collaborators`; sharing requires a saved
canvas and reports the collaborator count and link; an unsaved canvas is not
presented as shareable.

### COL-PLAN-01 · Concurrent task updates

**App:** Plan

1. Both open the same plan.
2. User1 changes a task title; User2 changes the same task's status; User1
   changes another task.

**OK:** edits arrive as plan updates; no task is duplicated; after reload both
clients show the same task fields.

### COL-TASKS-01 · Task comments and sharing

**App:** Tasks

1. Select a task; open comments; add, reply and resolve.
2. Share the task.

**OK:** the thread is keyed to the task id and persists; the share dialog opens
for the task resource; granting a role adds the person to the task grant list.

### COL-NOTES-01 · Note sharing

**App:** Notes

1. Open a sticky note; **Share**; grant viewer.
2. Open the note in the second profile.

**OK:** the share dialog opens for the note; the second profile can view it
read-only; owner-only actions remain hidden or refused.

## C5 — Notifications — 2 scenarios

**Evidence of implementation:** `botserver/src/main_module/routes/collab_routes/notifications.rs`,
`share_notify.rs`, `botui/ui/suite/js/gb-notifications-sync.js` and
`gb-notification-center.js`.

### COL-NOTIF-01 · Share notification and deep link

**App:** Desktop shell / Drive

1. User1 shares a document with User2.
2. In User2's client, open the bell; observe the new item; click it.
3. Mark it read/unread; clear read items.

**OK:** exactly one notification per grant (no duplicate); the badge increments;
the item opens the exact document (deep link), not the desktop shell; read,
unread and clear update the badge; the notification survives a reload because it
is server-backed.

### COL-NOTIF-02 · Mention and comment activity

**App:** Docs / notifications

1. User1 posts a comment mentioning User2.
2. In User2's client, observe the mention notification/toast and open the comment.

**OK:** the mention renders highlighted; it is discoverable from the mentions
list in the comments panel; opening it lands on the comment thread; the same
mention does not produce a duplicate toast after polling.

## C6 — Desktop standalone — 4 scenarios

**Evidence of implementation:** `botapp/` (Tauri app plus first-run wizard),
`botserver/.product.desktop-local`, `settings/partials/09_network.html` and
`settings/settings-network.js`.

### COL-DESK-01 · First run

1. Install the standalone build on a clean profile and launch it.
2. Complete language, administrator and network-mode steps.
3. Finish and open the desktop.

**OK:** the wizard validates fields and persists the administrator; the desktop
loads the product app list; `/api/product` matches the launcher; no download is
attempted when the installers are cached; a restart keeps the identity.

### COL-DESK-02 · Offline product surface

1. With the network disconnected, launch the app and open Chat and Drive.
2. Open Docs, edit and save.

**OK:** the app opens offline; Chat and Drive render; the save reports local or
offline state honestly; the desktop still enforces authentication (no anonymous
workspace) and the signed-in local owner reaches the product surface; a later
reconnect does not silently duplicate or overwrite the local draft.

### COL-DESK-03 · Network mode

1. **Settings → Network**: switch Offline → P2P; **Apply**.
2. Restart and check the badge/mode.
3. Switch back to Offline.

**OK:** the mode persists across restart (`GB_NETWORK_MODE` in the stack `.env`
plus the local preference); the badge reflects the saved mode; peer surfaces are
disabled in Offline and available in P2P.

### COL-DESK-04 · Standalone joins a browser session

1. Open the same document in the standalone app and in a browser profile.
2. Check presence, caret and typing; edit from each side.
3. Save both.

**OK:** both clients see each other and converge; the standalone participates as
a normal server session; one user in one client does not appear as two
participants.

## C7 — Peer network (P2P) — 4 scenarios

**Evidence of implementation:** `botserver/src/core/peer_network.rs`,
`peer_network_types.rs`, `main_module/routes/peer_network.rs`,
`botapp/src/desktop/wizard/handoff.rs`, `settings/settings-network.js`.

**What this is:** node identity, an in-memory registration/heartbeat table,
encrypted peer payloads, a signed home site and an enable/disable switch. **What
it is not:** model sharing or distributed inference (see II.9).

### COL-P2P-01 · Fail closed

1. With `GB_PEER_NETWORK` unset or no `GB_PEER_TOKEN`, call
   `GET /api/peer/status`, `POST /api/peer/register` and
   `GET /api/peer/home-site`.

**OK:** machine routes return unconfigured/503; no node identity is disclosed;
enabling requires an administrator or the single local desktop owner.

### COL-P2P-02 · Status, registration and heartbeat

1. Enable the node with a token; read the status.
2. Register a synthetic peer; heartbeat it; wait past the TTL.

**OK:** status returns this node's stable id/name and the peer table; register
adds the peer; heartbeat refreshes it; the peer expires after the TTL; the node
id is stable across restarts.

### COL-P2P-03 · Payloads and signed home site

1. Enqueue a synthetic encrypted payload for the peer; list payloads for the
   recipient.
2. Fetch the signed home site.

**OK:** the payload is listed only for its recipient; the home site is returned
only while P2P is enabled and carries a signature; disabling P2P stops both
surfaces.

### COL-P2P-04 · Shared-link viability guard

1. On localhost, open **Share → Create link**.
2. Configure a reachable shared-links base URL (or a non-loopback host) and
   retry.

**OK:** on localhost the dialog shows the "Shared links are not reachable yet"
warning with actions to open Shared Links/Network and does not mint a dead link;
with a reachable base URL the link is created and opens the read-only viewer.
This tests the existing guard only; it does not assert delivery through a relay.

## C8 — Collaboration accessibility and responsive layout — 3 scenarios

**Evidence of implementation:** `botui/ui/suite/js/collab-a11y.js`, the shared
share/comments/versions dialogs, and the identity tokens in
`botui/ui/suite/identity/tokens.css`.

### COL-A11Y-01 · Keyboard and focus

1. Open Share, Comments and Versions using only the keyboard.
2. Tab through; press Escape.
3. Trigger an error (invalid email).

**OK:** focus enters the dialog; the Tab order is logical; Escape closes it and
returns focus to the invoking button; the error is announced via
`role=status`/`aria-live`; focus does not escape the dialog while open.

### COL-A11Y-02 · Screen-reader announcements

1. With a screen reader, join/leave the document, post and resolve a comment, and
   cause a conflict.
2. Type continuously in both clients.

**OK:** join/leave, comment added/resolved and conflict are announced once
through the polite live region; typing does not produce a stream of
announcements; collaboration state is not conveyed by colour alone.

### COL-A11Y-03 · Narrow viewports

1. Open Docs, the Sheet comments panel and the Share dialog at 550 px and at
   390 px.
2. Open a remote caret/selection and the comments panel.

**OK:** no horizontal overflow; the comments panel fits (max 92vw) and does not
cover its close control; share fields and buttons remain reachable; name tags
stay inside the viewport; touch targets are at least 44 px; the document/table
still scrolls while the panel is open.

## II.9 Out of scope — no implementation on ci-fast

These items come from the audit brief but have **no implementation** in the
codebase. They are not acceptance criteria and must not be filed as UAT
failures; a product request belongs in a separate feature issue.

| Audit item | Why it is out of scope |
|---|---|
| P2P LLM model sharing / distributed inference | `peer_network.rs` implements node identity, registration/heartbeat, encrypted payloads and a signed home site only. There is no model catalog, provider dispatch, queue or remote-inference path. |
| Shared track-changes / redlines between users | Docs review **status** is server-owned (`collab_state/review.rs`), but redlines/changes are stored per browser (`DocsReview`, localStorage prefix `docs2425:`). |
| Comment re-anchoring after text edits | Selection comments are keyed by `docs:range` plus `docId:start-end` (`docs/modules/08_comments.js`); Docs comments have no anchor re-resolution. |
| Remote cursors on Canvas | Canvas connects `GBCollab` for full element-state sync and exposes `/api/canvas/collaborators`; it does not render remote carets or selections. |
| Cross-app "follow collaborator" | Follow is implemented for Docs, Sheets and Slides (`DocsPresence.follow`, `SlidesPresence.follow`, `SheetPresence.follow`); Canvas and Plan have no follow surface. |
| Per-user undo in Docs | The per-author undo engine (`js/collab-undo.js`, `botsheet/src/collaboration/undo.rs`) is consumed by Sheet and Slides; Docs uses its own history. |
| Sheet structural conflict merge | `botsheet/src/collaboration/merge.rs` states that structural conflicts (row deletion, merged ranges) and text runs are outside the modelled slice; only cell values converge. |
| Native mobile apps / OS integrations / ISO | The repo ships a Tauri desktop app and responsive layouts; there is no General Bots OS/ISO image or native iOS/Android app to acceptance-test. |
| Multi-device handoff/continuity layer | There is server persistence and responsive web, but no handoff/continuity protocol to test. |

---

## Part II collaboration scenario cross-walk (#3060)

This cross-walk maps Part II above to the 50 child cases in the
**Office collaboration offline readiness matrix (#3060)** above: **41
acceptance scenarios** (`COL-DOC`, `COL-SHEET`, `COL-SLIDES`, `COL-CANVAS`,
`COL-PLAN`, `COL-TASKS`, `COL-NOTES`, `COL-NOTIF`, `COL-DESK`, `COL-P2P`,
`COL-A11Y`) plus the **9 out-of-scope audit items** in II.9 (50 documented
checklist items). It **does not claim live UAT** and marks no scenario PASS;
every `COL-*` row still requires two real browser profiles (Alice = User1,
Bob = User2) and a per-criterion `criterion | observed | PASS/FAIL` table.
The main 50-case matrix and its offline guard live at
`botui/ui/suite/tests/issue_3060_office_collab_offline.js`; this cross-walk is
guarded by `scripts/tests/issue_3060_office_collab_readiness_offline.js`.

The branch-scoped sample pack provides deterministic, idempotent collaboration
fixtures for both identities: `common/collab.rs` seeds `GB-COLLAB-DOCS-001`,
`GB-COLLAB-SHEET-001`, `GB-COLLAB-SLIDES-001`, `GB-COLLAB-DRIVE-001`,
`GB-COLLAB-DRIVE-EDIT-001`, `GB-COLLAB-CALENDAR-001`, `GB-COLLAB-TASKS-001`,
`GB-COLLAB-NOTES-001`, `GB-COLLAB-GOALS-001`, `GB-COLLAB-MEET-001`,
`GB-COLLAB-MINUTES-001` and the synthetic collaborator
`collab-<branch_simple>@example.com`. Collaboration metadata (Drive shares,
calendar reminders, attendee RSVP and minutes actions) stays branch-bound and
is recorded in the sample ledger, so `sampledata disable` removes only those
rows. `GB-COLLAB-P2P-001` is the operator-saved `.draw` canvas named by the
Part II lab setup.

| Part II vertical | Scenarios | Branch fixture IDs | Offline guard | Live two-browser status |
|---|---|---|---|---|
| C1 Docs | 11 | `GB-COLLAB-DOCS-001` | `docs-collab-block-replace-offline.test.js`, `docs-virtual-save-offline.test.js`, `issue_3012_collab_cursor_presence_offline.js`, `issue_3716_collab_reconnect_resync_offline.js`, `issue_4828`, `issue_4242` | pending |
| C2 Sheet | 7 | `GB-COLLAB-SHEET-001` | `batch_38/issue_3705_{harness,model,client,world,hub,offline}.rs`, `issue_3705_sheet_collab_ui_offline.js`, `issue_3716_collab_reconnect_resync_offline.js`, `issue_4690_*`, `issue_4774_*` | pending |
| C3 Slides | 6 | `GB-COLLAB-SLIDES-001` | `issue_3055_slides_csrf_offline.js`, `issue_4202_presenter_*`, `issue_3716_collab_reconnect_resync_offline.js`, `issue_4853` | pending |
| C4 Canvas / Plan / Tasks / Notes | 4 | `GB-COLLAB-P2P-001`, `GB-COLLAB-TASKS-001`, `GB-COLLAB-NOTES-001` | `issue_4244_sample_uat_gaps_offline.js`, `issue_4301`, `issue_4487`, `issue_3684` | pending |
| C5 Notifications | 2 | `GB-COLLAB-DOCS-001` | `issue_4634_taskbar_mail_chat_search_offline.js` (no dedicated two-browser suite) | pending |
| C6 Desktop standalone | 4 | `GB-COLLAB-DOCS-001` | `issue_4508_vibe_standalone_helpers_offline.js` | pending |
| C7 Peer network (P2P) | 4 | `GB-COLLAB-P2P-001` | `peer_network_tests` / routes peer tests (CI) | pending |
| C8 Accessibility & responsive | 3 | `GB-COLLAB-DOCS-001`, `GB-COLLAB-SHEET-001` | `issue_3012`, `issue_4450_mobile_gaps_offline.js`, `issue_4798` | pending |

Offline readiness guard (no server, browser or cargo):

```bash
node scripts/tests/issue_3060_office_collab_readiness_offline.js
```

It validates `scripts/tests/fixtures/issue_3060_office_collab_uat.json`,
the 41 `COL-*` headings + 9 out-of-scope rows, deterministic UUIDv5 fixture
vectors, `common/collab.rs` and `collab_fixture_tests.rs` source contracts,
the `branch/mod.rs` test-module wiring, planned module row counts, and that
every referenced offline suite and implementation path exists. CI still runs
`cargo test -p botsampledata branch::collab_fixture_tests` and the crate tests
for `botdocs`, `botsheet`, `botslides` and the peer-network routes. Known
offline gaps (see each vertical's `offline_gaps`) remain live UAT work; do not
close #3060 until both identities have observed every criterion.

---

## Mobile verification matrix (#2421)

A mobile claim is PASS only with browser evidence from all five viewports below.
`scripts/check_viewports.py` opens one new tab per row against the running Obscura
CDP endpoint and prints one compact JSON line per viewport (`inner_width`,
`inner_height`, `scroll_width`, `horizontal_overflow`, `screenshot`). It never
navigates or closes another tab; the five screenshot files stay under
`/tmp/opencode/` as evidence.

| Name | Viewport | Pointer | Emulation | Must prove | Evidence |
|---|---|---|---|---|---|
| `phone` | 390×844 | coarse | mobile, scale 3 | one pane, drawer, back button, keyboard, safe areas | `/tmp/opencode/viewport_phone_390x844.png` |
| `phone-small` | 320×568 | coarse | mobile, scale 3 | no clipping, no horizontal scroll | `/tmp/opencode/viewport_phone-small_320x568.png` |
| `tablet-p` | 768×1024 | coarse | mobile, scale 3 | two panes, no drag needed | `/tmp/opencode/viewport_tablet-p_768x1024.png` |
| `tablet-l` | 1024×768 | coarse | mobile, scale 3 | two panes + browser frame still usable | `/tmp/opencode/viewport_tablet-l_1024x768.png` |
| `desktop` | 1440×900 | fine | desktop, scale 1 | unchanged from `main` (screenshot diff) | `/tmp/opencode/viewport_desktop_1440x900.png` |

Manual gate (needs an already-running browser; no local model calls):

```bash
python3 scripts/check_viewports.py --self-test
python3 scripts/check_viewports.py --cdp http://127.0.0.1:9223 \
  --url http://localhost:3000/default --out-dir /tmp/opencode
```

Every row needs `horizontal_overflow: false` (`scroll_width <= inner_width`),
a readable screenshot and no console error. The six flows in #2421 (login/chat,
Drive back-scroll, app switch, rotate/resize, keyboard, deep link) still follow
the one-short-script-per-action CDP rule in AGENTS.md; this helper only gates the
viewport shape. Record the result as a `criterion | observed | PASS/FAIL` table
on the child issue and cite the matrix row.

---

## Recording a run

Copy this block per scenario into the issue or a spreadsheet:

```
Scenario: DOC-01
Build:      <botserver commit / date>
Browser:    <name + version>
Result:     PASS | FAIL at step N
Evidence:   <screenshot / console / network>
Notes:      <what the bot actually did>
```

A vertical is green only when its ten rows are PASS. Failures are filed as
`UAT <ID>: <one-line symptom>` and link back to this file.

