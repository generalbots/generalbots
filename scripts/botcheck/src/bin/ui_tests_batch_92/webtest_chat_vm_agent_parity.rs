use super::support::{locale_catalog, read, require_match, require_text, suite};
use regex::Regex;
use std::collections::BTreeSet;

const LOCALES: &[&str] = &["en", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];
const BASE: &str = "botui/ui/suite/chat/assistant-parity/";
const MODULES: &[(&str, &str)] = &[
    ("06_consent_vm.js", "consentVm"),
    ("06b_vm_bar.js", "vmWait"),
    ("07_agent_subscribe.js", "agentSubscribe"),
];

#[test]
fn parity_modules_are_wired_without_second_socket_and_locale_keys_exist() {
    let html = suite("partials/chat.html");
    let init = suite("chat/assistant-parity/99_init.js");
    let mut sources: Vec<(String, String)> = Vec::new();

    let bar = read(&format!("{BASE}06b_vm_bar.js"));
    require_text(&bar, "P.vmAllBar", "merged all-bar module still exported");

    for &(file, name) in MODULES {
        let source = read(&format!("{BASE}{file}"));
        let tag = format!("<script defer src=\"/suite/chat/assistant-parity/{file}");
        let tag_at = html.find(&tag);
        let init_at = html.find("assistant-parity/99_init.js");
        assert!(
            tag_at.is_some(),
            "{file} is wired into partials/chat.html (deferred)"
        );
        assert!(
            tag_at.is_some()
                && init_at.is_some()
                && tag_at.unwrap_or(usize::MAX) < init_at.unwrap_or(0),
            "{file} loads before 99_init.js"
        );
        assert!(
            init.contains(&format!("safe(\"{name}\")")),
            "{name} is registered by 99_init.js safe(name).mount()"
        );
        require_match(
            &source,
            &format!(r"P\.{name}\s*=\s*\{{[^;]*mount:\s*function"),
            &format!("{file} exports P.{name}.mount()"),
        );
        let lines = source.split('\n').count();
        assert!(lines <= 450, "{file} is {lines} lines (limit 450)");
        for needle in ["new WebSocket", "ChatState.ws.send", "/ws"] {
            assert!(
                !source.contains(needle),
                "{file} must reuse chat's WebSocket, found: {needle}"
            );
        }
        sources.push((file.to_string(), source));
    }

    let vm = sources
        .iter()
        .find(|entry| entry.0 == "06_consent_vm.js")
        .map(|entry| entry.1.as_str())
        .unwrap_or("");
    let wait_and_bar = sources
        .iter()
        .find(|entry| entry.0 == "06b_vm_bar.js")
        .map(|entry| entry.1.as_str())
        .unwrap_or("");
    let agent = sources
        .iter()
        .find(|entry| entry.0 == "07_agent_subscribe.js")
        .map(|entry| entry.1.as_str())
        .unwrap_or("");

    assert!(
        !vm.contains("window.sendMessage"),
        "a VM decision never sends a chat continuation message"
    );
    assert!(
        vm.contains("\"gb-vm-consent-decision\"") && vm.contains("native_tools"),
        "VM decisions hand off through the native_tools contract event"
    );
    assert!(
        !vm.contains("data-decision=\"deny\"") || vm.contains("BUTTONS"),
        "VM offer buttons are built from the server offers"
    );
    assert!(
        vm.contains("setAttribute(\"role\", \"status\")")
            && vm.contains("setAttribute(\"aria-live\", \"polite\")"),
        "VM announcements use a polite status region"
    );
    assert!(
        wait_and_bar.contains("setAttribute(\"role\", \"status\")")
            && wait_and_bar.contains("setAttribute(\"aria-live\", \"polite\")"),
        "allow-all bar is a polite status region"
    );
    assert!(
        agent.contains("GBChatControls") && agent.contains("AgentMode"),
        "subscription lock reuses chat's agent switch, not a second toggle"
    );
    assert!(
        agent.contains("sub:") && agent.contains("\"/api/ai-accounts\""),
        "subscription agents reuse chat's linked-account surface"
    );
    assert!(
        wait_and_bar.contains("window.sendMessage = guarded")
            && wait_and_bar.contains("__gbVmSendGuard"),
        "send confirmation wraps the existing send function only once"
    );

    let key_re = match Regex::new(r#"\bt\(\s*"([a-z0-9][a-z0-9.-]*)""#) {
        Ok(re) => re,
        Err(error) => {
            assert!(false, "bad key regex: {error}");
            return;
        }
    };
    let mut used: BTreeSet<String> = BTreeSet::new();
    for (_, source) in &sources {
        for capture in key_re.captures_iter(source) {
            if let Some(key) = capture.get(1) {
                used.insert(key.as_str().to_string());
            }
        }
    }
    let keys: Vec<String> = used
        .into_iter()
        .filter(|key| key.starts_with("chat-vm-"))
        .collect();
    assert!(
        keys.len() >= 40,
        "expected the full VM/agent key set, got {}",
        keys.len()
    );

    let hyphen_re = match Regex::new(r"^[a-z0-9]+(?:-[a-z0-9]+)*$") {
        Ok(re) => re,
        Err(error) => {
            assert!(false, "bad hyphen regex: {error}");
            return;
        }
    };
    let catalogs: Vec<(&str, String)> = LOCALES
        .iter()
        .map(|locale| (*locale, locale_catalog(locale, "ui-shell.ftl")))
        .collect();
    for key in &keys {
        assert!(hyphen_re.is_match(key), "{key} must be hyphenated");
        assert!(
            !key.starts_with("auto-"),
            "{key} is an invented auto- key"
        );
        for entry in &catalogs {
            let locale = entry.0;
            let catalog = entry.1.as_str();
            let line_re = match Regex::new(&format!("(?m)^{} = (.+)$", regex::escape(key))) {
                Ok(re) => re,
                Err(error) => {
                    assert!(false, "bad locale regex for {key}: {error}");
                    return;
                }
            };
            let value = line_re
                .captures(catalog)
                .and_then(|capture| capture.get(1))
                .map(|value| value.as_str().trim().to_string())
                .unwrap_or_default();
            assert!(
                !value.is_empty(),
                "{locale}/{key} is missing or empty"
            );
            let count = catalog
                .lines()
                .filter(|line| line.starts_with(&format!("{key} = ")))
                .count();
            assert!(
                count == 1,
                "{locale}/{key} is defined {count} times"
            );
        }
    }
}
