# Database Schema Overview 🟡 BETA

General Bots stores every product table in PostgreSQL and reaches it through
Diesel. `botschema/src/**` declares the tables (`table!`, `joinable!`) and
`botserver/migrations/*/up.sql` is the DDL history. Neither list is maintained by
hand in this page: the generated reference is the catalogue.

## The generated reference

| Need | Page |
|---|---|
| Every table, grouped by domain, with columns, SQL types, nullability, defaults, primary key, foreign keys, indexes and migration tag | [Generated database reference](./schema/index.md) |
| Flat list of all tables | [Tables](./tables.md) |
| Every `joinable!` and SQL `REFERENCES` edge | [Relationships](./relationships.md) |
| Mermaid graph per domain | [Relationship pages](./relationships.md) |

At the time of writing the generator reports **312 tables**, **3,681 columns**,
**35 domains**, **197 `joinable!` edges** and **19
`allow_tables_to_appear_in_same_query!` groups**. The relationship page counts
**532 edges** because it adds the explicit SQL `REFERENCES` that `joinable!` does
not model: 274 tables have at least one edge, 38 have none.

Regenerate after any schema change:

```bash
python3 scripts/gen_schema_reference.py          # rewrite the pages
python3 scripts/gen_schema_reference.py --check  # fail when committed pages are stale
python3 scripts/gen_schema_reference.py --report # inventory, drift and per-domain counts
```

The generator reports drift but never fixes it. A table present in a migration
and absent from `botschema` (or the reverse) is a code defect, because
`botschema` is the single owner of every `table!`. The per-table `Drift:` line
names a column missing on one side; treat it as work, not as documentation.

## Design principles that hold

- **One module per domain.** A table lives in exactly one `botschema` module
  (`goals`, `people`, `core`, …) and that module is also the feature gate
  recorded on every table.
- **Primary keys are declared, not inferred.** The generator reads the `table!`
  definition and the migration; do not assume a column named `id` is the key.
- **Foreign keys come from `joinable!` or an explicit SQL `REFERENCES`.** A
  `_id` suffix alone proves nothing and the generator never invents an edge.
- **Timestamps are timezone-aware.** `timestamptz` is the norm for created/updated
  and event columns; the table section prints the exact SQL type per column.
- **Flexible payloads use `jsonb`.** Configuration and metadata that do not fit
  a fixed column are stored as JSON and read by the owning crate.

## Migrations

Diesel embeds the migration directory into botserver
(`botserver/src/main_module/migrations.rs`). On boot, `run_pending_migrations`
applies what is missing and records each version in
`__diesel_schema_migrations`. One compatibility step runs first: legacy version
strings stored with dashes are normalized, otherwise Diesel 2 would treat every
old migration as pending and fail on an object that already exists.

A migration is forward-only in practice. Rolling the binary back does not roll
the schema back, so a release that ships a migration must be treated as a
restore point, not a reversible swap. The Ops edition's rollback runbook owns
the procedure.

## Connections

Connection capacity is a deployment-wide budget, not a per-request pool size.
`botcore::db_budget` reserves capacity before a pool opens, returns it when the
last handle drops, and bounds pool cardinality with an LRU that only evicts
pools with no checked-out connection. The policy and its `GB_DB_*` variables
live in `ConnectionPolicy`; an exhausted budget is a typed
`db_connection_budget_exhausted` refusal, never a silent extra connection.

The budget decides whether a pool may exist, never which rows a tenant can see.
Tenant isolation is enforced by the query path and the session's verified
claims, not by the pool.

## Security posture

- The installer initialises PostgreSQL with SCRAM-SHA-256 for local and host
  authentication and writes `hostssl` rules; the generated `postgresql.conf`
  enables TLS with the internal CA's certificate.
- Queries go through Diesel's parameter binding, so values are not concatenated
  into SQL.
- Application access is filtered by the authenticated user, bot and tenant
  context. There is no database row-level-security policy to rely on in
  addition to that filter.
- Do not repair production data with ad-hoc SQL: write a migration so the
  change is reviewable and applies to every environment.

## Backup and restore

Database backup is a `pg_dump`/restore runbook, not a feature of the schema.
The operational procedure, retention and the restore drill live in the Ops
edition's backup and restore chapter; the legacy copy is
[Backup and recovery](./backup-recovery.md).

## See also

- [Tables](./tables.md) — flat table index with the owning domain
- [Relationships](./relationships.md) — the edge catalogue and per-domain graphs
- [Generated database reference](./schema/index.md) — the full column reference
