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
