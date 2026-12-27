# Sample Data 🟡 PREVIEW - Common Pack & Verticals

> **One common app pack, ten UAT vertical overlays, no eleventh vertical.**

The demo seed layer in `botserver/crates/botsampledata/` has two explicit,
composable layers plus two deliberately non-seeded classes.

| Layer | Purpose | Owns tables? | Implementation |
| --- | --- | --- | --- |
| **Common app pack** | Industry-neutral foundation rows for every non-blocked app: one dashboard with widget and source, one document/deck/workbook metadata set, one approval, one bank account and transaction, one list and contact, one task, one canvas, one plan, one project, one saved query, one memory row and so on | Yes: each `ModuleSpec` in `branch/inventory.rs` names its apps and tables; table ownership is unique | `branch/seed.rs` (legacy modules) and `branch/common/` (`office`, `analytics`, `business`, `business_extra`, `work`, `workplace`, `platform`, `extras`) |
| **Vertical overlay** | Delta rows over the common pack for a UAT vertical: one case, actor, file or workflow transition, identified by stable common row IDs | No: overlays reuse the common row writers and write only tables already owned by the common modules they compose over | `branch/overlays.rs` (`OVERLAYS`) |
| **Client fixture** | UI-only state that has no database pack; the app renders local fixture data | No | `PackLayer::ClientFixture` in `branch/layers.rs` |
| **Blocked / non-seeded** | Surfaces that must not receive fake business data: outbound mail, campaigns, social posts, checkout/payments, automations, vault secrets, operator-owned connections/configuration, VM provisioning, live service monitors, tenant-owned templates and live external data | No: blocked apps have no module and no overlay tables | `PackLayer::Blocked` in `branch/layers.rs` |

The decision is **common app package + 10 vertical overlays**; app coverage is
not a reason to add an eleventh vertical. The ten overlays are exactly the UAT
verticals: `documents`, `spreadsheets`, `presentations`, `canvas-design`,
`data-database`, `media`, `personal-productivity`, `research-news`,
`code-automation` and `business`. Each overlay has ten localized labels
(`en`, `it`, `ru`, `pt-BR`, `es`, `fr`, `de`, `ja`, `ko`, `zh-CN`) and a
`sample-overlay-<name>-name` locale key.

## Inventory and ownership

`branch/layers.rs` classifies every registry app once as `Common`, `Overlay`,
`ClientFixture` or `Blocked`, with its module, tables and reason. The common
pack inventory (`APP_INVENTORY` and `MODULES`) stays compatible with the
branch pack contract:

- every registry app appears once in `APP_INVENTORY`, `APP_LAYERS` and
  `classification_for`;
- `Common` and `Overlay` apps map to exactly one `ModuleSpec`, and its tables
  match the app's tables;
- table ownership is unique across modules;
- a blocked app has no module and no table, and an overlay never owns a
  blocked app's surface;
- vertical overlays name only common modules that own their delta tables, and
  no table is written by two vertical overlays.

`botserver sampledata preview` prints the common pack table separately from the
vertical overlays table, naming every module table and every overlay table,
then lists the non-seeded apps with their layer and typed reason.

## Determinism, idempotency and cleanup

- Every row id is a UUID v5 of `gb-sample:{branch}:{module}:{key}` and every run
  id is `gb-sample:run:{branch}` (`branch/mod.rs`). Overlay rows use the ledger
  module `overlay:<vertical>` with the same branch scope, so branches never
  share ids.
- Every insert is `ON CONFLICT (id) DO NOTHING` and is recorded in
  `sample_data_objects` with the row hash; present-ledger writes use
  `ON CONFLICT (table_name, row_id) DO NOTHING`.
- Common modules and overlay activation run inside a savepoint
  (`SAVEPOINT gb_sample_atomic`): a write failure for one module or overlay
  rolls back its rows and ledger entries, so retrying after a partial failure
  converges without duplicates.
- `enable` seeds the common pack and, with `--overlay <name|all>`, composes the
  selected overlays over it. `disable` removes only registered sample rows;
  `disable --overlay <name>` removes only that overlay's ledger rows and keeps
  edited/referenced rows reported. Real tenant rows are never scanned or
  deleted.
- Seeds write only under the resolved sample or operator-selected branch; the
  nil/global scope is never used. Blocked surfaces have no writer and no
  outbound side effects (no mail, campaign, payment, webhook, HTTP or process
  call).

## CLI

```bash
# Inspect the common pack and the ten overlays without writing
botserver sampledata preview --branch <uuid>

# Seed the common pack, then compose all ten UAT overlays atomically
botserver sampledata enable --branch <uuid> --yes --overlay all

# Remove only overlay delta rows (common rows stay)
botserver sampledata disable --branch <uuid> --overlay documents,media
```

## Two-user UAT fixture coverage (#2996)

The six apps in the day-by-day, two-identity UAT (Chat, Drive, Goals, Mail,
Calendar and Meet) use the same branch-scoped rules:

| App | Layer | Deterministic data and boundaries |
| --- | --- | --- |
| **Chat** | Client fixture | Chat is user conversation: no seeded messages or sessions. The sample bot prompt is seeded in the sample bot's `.gbot/PROMPT.md`; each identity's history and ownership stay server-scoped. |
| **Drive** | Common pack (`office`) | Four file rows, one share and one starred path per branch, deterministic UUIDv5 from `gb-sample:{branch}:office:{key}`. File bytes remain in the user's OtterIO bucket. |
| **Goals** | Common pack (`goals`) | One objective and one key result per branch; the sample tenant also carries the clothing-retailer launch pack with check-ins, comments and links. |
| **Mail** | Blocked (outbound) + read-only sample mailbox | No sample row sends or queues mail. The sample tenant's local mailbox fixture seeds deterministic messages, folders, labels, draft, rule and signature per sample user; local composition reports that no external message was sent. |
| **Calendar** | Common pack (`calendar`) | One sample calendar, two private events, one bookable room and one attendee per branch; seed never sends invitations. Live invitations/RSVP are persisted through `calendar_event_attendees` rows and the event API. |
| **Meet** | Common pack (`meet`) | One room (`SAMPLE-ROOM`), published minutes and one open action per branch; seed does not start a call. Live rooms and signaling remain scoped to the branch. |

All common-pack rows derive their ids from the selected branch (`row_id`) and
insert with `ON CONFLICT (id) DO NOTHING`; overlays reuse the same writers and
ledger. `botserver sampledata preview --branch <uuid>` shows the rows before an
operator enables them. The live two-browser day-by-day checklist and evidence
requirements are in `UAT.md` (#2996); this section records only the offline
fixture contract and does not claim live UAT.

## Office collaboration fixtures (#3060)

Part II of `UAT.md` (41 acceptance scenarios plus 9 out-of-scope items) and
the 50 child cases of epic #3060 reuse the same branch-scoped common pack for
two-user Office collaboration. The additional rows are deterministic UUIDv5
from `gb-sample:{branch}:{module}:{key}`, inserted with
`ON CONFLICT (id) DO NOTHING`, and recorded in the sample ledger:

| Module | Extra collaboration fixtures |
| --- | --- |
| `office` | `GB-COLLAB-DOCS-001`, `GB-COLLAB-SHEET-001`, `GB-COLLAB-SLIDES-001`, `GB-COLLAB-DRIVE-001`, `GB-COLLAB-DRIVE-EDIT-001` drive rows and their shares to `collab-<branch_suffix>@example.com` (`planned_rows` = 16) |
| `calendar` | one shared recurring event titled `GB-COLLAB-CALENDAR-001` with attendee, reminder and calendar share (`planned_rows` = 9) |
| `tasks` | one extra task named `GB-COLLAB-TASKS-001` (`planned_rows` = 2) |
| `notes` | one extra sticky note named `GB-COLLAB-NOTES-001` (`planned_rows` = 2) |
| `goals` | one private objective named `GB-COLLAB-GOALS-001` (`planned_rows` = 3) |
| `meet` | one room, published minutes and open action named `GB-COLLAB-MEET-001` / `GB-COLLAB-MINUTES-001` (`planned_rows` = 6) |

The collaborator identity is synthetic and branch-derived, never a real
Directory user. `GB-COLLAB-P2P-001` remains the operator-created `.draw` canvas
from the UAT lab setup. Fixtures are seeded only through `botserver sampledata
enable`; no outbound mail, request or call is performed. The offline readiness
guard is `node scripts/tests/issue_3060_office_collab_readiness_offline.js`
(manifest `scripts/tests/fixtures/issue_3060_office_collab_uat.json`) and the
Rust source guards live in `branch::collab_fixture_tests`. This section records
the fixture contract only; it does not claim live two-user UAT.

## Relationship to Settings → Sample (#4244)

Settings → Sample still owns the ten industry/locale workday packs and the
scenario assets (brief, tracker, request mail and meeting calendar) in
`botsampledocs`. Its local DB/Drive seed layer receives those files and records
into `sample_workday_*`; this package owns the shared branch-scoped common app
pack and the ten UAT vertical overlays beneath it. Both reuse the same sample
tenant/branch isolation and deterministic-key rules.

## Related

- [Settings](./settings.md) — Settings → Sample workday runs and POS sample pack
- UAT (`UAT.md` at the repository root) — the ten chat verticals and collaboration cases
- [Clothing Retailer Launch Pack](../../13-ai-os/clothing-retailer-launch-pack.md) — existing vertical-style goals pack
