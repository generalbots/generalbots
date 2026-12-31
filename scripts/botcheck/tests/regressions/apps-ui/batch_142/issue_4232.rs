use super::support::{count_matches, forbid_text, find_index, read, require_text};
use serde_json::{json, Value};
use std::collections::BTreeMap;

const JS_PATH: &str = "botui/ui/cloud/js/cloud-bot-create.js";
const PREFIX: &str = "gb.botCreate.draft.v1:";
const DRAFT_FIELDS: &[&str] = &["creation_id", "bot_name", "template", "workspace_id"];

fn normalize_name(raw: &str) -> String {
    let lowered = raw.trim().to_lowercase();
    let mut out = String::new();
    for ch in lowered.chars() {
        let ch = if ch == ' ' { '-' } else { ch };
        if !(ch.is_ascii_lowercase() || ch.is_ascii_digit() || matches!(ch, '.' | '_' | '-')) {
            continue;
        }
        if ch == '-' && (out.is_empty() || out.ends_with('-')) {
            continue;
        }
        out.push(ch);
    }
    while out.ends_with('-') {
        out.pop();
    }
    out
}

fn validate_name(raw: &str) -> (bool, String, String) {
    let value = normalize_name(raw);
    if value.is_empty() {
        return (
            false,
            String::new(),
            "Enter a bot name with at least one letter or digit.".to_string(),
        );
    }
    if value.chars().count() > 63 {
        return (
            false,
            value,
            "The bot address must be 63 characters or fewer.".to_string(),
        );
    }
    (true, value, String::new())
}

fn safe_draft_key(key: &str) -> bool {
    if !DRAFT_FIELDS.contains(&key) {
        return false;
    }
    let lower = key.to_lowercase();
    !["token", "password", "secret", "email", "authorization", "cookie"]
        .iter()
        .any(|marker| lower.contains(marker))
}

fn value_to_string(value: &Value) -> Option<String> {
    match value {
        Value::String(text) => Some(text.clone()),
        Value::Number(number) => Some(number.to_string()),
        Value::Bool(flag) => Some(flag.to_string()),
        _ => None,
    }
}

fn scrub_draft(input: Option<&Value>) -> BTreeMap<String, String> {
    let mut draft = BTreeMap::new();
    let Some(Value::Object(map)) = input else {
        return draft;
    };
    for key in DRAFT_FIELDS {
        if !safe_draft_key(key) {
            continue;
        }
        let Some(value) = map.get(*key) else {
            continue;
        };
        if value.is_null() {
            continue;
        }
        let Some(mut text) = value_to_string(value) else {
            continue;
        };
        if *key == "bot_name" {
            text = normalize_name(&text);
        }
        if matches!(*key, "creation_id" | "workspace_id" | "template")
            && text.chars().count() > 200
        {
            continue;
        }
        draft.insert((*key).to_string(), text);
    }
    draft
}

fn draft_key(workspace_id: Option<&str>) -> String {
    let scope = match workspace_id {
        Some(value) if !value.is_empty() => value,
        _ => "default",
    };
    format!("{PREFIX}{scope}")
}

fn draft_to_value(draft: &BTreeMap<String, String>) -> Value {
    let mut map = serde_json::Map::new();
    for (key, value) in draft {
        map.insert(key.clone(), Value::String(value.clone()));
    }
    Value::Object(map)
}

struct DraftStore {
    storage: BTreeMap<String, String>,
    next_id: usize,
}

impl DraftStore {
    fn new() -> Self {
        Self {
            storage: BTreeMap::new(),
            next_id: 1,
        }
    }
    fn save(&mut self, workspace_id: Option<&str>, draft: &Value) -> BTreeMap<String, String> {
        let mut clean = scrub_draft(Some(draft));
        let has_id = matches!(clean.get("creation_id"), Some(value) if !value.is_empty());
        if !has_id {
            let id = format!("generated-{}", self.next_id);
            self.next_id += 1;
            clean.insert("creation_id".to_string(), id);
        }
        if let Ok(serialized) = serde_json::to_string(&draft_to_value(&clean)) {
            self.storage.insert(draft_key(workspace_id), serialized);
        }
        clean
    }
    fn load(&self, workspace_id: Option<&str>) -> BTreeMap<String, String> {
        let Some(raw) = self.storage.get(&draft_key(workspace_id)) else {
            return BTreeMap::new();
        };
        match serde_json::from_str::<Value>(raw) {
            Ok(value) => scrub_draft(Some(&value)),
            Err(_) => BTreeMap::new(),
        }
    }
    fn clear(&mut self, workspace_id: Option<&str>) {
        self.storage.remove(&draft_key(workspace_id));
    }
}

fn address_preview(raw: &str) -> String {
    normalize_name(raw)
}

#[test]
fn issue_4232_bot_create_normalizes_names_and_contracts() {
    let js = read(JS_PATH);
    require_text(&js, "#4232", "issue marker");
    require_text(&js, "root.GBBotCreate = factory();", "browser export");
    require_text(&js, "module.exports = factory();", "CommonJS export");
    require_text(&js, "var STORAGE_PREFIX = \"gb.botCreate.draft.v1:\";", "draft prefix");
    require_text(
        &js,
        "var DRAFT_FIELDS = [\"creation_id\", \"bot_name\", \"template\", \"workspace_id\"];",
        "allowed draft fields",
    );
    require_text(
        &js,
        "var SECRET_FIELD = /(token|password|secret|email|authorization|cookie)/i;",
        "secret field filter",
    );
    require_text(&js, "var MAX_ADDRESS = 63;", "address limit");
    for export in [
        "normalizeName: normalizeName",
        "validateName: validateName",
        "newCreationId: newCreationId",
        "scrubDraft: scrubDraft",
        "draftKey: draftKey",
        "createDraftStore: createDraftStore",
        "collectDraft: collectDraft",
        "applyDraft: applyDraft",
        "updateAddressPreview: updateAddressPreview",
        "applySuggestion: applySuggestion",
        "focusFirstAutofocus: focusFirstAutofocus",
        "init: init",
    ] {
        require_text(&js, export, "bot create export");
    }
    for forbidden in ["fetch(", "XMLHttpRequest", "localStorage", "sessionStorage"] {
        forbid_text(&js, forbidden, "cloud-bot-create uses injected storage only");
    }
    require_text(&js, "cryptoObj.randomUUID", "crypto uuid v4");
    require_text(&js, "cryptoObj.getRandomValues", "fallback crypto random");
    require_text(&js, "bytes[6] = (bytes[6] & 0x0f) | 0x40;", "uuid version bits");
    require_text(&js, "bytes[8] = (bytes[8] & 0x3f) | 0x80;", "uuid variant bits");
    require_text(&js, "\"00000000-0000-4000-8000-\"", "non-crypto fallback id");
    require_text(&js, "\"Enter a bot name with at least one letter or digit.\"", "empty-name copy");
    require_text(
        &js,
        "\"The bot address must be \" + MAX_ADDRESS + \" characters or fewer.\"",
        "overlong-name copy",
    );

    assert_eq!(normalize_name("  My Assistant  "), "my-assistant");
    assert_eq!(normalize_name("Acme_Inc.V2"), "acme_inc.v2");
    assert_eq!(normalize_name("<svg/onload=alert(1)>"), "svgonloadalert1");
    assert_eq!(normalize_name("---Hello---World---"), "hello-world");
    assert_eq!(normalize_name("a  b"), "a-b");
    assert_eq!(normalize_name("A--B"), "a-b");
    assert_eq!(normalize_name(" !!! "), "");
    assert_eq!(normalize_name(""), "");

    let (ok, address, message) = validate_name("  My Assistant  ");
    assert!(ok);
    assert_eq!(address, "my-assistant");
    assert_eq!(message, "");
    let (ok, address, message) = validate_name("<>\"'\\");
    assert!(!ok);
    assert_eq!(address, "");
    assert_eq!(message, "Enter a bot name with at least one letter or digit.");
    let long = "a".repeat(64);
    let (ok, address, message) = validate_name(&long);
    assert!(!ok);
    assert_eq!(address, long);
    assert_eq!(message, "The bot address must be 63 characters or fewer.");
    let boundary = "a".repeat(63);
    assert!(validate_name(&boundary).0);
    assert_eq!(address_preview("  My Assistant  "), "my-assistant");
    assert_eq!(address_preview("!!!"), "");
}

#[test]
fn issue_4232_bot_create_scrubs_drafts_and_wires_sheet() {
    let js = read(JS_PATH);
    assert_eq!(draft_key(None), "gb.botCreate.draft.v1:default");
    assert_eq!(draft_key(Some("")), "gb.botCreate.draft.v1:default");
    assert_eq!(draft_key(Some("ws-9")), "gb.botCreate.draft.v1:ws-9");
    require_text(&js, "var scope = workspaceId == null || workspaceId === \"\" ? \"default\" : String(workspaceId);", "default draft scope");

    let scrubbed = scrub_draft(Some(&json!({
        "creation_id": "c-1",
        "bot_name": "  My Assistant  ",
        "template": "core/default.gbai",
        "workspace_id": 42,
        "password": "leak",
        "token": "leak",
        "email": "leak@example.com",
        "secret": "leak",
        "extra": "dropped"
    })));
    assert_eq!(scrubbed.get("creation_id").map(String::as_str), Some("c-1"));
    assert_eq!(scrubbed.get("bot_name").map(String::as_str), Some("my-assistant"));
    assert_eq!(scrubbed.get("template").map(String::as_str), Some("core/default.gbai"));
    assert_eq!(scrubbed.get("workspace_id").map(String::as_str), Some("42"));
    assert_eq!(scrubbed.len(), 4);
    for dropped in ["password", "token", "email", "secret", "extra"] {
        assert!(!scrubbed.contains_key(dropped), "{dropped} must not be persisted");
    }
    let omitted = scrub_draft(Some(&json!({
        "creation_id": null,
        "template": "x".repeat(201),
        "workspace_id": "w-1",
        "bot_name": null
    })));
    assert_eq!(omitted.get("workspace_id").map(String::as_str), Some("w-1"));
    assert_eq!(omitted.len(), 1);
    let boundary = scrub_draft(Some(&json!({"template": "x".repeat(200)})));
    assert_eq!(boundary.get("template").map(String::len), Some(200));
    assert_eq!(scrub_draft(Some(&json!(["array"]))).len(), 0);
    assert_eq!(scrub_draft(None).len(), 0);

    let mut store = DraftStore::new();
    let saved = store.save(
        Some("ws-9"),
        &json!({"bot_name": "Zephyr", "template": "core/default.gbai", "token": "no"}),
    );
    assert_eq!(saved.get("bot_name").map(String::as_str), Some("zephyr"));
    assert_eq!(saved.get("creation_id").map(String::as_str), Some("generated-1"));
    assert!(!saved.contains_key("token"));
    let loaded = store.load(Some("ws-9"));
    assert_eq!(loaded, saved);
    assert_eq!(store.load(Some("other-workspace")).len(), 0);
    let replayed = store.save(
        Some("ws-9"),
        &json!({"creation_id": "keep-id", "bot_name": "New Name"}),
    );
    assert_eq!(replayed.get("creation_id").map(String::as_str), Some("keep-id"));
    store.clear(Some("ws-9"));
    assert_eq!(store.load(Some("ws-9")).len(), 0);

    require_text(&js, "function sheet() { return doc.getElementById ? doc.getElementById(\"bot-sheet\") : null; }", "sheet lookup");
    require_text(&js, "if (previousFocus && typeof previousFocus.focus === \"function\") previousFocus.focus();", "restore focus");
    require_text(&js, "if (el) el.innerHTML = \"\";", "sheet close clears markup");
    require_text(&js, "if (!event || event.key !== \"Escape\") return;", "Escape handler");
    require_text(&js, "if (!el || !el.innerHTML) return;", "Escape only closes an open sheet");
    require_text(&js, "if (form && store) saveFormDraft(store, form);", "draft saved before close");
    require_text(&js, "if (scope) store.save(scope, collectDraft(form));", "only scoped form drafts are stored");
    require_text(&js, "delete draft.workspace_id;", "draft cannot redirect a server-selected workspace");
    require_text(&js, "target.closest(\"[data-bot-create-cancel]\") || target.closest(\"[data-bot-create-back]\")", "cancel/back handling");
    require_text(&js, "target.closest(\"[data-bot-create-suggestion]\")", "suggestion handling");
    require_text(&js, "suggestion.getAttribute(\"data-bot-create-suggestion\")", "suggestion value");
    require_text(&js, "var compare = target.closest ? target.closest(\".bot-create-compare a\") : null;", "compare link saves draft");
    require_text(&js, "target.matches(\"[data-bot-create-name]\")", "input listener scopes to name field");
    require_text(&js, "previousFocus = doc.activeElement || previousFocus;", "remember opener before request");
    require_text(&js, "focusFirstAutofocus(scope);", "focus new ready tile after swap");
    let bindings = [
        ("keydown", "onKeydown"),
        ("click", "onClick"),
        ("input", "onInput"),
        ("htmx:beforeRequest", "onBeforeRequest"),
        ("htmx:configRequest", "configureRequest"),
        ("htmx:beforeSwap", "beforeSwap"),
        ("htmx:afterSwap", "onAfterSwap"),
    ];
    for method in ["addEventListener", "removeEventListener"] {
        assert_eq!(count_matches(&js, &format!("doc.{method}(")), bindings.len());
        for (event, handler) in bindings {
            require_text(&js, &format!(r#"doc.{method}("{event}", {handler})"#), "paired sheet listener");
        }
        require_text(&js, &format!(r#"events.{method}("gb:cloud-new-bot", openSheet)"#), "sheet opener");
    }
    let autofocus = find_index(&js, "container.querySelector(\"[data-autofocus]\")", "primary autofocus target");
    let open_id = find_index(&js, "container.querySelector(\"[data-bot-open-id]\")", "ready-tile fallback target");
    assert!(autofocus < open_id, "data-autofocus is preferred before data-bot-open-id");
    require_text(&js, "form.querySelector(\"[data-bot-create-name]\") || form.querySelector('[name=\"bot_name\"]')", "name field fallback");
    require_text(&js, "var preview = form.querySelector(\"[data-bot-address-preview]\");", "address preview element");
    require_text(&js, "var value = form.querySelector(\"[data-bot-address-value]\");", "address preview value element");
    require_text(&js, "value.textContent = normalized;", "address preview uses text content");
    require_text(&js, "preview.hidden = !normalized;", "address preview visibility toggle");
    forbid_text(&js, "preview.textContent = normalized", "localized address preview markup is preserved");
    require_text(&js, "if (typeof input.focus === \"function\") input.focus();", "suggestion focuses name input");
    require_text(&js, "destroy: function ()", "destroy removes listeners");
    require_text(&js, "return {", "init returns helper state");
}
