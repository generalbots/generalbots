# Q04 Rust Office workload adapter (#4718)

Evidence-producing workload adapter for the `officestress-tools q04 --run` contract
from worker8 commit `b35540d7e6`. It exercises the existing Docs, Sheets and Slides
libraries over the fixture supplied by the harness and writes the seven numeric
sample fields to `{sample_file}`; the harness adds `peak_rss_bytes` and hardware
fields. No document text, fixture bytes or PII are written to the sample file.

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
missing. The reopen validation runs outside `save_latency_ms` and does not add an eighth field to the seven-field sample contract.
Timings are wall-clock milliseconds from `Instant`, rounded to 0.000001 ms.
The first-viewport and edit-latency phases warm up once and then time batches of
repeated deterministic operations spanning at least 5 ms, reporting the average
per operation so sub-millisecond work remains measurable above timer resolution.
The cancellation phase likewise averages repeated real cancellation cycles until
the measured time spans at least 5 ms.

Generated `officestress:` fixtures are intentionally OOXML-like rather than
full Word/PowerPoint documents. The adapter first uses the strict library open;
if that rejects a generated fixture, Slides retries its manifest relationship
normalisation and otherwise each app runs a bounded deterministic in-process
library workflow built from the fixture size: Docs and Sheets construct
synthetic inputs whose paragraph/row count is clamped to 8..512, and Slides
falls back to a minimal synthetic presentation. For the 25/50 MiB generated
large fixtures this means the fallback exercises the bounded synthetic path,
not parsing the full generated payload; the reported `decoded_bytes` is the
size actually produced by that path. The adapter never invents a timing or
writes a PASS verdict; a real library failure exits nonzero so the harness
stays `UNVERIFIED`.

## Authorized runner command

Build the example in the release profile once (not run in the offline coding
lane). The Q04 budgets target the production profile: the workspace dev profile
uses `opt-level = 0`, which distorts formula-heavy Sheets open times and is not
representative evidence.

```bash
cargo build --locked --release -p bottest --example office_q04_adapter
```

Then run from the repository root:

```bash
cargo run --locked --quiet --manifest-path scripts/botcheck/Cargo.toml --no-default-features --features tools --bin officestress-tools -- q04 --run \
  --workload-cmd 'target/release/examples/office_q04_adapter --app {app} --class {class} --fixture {fixture} --mode {mode} --iteration {iteration} --sample-file {sample_file}' \
  --report /tmp/opencode/officestress-q04/report.json
```

The harness materialises `officestress:` fixtures and creates
`/tmp/opencode/officestress-q04/samples/*.json` before each run. The adapter
accepts optional `--format`, `--fixture-id`, `--id` and `--fixture-bytes`
metadata placeholders if a runner template includes them.

## Sample contract

`{sample_file}` contains exactly these seven finite numeric keys. All five
latencies are non-negative and `decoded_bytes` / `bytes_rewritten` must be
positive for a non-empty workload:

```json
{
  "decoded_bytes": 0,
  "open_latency_ms": 0.0,
  "first_viewport_ms": 0.0,
  "edit_latency_ms": 0.0,
  "save_latency_ms": 0.0,
  "cancellation_time_ms": 0.0,
  "bytes_rewritten": 0
}
```

The example values above are placeholders in documentation only; the adapter
always emits measured values with positive byte counts and the harness rejects
zero byte counts as missing/unverified measurements. Content keys such as
`content`, `text`, `body`, `payload` or `data` are never written.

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
  provisional targets to ratify from observed run artifacts, not measurements.
  No latency, RSS or byte number is committed to the repository.
* **Cold/warm scope.** The harness materializes one fixture per workload and
  reuses that path for all samples. Each sample gets a fresh adapter process,
  but the harness does not clear the operating-system page cache between
  processes. Only the first access can be considered a first-access
  observation; later samples in the `cold` stage are not proven cold-cache
  runs. `warm` means a later fresh process reading the already-used fixture,
  not a warm in-process library session. Treat the report's cold/warm
  distinction as **UNVERIFIED for cache state** until an authorized runner
  provides a cache-control method or the protocol is revised. Do not ratify
  cold/warm budgets from the labels alone.
* **Large generated fixtures.** As noted above, strict open rejects the
  OOXML-like `officestress:` fixtures, so the bounded synthetic fallback is
  what gets measured for large classes. Large-class results therefore do not
  prove full 25/50 MiB payload parsing and should not be used to ratify those
  ceilings without either real large fixtures or an explicit scope decision.
* **Fresh-reader reopen.** Each adapter now reopens its saved/exported bytes
  with a fresh library reader and exits nonzero when the deterministic edit or
  decoded model is missing. The reopen check is outside `save_latency_ms` and
  does not add a separate reopen-latency metric to the seven-field sample
  contract.
* **Blocked app.** `project` remains out of scope in `blocked_scope` pending
  the A04/Q03 standalone MSPDI baseline fixture.
