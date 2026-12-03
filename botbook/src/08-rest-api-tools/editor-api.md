# Code Editor API 🟡 BETA

The file browser and text editor behind the Code Editor app. The crate is
`botserver/crates/boteditor/`; the route inventory is generated from the
router — [API / editor](./generated/api-editor.md) — and this page documents
what those routes do.

> **The generated page over-reports methods.** `scripts/gen_api_reference.py`
> reads each `.route("…", …)` and every method name in the 400 characters that
> follow it (`scripts/gen_api_reference.py:113-116`). Two adjacent `.route`
> calls therefore lend their verbs to the path above, which is why the
> generated page shows `GET`+`POST` on `/api/editor/files` and on
> `/api/editor/save`. `botserver/crates/boteditor/src/routes.rs` is the
> authority for the methods listed below.

## Mounting

| Item | Reality |
|---|---|
| Feature gate | Mounted only with the `editor` feature (`botserver/src/main_module/routes/feature_merge_office/sub_routes.rs:44-48`). Without it every path below is a 404. |
| Prefix | `/api/editor`, the whole crate (`botserver/crates/boteditor/src/routes.rs:8-19`). |
| Authentication | None in the handlers: no extractor reads a user or a token, and the RBAC table grants `/api/editor/**` with an empty permission string (`botserver/crates/botsecurity-auth/src/rbac_middleware/routes_user/app_routes.rs:124-127`). The namespace is chosen by the server's `bucket_name`, not by the caller. |
| Storage | The server's temporary filesystem, not Drive: `$TMPDIR/gb-editor/{bucket_name}` when a bucket is set, otherwise `EDITOR_WORKSPACE`, otherwise `$TMPDIR/gb-editor/default` (`botserver/crates/boteditor/src/handlers/mod.rs:82-96`). The `editor_files` table helper in `storage.rs` has no caller and the table is never created. |

Paths are validated by `botsecurity_core::path_guard::PathGuard` with hidden
files allowed, no denied extensions and a maximum depth of 64
(`botserver/crates/boteditor/src/handlers/mod.rs:98-107`). An escape attempt
answers `400` with the sanitized guard message.

## Routes

| Method | Path | Body | Answer |
|---|---|---|---|
| `GET` | `/api/editor/files` | — | `{"files": ["name", …]}` |
| `GET` | `/api/editor/file/*path` | — | `{"content": "…"}` |
| `POST` | `/api/editor/file/*path` | JSON `{"content": "…"}` | `{"status": "success", "path": "…"}` |
| `POST` | `/api/editor/save` | form `content`, query `path` | HTML span fragment |
| `GET` | `/api/editor/save-as` | — | HTML dialog fragment |
| `POST` | `/api/editor/undo` | form `content`, query `path` | HTML-escaped text |
| `POST` | `/api/editor/redo` | form `content`, query `path` | HTML-escaped text |
| `POST` | `/api/editor/format` | form `content` | HTML-escaped text |
| `POST` | `/api/editor/magic` | JSON `{"code": "…"}` | `{improved_code?, explanation?, suggestions?}` |

Every request and response type is declared in
`botserver/crates/boteditor/src/handlers/mod.rs:19-57`.

## List Files

`GET /api/editor/files` reads the workspace root only — no subdirectory is
listed and no query parameter is read. It returns the entry names, sorted, with
no type, size or modification time (`handlers/files.rs:4-19`). A directory that
cannot be read yields an empty array rather than an error.

## Read and Write

`GET /api/editor/file/*path` returns the file as UTF-8 text in `content`; a
missing file answers `404 {"error": "File not found"}`, other read failures
`500` with a sanitized message (`handlers/files.rs:21-43`).

`POST /api/editor/file/*path` accepts `SaveFileRequest` — `content` is optional
and defaults to an empty string, `name` is accepted and ignored. Parent
directories are created, and the body is written verbatim
(`handlers/files.rs:45-86`). The answer is `{"status": "success", "path": …}`,
not the `success`/`size`/`message` envelope earlier revisions of this page
described.

## Save Dialog and Form Save

`GET /api/editor/save-as` returns an HTMX dialog whose form posts to
`/api/editor/save` with `content` and a `path` field
(`handlers/files.rs:88-105`). `POST /api/editor/save` reads `path` from the
query string (default `untitled.txt`) and `content` from the form, creates
parent directories and writes the file. It always answers `200` with one of two
spans: `<span class="save-notification ok">Saved</span>` or
`<span class="save-notification error">Save failed</span>`
(`handlers/files.rs:107-159`).

## Undo, Redo and Format

`POST /api/editor/undo` and `POST /api/editor/redo` take the current editor text
in the form field `content` and answer it HTML-escaped
(`handlers/edits.rs:3-45`). They do **not** restore a previous save: the session
registry is built by `editor_registry()`, which returns a fresh
`Arc<Mutex<HashMap<…>>>` on every call (`handlers/mod.rs:60-70`), so the stack
written by a save is dropped before the next request reads it. Treat these two
routes as an echo until the registry becomes shared state.

`POST /api/editor/format` reads `content` from the form and pretty-prints it
when the trimmed text starts with `{` or `[` and parses as JSON; anything else
is returned unchanged (`handlers/edits.rs:47-68`). The answer is HTML-escaped
text, not a JSON document.

## AI Assist

`POST /api/editor/magic` takes `{"code": "…"}` and answers a `MagicResponse`:

```json
{
  "improved_code": "optional replacement code",
  "explanation": "optional explanation",
  "suggestions": [{ "title": "…", "description": "…" }]
}
```

`improved_code` and `explanation` are omitted when absent; `suggestions` is
present only for an empty body, a missing LLM provider, or a reply that is not
valid JSON (`handlers/magic.rs:3-75`). A provider that is configured but fails
answers `503 {"error": "AI service unavailable"}`. No keyword fallback exists.

## Errors

| Status | Cause |
|---|---|
| `400` | Path rejected by the guard (`handlers/mod.rs:114-120`) |
| `404` | `GET` of a file that does not exist |
| `500` | Read or write failure; the detail is logged and sanitized |
| `503` | `/api/editor/magic` with a failing LLM provider |

## See Also

- [Files API](files-api.md) — Drive file storage; the editor does not use it
- [Git API](git-api.md) — commit the files edited here
