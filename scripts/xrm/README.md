# XRM entity import

Offline, deterministic importer for the legacy XRM entity model. It reads
legacy rows from a JSONL/CSV fixture or a source PostgreSQL, splits hybrid
organisation/person rows into an account and a contact, maps leads to leads,
and writes the result to a GB XRM SQLite target.

## Files

| Path | Purpose |
|------|---------|
| `scripts/xrm/import_entities.py` | Importer CLI and SQLite target writer |
| `scripts/xrm/categories.py` | Canonical taxonomy and legacy `kind`/`contact_type` mapping |
| `scripts/xrm/fixtures/sample_contacts.jsonl` | Synthetic fixture (example.com only) |
| `scripts/tests/test_xrm_import_entities.py` | Offline unit tests |

## Usage

Dry run (the default — writes nothing):

```bash
python3 scripts/xrm/import_entities.py \
  --source scripts/xrm/fixtures/sample_contacts.jsonl
```

Apply to the target database:

```bash
python3 scripts/xrm/import_entities.py \
  --source scripts/xrm/fixtures/sample_contacts.jsonl \
  --target /tmp/xrm_target.db \
  --apply
```

Machine-readable report:

```bash
python3 scripts/xrm/import_entities.py \
  --source scripts/xrm/fixtures/sample_contacts.jsonl --json
```

A CSV fixture with the same column names works with `--source file.csv`.

### Source PostgreSQL

Set the DSN in the environment (never hardcode credentials) and omit
`--source`:

```bash
export XRM_SOURCE_DSN='postgresql://USER@HOST/LEGACY_DB'
export XRM_SOURCE_TABLE='contacts'
python3 scripts/xrm/import_entities.py --target /tmp/xrm_target.db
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
to `_`) and matched through aliases in `scripts/xrm/categories.py`, for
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

## Tests

```bash
python3 -m unittest scripts.tests.test_xrm_import_entities -v
```

The suite is offline and covers category mapping, org/person splitting,
`legacy_id` dedupe, name+category fallback, a second run with zero
duplicates, dry runs writing nothing, and e-mail as a non-key alias.

## No secrets or production data

The fixture is synthetic: names are `User One`/`Example Fund One` and every
domain is under `example.com`. Do not commit real DSNs, credentials, user
names or production exports. Keep local DSNs in the environment or a
`.pgpass` file outside the repository.
