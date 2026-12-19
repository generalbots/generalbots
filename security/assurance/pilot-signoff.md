# Pilot security sign-off records (#3773 / #4170)

This directory holds the versioned record format and synthetic fixtures for
the pilot security sign-off. Real decisions, approver details, raw findings,
traces and candidate evidence stay in restricted storage under #3773 and
`SECURITY.md`; only the sanitized public projection and synthetic fixture
summaries may be published.

## Supported versions and transition window

| Record | Schema | Status | Authority |
| --- | --- | --- | --- |
| Private versioned record | `generalbots.pilot.signoff/1.0` | Supported | Canonical input |
| Public sanitized record | `generalbots.pilot.signoff.public/1.0` | Supported | Only publishable output |
| Migration report | `generalbots.pilot.signoff.migration/1.0` | Supported | Restricted storage only |
| Earlier unversioned #3773 record (`controls`) | none | Compatibility import through **2027-06-30** | Restricted input only |

The earlier unversioned format is not a second opinion-voting format. During
the transition window its only supported entry points are the controlled
importer and the compatibility command, both of which use the canonical
evaluator, clock semantics and vocabulary. After 2027-06-30, migrate remaining
records before evaluation; canonical validation already rejects unversioned
records.

## One vocabulary

* Computed decision states: `go`, `no_go`, `expired`.
* Lane review results in the private record: `pass`, `fail`, `missing`.
* Public lane statuses: `pass`, `fail`, `missing`, `blocked` (`blocked` is a
  derived public state for mismatched, stale, unapproved or structurally
  invalid lanes).
* Legacy `eligible` and `blocked` decision terms are rejected in canonical
  records; `eligible` is not an alias for `go` and `blocked` is not an alias
  for `no_go`.
* `expired` means the candidate decision date passed on or before the review
  clock date. `no_go` means the review failed, evidence is missing, a revision
  or approver is missing/mismatched, or a residual risk blocks approval.
  Missing evidence is never converted into `pass`.

## Canonical fields and normalized aliases

Only names and identifiers with the same meaning are normalized:

| Canonical | Accepted compatibility alias |
| --- | --- |
| top-level `lanes` | legacy top-level `controls` |
| lane `status` | `result` |
| lane/candidate/risk `expires` | `expires_at`, `expiresAt`, `expiry` |
| lane `identity_boundaries` | `identity_organization` |
| `build_id`, `build_digest`, `config_revision`, `feature_inventory`, `review_owner`, `reviewed_at` | documented camelCase spellings; digest also accepts `artifact_digest`/`digest` |
| lane `private_evidence_ref`, `approved_by`, `lane` | camelCase spellings and `evidence_ref`, `reviewer`, `lane_id` |
| legacy candidate scalar `cohort` | mapped to `cohort.id` only; `max_accounts` is not invented |

Validation rejects unknown schemas, stale/unsupported schema versions, mixed
legacy and versioned fields, conflicting aliases, unknown or duplicate lanes,
mismatched build digests/config revisions, missing reviewers, and invalid
status values with field-level reasons. Aliases never invent approval,
expiry, edition, cohort, configuration or measurement evidence.

## Controlled migration

Preserve the original record unchanged (for example in restricted storage)
and write the migrated restricted record plus its actionable migration report
to restricted paths:

```sh
cargo run --locked --quiet --manifest-path scripts/botcheck/Cargo.toml \
  --no-default-features --features tools --bin pilot-tools -- \
  pilot_signoff_evidence \
  --migrate-legacy <restricted>/legacy-signoff.json \
  --private-out <restricted>/migrated-signoff.json \
  --migration-report <restricted>/migration-report.json \
  --today YYYY-MM-DD
```

The earlier command remains available as an explicit compatibility entry
point and performs the same import and canonical evaluation:

```sh
cargo run --locked --quiet --manifest-path scripts/botcheck/Cargo.toml \
  --no-default-features --features tools --bin pilot-tools -- \
  pilot_security_signoff <restricted>/legacy-signoff.json \
  --today YYYY-MM-DD --migration-report <restricted>/migration-report.json
```

To identify the schema of an existing record, inspect its top-level `schema`.
A versioned record has `generalbots.pilot.signoff/1.0`. An unversioned record
has no `schema` and uses `controls`, `required_lanes` or
`private_evidence_root`.

To verify that the same candidate was reviewed, compare `candidate.build_id`
and `candidate.build_digest` in the preserved source and migrated record. The
migration report records `source_build_digest`, `target_build_digest`,
`same_candidate` and `source_record_sha256`. Partial migrations keep all
missing fields missing, include blocking `migration_errors` when conversion
fails, and always evaluate as incomplete (`no_go` or `expired`), never `go`.

## Evaluation and authorization

`pilot_signoff_evidence` and the compatibility command are offline evaluators:
they validate a supplied record and publish a sanitized fixture/public summary.
A `go` from these tools is the record's computed decision check, not by itself
authorization to deploy or release. Authorized pilot decisions still follow
the restricted owner/reviewer process from #3773 and `SECURITY.md`. Given the
same fixed review date (`--today YYYY-MM-DD`), both entry points agree on the
ordered five-lane summary, exit status and public field set. Without `--today`,
production evaluation uses the real current date.

## Fixtures and checks

* `pilot-signoff.example.json` — synthetic complete versioned record.
* `ops/pilot-security-signoff-3773.example.json` — clearly historical,
  incomplete unversioned #3773 fixture; it remains incomplete after migration.
* `pilot-signoff.schema.json` and `pilot-signoff.public.schema.json` — JSON
  schemas for the canonical private and sanitized public formats.

All offline checks and tests are Rust `botcheck`/`pilot-tools`:

```sh
cargo run --locked --quiet --manifest-path scripts/botcheck/Cargo.toml \
  --no-default-features --features tools --bin pilot-tools -- \
  pilot_signoff_evidence --self-test
cargo test --locked --manifest-path scripts/botcheck/Cargo.toml \
  --no-default-features --features tools --bin pilot-tools
```

The tests exercise both synthetic examples, migration preservation and
failure cases, fixed-clock day-before/day-of/day-after expiry agreement across
entry points, production current-date evaluation, and identical public
redaction on completed and error records.
