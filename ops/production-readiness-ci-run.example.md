# Revised production-readiness reporter — redacted CI run example

This is a synthetic, redacted sample of the current-run evidence produced by
the `data-integrity` and `prod-readiness` jobs in `.github/workflows/ci.yml`.
It is committed as documentation only; it is not a live GitHub Actions run and
it never satisfies the quarterly operator recovery exercise.

## Job receipt (uploaded artifact `prod-readiness-data-integrity-receipt`)

```json
{
  "schema": "production-readiness-receipt/1",
  "evidence_class": "ci-job",
  "job": "data-integrity",
  "commit": "0123456789abcdef0123456789abcdef01234567",
  "run_id": "1234567890",
  "job_conclusion": "success",
  "counts": {
    "migrations": 137,
    "tables": 47,
    "rows": 1200,
    "tenant_probes": 84
  },
  "results": {
    "migration": "pass",
    "restore": "pass",
    "tenancy": "pass"
  }
}
```

The producer step in the `data-integrity` job reads four step outcomes from the
same job (`migrations`, `integrity`, `restore_selftest`, `restore_drill`) and
writes only allowlisted fields: commit, run ID, job conclusion, nonzero check
counts and distinct migration/restore/tenancy results. It never copies dump
contents, connection strings, tenant rows or raw logs.

## Report artifact (uploaded artifact `prod-readiness-report`)

```json
{
  "epic": 2121,
  "ok": true,
  "offline_checks_passing": true,
  "execution_evidence_complete": true,
  "context": {
    "commit": "0123456789abcdef0123456789abcdef01234567",
    "run_id": "1234567890"
  },
  "checks": [
    {
      "id": "data-restore",
      "status": "PASS",
      "source": {"status": "PRESENT"},
      "self_test": {"status": "PASS"},
      "offline_check": {"status": "NOT_REQUIRED"},
      "execution": {
        "status": "PASS",
        "required": true,
        "evidence_class": "ci-job"
      },
      "operator_exercise": {
        "status": "GAP",
        "evidence_class": "operator-exercise",
        "detail": "no quarterly operator exercise record supplied (separate evidence class; CI receipts never satisfy it)"
      },
      "offline_checks_passing": true,
      "execution_evidence_complete": true
    }
  ]
}
```

Matching receipt for a different commit or run ID is ignored as a GAP with the
mismatch reason. A matching receipt whose tenancy result fails becomes FAIL and
propagates through the JSON summary, table, child rollups, BotBook generation
and exit code. Committed BotBook Markdown stays deterministic and keeps the
restore row at execution GAP.

Status samples: `ops/production-readiness-report-pass.example.json`,
`ops/production-readiness-report-present.example.json`,
`ops/production-readiness-report-gap.example.json`,
`ops/production-readiness-report-fail.example.json`.
