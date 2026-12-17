//! Offline Rust botcheck regression for issue #4459 (second half).
//!
//! Executes the shipped Vibe review -> Chat handoff -> actual Chat send path
//! inside QuickJS with real pt-BR and en locale catalogs, covering the
//! localized snippet-off request, recheck after a project switch, failed
//! attachment retry and the consent transition. No Node, Python, browser,
//! server or external test file is executed.

#[path = "support/issue_4459_chat.rs"]
mod chat_support;

#[path = "support/issue_4459_chat_scenario.rs"]
mod chat_scenario;

use rquickjs::{Context, Runtime};
use serde_json::{Map, Value};
use std::fs;
use std::path::PathBuf;

const ENTITY_CHAT_JS: &str = include_str!("../../../botui/ui/suite/js/entity-chat.js");
const CHAT_ASK_NOTES_JS: &str = include_str!("../../../botui/ui/suite/chat/chat-ask-notes.js");
const CHAT_ASK_ABOUT_JS: &str = include_str!("../../../botui/ui/suite/chat/chat-ask-about.js");
const VIBE_RUN_REVIEW_JS: &str = include_str!("../../../botui/ui/suite/vibe/vibe-run-review.js");
const CHAT_SEND_A_JS: &str = include_str!("../../../botui/ui/suite/chat/chat-send_a.js");
const CONSENT_VIBE_JS: &str = include_str!("../../../botui/ui/suite/chat/modules/41_consent_cards_vibe.js");

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn read(relative: &str) -> String {
    let path = repo_root().join(relative);
    fs::read_to_string(&path).unwrap_or_else(|error| panic!("read {}: {error}", path.display()))
}

fn locale_catalog(locale: &str) -> Value {
    let dir = repo_root().join("botlib/locales").join(locale);
    let entries = fs::read_dir(&dir)
        .unwrap_or_else(|error| panic!("read locale dir {}: {error}", dir.display()));
    let mut map = Map::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|value| value.to_str()) != Some("ftl") {
            continue;
        }
        let text = fs::read_to_string(&path)
            .unwrap_or_else(|error| panic!("read {}: {error}", path.display()));
        for line in text.lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            if let Some((key, value)) = line.split_once('=') {
                let key = key.trim();
                if !key.is_empty() {
                    map.insert(key.to_string(), Value::String(value.trim().to_string()));
                }
            }
        }
    }
    Value::Object(map)
}

fn run_chat_scenario(locale: &str) -> Value {
    let primary = locale_catalog(locale);
    let english = locale_catalog("en");
    let harness = format!(
        "globalThis.__LEX_DATA__ = {};\nglobalThis.__FALLBACK_DATA__ = {};\n{}",
        serde_json::to_string(&primary).expect("serialize primary locale"),
        serde_json::to_string(&english).expect("serialize fallback locale"),
        chat_support::HARNESS_JS
    );
    let runtime = Runtime::new().expect("quickjs runtime");
    runtime.set_memory_limit(64 * 1024 * 1024);
    let context = Context::full(&runtime).expect("quickjs context");
    let loaded = context.with(|ctx| -> Result<(), String> {
        ctx.eval::<(), _>(harness.as_str())
            .map_err(|error| format!("load harness: {error}"))?;
        for (name, source) in [
            ("entity-chat.js", ENTITY_CHAT_JS),
            ("chat-ask-notes.js", CHAT_ASK_NOTES_JS),
            ("chat-ask-about.js", CHAT_ASK_ABOUT_JS),
            ("vibe-run-review.js", VIBE_RUN_REVIEW_JS),
            ("chat-send_a.js", CHAT_SEND_A_JS),
            ("41_consent_cards_vibe.js", CONSENT_VIBE_JS),
        ] {
            ctx.eval::<(), _>(source)
                .map_err(|error| format!("load {name}: {error}"))?;
        }
        ctx.eval::<(), _>(chat_scenario::SCENARIO_JS)
            .map_err(|error| format!("run scenario: {error}"))?;
        Ok(())
    });
    if let Err(error) = loaded {
        panic!("{error}");
    }
    let mut jobs = 0usize;
    while runtime.is_job_pending() {
        assert!(jobs < 20_000, "scenario exceeded its Promise job budget");
        if let Err(error) = runtime.execute_pending_job() {
            panic!("scenario raised an exception in a Promise job: {error}");
        }
        jobs += 1;
    }
    let raw = context
        .with(|ctx| ctx.eval::<String, _>("globalThis.__RESULT__ || ''"))
        .expect("read scenario result");
    assert!(!raw.is_empty(), "scenario did not set __RESULT__");
    serde_json::from_str(&raw).expect("scenario result is JSON")
}

fn failures(result: &Value) -> Vec<String> {
    result
        .get("failures")
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(|item| item.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default()
}

#[test]
fn localized_review_chat_delivery_uses_real_catalogs_and_blocks_stale_or_failed_sends() {
    for locale in ["pt-BR", "en"] {
        let result = run_chat_scenario(locale);
        let bad = failures(&result);
        assert!(
            bad.is_empty(),
            "locale {locale} Chat delivery failures: {bad:?}"
        );
        let content = result
            .get("firstContent")
            .and_then(Value::as_str)
            .unwrap_or("");
        if locale == "pt-BR" {
            assert!(
                content.contains("Projeto:") && content.contains("Arquivo:"),
                "pt-BR request uses the real localized context: {content:?}"
            );
        } else {
            assert!(
                content.contains("Project:") && content.contains("File:"),
                "English request uses the real localized context: {content:?}"
            );
        }
    }
}

#[test]
fn source_contracts_keep_handoff_metadata_recheck_attachment_and_consent() {
    let entity = read("botui/ui/suite/js/entity-chat.js");
    for needle in [
        "if (typeof opts.recheck === \"function\") payload.recheck = opts.recheck;",
        "[\"projectId\", \"projectName\", \"branch\", \"file\"].forEach",
        "if (meta.projectId || meta.branch || meta.file)",
    ] {
        assert!(entity.contains(needle), "entity-chat.js missing {needle:?}");
    }

    let about = read("botui/ui/suite/chat/chat-ask-about.js");
    for needle in [
        "recheck: typeof payload.recheck === \"function\" ? payload.recheck : null",
        "[\"projectId\", \"projectName\", \"branch\", \"file\"].forEach",
        "if (typeof STATE.ctx.recheck === \"function\") snapshot.recheck = STATE.ctx.recheck;",
    ] {
        assert!(about.contains(needle), "chat-ask-about.js missing {needle:?}");
    }

    let notes = read("botui/ui/suite/chat/chat-ask-notes.js");
    assert!(
        notes.contains("if (typeof ctx.recheck === \"function\") out.recheck = ctx.recheck;"),
        "chat-ask-notes.js must expose the recheck callback in the draft snapshot"
    );

    let send = read("botui/ui/suite/chat/chat-send_a.js");
    for needle in [
        "function gbChatAskContextLine(draft)",
        "var explicitProjectSend = !!(extra && extra.project_context &&",
        "if (askDraft && typeof askDraft.recheck === \"function\")",
        "chat-attachment-read-failed",
        "var preparedAttachments = extra && extra.__preparedAttachments;",
        "if (files.length && !preparedAttachments)",
        "return sendMessage(messageContent, follow);",
        "key !== \"__preparedAttachments\"",
    ] {
        assert!(send.contains(needle), "chat-send_a.js missing {needle:?}");
    }

    let review = read("botui/ui/suite/vibe/vibe-run-review.js");
    for needle in [
        "function askContext(project, projectId, branch, file, row, includeSnippet)",
        "window.gbT(key, fallback, params)",
        "return applyParams(value, params);",
        "recheck: stillThere",
        "if (!activeRoot() && !document.getElementById(\"vibeReviewAsk\")) return;",
        "bindReview();",
    ] {
        assert!(
            review.contains(needle),
            "vibe-run-review.js missing {needle:?}"
        );
    }

    let consent = read("botui/ui/suite/chat/modules/41_consent_cards_vibe.js");
    for needle in [
        "window.sendMessage(detail.intent, extra)",
        "project_context: { project_id: detail.projectId, project_name: detail.projectName }",
        "card.dataset.vibeRunDispatched = \"1\"",
    ] {
        assert!(
            consent.contains(needle),
            "41_consent_cards_vibe.js missing {needle:?}"
        );
    }

    let run_status = read("scripts/botcheck/src/bin/ui_tests_issue_4455/scenarios_sync.rs");
    for needle in [
        "126 success/failure fixtures",
        "vibe-todo-item failed",
        "failed task never receives a success icon",
    ] {
        assert!(
            run_status.contains(needle),
            "#4455 run status regression missing {needle:?}"
        );
    }
}
