# Docs — tracked revisions

Docs can track a text replacement inside a paragraph and review it later.

## Track and review

`POST /api/docs/:docId/revisions/track` records one pending replacement,
binding the author to the authenticated user and the timestamp to the server.
The replacement is stored as a `w:del` element containing `w:delText` and a
`w:ins` element containing `w:t`; run formatting (`w:rPr`), whitespace
(`xml:space="preserve"`) and XML escaping are preserved. Reopening the document
reimports both wrappers as pending revisions.

`GET /api/docs/:docId/revisions` returns the pending revisions and a requested
view: original, final or markup. The Docs **Review** panel lists each pending
revision with its author, timestamp and Accept/Reject actions. Original and
Final previews use the shared revision rule, while accepting or rejecting
remains a single-revision decision.

`POST /api/docs/:docId/revisions/decide` accepts or rejects one revision.
Accepting an insertion keeps its text as ordinary text; accepting a deletion
removes its deleted text. Rejecting does the opposite. Other pending revisions
remain untouched. Selections that overlap revisions, cross a protected field
or move text are refused without changing the stored document, and the same
refusal rules apply natively and in the browser worker.

## Release gates for the Rust writer

The new Rust Docs story-patch writer (`POST /api/docs/docx/story-patch`) is
fail-closed behind the `GB_OFFICE_RELEASE_DOCS_SAVE*` opt-in flags and tenant
allowlist, with `GB_OFFICE_RELEASE_ROLLBACK=1` as the global stop switch. When
unconfigured it refuses with `office_release_feature_disabled` and
`fallback_allowed: false`; the legacy `/api/docs/save` route stays ungated.
See [Office release gates](office-release.md) for the full per-format matrix,
native-write metadata, refusal codes, rollback and `.mpp` limitation.

## Shared Rust and WebAssembly rule

`resolve_text_revision` in `botserver/crates/botooxml/src/text_revision.rs`
implements the decision rule for both the native server and the
`wasm32-unknown-unknown` browser worker (`/suite/docs/docs-revisions-worker.js`).
The worker uses the shipped `botooxml.wasm`; when it is disabled or a reply is
stale, the client falls back to the server preview while preserving the user's
current decision and never reporting an unsaved change as saved. Saving a
no-op leaves the DOCX package entries byte-identical.

## No-op saves

When an imported or unbound document's HTML body, title, sidecar fields and
stored DOCX package already match the save, Docs returns `overwrote:false` with
the same `previous_version`/`new_version` and `preserved` fidelity instead of
writing replacement `.html`, `.meta.json` or `.docx` objects, revoking links or
bumping the revision. A real edit still writes the Docs copy and patches the
stored package.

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

## Concurrent paragraph saves

Docs saves carry the base revision and three-way merge top-level blocks when a
save is stale. Concurrent edits to distinct paragraphs converge without
duplicating text; the hidden page-setup marker is treated as document metadata
rather than a content block. Edits to the same paragraph keep an explicit
`data-gb-conflict="both"` revision wrapper until the user resolves it. After a
409 recovery the merged body is also folded back into the open editor so the
canvas matches the stored revision without a reload.
