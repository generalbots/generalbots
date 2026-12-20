//! Offline Rust botcheck regression for issue #4493.
//!
//! Runs the shipped Timer script inside QuickJS with a minimal DOM and a
//! controlled clock. No Node, browser or external test file is executed.

use rquickjs::{Context, Runtime};
use std::fs;
use std::path::PathBuf;

#[path = "../apps-ui/shared_support/issue_4493_timer.rs"]
mod timer_support;

const TIMER_JS: &str = include_str!("../../../../../botui/ui/suite/timer/timer.js");

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
}

fn read(rel: &str) -> String {
    fs::read_to_string(root().join(rel))
        .unwrap_or_else(|error| panic!("cannot read {rel}: {error}"))
}

#[test]
fn alternative_durations_confirm_before_replacing_active_or_paused_sessions() {
    let runtime = Runtime::new().expect("quickjs runtime");
    runtime.set_memory_limit(64 * 1024 * 1024);
    let context = Context::full(&runtime).expect("quickjs context");
    let timer_json = serde_json::to_string(TIMER_JS).expect("serialize timer source");
    let result = context.with(|ctx| -> Result<String, String> {
        ctx.eval::<(), _>(timer_support::HARNESS_JS)
            .map_err(|error| format!("load harness: {error}"))?;
        let source = format!("globalThis.__TIMER_SRC__ = {timer_json};");
        ctx.eval::<(), _>(source.as_str())
            .map_err(|error| format!("load timer source: {error}"))?;
        ctx.eval::<(), _>(timer_support::SCENARIOS_JS)
            .map_err(|error| format!("run timer scenarios: {error}"))?;
        ctx.eval::<String, _>("globalThis.__RESULT__ || ''")
            .map_err(|error| format!("read timer result: {error}"))
    });
    assert_eq!(result.expect("quickjs timer scenarios"), "ok");
    assert_eq!(
        read("botui/ui/suite/timer/timer.html")
            .matches("timer.js?v=7")
            .count(),
        1,
        "timer shell loads the fixed script revision once"
    );
}

#[test]
fn timer_decision_path_keeps_one_prompt_contract_and_all_catalogs() {
    let source = TIMER_JS;
    for marker in [
        "var pendingRequest = null;",
        "function clearModePrompt()",
        "function updateModePrompt()",
        "function applyRequest(request)",
        "function requestAlternative(request)",
        "function requestCustomDuration(seconds, label, routineId, type)",
        "function keepSession()",
        "if (!pendingRequest) return;",
        "event.key !== \"Escape\" && event.key !== \"Esc\"",
        "if (!hasActiveSession()) return applyRequest(request);",
    ] {
        assert!(source.contains(marker), "timer.js missing {marker:?}");
    }
    assert!(
        !source.contains("pendingModeMin"),
        "legacy mode-only pending state removed"
    );
    assert!(
        !source.contains("pendingCustom"),
        "legacy custom pending state removed"
    );
    let save_start = source.find("function saveRoutine()").expect("saveRoutine present");
    let save_end = source[save_start..]
        .find("function deleteRoutine")
        .map(|offset| save_start + offset)
        .expect("deleteRoutine follows saveRoutine");
    assert!(
        !source[save_start..save_end].contains("applyDuration"),
        "saveRoutine persists the preset without applying it"
    );
    assert!(
        !source[save_start..save_end].contains("requestCustomDuration"),
        "saveRoutine alone never starts a switch decision"
    );
    for locale in ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"] {
        let apps = read(&format!("botlib/locales/{locale}/apps.ftl"));
        for key in [
            "timer-mode-switch-question",
            "timer-mode-keep",
            "timer-mode-switch",
            "timer-mode-paused",
            "timer-mode-custom",
            "timer-custom-apply",
            "timer-routine-save",
            "timer-routine-saved",
            "timer-routine-loaded",
        ] {
            let prefix = format!("{key} = ");
            assert!(
                apps.lines()
                    .any(|line| line.starts_with(&prefix) && line.len() > prefix.len()),
                "{locale} apps catalog missing {key}"
            );
        }
        let common = read(&format!("botlib/locales/{locale}/common.ftl"));
        assert!(
            common.lines().any(|line| line.starts_with("action-cancel = ")),
            "{locale} common catalog missing action-cancel"
        );
    }
}
