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

For current counts, use the [generated inventory](./schema/index.md) and
[relationships report](./relationships.md). The inventory counts Diesel joins.
The report also includes foreign keys declared in SQL.

## Regenerate the reference

After changing a migration and the matching `botschema` declaration, run this
from the repository root.

```bash
cargo run --locked --manifest-path scripts/botcheck/Cargo.toml --no-default-features --features tools,audit --bin content-tools -- gen_schema_reference
```

Append `--check` to compare the committed pages with the source, or
`--report` to inspect the inventory and drift without rewriting pages.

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

Botserver embeds the migrations in `botserver/migrations/`.
At startup, `run_diesel_migrations` in `botserver/src/main_module/migrations.rs`
normalizes legacy version strings in `__diesel_schema_migrations`, removes
already applied versions from the work list and orders the rest by numeric
version components. This puts 6.9 before 6.10. The sort key places the
historical product extension immediately after the product tables it needs.

The runner applies one migration at a time and returns an error on failure.
Check the [migration failure runbook](../10-configuration-deployment/operations/runbook-disk-and-queue.md)
before retrying. Rolling back a binary leaves applied migrations in place.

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
