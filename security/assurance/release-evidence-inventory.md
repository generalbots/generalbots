# Candidate release evidence inventory (#4172)

This record ties release evidence to one exact candidate revision and build.
It tracks every Rust workspace package, every registered suite app, and the
availability, recovery and deployment evidence needed to decide whether a
candidate may be promoted, paused or rolled back.

The inventory is not an incident report and not a release approval. The
synthetic example proves no release and contains no execution result.

## Files

| Path | Purpose |
|---|---|
| `security/assurance/release-evidence-inventory.schema.json` | Versioned `generalbots.release-evidence-inventory/1.0` schema |
| `security/assurance/release-evidence-inventory.example.json` | Synthetic partial example that deliberately fails closed |
| `scripts/botcheck/src/bin/check-release-evidence-inventory.rs` | Offline Rust gate, candidate scaffold emitter and fail-closed self-test |
| `security/assurance/release-evidence.schema.json` | Per-asset release verification record (`generalbots.release-evidence/1.0`) |
| `security/assurance/evidence-index.schema.json` | Restricted ISO 27001 assurance evidence index |

## Candidate-derived inventory

The gate derives the expected inventory from the candidate checkout; it does
not trust a hand-maintained count:

- Rust packages come from the root `Cargo.toml` `[workspace] members` array;
  each member's own `Cargo.toml` `[package] name` is the package id.
  At the reviewed candidate revision this is 124 packages.
- Suite apps come from `botserver/src/apps/registry/ownership.rs` (`OWNERSHIP`)
  and must match the `entries*.rs` registry IDs. At the reviewed candidate
  revision this is 71 apps.

The record's `candidate.inventory_basis` repeats the source paths and derived
counts. A mismatch fails closed and asks the operator to refresh the record
from the candidate revision. `candidate.build_run.conclusion` must be `success`;
a `ref` under `refs/tags/` must name `candidate.release_tag`; an
`artifact_digest` must be `sha256:` followed by 64 lowercase hex characters.
Every entry also repeats the subject revision; collected evidence must match
`candidate.source_commit`, so a result from an earlier candidate cannot be
carried forward on name alone.

`inventory_changes` explicitly accounts for `new`, `renamed`, `merged` and
`retired` components. Retired package or app identifiers must no longer be
present in the candidate revision. A renamed target must be present while its
source is absent; a merged target must be present, cannot also be a source and
its sources must be unique and absent. An owner of `unassigned` or `unowned`
fails closed so missing ownership is never recorded as an assigned owner.

## Candidate scaffold

The gate emits a complete fail-closed inventory skeleton for an exact
candidate revision:

```sh
cargo run --locked --quiet --manifest-path scripts/botcheck/Cargo.toml \
  --no-default-features --features tools \
  --bin check-release-evidence-inventory -- --emit-candidate \
  --revision "$(git rev-parse HEAD)" > /tmp/release-evidence-inventory.candidate.json
```

The emitted record contains one `package` entry per derived Rust package, one
`app` entry per derived suite app with the registry owner and support status,
and the three global `availability`, `recovery` and `deployment` entries. Every
entry starts with `state: missing`, `result: incomplete` and a null reference;
the build run uses `conclusion: unknown`; package owners start as `unassigned`.
The scaffold is therefore never a passing record or release approval. An
operator records real outcomes only after a check for the same candidate
revision succeeds, supplies the assigned owner for each package, and replaces
the build run conclusion only from the actual successful build. The scaffold is
regenerated for each candidate revision instead of copying earlier results by
name.

## Evidence categories and states

Required coverage is fixed and fail closed:

- Every derived Rust package needs at least one `package` subject entry.
- Every derived suite app needs at least one `app` subject entry whose owner
  and `supported_status` match the registry ownership table.
- At least one `component` entry is required for each of `availability`,
  `recovery` and `deployment`.

Each entry records `owner`, `supported_status`, `required_evidence_class`,
`evidence_class`, `selected_check`, `check_kind`, `revision`, `result`, `date`,
`state`, `reference` and `reason`.

| State | Meaning | Decision |
|---|---|---|
| `collected` | Evidence was collected for this exact candidate revision and date. It still must have `result: pass`, a matching evidence class and a sanitized reference. | Satisfies coverage only when current and passing. |
| `missing` | No acceptable observation was collected; `result` is `incomplete` or `skipped` and `reason` explains the gap. | Fails closed. |
| `stale` | Evidence exists but is outside the policy window or belongs to another revision; the prior revision and reason are recorded. | Fails closed; never carried forward. |

`policy.max_age_days` limits collected evidence age relative to the check date
(default today, overridable with `--today`). Collected evidence older than the
limit must be recorded as `stale`. Failed, skipped or incomplete observations
remain gaps. A written procedure or a workflow/runbook name alone cannot
satisfy collected evidence; source checks, CI tests, manual exercises and
measured outcomes stay separate classes.

References must be sanitized: `restricted://`, `ci://`, `https://`,
`synthetic://` or `local://`, with a non-empty suffix and no whitespace,
control characters or `@`. Store no secrets, tenant data, raw logs, personal
email addresses or private infrastructure details.

## Running the gate

```sh
cargo run --locked --quiet --manifest-path scripts/botcheck/Cargo.toml \
  --no-default-features --features tools \
  --bin check-release-evidence-inventory -- --self-test

cargo run --locked --quiet --manifest-path scripts/botcheck/Cargo.toml \
  --no-default-features --features tools \
  --bin check-release-evidence-inventory -- \
  --inventory security/assurance/release-evidence-inventory.example.json \
  --revision "$(git rev-parse HEAD)" --today 2026-12-16
```

The second command checks the committed synthetic partial example against the
candidate inventory. It must fail closed: the example is marked `sample: true`,
records missing/stale entries, and does not cover all packages and apps.
Operator records live in restricted storage or CI evidence storage and are
derived from actual job results only. An independent reviewer recomputes the
decision for the same revision by re-running the gate with that revision
(`--revision`), the candidate record (`--inventory`) and the review date
(`--today`); the derived package/app counts, missing coverage, revision and
freshness checks are deterministic and require no private access.
