use super::support::{locale_catalog, read, require_text, LOCALES};
use regex::Regex;
use std::collections::BTreeMap;

const CATALOGS: [&str; 3] = [
    "settings-agent-runtime.ftl",
    "settings-licenses.ftl",
    "chat-agent-gate.ftl",
];

fn keys_of(source: &str) -> Vec<String> {
    let mut found: Vec<String> = Vec::new();
    let call_re = match Regex::new(r#"\bt\(\s*"([a-z0-9][a-z0-9-]*)""#) {
        Ok(re) => re,
        Err(error) => {
            assert!(false, "t() key regex: {error}");
            return found;
        }
    };
    for cap in call_re.captures_iter(source) {
        if let Some(key) = cap.get(1) {
            let value = key.as_str().to_string();
            if !found.contains(&value) {
                found.push(value);
            }
        }
    }
    let html_re = match Regex::new(
        r#"data-i18n(?:-title|-aria-label|-placeholder)?="([a-z0-9][a-z0-9-]*)""#,
    ) {
        Ok(re) => re,
        Err(error) => {
            assert!(false, "data-i18n key regex: {error}");
            return found;
        }
    };
    for cap in html_re.captures_iter(source) {
        if let Some(key) = cap.get(1) {
            let value = key.as_str().to_string();
            if !found.contains(&value) {
                found.push(value);
            }
        }
    }
    found
}

fn has(source: &str, needle: &str, message: &str) {
    require_text(source, needle, message);
}

fn js_line_count(source: &str) -> usize {
    source.split('\n').count()
}

#[test]
fn agent_runtime_parity_wiring_and_commands() {
    let settings_index = read("botui/ui/suite/settings/index.html");
    let settings_sidebar = read("botui/ui/suite/settings/partials/00_sidebar.html");
    let nav = read("botui/ui/suite/settings/nav-registry.js");
    let runtime = read("botui/ui/suite/settings/settings-agent-runtime.js");
    let runtime_text = read("botui/ui/suite/settings/settings-agent-runtime-text.js");
    let licenses = read("botui/ui/suite/settings/settings-licenses.js");
    let agent_partial = read("botui/ui/suite/settings/partials/18_agent_runtime.html");
    let license_partial = read("botui/ui/suite/settings/partials/19_licenses.html");
    let gate = read("botui/ui/suite/chat/assistant-parity/08_agent_gate.js");
    let init = read("botui/ui/suite/chat/assistant-parity/99_init.js");

    has(&nav, "{ id: \"agent-runtime\"", "agent-runtime is a registered settings node");
    has(&nav, "{ id: \"licenses\"", "licenses is a registered settings node");
    has(&settings_sidebar, "showSection('agent-runtime', this)", "Settings nav opens agent-runtime");
    has(&settings_sidebar, "showSection('licenses', this)", "Settings nav opens licenses");
    has(&settings_index, "/suite/settings/partials/18_agent_runtime.html", "agent-runtime partial is loaded");
    has(&settings_index, "/suite/settings/partials/19_licenses.html", "licenses partial is loaded");
    for name in [
        "settings-agent-runtime-text.js",
        "settings-agent-runtime.js",
        "settings-licenses.js",
    ] {
        has(
            &settings_index,
            &format!("/suite/settings/{name}"),
            "settings script is wired into Settings",
        );
    }
    has(&agent_partial, "id=\"agent-runtime-card\" role=\"status\" aria-live=\"polite\"", "agent status is announced");
    has(&license_partial, "id=\"licenses-card\"", "licenses section has a render target");

    for (needle, label) in [
        ("fetch(\"/api/product\"", "status reuses the existing product endpoint"),
        ("1500", "poll interval is 1.5 s"),
        ("agent_runtime_status", "Tauri status command"),
        ("agent_runtime_install", "Tauri install command"),
        ("agent_runtime_remove", "Tauri remove command"),
        ("window.GBSettingsAgentRuntime", "public runtime API is exposed"),
        ("aria-live=\"polite\"", "progress region is announced"),
        ("GBSettingsOnSection", "runtime hooks the existing Settings nav"),
        ("fetch(\"/api/ui/agent-mode/settings\"", "Agent Mode settings use authenticated API"),
        ("method: \"PUT\"", "Agent Mode settings persist through PUT"),
        ("credentials: \"same-origin\"", "Agent Mode settings keep same-origin credentials"),
        ("if (!response.ok) throw new Error(\"HTTP \" + response.status)", "settings form waits for authorized GET"),
        ("/* non-admin users keep the status card only */", "unauthorized users keep status-only UI"),
    ] {
        has(&runtime, needle, label);
    }
    for field in ["vm_cpu", "vm_memory", "idle_timeout_secs", "max_snapshots_per_session", "vm_launch_wait_secs"] {
        has(&runtime, &format!("\"{field}\""), &format!("Agent Mode exposes {field}"));
    }

    has(&gate, "window.GBChatAssistantParity", "chat gate registers on parity namespace");
    has(&gate, "P.agentRuntimeReady", "Assistant's agentRuntimeReady equivalent exists");
    has(&gate, "window.ChatState", "gate reads classic chat state");
    has(&gate, "window.GBChatControls", "gate reads existing chat controls");
    has(&gate, "setAttribute(\"aria-live\", \"polite\")", "chat hint is announced");
    has(&gate, "/settings#agent-runtime", "hint links to Settings");
    for (pattern, label) in [
        (r"localStorage\s*[.\[]", "gate state stays in memory (no localStorage use)"),
        (r#"new\s+WebSocket|["']/ws["']"#, "gate never opens a second WebSocket"),
    ] {
        match Regex::new(pattern) {
            Ok(re) => assert!(!re.is_match(&gate), "{label}: matched /{pattern}/"),
            Err(error) => assert!(false, "bad regex {pattern}: {error}"),
        }
    }
    has(&init, "08_agent_gate.js", "99_init registers the ordered gate module");
    has(&init, "safe(\"agentGate\")", "99_init mounts the gate module");

    has(&licenses, "BASE = \"/suite/about/licenses/\"", "licenses read local suite copy");
    has(&licenses, "readText(\"NOTICE\")", "NOTICE is rendered");
    has(&licenses, "readText(\"LICENSES-desktop.md\")", "component record is rendered");
    match Regex::new(r"https?://") {
        Ok(re) => assert!(!re.is_match(&licenses), "licenses module performs no external fetch"),
        Err(error) => assert!(false, "bad url regex: {error}"),
    }

    let sources = [
        runtime.as_str(),
        runtime_text.as_str(),
        licenses.as_str(),
        agent_partial.as_str(),
        license_partial.as_str(),
        gate.as_str(),
    ];
    for (index, source) in sources.iter().enumerate() {
        let lines = js_line_count(*source);
        assert!(lines <= 540, "source {index} is {lines} lines (limit 540)");
        match Regex::new(r"https?://(cdn|unpkg|jsdelivr)") {
            Ok(re) => assert!(!re.is_match(*source), "no CDN reference in source {index}"),
            Err(error) => assert!(false, "bad cdn regex: {error}"),
        }
    }
}

#[test]
fn agent_runtime_parity_translation_keys_cover_all_locales() {
    let runtime = read("botui/ui/suite/settings/settings-agent-runtime.js");
    let runtime_text = read("botui/ui/suite/settings/settings-agent-runtime-text.js");
    let licenses = read("botui/ui/suite/settings/settings-licenses.js");
    let agent_partial = read("botui/ui/suite/settings/partials/18_agent_runtime.html");
    let license_partial = read("botui/ui/suite/settings/partials/19_licenses.html");
    let gate = read("botui/ui/suite/chat/assistant-parity/08_agent_gate.js");
    let sources = [
        runtime.as_str(),
        runtime_text.as_str(),
        licenses.as_str(),
        agent_partial.as_str(),
        license_partial.as_str(),
        gate.as_str(),
    ];

    let mut used_keys: Vec<String> = Vec::new();
    for source in sources {
        let keys = keys_of(source);
        for key in keys {
            if !used_keys.contains(&key) {
                used_keys.push(key);
            }
        }
    }
    assert!(used_keys.len() >= 20, "key extraction is non-vacuous ({} keys)", used_keys.len());

    let mut catalogs: BTreeMap<String, BTreeMap<String, String>> = BTreeMap::new();
    let line_re = match Regex::new(r"^([a-z0-9][a-z0-9-]*)\s*=\s*(.+)$") {
        Ok(re) => re,
        Err(error) => {
            assert!(false, "catalog line regex: {error}");
            return;
        }
    };
    for locale in LOCALES {
        let mut entries = BTreeMap::new();
        for name in CATALOGS {
            let source = locale_catalog(locale, name);
            for line in source.lines() {
                if let Some(cap) = line_re.captures(line) {
                    if let (Some(key), Some(value)) = (cap.get(1), cap.get(2)) {
                        entries.insert(
                            key.as_str().to_string(),
                            value.as_str().trim().to_string(),
                        );
                    }
                }
            }
        }
        catalogs.insert((*locale).to_string(), entries);
    }

    let key_re = match Regex::new(r"^[a-z0-9]+(-[a-z0-9]+)*$") {
        Ok(re) => re,
        Err(error) => {
            assert!(false, "key format regex: {error}");
            return;
        }
    };
    for key in &used_keys {
        assert!(key_re.is_match(key), "{key} is a hyphenated literal key");
        assert!(!key.starts_with("auto-"), "{key} is not machine-generated");
        for locale in LOCALES {
            let value = catalogs
                .get(*locale)
                .and_then(|entries| entries.get(key));
            match value {
                Some(text) if !text.is_empty() => {}
                _ => assert!(false, "{locale}/{key} has a non-empty value"),
            }
        }
    }
}
