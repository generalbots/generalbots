# `botschema` — the single Diesel schema source of truth

`botschema` is the **only** crate in the workspace that may declare Diesel
`table!` / `joinable!` / `allow_tables_to_appear_in_same_query!` macros. Every
other crate re-exports from here instead of declaring its own copy. This closes
the drift tracked in [#1497](https://github.com/generalbots/generalbots/issues/1497)
(`bots` was declared 16×, `user_sessions` 12×, `users` 10×, …).

## Decision (issue #1513)

**Home = the existing `botschema` crate.** Rationale:

- It is already a default workspace member and already holds ~209 tables.
- Its only dependencies are `diesel`, `chrono`, `uuid`, `serde`, `serde_json` —
  it depends on **no** first-party bot crate, so wiring it into any consumer
  can never introduce a dependency cycle.
- A new `botdbschema` crate would duplicate this for no gain.

Consumers enable only the feature(s) for the tables they need (see below), so a
crate that only touches core tables does not pull in the whole schema.

## Layout

Modules are grouped by domain and gated behind cargo features so downstream
crates opt in minimally:

| Module | Feature | Notes |
|---|---|---|
| `core`, `core::part2` | *(always on)* | tenants, organizations, branches, bots, users, sessions, … |
| `drive`, `desktop`, `database_manager`, `email_integration` | *(always on)* | frequently shared |
| `tasks`, `mail`, `people`, `tickets`, `billing`, `attendant`, `calendar`, `goals`, `canvas`, `workspaces`, `compliance`, `meet`, `research`, `learn`, `project`, `dashboards`, `analytics`, `social` | matching feature name | domain tables |

Feature-gated modules re-export their tables at the crate root (via
`pub use self::<module>::*;`) so consumers can `use botschema::<table>;`.

## Consuming the schema

Add the dependency (pick the features you need):

```toml
[dependencies]
botschema = { workspace = true, features = ["people", "billing"] }
```

And import tables directly:

```rust
use botschema::{bots, users, crm_contacts};
// each is a diesel table module: bots::dsl, bots::columns, bots::table, …
```

If you are replacing a local `table!` block, keep the call sites stable by
re-exporting from your old module path:

```rust
// in <crate>/src/schema.rs — replaces the old `table! { bots … }` block
pub use botschema::bots;
```

`<crate>::schema::bots::dsl` then resolves exactly as before.

## How to change the schema

> The legacy Python schema audit/sync helpers (`scripts/schema_*.py`) were
> retired in the Rust-only tooling migration (#4175). Current verification uses
> `diesel print-schema` and the Rust `bottest` data-integrity test.

1. **Write a migration** under `botserver/migrations/`
   (`<version>-name/{up.sql,down.sql}`). Never edit an applied migration, and
   mind the **version order**: `diesel` compares the dash-stripped directory
   names as strings, so a migration runs after everything whose name sorts
   lower. Use the dotted `6.7.1-…` form — a date-prefixed name such as
   `2026-09-11-210100-…` sorts *before* `6.0.0-01-core` and runs against an
   empty database (see the bootstrap defect below).
2. **Apply it** to a dev database:
   `cd botserver && diesel migration run` (uses `botserver/diesel.toml`).
3. **Validate the real shape** against `botschema`: run `diesel print-schema`
   over the migrated DB and compare it with the canonical declaration. The
   `bottest` integration suite (`live_schema_matches_botschema`) checks the
   migrated database against every `table!` under `botschema/` and fails on
   fatal drift.
4. **Repair the canonical declaration** by editing the table in
   `botschema/src/` while preserving positional column order: append columns
   the database has and the declaration lacks, correct types in place, and fix
   the primary key — see "Repairing a canonical declaration" below for the
   rules it follows and why one table (with its readers) is the unit of work.
5. **Commit** the migration *and* the `botschema` change together.
6. Keep the column-order and declaration invariants below; the Rust-only
   compiler checks and `cargo test -p bottest --features integration --test
   integration data_integrity` are the regression gate.

### Fresh-database verification (#1519)

The migrations are not the only writer of the schema (the bootstrap path also
creates tables), so the authority is `diesel print-schema` against a **fresh**
database:

```bash
# throwaway cluster, e.g. port 55432
createdb -p 55432 botserver_fresh
cd botserver
DATABASE_URL=postgres://postgres@localhost:55432/botserver_fresh diesel migration run
DATABASE_URL=postgres://postgres@localhost:55432/botserver_fresh \
  diesel print-schema --schema public > /tmp/print_schema.rs
cd ..
# Run the Rust data-integrity suite (schema, tenant isolation and restore)
DATABASE_URL=postgres://postgres@localhost:55432/botserver_fresh \
  INTEGRITY_STRICT=1 cargo test -p bottest --features integration --test integration data_integrity
```

Acceptance is `mismatched: 0` (canonical) and `ghost: 0`. Tables reported as
having **no declaration** are `raw SQL` tables accessed through
`sql_query`/string SQL, or `dormant` tables with no Rust reference that survive
only for migrations or external tools.

### Repairing a canonical declaration

The database is the authority, but a declaration must never be reordered.
Diesel maps `#[derive(Queryable)]` structs to a declaration **positionally**, so
the committed order is a contract with every struct that reads it: a column the
database has and the declaration lacks is appended at the end (positions `1..n`
do not move, so a struct that reads the first `n` columns keeps reading the
same ones), a wrong type is corrected where it sits, and the primary key is
corrected in place. Type corrections are visible to `cargo check` — a
`Nullable<X>` column cannot be read into an `X` field and vice versa — so the
compiler lists the structs that must follow the repair. Appended columns are
*not* silent either: a `table.load::<T>()` selects the declaration's columns, so
`T` needs the new fields.

Two hard constraints make this a **per-module** job, never a wholesale rewrite:

- **Every appended column breaks the positional readers of that table.** All
  `#[derive(Queryable)]` structs bound to the table must gain the new fields,
  because `table.load::<T>()` selects the declaration's columns. Reconciling
  the whole crate at once grew **96 canonical tables** and pulled in structs
  across ~40 feature crates; repair one module (and its readers) per commit
  with `--table <name>`.
- **Diesel caps a declaration at 32 columns** (`32-column-tables`, which every
  crate here enables). `products` has **71 columns in the database** against 22
  declared, so it cannot be reconciled at all until that cap is raised — and
  `128-column-tables` roughly triples the build time of `diesel` itself, which
  is a cost for the whole workspace. The audit therefore keeps reporting
  `products` as a mismatch, and reconciling it needs an explicit decision on
  that build cost.

### Database verification (#1519)

The audit runs without a container engine — the PostgreSQL binaries extract to
`/tmp` and `initdb` a throwaway cluster as a normal user. `diesel_cli` 2.3 with
the `postgres` feature (`cargo install diesel_cli --no-default-features
--features postgres`) and a `libpq` on the box are the only other requirements:

```bash
# 1. throwaway cluster (PostgreSQL from the zonky embedded-postgres jar)
mkdir -p /tmp/pgdist && cd /tmp/pgdist
curl -sO "https://repo1.maven.org/maven2/io/zonky/test/postgres/embedded-postgres-binaries-linux-amd64/16.2.0/embedded-postgres-binaries-linux-amd64-16.2.0.jar"
unzip -q embedded-postgres-binaries-linux-amd64-16.2.0.jar postgres-linux-x86_64.txz
mkdir -p /tmp/pgsock && tar -xJf postgres-linux-x86_64.txz -C /tmp/pgdist
PATH=/tmp/pgdist/bin:$PATH initdb -D /tmp/pgdata -U postgres --auth=trust
PATH=/tmp/pgdist/bin:$PATH pg_ctl -D /tmp/pgdata -l /tmp/pgdata/server.log \
  -o "-p 54329 -k /tmp/pgsock" -w start
# 2. apply every migration with diesel itself
cd botserver && DATABASE_URL=postgres://postgres@127.0.0.1:54329/gbtest \
  diesel migration run            # 166 migrations, exit 0; a second run is a no-op
# 3. dump the real shape and check it against the committed declarations
DATABASE_URL=postgres://postgres@127.0.0.1:54329/gbtest \
  diesel print-schema --schema public > /tmp/print_schema.rs
cd .. && DATABASE_URL=postgres://postgres@127.0.0.1:54329/gbtest \
  INTEGRITY_STRICT=1 cargo test -p bottest --features integration --test integration data_integrity
```

The snapshot is checked in as `issues/schema/db_audit.md`. **Two independent
fresh databases were built** (the throwaway cluster above and a
`diesel database setup` run) and their `print-schema` output is byte-identical,
which is what makes the physical shape a fact rather than a local accident.
After the canonical repair of this change: of the 471 tables the migrations
build, 297 are declared somewhere in the tree, **110 of those declarations
disagree with the database (16 of them canonical)**, 9 declarations name a
table no migration creates (six in `botmarketing`, two in `botautotask`, one in
`botvideo`) — a table that does not exist is a runtime query failure, not a
cosmetic one; `botautotask` is a default dependency and its safety layer runs
`SELECT … FROM safety_constraints` — and 183 database tables have no
declaration at all (touched through raw SQL only). The 94 non-canonical
declarations still disagreeing are the remaining migration children (#1517);
they resolve into the canonical copy as each feature crate re-exports from
here.

The first run of this workflow exposed a **bootstrap defect**: six migrations
were named `2026-…`, which sorts before `6.0.0-01-core`, so a fresh
`diesel migration run` began with `ALTER TABLE user_email_accounts …` against
an empty database, aborted, and left the remaining 160 migrations unapplied
(the runtime logs the migration error and continues, so only a fresh database
shows it). They are now `6.7.0`–`6.7.5`; the two `ADD CONSTRAINT` statements
that were not `IF NOT EXISTS`-guarded sit in `DO` blocks so a database that
already applied them under the old version re-runs them harmlessly.

### Ghost columns — a declaration the database does not have

48 columns across **16 canonical declarations** name a column no database has.
A ghost column is not cosmetic: every `SELECT` that mentions it fails at
runtime with `column … does not exist`, including the implicit `SELECT *` that
`table.load::<T>()` issues. Three mechanisms put them there, all checked
against `botserver/migrations/`:

- **A silently no-op `CREATE TABLE IF NOT EXISTS` restatement** (21 of the 48).
  `6.5.15.1-consolidated` restates tables that an earlier migration already
  created; because the guard makes the statement a no-op, the columns it adds
  never exist — `users.is_admin` (restated at
  `6.5.15.1-consolidated/up.sql:2909`, while `6.0.0-01-core` already created
  `users` without it), `workflow_events.execution_id/event_type/payload`,
  `projects.*`, `basic_tools.file_hash`,
  `bot_configuration.is_encrypted/config_type`. The same mechanism explains most
  of the non-canonical mismatches: the later shape is what the declaration was
  written against, the earlier shape is what runs.
- **A column no migration ever creates** — `crm_leads`
  `first_name/last_name/email/phone/company/status/score/notes/assigned_to`
  (`6.0.7-01-people/up.sql:82` creates `crm_leads` with the deal shape:
  `title`, `value`, `stage`, `probability`, …), `email_templates
  .subject/body/variables`, `global_email_signatures.content/is_default`,
  `billing_grace_periods.subscription_id/starts_at/ends_at/reason`,
  `billing_usage_alerts.recipients/is_active`, `distribution_lists
  .members/is_active`, `kb_collections.description`,
  `kb_group_associations.collection_id/created_at`,
  `inventory_movements.reference/updated_at`.
- **A column dropped by a later migration** —
  `marketing_campaigns.channel/scheduled_at` (`6.2.4-01-campaigns` creates
  them, `6.5.46-marketing-campaigns-branch-schema` removes them) and
  `distribution_lists.stalwart_principal_id`.

The 16 declarations, which `schema_sync_canonical.py` reports and skips:
`basic_tools` (file_hash), `billing_grace_periods`
(subscription_id, starts_at, ends_at, reason), `billing_usage_alerts`
(recipients, is_active), `bot_configuration` (is_encrypted, config_type),
`compliance_checks` (framework, control_id, control_name, score, evidence,
notes), `crm_leads` (first_name, last_name, email, phone, company, status,
score, notes, assigned_to), `distribution_lists` (members, is_active,
stalwart_principal_id), `email_templates` (subject, body, variables),
`global_email_signatures` (content, is_default), `inventory_movements`
(reference, updated_at), `kb_collections` (description),
`kb_group_associations` (collection_id, created_at), `marketing_campaigns`
(channel, scheduled_at), `projects` (organization_id, start_date, end_date,
owner_id, settings), `users` (is_admin), `workflow_events` (execution_id,
event_type, payload).

Each one needs a product decision, not a rewrite — **add the column**
(`ALTER TABLE … ADD COLUMN IF NOT EXISTS …`, plus a backfill) when the code that
reads it is the intended behaviour, or **delete the column and its readers**
when it is not. `projects` is the boundary case: `6.5.49-vibe-projects` and
`6.5.67-project-persistence` are named as if they own that table, so its
`organization_id/start_date/end_date/owner_id/settings` may belong to a
migration that was never written.

## DB-truth repairs applied to canonical declarations

Each shape below is derived from the migrations that actually execute (the
`CREATE TABLE` that runs first wins; `6.5.15.1-consolidated` restates most core
tables with `IF NOT EXISTS` and therefore never applies) plus every later
`ALTER TABLE`:

| table | correction | evidence |
|---|---|---|
| `bots` | `is_public` / `is_default_for_branch` are `Bool` (NOT NULL) | `6.5.15.1-consolidated/up.sql:576` declares both NOT NULL, but the incremental path (`6.3.2-01-add-bots-public`, `6.5.15-org-branches`) added them nullable. Migration `6.7.6-bots-flags-not-null` backfills and enforces NOT NULL |
| `user_sessions` | 18 columns, `user_id Varchar`, `bot_id Uuid`, `title Varchar`, `current_tool Nullable<Varchar>`, plus `answer_mode` / `message_count` / `total_tokens` / `last_activity` | `6.0.0-01-core/up.sql:137` creates the table with the legacy 12-column shape; `6.0.0:490`, `6.1.5-01-mail:266`, `6.5.23-branch-scope-cleanup:732` and `6.5.30-user-sessions-schema-fix` append `tenant_id`, `active_email_account_id`, `branch_id` (NOT NULL after a nil-UUID backfill), `session_id`, `data`, `expires_at`. The 8-column shape in `6.5.15.1-consolidated:2892` never runs |
| `services` | `org_id`, `bot_id`, `tax_rate` added; `currency` / `attributes` / `is_active` stay non-nullable | `6.0.10-01-products/up.sql:27` creates it, `6.5.23:1324` adds `branch_id` NOT NULL, `6.5.40-services-tax` adds `tax_rate` |
| `product_categories` | `org_id` / `bot_id` are `Nullable<Uuid>`; `display_order` and `updated_at` added | `6.0.10-01-products/up.sql:45`, then `6.5.15.1:83-93` and `6.5.98-product-categories-display-order` add `display_order`/`updated_at` and drop NOT NULL on `org_id`/`bot_id` (the botproducts seed omits them) |
| `products` | 22 declared columns (`6.0.10-01-products`' 23 minus `org_id`/`bot_id`, plus `branch_id`, `category_id`, `is_public`); 21 of the 45 `6.0.2-01-core` additions dropped | `6.0.10-01-products/up.sql:1` creates the modelled shape; `6.5.23:1314`, `6.5.15.1:99` and `6.5.22-products-is-public` add the three extras. `6.7.7-products-drop-unused-columns` removes the `6.0.2` fiscal/shipping/SEO columns that no Rust module, no bot template and no later migration names. The other 24 `6.0.2` columns stay because bot templates write them into `products` directly (`store-server.gbdialog/get-ncm.bas` writes `tax_code`/`tax_class`, `scan-barcode.bas` writes `global_trade_number`/`net_weight`/`brand`) |

Ghost columns removed with the swap: the 14 `bots` copies carried `bot_id`,
`avatar_url`, `settings` and `metadata`, none of which any migration creates.
They are the `6.5.15.1` restatement mechanism in reverse — the declaration was
written against the shape of a table that was never built, so every query
naming them would have failed with `column bots.avatar_url does not exist`.
`services` had the same problem in `botbilling`/`botproducts` (`sku`, `price`,
`is_recurring`, `billing_cycle`); both copies are gone now, and the
`Service` / `ProductCategory` structs in `botproducts/src/lib.rs` were
re-ordered to the canonical column order at the same time (`Queryable` binds
positionally, so a correct column *set* with the wrong order still mis-maps).
`services.org_id` / `bot_id` are NOT NULL, so `create_service` resolves them
from the branch (`org_for_branch` / `bot_for_branch`, mirroring
`botpeople`), while `product_categories` keeps both NULL on insert — that is
exactly what `6.5.15.1`/`6.5.98` dropped NOT NULL for.

### Removing columns: the migration is the source, the declaration follows

When the database carries columns nothing reads, the fix is a `DROP COLUMN IF
EXISTS` migration — not a declaration that models them. `products` is the worked
example (`6.7.7-products-drop-unused-columns`): the candidate set is "every column
the migrations create minus every column the canonical declaration models", then
filtered by a whole-tree search for the column name (`botserver`, `botui`,
`bottemplates` — including the generated `botserver/work/templates`, which holds
the bot `.bas` sources — excluding `botserver/migrations` and `botschema/src`).
Only columns with zero hits are dropped; `tax_code`, `tax_class`,
`global_trade_number`, `net_weight` and `brand` survived that filter precisely
because a bot template writes them, which no Rust-only audit would have caught.
A `down.sql` must restore the original `6.0.2-01-core` definitions (values are
lost either way).

The `products` columns that remain undeclared (`org_id`, `bot_id`, `tax_code`,
`tax_class`, `global_trade_number`, `net_weight`, `brand`, `slug`, …) are live
through bot scripts and `botbrazil`, so declaring them is the next step, and it
has to clear the Diesel 32-column tuple limit first (subset selects /
`QueryableByName` instead of a whole-row `Queryable`).

## CI guard

The Rust data-integrity suite (`bottest/tests/integration/data_integrity`) is
the executable schema guard: `live_schema_matches_botschema` fails on fatal
drift between the migrated database and `botschema`, and
`cargo test` compile-checks every positional reader after a declaration
change. Historical non-canonical counts were tracked in the migration children
(#1517); the remaining work is to remove stray local `table!` declarations and
re-export from `botschema`.

## Drift inventory

The historical `issues/schema/schema_drift.md` inventory was generated by a
retired Python helper and is not maintained by current tooling. Use the live
comparison in `live_schema_matches_botschema` and `diesel print-schema` as the
source of truth; confirm any suspected stale column against a fresh migrated
database before removing a declaration.

## Column order is part of the contract

The drift inventory classifies by column *sets* and types, but `diesel`
maps `#[derive(Queryable)]` structs to the table **positionally**: field *n* of
the struct reads column *n* of the declaration. Consequences for replacing a
local `table!` with `pub use botschema::<table>;`:

- **Identical** declarations swap mechanically (column order is equal by
  definition).
- **Additive** declarations swap when the local order is the canonical order
  *plus extras appended at the end* — then the extras can be appended to the
  canonical declaration and every existing `Queryable` struct keeps mapping
  correctly (e.g. `user_email_accounts`).
- If the two orders differ anywhere else the declaration cannot simply be
  dropped. The order to keep is then derived, not guessed:

  1. **Check who reads the canonical declaration.** If nothing outside this
     crate imports `botschema::<table>` (verify with
     `grep -rn 'botschema::<table>' --include=*.rs`), the canonical column
     order is free — no `Queryable` struct depends on it.
  2. **Adopt the consuming declaration's order verbatim**, including every
     column the canonical copy was missing. The consuming structs were written
     against it, so after the swap they map to the same columns as before: a
     positional no-op. This also repairs the canonical copy, which for those
     tables was missing real migration-backed columns (`support_tickets`
     lacked `record_type` from `6.5.33-tickets-itsm-unification`, the
     `okr_*` tables lacked `org_id`, the `compliance_*` tables lacked
     `org_id`/`bot_id`).
  3. **Then** replace the local declaration with `pub use botschema::<table>;`.

  Extra columns therefore land wherever the consumer has them (not necessarily
  at the end) — the invariant that matters is *the canonical order equals the
  consuming order*, not prefix compatibility. All 18 additive declarations
  were adopted this way in [#1516](https://github.com/generalbots/generalbots/issues/1516)
  (`user_email_accounts` first, then the remaining 17); the inventory now
  reports **additive 0 / identical 0**, leaving 65 conflicting tables, whose
  orders disagree in ways a swap cannot repair.
  If a second consumer of such a table ever appears, it must adopt the same
  order (or select columns explicitly).

**Verification for adopted tables:** `Queryable` order is invisible to
`cargo check`, so a positional mismatch compiles and mis-maps at runtime. After
changing a canonical order, compare every consuming struct's field order with
the declaration it now compiles against (crate-local `table!` if it still
has one, otherwise the canonical one). For the #1516 batch that check covered
161 positionally-mapped structs with **0 order mismatches**; structs whose
field count differs from the column count are the `Insertable`/`New*` ones,
which map by name.

### `allow_tables_to_appear_in_same_query!` after a swap

The macro expands to `impl TableNotEqual<A::table> for B::table {}`, so it can
only name tables declared in the invoking crate. When a table moves to
`botschema`, drop it from the consuming crate's list. If both tables of a pair
are canonical, the impl belongs in the `botschema` module that declares them —
note that `botschema` does not re-export the `dashboards`, `analytics` and
`social` modules at the crate root (their own `dashboards`/`analytics`/`social`
tables would collide with the module name), so reach those tables through the
module path: `botschema::dashboards::conversational_queries`.
