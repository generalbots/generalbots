# Database 🟡 PREVIEW

<figure class="gb-screen"><div class="gb-screen-scroll"><img src="../../assets/suite/database-screen.svg" alt="Database Interface Screen" width="960" height="600"></div></figure>

> **Browse tables and schema, run read-only or saved queries, and manage rows as an administrator**

The Database app is a developer tool (`category: "dev"`) in the General Bots
Suite. It inspects the selected bot's PostgreSQL database through the API and
keeps saved read-only queries in the platform database.

---

## What the app offers

| Surface | Behaviour |
|---|---|
| **Schema browser** | Lists tables with column and row counts, text filter, refresh and **+ New Table**; the fields view shows each column's type, nullability, primary-key and foreign-key badges |
| **Data grid** | Paginated rows, sorting, per-column filtering, row selection, batch delete and inline cell editing |
| **SQL console** | Runs a single statement through the administrator-gated runner, with **EXPLAIN** for the current query |
| **Saved queries** | Lists read-only queries visible to the signed-in administrator (`own` or `is_shared`) for the current workspace branch and bot; save, run and delete are administrator actions |
| **Recent queries** | Shows the caller's latest executed queries with row count and duration |
| **Export / Import** | Exports the current table as CSV; imports a CSV file row by row through the administrator-gated insert endpoint |
| **Sample data** | **Load sample data** calls `POST /api/database/fixture` and seeds the deterministic sample table and saved queries for the current branch and bot |

---

## Read-only execution and saved queries

`POST /api/database/query` is a single-statement runner with a token
classifier (`botdatabase/src/handlers/sql_policy/`). Reads run inside
`BEGIN TRANSACTION READ ONLY` as the restricted `gb_sql_reader` role, so a
policy miss still cannot commit a write. Plain DML (`INSERT`, `UPDATE`,
`DELETE`) is routed to the administrator-only write path; DDL, DCL, `COPY`,
transaction control, nested DML, `SELECT ... INTO`, `EXPLAIN ANALYZE`,
`SELECT ... FOR UPDATE` and cluster filesystem/credential functions are refused.

Saved queries use the existing `database_saved_queries` table:

| Method | Path | Access |
|---|---|---|
| GET | `/api/database/saved-queries` | Authenticated tenant member; own and shared rows in the current branch and bot |
| POST | `/api/database/saved-queries` | Administrator; accepts only a single read-only statement |
| PUT | `/api/database/saved-queries/{id}` | Administrator; branch- and bot-scoped |
| DELETE | `/api/database/saved-queries/{id}` | Administrator; branch- and bot-scoped |
| GET | `/api/database/query-history` | Administrator; the caller's recent queries |

Every saved-query mutation is filtered by `branch_id` and `bot_id`, and the
stored SQL is validated with the same read-only policy as the runner.

---

## Browsing, importing and editing rows

Schema, table data, foreign keys and CSV export are readable by authenticated
tenant members. Row insertion, row updates, row deletes, batch delete, CSV
import and schema DDL are administrator-only: the handlers enforce the
administrator gate in addition to the RBAC middleware. Inline cell edits use
optimistic concurrency (`expected` values) and refuse composite primary keys
rather than guessing a row.

The CSV import is client-side and validates quoted fields, duplicate/missing
headers, unknown columns and row widths before writing. Each row is inserted
through `POST /api/database/table/{name}/row`; an HTTP rejection marks the row
failed, while an ambiguous transport error is left uncertain and blocks an
automatic retry.

---

## Sample fixture

The deterministic fixture lives in
`botserver/crates/botdatabase/fixtures/database_mvp_4736.json`:

- a `database_sample_items` table with fixed columns and three sample rows;
- two read-only saved queries (`Sample items` and `Low stock sample items`).

Row ids derive from the workspace branch and fixture key, saved-query ids derive
from the branch too, and every insert uses `ON CONFLICT (id) DO NOTHING`. A
rerun returns zero inserted rows, different branches never collide, and real
tenants are only touched when an administrator explicitly loads the fixture.

---

## Limitations

| Claim | Reality |
|---|---|
| Saved queries and query history | Implemented by the routes and UI above; the older reference page still describes them as missing until its shared edit lands |
| CSV import quoting | Quoted commas, embedded newlines and doubled quotes are handled; type conversion is still sent as text and relies on the database cast |
| SQL syntax highlighting / auto-complete | The console textarea is plain; **EXPLAIN** is the helper |

---

## Related

- [Database reference](../../12-ecosystem-reference/dev-tools/database.md) — schema, HTTP surface and SQL policy details
- [Vibe Database](./vibe-db.md) — schema view for a Vibe project's own database
- [Editor](../../12-ecosystem-reference/dev-tools/editor.md) — editing the bot's source files
