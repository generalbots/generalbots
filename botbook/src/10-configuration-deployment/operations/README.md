# Operations: on-call, SLOs and runbooks 🟡 BETA

This chapter is the operating manual for the platform: who is on call, which
service levels are promised, how alerts reach a human and what to do when one
fires. The numbers live in `ops/slo.yaml`; the dashboards that read them live
in the Analytics app (**Analytics → Operations** tab).

## Where the operational view lives

| Panel | Endpoint | Answers |
|-------|----------|---------|
| SLO burn & error budget | `GET /api/ui/analytics/ops/slo` | Are we inside the error budget for API latency, availability, first token, answer latency and WebSocket handshakes? |
| Traffic | `GET /api/ui/analytics/ops/traffic?window=<min>` | Turns per bucket, sessions, WebSocket upgrades, active bots/tenants, deploy markers |
| Requests by endpoint class | `GET /api/ui/analytics/ops/endpoints?window=<min>` | Request rate, 5xx rate, p95 and traffic share per endpoint class |
| Queue depth | `GET /api/ui/analytics/ops/queue?window=<min>` | Depth, running, dead letters and wait p95 per queue |
| LLM cost & tokens | `GET /api/ui/analytics/ops/cost?window=<min>` | Tokens, spend, cost per conversation, spend per tenant, daily quota burn |

Every panel is empty-but-honest when its source has no rows: the UI prints
"no data" instead of a fabricated series. The request counters come from
`ops_request_metrics` (written by the server's ops middleware every 30 s), LLM
numbers from `llm_metrics`, queues from `agent_runs`, `subagent_runs`,
`handoff_queue` and `email_offline_queue`, deploy markers from
`ops_deploy_markers`.

Monitoring (host CPU, memory, disk, process health) stays in the Monitoring
app. This chapter does not duplicate it: Analytics owns service levels and
business-facing operations, Monitoring owns the host.

## Ownership

| Scope | Owner | Backup |
|-------|-------|--------|
| Platform (API, WebSocket, queues) | `platform-oncall` | `platform-backup` |
| LLM providers and model routing | `ai-oncall` | `platform-oncall` |
| Drive / storage (OtterIO) | `storage-oncall` | `platform-oncall` |
| Chat and WhatsApp channels | `channels-oncall` | `platform-oncall` |

The owner of a scope is the person allowed to decide a rollback for it. The
rotation is recorded in `ops/slo.yaml` (`owner:`), so the dashboard header and
the alert routing always agree.

## Severity and response times

| Severity | Meaning | First response | Update cadence |
|----------|---------|----------------|----------------|
| SEV1 | Users cannot chat, or data loss is possible | 15 min, 24/7 | every 30 min |
| SEV2 | A dependency is degraded; answers are slow or a channel is down | 1 h in business hours, 4 h otherwise | every 2 h |
| SEV3 | Budget burn without user impact, single tenant issue | next business day | daily |

Severity follows the burn rate shown in the SLO panel:

| Burn window | Threshold | Severity |
|-------------|-----------|----------|
| 1 h | ≥ 14.4× budget | SEV1 — page |
| 6 h | ≥ 6× budget | SEV2 — page in business hours |
| 3 d | ≥ 1× budget | SEV3 — ticket |

A "no data" SLO panel is itself an alert: the dashboard reads the same database
the product uses, so an empty panel usually means the database, the middleware
or the migration is broken. Treat it as SEV2 until proven otherwise.

## Who can deploy at 2 a.m.

- The on-call engineer may **roll back** any deployment without approval.
- The on-call engineer may **deploy forward** only with the approval of the
  scope owner or, when unreachable for 15 minutes, of the incident commander.
- Nobody deploys a schema migration at 2 a.m. unless the migration is the fix
  for the incident and the backup restore path has been verified.

## Alert routing

1. Burn-rate alerts go to the on-call channel of the scope owner, with the
   runbook link and the dashboard panel anchor attached.
2. Each alert names exactly one runbook; the mapping lives in `ops/slo.yaml`
   (`objective.<id>.runbook`).
3. Acknowledging an alert without opening its runbook is not an
   acknowledgement.
4. Escalation: on-call → backup → scope owner → incident commander. If the
   first responder has not acknowledged in 15 minutes, the backup is paged.

## Runbooks

| Runbook | Use when |
|---------|----------|
| [Deploy and rollback](./runbook-deploy-rollback.md) | A release must ship or be reverted (binary, UI, desktop payload) |
| [Restore PostgreSQL/OtterIO](./runbook-restore-backup.md) | Data loss, corruption, failed migration, tenant isolation doubt |
| [Rotate Vault secrets](./runbook-rotate-secrets.md) | Credential leak, provider token expiry, rotation window |
| [Vault sealed or identity down](./runbook-identity-secrets-outage.md) | `/health` says `vault: sealed`, boot fails on `secret/gbo/tables`, or sign-in is down while sessions still work |
| [Drain or disable a tenant](./runbook-disable-tenant.md) | One tenant/bot must be stopped, or an app/channel needs a kill switch |
| [LLM provider outage](./runbook-llm-outage.md) | Provider errors, first-token/answer SLO burn, quota exhaustion |
| [Mail outage and recovery](./runbook-mail-outage.md) | Mail container down, submission refused, spool depth growing, DKIM/SPF/DMARC wrong |
| [Disk full / stuck queue](./runbook-disk-and-queue.md) | Disk pressure, failed migration, queue depth growing without draining |
| [Edge failover](./runbook-edge-failover.md) | One proxy, DNS or media replica is down; a public host answers 5xx |

## Capacity envelope and soak gate

One node has three admission gates, and every capacity claim is derived from
them, never from a user count. The gates are the connection budget
(`GB_DB_*`, the process-wide PostgreSQL ledger), the local-engine admission
gate (`GB_LLM_*`, slots plus two bounded queues) and the Drive grounding permit
pool. The envelope per hardware profile, computed from these gates, is in
[Service Level Objectives](../../11-hardware-scaling/slo.md) and is reproduced
by:

```bash
cargo run --locked --quiet --manifest-path scripts/botcheck/Cargo.toml --no-default-features --features tools,audit --bin ops-tools -- capacity_envelope --text
cargo run --locked --quiet --manifest-path scripts/botcheck/Cargo.toml --no-default-features --features tools,audit --bin ops-tools -- capacity_envelope laptop --json
cargo run --locked --quiet --manifest-path scripts/botcheck/Cargo.toml --no-default-features --features tools,audit --bin ops-tools -- capacity_envelope --check   # documents == code
```

`--check` compares this page with the constants in the files named below and
fails when a number, a source path or a profile is out of date, or when a gate
exists with no row here. It also applies the ratchet in
`scripts/capacity_envelope_baseline.json`: a derived ceiling (slots, admitted
turns, tenant capacity, grounding permits, per-request heap budget) that falls
below the committed value fails as `CAPACITY_REGRESSION`. Raising it is a code
change; a reviewed pull request may refresh the baseline with
`--update-baseline` when the envelope genuinely grew.

### Limits one deployment cannot exceed

| Limit | Default | Enforced in |
|-------|---------|-------------|
| `GB_DB_MAX_CONNECTIONS` | 100 | `botserver/crates/botcore/src/db_budget/policy.rs` |
| `GB_DB_RESERVED_CONNECTIONS` | 55 | `botserver/crates/botcore/src/db_budget/policy.rs` |
| `GB_DB_MAIN_POOL_CONNECTIONS` | 50 | `botserver/crates/botcore/src/db_budget/policy.rs` |
| `GB_DB_TENANT_POOL_CONNECTIONS` | 5 | `botserver/crates/botcore/src/db_budget/policy.rs` |
| `GB_DB_READER_STASH_CONNECTIONS` | 2 | `botserver/crates/botcore/src/db_budget/policy.rs` |
| `GB_DB_MAX_TENANT_POOLS` | 24 | `botserver/crates/botcore/src/db_budget/policy.rs` |
| `GB_LLM_LOCAL_SLOTS` | 1 | `botserver/crates/botllm/src/admission/policy.rs` |
| `GB_LLM_QUEUE_INTERACTIVE` | 64 | `botserver/crates/botllm/src/admission/policy.rs` |
| `GB_LLM_QUEUE_AGENT` | 32 | `botserver/crates/botllm/src/admission/policy.rs` |
| `GB_LLM_WAIT_INTERACTIVE_MS` | 20000 | `botserver/crates/botllm/src/admission/policy.rs` |
| `GB_LLM_WAIT_AGENT_MS` | 5000 | `botserver/crates/botllm/src/admission/policy.rs` |
| `DRIVE_GROUNDING_PERMITS` | 6 | `botserver/src/core/bot/pipeline/drive_context/drive_gate.rs` |
| `DRIVE_GROUNDING_WAIT_S` | 2 | `botserver/src/core/bot/pipeline/drive_context/drive_gate.rs` |
| `DRIVE_GROUNDING_CALL_BUDGET_S` | 6 | `botserver/src/core/bot/pipeline/drive_context/drive_gate.rs` |
| `DRIVE_LISTING_CACHE_ENTRIES` | 128 | `botserver/src/core/bot/pipeline/drive_context/listing_cache.rs` |
| `DRIVE_LISTING_CACHE_BYTES` | 12582912 | `botserver/src/core/bot/pipeline/drive_context/listing_cache.rs` |
| `DRIVE_LISTING_CACHE_TTL_S` | 60 | `botserver/src/core/bot/pipeline/drive_context/listing_cache.rs` |
| `MEMORY_REQUEST_BUDGET_NUMERATOR` | 3 | `botserver/crates/botcore/src/shared/memory_admission/cgroup.rs` |
| `MEMORY_REQUEST_BUDGET_DENOMINATOR` | 8 | `botserver/crates/botcore/src/shared/memory_admission/cgroup.rs` |

The `GB_DB_*` budget is per process. With `R` replicas the cluster needs
`R × GB_DB_MAX_CONNECTIONS` connections, and superuser slots plus external
clients (migrations, monitoring, a SQL shell) must fit in what is left of
PostgreSQL's `max_connections`.

### Soak recipe

The soak reads the two authenticated telemetry routes — `/ready` (dependency,
memory-admission and `llm_admission` snapshots) and
`/api/database/pool-budget` (the connection ledger) — and samples RSS and file
descriptors from `/proc` when it runs on the same host as the server. Both
routes need a bearer token; the pool budget requires a database administrator.

```bash
# 1. Token, base URL and server pid (never commit the token)
BASE=http://localhost:8080
export GB_TOKEN=...                                   # admin session bearer token
PID=$(pgrep -f 'botserver --noconsole' | head -1)

# 2. 60 s smoke: 30 samples at a 2 s interval, idle plus one chat turn
cargo run --locked --quiet --manifest-path scripts/botcheck/Cargo.toml --no-default-features --features tools,audit --bin ops-tools -- soak_gate --collect --base "$BASE" --token "$GB_TOKEN" \
  --pid "$PID" --duration 60 --interval 2 --profile laptop --out /tmp/smoke.json
cargo run --locked --quiet --manifest-path scripts/botcheck/Cargo.toml --no-default-features --features tools,audit --bin ops-tools -- soak_gate --sample /tmp/smoke.json --min-samples 3

# 3. 60 min soak while the load profile runs (scripts/load/k6_ws.js)
cargo run --locked --quiet --manifest-path scripts/botcheck/Cargo.toml --no-default-features --features tools,audit --bin ops-tools -- soak_gate --collect --base "$BASE" --token "$GB_TOKEN" \
  --pid "$PID" --duration 3600 --interval 10 --profile 4vcpu --out /tmp/soak.json
cargo run --locked --quiet --manifest-path scripts/botcheck/Cargo.toml --no-default-features --features tools,audit --bin ops-tools -- soak_gate --sample /tmp/soak.json
```

A profile is only quoted once a series from that profile exists. Two series
must never be mixed: the mock provider measures application capacity, and the
real local engine (`llm-server-parallel` set as the envelope says, see
`botserver/crates/botllm/src/local/extract_base_url.rs`) measures model
capacity. A Drive artifact plus chat-history isolation case belongs to every
series, so a tenant mix is part of the workload, not an afterthought.

| Criterion | Bound |
|-----------|-------|
| `ready_status` | every sample after the first reports `status: ok` |
| `db_refusals` | `refusals` and `checkout_failures` do not increase |
| `db_capacity` | `peak_tenant_connections` ≤ `tenant_capacity`, `tenant_pools` ≤ `max_tenant_pools` |
| `llm_refusals` | `llm_admission.refused_total` does not increase |
| `llm_drained` | the last sample has no active or queued local generation |
| `memory_drained` | the last sample has no active or queued import/upload |
| `rss_growth` | last-window median ≤ first-window median + 5 % |
| `rss_trend` | least-squares projection over the run ≤ 5 % |
| `fd_growth` | last minus first descriptors ≤ 32 |

A criterion with no data prints `SKIP`, never `PASS`: a shared CI runner has no
server, so only the self-test of the gate runs there. The series that a release
quotes is stored outside the repository (it describes one machine) and is
re-checked with `--sample`. When a per-sample bound was crossed, the report also
names the first sample where it happened (`FIRST FAILURE <criterion> at <t>s`),
which is the resource that saturated first for that profile.

Watch two numbers while the run is in progress: `llm_admission.interactive`
(`active` must stay at or below the slot count and `queued` must return to 0)
and the pool-budget `peak_tenant_connections` against `tenant_capacity`. A
sustained non-zero queue with a flat refusal counter means the slots are
under-sized for the profile; a rising refusal counter means the workload is past
the envelope and the answer is another node, not a retry. When the queue is
clean but the turn still feels slow, read the per-class `ttft_avg_ms` (prefill)
and `decode_bytes_per_sec` (decode): the first points at the engine or the
prompt, the second at the model and the host.

## Postmortem template

Copy this into the issue tracker when an incident closes. The postmortem is not
closed until every action item is an issue with an owner and a date.

```markdown
## Summary
One paragraph: what broke, for whom, for how long.

## Impact
- Users affected:
- Tenants/bots affected:
- Channels affected:
- SLO budget consumed (from Analytics → Operations → SLO):
- Severity:

## Timeline (UTC)
- HH:MM first signal (which panel/alert)
- HH:MM acknowledgement
- HH:MM mitigation started
- HH:MM recovery confirmed
- HH:MM incident closed

## Root cause
The mechanism, not the symptom. Link the change that introduced it.

## Detection gap
Why did the SLO panel, the alert or a user notice it first?

## What worked / what did not
Runbook steps that were wrong, missing or misleading.

## Action items
| Action | Owner | Issue | Due |
|--------|-------|-------|-----|
```

## Game day record

A drill is only useful when its timings and gaps are written down. Record one
row per scenario exercised:

| Scenario | Expected | Observed | Gap found | Issue |
|----------|----------|----------|-----------|-------|
| LLM provider killed for 5 min | Users get a clear fallback message | | | |
| PostgreSQL stopped for 60 s | Reconnect or fail gracefully | | | |
| Backup restored into a scratch DB | `scripts/restore_drill.sh` exits 0: row counts match, tenant probes return zero rows | | | |
| One deploy rolled back | Previous version serves traffic | | | |

## See also

- [Secrets Management](../secrets-management.md)
- [System Limits](../system-limits.md)
- [Drive](../drive.md)
- [LLM Configuration](../llm-config.md)
