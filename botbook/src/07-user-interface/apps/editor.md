# Editor 🟡 PREVIEW — Code and File Editor

> **Code and file editor with a tenant/branch-scoped workspace and local git integration**

## Overview

Editor is the suite app with id `editor`
(`botserver/src/apps/registry/entries_extra.rs`, "Code and file editor with git
integration", `/suite/editor.html`). It opens a file tree and a local syntax-highlighting
code surface in one window: the window chrome supplies the title bar, so the
page itself has no internal header. The local editor engine lives under
`botui/ui/suite/editor/vendor/` and keeps a native `<textarea>` fallback when
its scripts fail to load.

The backend is `botserver/crates/boteditor` (feature `editor` in
`botserver/Cargo.toml`, routes in `crates/boteditor/src/routes.rs`). The
standalone workspace is addressed through `/api/editor`, `/api/editor/files`,
`/api/editor/file/*path`, `/api/editor/format`, `/api/editor/search` and
`/api/editor/git/*`. When the Editor is opened for a Vibe project it also
keeps the project explorer and buffer/save flow under `/api/vibe/projects/*`.

## What it does

| Capability | Detail |
|---|---|
| **Workspace file tree** | `GET /api/editor` returns the workspace metadata and file list; `GET /api/editor/files` returns the sorted recursive file paths. The tree excludes `.git`, `node_modules`, `target`, `.cache`, `.next` and `dist` |
| **Open and edit** | Selecting a file calls `GET /api/editor/file/*path` and loads the content into the shared local editor surface (or the textarea fallback). The path is validated under the workspace root; `.git` paths and symlink escapes are rejected |
| **Save** | `POST /api/editor/file/*path` (or `POST /api/editor/save` for Save As) writes the file, records the path -> Drive mapping and returns `path`, `bytes`, `revision` and the Drive mapping. An optional `expected_revision` returns HTTP 409 when the file changed on disk |
| **Search** | The toolbar search box calls `GET /api/editor/search?q=...` and lists path, line and preview matches; selecting a match opens the file at that line. Results are case-insensitive and capped at 200 matches |
| **Format** | **Format** calls `POST /api/editor/format` with the active content and path. Valid JSON is pretty-printed; invalid JSON is returned unchanged and reported as unformatted; plain text is normalized for CRLF and trailing whitespace |
| **Source control** | `GET /api/editor/git/status` lists changed leaves, `GET /api/editor/git/diff/*path` returns the working-tree diff (including untracked text files), and `POST /api/editor/git/commit` commits the selected paths or the whole working tree locally. No push or remote operation is performed |
| **Recovery and conflicts** | Project buffers keep local drafts, saved-vs-current compare, concurrent-change conflicts, and exact-line change navigation (existing editor modules) |
| **Empty, error and permission states** | No workspace files, unavailable git repository, 401/403 permission denial, save failure and searchable empty results appear as localized status messages rather than mock data |

## Workspace scope

Authenticated requests resolve the branch from the verified token
(`botsecurity_core::scope::branch_from_jwt`). Tenant workspaces live under
`{stack}/data/editor-workspaces/{org_id}/{branch_id}`; the legacy local
fallback is used only when no verified branch is present. Every file operation
runs through the path guard, and git operations run through `SafeCommand` with
the workspace root as the working directory.

### Sample fixture

For the dedicated sample tenant branch (`SAMPLE_BRANCH_ID` in
`crates/boteditor/src/fixtures.rs`), the first workspace request seeds an
idempotent sample project:

- `README.md` — the workspace introduction (committed).
- `config.json` — a compact JSON file left modified against the initial commit,
  so Source Control shows a real working-tree diff and **Format** produces a
  visible change.
- A local git repository with one initial commit and the uncommitted
  `config.json` change.
- Deterministic `editor_files` rows mapping `README.md` and `config.json` to
  `sample.gbai` / `editor/...` paths; user-saved content is never overwritten on
  rerun.

Other branches open with an honest empty workspace; no sample data is written
to the nil or global scope.

## Related

- [Vibe](./vibe.md) — project workspaces, dev VMs and Source Control dialog
- [Drive](./drive.md) — file storage behind Drive mappings
- [Designer](./designer.md) — BASIC dialog graph editor
- [Suite apps status](./suite-apps-status.md) — app stability classification
