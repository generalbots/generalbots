# XRM entity import

Offline, deterministic importer for the legacy XRM entity model. It reads
legacy rows from a JSONL/CSV fixture or a source PostgreSQL, splits hybrid
organisation/person rows into an account and a contact, maps leads to leads,
and writes the result to a GB XRM SQLite target.

## Files

| Path | Purpose |
|------|---------|
| `scripts/botcheck/src/bin/xrm-tools.rs` | Importer and integrity CLI entry point |
| `scripts/botcheck/src/bin/xrm_tools/import_entities.rs` | Entity importer and SQLite target writer |
| `scripts/botcheck/src/bin/xrm_tools/import_forms.rs` | Legacy form runs/prompts importer (dry run by default) |
| `scripts/botcheck/src/bin/xrm_tools/categories.rs` | Canonical taxonomy and legacy `kind`/`contact_type` mapping |
| `scripts/botcheck/src/bin/xrm_tools/integrity.rs` | Pure portfolio rules (category, name, flags, tags) |
| `scripts/botcheck/src/bin/xrm_tools/pipeline_catalogue.rs` | Default phase catalogue mirrored from the Rust seeds |
| `scripts/botcheck/src/bin/xrm_tools/pipeline_integrity.rs` | Pure pipeline stage/deal rules and default phases |
| `scripts/botcheck/src/bin/xrm_tools/validate_integrity.rs` | Integrity validator and repair CLI |
| `scripts/botcheck/src/bin/xrm-tests.rs` | Offline importer and integrity tests |
| `scripts/xrm/fixtures/sample_contacts.jsonl` | Synthetic fixture (example.com only) |
| `scripts/xrm/fixtures/sample_forms.jsonl` | Synthetic form-run/prompt fixture (example.com only) |

## Usage

Run from the repository root:

```bash
XRM="cargo run --locked --quiet --manifest-path scripts/botcheck/Cargo.toml --no-default-features --features tools --bin xrm-tools --"
```

The examples below reuse `XRM` from that block.

Dry run (the default — writes nothing):

```bash
$XRM import-entities \
  --source scripts/xrm/fixtures/sample_contacts.jsonl
```

Apply to the target database:

```bash
$XRM import-entities \
  --source scripts/xrm/fixtures/sample_contacts.jsonl \
  --target /tmp/xrm_target.db \
  --apply
```

Machine-readable report:

```bash
$XRM import-entities \
  --source scripts/xrm/fixtures/sample_contacts.jsonl --json
```

A CSV fixture with the same column names works with `--source file.csv`.

### Source PostgreSQL

Set the DSN in the environment (never hardcode credentials) and omit
`--source`:

```bash
export XRM_SOURCE_DSN='postgresql://USER@HOST/LEGACY_DB'
export XRM_SOURCE_TABLE='contacts'
$XRM import-entities --target /tmp/xrm_target.db
```

`XRM_SOURCE_DSN` is passed to the local `psql` client through the
`PGDATABASE` environment variable; the `psql` client must be installed.
Prefer a `.pgpass`/`PGSERVICE` entry or `PGPASSWORD` over an inline password.
The DSN is never written to the report, logs or the process argument list; a
failed `psql` call reports only its exit status and last error line.

### Environment variables

| Variable | Default | Meaning |
|----------|---------|---------|
| `XRM_SOURCE_DSN` | — | Source PostgreSQL DSN (fixture `--source` wins) |
| `XRM_SOURCE_TABLE` | `contacts` | Source table name (identifier characters only) |
| `XRM_TARGET_DB` | `xrm_target.db` | Target SQLite file (overridden by `--target`) |

CLI options: `--source`, `--source-dsn`, `--source-table`, `--target`,
`--dry-run` (default), `--apply`, `--json`.

## Dry run

Without `--apply`, the importer opens an existing target read-only if it
exists, builds the same in-memory match plan, and prints the counts it
*would* produce. It never creates the target file and never writes rows. Use
it to review inserts/updates/skips/duplicates before applying.

## Report

The report (human readable or `--json`) contains:

```json
{
  "dry_run": true,
  "source": {"type": "jsonl", "path": "...", "rows": 105},
  "counts": {
    "accounts": {"insert": 80, "update": 0, "skip": 0, "duplicate": 0},
    "contacts": {"insert": 40, "update": 0, "skip": 0, "duplicate": 0},
    "leads":    {"insert": 25, "update": 0, "skip": 0, "duplicate": 0}
  },
  "totals": {"insert": 145, "update": 0, "skip": 0, "duplicate": 0},
  "entities": {"accounts": 80, "contacts": 40, "leads": 25},
  "warnings": []
}
```

`duplicate` means a name+category match found a row that already has a
different `legacy_id`; the row is skipped rather than merged. Warnings also
record `email_alias_collision` when one address is attached to more than one
entity.

## Identity and idempotency

- `legacy_id` is the primary natural key, scoped per target table. An account
  and its person contact may share the same source UUID because they live in
  different tables.
- The fallback key is normalised `name + category` (case, accents,
  punctuation and repeated whitespace removed). If it matches a row with no
  `legacy_id`, the importer adopts the incoming `legacy_id` and updates the
  row. If the matched row already has a different `legacy_id`, the row is
  reported as `duplicate` and skipped.
- Rerunning the same source creates zero inserts and zero duplicates; every
  row is reported as `skip`.
- E-mail is an **alias attribute only**. It is stored only as a column on the
  account/contact/lead. There is no e-mail table, entity or identity key; the
  address is never part of a key, never used to merge rows, and never used to
  skip an entity.

## Category mapping

Canonical categories:

```
investor_fund, investor_angel, accelerator, partner, customer,
media, program, platform, lead, vendor, other
```

Legacy values are normalised (lowercase, accents removed, separators folded
to `_`) and matched through aliases in `xrm_tools/categories.rs`, for
example:

| Legacy `kind` | Legacy `contact_type` | Canonical |
|---------------|-----------------------|-----------|
| `investor` | `fund`, `vc`, `venture capital` | `investor_fund` |
| `investor` | `angel`, `business angel` | `investor_angel` |
| `investor` | `angel` | `investor_angel` |
| `accelerator` / `incubator` | — | `accelerator` |
| `partner` / `reseller` | — | `partner` |
| `customer` / `client` | — | `customer` |
| `media` / `press` | — | `media` |
| `program` / `cohort` | — | `program` |
| `platform` / `marketplace` | — | `platform` |
| `lead` / `prospect` | — | `lead` |
| `vendor` / `supplier` | — | `vendor` |
| anything else | anything else | `other` |

`kind == lead` always wins, because leads are a separate entity. A generic
`kind == investor` is refined by a fund/angel `contact_type`.

## Mapping a source row

- **Account** — created for every non-lead row using `org_name`, then `name`,
  then the person name. Preserves the raw `kind`/`contact_type`, `source`,
  `status`, `tags`, `owner`, `domain`, `website`, `phone` and
  `do_not_contact`.
- **Contact** — created in addition when a person name exists
  (`person_name` or `first_name`+`last_name`). Linked to the account, keeps
  role, person e-mail, phone, domain and the same provenance fields.
- **Lead** — created instead of an account when the mapped category is
  `lead`; uses `title`, then person/name/org name. Also keeps the raw
  `kind`/`contact_type`, `source`, `status`, `tags`, `owner`, `domain` and
  `do_not_contact`.

## Form runs and prompts (autopilot state)

`xrm-tools import-forms` imports the legacy autopilot state that the
runtime stores in `xrm_form_fill_runs` and `xrm_prompts`. It is dry-run by
default and never sends or submits anything:

```bash
$XRM import-forms --source scripts/xrm/fixtures/sample_forms.jsonl
$XRM import-forms --source scripts/xrm/fixtures/sample_forms.jsonl \
  --target /tmp/xrm_forms_target.db --apply
```

Records use `kind: form_run` or `kind: prompt`. A run is keyed by `legacy_id`
and must have a `url`; a prompt is keyed by `(slug, version)`. Missing facts,
the field map, evidence, the Browser session and the screenshot URL are kept as
JSON. A historical `submitted` run is never reopened by a later draft status.
Prompts are versioned; the runtime loads the active version by slug.

## Integrity validation and repair (portfolios and pipelines)

`xrm-tools validate-integrity` validates the migrated target and repairs a
deterministic subset of defects. It is dry-run by default: an existing target is
opened read-only and nothing is created or written. `--apply` persists the plan;
running it again reports zero repairs, because every repair is derived from the
stored rows.

```bash
# Dry run: report violations and the repair plan
$XRM validate-integrity --target /tmp/xrm_target.db

# Apply, then verify idempotency
$XRM validate-integrity --target /tmp/xrm_target.db --apply
$XRM validate-integrity --target /tmp/xrm_target.db
```

The portfolio checks read `accounts`, `contacts` and `leads` (the tables the
importer writes):

| Check | Repair |
|-------|--------|
| `category` is the canonical slug implied by `legacy_kind`/`legacy_contact_type` | rewrite `category` |
| a lead lives only in `leads`, and a portfolio row is never a lead | rewrite `category` (`other` when the legacy row really was a lead) |
| `normalized_name` equals the normalised display name | rewrite it |
| `do_not_contact` is a 0/1 flag | normalise it |
| `tags` is a JSON array | normalise it |
| a contact points at an existing account | reported as **unrepairable** (never clears a real link) |

Pipeline checks run only when `pipelines`, `pipeline_stages` and/or `deals`
exist (`xrm_`-prefixed names are also accepted). The phase catalogue mirrors
`botxrm/src/pipeline_defaults.rs` and the six legacy stages mirror
`botxrm/src/stages.rs`:

| Check | Repair |
|-------|--------|
| stage order is unique/contiguous | renumber 1..N by the stored order |
| stage `key` is unique and non-empty; `label` is set | derive from the name, suffix duplicates |
| `probability` is 0..100 and terminal semantics agree | clamp; won = 100, lost = 0; only one won and one lost stage |
| a pipeline has no stages | seed the category's default phases |
| a pipeline has no won/lost stage | insert the category's terminal phase (deterministic id) |
| a deal disagrees with its stage | sync `stage_id`, `stage`, `probability`, `won` |
| a deal references an unknown stage | fall back to the pipeline's first stage |
| duplicate default pipelines / unknown category | reported as **unrepairable** |

Exit status: `0` when nothing is unrepairable, `1` when a manual issue remains,
`2` on an unreadable target.

## Tests

```bash
cargo run --locked --quiet --manifest-path scripts/botcheck/Cargo.toml \
  --no-default-features --features tools --bin xrm-tests -- self-test
```

The suite is offline and covers category mapping, org/person splitting,
`legacy_id` dedupe, name+category fallback, a second run with zero
duplicates, dry runs writing nothing, and e-mail as a non-key alias.

## No secrets or production data

The fixture is synthetic: names are `User One`/`Example Fund One` and every
domain is under `example.com`. Do not commit real DSNs, credentials, user
names or production exports. Keep local DSNs in the environment or a
`.pgpass` file outside the repository.
