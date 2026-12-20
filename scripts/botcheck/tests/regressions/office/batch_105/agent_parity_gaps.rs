use super::support::{
    absent, between, find_index, read, repo_root, require_file, require_text,
};
use regex::Regex;
use std::fs;
use std::path::Path;

const COMMANDS_DIR: &str = "botserver/src/apps/commands";
const SLIDES_TABLE: &str =
    "botserver/src/apps/commands/app_commands_extra/table/sheet_slides_and_canvas.rs";
const CREATE_UTIL: &str =
    "botserver/src/apps/commands/app_commands_extra/table/office_create_and_utilities.rs";
const REVIEW_OPS: &str =
    "botserver/src/apps/commands/app_commands_extra/table/office_review_ops.rs";
const PARITY_TESTS: &str =
    "botserver/src/apps/commands/app_commands_extra/table/office_parity_tests.rs";
const NATIVE_TOOLS: &str = "botserver/src/core/bot/pipeline/native_tools/mod.rs";
const AGENT_TURN: &str = "botserver/src/core/bot/pipeline/agent_turn.rs";
const CONSENT_GATE: &str = "botserver/src/core/bot/consent_gate.rs";
const CONSENT_CARD: &str = "botui/ui/suite/chat/modules/40_consent_cards.js";
const CI: &str = ".github/workflows/ci.yml";

fn walk(repo: &Path, dir: &Path, found: &mut Vec<String>) {
    let mut entries = Vec::new();
    let reader = match fs::read_dir(dir) {
        Ok(reader) => reader,
        Err(error) => {
            assert!(false, "{}: {error}", dir.display());
            return;
        }
    };
    for entry in reader {
        match entry {
            Ok(item) => entries.push(item),
            Err(error) => assert!(false, "{}: {error}", dir.display()),
        }
    }
    entries.sort_by(|a, b| a.file_name().cmp(&b.file_name()));
    for entry in entries {
        let path = entry.path();
        let file_type = match entry.file_type() {
            Ok(kind) => kind,
            Err(error) => {
                assert!(false, "{}: {error}", path.display());
                continue;
            }
        };
        if file_type.is_dir() {
            walk(repo, &path, found);
        } else {
            let name = entry.file_name().to_string_lossy().to_string();
            if name.ends_with(".rs") {
                if let Ok(rel) = path.strip_prefix(repo) {
                    found.push(rel.to_string_lossy().replace('\\', "/"));
                }
            }
        }
    }
}

fn rust_sources(rel_dir: &str) -> Vec<String> {
    let root = repo_root();
    let start = root.join(rel_dir);
    let mut found = Vec::new();
    walk(&root, &start, &mut found);
    found
}

fn catalog_names(rel_dir: &str) -> Vec<(String, String)> {
    let declared = match Regex::new(r#"\bcmd\(\s*"[^"]+",\s*"([^"]+)""#) {
        Ok(rx) => rx,
        Err(error) => {
            assert!(false, "bad cmd regex: {error}");
            return Vec::new();
        }
    };
    let bound = match Regex::new(r#"\bbind\(\s*"[^"]+",\s*"([^"]+)""#) {
        Ok(rx) => rx,
        Err(error) => {
            assert!(false, "bad bind regex: {error}");
            return Vec::new();
        }
    };
    let mut names = Vec::new();
    for rel_path in rust_sources(rel_dir) {
        let src = read(&rel_path);
        for re in [&declared, &bound] {
            for caps in re.captures_iter(&src) {
                if let Some(found) = caps.get(1) {
                    names.push((found.as_str().to_string(), rel_path.clone()));
                }
            }
        }
    }
    names
}

#[test]
fn no_vm_backed_deck_builder_verb_or_tool_exists() {
    require_file(SLIDES_TABLE, r#""slides.element.add""#, "slides element-add verb is shipped");
    require_file(SLIDES_TABLE, r#""slides.theme.set""#, "slides theme verb is shipped");
    require_file(CREATE_UTIL, r#""sheet.chart.create""#, "sheet chart verb is shipped");
    require_file(
        REVIEW_OPS,
        r#""docs.track_changes.list""#,
        "Docs track-changes verbs are shipped",
    );
    require_file(NATIVE_TOOLS, "pub async fn try_run(", "native tool dispatch is shipped");
    require_file(
        NATIVE_TOOLS,
        r#"if name == "terminal_run" || name == "vm_exec" {"#,
        "the only workspace native tools are shipped",
    );
    require_file(
        AGENT_TURN,
        "pub const DISABLED_MESSAGE: &str =",
        "VM-off message is shipped",
    );

    let verbs = catalog_names(COMMANDS_DIR);
    assert!(!verbs.is_empty(), "catalog scan is not vacuous");
    let builder_rx = match Regex::new("(?i)deck|build") {
        Ok(rx) => rx,
        Err(error) => {
            assert!(false, "bad deck regex: {error}");
            return;
        }
    };
    let builder: Vec<&(String, String)> = verbs
        .iter()
        .filter(|entry| builder_rx.is_match(&entry.0))
        .collect();
    assert_eq!(builder.len(), 0, "no catalog verb may build a whole deck");

    let dispatch = between(NATIVE_TOOLS, "pub async fn try_run(", "pub(super) async fn send(");
    absent(
        &dispatch,
        &["deck", "deck_build", "build_deck", "slides.build"],
        "VM-backed deck tool in the native dispatch",
    );

    require_file(
        AGENT_TURN,
        "The VM is switched off for this conversation. Turn on Agent (VM) in the chat controls to run commands or generate files.",
        "the VM gate still requires a UI click",
    );
}

#[test]
fn anchored_comment_add_has_no_review_request_verb_or_reviewer_notification() {
    require_file(REVIEW_OPS, r#""docs.comment.add""#, "anchored comment verb is shipped");
    require_file(REVIEW_OPS, r#""position""#, "comment anchors to a character offset");
    require_file(REVIEW_OPS, r#""length""#, "comment anchors to a character range");

    let names = catalog_names(COMMANDS_DIR);
    assert!(!names.is_empty(), "catalog scan is not vacuous");
    let review_verb = match Regex::new(
        r"(?i)\bnotify\b|notification|request_review|review_request|reviewer|\bmention\b|assignee|assigned_to|(^|\.)review(\.|$)",
    ) {
        Ok(rx) => rx,
        Err(error) => {
            assert!(false, "bad review regex: {error}");
            return;
        }
    };
    // `tasks.deadline.eta.review` accepts or rejects a human task owner's
    // proposed ETA; it is not a comment review request or reviewer notice.
    let hits: Vec<&(String, String)> = names
        .iter()
        .filter(|entry| review_verb.is_match(&entry.0))
        .filter(|entry| entry.0 != "tasks.deadline.eta.review")
        .collect();
    assert_eq!(
        hits.len(),
        0,
        "no catalog verb requests review or notifies a reviewer"
    );

    let add = between(REVIEW_OPS, r#""docs.comment.add","#, "    cmd(");
    absent(
        &add,
        &[
            "reviewer",
            "notify",
            "notification",
            "mention",
            "assignee",
            "assigned_to",
            "request_review",
            "review_request",
        ],
        "reviewer field on docs.comment.add",
    );
}

#[test]
fn destructive_consent_uses_explicit_confirm_cancel_gate() {
    require_file(CONSENT_GATE, "pub fn marker_content(", "marker renderer is shipped");
    require_file(
        CONSENT_GATE,
        r#"payload["preview"] = preview;"#,
        "marker carries a bounded preview",
    );
    require_file(
        CONSENT_GATE,
        r#"payload["confirm_required"] = serde_json::json!(true);"#,
        "destructive marker flags the confirm gate",
    );
    require_file(
        CONSENT_GATE,
        "destructive_confirm_required(",
        "class-scoped gate predicate is shipped",
    );
    require_file(
        CONSENT_CARD,
        "function buildPreview(preview)",
        "card preview renderer is shipped",
    );
    require_file(
        CONSENT_CARD,
        "gb-consent-confirm-gate",
        "card marks the confirm gate for UAT",
    );
    require_file(
        CONSENT_CARD,
        r#""action-confirm""#,
        "confirm button uses the i18n key",
    );
    require_file(
        CONSENT_CARD,
        r#""action-cancel""#,
        "cancel button uses the i18n key",
    );

    let gate = between(CONSENT_CARD, "function isConfirmGate(r)", "function buildCard(");
    require_text(&gate, r#""delete""#, "confirm gate is scoped to the delete class");
    require_text(&gate, "confirm_required", "gate reads the marker flag");
}

#[test]
fn toolbar_parity_is_hand_maintained_with_non_blocking_ci_gate() {
    require_file(
        PARITY_TESTS,
        "const EXPECTED: &[(&str, &str, &str, &str)] = &[",
        "hand-maintained snapshot is shipped",
    );
    require_file(
        PARITY_TESTS,
        "fn office_review_verbs_are_registered_with_stable_names_and_paths()",
        "snapshot test is shipped",
    );
    require_file(
        PARITY_TESTS,
        "fn office_review_summaries_carry_scope_confirmation_and_undo()",
        "summary test is shipped",
    );
    require_file(
        PARITY_TESTS,
        "fn destructive_office_review_verbs_require_confirmation()",
        "destructive test is shipped",
    );
    require_file(
        CI,
        "--bin check-office-toolbar-parity -- --self-test",
        "toolbar guard step is shipped",
    );
    require_file(
        CI,
        "cargo test -p botserver --bin botserver",
        "Rust unit-test step is shipped",
    );

    absent(
        &read(PARITY_TESTS),
        &[
            "data-verb",
            "data-action",
            "scan_toolbar",
            "botui/ui/suite",
            "rglob",
            "read_dir",
            "include_str!",
        ],
        "toolbar action enumeration in office_parity_tests.rs",
    );

    let ci = read(CI);
    let step_start = find_index(
        &ci,
        r#"- name: "Guard: office toolbar action -> catalog verb parity (#2448)""#,
        "toolbar parity CI step",
    );
    let step_tail = match ci.get(step_start..) {
        Some(part) => part,
        None => "",
    };
    let step_end = step_start + find_index(step_tail, "# #2459 —", "toolbar parity CI step end");
    let step = match ci.get(step_start..step_end) {
        Some(part) => part,
        None => "",
    };
    assert!(!step.is_empty(), "toolbar parity CI step span is empty");
    require_text(
        step,
        "continue-on-error: true",
        "toolbar parity must still be non-blocking in CI",
    );

    let unit_start = find_index(&ci, "  unit-tests:", "unit-tests job");
    let unit_tail = match ci.get(unit_start..) {
        Some(part) => part,
        None => "",
    };
    let unit_end = unit_start + find_index(unit_tail, "  # #2074 —", "unit-tests job end");
    let unit = match ci.get(unit_start..unit_end) {
        Some(part) => part,
        None => "",
    };
    assert!(!unit.is_empty(), "unit-tests job span is empty");
    require_text(
        unit,
        r#"if: ${{ github.server_url == 'https://github.com' }}"#,
        "Rust unit tests must still be skipped outside github.com CI",
    );
}
