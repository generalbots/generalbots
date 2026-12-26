# Dashboards API 🟡 BETA

> **The HTTP contract behind the Dashboards app.** `botdashboards` stores
> dashboards, widgets and data-source definitions and answers a query request
> with a suggested visualisation. The route list is generated from the router —
> [API / dashboards](./generated/api-dashboards.md) — and this page explains the
> bodies, the answers and the handlers that are stubs.

The previous version of this page described a complete analytics service:
pagination envelopes (`total`, `page`, `limit`), templates with preview images,
widget data computed from a data source, SQL pass-through
(`POST /query` with a `SELECT`), connection latency, and per-widget caches. The
router does not do most of that. What exists is 18 method/path pairs, several of
which are stubs; the JSON samples on that page were invented and are removed.

## Where it runs

| Item | Value | Source |
|---|---|---|
| Cargo feature | `dashboards = ["automation", "drive", "cache", "dep:botdashboards"]`, in the default list | `botserver/Cargo.toml:133,300` |
| Router | `configure_dashboards_routes` | `botserver/crates/botdashboards/src/lib.rs:29-44` |
| Mount | merged into the office sub-router under `#[cfg(feature = "dashboards")]` | `botserver/src/main_module/routes/feature_merge_office/tail.rs:33-37` |
| Server-rendered pages | `GET /suite/dashboards`, `/suite/dashboards/new`, `/suite/dashboards/:id` | `botdashboards/src/ui.rs:409-414` |
| Suite app | `botui/ui/suite/dashboards/dashboards.html` plus nine `modules/*.js` | — |

The `/suite/dashboards*` pages are standalone HTML written by `ui.rs`; they
fetch the JSON routes below. The suite app is the second consumer.

## Authentication and tenant scope

`/api/dashboards/*` is not in the anonymous allowlist
(`botserver/crates/botsecurity-auth/src/auth_api/public_routes.rs:21-203`), so
the global middleware requires a session
(`botsecurity-auth/src/auth_api/middleware.rs:50-151`). The handlers then do
**not** use that identity: every tenant-scoped query calls
`get_default_bot`, wired to `resolve_default_branch`, which returns the branch
of the bot flagged `is_default_for_branch`, or the nil UUID when no bot is
flagged (`resolve_default_bot_id.rs:246-260`,
`feature_routers/resolve_default_branch.rs:3-20`). Consequences:

- Every authenticated caller of a deployment sees the same default branch.
- The single-row routes (`GET/PUT/DELETE /api/dashboards/:id`, the widget
  routes, the source routes) filter by **id only** — no branch — so a UUID from
  another tenant is readable and writable
  (`handlers/crud.rs:147-151,191-194,254-256`, `handlers/widgets.rs:71-75`).
- `owner_id`, `org_id` and `bot_id` are written as the nil UUID on create
  (`handlers/crud.rs:106-121`), so the `owner_id` filter only matches rows the
  seed or a direct SQL write created.

## Route inventory

| Method | Path | Handler | Answer |
|---|---|---|---|
| GET | `/api/dashboards` | `handle_list_dashboards` | bare array of `Dashboard` |
| POST | `/api/dashboards` | `handle_create_dashboard` | the created `Dashboard` |
| GET | `/api/dashboards/templates` | `handle_get_templates` | bare array of `Dashboard` |
| GET | `/api/dashboards/:id` | `handle_get_dashboard` | `Dashboard` or `null` |
| PUT | `/api/dashboards/:id` | `handle_update_dashboard` | the updated `Dashboard` |
| DELETE | `/api/dashboards/:id` | `handle_delete_dashboard` | `{"success": true}` |
| POST | `/api/dashboards/:id/widgets` | `handle_add_widget` | the created `Widget` |
| PUT | `/api/dashboards/:id/widgets/:widget_id` | `handle_update_widget` | the updated `Widget` |
| DELETE | `/api/dashboards/:id/widgets/:widget_id` | `handle_delete_widget` | `{"success": true}` |
| GET | `/api/dashboards/:id/widgets/:widget_id/data` | `handle_get_widget_data` | `{"widget_id", "data": [], "fetched_at"}` |
| GET | `/api/dashboards/sources` | `handle_list_data_sources` | bare array of `DataSource` |
| POST | `/api/dashboards/sources` | `handle_create_data_source` | the created `DataSource` |
| POST | `/api/dashboards/sources/:id/test` | `handle_test_data_source` | `{"success", "message"}` |
| DELETE | `/api/dashboards/sources/:id` | `handle_delete_data_source` | `{"success": true}` |
| GET | `/api/dashboards/data-sources` | `handle_list_data_sources` | alias of `/sources` |
| POST | `/api/dashboards/data-sources` | `handle_create_data_source` | alias of `/sources` |
| POST | `/api/dashboards/data-sources/test` | `handle_test_data_source_no_id` | `{"success", "message"}` |
| POST | `/api/dashboards/query` | `handle_conversational_query` | `ConversationalQueryResponse` |

Sources: `botdashboards/src/lib.rs:29-43`; handlers under
`botdashboards/src/handlers/`.

The generated page lists 36 rows because the route scanner collects every verb
found in the 400 characters after a `.route("…")` literal, so the chained
`get(…).post(…)` on the next line attaches `put`/`delete` to the previous path
(`scripts/gen_api_reference.py:99-118`). `DELETE|PUT /api/dashboards`,
`GET /api/dashboards/:param/widgets` and the extra `/sources/:param` verbs are
artefacts; the table above is what the router mounts.

## Dashboard payloads

A `Dashboard` (`types/dashboard.rs:3-20`) carries `id`, `organization_id`
(populated from `branch_id`), `owner_id`, `name`, `description`, `layout`,
`widgets[]`, `data_sources[]`, `filters[]`, `refresh_interval`, `is_public`,
`is_template`, `tags[]`, `created_at`, `updated_at`. `data_sources` is **always
an empty array**: the conversion never fills it
(`storage.rs:102-127`).

`layout` defaults to `{columns: 12, row_height: 80, gap: 16}` and optionally
carries `responsive_breakpoints {mobile, tablet, desktop}`
(`types/dashboard.rs:21-43`).

### List and search

`GET /api/dashboards` reads `owner_id`, `is_template`, `search`, `limit`
(default 50) and `offset` (default 0), orders by `created_at DESC` and answers
a **bare array** — no `total`, no page envelope (`handlers/crud.rs:22-87`).
`search` is a case-insensitive substring of `name`; `owner_id` must be a UUID.
`tag` is declared in `ListDashboardsQuery` and **ignored**
(`types/comparison_type.rs:237-244`, `handlers/crud.rs:42-53`). Widgets and
filters are loaded per dashboard, so the listing performs three queries per row.

### Create, update, delete

| Route | Body | Behaviour |
|---|---|---|
| `POST /api/dashboards` | `CreateDashboardRequest` | `name` required; `description` accepted and **dropped**; `layout`, `is_public`, `tags` written |
| `PUT /api/dashboards/:id` | `UpdateDashboardRequest` | partial update of `name`, `description`, `layout`, `is_public`, `refresh_interval`, `tags`; `404` when missing |
| `DELETE /api/dashboards/:id` | — | widgets and filters cascade (`6.0.19-01-dashboards/up.sql:19,51`); `404` when missing |

`CreateDashboardRequest` is `{name, description?, layout?, is_public?, tags?}`
and `UpdateDashboardRequest` adds `refresh_interval`
(`types/comparison_type.rs:245-261`). The create handler builds the row with
`description: None`, `owner_id: Uuid::nil()`, `is_template: false` regardless of
the body (`handlers/crud.rs:106-121`).

`GET /api/dashboards/:id` answers `null` with status 200 for an unknown id
instead of `404`: the handler returns `Json<Option<Dashboard>>`
(`handlers/crud.rs:136-177`).

### Templates

`GET /api/dashboards/templates` returns the dashboards with
`is_template = true` in the default branch (`handlers/crud.rs:270-300`). Nothing
in the tree creates such a row: create forces `is_template: false` and the
sample-data seeder inserts `is_template = false`
(`botsampledata/src/seed_all_apps/count.rs:126-141`). A fresh deployment
therefore answers an empty array.

## Widgets

An `AddWidgetRequest` is `{widget_type, title, position, config, data_query?,
style?}` — `position` and `config` are **required**, `position` being
`{x, y, width, height}` (`types/comparison_type.rs:262-278`,
`types/dashboard.rs:54-60`). `UpdateWidgetRequest` makes every field optional
(`types/comparison_type.rs:271-278`).

| `widget_type` | `widget_type` |
|---|---|
| `line_chart` | `table` |
| `bar_chart` | `kpi` |
| `pie_chart` | `gauge` |
| `donut_chart` | `map` |
| `area_chart` | `text` |
| `scatter_plot` | `image` |
| `heatmap` | `iframe` |
| `filter` | `date_range` |

Source: `types/dashboard.rs:61-128`. The config object is a union of
`chart_config`, `table_config`, `kpi_config`, `map_config`, `text_content`,
`image_url` and `iframe_url` (`types/dashboard.rs:129-196`); the old page's
`metric`/`aggregation`/`time_range` keys exist nowhere.

`GET /api/dashboards/:id/widgets/:widget_id/data` is a **stub**: it echoes the
widget id, `data: []` and a fresh timestamp, without reading the widget or the
`data_query` (`handlers/widgets.rs:143-152`). No widget ever receives data from
this API.

## Data sources

A `DataSource` carries `id`, `organization_id`, `name`, `description`,
`source_type`, `connection`, `schema`, `refresh_schedule`, `last_sync`,
`status`, `created_at`, `updated_at` (`types/comparison_type.rs:149-162`).

`DataSourceType` — `postgresql`, `mysql`, `sqlserver`, `oracle`, `mongodb`,
`bigquery`, `snowflake`, `redshift`, `elasticsearch`, `rest_api`,
`graphql_api`, `csv`, `excel`, `google_sheets`, `airtable`,
`internal_tables` (`types/dashboard.rs:163-183,229-276`). An unknown value fails
deserialization with `400`.

`connection` is `DataSourceConnection`: `host`, `port`, `database`,
`username`, `password_vault_key`, `ssl`, `url`, `api_key_vault_key`, `headers`,
`connection_string_vault_key` (`types/comparison_type.rs:184-195`). Secrets are
stored as **Vault key names**, never as the secret itself.

`POST /api/dashboards/sources/:id/test` opens a **TCP connection** to
`host:port` (or the host/port parsed from `url`, default port 80) with a 3-second
timeout and answers `{"success": true, "message": "Connection test successful"}`
or `{"success": false, "message": "Could not connect to …"}`
(`handlers/data_sources.rs:94-177`). It does not authenticate, does not run a
query and reports no latency. An unknown id answers `500`, because the missing
row maps to a database error and is never checked for `None`
(`handlers/data_sources.rs:135-162`).

`POST /api/dashboards/data-sources/test` runs the same probe on a body that is
not persisted (`handlers/data_sources.rs:179-196`). `DELETE` answers
`{"success": true}` even when no row matched (`handlers/data_sources.rs:198-219`).
`POST /sources` stores `status: "active"`, an empty schema and no sync schedule
(`handlers/data_sources.rs:49-92`).

## `POST /api/dashboards/query` is not SQL

The route accepts `{query, data_source_id?, context?}` — a natural-language
question, not a statement (`types/comparison_type.rs:287-291`). The handler:

1. inserts a `conversational_queries` row with the text and the default branch;
2. picks a suggested widget type by keyword matching (`trend`/`over time` →
   line, `compare`/`breakdown` → bar, `distribution`/`share` → pie,
   `total`/`count`/`sum`/`kpi` → KPI, `table`/`list` → table,
   `map`/`location` → map, `gauge`/`progress` → gauge, otherwise bar);
3. answers `{query:{…}, data: [], suggested_visualization,
   explanation}`.

Source: `handlers/data_sources.rs:221-345`. `data_source_id` and `context` are
ignored, `generated_query` stays `null` and no SQL is executed. The old page's
`SELECT … GROUP BY day` request and its `columns`/`rows` answer do not exist.

## Errors

`DashboardsError` maps to `{"error": message}` with `404` (`NotFound`), `401`
(`Unauthorized`), `400` (`Validation`) or `500` (database, connection, query,
internal) (`botdashboards/src/error.rs:1-35`). Database variants carry the
Diesel message verbatim — this family does not call the error sanitizer, unlike
the docs/vision handlers.

## What the suite app expects

The app and the API disagree in several places; these are observable failures,
not documentation gaps:

| App behaviour | Result | Source |
|---|---|---|
| `hx-get="/api/dashboards?owner=me"` and `?shared=true` | `owner_id` is `Option<Uuid>`, so the query fails deserialization (`400`) | `dashboards.html:12,29` |
| `POST /api/dashboards/:id/duplicate` | no such route (`404`) | `modules/04_actions.js:59` |
| `POST /api/dashboards/:id/widgets` without `position` | required field missing (`400`) | `modules/06_widgets.js:46-63` |
| `loadDataSources` reads `data.data_sources` | the route answers a bare array, so the list is always empty | `modules/05_datasources.js:7-14` |
| HTMX forms post form-encoded bodies to `Json` handlers | `415 Unsupported Media Type` | `partials/02_data_source.html:22`, `dashboards.html:303` |
| HTMX `hx-get` of the JSON routes into HTML targets | raw JSON is injected into the page | `dashboards.html:44,60,97` |

## Not present

| Claim from the old page | Reality |
|---|---|
| Pagination envelope with `total`, `page`, `limit` | Bare arrays; `limit`/`offset` only |
| `is_public` visibility with a public read route | `is_public` is stored; no route reads it anonymously |
| Template preview images and categories | `templates` returns dashboards, no preview or category field |
| Widget data computed from a source | `…/data` returns `[]` |
| `POST /query` executing SQL | Natural-language intent + empty data |
| Source latency and `last_sync` | No probe timing; `last_sync` is never written |
| Widget cache bypass (`refresh`) | No cache, no parameter |
| `502` for a failing source | `{"success": false}` with status 200 |

## Defects worth knowing

| Behaviour | Why it matters | Source |
|---|---|---|
| Single-row routes filter by id only | A UUID from another tenant is readable, writable and deletable | `handlers/crud.rs:147-151,191-194,254-256` |
| `description` is dropped on create | The field is accepted and stored as `null` | `handlers/crud.rs:112` |
| `GET /api/dashboards/:id` answers `null`, not `404` | A client cannot distinguish "missing" from "empty" by status | `handlers/crud.rs:139-176` |
| `tag` filter is parsed and ignored | A filtered list silently returns everything | `types/comparison_type.rs:239`, `handlers/crud.rs:50-53` |
| Deleting a source always reports success | A missing row is indistinguishable from a deletion | `handlers/data_sources.rs:209-218` |
| Data-source test answers `500` for an unknown id | A client error is reported as a server error | `handlers/data_sources.rs:145-155` |
| Database errors carry the Diesel message | Internal schema detail reaches the caller | `error.rs:22-30` |

## See also

- [API / dashboards](./generated/api-dashboards.md) — generated route table
- [Analytics API](./generated/api-analytics.md) — the analytics route family
- [Monitoring API](./monitoring-api.md) — system health and metrics
- [Reports API](./generated/api-reports.md) — report generation
