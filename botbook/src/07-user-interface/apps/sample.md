# Sample data

Use a dedicated demonstration workspace. The common app package supplies
branch records such as contacts, orders and calendars. Ten overlays add
scenario records to the same package. App coverage belongs to the common
package, so it does not require another industry selection.

## Inspect and enable

Run `botserver sampledata preview` to see the common modules, their tables,
the overlays, and any unavailable features. The default target is the
dedicated sample branch. Preview leaves the database unchanged.
On a split installation built with sample data support, use
`botgateway sampledata preview --branch <uuid>` to inspect a specific demo branch.

Run `botserver sampledata enable --yes --overlay all` to prepare that branch.
To try a single overlay, replace `all` with a name from preview. Run
`botserver sampledata status` to inspect registered records. Repeating enable
reuses the sample bot. A skipped module needs attention even if other modules
finished successfully.

On a clean branch, the current common package registers 330 records across
35 modules. All ten overlays bring the total to 340. Disabling the documents
overlay leaves 339, including the shared Office records. These counts track
registered records, so check the apps separately to confirm what members
can see. Translation samples leave the account spending ledger untouched.

## What each layer owns

- The common package prepares shared database records. Point of sale and
  Retail can be prepared before their first browser visit.
- An overlay adds its own registered rows. For example, the documents
  overlay adds a scenario to the shared Office data.
- Settings → Sample provides the industry and language choices for a sample
  workday. The workday packs supply Drive documents, trackers and messages.
- Some demonstrations use local browser state or a runtime fixture. The
  [Events](events.md) replay example lives in the gateway's memory.
- Blocked actions such as sending campaigns, charging a payment method,
  provisioning a VM or creating real credentials stay outside the sample pack.

## Remove a sample

Run `botserver sampledata disable --overlay documents` to remove only the
documents overlay. Run `botserver sampledata disable` without an overlay to
clear the registered pack. Review any edited or referenced rows reported by
the command. Keep operator edits unless you have checked that they can be
discarded. Clearing the pack leaves the sample workspace and accounts in place.

## Two-user UAT fixture coverage (#2996)

The six apps in the day-by-day, two-identity UAT (Chat, Drive, Goals, Mail,
Calendar and Meet) use the same branch-scoped rules:

| App | Layer | Deterministic data and boundaries |
| --- | --- | --- |
| **Chat** | Client fixture | The common pack stays `PackLayer::ClientFixture` (no real-tenant conversation rows). The sample branch boot seed adds two deterministic localized conversations for the sample user — one with the `sample-chat-notes.txt` attachment reference and its Drive object/owner marker — and configures the sample bot's gated no-paid-LLM fixture provider, delayed-reply timing (`delayed_reply.delay_ms` = 1500) and localized suggestion/tool chips (`botsampledata/src/db/seed_chat.rs`, `botserver/src/llm/sample_chat_fixture.rs`). The sample bot prompt and skills stay in `.gbot/`; identity history and ownership remain server-scoped. |
| **Drive** | Common pack (`office`) | Four base file rows plus five `GB-COLLAB-*` files, shares and a starred path per branch, deterministic UUIDv5 from `gb-sample:{branch}:office:{key}`; enable retries only missing objects and preserves edits. Fixture bytes, shares and stars target the dedicated sample user's personal Drive (`user-<id>` bucket, `users/<id>/` keys); disable retains uploaded bytes. |
| **Goals** | Common pack (`goals`) | One objective and one key result per branch; the sample tenant also carries the clothing-retailer launch pack with check-ins, comments and links. |
| **Mail** | Blocked (outbound) + read-only sample mailbox | No sample row sends or queues mail. The sample tenant's local mailbox fixture seeds deterministic messages, folders, labels, draft, rule and signature per sample user; local composition reports that no external message was sent. |
| **Calendar** | Common pack (`calendar`) | One sample calendar, two private events, one bookable room and one attendee per branch; seed never sends invitations. Live invitations/RSVP are persisted through `calendar_event_attendees` rows and the event API. |
| **Meet** | Common pack (`meet`) | One branch-scoped room (`SAMPLE-ROOM-<branch_suffix>`), published minutes, one open action and the #4754 fixture: two branch-scoped scheduled rooms (`GB4754-<suffix>-A/B`) with participants, chat, polls, metadata-only recordings, transcripts and a ready-media recording/transcript (`meet_ready_media.webm`) for live playback and saved-transcript UAT; seed does not start a call or send invites. Live rooms and signaling remain scoped to the branch. |

All common-pack rows derive their ids from the selected branch (`row_id`) and
insert with `ON CONFLICT (id) DO NOTHING`; overlays reuse the same writers and
ledger. `botserver sampledata preview --branch <uuid>` shows the rows before an
operator enables them. The live two-browser day-by-day checklist and evidence
requirements are in `UAT.md` (#2996); this section records only the offline
fixture contract and does not claim live UAT.

## Office collaboration fixtures (#3060)

The following names identify synthetic records. This list does not claim live two-user UAT.
Open the same record in two separate signed-in profiles, make a small edit
as Alice and check Bob’s view after reloading. Check read-only access
separately before recording the result.

Part II of `UAT.md` (41 acceptance scenarios plus 9 out-of-scope items) and
the 50 child cases of epic #3060 reuse the same branch-scoped common pack for
two-user Office collaboration. The additional rows are deterministic UUIDv5
from `gb-sample:{branch}:{module}:{key}`, inserted with
`ON CONFLICT (id) DO NOTHING`, and recorded in the sample ledger:

| Module | Extra collaboration fixtures |
| --- | --- |
| `office` | `GB-COLLAB-DOCS-001`, `GB-COLLAB-SHEET-001`, `GB-COLLAB-SLIDES-001`, `GB-COLLAB-DRIVE-001`, `GB-COLLAB-DRIVE-EDIT-001` drive rows and their shares to `collab-<branch_simple>@example.com` (`planned_rows` = 16) |
| `calendar` | one shared recurring event titled `GB-COLLAB-CALENDAR-001` with attendee, reminder and calendar share (`planned_rows` = 9) |
| `tasks` | one extra task named `GB-COLLAB-TASKS-001` plus the deterministic redistribution fixture (`Sample six-hour task with two hours logged`, backups at 5h/3h, approved leave and missing skill, with the Timeclock employee link; `planned_rows` = 14) |
| `notes` | one extra sticky note named `GB-COLLAB-NOTES-001` (`planned_rows` = 2) |
| `goals` | one private objective named `GB-COLLAB-GOALS-001` (`planned_rows` = 3) |
| `meet` | `GB-COLLAB-MEET-001` room, published minutes and open action (`GB-COLLAB-MINUTES-001`) plus the #4754 fixture (two scheduled rooms with participants, chat, polls, metadata-only recordings, transcripts and the ready-media recording/transcript backed by `meet_ready_media.webm`; `planned_rows` = 28) |

The collaborator identity is synthetic and branch-derived, never a real
Directory user. `GB-COLLAB-P2P-001` remains the operator-created `.draw` canvas
from the UAT lab setup. Fixtures are seeded only through `botserver sampledata
enable`; no outbound mail, request or call is performed. The offline readiness
guard is `node scripts/tests/issue_3060_office_collab_readiness_offline.js`
(manifest `scripts/tests/fixtures/issue_3060_office_collab_uat.json`) and the
Rust source guards live in `branch::collab_fixture_tests`. This section records
the fixture contract only; it does not claim live two-user UAT.

## Office sample CLI uploads (#4662)

On the dedicated sample branch, `sampledata enable --yes` uploads nine files
to the sample user's personal Drive. New uploads carry the MIME type for each
file format so Drive clients can identify spreadsheets, presentations and text.
Running the command again fills in missing
files and preserves existing copies, including edits. Disabling the pack removes
eligible sample database records and retains uploaded files in Drive.
