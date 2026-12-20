# Hyperscale cells, regions and capacity model (#4617)

This document is the architecture/ADR for the cell-based redesign tracked by
#4617. It is additive to `scale.tmp` and the small-cluster design in
`multi-machine.md`: `botserver --role all` and `botui --surface all` remain the
unchanged single-machine profile, with the implicit cell id `local`.

## Cell boundary

A cell is the unit of write authority and failure isolation. A cell owns:

- one PostgreSQL authority (or independently sharded database) for sessions,
  CSRF, rate limits, outbox partitions, scheduler leases, runs and placements;
- one Redis key namespace/connection budget (`gb:cell:<namespace>:t:<tenant>:...`);
- one object-storage prefix/bucket (for example `cells/<cell_id>/`);
- one bounded set of event partitions and Vibe placement shards;
- its own stateless `botgateway`, `botrealtime`, `botui` and worker replicas;
- its own scheduler leases, revocation epoch and reserved headroom.

The only global metadata is the **cell directory**:

```text
tenant/workspace/project
          │
          ▼
  Cell directory (rare routing metadata)
          │  tenant assignment generation + cell endpoint
          ▼
┌──────────────────────────────────────────────────────────────┐
│ Cell region-a/cell-01                                        │
│ PostgreSQL-A · Redis-A · storage cells/cell-01/ · Caddy      │
│ gateway/realtime/workers · event partitions 0..255            │
│ placement shards 0..127 · revocation epoch                    │
└──────────────────────────────────────────────────────────────┘
```

No login session lookup, live WebSocket frame, outbox claim, scheduler lease,
Vibe placement or VM heartbeat crosses another cell's database, Redis
namespace or storage prefix. Cross-cell traffic is limited to rare, audited
integration events carrying a target cell and idempotency key; live frames are
never routed through a global relay.

## Tenant routing and migration

`CellRouteRequest` (tenant, optional workspace/project) resolves through
`TenantCellAssignment` to a cell endpoint, generation, storage prefix and cache
TTL. Directory contracts and adapters live in:

- `botcontracts::cell` — cell records, authority boundaries, assignments,
  routing decisions, revocation epochs and deterministic partition/shard
  assignment;
- `botscale::cell` — in-memory directory reference adapter;
- `botscale-pg::cell` — PostgreSQL directory/assignment/epoch adapter backed by
  migration `6.10.14-hyperscale-cells`.

Migration is generation-fenced and reversible:

1. Create target cell and verify it is `active` with capacity/headroom.
2. `POST /api/scale/cells/<tenant>/migrate` with `action=begin` and
   `expected_generation`: assignment becomes `migrating` and points to the
   target while `source_cell_id` remains recorded.
3. Replicate durable storage/database state to the target cell and bump the
   target revocation epoch before enabling writes; in-flight writes remain
   pinned to the assignment generation.
4. `action=finish` marks the assignment `active` on the target.
5. `action=rollback` returns to the source cell and increments the generation;
   old-generation commands and cached sessions are rejected by the old fence.

Draining a cell (`POST /api/scale/cells/<cell_id>/drain` or `drain=true`) stops
new tenant placement and directory routing while active connections finish and
tenants migrate. A drained cell keeps its local health endpoint live but is
removed from edge rotation.

## Event streams and outbox

The single hot `scale_event_log` relay is replaced in cell mode by
`PartitionedOutbox` (`botscale::partitioned_outbox`) and
`PgPartitionedOutbox` (`botscale-pg::partitioned_outbox`) using migration
`6.10.14`:

- partition key = deterministic hash of cell + tenant + stream; partition count
  is a bounded power of two per cell;
- sequence allocation is per `(cell, partition, tenant, stream)` in
  `scale_partition_sequences`, never a global `MAX(sequence)+1` lock;
- relay claims are bounded per partition (`FOR UPDATE OF e SKIP LOCKED`) with a
  per-tenant share (`max_per_tenant`) so one noisy tenant cannot consume the
  whole relay batch;
- lag/age/pending-tenant metrics are exposed per partition
  (`PartitionMetrics` / `pg_partitioned_outbox::metrics`);
- replay cursors and retention floors are partition/stream scoped;
- cross-cell events use `append_cross_cell`, which requires a distinct target
  cell and idempotency key and is never used for live chat/terminal frames.

## Per-cell Redis, storage and session validation

Each cell's `CellAuthority` declares a Redis namespace, object-storage prefix,
event partition count, placement shard count and connection limits. Keys are
built with `cell_redis_key(namespace, tenant, surface, key)` so two cells or
tenants cannot collide even in a shared test process.

Connection authentication uses `CellAuthCache` with a cell-local revocation
epoch. A session is validated once and cached with its epoch; frames/requests
use the cached validation and only re-check against the cell-local authority on
expiry, explicit revocation or an epoch bump (`POST
/api/scale/cells/<cell_id>/revocation-epoch`). This avoids a global database
lookup per frame/request. Session, rate-limit, CSRF and revocation keys remain
within the cell's PostgreSQL/Redis authority.

## Connection tier

`ConnectionGateway` (`botscale::connection_tier`) models the connection tier
for millions of simultaneous WebSocket/SSE/HTTP connections:

- each node has explicit connection, concurrent-operation and per-tenant limits;
- local registries are sharded by cell + tenant + thread + connection hash;
- each client has a bounded queue (`per_client_queue_depth`, default 64);
  overflow marks the client `resync_required` instead of growing memory;
- stale-generation disconnects do not remove reconnected clients;
- `ConnectionTierSpec::provider_scale()` and `plan_connection_tier()` size a
  cell's connection nodes separately from registered accounts and concurrent
  active operations, including one-node failure headroom and bounded memory.

Example demand (20,000,000 persistent connections, 5,000,000 concurrent
operations, 1,000,000 active tenants) with 500,000 connections/node, 80,000
operations/node and 20% headroom:

- effective capacity per node: 400,000 connections / 64,000 operations;
- required nodes = max(ceil(20M/400k), ceil(5M/64k), ceil(1M/50k)) =
  max(50, 79, 20) = **79**;
- with one-node failure headroom = **80 connection nodes** (plus cell-level
  gateway/worker/Vibe nodes). The active-operation current-vs-connection
  dimension is the binding limit in this example; split the demand across cells
  when planning per cell.

## Vibe placement at high density

`ShardedPlacementStore` (`botscale::sharded_placement`) and the PostgreSQL
cell columns (`scale_vm_placements.cell_id`, `placement_shard`) replace one
global placement table hot spot:

- workload key → deterministic placement shard within the cell;
- host registry and draining/recovery stay cell-local while placements are
  sharded across bounded shards;
- move/failover increments `placement_generation`, and commands from the old
  host/generation are rejected (`authorize_sharded_command` checks cell,
  shard, host, generation and lease expiry);
- the provider-scale cell profile raises density to 256 VMs per host (32 Vibe
  hosts per cell), with reserved headroom applied before capacity math.

## Capacity model: per cell × per region

`botcontracts::capacity` defines `CapacityTier` (`single_node`, `single_cell`,
`multi_cell`, `provider_scale`), `CellNodeProfile`, `RegionalDemand`, and
`plan_cell_capacity()`. The planner computes required cells as the maximum over
separate dimensions:

```text
connections, concurrent operations, HTTP RPS, document editors,
AI generations, Office conversions, active Vibe environments
```

then rounds to regions and minimum cells per region, optionally adding one-cell
failure tolerance per region, and multiplies per-cell node counts. Registered
accounts are metadata only and never substitute for concurrent connections,
operations or active VMs.

Provider-scale illustrative preset (all values are explicit engineering targets
to qualify, not measured guarantees):

| Tier | Cells | Per region | Logical nodes (per-cell roles: 8 conn-gw + 4 gw + 8 realtime + 16 office + 16 inference + 32 Vibe) |
|---|---:|---:|---:|
| `single_node` | 1 | 1 | 6 role nodes (single-machine compatibility remains one executable) |
| `single_cell` | 1 | 1 | 32 |
| `multi_cell` | 36 | 12 | 1,152 |
| `provider_scale` | 160 | 40 | 13,440 |

All four presets are also run through `botscale::capacity::simulate_cell_tier()`,
which computes a deterministic simulated mixed-workload result at the explicit
per-cell limits (including simulated HTTP p99 latency, queue age and a
mixed-workload gate). The simulation passes with `first_exhausted_resource =
"none"` for every preset and reports per-cell/per-region node counts; it is a
model result to qualify on target hardware, not a live provider benchmark.

The legacy `WorkloadMix::default()` remains only as the small lab
compatibility profile used by earlier #4575 tests; tier qualification uses
`CellNodeProfile`/`RegionalDemand` and `simulate_cell_tier()` so account count
is never treated as concurrent connection/operation capacity.

Provider-scale example demand: 1,000,000,000 registered accounts,
20,000,000 persistent connections, 5,000,000 concurrent operations,
1,500,000 HTTP RPS, 250,000 editors, 50,000 AI generations, 10,000 Office
conversions and 1,000,000 active Vibe environments across 4 regions. The
binding dimension in this preset is active Vibe environments: 1,000,000 /
(32 hosts × 256 VMs × 80% headroom ≈ 6,553 VMs/cell) = 153 cells, plus one-cell
failure tolerance across 4 regions → 157 rounded to 40 cells/region = **160
cells**, each with its own PostgreSQL authority, Redis namespace, storage
prefix, 256 event partitions and 128 placement shards. Total Vibe hosts:
5,120; total connection-gateway nodes: 1,280; total logical role nodes:
13,440 (before database/storage/network/observability infrastructure).

Every cell is planned and multiplied independently per region. No global
PostgreSQL/Redis/outbox write path is required.

## API surface

Admin endpoints (authenticated; platform operators for cell lifecycle):

- `GET /api/scale/cells` — list cells;
- `POST /api/scale/cells` — register/update a cell authority boundary;
- `GET /api/scale/cells/resolve?tenant_id=...` — directory route decision;
- `POST /api/scale/cells/assignments` — assign tenant to a cell with generation;
- `POST /api/scale/cells/<cell_id>/drain` — drain/rejoin cell;
- `POST /api/scale/cells/<tenant_id>/migrate` — `begin`/`finish`/`rollback`;
- `GET|POST /api/scale/cells/<cell_id>/revocation-epoch` — read/bump epoch;
- `POST /api/scale/capacity/plan` — run the per-cell/region capacity planner;
- `GET /api/scale/capacity/presets` — compute all tier presets.

Runtime cell identity comes from `GB_CELL_ID`, `GB_REGION_ID`,
`GB_CELL_ENDPOINT`, `GB_CELL_EVENT_PARTITIONS` and `GB_CELL_PLACEMENT_SHARDS`.
Unset values keep the `local`/`default` single-machine profile.

## Reducing the active Vibe environment bottleneck

In the provider-scale preset, active Vibe environments are the binding
dimension because the planner uses a conservative `256 environments/host`
(`32 Vibe hosts/cell`, 20% headroom → 6,553 environments/cell). There are two
different problems to improve:

1. **Physical density per host** — how many running Incus environments a host
   can actually hold safely.
2. **Cell topology** — how many Vibe hosts are grouped in one cell before
   paying for another cell's PostgreSQL/Redis/storage/outbox/placement/role
   infrastructure.

### Levers, in priority order

1. **Make environments lighter.** The current Vibe lifecycle already uses
   Incus containers with CPU/memory limits; default tiers are 1 CPU/1 GiB,
   medium 2 CPU/2 GiB and large 4 CPU/4 GiB. Use the smallest tier that fits
   the workload, keep a pre-baked image with dependencies/CodeGraph installed
   once instead of per environment, and prefer containers or microVMs over
   full VMs for agent sandboxes. Separate agent-home/lightweight sandboxes from
   heavy project environments.
2. **Scale to zero and suspend idle environments.** Do not count every
   provisioned workspace as active. Stop or snapshot idle environments after a
   TTL, restore on demand from snapshot, and keep a small warm pool for latency.
   The `active_vibe_environments` demand is running concurrency; provisioned
   workspaces are storage, not always-on host count.
3. **Model CPU/memory/disk, not only VM count.** `VibeEnvironmentDensity`
   (`light_agent_container`, `standard_workspace`, `heavy_workspace`) caps
   density by allocatable CPU, memory, disk and max-per-host. The API
   `POST /api/scale/capacity/plan` accepts an optional `vibe_density` object;
   `GET /api/scale/capacity/presets` includes the density presets. Values are
   targets to qualify on real hardware, not guarantees.
4. **Cheap workspace storage and fast clones.** Use copy-on-write root/workspace
   deltas and shared base images instead of one full disk per environment;
   attach the durable shared workspace volume for persistent data; monitor
   storage IOPS/latency because it often binds before CPU/RAM in VM hosts.
5. **Group more Vibe hosts per cell when control overhead dominates.** Raising
   `vibe_hosts` per cell reduces duplicated cell databases/Redis/storage and
   other role nodes, while total Vibe hosts still follow density. Balance cell
   failure blast radius and migration size against duplicated infrastructure.
6. **Resource-aware placement and dense bin packing.** `HostRecord::eligible`
   now rejects hosts at CPU, memory or disk headroom (using the reserved
   headroom percentage), in addition to host max-VM capacity and heartbeat
   freshness. Combine with sharded placement and placement-generation fencing
   so high-density hosts stay balanced without one global placement lock.
7. **Idle/cold tiers and separate pools.** Put interactive sessions on a dense
   container pool, heavy builds/VMs on a smaller high-memory pool, and batch
   agents on ephemeral containers. This avoids sizing every environment for
   the heaviest workload.

Illustrative effect on the provider-scale preset with 1,000,000 active Vibe
environments, `provider_cell` (32 Vibe hosts/cell, 4 regions, one-cell failure
tolerance, 128 physical cores / 512 GiB / 4 TB allocatable budget with 4× CPU
overcommit as an explicit qualification target):

| Density model | Effective envs/host | Envs/cell | Cells | Logical role nodes | Vibe hosts |
|---|---:|---:|---:|---:|---:|
| Legacy preset (`vms_per_host=256`) | 256 | 6,553 | 160 | 13,440 | 5,120 |
| `standard_workspace` (1 CPU/1 GiB/4 GiB) | 409 | 13,088 | 84 | 7,056 | 2,688 |
| `light_agent_container` (250m/512 MiB/2 GiB) | 819 | 26,208 | 44 | 3,696 | 1,408 |

The physical host count still needs benchmarks for actual Incus startup,
density, CPU overcommit policy, disk IOPS and network. Do not claim the dense
numbers until measured on the target hardware; the model exists to show which
levers move the bottleneck and to keep the assumptions explicit.

## Relationship to the existing Incus installer and botserver containers

The existing installer (`botcorepkg::facade_container::install_container`,
`botcorepkg::stack_topology`) already creates Incus containers per component
with names like `{tenant}-{component}` (for example `default-tables`,
`default-cache`, `default-drive`), mounts `/opt/gbo/tenants/{tenant}/{component}`
and publishes declared ports. `botvibe` adds workload instances through
`vm_incus`, and `botdeployment` adds per-app containers. That is a **service
container tree for one tenant stack**, not yet a cell boundary:

- one `tables` container (PostgreSQL), one `cache` container and one stack
  mount tree serve the whole tenant stack;
- there is no per-cell directory assignment, revocation epoch, event partition
  set, placement shard set or cell-local Redis/storage boundary;
- all containers on one host/VPS share that host's CPU, disk, network and
  failure domain.

Cells are an additive authority boundary, not a requirement for a new
hypervisor. The existing Incus containers can be arranged per cell in either
of two ways:

1. **Recommended for failure isolation:** one cell per VPS/failure domain. A
   cell gets its own PostgreSQL, Redis namespace, storage prefix, role
   containers/Caddy and Vibe host(s). Vibe/Incus environments (apps, desktops,
   agent VMs) are workloads *inside* that cell; many Incus instances on one
   VPS increase density, not cell count.
2. **Logical partitioning on one host (density/testing only):** run multiple
   cell-prefixed container stacks on one Incus host, each with its own
   database/Redis/storage namespaces and `GB_CELL_ID`. This separates control
   metadata but does not isolate the VPS failure domain.

Avoid nested Incus by default. The current default Incus profile exposes the
host Incus socket to containers through `incus-sock`; `botserver` running in a
container can therefore manage sibling Incus workloads on the host. In cell
mode keep that socket/agent scoped to the cell's host (or run `botvibe-host`
on the host) so placement fencing and volume paths remain cell-local. The
installer still needs cell-aware container prefixes, volume paths and
`GB_CELL_ID`/`GB_REGION_ID`/`GB_CELL_*` service environment injection before
one host can safely host several independent cell stacks; automatic cell
provisioning is intentionally not part of this change.

## Rollout, rollback and N/N−1 compatibility

1. Keep existing migration `6.10.12`/`6.10.13` tables and default `local` cell;
   apply additive `6.10.14-hyperscale-cells` (expanded schema, no destructive
   change). Old replicas continue reading old columns.
2. Deploy the directory and cell-local roles per region; keep `--role all` and
   `--surface all` green as the compatibility suite reference.
3. Move tenants in generation-fenced batches; verify `cell resolve`, epoch
   cache invalidation, partition lag/age metrics, placement fences and edge
   `/ready` drain behavior before removing the old cell.
4. Roll back a cell/tenant with `migrate action=rollback` (generation bump) and
   return edge traffic to the source cell. Roll back the release by restoring
   `all`/`all` mode while additive tables remain in place.
5. During rolling upgrades, keep N/N−1 replicas compatible: new cells/columns
   have defaults, old rows remain readable and new event/outbox columns are
   additive.

## Known qualification gates

The model and offline tests cover the design and deterministic sizing; actual
provider-scale server counts still require measured benchmarks on target
hardware (connection churn, partition relay throughput, database IOPS, storage
latency and VM density). Issue #4575 capacity results must distinguish
registered accounts from simultaneous connections/operations and report per-cell
and per-node numbers.
