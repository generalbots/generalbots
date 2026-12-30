//! Port of scripts/tests/test_vibe5_browser_free_contracts.py.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use std::process::{Command, ExitCode};

#[derive(Debug, Clone, Copy)]
pub struct ContractCheck {
    pub label: &'static str,
    pub rel: &'static str,
    pub needles: &'static [&'static str],
}

fn c(label: &'static str, rel: &'static str, needles: &'static [&'static str]) -> ContractCheck {
    ContractCheck { label, rel, needles }
}

const PPTX_IMPORT: &str = "botserver/crates/botslides/src/pptx/import.rs";
const PPTX_TESTS: &str = "botserver/crates/botslides/src/pptx/themed_divider_tests.rs";
const PROJECT_STATE: &str = "botui/ui/suite/project/project-state_b.js";
const EDITOR_SAVE: &str = "botui/ui/suite/editor/modules/05_editor_save.js";
const GIT_COMMIT: &str = "botui/ui/suite/vibe/dialog-git/03_commit.js";
const GIT_DATA: &str = "botui/ui/suite/vibe/dialog-git/04_data.js";
const VIBE_NEW_PROJECT: &str = "botui/ui/suite/vibe/vibe-new-project.js";
const VIBE_POLLING: &str = "botui/ui/suite/vibe/run/03_polling.js";
const VIBE_CONTEXT: &str = "botui/ui/suite/vibe/vibe-run-context.js";
const EDITOR_CHANGES: &str = "botui/ui/suite/editor/modules/04_editor_changes.js";
const VIBE_METRICS: &str = "botui/ui/suite/vibe/vibe-metrics.js";
const VIBE_WINDOWS: &str = "botui/ui/suite/vibe/vibe-windows.js";
const API_HELPERS: &str = "botui/ui/suite/vibe/agents/01_api_helpers.js";
const WINDOW_CHROME: &str = "botui/ui/suite/js/window-manager/03_window_chrome.js";
const WINDOW_DOT: &str = "botui/ui/suite/css/desktop/windows-partials/02_window-dot.css";
const WINDOW_CORE: &str = "botui/ui/suite/js/window-manager/02_class_core.js";
const ENTITY_CHAT: &str = "botui/ui/suite/js/entity-chat.js";
const PLUGINS: &str = "botui/ui/suite/plugins/plugins-workflow.js";
const TABLE_CORE: &str = "botui/ui/suite/vision/modules/22_table_review_core.js";
const TABLE_UI: &str = "botui/ui/suite/vision/modules/22_table_review.js";
const COMPARE: &str = "botui/ui/suite/vision/modules/23_compare_scans.js";
const VISION_HTML: &str = "botui/ui/suite/vision/vision.html";
const TIMER: &str = "botui/ui/suite/timer/timer.js";
const IMAGE_TO_VIDEO: &str = "botui/ui/suite/video/modules/10_image_to_video.js";
const KPIS: &str = "botui/ui/suite/analytics/analytics-kpis.js";
const BROWSER_INLINE: &str = "botui/ui/suite/browser/browser-inline.js";
const READINESS: &str = "botserver/src/main_module/readiness.rs";
const AUTH_FULLSCREEN: &str = "botui/ui/suite/desktop-inline/04_auth_fullscreen_a.js";

/// Port of CHECKS from the Python source (issue -> ordered checks).
pub fn checks() -> BTreeMap<u32, Vec<ContractCheck>> {
    let mut map = BTreeMap::new();
    map.insert(3812, vec![
        c("PPTX import keeps the authored rotation", PPTX_IMPORT, &["rotation: frame.rotation"]),
        c("PPTX import keeps the preset shape", PPTX_IMPORT, &["shape_type_from_preset"]),
        c("PPTX import resolves the deck theme", PPTX_IMPORT, &["ThemeColors::load"]),
        c("thin-divider regression covers extent, rotation, preset, theme and alpha", PPTX_TESTS, &["DIVIDER_CY_EMU", "rotation", "preset", "alpha", "accent1"]),
    ]);
    map.insert(3899, vec![
        c("dependency lag submits the parsed number", PROJECT_STATE, &["lag_days: lagDays"]),
        c("dependency lag uses valueAsNumber", PROJECT_STATE, &["valueAsNumber"]),
        c("fractional lag is refused instead of rounded", PROJECT_STATE, &["Number.isSafeInteger(lagDays)", "Enter a whole number of days."]),
    ]);
    map.insert(3906, vec![
        c("save verifies the current revision before writing", EDITOR_SAVE, &["if (!check || !check.ok)", "Could not verify the latest file version. No changes were written."]),
        c("save keeps the submitted revision and draft", EDITOR_SAVE, &["submittedRevision", "persistDraft(buffer)"]),
        c("a successful save uses the reviewed revision", EDITOR_SAVE, &["stillCurrent", "clearDraft(buffer)"]),
    ]);
    map.insert(3909, vec![
        c("plain Commit sends no push intent", GIT_COMMIT, &["M.commit(false)"]),
        c("Commit & Push is explicit", GIT_COMMIT, &["M.commit(true)"]),
        c("commit normalizes intent to a boolean", GIT_DATA, &["andPush = andPush === true"]),
        c("push runs only for explicit intent", GIT_DATA, &["if (andPush) M.pushBranch();"]),
        c("competing commits are locked", GIT_DATA, &["commitInFlight"]),
    ]);
    map.insert(3919, vec![
        c("new-project draft keeps kind, tier, source and brief", VIBE_NEW_PROJECT, &["state.name", "state.desc", "state.cloneUrl"]),
        c("failed create keeps the draft and focus", VIBE_NEW_PROJECT, &["vibe-np-create-failed-kept", "err.focus()"]),
        c("success clears the draft only after the project exists", VIBE_NEW_PROJECT, &["state.name = \"\";", "state.desc = \"\";"]),
    ]);
    map.insert(3921, vec![
        c("poll remembers its originating run", VIBE_POLLING, &["requestedRunId", "requestedRevision"]),
        c("late run response is archived, not painted", VIBE_POLLING, &["state.runId !== requestedRunId", "VibeRunArchive"]),
        c("late metrics/events are ignored", VIBE_POLLING, &["metrics", "state.runId !== requestedRunId"]),
    ]);
    map.insert(3926, vec![
        c("quick selector mirrors the confirmed main selection", VIBE_CONTEXT, &["quick.value = main.value", "syncQuickProjects()"]),
        c("context text reads the confirmed project", VIBE_CONTEXT, &["projectName()", "projectId()"]),
        c("changes resync both selectors", VIBE_CONTEXT, &["gb:vibe-project", "syncQuickProjects();"]),
    ]);
    map.insert(3929, vec![
        c("pending opens are keyed by project and path", EDITOR_CHANGES, &["pendingOpens[key]", "projectId()) + \"\\u0000\""]),
        c("latest navigation owns pane creation", EDITOR_CHANGES, &["openNavigation", "navigation !== openNavigation"]),
        c("a delayed duplicate cannot replace an edited buffer", EDITOR_CHANGES, &["if (buffers[path]) { activate(path, entry.line); return; }"]),
    ]);
    map.insert(3930, vec![
        c("metrics close clears its interval", VIBE_METRICS, &["clearInterval(this.pollTimer)", "this.pollTimer = null"]),
        c("window close reaches metrics cleanup", VIBE_WINDOWS, &["VibeMetrics", "close()"]),
        c("stale metric responses are discarded", VIBE_METRICS, &["instance !== this.instance"]),
    ]);
    map.insert(3935, vec![
        c("status failure is not rendered as clean", GIT_DATA, &["Status error:", "D.esc(err)"]),
        c("status request failure is handled centrally", API_HELPERS, &["403/503", "retry"]),
        c("commit controls are locked while a commit is pending", GIT_DATA, &["commitInFlight"]),
    ]);
    map.insert(3937, vec![
        c("window chrome ships a loading block", WINDOW_CHROME, &["gb-window-loading", "gb-window-loading-spinner"]),
        c("ready state replaces the loading block", WINDOW_DOT, &["gb-window-ready", "gb-window-loading"]),
        c("body is mounted before the settle pass", WINDOW_CORE, &["_injectBodyContent", "_clampWindowIntoView"]),
    ]);
    map.insert(3939, vec![
        c("glass header includes the Chat button", WINDOW_CHROME, &["_glassHeader", "this._chatButton(id)"]),
        c("legacy header includes the Chat button", WINDOW_CHROME, &["_legacyHeader", "this._chatButton(id)"]),
        c("chat is suppressed inside Chat itself", WINDOW_CHROME, &["=== \"chat\"", "_chatButton"]),
    ]);
    map.insert(3945, vec![
        c("sheet context has formula and range suggestions", ENTITY_CHAT, &["sheet: [", "Check the formula references", "Compare the selected columns"]),
        c("analytics context separates facts from hypotheses", ENTITY_CHAT, &["analytics: [", "Separate facts from hypotheses"]),
    ]);
    map.insert(3947, vec![
        c("project context offers milestone next steps", ENTITY_CHAT, &["project: [", "Summarize the selected milestone", "Explain the impact of this delay"]),
        c("customer/work contexts are present", ENTITY_CHAT, &["tasks: [", "project: ["]),
    ]);
    map.insert(3949, vec![
        c("drive suggestions never move user files", ENTITY_CHAT, &["drive: [", "Show a safe organization plan", "without changing files"]),
    ]);
    map.insert(3951, vec![
        c("vibe suggestions explain reviewed changes", ENTITY_CHAT, &["vibe: [", "Explain this reviewed change", "Suggest a test description"]),
        c("inline suggestions remain explicit and reversible", ENTITY_CHAT, &["inline-suggestions-turn-off", "recordUndo"]),
    ]);
    map.insert(3969, vec![
        c("plugins can be filtered by name or capability", PLUGINS, &["pluginQuery", "data-plugin-functions", "data-plugin-name"]),
        c("empty search explains the result", PLUGINS, &["plugins-find-empty", "No installed plugin or command matches this search."]),
        c("search returns focus to the same control", PLUGINS, &["plugins-find", ".focus()"]),
    ]);
    map.insert(3998, vec![
        c("table review keeps row selection and edits", TABLE_CORE, &["selectedRows", "selectRow", "operate"]),
        c("export writes only selected rows", TABLE_CORE, &["selectedRows(table)", "download", "reviewed.csv"]),
        c("table review UI mounts after the core", TABLE_UI, &["GBVisionTableReview", "mount"]),
    ]);
    map.insert(4002, vec![
        c("stored OCR comparison keeps two independent results", COMPARE, &["baseline", "compare"]),
        c("comparison module is loaded by Vision", VISION_HTML, &["23_compare_scans.js"]),
    ]);
    map.insert(4005, vec![
        c("named routines persist locally", TIMER, &["gb-timer-routines-v1", "loadRoutines", "saveRoutines"]),
        c("a routine can be reused and deleted", TIMER, &["useRoutine", "deleteRoutine"]),
        c("timer remains usable without Chat", TIMER, &["Open Chat from the desktop"]),
    ]);
    map.insert(4029, vec![
        c("completed clips are listed after reopening", IMAGE_TO_VIDEO, &["loadHistory", "image-to-video-history-card"]),
        c("history search filters by description or template", IMAGE_TO_VIDEO, &["historySearch", "template_id"]),
        c("completed clips download without regenerating", IMAGE_TO_VIDEO, &["/download", "Download clip"]),
    ]);
    map.insert(4106, vec![
        c("personal KPI definition carries numerator, denominator and filters", KPIS, &["numerator", "denominator", "team_id", "days", "timezone"]),
        c("KPI save posts the definition and target", KPIS, &["endpoint", "saveEditor", "target"]),
        c("saved KPIs distinguish pinned and unpinned cards", KPIS, &["pinned", "unpinned"]),
    ]);
    map.insert(4119, vec![
        c("in-page find never navigates", BROWSER_INLINE, &["findInPage", "contentWindow.find"]),
        c("find count and empty result are shown", BROWSER_INLINE, &["browser-find-count", "No matches"]),
        c("closing find clears the stale highlight", BROWSER_INLINE, &["clearFindForPage", "onPageCancelled"]),
    ]);
    map.insert(4142, vec![
        c("readiness returns 503 with a bounded retry hint", READINESS, &["SERVICE_UNAVAILABLE", "RETRY_AFTER", "no-store"]),
        c("desktop boot failure opens a product recovery surface", AUTH_FULLSCREEN, &["#4142", "GBDiagnostics.recovery", "Retry "]),
        c("recovery never invents a successful save", AUTH_FULLSCREEN, &["partial fetch", "local drafts are unchanged"]),
    ]);
    map
}

/// Read relative path from root, falling back to `git show HEAD:<rel>`.
pub fn read_rel(root: &Path, rel: &str) -> Result<String, String> {
    let path = root.join(rel);
    if path.exists() {
        let bytes = fs::read(&path).map_err(|_| format!("cannot read {rel}"))?;
        return Ok(String::from_utf8_lossy(&bytes).into_owned());
    }
    let spec = format!("HEAD:{rel}");
    let output = Command::new("git")
        .arg("show")
        .arg(spec)
        .current_dir(root)
        .output()
        .map_err(|_| format!("cannot read {rel}"))?;
    if !output.status.success() {
        return Err(format!("cannot read {rel}"));
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

pub fn all_of(root: &Path, rel: &str, needles: &[&str]) -> Result<bool, String> {
    let text = read_rel(root, rel)?;
    Ok(needles.iter().all(|needle| text.contains(needle)))
}

pub fn any_of(root: &Path, rel: &str, needles: &[&str]) -> Result<bool, String> {
    let text = read_rel(root, rel)?;
    Ok(needles.iter().any(|needle| text.contains(needle)))
}

pub fn evaluate_check(root: &Path, check: &ContractCheck) -> Result<bool, String> {
    let text = read_rel(root, check.rel)?;
    Ok(check.needles.iter().all(|needle| text.contains(needle)))
}

/// Evaluate only the selected issues, reading their files and nothing else.
/// An unreadable required fixture stays attached to its own check as `Err`.
pub fn evaluate_selected(
    root: &Path,
    registry: &BTreeMap<u32, Vec<ContractCheck>>,
    issues: &[u32],
) -> BTreeMap<u32, Vec<(&'static str, Result<bool, String>)>> {
    let mut evaluated = BTreeMap::new();
    for issue in issues {
        let Some(issue_checks) = registry.get(issue) else {
            continue;
        };
        let mut rows = Vec::new();
        for check in issue_checks {
            rows.push((check.label, evaluate_check(root, check)));
        }
        evaluated.insert(*issue, rows);
    }
    evaluated
}

pub fn evaluate_all(root: &Path) -> Result<BTreeMap<u32, Vec<(&'static str, bool)>>, String> {
    let registry = checks();
    let issues: Vec<u32> = registry.keys().copied().collect();
    let mut evaluated = BTreeMap::new();
    for (issue, rows) in evaluate_selected(root, &registry, &issues) {
        let mapped = rows
            .into_iter()
            .map(|(label, outcome)| (label, outcome.unwrap_or(false)))
            .collect();
        evaluated.insert(issue, mapped);
    }
    Ok(evaluated)
}

fn parse_issue_arg(args: &[String]) -> Result<Option<u32>, ()> {
    let mut issue = None;
    let mut index = 0;
    while index < args.len() {
        let argument = args[index].as_str();
        if argument == "--issue" {
            index += 1;
            let value = args.get(index).ok_or(())?;
            issue = Some(value.parse::<u32>().map_err(|_| ())?);
        } else if let Some(value) = argument.strip_prefix("--issue=") {
            issue = Some(value.parse::<u32>().map_err(|_| ())?);
        } else {
            return Err(());
        }
        index += 1;
    }
    Ok(issue)
}

pub fn run_contracts(root: &Path, args: &[String]) -> Result<ExitCode, String> {
    let issue = match parse_issue_arg(args) {
        Ok(value) => value,
        Err(()) => return Ok(ExitCode::from(2)),
    };
    let registry = checks();
    let issues: Vec<u32> = match issue {
        Some(value) => vec![value],
        None => registry.keys().copied().collect(),
    };
    let selected: Vec<u32> = issues
        .iter()
        .copied()
        .filter(|current| registry.contains_key(current))
        .collect();
    let evaluated = evaluate_selected(root, &registry, &selected);
    let mut failed = 0usize;
    for current in &issues {
        let checks = match registry.get(current) {
            Some(value) => value,
            None => {
                println!("FAIL #{current}: no contract registered");
                failed += 1;
                continue;
            }
        };
        let rows = match evaluated.get(current) {
            Some(value) => value,
            None => {
                println!("FAIL #{current}: contract was not evaluated");
                failed += 1;
                continue;
            }
        };
        let mut labels = Vec::new();
        let mut bad: Vec<String> = Vec::new();
        for (check, row) in checks.iter().zip(rows.iter()) {
            let label = row.0;
            labels.push(label);
            match &row.1 {
                Ok(true) => println!("PASS #{current} [{}] {}: {label}", check.rel, check.label),
                Ok(false) => {
                    println!("FAIL #{current} [{}] {}: {label}", check.rel, check.label);
                    bad.push(format!("{label} ({} missing required text)", check.rel));
                }
                Err(error) => {
                    println!(
                        "FAIL #{current} [{}] {}: {label}: {error}",
                        check.rel, check.label
                    );
                    bad.push(format!(
                        "{label} ({} unreadable fixture: {error})",
                        check.rel
                    ));
                }
            }
        }
        println!(
            "RAN #{current}: {} check(s): {}",
            labels.len(),
            labels.join("; ")
        );
        if bad.is_empty() {
            println!("PASS #{current}: {} source-contract checks", checks.len());
        } else {
            failed += 1;
            println!("FAIL #{current}: {}", bad.join("; "));
        }
    }
    if issues.is_empty() {
        println!("FAIL: no contract issues selected");
        failed += 1;
    }
    let result = if failed == 0 { "PASS" } else { "FAIL" };
    println!("RESULT: {result} issues={} failed={failed}", issues.len());
    if failed == 0 {
        Ok(ExitCode::SUCCESS)
    } else {
        Ok(ExitCode::FAILURE)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_util::temp_dir;

    #[test]
    fn registries_match_python_counts() {
        let map = checks();
        assert_eq!(map.len(), 24);
        let total: usize = map.values().map(Vec::len).sum();
        assert_eq!(total, 69);
        assert_eq!(map.get(&3812).map(Vec::len), Some(4));
        assert_eq!(map.get(&4142).map(Vec::len), Some(3));
        assert!(map.contains_key(&3949));
    }

    #[test]
    fn all_of_and_any_of_use_substring_matching() -> Result<(), String> {
        let root = temp_dir("contracts_match")?;
        fs::write(root.join("sample.txt"), "alpha beta gamma").map_err(|e| e.to_string())?;
        assert!(all_of(&root, "sample.txt", &["alpha", "gamma"])?);
        assert!(!all_of(&root, "sample.txt", &["alpha", "missing"])?);
        assert!(any_of(&root, "sample.txt", &["missing", "beta"])?);
        assert!(!any_of(&root, "sample.txt", &["missing", "absent"])?);
        assert_eq!(read_rel(&root, "missing.txt"), Err("cannot read missing.txt".to_string()));
        let _ = fs::remove_dir_all(&root);
        Ok(())
    }

    #[test]
    fn selection_reads_only_the_requested_issue_and_reports_missing_fixtures() -> Result<(), String> {
        let root = temp_dir("contracts_selected")?;
        fs::write(root.join("selected.txt"), "alpha beta").map_err(|e| e.to_string())?;
        let mut registry = BTreeMap::new();
        registry.insert(
            1,
            vec![ContractCheck {
                label: "selected check",
                rel: "selected.txt",
                needles: &["alpha"],
            }],
        );
        registry.insert(
            2,
            vec![ContractCheck {
                label: "unrelated missing check",
                rel: "missing.txt",
                needles: &["alpha"],
            }],
        );
        let selected = evaluate_selected(&root, &registry, &[1]);
        assert_eq!(
            selected.get(&1).map(|rows| rows.len()),
            Some(1),
            "selected issue is evaluated"
        );
        let selected_ok = selected
            .get(&1)
            .and_then(|rows| rows.first())
            .map(|(_, outcome)| matches!(outcome, Ok(true)))
            == Some(true);
        assert!(selected_ok, "selected check passes");
        assert!(
            !selected.contains_key(&2),
            "unrelated issue is not read"
        );
        let missing = evaluate_selected(&root, &registry, &[2]);
        assert!(
            matches!(
                missing.get(&2).and_then(|rows| rows.first()),
                Some((_, Err(_)))
            ),
            "missing fixture in a selected check is reported as a failure"
        );
        let _ = fs::remove_dir_all(&root);
        Ok(())
    }
}
