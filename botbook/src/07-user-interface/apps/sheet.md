# Sheet — collaboration, replay and limits

Sheet is the browser spreadsheet app (`/suite/sheet/sheet.html`) with
localized load/open/error states, formulas, charts, filters, sorting,
validation, comments, sharing and real-time collaboration. This page records
the collaboration, offline replay, undo and save/import limits implemented by
the current code. It does not claim a live two-browser UAT pass; live
evidence and per-scenario steps stay in `UAT.md` (C2 — Sheet collaboration).

## Presence, cursors, typing and follow

Connected collaborators are shown in the toolbar collaborator area
(`collaborators`, up to six avatars) and in the shared follow panel
(`collab-follow.js`, `followBtn`). Each peer's active cell is drawn as a
coloured border with a name tag; range selections draw a tinted rectangle with
a name tag, and a typing pill appears near the cell while the peer is typing.
Indicators are scoped to the active worksheet, clear when the peer stops
typing, moves, leaves or disconnects, and are removed on socket disconnect.
The audience policy (`collab-audience.js`) gates cursor, selection, typing and
follow visibility for the sheet's classification and role (for example a
commenter does not see remote carets and cannot follow).

`SheetPresence.follow(userId)` scrolls to the peer's cursor or selection on
the active worksheet; the follow panel is keyboard reachable, closes on
Escape and is not offered when the audience policy disallows following.

## Cell sync, conflicts and validation refusals

Cell writes use the shared `GBCollab` WebSocket plus the sheet version cursor
(`SheetVersion`, `04b_collab_version.js`). The server stamps each accepted
write with a sheet-wide `seq`; the browser stores the last applied `seq`,
applies each remote op at most once and ignores frames for another worksheet.
A stale write is rejected and surfaced instead of silently replacing a peer's
value; the socket `cell_conflict` path repaints the authoritative value and
announces "Another author saved this cell first — showing their value".
Formula-bar and in-cell commits paint optimistically, roll back when the
server refuses the write, and keep queued offline edits. Rapid edits to one
cell coalesce into one pending write while Save still waits for the flush.

Server validation refusals are delivered as `cell_refusal`; the grid keeps the
last committed value and shows the localized worksheet/address error instead
of leaving an invalid optimistic edit painted. The merge model converges cell
values with an LWW register ordered by `(seq, actor, op id)`. Structural
conflicts (row deletion, merged ranges) and text runs are outside that model
and do not claim convergence.

## Offline replay and reconnect/resync

While disconnected, accepted local edits stay queued in the shared undo engine
keyed by a stable cell anchor. On reconnect the sheet first reconciles missed
operations from `/api/sheet/:id/ops?since=<cursor>`, then replays the retained
queue as one `offline_replay` control frame instead of writing cell-by-cell.
The server ranks the batch by its Lamport claim and returns
`offline_merged` (repainting the cells it kept and reporting applied/lost
counts) or `refused` with the reason and current value; the UI reports how
many offline edits were merged.

If the retained operation tail has been truncated or the server answers
`resync_required`, the client reloads the authoritative workbook instead of
replaying against a gap. An explicit resync frame (`onResync`) forces the same
reconcile-before-flush path even when the socket never dropped (#3716). The
sheet's offline replay adapter is `sheet/js/constants/06a_offline_replay.js`.

## Per-user undo and redo

Undo/redo is per author: `SheetUndo` (`04_undo.js`) and the shared
`GBUndoEngine` keep one stack per collaborator (default depth 100), so Ctrl+Z
reverts only the caller's own step and leaves peer edits intact. Each undo
entry is anchored (`SheetAnchors`, `04_undo_anchors.js`) so it follows row,
column and worksheet structural shifts; deleting the anchored cell instead
refuses with "That cell is no longer on the sheet — nothing was undone."
An undo whose target a peer has overwritten is refused as skipped/partial
rather than erasing the peer's value.

While connected, undo/redo asks the server for a per-author inverse
(`collab-undo.js`, `botsheet/src/collaboration/undo.rs`) and handles
`undo_ack`/`undo_refused`; offline it keeps the local preview path. Opening a
different workbook resets that workbook's undo/redo stacks.

## Comments and sharing

Cell comments are threaded per cell (add, reply, resolve/reopen) and use the
shared collaboration comments UI. Their key is fixed to
`sheetId:worksheet:cell`; comments do not re-anchor after structural edits.
Sharing uses the Sheet share dialog and Drive share grants; only the workbook
owner may change sharing, while a collaborator with an edit grant can open
and save the owner's workbook. The sample fixture (`GB-COLLAB-SHEET-001`)
includes a collaborator edit grant, and the `sheet-*.ftl` collaboration keys
are localized across the ten suite locales.

## Large files, preview windows and save refusal

Small XLSX/XLSM workbooks import completely (formulas, charts, validation,
tables and the retained source package preserved for save-back/export). The
importer enforces a hard limit of 250,000 cells per worksheet plus the
configured row limit; binary imports use the same per-sheet cap.

Oversized workbooks (including narrow 50,000-row sheets below the hard import
cap) take a bounded `206 Partial Content` first-viewport preview (60 rows by
32 columns) with `first_viewport` metadata and continuation markers; the full
package stays server-side and is never shipped as base64 JSON. Later
rectangles and deep jumps use `GET /api/sheet/:id/window`, which skips earlier
rows without materializing them, caps a window at 1,000 rows by 256 columns
and reports truthful `truncated`/`continuation` markers.

A bounded preview refuses `/api/sheet/save` and `/api/sheet/export` with
`409` and code `sheet_preview_incomplete` instead of persisting or exporting a
partial workbook; the retained source stays untouched. Every JSON save is also
admitted as `WorkClass::OfficeJsonSave` with typed `413`/`507`/`429`
refusals, so an oversized, over-budget or busy save fails explicitly rather
than being silently lost.

## Current limitations

- The current Sheet toolbar exposes no row/column insert or delete command.
  The undo-anchor registry and collaboration control frame already know how
  to shift anchors for structural edits (`insertRows`, `deleteRows`,
  `insertSpace`, `deleteSpace`, `anchor_shift`), but there is no user-facing
  structural row/column operation wired to them yet.
- Merged-range and structural conflicts are not merged by the cell-value
  convergence model; only cell values converge.
- Cell comments stay attached to fixed coordinates after structural edits.
- Follow shows the peer's current cell or selection; it does not take over the
  local caret.

## Collaboration deployment modes

The office collaboration transports in `botsheet`, `botdocs` and `botslides`
keep presence, per-user undo and live socket broadcast state in process
memory. The server-authoritative `/api/collab/ops` log is durable and shared
between server processes (advisory-locked revisions, Lamport clocks,
idempotent `client_op_id` and `/api/collab/ops/sync` replay verdicts; Sheet
also replays per-workbook operations through `/api/sheet/:id/ops`). That log
alone does not replicate live rooms, presence or undo stacks. A multi-replica
deployment must therefore not claim multi-writer collaboration over these live
transports unless all writers for a document are routed to one owning process
(single-writer/sticky routing) or the room/presence/undo backend is moved to
shared state. In the default single-process topology the in-memory transport
state and the shared operation log live in the same process.

## Verification

Offline suites covering these contracts include
`issue_3012_collab_cursor_presence_offline.js`,
`issue_3705_sheet_collab_ui_offline.js` with its Rust ports in
`scripts/botcheck/tests/regressions/apps-ui/batch_38/`,
`issue_3716_collab_reconnect_resync_offline.js`,
`issue_4690_sheet_*_offline.js`, `issue_4774_sheet_*_offline.js` and the
`botsheet` collaboration/import/export Rust tests. They are offline checks,
not live two-browser UAT evidence.
