# Deploy and roll back a server

Use this procedure when a release causes errors or fails readiness checks.
The deployment steps below describe the repository's srv1 workflow. For
service ownership and alert thresholds, see [Operations](./).

## Diagnosis

Compare the deployed commit with the last working release. In **Analytics →
Operations**, use **Traffic** to find the deployment marker and **Requests by
endpoint class** to see which requests started failing.

The server records a version and commit pair once. A restart or a return to
an earlier build can reuse the same marker. Confirm the running build with
authenticated `GET /api/ready` before drawing conclusions from the timeline.

```sql
SELECT version, commit_hash, build_date, deployed_at
FROM ops_deploy_markers
ORDER BY deployed_at DESC LIMIT 5;

SELECT endpoint_class, status_class, SUM(request_count) AS requests
FROM ops_request_metrics
WHERE bucket > NOW() - INTERVAL '10 minutes'
GROUP BY endpoint_class, status_class;
```

## Mitigation

### Deploy

The [srv1 workflow](https://github.com/generalbots/generalbots/blob/main/.github/workflows/srv1-bot-deploy.yml)
runs on eligible changes to `ci-fast`. The manual workflow also supports a
build-only run with **Deploy after building** cleared. Confirm that the
deployment job completed for the intended commit. A static UI update can
leave the server process running.

### Roll back

1. Pause new work on affected replicas. For a dedicated pilot, follow the
   [admission procedure](#dedicated-pilot-admission) below.
2. Compare the current schema with the last working version. Rolling back
   the application leaves migrations in place. For incompatible data, review
   [database recovery](./runbook-restore-backup.md) before proceeding.
3. Revert the offending change through the same deployment workflow. Keep
   traffic paused until the service passes the checks below.

### Dedicated pilot admission

When `GB_PILOT_POLICY` is set, each replica reads its policy from that
absolute path. The policy must match the running commit,
`GB_DEPLOYED_IMAGE_DIGEST` and `GB_DEPLOYED_CONFIG_REVISION`. WebSocket upgrades are refused
in this mode.

To pause, stop the policy publisher and remove the policy file on each
replica. Keep the environment variable set. Unsetting it at startup disables
the admission check. Drain existing requests until `gb_pilot_handlers_in_flight`
reaches zero on every replica. Reconcile acknowledged writes before rollback.

To resume, validate the approved decision and generate a fresh policy from
the current private state file. Run these commands from the repository root
with `STATE_FILE` set to its path.

```sh
cargo run --locked --quiet --manifest-path scripts/botcheck/Cargo.toml --no-default-features --features tools --bin pilot-tools -- pilot_cohort --self-test
cargo run --locked --quiet --manifest-path scripts/botcheck/Cargo.toml --no-default-features --features tools --bin pilot-tools -- pilot_cohort runtime-policy --state "$STATE_FILE"
```

Install successful output by atomically replacing the policy file. Refresh
before expiry. The maximum lifetime is 60 seconds. A missing or expired
policy blocks new authenticated work with HTTP 503. A full handler pool
returns HTTP 429.

## Verification

- Check public liveness at `GET /api/health`. Use authenticated
  `GET /api/ready` for dependency status and build information.
- Repeat the affected operation and check its error rate under normal traffic.
  An empty chart provides no evidence of recovery.
- For a pilot, confirm that enrolled accounts can use the approved routes
  before resuming the rest of the cohort.

## Rollback of the rollback

Keep the last working version in service while investigating. If the rollback
also fails, escalate to `platform-oncall` with both commit IDs, the affected
routes and the results of the readiness checks.
