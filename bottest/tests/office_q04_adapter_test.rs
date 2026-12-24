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
    "decoded_bytes",
    "open_latency_ms",
    "first_viewport_ms",
    "edit_latency_ms",
    "save_latency_ms",
    "cancellation_time_ms",
    "bytes_rewritten",
];

const ADAPTER_SOURCES: [&str; 8] = [
    "examples/office_q04_adapter.rs",
    "tools/officestress/q04_adapter/mod.rs",
    "tools/officestress/q04_adapter/args.rs",
    "tools/officestress/q04_adapter/metrics.rs",
    "tools/officestress/q04_adapter/probe.rs",
    "tools/officestress/q04_adapter/sample.rs",
    "tools/officestress/q04_adapter/docs.rs",
    "tools/officestress/q04_adapter/sheets.rs",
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
        "\"content\"",
        "\"text\"",
        "\"document\"",
        "\"body\"",
        "\"value\"",
        "\"cells\"",
        "\"rows\"",
        "\"payload\"",
        "\"data\"",
        "\"snippet\"",
        "\"raw\"",
        "\"html\"",
        "\"xml\"",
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
}
