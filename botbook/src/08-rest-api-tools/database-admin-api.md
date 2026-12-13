# Database API 🟡 BETA

> **Schema inspection, table data, SQL console and row CRUD over HTTP.**

Two route families expose the workspace database. They share authentication and
bot context, but serve different callers:

| Prefix | Purpose | Caller | Mounted in |
|---|---|---|---|
| `/api/database/*` | schema, DDL, paged table data, SQL console, CSV export | the Database app (`botui/ui/suite/database/`) | `botdatabase/src/routes.rs:9-20` |
| `/api/db/{table}*` | row CRUD and search for the dynamic tables a generated app renders | HTMX apps produced by `create_site` | `botbasic_data/src/keywords/db_api/configure_db_routes.rs:4-9` |

The full route inventory, including every method the router accepts, is the
generated [API / database](./generated/api-database.md) page. This page documents
the contract: bodies, parameters, response shapes and the limits that are
enforced.

Axum accepts both `:name` and `{name}` for a path parameter; the registered
literals use `:name` in `botdatabase` and `{table}` in `botbasic_data`.

## Authentication and bot context

Every route requires a verified session. `/api/database/**` is listed in the
authenticated route table for GET, POST, PUT and DELETE
(`botsecurity-auth/src/rbac_middleware/routes_user/app_routes.rs:130-133`), and
`/api/db/**` appears in the same table
(`routes_user/rest_routes.rs:83-86`).

There is **no role gate** on either family: the route entries carry an empty
permission string, and the handlers perform no role check. Any authenticated
caller can therefore run DDL and DML against the bot database that `X-Bot-Id`
resolves to. Treat this surface as trusted-user tooling and restrict it at the
deployment boundary if that is too wide for your installation. Earlier revisions
of this page claimed "admin privileges required"; no code enforces it.

Context is resolved per request (`botdatabase/src/handlers/error_response.rs`):

| Input | Effect |
|---|---|
| `X-Bot-Id: <uuid>` | selects that bot's database; the caller's access to the bot is checked (`:32-48`) |
| *(no header)* | falls back to the default bot |
| `X-Db-Env: production`\|`dev` | selects the production database or its `_dev` twin (`:3-16`) |
| `X-Vibe-Project: <uuid>` | selects that Vibe project's own database pair; the project must belong to the caller's branch (`:49-60`) |

Errors are JSON `{ "error": "<message>" }`. A malformed `X-Bot-Id` is a `400`; a
table name that fails identifier sanitising is refused before any SQL runs.

## Schema and data — `/api/database`

### Read the schema

`GET /api/database/schema`

Returns every `public` base table of the bot database:

```json
{
  "tables": [
    {
      "name": "customers",
      "columns": [
        {
          "name": "id",
          "data_type": "uuid",
          "nullable": false,
          "default_value": "gen_random_uuid()",
          "is_pk": true,
          "is_fk": false
        }
      ],
      "column_count": 1,
      "row_count": 142,
      "table_size": "48 kB"
    }
  ]
}
```

`row_count` is PostgreSQL's `reltuples` estimate, not a fresh `COUNT(*)`. The
handler reads no query parameter, so there is no `?table=` filter
(`get_schema.rs:3-20`).

### Read table data

`GET /api/database/table/:name/data`

| Parameter | Type | Meaning |
|---|---|---|
| `page` | integer | 1-based page (default 1) |
| `page_size` | integer | rows per page (default 100, maximum 1000) |
| `limit` | integer | alias for `page_size` when `page_size` is absent |
| `sort` | string | column to order by |
| `sort_order` | string | `asc` (default) or `desc` |
| `filter_col` | string | column to filter on |
| `filter_op` | string | `eq` (default), `neq`, `gt`, `gte`, `lt`, `lte`, `like`, `ilike` |
| `filter_val` | string | value for the filter (LIKE operators append `%`) |

Response (`get_schema.rs:109-272`):

```json
{
  "columns": ["id", "email"],
  "rows": [{ "id": "a1b2c3", "email": "user@example.com" }],
  "total": 142,
  "total_rows": 142,
  "page": 1,
  "page_size": 100,
  "pk_column": "id"
}
```

Cells are read as text and re-typed: `true`/`false` become booleans, numeric
strings become numbers, everything else stays a string.

### Run a query

`POST /api/database/query`

```json
{ "query": "SELECT id, email FROM users WHERE status = 'active' LIMIT 10" }
```

- One statement only; a second statement after `;` is refused.
- A statement starting with `insert`, `update`, `delete`, `drop`, `alter`,
  `create` or `truncate` (including a `WITH` that contains one) is treated as a
  mutation and executed for effect.
- A `SELECT` without its own `LIMIT` is capped at 10 000 rows.
- There is no parameter list: parameters are not supported, so a value is part
  of the statement text.

Response for a read (`QueryResult`):

```json
{
  "columns": ["id", "email"],
  "rows": [{ "id": "a1b2c3", "email": "user@example.com" }],
  "row_count": 1,
  "is_mutation": false,
  "duration_ms": 12
}
```

A mutation returns empty `columns`/`rows` and `row_count` = affected rows with
`is_mutation: true` (`postgres_pool_stash.rs:217-290`).

### Change the schema

| Route | Body | Result |
|---|---|---|
| `POST /api/database/table` | `{ "name": "...", "columns": [ { "name", "type"\|"data_type", "nullable"\|"not_null", "primary_key", "default" } ] }` | `{ "success": true, "message": "..." }` |
| `PUT /api/database/table/:name` | `{ "add_columns": [...], "drop_columns": [...], "rename_to": "..." }` | same envelope |
| `DELETE /api/database/table/:name` | — | drops the table and its data |
| `POST /api/database/table/:name/column` | `{ "name", "type"\|"data_type", "nullable"\|"not_null", "default" }` | same envelope |
| `GET /api/database/table/:name/foreign-keys` | — | `[{ constraint_name, column_name, foreign_table, foreign_column }]` |
| `GET /api/database/table/:name/export` | — | `text/csv` attachment named `{table}.csv` |

Every name is sanitised before it reaches the statement. `DELETE` on a table and
the row mutations are destructive and irreversible; the Database app confirms
before calling them.

### Change rows

| Route | Body |
|---|---|
| `POST /api/database/table/:name/row` | column/value object, or `{ "data": { ... } }` |
| `PUT /api/database/table/:name/row` | `{ "pk_value": "<id>", "data": { ...columns to change } }` |
| `PUT /api/database/table/:name/row/:id` | `{ "column": "<name>", "value": <literal> }` — one cell |
| `DELETE /api/database/table/:name/row/:id` | — |
| `POST /api/database/table/:name/rows/batch-delete` | `{ "ids": ["<id>", "..."] }` |

All five answer `{ "success": true, "message": "..." }`; a missing primary key or
an unknown row is a `400`. An insert with an empty object is refused
(`insert_row.rs:3-63`, `add_column.rs:54-195`).

The Database app's row editor stages a typed diff: each column shows its
previous value and a type-appropriate control (checkbox, number, JSON area,
NULL toggle). Save sends one `PUT /api/database/table/:name/row` with every
changed column, so an invalid number or a rejected write leaves the stored row
untouched; Cancel discards the staged values after confirmation
(`botui/ui/suite/database/modules/05b_row_editor_save.js`).

## Row API for generated apps — `/api/db`

Generated HTMX apps render and edit their own tables through this smaller
surface. It resolves the same bot database and additionally applies the
`table_access` rules: a table must be allowed, and the caller's roles decide
which fields are returned or written (`check_table_access`,
`filter_fields_by_role`).

| Route | Query / body | Response |
|---|---|---|
| `GET /api/db/{table}` | `limit` (default 20, max 100), `offset`, `order_by`, `order_dir` | `{ data: [...], total, limit, offset }` |
| `GET /api/db/{table}/{id}` | — | `{ success, data, message }` |
| `GET /api/db/{table}/count` | — | `{ count }` |
| `POST /api/db/{table}/search` | `{ query, limit? }` | `{ data: [...] }` |
| `POST /api/db/{table}` | flat JSON object of column values; `id` is generated | `201` + `{ success, data, message }` |
| `PUT /api/db/{table}/{id}` | flat JSON object of columns to change | same |
| `DELETE /api/db/{table}/{id}` | — | `{ success, deleted, message }` |

An unauthenticated caller gets a `401` before any table is touched; an unknown
table is a `404`; a caller without table access is a `403`
(`configure_db_routes.rs:4-60`, `delete_record_handler.rs:95-150`).

## Which surface to use

| Need | Surface |
|---|---|
| The Database app's explorer, SQL console, CSV import/export | `/api/database/*` |
| Schema introspection and DDL from automation | `/api/database/*` |
| A generated app listing or editing its records | `/api/db/{table}*` |
| Role-filtered fields for end users | `/api/db/{table}*` |

## Related

- [API / database](./generated/api-database.md) — generated route inventory
- [Database App](../12-ecosystem-reference/dev-tools/database.md) — the suite UI over these routes
- [Data Access](../09-security/permissions-reference.md) — how roles and field access are resolved
- [Storage](../02-architecture-packages/gbdrive.md) — where files live, as opposed to table rows
