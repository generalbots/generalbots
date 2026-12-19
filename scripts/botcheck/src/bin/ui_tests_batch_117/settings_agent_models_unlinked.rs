use super::support::{
    between, forbid_match, forbid_text, locale_catalog, read, require_match, require_text, LOCALES,
};
use regex::Regex;

const SETTINGS: &str = "botui/ui/suite/settings";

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

fn count_text(active: usize, total: usize, linked: bool) -> String {
    if total > 0 && linked {
        format!("{active} of {total} on")
    } else {
        String::new()
    }
}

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

fn assert_unlinked_write_guards(module: &str) {
    let bind = between(module, "function bindInputs(provider)", "function draw(provider)", "bindInputs");
    require_text(&bind, "if (!isLinked(state)) {", "programmatic change guard");
    require_text(&bind, "paintModels(provider);", "guard repaints stored truth");
    require_text(&bind, "return;", "guard returns before write");
    let schedule = between(module, "function scheduleSave(provider)", "function apply(data, state, snapshot)", "scheduleSave");
    require_text(&schedule, "if (!isLinked(state)) return;", "no save scheduled while unlinked");
    let guard_at = match schedule.find("if (!isLinked(state)) return;") {
        Some(value) => value,
        None => 0,
    };
    let timer_at = match schedule.find("state.timer = setTimeout(") {
        Some(value) => value,
        None => 0,
    };
    assert!(guard_at < timer_at, "unlinked guard precedes timer scheduling");
    let save = between(module, "function save(provider)", "function load(provider)", "save");
    require_text(&save, "if (!isLinked(state)) return;", "no save request while unlinked");
    let save_guard = match save.find("if (!isLinked(state)) return;") {
        Some(value) => value,
        None => 0,
    };
    let put_at = match save.find("message(provider, \"info\", t(\"settings-ai-models-saving\", \"Saving\u{2026}\"));") {
        Some(value) => value,
        None => 0,
    };
    assert!(save_guard < put_at, "unlinked guard precedes the save message/PUT");
}

#[test]
fn unlinked_preview_is_visible_read_only_and_explained() {
    let module = read(&format!("{SETTINGS}/settings-ai-agent-models.js"));
    let accounts = read(&format!("{SETTINGS}/settings-ai-accounts.js"));
    require_text(&accounts, "default: return t(\"settings-ai-status-off\", \"Not connected\");", "account shown as not connected");
    require_text(&module, "if (!state.loaded && !state.loading) load(provider);", "catalogue read even while unlinked");
    require_text(&accounts, "modelPanels.mount(account.provider, account.status);", "mount runs for every account status");
    let body_html = between(&module, "function bodyHtml(state, provider)", "function shell(node, provider)", "bodyHtml");
    require_text(&body_html, "return modelRows(state, provider, !isLinked(state));", "catalogue visible instead of hidden");
    require_text(&module, "state.list.map(function (model) {", "rows keep server order");
    require_text(&module, "var locked = readOnly ? ' disabled aria-disabled=\"true\"' : \"\";", "every switch disabled read-only");
    require_text(&module, "t(\"settings-ai-models-agent-default\", \"Agent default\")", "agent default named");
    require_text(&module, "t(\"settings-ai-models-default-chip\", \"Default\")", "agent default badged");
    require_text(&module, "body.setAttribute(\"data-ai-models-readonly\", isLinked(state) ? \"false\" : \"true\");", "read-only marker on group");
    assert_unlinked_write_guards(&module);
    require_text(&module, "input.checked = !!state.on[input.getAttribute(\"data-ai-model-id\")];", "programmatic flip repainted from stored truth");
    require_text(&module, "t(\"settings-ai-models-preview-hint\", \"Read-only for now: the chat menu only lists models of a connected agent. These are the models it will offer once you connect it above.\")", "preview explanation");
    require_text(&module, "if (off) off.hidden = !linked;", "linked-only rule hidden while unlinked");
    require_text(&module, "if (preview) preview.hidden = linked;", "preview hint hidden when linked");
    require_text(&module, "? t(\"settings-ai-models-title\", \"Models in the chat menu\")", "linked title");
    require_text(&module, ": t(\"settings-ai-models-preview-title\", \"Models this agent offers\");", "preview title");
    require_text(&module, "? t(\"settings-ai-models-tip\", \"Switch on the models of this agent that should appear in the chat menu.\")", "linked tip");
    require_text(&module, ": t(\"settings-ai-models-preview-tip\", \"Connect the account above to choose which of these models appear in the chat menu.\");", "preview tip");
    require_text(&module, "count.textContent = total && isLinked(state)", "counter hidden while unlinked");

    let card = between(&accounts, "function card(account)", "function render(accounts)", "card");
    require_text(&card, "data-ai-connect=\"' + escapeHtml(provider) + '\"' + (linked ? \" hidden\" : \"\")", "connect action on card");
    require_match(
        &card,
        r#"\(linked\s*\?\s*'<button[^']*data-ai-use-chat="#,
        "use in chat only offered for linked agents",
    );

    assert!(!is_linked("unlinked"));
    assert!(!is_linked("connecting"));
    assert!(is_linked("linked"));
    assert!(hint_text(false).contains("only lists models of a connected agent"));
    assert!(hint_text(true).contains("refused as switched off"));
    assert_eq!(count_text(2, 3, false), "");
    assert_eq!(count_text(2, 3, true), "2 of 3 on");
}

#[test]
fn connecting_accounts_are_read_only_and_never_write() {
    let module = read(&format!("{SETTINGS}/settings-ai-agent-models.js"));
    let accounts = read(&format!("{SETTINGS}/settings-ai-accounts.js"));
    require_text(&accounts, "var CLI_PROVIDERS = [\"claude-code\", \"codex-cli\", \"antigravity\", \"free\"];", "both agents expose catalogues");
    require_text(&accounts, "modelPanels.mount(account.provider, account.status);", "both catalogues are mounted");
    require_text(&module, "return state.status === \"linked\";", "only linked status is writable");
    require_text(&module, "var locked = readOnly ? ' disabled aria-disabled=\"true\"' : \"\";", "connecting switches disabled");
    require_text(&module, "body.setAttribute(\"data-ai-models-readonly\", isLinked(state) ? \"false\" : \"true\");", "connecting rows render read-only");
    assert_unlinked_write_guards(&module);
    assert!(!is_linked("connecting"));
    assert!(!is_linked("unlinked"));
    assert_eq!(count_text(1, 2, false), "");
}

#[test]
fn linking_after_preview_reloads_and_makes_switches_writable() {
    let module = read(&format!("{SETTINGS}/settings-ai-agent-models.js"));
    require_text(&module, "if (state.status !== next) {", "mount invalidates on status change");
    require_text(&module, "state.loaded = false;", "listing invalidated on status change");
    require_text(&module, "state.status = next;", "status updated");
    let status_change = match module.find("if (state.status !== next) {") {
        Some(value) => value,
        None => 0,
    };
    let status_set = match module.find("state.status = next;") {
        Some(value) => value,
        None => 0,
    };
    let reload = match module.find("if (!state.loaded && !state.loading) load(provider);") {
        Some(value) => value,
        None => 0,
    };
    assert!(status_change < status_set && status_set < reload, "linking re-reads the list");
    require_text(&module, "var locked = readOnly ? ' disabled aria-disabled=\"true\"' : \"\";", "read-only lock is conditional");
    require_text(&module, "body.setAttribute(\"data-ai-models-readonly\", isLinked(state) ? \"false\" : \"true\");", "read-only marker clears");
    require_text(&module, "if (off) off.hidden = !linked;", "real rule replaces preview note");
    require_text(&module, "t(\"settings-ai-models-off-hint\", \"A model switched off leaves the chat menu; a conversation that still has it selected is refused as switched off and points back here.\")", "real rule copy");
    require_text(&module, "body: JSON.stringify({ enabled: enabled }),", "documented write body");
    require_text(&module, "var enabled = state.list.filter(function (model) { return state.on[model.id]; }).map(function (model) { return model.id; });", "payload from full state");
    assert!(is_linked("linked"));
    assert_eq!(payload(&["default", "opus"]), r#"{"enabled":["default","opus"]}"#);
    assert_eq!(count_text(2, 3, true), "2 of 3 on");
}

#[test]
fn unlinked_empty_catalogue_shows_sentence_and_no_rows() {
    let module = read(&format!("{SETTINGS}/settings-ai-agent-models.js"));
    require_text(&module, "t(\"settings-ai-models-not-linked\", \"No account is linked for this agent yet. Connect it above and its models will appear here.\")", "missing account sentence");
    let body_html = between(&module, "function bodyHtml(state, provider)", "function shell(node, provider)", "bodyHtml");
    let empty_at = match body_html.find("if (!state.list.length) {") {
        Some(value) => value,
        None => 0,
    };
    let rows_at = match body_html.find("return modelRows(state, provider, !isLinked(state));") {
        Some(value) => value,
        None => 0,
    };
    assert!(empty_at < rows_at, "no row is invented for an empty catalogue");
    assert_unlinked_write_guards(&module);
    assert!(hint_text(false).starts_with("Read-only for now"));
}

#[test]
fn unlinked_server_facts_hold() {
    let handlers = read("botserver/src/main_module/routes/ai_accounts/models.rs");
    let store = read("botserver/src/core/ai_accounts/models.rs");
    let accounts = read("botserver/src/core/ai_accounts/db.rs");
    let migration = read("botserver/migrations/6.8.4-user-llm-accounts/up.sql");
    let list_body = between(&handlers, "pub async fn list_models", "pub async fn save_models", "list_models");
    forbid_text(&list_body, "linked_account", "GET models has no linked check");
    forbid_text(&list_body, "is_linked", "GET models has no is_linked check");
    require_text(&accounts, "\"status\": \"unlinked\"", "unlisted provider renders as unlinked");
    require_text(&store, "super::linked_account(pool, user_id, provider)?;", "chat menu only takes linked account models");
    require_text(&store, "INSERT INTO user_llm_accounts (user_id, provider, metadata, updated_at)", "PUT insert statement");
    require_text(&migration, "status TEXT NOT NULL DEFAULT 'unlinked'", "new row defaults to unlinked");
    let mark_linked = between(&accounts, "pub fn mark_linked", "pub fn is_subscription_provider", "mark_linked");
    require_text(&mark_linked, "ON CONFLICT (user_id, provider) DO UPDATE SET", "mark_linked upserts");
    forbid_text(&mark_linked, "metadata", "mark_linked must not touch metadata");
}

#[test]
fn unlinked_preview_catalog_keys_and_fallbacks() {
    let module = read(&format!("{SETTINGS}/settings-ai-agent-models.js"));
    let keys = [
        "settings-ai-models-preview-title",
        "settings-ai-models-preview-tip",
        "settings-ai-models-preview-hint",
    ];
    for key in keys {
        let call = format!("t(\"{key}\"");
        require_text(&module, &call, "module asks for preview key through gbT");
        let fallback = format!(r#"t\("{}", "[^"]+""#, key);
        require_match(&module, &fallback, "preview sentence has an English fallback");
    }
    for locale in LOCALES {
        let catalog = locale_catalog(locale, "ui-settings.ftl");
        for key in keys {
            let needle = format!("\n{key} = ");
            assert!(catalog.contains(&needle), "catalog {locale} missing {key}");
        }
    }
    forbid_match(&module, r#"textContent\s*=\s*""#, "no literal text written into the panel");
    let rx = match Regex::new(r#"t\("settings-ai-models-preview-(?:title|tip|hint)", "[^"]+""#) {
        Ok(value) => value,
        Err(error) => {
            assert!(false, "preview fallback regex: {error}");
            return;
        }
    };
    assert_eq!(rx.captures_iter(&module).count(), keys.len(), "every preview sentence has a fallback");
}
