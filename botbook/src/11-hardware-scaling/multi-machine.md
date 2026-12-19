# Multi-machine scale runbook

This runbook implements the installation path for the scale architecture in
`scale.tmp` and issues #4546/#4571/#4572. Single-machine installations remain
unchanged: `./restart.sh` or the desktop launcher runs `botserver --role all`
with `botui --surface all` on ports 8080/3000/4000/5000.

## Roles and executables

| Executable | Role flag | Responsibility | Public HTTP |
|---|---|---|---|
| `botserver` | `all` (default), `gateway`, `realtime` | compatibility aggregator / HTTP / WebSocket edge | yes |
| `botgateway` | `gateway` | HTTP, auth, HTMX, proxy | yes |
| `botrealtime` | `realtime` | WebSocket/SSE live delivery | yes |
| `botoffice` | `office` | DOCX/XLSX/PPTX/PDF work | no |
| `botagents` | `agents` | BASIC, automation, workflows | no |
| `botinference` | `inference` | LLM, embeddings, RAG | no |
| `botvibe-control` | `vibe` | placement, runs, leases/fencing | no |
| `botvibe-host` | `vibe-host` | local Incus/VM execution | no |
| `botmail` | `mail` | mail sync/processing | no |
| `botscheduler` | `scheduler` | timers, migration owner, maintenance | no |
| `botintegrationworker` | `integrations` | external API/import jobs | no |

Each role executable is a separate small crate under `botserver/crates/` so
`cargo check -p botoffice` does not compile gateway, Vibe or Office engines of
unrelated roles. `botserver --role all` remains the single-machine reference.

`--workers N` is validated against the role's bounded maximum; zero or
excessive values fail before any side effect. `--role` defaults to `all`.
`botui --surface all|suite|cloud|login` selects only those listeners; omitted
flag means all and `BOTUI_PORT`, `BOTUI_CLOUD_PORT`, `BOTUI_LOGIN_PORT` keep
their existing defaults.

## Shared dependencies (symbolic example addresses)

- PostgreSQL: durable authority for outbox (`scale_event_log`), sessions,
  revocation, CSRF, rate limits, jobs/leases (`scale_jobs`), Vibe placements
  and runs, machines/assignments/audit. Apply migration
  `6.10.12-scale-coordination` (additive, idempotent).
- Redis Pub/Sub: optional live wake-up only. Missed notifications recover from
  durable stream sequences; do not store authoritative state only in Redis.
- Vault: shared signing/CSRF secrets with versioned rotation; no secrets in
  health responses, logs, UI or events.
- Drive/object storage: shared documents/workspaces; workers receive references.
- Incus hosts: only `botvibe-host` has local Incus access. Hosts connect
  outbound to `botvibe-control`; commands carry placement generation fences.
- Caddy: edge load balancing without sticky sessions. Public `/health` is
  liveness; authenticated `/ready` is drain-aware. A draining replica keeps
  `/health` live but is removed from `/ready` upstreams.

Connection budget: sum of role replicas × per-replica pool must stay below
PostgreSQL `max_connections`; the capacity contract checks this before load.

## Example topology (GB-01..GB-07 are symbolic hostnames)

```text
GB-01  botgateway --workers 4        botrealtime --workers 2
GB-02  botgateway --workers 4        botrealtime --workers 2
GB-03  botoffice --workers 8
GB-04  botvibe-control --workers 4   botvibe-host --workers 8
GB-05  botinference --workers 8      botagents --workers 8
GB-06  botscheduler --workers 2      botintegrationworker --workers 4
GB-07  botmail --workers 4
```

Minimal lab co-location: run all role processes on one machine with a shared
PostgreSQL and Redis; production separates failure domains above.

## Rollout and rollback

1. Apply additive migration `6.10.12-scale-coordination`; verify old replicas
   still read/write existing tables (N/N−1 compatibility).
2. Start a second gateway/realtime and configure Caddy upstreams from topology
   inventory. Validate no sticky session and `/ready` drain behavior.
3. Enroll a secondary host with a short-lived single-use token
   (`ClusterManager::issue_enrollment_token` → `enroll_machine`); assign role
   and verify heartbeat/version/capacity. Revoke stale/wrong-version machines.
4. Drain a node (`GB_DRAINING=1` and cluster drain); wait for active work to
   finish; observe `/ready` removal; rejoin by clearing drain and updating
   assignments with conflict detection.
5. Rollback: stop new role processes, restore `botserver --role all` and
   `botui --surface all`, keep additive tables in place (destructive cleanup
   only after the rollback window). Run the compatibility suite in `all`,
   split-role and N/N−1 modes before promotion.

Failure rules: a stale host/executor fence rejects completion, a missing worker
stays visible as `pending`/`unavailable`, and ambiguous non-idempotent effects
become `outcome_unknown` until reconciled. No blind retry of submitted writes.

## Host-agent channel and edge rendering

`botvibe-host` prefers the authenticated outbound control-plane channel when
`GB_CONTROL_PLANE_URL` and `GB_HOST_AUTH_TOKEN` are configured (with
`GB_ENROLLMENT_TOKEN` for first registration). The control plane verifies the
SHA-256 host-token hash stored in `scale_hosts`, fences every command by
placement generation, and exposes `/api/scale/hosts/register`,
`/heartbeat`, `/commands/claim`, `/commands/:id/complete` and
`/commands/:id/fail`. When no control-plane URL is configured, direct
PostgreSQL polling remains the local compatibility fallback. Host commands
execute the real Vibe lifecycle and require `GB_VIBE_SHARED_STORAGE_POOL` for
failover/move so the shared Incus workspace volume is attached rather than
recreating an empty VM.

Administrators can render the deployed edge Caddyfile from Cloud →
Infrastructure or `GET /api/scale/edge/caddyfile?domain=<domain>` (admin
session required). The generated file uses round-robin upstreams with no
sticky sessions, probes `/ready` on UI surfaces and `/api/scale/edge/ready` on
botserver surfaces (both answer `503` while draining), keeps `/health` as the
public liveness probe, and splits `chat.<domain>` API/WebSocket traffic from
the Suite UI catch-all. Set `GB_SCALE_DOMAIN` as the default domain. Validate
with `caddy validate --config <file>` before reloading Caddy in production.
