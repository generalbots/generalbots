# Shared Slides previews

This crate owns the pure caption timeline, theme accent cascade and PNG placement
calculations used by the native Slides service and the shipped WebAssembly
worker. It has no storage, authorization, DOM or network access. A successful
preview always returns `save: "not-saved"`; only the authenticated service may
publish an edit after checking ownership, the stored revision and original bytes.

Run `bash scripts/build-slides-core.sh` from the repository root to test the
crate, rebuild `botui/ui/suite/slides/slides-core.wasm`, and compare the native
probe with the actual worker loading that artifact. This command must run after
other Rust builds finish. Commit the rebuilt artifact with changes to this crate.

Protocol 1 uses bounded JSON messages with request, session, revision and sequence
identities. The browser host rejects stale replies, cancels obsolete contexts and
falls back to `/api/slides/core/preview` when the worker cannot run. Native
caption lookups carry the complete track; worker-local timeline identifiers are
never used to address native cached state. Drafts survive a failed preview or
write. Logout and page exit clear host state.

Caption uploads retain one bounded UTF-8 WebVTT track and language on a stable
media item. Cue intervals include their start and exclude their end. PPTX and PDF
exports currently omit these captions; the media editor discloses that omission.

Theme writes require a Drive-bound PPTX and patch the owning theme part. Explicit
layout and slide overrides remain intact unless explicitly cleared. Unsupported
source representations refuse before publishing package bytes. Pending model
edits must be saved before a source theme edit.

Picture previews inspect metadata only. The service separately reads the
authorized source with a byte limit, validates the complete PNG, recomputes its
placement, and saves conditionally. Preserve-mode export allocates unused package
names and relationships and reopens the result before returning it.

Offline parity and adapter tests do not replace authenticated product UAT. Follow
`AGENTS.md` and `UAT.md`, start at `/`, use independent browser profiles, reopen
saved edits, and inspect the downloaded package before reporting acceptance.
