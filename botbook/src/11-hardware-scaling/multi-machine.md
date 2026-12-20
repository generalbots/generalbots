# Multi-machine scale runbook

This runbook implements the installation path for the scale architecture in
`scale.tmp` and issues #4546/#4571/#4572. For the hyperscale cell/regional
design (#4617) see [`hyperscale-cells.md`](./hyperscale-cells.md): it adds
cell directories, partitioned outbox streams, per-cell revocation epochs,
connection-tier sizing and the per-cell × region capacity model.
 Single-machine installations remain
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
`cargo check -p botoffice` does not compile gateway, Vibe or unrelated engines.
`botroleengines` now gates each concrete engine behind a Cargo feature
(`office`, `inference`, `mail`, `agents`, `integrations`); each role crate
enables only its own feature:
`cargo build --locked -p botoffice` pulls `botdocs`, while
`cargo build --locked -p botinference` pulls `botllm`, and so on.
`botserver --role all` remains the single-machine compatibility reference and
still compiles the complete monolith when it is the gateway/UI process.

Standalone role binaries are currently fenced job workers (they connect to a
local or shared PostgreSQL authority and process their role's queue). You can
co-locate them on one machine against local PostgreSQL for development, but
they do not yet embed the full HTTP/WebSocket/UI runtime: ports 8080/3000/4000/
5000 are served by `botserver` (including `botserver --role gateway`). Full
single-machine executable parity for `botgateway`/`botrealtime` requires
extracting that runtime out of the `botserver` binary.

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

## Vibe placement control plane API

Admins can inspect and dispatch fenced placements without direct database
access:

- `GET /api/scale/placements` lists authoritative host/generation records.
- `POST /api/scale/placements` with `operation` (`ensure`, `stop`, `delete`,
  `sync`, `move`), `project_id`/`owner_id`, `environment`, and optionally
  `preferred_host`, `new_host`, `required_labels`, `storage_reference`,
  `image_version`, `tier`, `runner_enabled` or `vm_id`. The controller chooses
  an eligible ready host with capacity (soft affinity via `preferred_host`),
  persists generation 1 or increments the generation on `move`, and enqueues
  a `vibe-host` command for the owning host.
- The owning `botvibe-host` claims the command over its authenticated channel,
  re-checks the placement generation and token hash, then invokes the real
  Incus lifecycle through `botvibe::vm_host_ops`. `move`/`recover` require
  `GB_VIBE_SHARED_STORAGE_POOL` so the destination host attaches the durable
  workspace volume instead of recreating an empty VM.
- If a host disappears, its lease expires; a `move` to another host increments
  the generation. Commands carrying the former generation are rejected, and
  ambiguous interrupted operations are recorded as `outcome_unknown` for
  reconciliation instead of being retried blindly.

For first host registration, the agent presents its per-host token in
`x-host-token` plus a single-use enrollment token in `x-enrollment-token`.
Subsequent heartbeats, claims, completions and failures authenticate only with
the per-host token whose SHA-256 hash is stored in `scale_hosts`.
