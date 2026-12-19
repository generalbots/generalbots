//! Offline Rust botcheck regression for issue #4344.
//!
//! Verifies the Vibe → Chat consent route returns the normal consent card,
//! resumes through the single-use gate instead of starting a run directly,
//! refuses changed/unapproved context, reports only real run IDs with a Run
//! Logger link, observes the same run after interruption, and ships all new
//! copy in every locale catalog.

use std::fs;
use std::path::PathBuf;

const LOCALES: &[&str] = &["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];
const NEW_KEYS: &[&str] = &[
    "chat-consent-project",
    "chat-consent-scope",
    "chat-consent-operation",
    "chat-consent-intent",
    "chat-consent-vibe-declined",
    "chat-consent-vibe-expired",
    "chat-consent-vibe-not-approved",
    "chat-consent-vibe-project-changed",
    "chat-consent-vibe-missing-intent",
    "chat-consent-vibe-chat-unavailable",
    "chat-consent-vibe-run-checking",
    "chat-consent-vibe-run-queued",
    "chat-consent-vibe-run-waiting",
    "chat-consent-vibe-run-running",
    "chat-consent-vibe-run-completed",
    "chat-consent-vibe-run-failed",
    "chat-consent-vibe-run-cancelled",
    "chat-consent-vibe-run-unknown",
    "chat-consent-vibe-run-stale",
    "chat-consent-open-run-logger",
];

fn repo_root() -> PathBuf {
    if let Ok(manifest) = std::env::var("CARGO_MANIFEST_DIR") {
        let root = PathBuf::from(manifest).join("../..");
        if root.join("botui/ui/suite").is_dir() {
            return root;
        }
    }
    let mut current = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    loop {
        if current.join("botui/ui/suite").is_dir() {
            return current;
        }
        match current.parent().map(|path| path.to_path_buf()) {
            Some(parent) if parent != current => current = parent,
            _ => return PathBuf::from("."),
        }
    }
}

fn read(rel: &str) -> String {
    let path = repo_root().join(rel);
    match fs::read_to_string(&path) {
        Ok(text) => text,
        Err(error) => {
            assert!(false, "{}: {error}", path.display());
            String::new()
        }
    }
}

fn require(text: &str, needle: &str, label: &str) {
    assert!(text.contains(needle), "{label}: missing {needle:?}");
}

fn forbid(text: &str, needle: &str, label: &str) {
    assert!(!text.contains(needle), "{label}: must not contain {needle:?}");
}

fn section_between<'a>(text: &'a str, start: &str, end: &str) -> &'a str {
    let Some(from) = text.find(start) else {
        assert!(false, "missing section start {start:?}");
        return "";
    };
    let rest = &text[from..];
    match rest.find(end) {
        Some(to) => &rest[..to],
        None => rest,
    }
}

#[test]
fn vibe_consent_gate_returns_structured_card_without_starting_run() {
    let route = read("botserver/src/core/bot/pipeline/vibe_route.rs");
    let gate = section_between(&route, "let mut effective_intent", "let mut run_params");
    require(&gate, "check_with_context(", "vibe route gate check");
    require(&gate, "\"vibe\"", "vibe consent app id");
    require(&gate, "\"create\"", "vibe consent action class");
    require(&gate, "Some(session_id.to_string())", "consent conversation context");
    require(&gate, "marker_content(request)", "pending request rendered as normal card");
    require(&gate, "\"command\": \"vibe.run\"", "consent command detail");
    require(&gate, "\"scope\": \"project\"", "consent project scope");
    require(&gate, "\"operation\": \"Start Vibe agent run\"", "consent operation detail");
    require(&gate, "\"project_id\": pid", "consent project id detail");
    require(&gate, "\"project_name\": project_name", "consent project name detail");
    require(&gate, "\"intent\": user_text", "consent reviewed intent detail");
    require(&gate, "\"path\": \"/api/vibe/run\"", "consent request path detail");
    require(&gate, "\"kind\": \"vibe_run\"", "consent resume contract");
    require(&gate, "return Ok(true);", "pending request stops the turn");
    forbid(
        &gate,
        "exec_endpoint(",
        "pending consent must not call a gated loopback that turns into consent_required",
    );
    forbid(&route, "exec_endpoint(", "vibe route must use the trusted loopback after its gate");
    require(
        &route,
        "exec_endpoint_trusted(",
        "approved vibe route executes through trusted loopback",
    );
    require(&route, "format!(\"/api/vibe/run/{run_id}\")", "run poller reads the same run");
}

#[test]
fn approval_is_single_use_and_rechecks_context_before_starting() {
    let gate = read("botserver/src/core/bot/consent_gate.rs");
    require(&gate, "approved_thread_id", "gate carries approved conversation id");
    require(&gate, "approved_thread_id: approved.thread_id", "gate records approved thread");

    let route = read("botserver/src/core/bot/pipeline/vibe_route.rs");
    let approval = section_between(&route, "if let Some(approved) = gate.approved_detail", "let mut run_params");
    require(&approval, "approved_thread != current_thread", "recheck approved conversation");
    require(&approval, "approved_pid != pid", "recheck approved project scope");
    require(&approval, "approved_intent", "recheck approved intent");
    require(&approval, "approved_intent != user_text.trim()", "recheck reviewed intent matches resumed request");
    require(&approval, "no run was started", "refusal explains no run started");

    let success = section_between(&route, "let succeeded = value", "tokio::spawn(async move");
    require(&success, "\"success\"", "success flag is checked");
    require(&success, "run_id.is_empty()", "missing run id is rejected");
    require(&success, "No run was started", "unsuccessful response explains no run started");
    require(&success, "GB-VIBE-RUN:{run_id}", "run marker carries the real run id");
    let failure = section_between(&success, "if !succeeded || run_id.is_empty()", "let note = format!");
    forbid(&failure, "agent started", "unsuccessful or missing-id response must not say agent started");

    let poller = section_between(&route, "tokio::spawn(async move", "Err(e) => {");
    require(
        &poller,
        "exec_endpoint_trusted(",
        "background run poller must not raise a second consent prompt",
    );
    forbid(&poller, "exec_endpoint(", "background poller uses the trusted loopback");
}

#[test]
fn consent_card_resumes_through_chat_and_never_starts_directly() {
    let html = read("botui/ui/suite/partials/chat.html");
    let cards_at = html.find("/suite/chat/modules/40_consent_cards.js").unwrap_or(usize::MAX);
    let vibe_at = html.find("/suite/chat/modules/41_consent_cards_vibe.js").unwrap_or(usize::MAX);
    assert!(cards_at < vibe_at, "41_consent_cards_vibe.js loads after 40_consent_cards.js");
    assert!(html.contains("41_consent_cards_vibe.js"), "vibe consent module is wired into chat");

    let cards = read("botui/ui/suite/chat/modules/40_consent_cards.js");
    let vibe = read("botui/ui/suite/chat/modules/41_consent_cards_vibe.js");
    let send = read("botui/ui/suite/chat/chat-send_a.js");

    for (name, text) in [("40_consent_cards.js", &cards), ("41_consent_cards_vibe.js", &vibe)] {
        let lines = text.lines().count();
        assert!(lines <= 450, "{name} is {lines} lines (limit 450)");
    }
    require(&cards, "card._consentReq = req", "card retains the structured request");
    require(&cards, "result.data.status !== \"resolved\"", "resolve response JSON status is checked");
    require(&cards, "window.GBConsentVibe", "card delegates vibe flow to the vibe module");
    require(&cards, "chat-consent-project", "consent detail labels project");
    require(&cards, "chat-consent-scope", "consent detail labels scope");
    require(&cards, "chat-consent-operation", "consent detail labels operation");
    require(&cards, "chat-consent-intent", "consent detail labels intent");
    require(&cards, "t(k, fb, params)", "translator forwards parameters");
    require(&cards, ".split(\"{ $\" + name + \" }\")", "translator fills spaced catalog placeholders");

    require(&vibe, "window.sendMessage(detail.intent, extra)", "approval resumes through the chat gate");
    require(&vibe, "project_context: { project_id: detail.projectId", "resume carries reviewed project");
    require(&vibe, "vibeRunDispatched", "duplicate clicks cannot dispatch twice");
    require(&vibe, "currentVibeProjectId() !== detail.projectId", "project switch blocks dispatch");
    require(&vibe, "chat-consent-vibe-project-changed", "project switch explanation is localized");
    require(&vibe, "chat-consent-vibe-declined", "decline explanation is localized");
    require(&vibe, "chat-consent-vibe-expired", "expiry explanation is localized");
    require(&vibe, "chat-consent-vibe-not-approved", "failed approval explanation is localized");
    forbid(&vibe, "fetch(detail.path", "card must not POST directly to the run endpoint");
    forbid(&vibe, "method: \"POST\"", "vibe consent module performs no mutating fetch");
    let declined = section_between(&vibe, "function onDeclined(card)", "function onFailed(card, error)");
    forbid(&declined, "sendMessage", "declining never sends a run continuation");
    require(&send, "explicitProjectContext", "chat send keeps the reviewed project context");
    forbid(&vibe, "innerHTML", "no raw HTML injection in the vibe consent flow");
}

#[test]
fn run_status_marker_reports_real_run_and_recovers_same_run() {
    let vibe = read("botui/ui/suite/chat/modules/41_consent_cards_vibe.js");
    require(&vibe, "var MARKER = \"GB-VIBE-RUN:\"", "run marker parser exists");
    require(&vibe, "renderRunMarker", "run marker renders into chat/card");
    require(&vibe, "sweepRunMarkers", "history sweep recovers interrupted observation");
    require(&vibe, "observeVibeRun", "run observer checks status");
    require(&vibe, "fetch(\"/api/vibe/run/\" + encodeURIComponent(runId)", "observer checks the same run id");
    for state in ["pending\" || s === \"queued", "awaiting_approval", "\"running\"", "completed", "failed", "cancelled"] {
        require(&vibe, state, "run state is kept distinct");
    }
    for key in [
        "chat-consent-vibe-run-queued",
        "chat-consent-vibe-run-waiting",
        "chat-consent-vibe-run-running",
        "chat-consent-vibe-run-completed",
        "chat-consent-vibe-run-failed",
        "chat-consent-vibe-run-cancelled",
        "chat-consent-open-run-logger",
    ] {
        require(&vibe, key, "run status copy uses a catalog key");
    }
    require(&vibe, "setAttribute(\"role\", \"status\")", "run status is a status region");
    require(&vibe, "setAttribute(\"aria-live\", \"polite\")", "run status announces politely");
    require(&vibe, "data-gb-open-vibe-run", "run id has a Run Logger link");
    require(&vibe, "openRunLogger", "Run Logger link handler exists");
    require(&vibe, "WindowManager.openDeepLink(\"vibe\"", "Run Logger link opens the Vibe app outside Chat");
    require(&vibe, "lastDispatchedCard", "accepted run attaches to the reviewed consent card");
    require(&vibe, "data-run-id", "run box carries the real run id");
}

#[test]
fn all_locales_define_the_new_vibe_consent_copy() {
    for locale in LOCALES {
        let catalog = read(&format!("botlib/locales/{locale}/ui-chat.ftl"));
        for key in NEW_KEYS {
            let prefix = format!("\n{key} = ");
            assert!(
                catalog.contains(&prefix) || catalog.starts_with(&format!("{key} = ")),
                "{locale}: missing {key}"
            );
        }
        for key in [
            "chat-consent-vibe-run-checking",
            "chat-consent-vibe-run-queued",
            "chat-consent-vibe-run-waiting",
            "chat-consent-vibe-run-running",
            "chat-consent-vibe-run-completed",
            "chat-consent-vibe-run-failed",
            "chat-consent-vibe-run-cancelled",
            "chat-consent-vibe-run-unknown",
            "chat-consent-vibe-run-stale",
        ] {
            let key_prefix = format!("{key} = ");
            let line = catalog
                .lines()
                .find(|line| line.starts_with(&key_prefix))
                .unwrap_or("");
            assert!(line.contains("{ $id }"), "{locale}: {key} must keep the {{ $id }} placeholder");
        }
    }
    let en = read("botlib/locales/en/ui-chat.ftl");
    let pt = read("botlib/locales/pt-BR/ui-chat.ftl");
    require(&en, "chat-consent-vibe-declined = Declined — no run was started", "English decline copy");
    require(&pt, "chat-consent-vibe-declined = Recusado — nenhuma execução foi iniciada", "Portuguese decline copy");
}

fn main() {
    println!(
        "ui-tests-issue-4344 is compiled as #[cfg(test)] tests; \
         run cargo test --bin ui-tests-issue-4344"
    );
}
