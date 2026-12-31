//! Offline source/static contract for the Q04 Rust Office workload adapter.
//!
//! The executable example needs an authorized runner with the office crates
//! built; this target verifies the committed source drives the existing
//! Docs/Sheets/Slides library workflows, emits exactly the seven sample fields
//! expected by `officestress-tools q04 --run`, and documents the exact runner
//! command without claiming live hardware evidence.

use std::fs;
use std::path::{Path, PathBuf};

const ADAPTER_ENTRY: &str = "examples/office_q04_adapter.rs";
const README: &str = "tools/officestress/q04_adapter/README.md";

const SAMPLE_FIELDS: [&str; 7] = [
    "decoded_bytes", "open_latency_ms", "first_viewport_ms", "edit_latency_ms",
    "save_latency_ms", "cancellation_time_ms", "bytes_rewritten",
];

const ADAPTER_SOURCES: [&str; 8] = [
    "examples/office_q04_adapter.rs", "tools/officestress/q04_adapter/mod.rs",
    "tools/officestress/q04_adapter/args.rs", "tools/officestress/q04_adapter/metrics.rs",
    "tools/officestress/q04_adapter/probe.rs", "tools/officestress/q04_adapter/sample.rs",
    "tools/officestress/q04_adapter/docs.rs", "tools/officestress/q04_adapter/sheets.rs",
];

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn read(relative: &str) -> String {
    let path = root().join(relative);
    fs::read_to_string(&path).unwrap_or_else(|error| panic!("read {}: {error}", path.display()))
}

#[test]
fn adapter_is_bounded_and_has_no_panic_primitives() {
    let mut files = ADAPTER_SOURCES.to_vec();
    files.push("tools/officestress/q04_adapter/slides.rs");
    for relative in files {
        let source = read(relative);
        let lines = source.lines().count();
        assert!(
            lines <= 450,
            "{relative} has {lines} lines, exceeding the 450-line limit"
        );
        for forbidden in [".unwrap(", ".expect(", "panic!", "todo!", "unimplemented!"] {
            assert!(
                !source.contains(forbidden),
                "{relative} contains forbidden panic/error primitive: {forbidden}"
            );
        }
    }
}

#[test]
fn sample_writer_emits_only_the_seven_q04_fields() {
    let sample = read("tools/officestress/q04_adapter/sample.rs");
    for field in SAMPLE_FIELDS {
        assert!(
            sample.contains(&format!("\"{field}\": metrics.{field}")),
            "sample writer lost field {field}"
        );
    }
    for forbidden in [
        "\"content\"", "\"text\"", "\"document\"", "\"body\"", "\"value\"", "\"cells\"",
        "\"rows\"", "\"payload\"", "\"data\"", "\"snippet\"", "\"raw\"", "\"html\"", "\"xml\"",
    ] {
        assert!(
            !sample.contains(forbidden),
            "sample writer must not emit content/PII key {forbidden}"
        );
    }
    let metrics = read("tools/officestress/q04_adapter/metrics.rs");
    for field in SAMPLE_FIELDS {
        assert!(
            sample.contains(field) && metrics.contains(field),
            "sample/metrics contract lost field {field}"
        );
    }
    assert!(
        sample.contains("\"fallback_used\": metrics.fallback_used")
            && metrics.contains("pub fallback_used: bool"),
        "sample/metrics contract lost fallback_used provenance flag"
    );
    assert!(
        !metrics.contains("peak_rss_bytes"),
        "peak_rss_bytes must remain owned by the q04 harness, not this adapter"
    );
    assert!(
        sample.contains("cancellation_time_ms")
            && sample.contains("bytes_rewritten"),
        "required Q04 sample fields are missing"
    );
}

#[test]
fn adapter_drives_existing_docs_sheets_and_slides_library_workflows() {
    let docs = read("tools/officestress/q04_adapter/docs.rs");
    for marker in [
        "botdocs::storage::{convert_docx_to_html, convert_html_to_docx}",
        "botdocs::semantic",
        "parse(&html)",
        "read_blocks(",
        "patch(&document, 1, 1, &operations)",
        "convert_html_to_docx",
        "verify_saved_reopen(&saved)",
        "convert_docx_to_html(saved)",
        "cold reopen lost the deterministic edit",
        "measure_cancellation",
    ] {
        assert!(docs.contains(marker), "Docs workload lost marker: {marker}");
    }
    let sheets = read("tools/officestress/q04_adapter/sheets.rs");
    for marker in [
        "botsheet::storage::xlsx_first_window::{read_first_window, XlsxWindowRange}",
        "import_spreadsheet_bytes",
        "XlsxWindowRange::first_viewport()",
        "produce_xlsx(&sheet)",
        "convert_to_xlsx",
        "verify_saved_reopen(&saved)",
        "import_spreadsheet_bytes(saved", "verify_saved_reopen_first_window", "read_first_window(saved",
        "25 * 1024 * 1024", "first_window lost the deterministic edit", "cold reopen lost the deterministic edit",
        "measure_cancellation",
    ] {
        assert!(
            sheets.contains(marker),
            "Sheets workload lost marker: {marker}"
        );
    }
    let slides = read("tools/officestress/q04_adapter/slides.rs");
    for marker in [
        "botslides::pptx::{export_pptx_with_original, export_to_pptx, load_pptx}",
        "botslides::ui::export_to_svg",
        "export_to_svg(first_slide, 1280, 720)",
        "export_pptx_with_original(&presentation",
        "rewrite_package",
        "verify_saved_reopen(&saved)",
        "load_pptx(saved)",
        "cold reopen lost the deterministic edit",
        "measure_cancellation",
    ] {
        assert!(
            slides.contains(marker),
            "Slides workload lost marker: {marker}"
        );
    }
    let probe = read("tools/officestress/q04_adapter/probe.rs");
    for marker in [
        "AtomicBool",
        "Ordering::Release",
        "Ordering::Acquire",
        "std::thread::Builder",
        "measure_cancellation",
    ] {
        assert!(probe.contains(marker), "cancellation probe lost: {marker}");
    }
}

fn parse_q04_fixture_rows(
    slo: &str,
) -> (Vec<(String, String, u64)>, Vec<String>) {
    let mut rows: Vec<(String, String, u64)> = Vec::new();
    let mut errors: Vec<String> = Vec::new();
    let mut in_block = false;
    let mut in_workloads = false;
    let mut id: Option<String> = None;
    let mut fixture: Option<String> = None;
    let mut fixture_bytes: Option<u64> = None;
    for line in slo.lines() {
        if line.trim() == "office_q04:" {
            in_block = true;
            continue;
        }
        if !in_block {
            continue;
        }
        if !line.trim().is_empty() && !line.starts_with(' ') {
            break;
        }
        let trimmed = line.trim();
        if trimmed == "workloads:" {
            in_workloads = true;
            continue;
        }
        if !in_workloads {
            continue;
        }
        if let Some(value) = trimmed.strip_prefix("- id:") {
            if let Some(previous) = id.take() {
                match (fixture.take(), fixture_bytes.take()) {
                    (Some(path), Some(bytes)) => rows.push((previous, path, bytes)),
                    _ => errors.push(format!(
                        "Q04 workload {previous} is missing fixture or fixture_bytes"
                    )),
                }
            }
            id = Some(value.trim().to_string());
            fixture = None;
            fixture_bytes = None;
        } else if let Some(value) = trimmed.strip_prefix("fixture:") {
            fixture = Some(value.trim().to_string());
        } else if let Some(value) = trimmed.strip_prefix("fixture_bytes:") {
            match value.trim().parse::<u64>() {
                Ok(parsed) => fixture_bytes = Some(parsed),
                Err(_) => errors.push(format!(
                    "Q04 workload {} has invalid fixture_bytes '{}'",
                    id.as_deref().unwrap_or("-"),
                    value.trim()
                )),
            }
        }
    }
    if let Some(previous) = id.take() {
        match (fixture.take(), fixture_bytes.take()) {
            (Some(path), Some(bytes)) => rows.push((previous, path, bytes)),
            _ => errors.push(format!(
                "Q04 workload {previous} is missing fixture or fixture_bytes"
            )),
        }
    }
    (rows, errors)
}

#[test]
fn q04_declared_fixture_matrix_matches_bundled_bytes_and_large_spec() {
    let slo = read("../ops/office-slo.yaml");
    let (rows, mut errors) = parse_q04_fixture_rows(&slo);
    if rows.len() != 9 {
        errors.push(format!("expected 9 Q04 workloads, found {}", rows.len()));
    }
    let repo = root().join("..");
    for (id, fixture, declared_bytes) in &rows {
        if fixture.starts_with("officestress:") {
            if !matches!(
                id.as_str(),
                "docs-large" | "sheets-large" | "slides-large"
            ) {
                errors.push(format!("unexpected generated Q04 workload {id}"));
            }
            if *declared_bytes < 5 * 1024 * 1024 || *declared_bytes > 100 * 1024 * 1024 {
                errors.push(format!(
                    "generated Q04 fixture {id} must declare a size within the 5..100 MiB corpus bounds"
                ));
            }
            continue;
        }
        let path = repo.join(fixture);
        match fs::metadata(&path) {
            Ok(metadata) if metadata.len() == *declared_bytes => {}
            Ok(metadata) => errors.push(format!(
                "Q04 fixture {id} at {} has {} bytes, declared {declared_bytes}",
                path.display(),
                metadata.len()
            )),
            Err(error) => errors.push(format!(
                "Q04 fixture {id} missing at {}: {error}",
                path.display()
            )),
        }
    }
    for required in [
        "docs-small",
        "docs-typical",
        "docs-large",
        "sheets-small",
        "sheets-typical",
        "sheets-large",
        "slides-small",
        "slides-typical",
        "slides-large",
    ] {
        if !rows.iter().any(|(id, _, _)| id == required) {
            errors.push(format!("Q04 fixture matrix is missing workload {required}"));
        }
    }
    assert!(
        errors.is_empty(),
        "Q04 fixture matrix is invalid: {errors:?}"
    );
}

#[test]
fn adapter_reopen_proof_is_shared_and_documented() {
    let metrics = read("tools/officestress/q04_adapter/metrics.rs");
    assert!(
        metrics.contains("pub(crate) const EDIT_MARKER: &str = \"q04 deterministic edit\";"),
        "Q04 adapter must share one deterministic edit marker"
    );
    let readme = read(README);
    for marker in [
        "fresh library",
        "fails nonzero",
        "reopen validation", "does not add an eighth field", "25 MiB", "first-viewport", "F1",
        "read_first_window",
    ] {
        assert!(
            readme.contains(marker),
            "Q04 adapter README lost reopen-proof marker: {marker}"
        );
    }
}

#[test]
fn adapter_cli_and_docs_match_the_q04_runner_contract() {
    let args = read("tools/officestress/q04_adapter/args.rs");
    for flag in [
        "--app",
        "--class",
        "--fixture",
        "--mode",
        "--iteration",
        "--sample-file",
    ] {
        assert!(args.contains(flag), "adapter CLI is missing {flag}");
    }
    assert!(args.contains("--format"), "adapter should tolerate harness metadata");
    let entry = read(ADAPTER_ENTRY);
    assert!(entry.contains("tools/officestress/q04_adapter/mod.rs"));
    assert!(entry.contains("q04_adapter::run"));
    let readme = read(README);
    for marker in [
        "cargo build --locked --release -p bottest --example office_q04_adapter",
        "officestress-tools -- q04 --run",
        "--workload-cmd 'target/release/examples/office_q04_adapter --app {app} --class {class} --fixture {fixture} --mode {mode} --iteration {iteration} --sample-file {sample_file}'",
        "peak_rss_bytes",
        "UNVERIFIED",
        "No document text",
    ] {
        assert!(readme.contains(marker), "adapter README lost marker: {marker}");
    }
    let workflow = read("../.github/workflows/office-q04.yml");
    for marker in [
        "cargo build --locked --release -p bottest --example office_q04_adapter",
        "test -x target/release/examples/office_q04_adapter",
        "--workload-cmd 'target/release/examples/office_q04_adapter --app {app}",
        "--cache-control-cmd",
        "--release-profile release",
        "posix_fadvise",
    ] {
        assert!(
            workflow.contains(marker),
            "Q04 measurement workflow lost release-profile marker: {marker}"
        );
    }
    assert!(
        !workflow.contains("target/debug/examples/office_q04_adapter"),
        "Q04 measurement workflow must not measure the unoptimized debug adapter"
    );
    for field in SAMPLE_FIELDS {
        assert!(
            readme.contains(field),
            "adapter README does not document sample field {field}"
        );
    }
    assert!(
        !readme.contains("verdict=PASS") && !readme.contains("live proof complete"),
        "adapter docs must not claim hardware/live proof"
    );
    for marker in [
        "fallback_used",
        "--cache-control-cmd",
        "verified-cold",
        "unverified_metrics",
        "bytes_read",
        "peak_heap_bytes",
        "browser_long_task",
        "fails closed unless",
    ] {
        assert!(
            readme.contains(marker),
            "adapter README lost honest provenance/cache marker: {marker}"
        );
    }
}

#[test]
fn q04_declaration_marks_cache_control_unverified_metrics_and_browser_long_task() {
    let slo = read("../ops/office-slo.yaml");
    for marker in [
        "status: declared-pending-measurement",
        "unverified_metrics: [bytes_read, peak_heap_bytes]",
        "cache_control:",
        "verified_cold_state: verified-cold",
        "unverified_state: unverified",
        "gate_requires_verified_cold: true",
        "generated_min_mib: 5",
        "generated_max_mib: 100",
        "browser_long_task:",
        "status: deferred",
        "measured_by_q04: false",
    ] {
        assert!(
            slo.contains(marker),
            "Q04 declaration lost honesty marker: {marker}"
        );
    }
    let q04 = read("../scripts/botcheck/src/bin/officestress_tools/q04.rs");
    for marker in [
        "pub const SCHEMA: i64 = 2;",
        "UNVERIFIED_METRICS",
        "CACHE_CONTROL_VERIFIED_COLD",
        "CACHE_CONTROL_UNVERIFIED",
        "GENERATED_FIXTURE_MIN_BYTES",
        "GENERATED_FIXTURE_MAX_BYTES",
    ] {
        assert!(q04.contains(marker), "Q04 schema v2 lost marker: {marker}");
    }
    let ci = read("../.github/workflows/ci.yml");
    for marker in [
        "officestress-tools -- q04 --self-test",
        "officestress-tools -- q04 --plan",
    ] {
        assert!(
            ci.contains(marker),
            "office-fidelity CI job lost offline Q04 marker: {marker}"
        );
    }
}
#[test]
fn q04_stderr_capture_adapter_context_and_xlsx_structure_are_pinned() {
    let runner = read("../scripts/botcheck/src/bin/officestress_tools/runner.rs");
    for marker in ["STDERR_TAIL_MAX_BYTES", "read_bounded_tail", "format_stderr_tail", "stderr_tail"] {
        assert!(runner.contains(marker), "runner lost bounded stderr marker: {marker}");
    }
    assert!(!runner.contains("stderr(Stdio::null())"), "runner must capture workload stderr");
    let q04_runner = read("../scripts/botcheck/src/bin/officestress_tools/q04_runner.rs");
    for marker in ["stderr_tail", "stderr tail: {tail}", "workload exited with code {exit_code}"] { assert!(q04_runner.contains(marker), "q04_runner lost stderr diagnostic: {marker}"); }
    let sheets = read("tools/officestress/q04_adapter/sheets.rs");
    for marker in ["sheets open failed", "sheets fallback package failed", "sheets fallback open failed",
        "sheets first_viewport failed", "sheets edit failed", "sheets save failed",
        "sheets cold reopen failed", "sheets cold reopen lost the deterministic edit"] {
        assert!(sheets.contains(marker), "sheets adapter lost step context: {marker}");
    }
    let builders = read("../scripts/botcheck/src/bin/officestress_tools/builders.rs");
    for marker in ["pub const XLSX_SHEET_NAME", "relationships_with_root", "rels_type(root_type)",
        "spreadsheetml.sharedStrings+xml", "spreadsheetml.table+xml",
        "spreadsheetml.comments+xml", "drawingml.chart+xml"] {
        assert!(builders.contains(marker), "xlsx builder lost structure marker: {marker}");
    }
    assert!(!builders.contains("<sheet name=\"{MARKER}\""), "sheet name must fit Excel 31-char limit");
    let generator = read("../scripts/botcheck/src/bin/officestress_tools/generator.rs");
    for marker in ["xlsx: sheet name follows Excel 31-char rules",
        "xlsx: workbook relationships bind every generated part",
        "xlsx: content types declare generated parts and filler",
        "xlsx: filler member retained for exact target size"] {
        assert!(generator.contains(marker), "generator self-test lost xlsx check: {marker}");
    }
}
