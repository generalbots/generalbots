# Evidence for #3727 — Office and SaaS release readiness

This directory is the source-of-truth location the readiness reporter
(`scripts/botcheck` → `office-tools -- office_readiness_3727`) looks in. A
missing file is a **GAP**; it is never inferred from a source comment, a test
name or a nearby green check.

The report is fail-closed:

| Status | Meaning |
|---|---|
| `PASS` | Every required evidence item executed at the claim's class and passed. |
| `FAIL` | An executed check failed, a threshold was breached, or a record says the decision is not `supported`. |
| `GAP` | Evidence is missing, unexecuted, source-only, self-declared unproven, from another build, skipped, zero-test, untrusted or an opaque attestation this report cannot verify. |

A file that merely exists is `PRESENT`, not `PASS`. In particular, a committed
Rust regression test is a link to the source of truth but is not counted as
executed by this report (the report never runs cargo). A Rust test can become
`PASS` only from a verified `ci-result-v1` receipt supplied through an explicit
`--ci-evidence-dir` read-only directory outside the source checkout. Missing,
failed, stale, skipped, zero-test, wrong-target or untrusted receipts remain
non-pass.

## CI result receipt — `ci-result-v1`

`ci-result-v1` is the redacted machine-readable receipt emitted by the trusted
CI job for one exact candidate build and one Rust target. The JSON Schema lives
at `ops/office-ci-result-v1.schema.json`. Raw logs, source contents, traces and
operator details stay in CI/restricted storage and are never part of the
receipt or printed by the reporter.

```json
{
  "schema": "ci-result-v1",
  "producer": "generalbots/ci.yml",
  "workflow": "CI",
  "job": "workspace-tests",
  "run_id": "1234567890",
  "run_attempt": "1",
  "commit": "0123456789abcdef0123456789abcdef01234567",
  "dirty": false,
  "crate": "botproject",
  "target": "lib",
  "features": [],
  "tests": [
    {
      "name": "import::import_xml_fidelity_tests::a_half_day_lag_keeps_its_exact_ticks_and_discloses_the_day_value",
      "status": "passed"
    },
    {
      "name": "import::import_xml_fidelity_tests::the_export_preserves_hours_calendar_exact_duration_lag_and_work",
      "status": "passed"
    }
  ],
  "counts": {
    "executed": 2,
    "passed": 2,
    "failed": 0,
    "skipped": 0
  },
  "conclusion": "success"
}
```

Rules enforced by the runner:

* `schema` is `ci-result-v1`, `producer` is `generalbots/ci.yml`, `workflow` is
  `CI` and `job` is `workspace-tests`. A receipt from another producer or job
  is unverified.
* `run_id` and `run_attempt` are positive decimal strings without leading
  zeroes; numbers, empty values, zeroes and non-digit text are rejected.
* All objects are closed: an unexpected property at the receipt, `counts` or
  test-entry level makes the receipt unverified instead of being ignored.
* `commit` is a 7–64 character lowercase hex revision that exactly matches the
  evaluated build, and `dirty` is `false`. A malformed, stale or dirty-tree
  receipt is a **GAP**.
* `crate`, `target` and `features` exactly match the manifest's Rust test
  specification, including whitespace; a passing unrelated target is never
  accepted.
* `tests` lists the actual executed test identities and outcomes; duplicates
  are rejected. `counts` must agree with the recorded identities and satisfy
  `executed == passed + failed`. Zero executed tests, skipped tests and missing
  required test markers are **GAP**. A required marker matches only the exact
  test path or a `::`-delimited suffix, never a partial identifier; source
  markers also require identifier boundaries, and duplicate or ambiguous
  markers remain GAP.
* An executed failed test (or failed conclusion with a failed test) is
  **FAIL**. A non-success conclusion without a test failure is **GAP**.
* A valid receipt satisfies only a `runtime` claim. It never satisfies a
  browser, control, workload or other non-runtime claim.
* The receipt file name comes from the manifest (`ci_receipt`) and is resolved
  inside the explicit `--ci-evidence-dir` directory. The offline reporter only
  reads it; it never fetches records and never runs Cargo. The inventory view
  accounts for every claim and every referenced evidence record, including
  unknown references, which remain non-pass.

The CI job runs the named Project XML fidelity module and generates the
receipt from the actual `cargo test` output:

```bash
cargo run --locked --quiet --manifest-path scripts/botcheck/Cargo.toml \
  --no-default-features --features tools --bin office-tools -- \
  office_readiness_ci_receipt \
  --manifest ops/office-readiness-3727.yaml \
  --evidence-id ev-rust-project-xml \
  --log /tmp/botproject-fidelity.log \
  --out /tmp/office-readiness-3727-ci/botproject-ci-result.json \
  --run-id "$GITHUB_RUN_ID" --run-attempt "$GITHUB_RUN_ATTEMPT" \
  --commit "$GITHUB_SHA" --dirty false --workflow CI --job workspace-tests \
  --cargo-exit 0
```

## Workload decision record — `decision-v1`

One record per row in `ops/office-readiness-3727.yaml` under `workload-*`.
Synthetic data only. No customer content, secrets or raw production traces.

```json
{
  "schema": "decision-v1",
  "issue": 3727,
  "measured": true,
  "slo_ref": "ops/office-slo.yaml",
  "build": { "revision": "<40-hex or short sha>", "dirty": false },
  "fixture": {
    "sha256": "<64 hex>",
    "bytes": 50000000,
    "counts": { "sheets": 1, "rows": 5000, "cells": 250000 }
  },
  "profile": {
    "node": "4vcpu-16gb",
    "client": "chromium-120 / linux",
    "user_mix": "5 independent synthetic accounts"
  },
  "measurements": {
    "p95_ms": 120,
    "p99_ms": 240,
    "first_useful_edit_ms": 800,
    "memory_high_water_mb": 210,
    "duration_s": 600
  },
  "edits": { "accepted": 120, "durable": 120, "discrepancies": 0 },
  "refusal": { "behavior": "over-cap import refused with a typed 413" },
  "decision": "supported",
  "evidence_ref": "restricted://office/3727/xlsx-50mb-run-1",
  "tested_at": "2026-12-15T00:00:00Z"
}
```

Rules enforced by the runner:

* `measured` is `true`; a declared or provisional number is not a measurement.
* `build.revision` matches the build being reported and `build.dirty` is `false`.
* `decision` is `supported` for the claim to pass. `limited`, `unsupported` and
  `untested` are recorded honestly and fail the release row.
* `fixture.sha256` and `fixture.bytes` identify the exact fixture; `counts` is a
  non-empty object with the structural counts the claim talks about.
* `p95_ms <= p99_ms`; `edits.durable <= edits.accepted`.
* Per-row structural minima live in the manifest (for example 400 pages,
  100 slides, 10,000 sessions, 5 editors, 50,000,000 fixture bytes).
* Per-row performance ceilings are copied from the provisional
  `ops/office-slo.yaml` rubric and are named in the manifest note. A looser
  early diagnostic threshold is not a release threshold.
* `evidence_ref` is opaque: use `private:` or `restricted:` for sensitive
  evidence, or `repo:` for synthetic evidence committed to this directory.

## Control evidence — `control-evidence-v1`

One record per protective control (#3718–#3723).

```json
{
  "schema": "control-evidence-v1",
  "issue": 3718,
  "control": "derived artifact classification and sharing policy",
  "build": { "revision": "<sha>", "dirty": false },
  "owner": "security-lead",
  "status": "pass",
  "method": "private review + test command",
  "evidence_ref": "private:security/3727/derived-artifacts",
  "reviewed_at": "2026-12-15"
}
```

`status` must be `pass`; `evidence_ref` must start with `private:` or
`restricted:`. The supporting scripts in the manifest (`check_data_protection_audit.py`,
`check_route_contract.py`, etc.) are links to partial static coverage, never a
substitute for the control record. Their contents, raw traces and operator
details stay private; only the approved, redacted decision metadata above is
accepted.

## Chat rendered comparison — `visual-comparison-v1`

One record for the #3677 comparison. This cannot be produced by the offline
chat harnesses.

```json
{
  "schema": "visual-comparison-v1",
  "issue": 3677,
  "build": { "revision": "<sha>", "dirty": false },
  "viewports": ["1280x800", "768x1024", "390x844"],
  "dark_mode": true,
  "dynamic_loading": true,
  "result": "pass",
  "evidence_ref": "restricted://office/3727/chat-3677-rendered"
}
```

## Running the report

```bash
# fail-closed static validation; every command is UNRUN, so every claim is GAP
cargo run --locked --quiet --manifest-path scripts/botcheck/Cargo.toml \
  --no-default-features --features tools --bin office-tools -- office_readiness_3727

# execute the offline Rust/node checks (no browser, no cargo)
cargo run --locked --quiet --manifest-path scripts/botcheck/Cargo.toml \
  --no-default-features --features tools --bin office-tools -- office_readiness_3727 --run

# add a verified CI receipt from an explicit read-only evidence directory
cargo run --locked --quiet --manifest-path scripts/botcheck/Cargo.toml \
  --no-default-features --features tools --bin office-tools -- office_readiness_3727 --run \
  --ci-evidence-dir /tmp/office-readiness-3727-ci

# inventory every required record without executing commands or fetching records
cargo run --locked --quiet --manifest-path scripts/botcheck/Cargo.toml \
  --no-default-features --features tools --bin office-tools -- office_readiness_3727 --inventory --json

# machine-readable output and a report file
cargo run --locked --quiet --manifest-path scripts/botcheck/Cargo.toml \
  --no-default-features --features tools --bin office-tools -- office_readiness_3727 --run \
  --json --report /tmp/3727.json
```

The report accounts for every claim and includes the manifest SHA-256, the
tested build revision and an `inventory` view with each claim's required class,
owning issue, revision match, evidence state and reason. It never prints the
contents of a restricted record.

Exit codes: `0` every claim is PASS, `1` any FAIL/GAP, `2` the manifest is
unusable. The report writes the evaluated build (including dirty state) and the
manifest SHA-256 so evidence from another build cannot be silently reused.
