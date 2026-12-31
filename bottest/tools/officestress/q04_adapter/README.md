# Q04 Rust Office workload adapter (#4718)

Evidence-producing workload adapter for the `officestress-tools q04 --run` contract
from worker8 commit `b35540d7e6`. It exercises the existing Docs, Sheets and Slides
libraries over the fixture supplied by the harness and writes the seven numeric
sample fields plus the boolean `fallback_used` provenance flag to
`{sample_file}`; the harness adds `peak_rss_bytes`, RSS provenance, fixture
hash/bytes, cache state and hardware/report provenance. No document text,
fixture bytes or PII are written to the sample file.

## Workloads

Each app is driven in-process through its public library surface:

| App | Open | First viewport | Edit | Save | Cancellation probe |
|-----|------|----------------|------|------|--------------------|
| Docs | `botdocs::storage::convert_docx_to_html` | semantic parse + page-1 bounded read | semantic `Operation::Replace` / `Insert` + render | `convert_html_to_docx` | bounded semantic viewport read |
| Sheets | `botsheet::storage::import_spreadsheet_bytes` | `xlsx_first_window::read_first_window` | deterministic cell edit | `produce_xlsx` (preserve, explicit regenerate fallback) | bounded first-window read |
| Slides | `botslides::pptx::load_pptx` | `ui::export_to_svg` on slide 1 | deterministic text edit | `pptx::export_pptx_with_original` | first-slide SVG render |

`decoded_bytes` is the decoded HTML/model size actually produced from the fixture.
`bytes_rewritten` is the byte length actually produced by the save/export step.
After the timed save, each adapter reopens the saved bytes from a fresh library
reader (`convert_docx_to_html` + semantic parse, `import_spreadsheet_bytes`,
`load_pptx`) and fails nonzero if the deterministic edit or decoded model is
missing. For Sheets, a saved package that exceeds the 25 MiB full-import cap is
cold-verified with the product large-file first-viewport reader instead (F1 edit
marker at `0,5`). The reopen validation runs outside `save_latency_ms` and does not add an eighth field to the seven numeric metric fields (the only extra sample key is the boolean `fallback_used` provenance flag).
Timings are wall-clock milliseconds from `Instant`, rounded to 0.000001 ms.
The first-viewport and edit-latency phases warm up once and then time batches of
repeated deterministic operations spanning at least 5 ms, reporting the average
per operation so sub-millisecond work remains measurable above timer resolution.
The cancellation phase likewise averages repeated real cancellation cycles until
the measured time spans at least 5 ms.

Generated `officestress:` fixtures are deterministic OOXML packages rather
than full Word/PowerPoint documents. The generated XLSX workbook uses an Excel-
safe worksheet name (at most 31 characters), binds its worksheet, shared
strings, tables, comments, drawings and charts through relationships, declares
the matching content types (including the seeded `corpus/filler.bin` filler
member as `application/octet-stream`), and keeps the exact target byte size.
The adapter first uses the strict library open; if that rejects a generated
fixture, Slides retries its manifest relationship normalisation and otherwise
each app runs a bounded deterministic in-process library workflow built from
the fixture size: Docs and Sheets construct synthetic inputs whose
paragraph/row count is clamped to 8..512, and Slides falls back to a minimal
synthetic presentation. When any fallback path runs the adapter sets
`fallback_used: true` in the sample file. In that case the reported
`decoded_bytes` is the size actually produced by the bounded synthetic path,
not the full generated payload. The harness gates any `fallback_used` case as
`UNVERIFIED`, never as full-payload PASS. Adapter failures name the step
(open/fallback/first_viewport/edit/save/reopen) so exit-code 2 diagnostics are
actionable. The runner captures a bounded workload stderr tail (8 KiB,
control-normalised, fixture diagnostics unredacted) in `observed.stderr_tail`
and appends it to the UNVERIFIED reason and errors when a workload exits
nonzero. The adapter never invents a timing or writes a verdict; a real
library failure exits nonzero so the harness stays `UNVERIFIED`.

## Authorized runner command

Build the example in the release profile once (not run in the offline coding
lane). The Q04 budgets target the production profile: the workspace dev profile
uses `opt-level = 0`, which distorts formula-heavy Sheets open times and is not
representative evidence.

```bash
cargo build --locked --release -p bottest --example office_q04_adapter
```

Then run from the repository root. Cold measurement is only marked
`verified-cold` when a cache-control command succeeds before each cold sample;
a non-root Linux example using `posix_fadvise(POSIX_FADV_DONTNEED)` is shown
below. Without it, cold samples are recorded as `cache_state: unverified` and
the gate refuses to ratify them:

```bash
sh -c 'sync; python3 -c "import os; f=open(os.environ[\"Q04_FIXTURE_PATH\"],\"rb\"); os.posix_fadvise(f.fileno(),0,0,os.POSIX_FADV_DONTNEED); f.close()"'

cargo run --locked --quiet --manifest-path scripts/botcheck/Cargo.toml --no-default-features --features tools --bin officestress-tools -- q04 --run \
  --cache-control-cmd 'sh -c "sync; python3 -c \"import os; f=open(os.environ[\"Q04_FIXTURE_PATH\"],\"rb\"); os.posix_fadvise(f.fileno(),0,0,os.POSIX_FADV_DONTNEED); f.close()\""' \
  --release-profile release \
  --baseline /tmp/opencode/officestress-q04/baseline.json \
  --workload-cmd 'target/release/examples/office_q04_adapter --app {app} --class {class} --fixture {fixture} --mode {mode} --iteration {iteration} --sample-file {sample_file}' \
  --report /tmp/opencode/officestress-q04/report.json
```

`q04 --gate` fails closed unless `--baseline` is supplied and the comparison is
`ENFORCED`. The harness materialises `officestress:` fixtures once per case,
verifies actual bytes equal the declared `fixture_bytes`, checks generated
fixtures stay within the 5..100 MiB corpus bounds, and creates
`/tmp/opencode/officestress-q04/samples/*.json` before each run. The adapter
accepts optional `--format`, `--fixture-id`, `--id` and `--fixture-bytes`
metadata placeholders if a runner template includes them. Reports record
`provenance.git_sha`, `provenance.release_profile`,
`provenance.cgroup_memory_limit_bytes` and `runner_identity_semantics`; per
sample they record `rss_source`, `baseline_rss_mb`, `return_rss_mb`,
`fixture_actual_bytes`, `fixture_sha256`, `fallback_used` and `cache_state`.

## Sample contract

`{sample_file}` contains these seven finite numeric keys plus the boolean
`fallback_used` provenance flag. All five latencies are non-negative and
`decoded_bytes` / `bytes_rewritten` must be positive for a non-empty workload:

```json
{
  "decoded_bytes": 0,
  "open_latency_ms": 0.0,
  "first_viewport_ms": 0.0,
  "edit_latency_ms": 0.0,
  "save_latency_ms": 0.0,
  "cancellation_time_ms": 0.0,
  "bytes_rewritten": 0,
  "fallback_used": false
}
```

The example values above are placeholders in documentation only; the adapter
always emits measured values with positive byte counts and the harness rejects
zero byte counts or a missing/non-boolean `fallback_used` as
missing/unverified measurements. Content keys such as `content`, `text`,
`body`, `payload` or `data` are never written. The harness validates the
generated fixture's actual bytes and SHA-256, and it reports the sleep/IO
`bytes_read` and allocator `peak_heap_bytes` metrics as explicitly
`UNVERIFIED` rather than PASS because they are not part of the schema v2
measurement contract.

## Files

| File | Role |
|------|------|
| `bottest/examples/office_q04_adapter.rs` | Cargo example entry point (`cargo build --release -p bottest --example office_q04_adapter`) |
| `bottest/tools/officestress/q04_adapter/mod.rs` | CLI orchestration and exit codes |
| `bottest/tools/officestress/q04_adapter/args.rs` | Harness placeholder argument parser |
| `bottest/tools/officestress/q04_adapter/metrics.rs` | Seven-field metrics model and validation |
| `bottest/tools/officestress/q04_adapter/probe.rs` | Cooperative cancellation measurement |
| `bottest/tools/officestress/q04_adapter/sample.rs` | Content-free sample JSON writer |
| `bottest/tools/officestress/q04_adapter/docs.rs`, `sheets.rs`, `slides.rs` | Library workload drivers |
| `bottest/tests/office_q04_adapter_test.rs` | Offline source/static contract tests |

## Verification boundary

The offline lane verifies source contracts only. Building the example, running
`q04 --run` on authorized hardware, collecting real `peak_rss_bytes`, and
comparing against a measured A02-protocol baseline remain runner/UAT work and
must stay `UNVERIFIED` until executed there. The opt-in
`.github/workflows/office-q04.yml` workflow measures `baseline_ref` and
`candidate_ref` sequentially on the same runner and enforces the baseline
comparison; unless that run produces matching hardware and `ENFORCED`
comparison evidence, the A02 comparison stays `UNVERIFIED`.

## Closure status and residual gaps (#4718)

* **Budgets are not ratified.** `ops/office-slo.yaml` keeps
  `office_q04.status: declared-pending-measurement`; the declared ceilings are
  provisional targets to ratify from observed run artifacts on authorized
  hardware, not measurements. No latency, RSS or byte number is committed to
  the repository.
* **Cold/warm cache control.** The harness materializes one fixture per
  workload and invokes `--cache-control-cmd` before each cold sample. Only a
  successful command records `cache_state: verified-cold`; no command or a
  failing command records `unverified`. Warm samples are always `unverified`
  for cache control. The gate refuses PASS unless every cold sample is
  `verified-cold`, so unproven cold results cannot ratify cold budgets.
* **Large generated fixtures.** The generator emits a structurally valid XLSX
  package (Excel-safe worksheet name, worksheet/sharedStrings/tables/comments/
  drawings/charts relationships, matching content types and a declared
  `corpus/filler.bin` member) so strict open parses the generated payload
  instead of relying on fallback. If strict parsing still rejects a generated
  fixture, the bounded synthetic fallback runs and the sample carries
  `fallback_used: true`; the harness records actual fixture bytes/SHA-256,
  rejects declared-byte mismatches or generated fixtures outside 5..100 MiB,
  and the gate returns `UNVERIFIED` (not full-payload PASS) for fallback cases.
  Ratifying large ceilings still requires non-fallback runs on authorized
  hardware or an explicit scope decision.
* **Unverified metrics.** `bytes_read` and `peak_heap_bytes` are not in the
  schema v2 metric contract; plan/report/gate mark them in
  `unverified_metrics` and the validator rejects attempts to smuggle them into
  a sample as measured. Browser main-thread long-task/INP responsiveness is
  deferred and not claimed by the in-process Rust harness (see
  `office_q04.browser_long_task` in `ops/office-slo.yaml`).
* **Gate integrity.** Schema v2 reports require provenance (`git_sha`,
  `release_profile`, cgroup memory limit, runner identity semantics) and
  per-sample RSS/cache/fixture provenance. `q04 --gate` fails closed unless a
  matching-hardware baseline is supplied and `comparison == ENFORCED`.
* **Fresh-reader reopen.** Each adapter now reopens its saved/exported bytes
  with a fresh library reader and exits nonzero when the deterministic edit or
  decoded model is missing. Saved Sheets packages within the 25 MiB import cap
  use full `import_spreadsheet_bytes` reopen verification; when a source-
  preserving save grows past that cap, Sheets cold-verifies through the product
  large-file path `read_first_window` over the first viewport and requires the
  deterministic edit marker at F1 (cell key `0,5`). The reopen check is outside
  `save_latency_ms` and does not add a separate reopen-latency metric to the
  seven-field sample contract.
* **Blocked app.** `project` remains out of scope in `blocked_scope` pending
  the A04/Q03 standalone MSPDI baseline fixture.
