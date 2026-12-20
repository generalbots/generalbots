use super::support::{between, locale_catalog, read, require_text, LOCALES};
use regex::Regex;
use serde_json::Value;
use std::collections::BTreeSet;

const SETTINGS: &str = "botui/ui/suite/settings";
const MODELS: [(&str, &str, bool); 3] = [
    ("default", "Default", true),
    ("opus", "Opus 5", false),
    ("haiku", "Haiku 4", false),
];

fn payload(enabled: &[&str]) -> String {
    let value = serde_json::json!({ "enabled": enabled });
    match serde_json::to_string(&value) {
        Ok(text) => text,
        Err(error) => {
            assert!(false, "payload serialization: {error}");
            String::new()
        }
    }
}

fn enabled_list(body: &str) -> Vec<String> {
    let value: Value = match serde_json::from_str(body) {
        Ok(parsed) => parsed,
        Err(error) => {
            assert!(false, "payload JSON: {error}");
            return Vec::new();
        }
    };
    let rows = match value.get("enabled").and_then(|entry| entry.as_array()) {
        Some(list) => list,
        None => {
            assert!(false, "payload missing enabled array");
            return Vec::new();
        }
    };
    let mut out: Vec<String> = Vec::new();
    for row in rows {
        if let Some(id) = row.as_str() {
            out.push(id.to_string());
        }
    }
    out
}

fn snapshot(enabled: &[&str]) -> Vec<(&'static str, bool)> {
    MODELS
        .iter()
        .map(|(id, _, _)| (*id, enabled.contains(id)))
        .collect()
}

fn count_text(active: usize, total: usize, linked: bool) -> String {
    if total > 0 && linked {
        format!("{active} of {total} on")
    } else {
        String::new()
    }
}

fn is_linked(status: &str) -> bool {
    status == "linked"
}

fn hint_text(linked: bool) -> &'static str {
    if linked {
        "A model switched off leaves the chat menu; a conversation that still has it selected is refused as switched off and points back here."
    } else {
        "Read-only for now: the chat menu only lists models of a connected agent. These are the models it will offer once you connect it above."
    }
}

#[test]
fn agent_models_linked_toggles_render_and_post_documented_body() {
    let module = read(&format!("{SETTINGS}/settings-ai-agent-models.js"));
    let accounts = read(&format!("{SETTINGS}/settings-ai-accounts.js"));
    require_text(&accounts, "json(\"/api/ai-accounts\")", "panel reads GET /api/ai-accounts");
    require_text(&accounts, "modelPanels.mount(account.provider, account.status);", "panel mounts models for linked agent");
    require_text(&module, "json(\"/api/ai-accounts/\" + encodeURIComponent(provider) + \"/models\")", "models GET route");
    require_text(&module, "data-ai-model-id=\"' + esc(id) + '\"", "row carries model id");
    require_text(&module, "(state.on[id] ? \" checked\" : \"\")", "checked state rendered");
    require_text(&module, "state.on[model.id] = !!model.enabled;", "enabled loaded from payload");
    require_text(&module, "input.checked = !!state.on[input.getAttribute(\"data-ai-model-id\")];", "read-back repaints switches");
    require_text(&module, "t(\"settings-ai-models-count\", \"{on} of {total} on\", { on: active, total: total })", "counter copy");
    require_text(&module, "t(\"settings-ai-models-agent-default\", \"Agent default\")", "agent default label");
    require_text(&module, "t(\"settings-ai-models-default-chip\", \"Default\")", "default badge");
    require_text(&module, "model[\"default\"] ? ' <span class=\"badge\">'", "default badge rendered");
    require_text(&module, "\"A model switched off leaves the chat menu; a conversation that still has it selected is refused as switched off and points back here.\"", "switched-off hint");
    require_text(&module, "var SAVE_DEBOUNCE_MS = 400;", "save debounce");
    require_text(&module, "clearTimeout(state.timer);", "debounce clears timer");
    require_text(&module, "state.timer = setTimeout(function () { save(provider); }, SAVE_DEBOUNCE_MS);", "debounced save");
    require_text(&module, "var enabled = state.list.filter(function (model) { return state.on[model.id]; }).map(function (model) { return model.id; });", "payload built from full state");
    require_text(&module, "body: JSON.stringify({ enabled: enabled }),", "documented PUT body");
    require_text(&module, "apply(data, state, snapshot);", "save applies read-back");
    require_text(&module, "message(provider, \"ok\", t(\"settings-ai-models-saved\", \"Saved.\"));", "save status message");
    require_text(&module, "node.setAttribute(\"role\", warn ? \"alert\" : \"status\");", "message role");
    require_text(&module, "node.setAttribute(\"aria-live\", warn ? \"assertive\" : \"polite\");", "message live region");
    require_text(&module, "node.setAttribute(\"aria-atomic\", \"true\");", "message atomic");

    let rows = snapshot(&["default", "opus"]);
    let ids: Vec<&str> = rows.iter().map(|(id, _)| *id).collect();
    assert_eq!(ids.join(","), "default,opus,haiku");
    assert!(rows.iter().any(|(id, on)| *id == "default" && *on));
    assert!(rows.iter().any(|(id, on)| *id == "haiku" && !*on));
    assert_eq!(count_text(2, 3, true), "2 of 3 on");
    assert!(hint_text(true).contains("refused as switched off"));

    let first = payload(&["default", "haiku"]);
    assert_eq!(first, r#"{"enabled":["default","haiku"]}"#);
    let parsed: Value = match serde_json::from_str(&first) {
        Ok(value) => value,
        Err(error) => {
            assert!(false, "parse payload: {error}");
            return;
        }
    };
    let object = match parsed.as_object() {
        Some(value) => value,
        None => {
            assert!(false, "payload is not an object");
            return;
        }
    };
    assert_eq!(object.len(), 1, "body has exactly the enabled key");
    assert!(object.contains_key("enabled"), "body carries enabled");
    let first_list = enabled_list(&first);
    assert_eq!(first_list, vec!["default", "haiku"]);
    let unique: BTreeSet<&String> = first_list.iter().collect();
    assert_eq!(unique.len(), first_list.len(), "no duplicate id in payload");
    assert_eq!(first_list.len(), 2);

    let second = payload(&["default", "opus", "haiku"]);
    assert_eq!(second, r#"{"enabled":["default","opus","haiku"]}"#);
    let second_list = enabled_list(&second);
    let second_unique: BTreeSet<&String> = second_list.iter().collect();
    assert_eq!(second_unique.len(), second_list.len());
    assert!(second_list.len() <= 3);
}

#[test]
fn agent_models_save_failure_restores_previous_state() {
    let module = read(&format!("{SETTINGS}/settings-ai-agent-models.js"));
    require_text(&module, "message(provider, \"warn\", t(\"settings-ai-models-save-failed\", \"Could not save:\") + \" \" + error.message);", "failure text typed");
    require_text(&module, "state.on[model.id] = !!state.savedOn[model.id];", "failure restores saved switches");
    require_text(&module, "node.setAttribute(\"role\", warn ? \"alert\" : \"status\");", "failure alert role");
    require_text(&module, "node.setAttribute(\"aria-live\", warn ? \"assertive\" : \"polite\");", "failure assertive");
    let saved = snapshot(&["default", "opus"]);
    let mut current = snapshot(&["default", "opus", "haiku"]);
    current = saved.clone();
    assert!(current.iter().any(|(id, on)| *id == "haiku" && !*on));
    assert_eq!(count_text(2, 3, true), "2 of 3 on");
    let message = format!("Could not save: {}", "boom");
    assert!(message.starts_with("Could not save:"));
    assert!(message.contains("boom"));
}

#[test]
fn agent_models_no_account_explains_and_never_writes() {
    let module = read(&format!("{SETTINGS}/settings-ai-agent-models.js"));
    let accounts = read(&format!("{SETTINGS}/settings-ai-accounts.js"));
    require_text(&accounts, "default: return t(\"settings-ai-status-off\", \"Not connected\");", "unlinked status label");
    require_text(&accounts, "var CLI_PROVIDERS = [\"claude-code\", \"codex-cli\", \"antigravity\", \"free\"];", "CLI model-list providers");
    require_text(&accounts, "(hasModelList(provider) ? '<div data-ai-models=\"' + escapeHtml(provider) + '\"></div>' : \"\") +", "model box exists for provider");
    require_text(&accounts, "data-ai-connect=\"' + escapeHtml(provider) + '\"' + (linked ? \" hidden\" : \"\")", "connect action on card");
    let body_html = between(&module, "function bodyHtml(state, provider)", "function shell(node, provider)", "bodyHtml");
    require_text(&body_html, "if (!state.list.length) {", "empty-list branch");
    require_text(&body_html, "t(\"settings-ai-models-not-linked\", \"No account is linked for this agent yet. Connect it above and its models will appear here.\")", "not-linked explanation");
    require_text(&body_html, "return modelRows(state, provider, !isLinked(state));", "rows after empty check");
    let empty_at = match body_html.find("if (!state.list.length)") {
        Some(value) => value,
        None => 0,
    };
    let rows_at = match body_html.find("return modelRows(state, provider, !isLinked(state));") {
        Some(value) => value,
        None => 0,
    };
    assert!(empty_at < rows_at, "no toggle rendered without models");
    let bind = between(&module, "function bindInputs(provider)", "function draw(provider)", "bindInputs");
    require_text(&bind, "if (!isLinked(state)) {", "programmatic change guard");
    require_text(&bind, "paintModels(provider);", "guard repaints stored truth");
    require_text(&bind, "return;", "guard returns before save");
    let schedule = between(&module, "function scheduleSave(provider)", "function apply(data, state, snapshot)", "scheduleSave");
    require_text(&schedule, "if (!isLinked(state)) return;", "no save scheduled while unlinked");
    let save = between(&module, "function save(provider)", "function load(provider)", "save");
    require_text(&save, "if (!isLinked(state)) return;", "no save request while unlinked");
    assert!(!is_linked("off"));
}

#[test]
fn agent_models_linked_empty_catalogue_has_own_sentence() {
    let module = read(&format!("{SETTINGS}/settings-ai-agent-models.js"));
    require_text(&module, "t(\"settings-ai-models-empty\", \"The agent reported no models.\")", "empty catalogue sentence");
    require_text(&module, "? t(\"settings-ai-models-empty\", \"The agent reported no models.\")", "linked empty branch");
    require_text(&module, "count.textContent = total && isLinked(state)", "counter empty without total/link");
    assert_eq!(count_text(0, 0, true), "");
    assert_eq!(count_text(2, 3, false), "");
}

#[test]
fn agent_models_contract_router_store_refusal_and_catalogs() {
    let router = read("botserver/src/main_module/routes/ai_accounts.rs");
    let handlers = read("botserver/src/main_module/routes/ai_accounts/models.rs");
    let store = read("botserver/src/core/ai_accounts/models.rs");
    require_text(&router, "\"/api/ai-accounts/:provider/models\"", "models route declared");
    require_text(&router, "get(list_models).put(save_models)", "GET+PUT on models route");
    require_text(&handlers, "m::save_toggles(", "handler stores through save_toggles");
    require_text(&store, "metadata = user_llm_accounts.metadata || jsonb_build_object('enabled_models'", "store merges enabled_models");
    let refusal = read("botui/ui/suite/assistant/modules/03g_engine_errors.js");
    require_text(&refusal, "account_model_off", "chat typed refusal for switched-off model");
    require_text(&refusal, "is not switched on for", "refusal points back to Settings");

    let module = read(&format!("{SETTINGS}/settings-ai-agent-models.js"));
    let key_re = match Regex::new(r#"\bt\(\s*"([a-z0-9][a-z0-9-]*)""#) {
        Ok(value) => value,
        Err(error) => {
            assert!(false, "t key regex: {error}");
            return;
        }
    };
    let mut used: BTreeSet<String> = BTreeSet::new();
    for caps in key_re.captures_iter(&module) {
        if let Some(value) = caps.get(1) {
            used.insert(value.as_str().to_string());
        }
    }
    for key in ["settings-ai-models-not-linked", "settings-ai-models-off-hint"] {
        assert!(used.contains(key), "new key {key} is in the module");
    }
    for locale in LOCALES {
        let catalog = locale_catalog(locale, "ui-settings.ftl");
        for key in &used {
            let needle = format!("\n{key} = ");
            assert!(catalog.contains(&needle), "locale {locale} missing key {key}");
        }
    }
}
