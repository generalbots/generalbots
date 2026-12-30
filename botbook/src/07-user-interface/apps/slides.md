# Slides — verified share-link analytics

Slides keeps two analytics tracks separate:

- **Local demo analytics** — deterministic browser-only viewer events under
  `gb-slides-analytics:<deckId>`, labelled `Local only — not saved to the server`.
- **Verified share-link views** — server-recorded aggregate counts shown in a
  separate verified section. These never mix with browser demo events and are
  never persisted in browser storage.

## Measurement policy and enablement

Recording requires both workspace privacy-policy enablement and explicit deck
enablement; the deck read (`GET /api/slides/:id`) includes a `measurement`
object with `enabled`, `status`, `deck_enabled`, `workspace_enabled`,
`consent`, `policy`, and `retention_days`.

Enable or disable measurement for a saved deck as its owner:

```http
POST /api/slides/:deckId/measurement
Content-Type: application/json

{"enabled": true, "retention_days": 90}
```

`GET /api/slides/:deckId/measurement` reads the current policy. Deck creation
may also include `{"measurement": {"enabled": true}}`. Disabled measurement
records no activity; the UI shows an explicit disabled state instead of zero.

## Share-link events and dedupe

A valid live share link records an **open** event when the shared deck loads,
and accepts bounded **slide-enter** events:

```http
POST /api/slides/shared/:token/events
Content-Type: application/json

{"type": "slide-enter", "session_id": "s-opaque", "event_id": "se-opaque",
 "slide_index": 1, "slide_id": "slide-2"}
```

`POST /api/slides/shared/:token/slide-enter` is an alias with the type implied.
Events use opaque short-lived session IDs and event IDs; retries with the same
event ID within a deck and session are deduplicated and never change totals.
Expired, revoked or disabled links record no further activity. The server
stores no IP address, email address, share token or deck body for these rows.
Recording is rate-limited per session and deck per minute and expires through
the configured retention window (default 90 days, max 365). Deleting a deck or
`DELETE /api/slides/:deckId/analytics` clears its analytics rows.

## Aggregate-only reading

Authorized deck owners read aggregate counts through:

```http
GET /api/activity?resource_type=slides&resource_id=:deckId
```

or `GET /api/slides/:deckId/analytics`. The response is aggregate-only: opens,
distinct sessions, slide entries, and ordered per-slide rows with stable slide
IDs. Raw activity rows (actor IDs, payloads, IPs) are never returned for
Slides. Viewers, unrelated accounts and administrators without an explicit
owner grant cannot read the aggregates. An enabled empty dataset reports zero;
a failed request reports unavailable in the UI.

## Shared Rust and WebAssembly summarizer

The deterministic count summarizer `summarize_slide_counts` lives in
`botslides/src/analytics/counts.rs` and is compiled both natively and for
`wasm32-unknown-unknown` in `botslides-analytics-wasm`, shipped as
`/suite/slides/slides-analytics.wasm`. The browser uses a Web Worker
(`/suite/slides/slides-analytics-worker.js`) with the dependency-free
`slides-analytics-rules.js` fallback. Only pre-aggregated counts and stable
slide IDs enter the protocol (`gb-slide-counts-v1`); session IDs, event IDs,
viewer identifiers, tokens and IPs are excluded. Responses are previews and
never record a view.

Small summaries stay on the native path; the worker is used when the encoded
aggregate exceeds **512 bytes** (`slides-analytics-client.js` cutoff), where
repeated breakdowns outweigh the transfer cost. Disabling the worker or a
stale/error reply falls back to the local rules while preserving the newest
permitted result without recording an event.

## App MVP sample deck and live fixture seed (#4776)

The Slides MVP ships a deterministic four-slide sample deck: a localized title
slide, an agenda with bullets, an image slide and a 3×2 table slide, with
speaker notes on every slide. All copy is available in the ten suite locales
and the fixture contains only synthetic text and a tiny inline PNG (no PII,
secrets, outbound requests or paid calls).

`POST /api/slides/fixture` seeds that deck through the release-safe, always
compiled handler in `botslides/src/handlers/fixture.rs`. It requires a verified
Slides identity (`401` without one), scopes the deterministic deck id to the
caller's owner and branch, and accepts optional `branch_id` and `locale` query
parameters (otherwise the caller's active branch and `Accept-Language` are
used). The response is a `FixtureSeedOutcome`:

```json
{
  "fixture": "slides-mvp-v1",
  "id": "<deterministic-deck-uuid>",
  "name": "Sample presentation",
  "created": true,
  "branch_id": "<branch>",
  "locale": "en",
  "slides": 4,
  "notes": 4
}
```

The seed is idempotent: rerunning it returns the same `id` with
`"created": false`, keeps operator edits and does not rewrite the stored JSON
or PPTX bytes. A different branch or owner receives its own deck. The route is
not gated behind a dev feature flag or environment variable. If storage is
unavailable it answers `503` with `slides_fixture_failed` (or
`slides_fixture_storage_unavailable`).

## PowerPoint order and non-contiguous sections (#4776)

Imported PPTX slide order always comes from `p:sldIdLst`, never from the
physical `slideN.xml` file names. Named sections (`p14:sectionLst`) may be
non-contiguous when PowerPoint moves a slide into another section: each
section keeps its own members in presentation order and section starts must be
strictly increasing, while the flattened membership still has to cover every
slide exactly once. Unknown, repeated, out-of-order or uncovered memberships
still fail closed. The parser in `botslides/src/pptx/order.rs` and the shared
planner in `botslides-core/src/sections.rs` (mirrored by the browser fallback
`22a_sections_fallback.js`) apply the same rule. The real
`botsampledocs/cases/PPTX-BOARD-01.pptx` fixture imports in order
`slide10, slide2, slide1, slide3` with Board at positions 0/1/3 and Appendix
at position 2, preserving the attached speaker notes.

## Media URL validation (#4776)

Media sources are validated before they are persisted. The insert hub accepts
absolute `http://`/`https://` URLs, root-relative single-slash paths and
base64 image/video/audio data URIs. An invalid value such as `not-a-url`
disables Insert and shows a localized reason
(`slides-insert-url-invalid`/`slides-insert-video-url-invalid`) instead of
previewing or inserting a broken `<img>`/`<video>`. The backend repeats the
check in `botslides/src/handlers/media.rs` and answers `422` with
`{"error":"invalid_media_url","code":"invalid_media_url"}` before any deck
write; a `drive_source` picture upload keeps its authorized Drive path.

## New deck boot race and localized title (#4776)

Boot opens the newest persisted deck from `GET /api/slides/list`; an empty
library opens one honest local blank deck. If the user creates a new blank
deck or opens another deck while the boot list is still in flight, the boot
request is invalidated so the late list response cannot replace the deck the
user just opened. New blank decks, title placeholders, save fallbacks and
`missing presentation` states use the localized `slides-default-title` and
`slides-deck-not-found` catalog keys across all ten locales, and open/import
failures use the localized `slides-open-*` copy.

## Shared read-only rich reader (#4776)

The standalone `shared.html` reader renders shared decks read-only from the
existing payload using safe DOM APIs: text, tables, charts (SVG from cached
chart data), images and media with HTTP(S)/root-relative/safe data sources.
Deck HTML is never injected; text is written as text nodes. The reader loads
`i18n.js`/`i18n-elements.js` so title, loading, missing-token, unavailable and
revocation states use the `slides-shared-*` keys. Revoking a link clears the
rendered deck and shows the localized unavailable state. Speaker notes remain
private: the backend `audience_deck` projection strips `slide.notes` before an
anonymous shared link response is built, so notes are not exposed to shared
readers even though the renderer is capable of displaying a public notes field
if a future payload explicitly provides one.

Browser UAT evidence for these MVP paths remains pending until the live
environment is retested; the offline tests and the Rust fixture/order tests are
source-checked but do not claim a browser pass.

## Collaboration deployment modes

The office collaboration transports in `botsheet`, `botdocs` and `botslides`
keep presence, per-user undo and live socket broadcast state in process
memory. The server-authoritative `/api/collab/ops` log is durable and shared
between server processes (advisory-locked revisions, Lamport clocks,
idempotent `client_op_id` and `/api/collab/ops/sync` replay verdicts). That
log alone does not replicate live rooms, presence or undo stacks. A
multi-replica deployment must therefore not claim multi-writer collaboration
over these live transports unless all writers for a document are routed to one
owning process (single-writer/sticky routing) or the room/presence/undo
backend is moved to shared state. In the default single-process topology the
in-memory transport state and the shared operation log live in the same
process. See also [Sheet](sheet.md).

## Print/PDF media and permission-change recovery (#4186)

The Slides PDF command requests the printable HTML export from
`POST /api/slides/export` (`format: "html"`), pins each distinct slide
width/height to its own named `@page` rule (`gb-slide-<W>x<H>`), injects
`@media print` rules that start each slide on a new sheet and request exact
colors (`print-color-adjust: exact`), waits for images to load/decode and fonts
to be ready (bounded at 15 seconds with a slide/image failure report and retry),
and prints the result through a sandboxed iframe. Text, images (including
crops), shapes (fill, stroke, opacity and rotation), tables and charts are
included in the HTML and server PDF exports at the authored page size. Unknown
or unsupported media remains a visible read-only placeholder with a
compatibility warning rather than a silent image conversion.

Slides writes require an `owner` or `editor` grant; `commenter`, `viewer` and
revoked callers receive a typed `403 slides_acl_denied` without modifying the
stored presentation. The editor keeps the local draft and edited title on a
denied element update, save or rename, marks the deck unsaved, and reports the
permission refusal instead of reloading or discarding the draft. Sharing
protects the owner grant from the remove control, applies role changes by
upserting the grant, reports revoke/transfer failures in the dialog, and the
shared reader revalidates its link on focus, visibility and a bounded interval,
clearing the rendered deck on `401`/`403`/`404`/`410`.

Offline regressions for these paths are source-checked and executed in
`botui/ui/suite/tests/issue_4186_slides_print_media_offline.js` and
`botui/ui/suite/tests/issue_4186_slides_permission_recovery_offline.js`; live
browser UAT for print/PDF and a two-user permission downgrade/revocation still
requires a running stack and Chromium.
