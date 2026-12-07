# Sources API 🟡 BETA

> **Knowledge sources, MCP servers, skills, connector registration and the
> Sources app's own fragments.** The crate is `botserver/crates/botsources/` and
> the authoritative route table is `botserver/crates/botsources/src/routes.rs:20-169`.

The family is mounted only with the `sources` feature, which `all-apps` includes
(`botserver/Cargo.toml:119,286-306`), by
`botserver/src/main_module/routes/feature_merge_platform/channels.rs:49`.

`configure_sources_api_routes` also merges two surfaces that are not knowledge
sources, so this one mount carries them too
(`botserver/crates/botsources/src/routes.rs:150-155`):

| Surface | Routes | Paged here |
|---|---|---|
| Microsoft 365 / SharePoint / Outlook | `POST /api/m365/auth/url`, `POST /api/m365/auth/exchange`, `GET /api/m365/sites`, `/drives/:site_id`, `/items/:drive_id`, `/mail` (`routes_m365.rs:19-25`) | No — no page does |
| Sources app pages | `GET /suite/sources`, `/suite/sources/mcp/add`, `/suite/sources/mcp/catalog` (`ui/configure_sources_ui_routes.rs:3-11`) | No |

## Table of Contents

- [Why there is no generated page](#why-there-is-no-generated-page)
- [Identity and tenant scope](#identity-and-tenant-scope)
- [Envelopes](#envelopes)
- [Knowledge sources — `/api/sources/kb`](#knowledge-sources--apisourceskb)
- [MCP servers — `/api/sources/mcp`](#mcp-servers--apisourcesmcp)
- [Skills — `/api/sources/skills`](#skills--apisourcesskills)
- [Sources app fragments — `/api/ui/sources`](#sources-app-fragments--apiuisources)
- [Connectors and ETL — `/api/integrations`](#connectors-and-etl--apiintegrations)
- [See also](#see-also)

## Why there is no generated page

`scripts/gen_api_reference.py` records the literal inside each `.route("…")`
call and cannot see a `Router::nest` prefix
(`scripts/gen_api_reference.py:101-116`). This crate builds every path from a
constant — `/api/sources/kb`, `/api/sources/mcp`, `/api/sources/skills`,
`/api/ui/sources`, `/api/integrations` — so the generated reference lists the
bare paths (`/`, `/query`, `/stats`, …) under unrelated families. The table in
`routes.rs` is the only complete inventory; the paths below are the real ones.

## Identity and tenant scope

KB routes resolve the caller's bot from the verified branch
(`resolve_bot_id_for_branch`, `botserver/crates/botsources/src/handlers/kb_handlers/resolve_bot_id.rs:39-75`).
Resolution fails closed: when no branch claim is present, list, query and stats
answer an empty collection instead of falling back to a global bot
(`handlers/kb_handlers/handle_query_knowledge_base.rs:24-34`,
`handle_get_stats.rs:8-14`). MCP and skill routes take an optional `?bot_id=`
query parameter and default to `default`.

## Envelopes

The envelopes do not agree:

| Surface | Success | Failure |
|---|---|---|
| KB | The typed object, no envelope | Plain text (`(StatusCode, String)`) |
| MCP | `{"success": true, "data": …, "error": null}` | `{"success": false, "data": null, "error": "<message>"}` |
| Skills | `{"ok": true, …}` | `{"ok": false, "error": "<message>"}` |
| Connectors | `{"success": true, …}` | `{"error": "<code>"}` |
| App fragments | HTML | HTML |

## Knowledge sources — `/api/sources/kb`

A "knowledge base" is not a container here: the rows are **documents** in
`knowledge_sources`, chunked into `knowledge_chunks`. There is no create-KB
route and no `name`, `description`, `chunkSize` or `chunkOverlap` field.

| Method | Path | Input | Answer |
|---|---|---|---|
| GET | `/api/sources/kb` | `status`, `source_type`, `page` (1), `per_page` (20, max 100) | HTML list fragment |
| POST | `/api/sources/kb` | multipart: `file`, `collection` (default `default`) | `UploadResponse` JSON |
| POST | `/api/sources/kb/query` | `QueryRequest` | `QueryResponse` |
| POST | `/api/sources/kb/reindex` | `{source_ids?, force?}` | `{success, sources_queued, message}` |
| GET | `/api/sources/kb/stats` | — | Five counters |
| GET | `/api/sources/kb/:id` | — | HTML detail fragment |
| DELETE | `/api/sources/kb/:id` | — | Empty HTML on success, error fragment otherwise |

`GET /` is an HTMX fragment, not JSON: it renders `.sources-list` with one
`.source-item` per row (name, type, chunk count, status) and inline
`hx-post`/`hx-delete` actions (`handlers/kb_handlers/resolve_bot_id.rs:289-420`).
A caller that expects JSON here gets markup. Each nested router registers its
index at `/`, which axum maps to the bare prefix, so the collection paths are
`/api/sources/kb`, `/api/sources/mcp` and `/api/sources/skills` — no trailing
slash (`axum-0.7 path_for_nested_route`).

The upload path is the only way a source is created
(`handlers/kb_handlers/resolve_bot_id.rs:97-287`):

- the body is `multipart/form-data`; `file` is required, `collection` is
  optional. Declared length and the extension/content-type/magic-byte triple are
  checked against `UploadClass::KnowledgeBase` before the body is buffered
  (`upload_policy::check_declared_length`, `validate_upload`).
- text is extracted, hashed with `compute_content_hash` and split with
  `chunk_text(&content, 512, 50)` — the chunk size and overlap are constants,
  not request fields.
- the answer is `UploadResponse {success, source_id?, message, chunks_created?}`
  (`botserver/crates/botsources/src/models.rs:111-117`). It is not the source
  row, and a failed extraction still answers `200` with `success: false`.

`QueryRequest` is `{query, collection?, top_k?, min_score?, include_metadata?}`
(`models.rs:119-126`). `top_k` defaults to 5 and is capped at 20; `min_score`
defaults to 0.0. The query is a PostgreSQL full-text rank plus a `LIKE` fallback
over `knowledge_chunks`, restricted to `status = 'indexed'` rows of the caller's
bot, ordered by `score DESC` (`handle_query_knowledge_base.rs:44-105`). It is not
a vector search; `include_metadata` is accepted and ignored, and every result's
`metadata` is `{}`.

`QueryResponse` is `{results, query, total_results, processing_time_ms}` where
each result is `{content, source_name, source_id, chunk_index, score, metadata}`.
An empty or unresolvable query returns `results: []` rather than an error.

`GET /stats` answers
`{total_sources, total_chunks, indexed_sources, pending_sources, failed_sources}`;
`pending` folds `pending`, `processing` and `reindexing`
(`handle_get_stats.rs:44-78`). There is no token count, average chunk size or
vector-store byte count.

`POST /reindex` does not re-chunk anything: it sets `status = 'reindexing'` for
the given ids (or every `indexed` row when `source_ids` is absent) and returns
how many rows were touched (`handle_query_knowledge_base.rs:228-275`).

## MCP servers — `/api/sources/mcp`

MCP servers are rows of `mcp.csv` in the bot's work directory
(`{bot_id}.gbai/mcp.csv`); the loader reads that file, and writes go back to it.
`GET` and `POST` answer the `ApiResponse` envelope.

| Method | Path | Input | Answer |
|---|---|---|---|
| GET | `/api/sources/mcp` | `?bot_id=` | `McpServerResponse[]` in `data` |
| POST | `/api/sources/mcp` | `AddMcpServerRequest` | `data` is a confirmation string |
| POST | `/api/sources/mcp/scan` | `?bot_id=` | `{file, servers_found, lines_processed, errors[], servers[]}` |
| GET | `/api/sources/mcp/examples` | — | `data: []` |
| GET | `/api/sources/mcp/tools` | `?bot_id=` | `McpToolResponse[]` |
| GET | `/api/sources/mcp/:name` | `?bot_id=` | One server, `404` when absent |
| PUT | `/api/sources/mcp/:name` | `AddMcpServerRequest` | confirmation string |
| DELETE | `/api/sources/mcp/:name` | `?bot_id=` | confirmation, `404` when absent |
| POST | `/api/sources/mcp/:name/test` | `?bot_id=` | `{status, message, response_time_ms}` |
| GET | `/api/sources/mcp/:name/tools` | `?bot_id=` | `McpToolResponse[]`, `404` when absent |
| GET | `/api/sources/mcp/:name/ui` | `?bot_id=` | UI resource catalog |
| GET | `/api/sources/mcp/:name/ui/:index` | `?bot_id=` | One UI resource, `404` when absent |
| POST | `/api/sources/mcp/:name/enable` | `?bot_id=` | confirmation string |
| POST | `/api/sources/mcp/:name/disable` | `?bot_id=` | confirmation string |

`McpServerResponse` is `{id, name, description, server_type, status, enabled,
tools_count, source, tags, requires_approval, ui_resources[]}`; it is derived
from the parsed CSV row, and `source` is the literal `"directory"`
(`botserver/crates/botsources/src/types.rs:15-46`,
`handlers/mcp_handlers/handle_list_mcp_servers_json.rs:54-83`).

`AddMcpServerRequest` is `{name, description?, server_type, connection, auth?,
enabled?, tags?, requires_approval?}` where `connection` is a tagged union —
`{"type":"stdio","command","args"}`, `{"type":"http","url","timeout"}` or
`{"type":"websocket","url"}` — and `auth` is `{"type":"none"}`,
`{"type":"api_key","header","key_env"}` or `{"type":"bearer","token_env"}`
(`types.rs:58-102`). Only `connection` and `auth` are stored; `tags` and
`server_type` are written as the connection type (`handle_list_mcp_servers_json.rs:85-148`).

`POST /:name/test` does **not** open a connection. It answers
`{status: "ok", message: "MCP server '<name>' is reachable", response_time_ms: 45}`
whenever the server exists in the configuration, and the latency is a constant
(`handlers/mcp_handlers/handle_disable_mcp_server.rs:51-75`). Treat it as a
configuration lookup, not a health check.

`GET /tools` merges two unrelated things: every registered BASIC keyword
(`server_name: "builtin"`, `source: "basic"`) and the enabled MCP servers' tools
(`source: "mcp"`, name prefixed `server.tool`)
(`handle_disable_mcp_server.rs:112-152`).

`GET /examples` always answers an empty array
(`handle_disable_mcp_server.rs:103-111`).

## Skills — `/api/sources/skills`

| Method | Path | Input | Answer |
|---|---|---|---|
| GET | `/api/sources/skills` | `?bot_id=` | `{ok, skills}` |
| POST | `/api/sources/skills` | `{bot_id?, content?, name?}` — `content` is the `SKILL.md` | `{ok, skill: {id, name, description, version, hash}, bot_id}` |
| DELETE | `/api/sources/skills/:id` | — | `{ok}` |
| POST | `/api/sources/skills/:id/enable` | — | `{ok, skill, enabled}` |
| POST | `/api/sources/skills/:id/disable` | — | `{ok, skill, enabled}` |
| GET | `/api/sources/skills/learned` | `?bot_id=` | `{ok, skills}` |
| POST | `/api/sources/skills/proposals` | proposal payload | `{ok, …}` |
| POST | `/api/sources/skills/proposals/accept` | acceptance payload | `{ok, …}` |

The install envelope validates the `SKILL.md` front matter before anything is
stored and answers `400 {"ok": false, "error": …}` when `content` is missing or
the package is malformed (`handlers/sources_handlers/handle_skills.rs:70-150`).
The displayed name comes from the front matter unless `name` overrides it. The
three `learned`/`proposals` routes are the #3090 learning loop: a proposal is
derived and reviewed before storage, and editing or deleting a learned skill
uses the package routes above (`routes.rs:65-79`).

## Sources app fragments — `/api/ui/sources`

This prefix exists for the Sources app. **Most of these routes return HTML**, so
they are screen fragments, not an integration API.

| Method | Path | Answer |
|---|---|---|
| GET | `/api/ui/sources/repositories` | HTML list of one static entry (`generalbots`) |
| POST | `/api/ui/sources/repositories/:id/connect` | JSON confirmation string |
| POST | `/api/ui/sources/repositories/:id/disconnect` | JSON confirmation string |
| GET | `/api/ui/sources/apps` | HTML list built from one hardcoded `crm` app |
| GET | `/api/ui/sources/prompts` | HTML prompt gallery; `?category=` filters |
| POST | `/api/ui/sources/prompts/save` | `{ok, prompt_id, collection, prompt, message}` |
| GET | `/api/ui/sources/templates` | HTML list from a static template set |
| GET | `/api/ui/sources/news` | HTML list of four hardcoded items |
| GET | `/api/ui/sources/mcp-servers` | HTML list of the parsed `mcp.csv` rows |
| POST | `/api/ui/sources/mcp/add-from-catalog` | HTML confirmation; form field `server_id` |
| GET | `/api/ui/sources/llm-tools` | HTML tag cloud (`20` keywords + a "more" counter) |
| GET | `/api/ui/sources/models` | HTML provider cards from a static catalog |
| GET | `/api/ui/sources/search` | HTML results; `?q=` matches prompt title/description only |
| GET | `/api/ui/sources/mentions` | **JSON** array, max 10 items |
| GET | `/api/ui/sources/api-keys` | HTML BYOK key list |
| POST | `/api/ui/sources/api-keys` | `{provider, key}` → `{success}` or `{error}` |
| DELETE | `/api/ui/sources/api-keys/:id` | `{success}` or `{error}` |
| GET | `/api/ui/sources/accounts` | HTML IMAP account list |
| POST | `/api/ui/sources/accounts/add` | HTML result |
| DELETE | `/api/ui/sources/accounts/:id/remove` | HTML result |

Behaviour worth knowing before building on them:

- `repositories`, `apps`, `templates` and `news` are **static**: the repository
  list is one hardcoded entry, the app list one hardcoded `crm` card and the news
  list four literal items
  (`handlers/sources_handlers/handle_list_repositories.rs:3-21,91-118,205-250`).
  Connect/disconnect verify nothing; they echo the id back.
- `prompts/save` echoes the submitted fields and stores nothing
  (`handlers/sources_handlers/mod.rs:22-38`).
- `search` only scans the prompt gallery's titles and descriptions
  (`handlers/sources_handlers/handle_models.rs:76-124`).
- `models` renders a fixed provider list and marks the one matching the
  configured `llm-provider`/`llm-url` as active; it is not a model catalog
  (`handle_models.rs:3-73`).
- `mentions` is the one JSON route here: `{name, display, type, icon,
  description}` with `type` in `repository`/`app`/`mcp`, drawn from two static
  lists plus `mcp.csv` (`handle_models.rs:126-199`).
- `api-keys` is BYOK, not a token API: the list reads `llm-key` from the bot
  configuration and shows a masked preview; `POST` writes a submitted
  `provider`/`key` pair and `DELETE` clears that key. Provider credentials are
  refused there — `openai-key`, `anthropic-key`, `weather-api-key` and every other
  Integrations-owned key answer
  `"This provider key is managed in Integrations; open Integrations and connect
  the provider there."` and write nothing, because the Integrations form is their
  only writer (`PUT /api/bots/:id/integration-connections`, secret in the
  connection's Vault entry). There are no scopes, expiries or `gbo_` tokens
  (`handlers/api_keys_handlers.rs:1-200`).

## Connectors and ETL — `/api/integrations`

| Method | Path | Input | Answer |
|---|---|---|---|
| GET | `/api/integrations/connectors/templates` | — | `{…}` template list |
| GET | `/api/integrations/connectors` | — | `{connectors: [ConnectorResponse]}` |
| POST | `/api/integrations/connectors` | `ConnectConnectorRequest` | `{success, id, secrets_vaulted}` |
| POST | `/api/integrations/connectors/:id/connect` | `ConnectConnectorRequest` | same as create |
| POST | `/api/integrations/connectors/:id/test` | — | live check result |
| POST | `/api/integrations/connectors/:id/sync` | — | sync result |
| DELETE | `/api/integrations/connectors/:id/disconnect` | — | result |
| GET | `/api/integrations/etl` | — | `{jobs: [EtlJobResponse]}` |
| POST | `/api/integrations/etl` | `CreateEtlJobRequest` | result |
| POST | `/api/integrations/etl/:id/run` | — | result |
| DELETE | `/api/integrations/etl/:id` | — | result |

`ConnectorResponse` is `{id, name, type, description, connected, active,
last_sync, last_test, last_test_status, records_synced}`
(`botserver/crates/botsources/src/types.rs:209-222`). `POST` validates the
caller-supplied target (base URL, host/port, endpoint URLs) before storing it and
refuses with `400 {"error": "connector_target_rejected", "reason": …}`
(`handlers/integrations_handlers.rs:100-125`). Sensitive auth fields are moved to
Vault; the row keeps only the path and a sanitized config
(`integrations_handlers.rs:127-150`).

Three details of that table do not behave as written:

- `POST /api/integrations/connectors` is bound to `handle_connect_connector`,
  which extracts `Path<Uuid>` for the connector id
  (`integrations_handlers.rs:86-90`). The path has no `:id` segment, so the
  extractor rejects the request before the insert: a connector can only be
  written through `/connectors/:id/connect`. Nothing in the suite calls either
  verb, so the gap is invisible in the UI.
- `records_synced` is the literal `0` in the list query; no sync writes it
  (`integrations_handlers.rs:44-80`).
- `POST /connectors/:id/sync` only stamps `last_sync_at` and
  `last_sync_status = 'success'`; it runs no ETL
  (`integrations_handlers.rs:237-252`).

The connector catalogue itself — providers, actions and auth — is documented in
[Connectors](../06-channels/connectors/index.md), whose generated pages are
checked against the seeds.

## See also

- [MCP Format](./mcp-format.md) — tool and server definition schema
- [Tool Definition](./tool-definition.md) — how tools are declared in BASIC
- [KB Integration](./get-integration.md) — how retrieval feeds the model
- [Connectors](../06-channels/connectors/index.md) — provider catalogue
