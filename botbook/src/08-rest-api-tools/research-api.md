# Research API 🟡 PREVIEW

The research surface serves the **Research** app: a search box that answers from
the bot's knowledge base, a list of collections, a prompt shelf and a web-search
fallback chain. Most `/api/ui/research` handlers answer **HTML fragments** for
HTMX, and the few JSON answers there are small (value counts, provider results).
A separate JSON surface at `/api/research` returns cited KB answers and the
project/findings endpoints. This page documents what the handlers actually do;
the earlier version of this page described a REST design (collections with
pagination, items, saved history, report objects) that is not implemented.

## Table of Contents

- [Where it runs](#where-it-runs)
- [Authentication and tenant scope](#authentication-and-tenant-scope)
- [Route inventory](#route-inventory)
- [Cited answer and projects](#cited-answer-and-projects)
- [Collections](#collections)
  - [List — `GET /api/ui/research/collections`](#list--get-apiuiresearchcollections)
  - [Create — `POST /api/ui/research/collections/new`](#create--post-apiuiresearchcollectionsnew)
  - [Detail — `GET /api/ui/research/collections/:id`](#detail--get-apiuiresearchcollectionsid)
- [Search — `POST /api/ui/research/search`](#search--post-apiuiresearchsearch)
- [Recent, trending and prompts](#recent-trending-and-prompts)
- [Source counts and sources](#source-counts-and-sources)
- [Save and share](#save-and-share)
- [Web search — `POST /api/ui/research/web/search`](#web-search--post-apiuiresearchwebsearch)
  - [Provider chain](#provider-chain)
- [Web summarize and deep research](#web-summarize-and-deep-research)
- [History and instant answer](#history-and-instant-answer)
- [Not present](#not-present)
- [Defects worth knowing](#defects-worth-knowing)
- [See also](#see-also)

## Where it runs

| Item | Value | Source |
|---|---|---|
| Cargo feature | `research` (part of `allbutooxmlsdk`, on by default) | `botserver/Cargo.toml:116,291` |
| Router mount | merged into the office sub-router next to chat/docs/paper | `botserver/src/main_module/routes/feature_merge_office/sub_routes.rs:233-265` |
| Prefix | `/api/ui/research` | `botserver/crates/botresearch/src/lib.rs:17-27` |
| Suite app | `research.html`, category `ai`, status **Hidden** | `botserver/src/apps/registry/entries.rs:80-88`, `registry/ownership.rs:111` |
| Standalone pages | `GET /suite/research`, `/suite/research/new`, `/suite/research/project/:id` | `botserver/crates/botresearch/src/ui.rs:381-389` |

Two interfaces share the path: the suite app (`/suite/research/research.html`,
HTMX, calls the JSON/fragment handlers below) and a server-rendered page set at
`/suite/research` written by `ui.rs`. The latter is a separate, static-styled
page that fetches `/api/ui/research/collections` and links to
`/suite/research/project/{id}`; it is not the registry app.

## Authentication and tenant scope

| Caller | Result | Source |
|---|---|---|
| No session | 401 from the RBAC middleware — `/api/ui/research/**` GET and POST are in the authenticated route table | `botsecurity-auth/src/rbac_middleware/routes_user/ui.rs:28-29`, `middleware.rs:70-78` |
| Any authenticated role | allowed; there is no role or permission requirement on the prefix | same rows (empty role list) |
| Authenticated, but token carries no `branch_id` | handlers run with a scope that matches no row (`AND 1 = 0`), so lists come back empty and file-backed answers degrade to their empty state — no 403 | `botresearch/src/bot_scope_clause.rs:33-77`, `:354-362` |

The JSON `/api/research/**` family is also in the authenticated route table
(GET, POST, PUT and DELETE with an empty role list:
`botsecurity-auth/src/rbac_middleware/routes_user/app_routes.rs`), so any
authenticated caller reaches the prefix; the handlers enforce the branch scope.

Scope is resolved from the verified JWT branch claim, then narrowed to that
branch's default bot (`bots.is_default_for_branch = TRUE`, oldest first). There
is deliberately no process-global default bot: that lookup leaked one tenant's
knowledge base into another (#2880). `POST /collections/new` returns an **empty
200** when the scope cannot be resolved instead of an error
(`bot_scope_clause.rs:191-201`).

## Route inventory

The generated reference lists only the three `/suite/research*` page routes
(`generated/api-suite.md:106-108`). The `/api/ui/research/*` router is assembled
from `const` strings, and the generator only matches literal `.route("...")`
calls (`scripts/gen_api_reference.py:99`), so the table below is the inventory.

| Method | Path | Answer |
|---|---|---|
| GET | `/collections` | HTML list of `kb_collections` rows |
| POST | `/collections/new` | HTML for the created collection |
| GET | `/collections/:id` | HTML list of documents in a collection |
| POST | `/search` | HTML: optional AI answer + matching documents |
| GET | `/recent` | HTML: last 8 distinct recent queries |
| GET | `/trending` | HTML: query-count tag list |
| GET | `/prompts` | HTML prompt cards derived from collection names |
| GET | `/export/citations?q=` | HTML `<script>` that copies BibTeX to the clipboard; `&format=json` returns `{bibtex, count}` |
| GET | `/source-counts` | JSON counts `{all, web, docs, kb}` |
| GET | `/sources` | HTML source rows filtered by `category` (`all`/`kb`/`web`/`docs` or collection name) |
| POST | `/collections/save` | JSON `{ok, saved}` |
| POST | `/share` | JSON `{ok, share_url}` |
| POST | `/web/search` | JSON provider results |
| POST | `/web/summarize` | JSON summary over supplied results |
| POST | `/web/deep` | JSON synthesized answer over multiple searches |
| GET | `/web/history` | HTML history grouped by query |
| GET | `/web/instant` | JSON DuckDuckGo instant answer |
| GET | `/api/research?q=` (separate prefix) | JSON `gb-research-citation` answer, hits and not-found state |
| GET | `/api/research/:id` (separate prefix) | JSON project with findings |
| POST | `/api/research/:id/findings` (separate prefix) | JSON `{ok, id}` after adding a finding |

Router sources: `botresearch/src/configure_research_routes.rs:4-30`,
`web_search/configure_web_search_routes.rs:3-12` and the route constants in
`botresearch/src/lib.rs`.

## Cited answer and projects

`/api/research` is the JSON citation surface added for imported KB documents;
its route constants are assembled in `configure_research_routes.rs`. It uses the
same branch-scoped bot resolution as the HTML handlers and never calls an LLM.

| Route | Contract |
|---|---|
| `GET /api/research?q=<text>&limit=<n>` (alias `query=`) | Searches up to 500 `kb_documents` rows in the caller's bot scope, scoring query tokens (stopwords and tokens shorter than 2 are dropped) against file path, collection name and metadata JSON. `limit` defaults to `5` and is clamped to `1..20`. |
| `GET /api/research/:id` | Returns the branch-scoped `research_projects` row and its findings (newest first, up to 100). Invalid UUID `400`; unresolved scope or unknown/out-of-scope project `404`. Body: `{id, name, title, description, status, tags, created_at, findings[], findings_count, sources_count, insights_count, progress}`; `sources_count` and `progress` are literal `0` and `insights_count` mirrors the findings count. |
| `POST /api/research/:id/findings` | Body `{title, content?, finding_type?}` (`finding_type` defaults to `note`). Requires an integer UUID and non-empty title, resolves a branch-scoped project (`403 error-permission-denied` without scope, `404` when the project is not in scope), and inserts a `draft` finding with empty `supporting_sources`/`related_findings` and nil `created_by`. Answers `{ok: true, id}`. |

The search response carries `format: "gb-research-citation"`, `query`, `found`,
`not_found`, `answer`, `citations`, `hits` and `service: "available"`.
With a match, `answer` joins each hit as `answer [citation]` (falling back to the
file path), `citations[]` carry `id, file, collection, title, citation, locator,
version, sha256, destination`, and `hits[]` carry `score`, `citation` and
`answer`. With no match it answers `found: false`, `not_found: true`,
`answer: "Not found in the knowledge base."` and empty arrays. An empty query
answers `found: false`, `not_found: false`, `answer: null`, empty arrays and the
scanned `documents` count. The citation metadata comes from the KB rows written
by legacy document ingestion (see
[Migration](../07-user-interface/apps/migration.md#legacy-documents)) and the
same documents feed `GET /api/docs/kb/search` (see [Docs API](docs-api.md)).

## Collections

### List — `GET /api/ui/research/collections`

Returns an HTML list, one `div.collection-item` per row, built from
`kb_collections` restricted to the caller's bot and ordered by name
(`bot_scope_clause.rs:116-185`). Each row carries:

| Field | Type | Notes |
|---|---|---|
| `id` | UUID | `data-id`, also used by the detail link |
| `name` | text | display name |
| `folder_path` | text | shown next to the count |
| `document_count` | bigint | `document_count::bigint` in the query |

Empty state: “No collections yet / Create a collection to organize your
knowledge base”.

### Create — `POST /api/ui/research/collections/new`

JSON body `{ "name": string, "description": string? }`; the description is
stored in `folder_path`, which is what the list renders as the secondary line
(`bot_scope_clause.rs:203-231`). The physical collection name is derived from
the tenant scope (`KbTenantScope::collection_name`), so two tenants with a
collection named `hr` never collide (#2818). The answer is the new
`div.collection-item`, not the row.

The sidebar button in the suite app posts this route with **no body** and swaps
the answer into the list (`research-templates.js:6`), so the click produces a
400 (`name` is required) rather than a collection; the working path is the form
behind `/suite/research/new`.

### Detail — `GET /api/ui/research/collections/:id`

Returns the documents and saved answers of one collection as HTML
(`bot_scope_clause.rs`). The handler first loads `kb_collections` by `id` and
the caller's `bot_id`; a missing or out-of-scope collection answers an explicit
error fragment, never an empty collection. Knowledge-base documents are matched
on `kb_documents.collection_name` with the collection's **name** (the friendly
name the sample data writes, `botsampledata/src/db/seed_calendar.rs`), scoped to
the caller's bot and ordered by `file_path`, `LIMIT 50`.

Saved answers come from `research_collection_items` where `bot_id` matches the
caller and `collection_id` matches the requested collection. Unassigned rows
(`collection_id IS NULL`) and `research_shares` rows are excluded. Each saved
answer is decoded from its stored content envelope (`answer` plus de-duplicated
`references`) and rendered once with its references inside
`article.collection-saved-item`. The fragment carries
`data-collection-id`/`data-collection-name` so the suite can keep the
destination through HTMX swaps. A database or storage failure answers
`503` with a `data-collection-read-error` fragment instead of rendering the
empty state.

## Search — `POST /api/ui/research/search`

**Form-encoded**, not JSON. The extractor is `Form<SearchRequest>` with
`{query, collection, filters}` (`lib.rs:62-67`, `handle_search.rs:3-7`); the
app sends `query` and optionally `collection`
(`botui/ui/suite/research/research.html:21`).

Behaviour:

1. Empty query → an HTML prompt (“Enter a search query to find relevant
   documents”), 200 (`handle_search.rs:10-15`).
2. The query is recorded in `research_searches` with the caller's `branch_id`,
   so Recent/Trending/history reflect real activity (`:38-43`).
3. Matching runs over `kb_documents` with `LOWER(file_path) LIKE %q%` or
   `metadata::text ILIKE %q%`, restricted to the tenant bot, ordered by
   `file_path`, `LIMIT 20` (`:45-70`). This is a substring scan of the document
   index, not a vector search: it matches file names and metadata, never the
   extracted text of a document.
4. If an LLM provider is configured, the matching documents are passed as
   context and the model's answer is rendered first inside
   `div#answer-content`, followed by the document list (`:78-122`). On an LLM
   error the page is simply the plain result list.

Each result card is `div.result-item` with the file name, the collection name,
the metadata `summary` (or “Knowledge base document”) and three inert buttons
(View / Cite / Save) (`handle_search.rs:151-183`). The shell's own
`result-template` is a `div.result-card` (`research.html:237`) and the post-swap
hook looks for `.result-card` / `.answer-content` (`research-inline.js:210-230`);
the server emits `.result-item` and `div#answer-content`, so the Save/Share
buttons the hook appends never appear.

`filters` is accepted by the struct and ignored by the handler.

## Recent, trending and prompts

| Route | What it returns | Limit |
|---|---|---|
| `/recent` | `div.recent-item` rows for distinct queries (`query <> ''`) ordered by `created_at`, each posting the query back to `/search` | 8 (`handle_search.rs:184-240`) |
| `/trending` | `span.tag` per query with `COUNT(*)`, ordered by count then latest use | 8 (`:241-295`) |
| `/prompts` | `div.prompt-card` per knowledge-base collection (`kb_collections.name`, ordered by `document_count`), each posting the collection name as a search | 6 (`handle_prompts.rs:3-75`) |

These are aggregates over `research_searches` and `kb_collections`. When a bot
has no collections, `/prompts` falls back to three fixed cards (“Summarize my
knowledge base”, “Find recent documents”, “Search across sources”).

## Source counts and sources

`GET /source-counts` answers `{all, web, docs, kb}` where `all` and `kb` are the
same `COUNT(*)` of `kb_documents`, `web` counts rows whose metadata carries
`url`, `source_url` or `href`, and `docs = all - web`
(`bot_scope_clause.rs:86-114`).

`GET /sources` answers `{sources:[…]}` as HTML source rows; the handler reads
`category` first and falls back to `q`
(`handle_export_citations.rs:90-180`). Categories `all`, `kb` and `knowledge`
list the whole scoped KB; `web` lists rows carrying a URL in metadata; `docs` and
`documents` list the complementary non-web rows; any other category filters
`collection_name ILIKE %value%`. The app sends `category`, so its category clicks
now filter as labelled.

## Save and share

| Route | Body | Effect |
|---|---|---|
| `POST /collections/save` | JSON `{collection_id, title?, content, url?, sources?}` | validates the caller scope, a collection UUID that belongs to the caller's bot, and a non-empty answer; inserts one `research_collection_items` row through `INSERT ... SELECT FROM kb_collections` so a missing/out-of-scope destination writes no orphan row; stores the answer and references in the content envelope; answers `{ok:true, saved:true, id, collection_id}` or `{ok:false, saved:false, error:"tenant_scope_unavailable"\|"collection_id_required"\|"content_required"\|"collection_not_found"\|"save_failed"\|"internal"}` (`handle_export_citations.rs`) |
| `POST /share` | JSON `{title?, url?, channel?}` | inserts one `research_shares` row; answers `{ok:true, share_url:"/suite/research?share=<uuid>"}` (`share.rs`) |

Saved answers are read back only from the owning collection detail
(`GET /collections/:id`), which joins on the authorized `collection_id` and
`bot_id`. Share records stay separate (`research_shares` + unassigned
`research_collection_items.collection_id IS NULL`) and are never shown as
collection contents. The suite captures the selected answer, its existing source
references and the active destination when Save is clicked, disables the button
while the request is pending, and acknowledges Saved only after the server
confirms `{ok:true, saved:true}`. A missing destination or blank answer is refused
before any request; failure leaves the selected answer in place.

## Web search — `POST /api/ui/research/web/search`

JSON body, `WebSearchRequest` (`web_search/mod.rs:17-24`):

| Field | Type | Default | Used? |
|---|---|---|---|
| `query` | string | — | required; empty query returns an empty result set with `source:"none"` |
| `max_results` | integer | 10 | clamped to 25 |
| `region` | string | `wt-wt` | forwarded to DuckDuckGo only |
| `safe_search` | boolean | — | parsed, ignored |
| `time_range` | string | — | parsed, ignored |

Answer (`WebSearchResponse`, `mod.rs:36-43`):

| Field | Type | Meaning |
|---|---|---|
| `results[]` | array | `{title, url, snippet, source, favicon?, published_date?}` (`mod.rs:26-34`) |
| `query` | string | echo of the request |
| `total_results` | integer | `results.len()` |
| `search_time_ms` | integer | wall time of the provider chain |
| `source` | string | provider that answered |

### Provider chain

Every web caller — chat, the `web.search` API command and the agent
`web/search` tool — shares one chain
(`web_search/handle_search_history/provider_chain.rs:19-111`):

| Order | Provider | Condition |
|---|---|---|
| 1 | TinyFish (`tinyfish`) | only when the Vault field `tinyfish_api_key` in `secret/gbo/research` is set; used when it returns at least one result |
| 2 | Google News RSS (`google_news`) | only for news-worded queries (“news”, “notícia”, “headline”, “últimas”, …) |
| 3 | DuckDuckGo HTML, then lite (`duckduckgo`) | skipped as a success for news-worded queries |
| 4 | Google News again | fallback when DuckDuckGo returned nothing |
| 5 | Wikipedia (`wikipedia`) | any query |
| 6 | Mojeek (`mojeek`) | last resort; its error is the chain's error |

TinyFish is free but metered: **30 requests/minute and 500/hour**, one
process-wide limiter, 10 s timeout; over quota or on error the chain falls
through (`handle_search_history/tinyfish.rs:3-9,41,129`). The key is a Vault
credential, `secret/gbo/research` field `tinyfish_api_key` (#3242); the
environment is not a source and there is no config row.

## Web summarize and deep research

`POST /web/summarize` summarises **the results you send**, it does not fetch a
URL. Body `SummarizeRequest` (`web_search/mod.rs:45-50`):

| Field | Type | Default |
|---|---|---|
| `query` | string | — (not used in the prompt text) |
| `results[]` | array of `WebSearchResult` | required; empty → `summary:"No results to summarize."`, `confidence:0` |
| `max_length` | integer | 500 |

Answer `{summary, citations[], confidence}` (`mod.rs:52-57`), where each
citation is `{index, title, url, relevance}` with relevance decreasing by 0.1
per position, floored at 0.5 (`configure_web_search_routes.rs:66-74`).
`confidence = results.len() / 10`, capped at 1. Without an LLM the summary is
the concatenated snippets truncated at `max_length` and cut back to the last
sentence break; with an LLM the answer is truncated at `max_length * 2`
(`:76-117`).

`POST /web/deep` runs the chain once for the query, then once per related query
(one related query per extra depth level), de-duplicates by URL and stops at
`max_sources` (`:135-168`). Body `DeepResearchRequest`
(`web_search/mod.rs:67-73`):

| Field | Type | Default | Notes |
|---|---|---|---|
| `query` | string | — | required |
| `depth` | integer | 2 | clamped to 3 |
| `max_sources` | integer | 10 | clamped to 20 |
| `follow_links` | boolean | — | parsed, ignored — no page is fetched |

Answer `{answer, sources[], citations[], related_queries[], confidence,
research_time_ms}` (`mod.rs:75-83`). `answer` is prose from the LLM, or the
first five snippets as bullets when no provider is configured
(`configure_web_search_routes.rs:185-228`). There is no report object, no
sections array and no collection write.

## History and instant answer

`GET /web/history?page=&per_page=` answers HTML (`SearchHistoryQuery`,
`web_search/mod.rs:93-97`): `page` ≥ 1 (default 1), `per_page` ≤ 100 (default
20). Rows are `research_searches` **grouped by query**, with `COUNT(*)` and the
latest timestamp, newest first; the row id is the position in the page, not a
database id (`handle_search_history/history.rs:18-91`).

`GET /web/instant?q=` answers JSON from DuckDuckGo's instant-answer API:
`{answer, type, source:"duckduckgo"}` when the API returns an abstract, and
`{answer:null, type:"none"}` otherwise (`web_search/handle_search_history/instant.rs:3-28`,
`parse_duckduckgo_html.rs:215-240`). It does not return spelling suggestions or
related topics — the fields the page previously showed.

## Not present

The following were documented before and do not exist in the code:

| Claimed | Reality |
|---|---|
| Pagination, `sort`, `order` on collections | list query has no parameters |
| Collection items with `type`, `summary`, `source`, `tags` | items live in `research_collection_items` with an answer/references content envelope, read only from collection detail |
| `POST /search` returning JSON with `relevance_score` | form-encoded request, HTML answer, substring match |
| Trending topics with `related_topics`, `collection_count` | counts of past queries only |
| Prompt templates with `category`/`instruction` | collection names posted as searches |
| Web search `language`, `count`, `collection_id`, auto-add | not read; `max_results`/`region` only |
| `POST /web/summarize {url, max_words}` | summarises supplied `results[]`, `max_length` |
| Deep research `{topic, sources, format, collection_id}` and a structured report | `{query, depth, max_sources, follow_links}` → prose answer |
| History typed `search`/`summarize`/`deep` with `results_count` per run | grouped queries with counts of runs |
| Instant search suggestions and related topics | DuckDuckGo abstract answer |
| A `/api/ui/paper/import` bridge owned here | the app calls the Paper route (`botpaper/src/lib.rs:51`); it is documented in [Paper API](paper-api.md) |

## Defects worth knowing

| Defect | Evidence |
|---|---|
| “New collection” button posts no body → 400 | `research-templates.js:6` vs `NewCollectionRequest` (`lib.rs:69-72`) |

Saved answers are no longer write-only: reopening the owning collection reads
both its knowledge-base documents and its saved items, and storage errors are
reported separately from an empty collection.

## See also

- [Docs API](docs-api.md) — the word processor and its document store
- [Paper API](paper-api.md) — the note store the app exports to
- [Sources API](sources-api.md) — the `/api/sources` family, not `/api/ui/research/sources`
- [Knowledge Base](../03-knowledge-ai/knowledge-base.md) — how `kb_documents` is populated
- [Generated REST reference](generated/api-suite.md) — the three `/suite/research` page routes
