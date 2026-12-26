# Service Level Objectives (SLOs) 📊 STABLE

"High performance" is only a claim until it is measured. This page defines the
service level objectives for the conversational path and the HTTP surface, the
exact point where each number is measured, and the CI gate that fails a build
when a budget is breached.

The machine-readable copy of every number below lives in `ops/slo.yaml`. That
file — not this page — is what the Rust `check-slo` binary in
`scripts/botcheck` reads, so a target can never drift between the documentation
and the gate.

## Table of Contents

- [Status: provisional targets](#status-provisional-targets)
- [The SLO table](#the-slo-table)
- [Objective names and metric names](#objective-names-and-metric-names)
- [Measurement points](#measurement-points)
- [Cost model](#cost-model)
- [Load and soak profiles](#load-and-soak-profiles)
- [How the gate works](#how-the-gate-works)
- [What a breach means](#what-a-breach-means)
- [Office large-file memory admission (#2530 / #2531)](#office-large-file-memory-admission-2530--2531)
  - [Typed refusals](#typed-refusals)
  - [Cgroup-aware admission](#cgroup-aware-admission)
  - [Synthetic corpus and the RSS ceiling gate](#synthetic-corpus-and-the-rss-ceiling-gate)
  - [Runtime evidence: UNVERIFIED](#runtime-evidence-unverified)

## Status: provisional targets

The targets below are the ones the performance program (#2115) ratified to start
measuring against. They are **provisional** until a 7-day baseline exists for the
profile in question: the first ratified baseline is committed under
`perf/baselines/`, and a target may only move through a reviewed pull request.
A target never rises silently to hide a regression.

## The SLO table

| SLO | Class | Statistic | Target | Window | Measured at |
|-----|-------|-----------|--------|--------|-------------|
| First visible token | chat | p95 | ≤ 2000 ms | 30 days | `chat.first_token_ms` — WS receive → first streamed chunk |
| Complete answer | chat | p95 | ≤ 15000 ms | 30 days | `chat.complete_ms` — WS receive → stream end |
| Tool call | chat | p95 | ≤ 3000 ms | 30 days | `chat.tool_call_ms` — TOOL_EXEC dispatch → result persisted |
| REST API (non-LLM) | api | p95 | ≤ 500 ms | 30 days | `rest.api_ms` — request received → response written |
| WebSocket stability | chat | rate | ≤ 0.5 % unexpected disconnects | 30 days | `ws.unexpected_disconnect_pct` |
| Turn error rate | chat | rate | ≤ 1 % of turns end in an unhandled error | 30 days | `turn.error_pct` |
| Queue / backlog wait | queue | p95 | ≤ 2500 ms at rated load | 30 days | `queue.wait_ms` — admitted → worker picked up |
| Provider errors | llm | rate | ≤ 2 % 5xx/429 from the provider | 30 days | `llm.provider_error_pct` |
| Database query | deps | p95 | ≤ 100 ms | 30 days | `dep.db_ms` |
| Cache (Valkey) | deps | p95 | ≤ 50 ms | 30 days | `dep.cache_ms` |
| Drive (OtterIO/S3) | deps | p95 | ≤ 250 ms | 30 days | `dep.drive_ms` |
| Cost per conversation | cost | mean | ≤ USD 0.010 | rolling day | `cost.conversation_usd` — computed from tokens in/out |
| Cost per tenant per day | cost | total | ≤ USD 10.00 hard quota, alert at 80 % | rolling day | `cost.tenant_day_usd` |

Snapshots also carry `llm.provider_retry_pct`, `soak.rss_growth_pct` and
`soak.fd_growth_pct` for the load/soak report; they are not gate objectives in
`ops/slo.yaml` and therefore do not carry a gate budget here.

The chat targets are split by profile on purpose. On the `local-mock` profile
(`ci-tools mock_llm`) the provider is not in the loop, so the first-token
target measures **our** path: WebSocket receive, classification, knowledge-base
lookup, prompt assembly and the first streamed chunk. A real provider's latency
is measured separately and never gates a pull request, because it is not ours to
fix and it is not deterministic.

## Objective names and metric names

`ops/slo.yaml` gives every objective a dashboard name (`api_p95`, `queue_p95`,
`provider_error_rate`), an explicit selector `class` (`api`, `chat`, `deps`,
`queue`, `llm`, `hotpath`) and `profile` (`local-mock` or `hotpath`), and points
it at the snapshot metric that measures it through `objective.<id>.source`. The
two names differ on purpose: the id is stable in the UI, the source is the name
the load adapter and `perf/baselines/` publish. `api_p95` (the Analytics id) and
`rest_p95` (the #2115 gate id) are intentional aliases of the same REST p95
claim; both carry `class: api`, so the k6 API selector evaluates both ids
instead of selecting nothing.

| Objective | Class | Profile | Snapshot metric | Statistic | Budget |
|-----------|-------|---------|-----------------|-----------|--------|
| `api_p95` | `api` | `local-mock` | `rest.api_ms` | p95 | ≤ 500 ms |
| `rest_p95` | `api` | `local-mock` | `rest.api_ms` | p95 | ≤ 500 ms |
| `first_token_p95` | `chat` | `local-mock` | `chat.first_token_ms` | p95 | ≤ 2000 ms |
| `answer_p95` | `chat` | `local-mock` | `chat.complete_ms` | p95 | ≤ 15000 ms |
| `tool_call_p95` | `chat` | `local-mock` | `chat.tool_call_ms` | p95 | ≤ 3000 ms |
| `queue_p95` | `queue` | `local-mock` | `queue.wait_ms` | p95 | ≤ 2500 ms |
| `db_p95` | `deps` | `local-mock` | `dep.db_ms` | p95 | ≤ 100 ms |
| `cache_p95` | `deps` | `local-mock` | `dep.cache_ms` | p95 | ≤ 50 ms |
| `storage_p95` | `deps` | `local-mock` | `dep.drive_ms` | p95 | ≤ 250 ms |
| `error_rate` | `chat` | `local-mock` | `turn.error_pct` | rate | ≤ 1 % |
| `turn_error_rate` | `chat` | `local-mock` | `turn.error_pct` | rate | ≤ 1 % |
| `ws_disconnect_rate` | `chat` | `local-mock` | `ws.unexpected_disconnect_pct` | rate | ≤ 0.5 % |
| `ws_handshake` | `chat` | `local-mock` | `ws.unexpected_disconnect_pct` | rate | ≤ 1 % |
| `provider_error_rate` | `llm` | `local-mock` | `llm.provider_error_pct` | rate | ≤ 2 % |

The four in-process hotpath budgets are declared in the same file under
`profile: hotpath` with `metric: hotpath_latency` and a microsecond
`threshold_us`. That metric kind is deliberately not a dashboard histogram; the
dashboard parser skips it so millisecond histogram boundary constraints stay
separate. `bottest/tests/slo_budget_test.rs` keeps the independent measured
assertions and a parity test fails if its `BUDGETS` table and the YAML
thresholds or sources drift apart.

| Objective | Class | Profile | Snapshot metric | Statistic | Budget |
|-----------|-------|---------|-----------------|-----------|--------|
| `hotpath_locale_parse_us` | `hotpath` | `hotpath` | `hotpath.locale_parse_us` | p95 | ≤ 20 µs |
| `hotpath_locale_negotiate_us` | `hotpath` | `hotpath` | `hotpath.locale_negotiate_us` | p95 | ≤ 10 µs |
| `hotpath_i18n_message_us` | `hotpath` | `hotpath` | `hotpath.i18n_message_us` | p95 | ≤ 60 µs |
| `hotpath_regex_cache_us` | `hotpath` | `hotpath` | `hotpath.regex_cache_us` | p95 | ≤ 30 µs |

The budget column is derived, never duplicated: a latency objective is gated on
its `threshold_ms` (or `threshold_us` for `hotpath_latency`), a rate objective
on `(1 - target) * 100`, because the snapshot publishes measurements
(milliseconds, microseconds, bad-event percentages) and not the good ratio the
dashboard shows. `error_rate` and `ws_handshake` borrow the closest rate the
snapshot carries — the API error counter and a handshake-rejection counter are
not exported yet — while the objective id keeps the panel label honest in the
meantime.

## Measurement points

Every turn is one trace with the phases below. The spans are emitted through the
existing monitoring crate — no new vendor, no new agent:

| Phase | Span / histogram | Labels |
|-------|------------------|--------|
| WebSocket receive | `ws.receive` | `channel`, `bot` (hashed) |
| Classification | `chat.classify` | `channel`, `intent` |
| Knowledge base | `kb.lookup` | `bot` (hashed) |
| LLM call | `llm.request` + `governance_llm_latency_ms` | `provider`, `model` |
| Tool execution | `tool.execute` | `tool` |
| Stream | `chat.first_token_ms`, `chat.complete_ms` | `provider`, `model`, `channel` |
| Persist | `chat.persist` | `channel` |

Counters: `turns_total`, `turns_failed_total{phase}`, `llm_errors_total{status}`,
`llm_retries_total`, `rate_limit_hits_total`, `fallbacks_total`. Labels carry the
bot, org, provider, model and channel — **never** message text, a phone number or
an e-mail address. Bot and org identifiers are hashed before they leave the
process.

## Cost model

Cost per conversation is derived from the tokens the provider reports, not from
an estimate:

```
cost_usd = tokens_in / 1_000_000 * price_in + tokens_out / 1_000_000 * price_out
```

`price_in` / `price_out` come from the `pricing.models` table in `ops/slo.yaml`,
which is the single price source for the gate. A model that is not in the table
is a configuration error, not a free call: the checker refuses to guess. The
mock and the free gateway model are priced at zero, so a CI run can never accrue
a bill.

Cost per tenant per day is the sum of that value over the tenant's conversations
in the rolling 24-hour window. The quota is a hard limit — the alert fires at
80 % of it (`cost_budgets.alert_at_pct`) so the tenant owner has time to react.

## Load and soak profiles

| Profile | Concurrency | Duration | Where |
|---------|-------------|----------|-------|
| smoke | 10 sessions | 30 s | every pull request, mock LLM |
| load | 50 / 200 sessions, mixed text, tool and streaming | 10 min | nightly |
| soak | 50 sessions | 60 min | nightly, RSS/FD/queue must stay flat |

The HTTP classes are driven by the k6 scripts in `scripts/load/`
(`k6_http.js` for REST, `k6_ws.js` for session stability and first token). The
in-process budgets — locale resolution, translation, the regex memo — are
asserted by `bottest/tests/slo_budget_test.rs`, which needs no server and runs on
every pull request:

| Hot path | Snapshot metric | p95 budget |
|----------|-----------------|------------|
| `Locale::new` on a BCP-47 tag | `hotpath.locale_parse_us` | ≤ 20 µs |
| `Locale::negotiate` over the catalogue | `hotpath.locale_negotiate_us` | ≤ 10 µs |
| Catalogue lookup plus placeholder interpolation | `hotpath.i18n_message_us` | ≤ 60 µs |
| Memoised runtime regex lookup | `hotpath.regex_cache_us` | ≤ 30 µs |

A load run never calls a paid provider: the mock (`ci-tools mock_llm`) and the
free gateway model are priced at zero in `ops/slo.yaml`, and the smoke profile
runs against anonymous endpoints only.

The k6 summary is not the snapshot format, so the `perf-tools` Rust adapter is
the one bridge between them:

```bash
k6 run -e SCENARIO=smoke --summary-export=/tmp/k6.json scripts/load/k6_http.js
cargo run --locked --quiet --manifest-path scripts/botcheck/Cargo.toml \
  --no-default-features --features tools --bin perf-tools -- \
  k6_to_snapshot --summary /tmp/k6.json --out /tmp/slo.json --class api
cargo run --locked --quiet --manifest-path scripts/botcheck/Cargo.toml \
  --no-default-features --features tools --bin check-slo -- \
  --snapshot /tmp/slo.json --class api \
  --expect-id api_p95 --expect-id rest_p95
```

## Vertical capacity envelope

The load profiles above say what to run; the envelope says what a single node
can hold while it runs. It is not a user count: it is the admission ceiling of
the three gates that refuse work — the PostgreSQL connection ledger
(`GB_DB_*`), the local-engine gate (`GB_LLM_*`) and the Drive grounding permit
pool. `ops-tools capacity_envelope` reads those constants out of the source
and prints the envelope, so this table, the operations reference and the code
cannot drift apart. The derived ceilings are also ratcheted: a change that
shrinks one of them fails the guard until a reviewed pull request refreshes
`scripts/capacity_envelope_baseline.json`.

| Profile | Hardware | Local-LLM slots | Interactive turns admitted | Agent calls admitted | Tenant DB connections | Connected tenants | Grounding permits | Per-request heap budget |
|---------|----------|-----------------|---------------------------|----------------------|-----------------------|-------------------|-------------------|-------------------------|
| `laptop` | 4 vCPU / 16 GB | 1 | 65 | 32 | 45 | 6 | 6 | 6.0 GiB |
| `2vcpu` | 2 vCPU / 8 GB | 1 | 65 | 32 | 45 | 6 | 6 | 3.0 GiB |
| `4vcpu` | 4 vCPU / 16 GB | 2 | 66 | 33 | 45 | 6 | 6 | 6.0 GiB |
| `8vcpu` | 8 vCPU / 32 GB | 4 | 68 | 35 | 45 | 6 | 6 | 12.0 GiB |

How each column is derived:

- **Local-LLM slots** is the `llm-server-parallel` value the engine is launched
  with; the admission gate reads that number and never assumes more. A turn
  that cannot be admitted inside 20 s of waiting for chat, or 5 s for agent
  work, is refused with `local_llm_busy` instead of queuing without a bound.
  The table's slot preset is an operator decision per profile; a soak confirms
  it or replaces it.
- **Interactive turns admitted** is `slots + GB_LLM_QUEUE_INTERACTIVE`, and
  **agent calls admitted** is `max(slots - 1, 0) + GB_LLM_QUEUE_AGENT` — one
  slot is kept for chat whenever the engine offers more than one.
- **Tenant DB connections** is `GB_DB_MAX_CONNECTIONS −
  GB_DB_RESERVED_CONNECTIONS` (45). A cached pool holds a lease for its whole
  `max_size`, so one tenant's maximum footprint is its pool (5) plus its
  read-only stash (2): **6** tenants can be fully connected at once, and at most
  **9** pools fit the budget at full lease. `GB_DB_MAX_TENANT_POOLS` (24) is the
  cache ceiling, not the binding constraint; when the budget is exhausted the
  least-recently-used idle pool is evicted instead of opening a connection.
- **Grounding permits** is 6 concurrent object-store calls, each cut at its own
  6 s deadline and waiting at most 2 s for a permit. With every call at its
  deadline that is a floor of 60 gated calls per minute; the real rate follows
  the measured object-store latency.
- **Per-request heap budget** is 3/8 of the cgroup ceiling (the table assumes
  the container limit equals installed RAM; the server reads the real cgroup
  ceiling at boot). Imports and exports also have a per-class concurrency of 1
  or 2, so the peak is bounded by the class table in
  `botserver/crates/botcore/src/shared/memory_admission/`, not by the number of
  simultaneous users.

The expected first refusal, before any measurement, follows from the gate
sizes: on a single-slot profile it is the local engine (a burst queues behind
one generation), and on a multi-slot profile it is the tenant connection
budget. A soak replaces that expectation with the resource that actually failed
first. The numbered limit table, the soak recipe, the pass/fail thresholds and
the two telemetry routes to watch are in the
[operations reference](./README.md).

## How the gate works

The Rust `check-slo` binary in `scripts/botcheck` reads a metrics snapshot
(JSON, from a file or standard input), resolves each SLO from `ops/slo.yaml`,
and exits non-zero when a budget is breached:

```bash
CHECK='cargo run --locked --quiet --manifest-path scripts/botcheck/Cargo.toml --no-default-features --features tools --bin check-slo --'

# Validate a snapshot produced by a load run
$CHECK --snapshot /tmp/slo-snapshot.json

# Machine-readable output for a dashboard or a nightly report
$CHECK --snapshot /tmp/slo-snapshot.json --json

# Select one profile or class and require the expected IDs to be evaluated
$CHECK --snapshot /tmp/slo-snapshot.json --class api \
  --expect-id api_p95 --expect-id rest_p95
$CHECK --profile hotpath --snapshot target/slo/hotpath.json

# Regression gate: fail when a statistic grows more than 20 % over a baseline
$CHECK --snapshot /tmp/run.json --baseline perf/baselines/local-mock.json

# Prove the checker itself still fails closed
$CHECK --self-test
```

Selectors are validated against the declared `profile`/`class` values: an
unknown selector, an empty profile/class intersection, or a selection with no
measured values is an error, never a green run with zero checks. The JSON report
tracks `selected`, `evaluated`, `skipped` and `breached` separately, carries
`complete`/`completeness` (`complete`, `incomplete` or `empty`) plus
`selected_ids`/`evaluated_ids`/`skipped_ids`, and copies the snapshot's
`profile`, `source`, measurement time and provisional status into its
`snapshot` object. A missing optional metric is shown with its reason and
`incomplete` state; `--allow-missing` is diagnostic and still fails when every
selected metric is absent. The `cost_budgets` limits are enforced as failed
`budget` breaches for `cost.conversation_usd` and the `cost.tenant_day_usd` hard
quota, with a warning once the tenant day reaches `alert_at_pct`. Malformed JSON,
non-numeric metric values, malformed cost or pricing entries and unknown
selectors exit with an input error, distinct from a valid over-budget
measurement (which produces a failed comparison report). A regression comparison
requires a distinct candidate and a compatible baseline profile;
`perf/baselines/local-mock.json` is a provisional fixture for threshold
validation, not a measured regression reference.

CI runs the checker self-test, the committed baseline, the synthetic k6 adapter
pipeline, and the in-process hotpath snapshot on every pull request, asserting
the expected evaluated IDs and counts as well as the exit status. A breach fails
the build; a baseline may only be refreshed by a reviewed pull request that also
updates this page when a target changes.

## What a breach means

| Symptom | First place to look |
|---------|---------------------|
| First token over budget, full answer normal | prompt assembly, knowledge-base lookup, streaming chunk size |
| Full answer over budget, first token normal | provider tokens/second, retries, context size |
| REST p95 over budget | a handler doing synchronous I/O, missing index, cache miss storm |
| Turn error rate over budget | `turns_failed_total{phase}` — the phase label names the failing stage |
| Cost per conversation over budget | context growth (history limit), tool loops, a model change |
| Soak RSS or FD growth | a cache without eviction, a leaked connection pool, a task that never ends |

## Office large-file memory admission (#2530 / #2531)

The Office editors parse OOXML archives synchronously on the request path. A
small upload can expand into hundreds of megabytes of heap before any other cap
is checked again, so the shared guard in `botcore` bounds the blast radius of a
single request. Its machine-readable declaration lives in `ops/office-slo.yaml`
under `office_memory`, which `check-office-memory` reads; the
latency SLOs above are a separate table in `ops/slo.yaml`.

### Typed refusals

`AdmissionError` in
`botserver/crates/botcore/src/shared/memory_admission/error.rs` maps each refusal
reason to one stable status, code and catalog key:

| Condition | HTTP | Code | i18n key |
|-----------|------|------|----------|
| Upload over the per-class cap | 413 | `office_payload_too_large` | `office.admission.payload-too-large` |
| Estimated peak over the cgroup-derived budget | 507 | `office_memory_budget_exceeded` | `office.admission.memory-budget-exceeded` |
| No free permit in the class | 429 | `office_busy` | `office.admission.busy` |

The JSON body carries only `error`, `i18n_key`, `message`, `class` and the size
fields for that reason; a 429 also carries `Retry-After: 1`. `message` is the
English fallback — the locale catalogs for these keys are owned by a separate
i18n workstream and are not present in this slice. No document name, text or
tenant id enters the body. The gate emits a content-free structured event under
`gb.admission` (`office_request_rejected` with class, reason, requested bytes and
tenant label, and `office_request_finished` with class and duration).

### Cgroup-aware admission

Detection is one synchronous read on first use, never a watcher
(`CgroupMemory::detect`): cgroup v2 `memory.max` / `memory.current`, falling back
to v1 `memory.limit_in_bytes` / `memory.usage_in_bytes`. An absent, `max`, v1
sentinel or malformed control file yields a 1 GiB fallback instead of a panic.
The per-request peak-heap budget is three eighths of the ceiling with a 32 MiB
floor — a 4 GiB ceiling gives 1536 MiB, the 1 GiB fallback gives 384 MiB.
`MemoryAdmission` checks the fixed per-class upload cap and that budget before
handing out a RAII semaphore permit. Imports and exports run one job per class;
the rest queue and the queue depth is observable. Dropping a permit, including
on client disconnect, releases the slot. The same content-free snapshot
(`cgroup_limit_bytes`, `cgroup_source`, `cgroup_current_bytes`,
`request_budget_bytes`, `active[]`, `queued[]`, admitted and rejected totals) is
exposed as `admission` on `/health`, `/ready` and `/health?deep=1`.

The crate-local bridges are wired into the Docs and Sheets import, export and
JSON-save handlers. Slides has no bridge in this slice, so its corpus case
exercises the declaration and the checker, not an enforced route gate.

### Synthetic corpus and the RSS ceiling gate

`scripts/office_largefile_corpus.py` mints structurally OOXML-like DOCX, XLSX and
PPTX ZIPs at an exact requested size in the declared 5–100 MB range. It writes
only fixed synthetic markers and fixed-vocabulary placeholders — no document
text, tenant name or path — and emits a manifest with size, seed and SHA-256 so
a run can be reproduced.

The archives are byte-for-byte deterministic across operating systems. Members
are stored (`ZIP_STORED`) because deflate output depends on the zlib version;
`ZipInfo` uses a fixed 1980-01-01 timestamp and `create_system = 0` (DOS) because
the Python default is `3` on Unix and would change the central directory on
Windows; creator fields and permissions are fixed as well. The generator
self-test asserts that the same seed yields identical bytes and SHA-256, that a
different seed changes it, and that the ZIP metadata is host-OS independent.

`ops/office-slo.yaml` declares three acceptance cases (DOCX 25 MB, XLSX 25 MB,
PPTX 50 MB) with per-case peak-RSS ceilings of 900, 1200 and 1100 MiB on the
4 GiB reference cgroup, plus a 20-cycle soak policy: RSS returns within 10 % of
baseline, session caches grow by at most 16 MB, and structured events carry no
document content. In CI the `slo` job runs the generator self-test, the checker
self-test and `check-office-memory --check`. An invalid declaration, a
missing corpus case or a supplied snapshot over a ceiling fails closed. The
checker validates that the YAML declares a positive peak multiplier for each
kind; the values actually enforced live in `MemoryPolicy::from_ceiling` in
`botcore` and the two tables are not diffed by the gate. The checker does not
measure RSS itself — it evaluates a snapshot produced by a runtime run.

### Runtime evidence: UNVERIFIED

Without `--snapshot` the checker reports `declaration: PASS, runtime: UNVERIFIED`
and exits 0: the corpus table and ceilings are sound, but no RSS was measured.
The soak policy records `evidence: runtime-uat-required`. Peak RSS, the
20-cycle return-to-baseline check and the "works on a 4 GB cgroup" claim stay
UNVERIFIED until a measured snapshot (peak/baseline/return RSS, cycles,
session-cache growth and content-free event count) is supplied and enforced. No
runtime PASS is claimed for this slice.

## Related

- [Database Optimization](https://github.com/generalbots/botbook/blob/main/src/11-hardware-scaling/database-optimization.md) — indexes and query shapes
- [Sharding Architecture](https://github.com/generalbots/botbook/blob/main/src/11-hardware-scaling/sharding.md) — horizontal scaling and tenant placement
- [Monitoring app](https://github.com/generalbots/botbook/blob/main/src/07-user-interface/apps/monitoring.md) — the live panels
