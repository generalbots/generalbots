# Runbook: deploy and rollback

Alert: `error_rate` burn (see [operations README](./)) or a release
that must ship. Panel: **Analytics → Operations → Requests by endpoint class**.

## Trigger

- A new version must reach production (binary, UI assets or desktop payload).
- Or the running version is failing and must be reverted.

## Impact

Deploys interrupt the process that restarts; in-flight WebSocket sessions
reconnect. Rollbacks restore the previous binary but never touch the database,
so a migration that already ran stays applied — check the migration section
before rolling back a release that included one.

## Diagnosis

```bash
# What is running, and since when? The deploy markers are recorded at boot.
# Analytics → Operations → Traffic lists them; the same rows are in SQL:
psql -h localhost -U postgres -d botserver -c \
  "SELECT version, commit_hash, build_date, deployed_at
     FROM ops_deploy_markers ORDER BY deployed_at DESC LIMIT 5;"

# Which build is the binary?
#   GET /api/product returns the version, commit and build date.

# Are the request counters moving (i.e. is the server serving)?
psql -h localhost -U postgres -d botserver -c \
  "SELECT endpoint_class, SUM(request_count) AS requests,
          SUM(CASE WHEN status_class = '5xx' THEN request_count ELSE 0 END) AS errors
     FROM ops_request_metrics
    WHERE bucket > NOW() - INTERVAL '15 minutes'
    GROUP BY endpoint_class ORDER BY requests DESC;"
```

## Mitigation — deploy

```bash
# 1. Push to the ALM remote; CI builds and deploys. Never copy binaries by hand.
git push alm main
git push origin main

# 2. Watch the run until it finishes.
#    ALM listens on port 4747 (not 3000).
curl -s "http://<ALM_HOST>:4747/api/v1/repos/GeneralBots/BotServer/actions/runs?per_page=1"

# 3. Confirm the new build: /api/product must report the new version, and the
#    Traffic panel must show a new deploy marker at the deploy time.
```

## Mitigation — rollback

```bash
# 1. Stop the service BEFORE replacing the binary ("text file busy" otherwise).
sudo incus exec bot -- systemctl stop botserver

# 2. Push the previous known-good binary and start it.
sudo incus file push /opt/gbo/bin/botserver.previous bot/opt/gbo/bin/botserver
sudo incus exec bot -- bash -c 'chmod +x /opt/gbo/bin/botserver && systemctl start botserver'

# 3. UI-only rollback: push the previous ui/ directory. Static files are read
#    per request, so no restart is needed.
sudo incus file push -r /opt/gbo/bin/ui.previous bot/opt/gbo/bin/ui
```

A migration is **not** rolled back by the binary rollback. If the release
included a migration, follow [restore PostgreSQL/OtterIO](./runbook-restore-backup.md)
before assuming the old binary will boot.

## Dedicated pilot admission

On the pilot deployment, set `GB_PILOT_POLICY` to an absolute, operator-owned
policy file. Set `GB_DEPLOYED_IMAGE_DIGEST` and `GB_DEPLOYED_CONFIG_REVISION` from
the deployed artifact and configuration. Use a binary with a full commit stamp.
The gate checks the existing authenticated user against the enrolled UUIDs and
the exact router method and path template against approved feature routes.
Health and the existing authentication lifecycle remain available. Use the
normal UI proxy for static assets.

Generate the policy with
`cargo run --locked --quiet --manifest-path scripts/botcheck/Cargo.toml --no-default-features --features tools --bin pilot-tools -- pilot_cohort runtime-policy --state <file>`
and the approved decision. The private state contains `sha`, `image_digest`,
`config_revision`, `observed_at`, `within_limits`, `unresolved_integrity_incident`,
`concurrent_sessions`, `concurrent_editors`, `ai_turns`,
`max_inflight_handlers_deployment` (1–128),
`max_inflight_handlers_per_replica` (within the deployment cap), `accounts` (nominated
account IDs mapped to enrolled user UUIDs) and `routes` (reviewed objects with
`feature`, `method` and `path`). Publish successful output by atomically replacing
the policy file. Refresh from authoritative measurements before each sample's
60-second expiry. Missing, stale or invalid policy prevents new work.

To pause, remove the policy file on each pilot replica immediately and stop its
publisher. To pause one feature, disable it in the decision and publish the
updated policy to every pilot replica. Drain in-flight requests, reconcile
acknowledged writes against the recorded cutoff, and confirm the rollback
version is compatible with the stored data. If the rollback binary predates the
gate, keep pilot ingress closed until an equivalent admission control is active.
Replicas use transaction-scoped PostgreSQL locks to enforce the deployment HTTP
handler cap. Point all pilot replicas at the same PostgreSQL database and give
them the same approved cap. Each admitted handler reserves a connection for its
lock. The replica cap is also limited to one quarter of its pool capacity. At the cap,
new handlers receive HTTP 429 while admitted handlers finish. If the installed
policy changes while a request waits for a slot, the request receives HTTP 503
before its handler runs. Inspect
`gb_pilot_handlers_in_flight`, `gb_pilot_handlers_admitted_total` and
`gb_pilot_handlers_saturated_total` on the Prometheus scrape endpoint by replica.
Streaming responses retain their slot until the body ends, errors or is dropped
on disconnect. WebSocket upgrades remain disabled in pilot mode. Track signed-in
sessions, active editors and AI turns independently of the HTTP cap.

WebSocket upgrades are refused in pilot mode. Session, editor and AI activity
limits use the publisher's observed signals, so the pilot still needs the
separate workload admission controls and rehearsal specified in the decision.

## Offline verification

Run these before publishing a policy or after changing the decision record. They
need no server, database or browser:

```bash
cargo run --locked --quiet --manifest-path scripts/botcheck/Cargo.toml --no-default-features --features tools --bin pilot-tools -- pilot_cohort --self-test
cargo test --locked --quiet --manifest-path scripts/botcheck/Cargo.toml --no-default-features --features tools --bin ui-tests-batch-47
cargo run --locked --quiet --manifest-path scripts/botcheck/Cargo.toml --no-default-features --features tools --bin pilot-tools -- pilot_cohort --now 2026-12-14T23:00:00Z validate
cargo run --locked --quiet --manifest-path scripts/botcheck/Cargo.toml --no-default-features --features tools --bin pilot-tools -- pilot_cohort --now 2026-12-14T23:00:00Z rollback --dry-run \
  --state ops/pilot-state.example.json
```

Expected: the shipped record stays `proposed`, every feature gate is off, the
hard cap is 20, and the dry run preserves both rehearsal writes with no
reconciliation gap. The regression also pins the localized refusal codes and the
server fail-closed checks, so it must stay green before any admission.

## Verification

```bash
# Health, then the SLO panel.
sudo incus exec bot -- curl -s -o /dev/null -w '%{http_code}\n' http://localhost:5858/health

# Error rate must fall back inside the budget within one burn window.
psql -h localhost -U postgres -d botserver -c \
  "SELECT SUM(request_count) AS requests,
          SUM(CASE WHEN status_class = '5xx' THEN request_count ELSE 0 END) AS errors
     FROM ops_request_metrics WHERE bucket > NOW() - INTERVAL '10 minutes';"
```

Expected: `/health` returns `200`; the SLO panel shows the `error_rate`
objective back to `within budget`; a new deploy marker appears in Traffic.

## Rollback of the rollback

Re-deploy the version that was rolled back only after the root cause is known
and the failing condition is fixed. Two rollbacks in a row without a diagnosis
is an escalation trigger.

## Escalation

Owner: `platform-oncall` (see `ops/slo.yaml`). Escalate to the incident
commander if the service does not answer `/health` within 15 minutes of the
rollback, or if the rollback requires restoring data.
