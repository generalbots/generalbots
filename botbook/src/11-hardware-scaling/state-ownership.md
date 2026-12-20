# State ownership inventory (#4549)

This inventory classifies the process-local state that must cross replica
boundaries for distributed roles. Local `--role all` continues to use the
in-process implementations; distributed adapters use PostgreSQL authority
plus optional Redis wake-ups.

## AppState fields

| Field | Current source of truth | Lifetime / key | Distributed authority | Loss effect | Adapter / contract |
|---|---|---|---|---|---|
| `response_channels` | in-process `mpsc` map | per turn/stream | none; delivery local | response lost to socket on another replica | `botscale::delivery::ConnectionRegistry` + durable `scale_event_log` replay |
| `active_streams` | in-process broadcast | per stream | none; cancellation signal | cancel misses owner | durable stream sequence + `botscale::outbox` |
| `hear_channels` | in-process `sync_channel` | per request id | none; local audio | reply lost on restart | operation id in `scale_runs` |
| `task_manifests` | process memory | per task | `scale_jobs` row/intent | orphaned manifest | `botscale::dispatch::Dispatcher` |
| `start_bas_guards` | process memory | per user/bot | `scale_jobs` occurrence/idempotency | duplicate start attempt | deterministic `occurrence_key` |
| `pending_stream_responses` | process memory | per session/stream | PostgreSQL chat/message store + outbox | partial stream lost | `scale_event_log` replay cursor |
| `pending_citations` | process memory | per session turn | durable event payload/reference | chips missing after reconnect | outbox event + `ReplayBridge` |
| `task_progress_broadcast` | broadcast channel | per task | `scale_event_log` events | progress gaps | `botscale::delivery` |
| `task_engine` / `task_scheduler` | process scheduler | process lifetime | `scale_jobs` leases/fences | duplicate or dropped timers | `botscale::scheduler::SchedulerStore` |
| `terminal_manager` | process-local | per session | `scale_terminal_chunks` offsets | terminal resume gap | `botscale::runs::RunCoordinator` |
| `project_service` / Vibe live maps | process memory | per project/run | `scale_vm_placements`, `scale_runs`, `scale_run_events` | stale host/duplicate owner | `botscale::placement`, `botscale::runs` |
| `jwt_manager` / auth provider | process secret/cache | process lifetime | shared Vault-managed keys + `scale_sessions`, `scale_revocations`, `scale_csrf_tokens` | logout/key rotation divergence | `botscale::auth::SharedAuthCoordinator` |
| `cache` / rate limits | Redis or local | window | Redis atomic / `scale_rate_limits` | cross-replica over-limit | `SharedAuthCoordinator::check_rate_limit` |
| `drive` / document bytes | object storage | durable | shared Drive/object storage + `scale_event_log` | acknowledged save loss | `botcontracts-storage::DocumentStorage` + version CAS |
| `extensions` | process singleton | process lifetime | local wiring only | adapter rebuild on boot | startup factory; feature-gated local adapter |

## Singleton scan checklist

`OnceLock`/statics/maps/locks/channels/spawned loops outside `AppState` are
classified in code review using the adapters above: presence/cursor/editor
state remains local; durable jobs, sessions, revocations, CSRF, rate limits,
Vibe placements/runs, terminal chunks and machine assignments are owned by
`botscale`. Unclassified additions should be added to this table with either a
local-disposable justification or a durable owner and regression test.

## Cross-machine failure matrix (regression coverage)

| Flow | Failure without coordination | Regression test |
|---|---|---|
| Chat stream A socket / B turn | frame never reaches socket | `botscale::delivery` authorized tabs/duplicate test |
| Outbox commit vs notify | committed result lost | `botscale::outbox` crash before/after ack test |
| Outbox replay unauthorized/expired cursor | metadata disclosure or silent gap | `botscale::outbox` replay test |
| Session logout A / validate B | revoked token reused | `botscale::auth` logout-on-A test |
| Rate limit A+B | shared budget bypassed | `botscale::auth` concurrent limit test |
| Scheduler owner loss | duplicate/missing timer | `botscale::scheduler` two-scheduler + stale fence tests |
| Job provider ambiguity | blind retry duplicate side effect | `botscale::scheduler` outcome_unknown test |
| Vibe host loss/move | stale host mutates moved VM | `botscale::placement` fence + host-loss tests |
| Vibe run disconnect | partial/duplicate run output | `botscale::runs` recovery/resume tests |
| Dispatch worker removal | work silently lost | `botscale::dispatch` pending/rejoin tests |
| Machine enrollment/heartbeat | stale/duplicate machine green | `botscale::cluster` stale/conflict/auth tests |
| Capacity mixed gate | endpoint-only passes mixed target | `botscale::capacity` endpoint-only test |

## Cell/regional mode (#4617)

In cell mode, each cell owns its own PostgreSQL authority, Redis namespace,
object-storage prefix, event partitions, scheduler leases and placement shards.
The directory maps tenant/workspace/project to one cell; cross-cell events are
rare audited integration events only. `botscale::cell::CellDirectory`,
`botscale::partitioned_outbox::PartitionedOutbox`,
`botscale::connection_tier::ConnectionGateway`,
`botscale::sharded_placement::ShardedPlacementStore` and
`botscale::cell_auth::CellAuthCache` are the in-memory reference adapters;
`botscale-pg::cell::PgCellDirectory` and
`botscale-pg::partitioned_outbox::PgPartitionedOutbox` are the PostgreSQL
adapters (migration `6.10.14-hyperscale-cells`). See
[`hyperscale-cells.md`](./hyperscale-cells.md).

## Optional services by mode

- **Single machine (`--role all`, `--surface all`, desktop-local):** no new
  service. PostgreSQL is existing; Redis remains optional cache; local adapters
  keep timers/channels in-process.
- **Distributed mode:** PostgreSQL is required and authoritative. Redis is
  optional live notification (missed signals replay from PostgreSQL). Vault is
  required for shared signing/CSRF secrets. Shared object storage/Drive is
  required for docs/workspaces. No message broker or Kubernetes is required.

## Database connection budget

Each replica owns a bounded pool (`postgres_pool_per_replica`). Before adding
capacity, verify `sum(replicas × pool) + reserved_admin_connections <=
max_connections` (`TopologySpec::within_database_budget`).
