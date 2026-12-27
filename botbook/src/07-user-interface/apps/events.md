# Event stream (Admin) 🟡 PREVIEW

<figure class="gb-screen"><div class="gb-screen-scroll"><img src="../../assets/suite/events-screen.svg" alt="Events Interface Screen" width="960" height="600"></div></figure>

> **Preview application.** Usable today, not yet part of the supported surface.

Event stream (Admin) is the **administrator** console for the platform event
stream: the 22 document, slide and sheet events the suite publishes, a
dead-letter ledger for deliveries that failed and a native automation that
reacts to `sheets.exported` without polling. It is not a calendar: it has no
appointments or reminders. Only administrator accounts see it in the launcher
(#3436); the API stays at `/api/events/*`. The unfiltered stream is the
administrative inspector and requires an administrator identity; filtered
subscriptions keep the live contract used by the automation.

## The event contract

An event name is a stable wire identifier, not a UI label. The current contract
(`botserver/crates/botevents/src/office/taxonomy.rs`) publishes:

| Source | Events |
|---|---|
| **Documents** | `doc.created`, `doc.updated`, `doc.commented`, `doc.review_requested`, `doc.approved`, `doc.published`, `doc.exported`, `doc.deleted` |
| **Document comments** | `doc.comment.added`, `doc.comment.updated`, `doc.comment.deleted`, `doc.comment.mention.added` |
| **Slides** | `slides.created`, `slides.updated`, `slides.presented`, `slides.exported`, `slides.deleted` |
| **Sheets** | `sheets.created`, `sheets.updated`, `sheets.refreshed`, `sheets.exported`, `sheets.deleted` |

Payloads are metadata-only by default: document bodies are not included unless
the producer explicitly attaches them. The schema version is shown in the app
header.

## What the screen does

| Panel | Behaviour |
|---|---|
| **Dead-letter replay** | Lists the tenant's failed deliveries with their idempotency key, attempts and status; replay delivers at most once |
| **Event stream inspector** | All authenticated event types, grouped by correlation reference, with pause, unread count, type filter and a timeline inspector |
| **Native automation** | Publishes a test `sheets.exported` event and shows the reactions the in-platform subscription produced on the live stream |
| **Event catalog** | Every registered name with one example payload |

The inspector keeps *occurrence time* (`payload.occurred_at`) separate from
*delivery status* (queued for subscribers, or dead-lettered when the delivery
ledger has a matching event id). Pausing stops the timeline from moving while
events keep arriving and shows how many are unread; resuming re-renders and
keeps the selected event in view. Selecting an event never replays it — the
inspector shows the replay scope and requires an explicit **Replay this
delivery** action.

Opening the inspector does not start with a blank timeline: the unfiltered
socket begins with the most recent 300 native envelopes and then continues
live. A filtered subscription starts at the tail, so the automation keeps its
current event for the next publish.

A fresh org/branch scope is seeded once with a deterministic fixture
(`evt-demo-001`, `sheets.exported`, metadata only, a reserved `.test` webhook
URL) so the dead-letter list and recent stream have one inspectable and
replayable delivery before any publish. The fixture is per tenant, uses fixed
ids and is never duplicated by repeated reads; replaying another tenant's key
returns `not_found`. The native automation panel publishes through
`POST /api/events/publish` and logs the reaction only when it arrives on the
filtered `/ws/events` socket; while the queue is loading, denied or
unavailable the publish action stays disabled and no reaction is simulated.

The native path uses the process-local dispatcher, so an automation does not
need an HTTP callback or a polling loop. Replaying a dead letter is keyed by
the same idempotency value the original delivery carried, which is what keeps a
retry from duplicating the effect.

## Routes

The app calls `GET /api/events/dead-letters`, `POST /api/events/replay` and
`POST /api/events/publish`; the live reaction stream is the authenticated
`/ws/events` socket. The generated family table is
[API / events](../../08-rest-api-tools/generated/api-events.md).

## Opening it

Events is an **administrator** application. Sign in with an administrator
account; the launcher lists **Event stream (Admin)** and opens it without a
Preview-mode step. A consumer account does not receive a launcher tile, and the
unfiltered stream answers `403 admin_required` instead of exposing the
administrative timeline.

## Limits

- The catalog is the Office taxonomy; it does not list unrelated webhook
  families from other crates.
- The inspector's initial window is the 300 most recent native envelopes; older
  history is not replayed on open.
- A dead letter stays in the ledger until it is replayed or pruned by the
  delivery store.
- The browser fallback reports a stream failure in the status line; it does not
  invent reactions that were never delivered.

## See Also

- [Automations](./automations.md) - Bot-level automation rules
- [Sheets](./sheet.md) - The app whose export the demo subscription watches
- [Apps overview](./) - Stability classification for the whole suite
