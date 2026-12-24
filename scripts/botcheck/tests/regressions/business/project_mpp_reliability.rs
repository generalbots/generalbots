//! Offline Rust botcheck contract for #4265/#4266/#4267/#4268:
//! native MPP import wiring, honest save-copy capability, and zero-duration
//! milestone scheduling in Rust and the browser scheduler.

use std::fs;
use std::path::PathBuf;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .unwrap_or_else(|_| PathBuf::from("../.."))
}

fn read(rel: &str) -> String {
    let path = root().join(rel);
    fs::read_to_string(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
}

fn function_body<'a>(source: &'a str, start: &str, end: &str) -> &'a str {
    let begin = source
        .find(start)
        .unwrap_or_else(|| panic!("missing function start {start}"));
    let rest = &source[begin..];
    let finish = rest
        .find(end)
        .unwrap_or_else(|| panic!("missing function end {end}"));
    &rest[..finish]
}

#[test]
fn native_mpp_reader_is_declared_and_invoked() {
    let workspace = read("Cargo.toml");
    let crate_manifest = read("botserver/crates/botproject/Cargo.toml");
    let lock = read("Cargo.lock");
    let dispatcher = read("botserver/crates/botproject/src/import/import.rs");
    let import_mod = read("botserver/crates/botproject/src/import/mod.rs");
    let importer =
        read("botserver/crates/botproject/src/import/import_ms_project_mpp.rs");
    let plan = read("botserver/crates/botproject/src/import/mpp_plan.rs");
    let matrix = read("botserver/crates/botproject/src/import/mpp_support.rs");

    assert!(workspace.contains("alterion-mpp-parser = \"0.1.1\""));
    assert!(crate_manifest.contains("alterion-mpp-parser = { workspace = true }"));
    assert!(lock.contains("name = \"alterion-mpp-parser\""));
    assert!(lock.contains(
        "checksum = \"040109c4fed35c6d8e7cb8cb4160933fa2927b8f21631266853cd2377a67adfe\""
    ));
    assert!(lock.contains("\"cfb 0.14.0\""));

    assert!(import_mod.contains("mod mpp_plan;"));
    assert!(dispatcher.contains("ImportFormat::MsProjectMpp => self.import_ms_project_mpp"));
    assert!(importer.contains("alterion_mpp_parser::read_from"));
    assert!(importer.contains("CFB_SIGNATURE"));
    assert!(importer.contains("0xD0, 0xCF, 0x11, 0xE0"));
    assert!(importer.contains("CFB_HEADER_BYTES"));
    assert!(importer.contains("bytes.len() < CFB_HEADER_BYTES"));
    assert!(importer.contains("UnsupportedGeneration { found }"));
    assert!(importer.contains("PasswordProtected"));
    assert!(importer.contains("mpp_plan::plan_to_import_result"));
    assert!(importer.contains("Err(MPP_UNSUPPORTED_MESSAGE.to_string())"));

    let body = function_body(&importer, "fn import_ms_project_mpp", "fn import_json");
    assert!(!body.contains("Project {"), "no project before decode");
    assert!(!body.contains("import_data"), "importer never persists");
    assert!(!body.contains(".unwrap()"), "production importer is panic-free");
    assert!(!body.contains(".expect("), "production importer is panic-free");

    assert!(plan.contains("MPP_SUPPORTED_VERSIONS: &str = \"MPP14 (Microsoft Project 2010 and later)\""));
    assert!(plan.contains("MPP_UNSUPPORTED_FIELDS"));
    assert!(plan.contains("MPP_LOSSY_FIELDS"));
    assert!(plan.contains("task_uid_map"));
    assert!(plan.contains("resource_uid_map"));

    assert!(matrix.contains("id: \"MPP14\""));
    assert!(matrix.contains("status: \"supported\""));
    assert_eq!(matrix.matches("status: \"unsupported\"").count(), 6);
    assert_eq!(matrix.matches("write: false").count(), 7);
    assert!(matrix.contains("Save as Project XML"));
}

#[test]
fn native_mpp_entry_is_discoverable_and_ships_in_rust_checks() {
    let html = read("botui/ui/suite/project/project.html");
    let frontend = read("botui/ui/suite/project/project-import.js");

    assert!(html.contains("id=\"project-import-mpp-menu-btn\""));
    assert!(html.contains("data-i18n=\"project-import-mpp-action\""));
    assert!(html.contains("data-i18n-title=\"project-import-mpp-help\""));
    assert!(html.contains("accept=\".xml,.csv,.json\""));
    assert!(!html.contains("accept=\".xml,.csv,.json,.mpp\""));
    assert!(frontend.contains("function triggerMppImportPicker()"));
    assert!(frontend.contains("data-allow-mpp"));
    assert!(frontend.contains("projectImportMppVersion"));
    assert!(root()
        .join("scripts/botcheck/tests/regressions/business/batch_37/issue_3698_project_guard.rs")
        .is_file());
    assert!(root()
        .join("scripts/botcheck/tests/regressions/business/batch_37/issue_3699_project_reader.rs")
        .is_file());
}

#[test]
fn mpp_save_copy_is_explicit_and_never_maps_to_xml() {
    let handler = format!(
        "{}\n{}",
        read("botserver/crates/botproject/src/handlers/export_project.rs"),
        read("botserver/crates/botproject/src/handlers/export_project_mpp.rs")
    );
    let mpp = read("botserver/crates/botproject/src/export/mpp.rs");
    let frontend = read("botui/ui/suite/project/project-import.js");
    let html = read("botui/ui/suite/project/project.html");

    assert!(!handler.contains("\"xml\" | \"mpp\""));
    assert!(!handler.contains("if format.as_str() == \"mpp\" { \"xml\" }"));
    assert!(handler.contains("\"mpp\" =>"));
    assert!(handler.contains("MppWriteError::unsupported"));
    assert!(handler.contains("StatusCode::NOT_IMPLEMENTED"));
    assert!(handler.contains("format=capabilities"));
    assert!(handler.contains("mpp-preflight"));
    assert!(handler.contains("mpp-legacy-xml"));
    assert!(handler.contains("ms-project-xml-legacy-v1"));

    assert!(mpp.contains("pub const MPP_NATIVE_WRITE_VERIFIED: bool = false"));
    assert!(mpp.contains("MPP_SUPPORTED_WRITE_VERSIONS: &[&str] = &[]"));
    assert!(mpp.contains("\"save_mode\":") || mpp.contains("save_mode:"));
    assert!(mpp.contains("\"save_copy\""));
    assert!(mpp.contains("destructive_overwrite_allowed"));
    assert!(mpp.contains("source_bytes_preserved"));
    assert!(mpp.contains("unsupported_fields"));
    assert!(mpp.contains("task_links"));
    assert!(mpp.contains("ensure_destructive_overwrite_allowed"));
    assert!(mpp.contains("export_mpp_copy"));
    assert!(mpp.contains("unsupported_format"));
    assert!(mpp.contains("is_native_mpp_payload"));

    assert!(!frontend.contains("fmt === 'mpp' ? 'xml' : fmt"));
    assert!(frontend.contains("format=capabilities"));
    assert!(frontend.contains("format=mpp-preflight"));
    assert!(frontend.contains("project-export-mpp-unavailable"));
    assert!(frontend.contains("project-export-unsupported-fields"));
    assert!(frontend.contains("project-export-xml-action"));
    assert!(html.contains("id=\"project-export-notice\""));
}

#[test]
fn save_copy_labels_exist_in_every_locale() {
    for locale in [
        "en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN",
    ] {
        let catalog = read(&format!("botlib/locales/{locale}/ui-apps-runtime.ftl"));
        for key in [
            "project-export-mpp-unavailable",
            "project-export-xml-action",
            "project-export-unsupported-fields",
        ] {
            assert!(
                catalog.contains(&format!("{key} =")),
                "{locale} missing {key}"
            );
        }
    }
}

#[test]
fn zero_duration_milestones_are_handled_in_rust_and_browser_schedulers() {
    let rust = read("botserver/crates/botproject/src/analysis/schedule.rs");
    let js = read("botui/ui/suite/project/project-schedule.js");

    assert!(rust.contains("fn finish_offset(duration: u32) -> i64"));
    assert!(rust.contains("fn fs_start_offset(successor_duration: u32) -> i64"));
    assert!(rust.contains("successor_duration > 0"));
    assert!(rust.contains("duration.saturating_sub(1)"));
    assert!(rust.contains("if task.duration_days > 0"));
    assert!(rust.contains("return 0;"));
    assert!(!rust.contains("if task.is_milestone || matches!(task.task_type, TaskType::Milestone) {\n        return 1;"));
    assert!(rust.contains("fs_start_offset(succ_duration) + edge.lag"));
    assert!(rust.contains("-(fs_start_offset(succ_duration) + edge.lag)"));
    assert!(rust.contains("fs_start_offset(succ.duration) + edge.lag"));
    assert!(rust.contains("milestone_schedule_tests.rs"));

    assert!(js.contains("function finishOffset(duration)"));
    assert!(js.contains("function fsStartOffset(successorDuration)"));
    assert!(js.contains("return duration > 0 ? 1 : 0;"));
    assert!(js.contains("if (isMilestone(task)) return 0;"));
    assert!(!js.contains("if (isMilestone(task)) value = 1;"));
    assert!(!js.contains("if (isMilestone(task)) return 1;"));
    assert!(js.contains("fsStartOffset(succDuration) + edge.lag"));
    assert!(js.contains("-(fsStartOffset(succDuration) + edge.lag)"));
    assert!(js.contains("-(fsStartOffset(succ.duration) + edge.lag)"));

    let gantt = read("botui/ui/suite/project/project-gantt.js");
    assert!(gantt.contains("gantt-milestone"));

    let mpp_tests = read("botserver/crates/botproject/src/import/mpp_plan_tests.rs");
    assert!(mpp_tests.contains(
        "mpp_zero_duration_milestone_round_trip_keeps_gate_instants_durations_successor_and_report"
    ));
    let reference = read(
        "scripts/botcheck/tests/fixtures/issue_4268/ms_project_reference_plan.xml",
    );
    assert!(reference.contains("<Start>2026-09-04T14:00:00</Start>"));
    assert!(reference.contains("<Finish>2026-09-08T12:00:00</Finish>"));
    let report = read("botserver/crates/botproject/src/milestone_report.rs");
    assert!(report.contains("pub fn build_executive_milestone_report"));
    assert!(report.contains("pub fn export_executive_milestone_report_markdown"));
}

#[test]
fn native_import_builds_wbs_parents_in_preorder_and_uses_inclusive_fallback_finish() {
    let import = read("botserver/crates/botproject/src/import/import.rs");
    let plan = read("botserver/crates/botproject/src/import/mpp_plan.rs");

    assert!(import.contains("let mut stack: Vec<(u32, Uuid)> = Vec::new();"));
    assert!(import.contains(
        "while matches!(stack.last(), Some((stack_level, _)) if *stack_level >= level)"
    ));
    assert!(import.contains(
        "let parent = match task.parent_id {\n                Some(explicit) => Some(explicit),\n                None => stack.last().map(|(_, id)| *id),\n            };\n            task.parent_id = parent;"
    ));
    assert!(!import.contains("parent_map.insert(task.outline_level, task.id)"));

    assert!(plan.contains("duration_days.saturating_sub(1)"));
    assert!(!plan.contains("chrono::Duration::days(i64::from(duration_days))"));
}
