use crate::support::{line_count, read_rel, regex, require};
use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

const LOCAL_TOKEN_READ: &str = r#"(?:localStorage|sessionStorage)\s*\.\s*getItem\s*\(\s*['"](?:gb-access-token|gb-ws-token|management_token|token|id_token|gb_token)['"]"#;

struct AppSpec {
    name: &'static str,
    files: &'static [&'static str],
    shared: &'static [&'static str],
}

const APPS: [AppSpec; 22] = [
    AppSpec { name: "approvals", files: &["approvals/modules/02_api.js"], shared: &["buildAuthHeaders"] },
    AppSpec { name: "assistant", files: &["assistant/modules/01_state.js"], shared: &["GBSecurity.getToken"] },
    AppSpec { name: "banking", files: &["banking/modules/01_core.js"], shared: &["GBSecurity.getToken"] },
    AppSpec { name: "automations", files: &["automations/automations-state.js", "automations/automations-render.js"], shared: &["buildAuthHeaders", "GBSession.fetch", "GBSecurity.getToken"] },
    AppSpec { name: "browser", files: &["browser/browser-nav.js", "browser/vm-tabs.js"], shared: &["buildAuthHeaders", "GBSecurity.getToken"] },
    AppSpec { name: "canvas", files: &["canvas/modules/02_canvas_render.js", "canvas/modules/04_canvas_export_api.js", "canvas/modules/05_project_draw.js", "canvas/modules/06_drive_draw.js"], shared: &["buildAuthHeaders"] },
    AppSpec { name: "events", files: &["events/00_api.js"], shared: &["buildAuthHeaders", "GBSecurity.getToken"] },
    AppSpec { name: "goals", files: &["goals/goals-inline.js", "goals/modules/10_goal_picker_model.js", "goals/modules/15_autotask_wizard.js"], shared: &["buildAuthHeaders", "GBShared.auth.headers"] },
    AppSpec { name: "hr", files: &["hr/modules/01_state_utils.js"], shared: &["GBSecurity.buildAuthHeaders", "GBSecurity.getToken"] },
    AppSpec { name: "integrations", files: &["integrations/modules/01_state.js", "integrations/modules/05b_runner_execute.js"], shared: &["buildAuthHeaders", "GBSecurity.getToken", "authHeaders"] },
    AppSpec { name: "links", files: &["links/links.js"], shared: &["buildAuthHeaders"] },
    AppSpec { name: "lists", files: &["lists/modules/04_preview.js"], shared: &["buildAuthHeaders"] },
    AppSpec { name: "memory", files: &["memory/memory-state.js"], shared: &["buildAuthHeaders", "GBSession.fetch"] },
    AppSpec { name: "migration", files: &["migration/modules/02_api.js", "migration/modules/07c_exec_stream.js"], shared: &["buildAuthHeaders"] },
    AppSpec { name: "notes", files: &["notes/notes.js"], shared: &["buildAuthHeaders"] },
    AppSpec { name: "people", files: &["people/modules/people-state/01_state_helpers.js", "people/modules/people-state/02b_contact_profile.js"], shared: &["GBSecurity.buildAuthHeaders", "GBSession.isAuthenticated"] },
    AppSpec { name: "photos", files: &["photos/photos.js", "photos/modules/03_email.js"], shared: &["buildAuthHeaders"] },
    AppSpec { name: "plan", files: &["plan/modules/01_state_helpers.js"], shared: &["GBSecurity.buildAuthHeaders", "GBSecurity.getToken"] },
    AppSpec { name: "pos", files: &["pos/pos.js"], shared: &["GBSecurity.getToken"] },
    AppSpec { name: "settings", files: &[
        "settings/settings-on-device-ai.js", "settings/settings-memory.js",
        "settings/settings-shared-links.js", "settings/settings-ledger.js",
        "settings/settings-vibe-slots.js", "settings/settings-ai-accounts.js",
        "settings/nav-registry.js", "settings/settings-preferences.js",
        "settings/settings-model.js", "settings/main/01_state.js",
        "settings/index-standalone-bootstrap.js", "settings/settings-instructions.js",
        "settings/settings-mcp.js", "settings/settings-ai-agent-models.js",
        "settings/settings-actions.js", "settings/settings-os.js",
        "settings/settings-limits.js", "settings/settings-vibe-limits.js",
        "settings/settings-sandbox-backends.js", "settings/settings-workspace-card.js",
        "settings/settings-network.js", "settings/settings-local-engine.js",
        "settings/settings-model-tuning.js", "settings/settings-skills.js",
        "js/display-controls.js", "js/os-update.js", "js/peripherals.js",
        "js/power-firmware.js", "js/session-status.js", "js/sound-controls.js",
        "js/time-controls.js", "js/weba-builder.js", "js/wifi-controls.js",
    ], shared: &["GBSecurity.getToken", "GBSecurity.buildAuthHeaders", "buildAuthHeaders"] },
    AppSpec { name: "terminal", files: &["js/terminal-session.js", "terminal/modules/01_vm_picker.js", "terminal/modules/02_terminal_tabs.js"], shared: &["buildAuthHeaders", "GBSession.fetch"] },
    AppSpec { name: "translation", files: &["translation/modules/02_api.js"], shared: &["buildAuthHeaders"] },
];

fn read_suite(root: &Path, rel: &str) -> Result<String, String> {
    read_rel(root, &format!("botui/ui/suite/{rel}"))
}

fn registry_ids(root: &Path) -> Result<Vec<String>, String> {
    let source = read_suite(root, "js/window-manager/01_registry.js")?;
    let start = source.find("const APPS_REGISTRY = [").ok_or_else(|| "APPS_REGISTRY literal not found".to_string())?;
    let tail = &source[start..];
    let end_rel = tail.find("];").ok_or_else(|| "APPS_REGISTRY terminator not found".to_string())?;
    let slice = &tail[..end_rel];
    let entry = regex(r#"\{ id: "([^"]+)""#)?;
    let ids = entry.captures_iter(slice).filter_map(|cap| cap.get(1).map(|m| m.as_str().to_string())).collect();
    Ok(ids)
}

fn walk_js(dir: &Path, out: &mut Vec<PathBuf>) -> Result<(), String> {
    if !dir.exists() {
        return Ok(());
    }
    let entries = fs::read_dir(dir).map_err(|error| format!("read_dir {}: {error}", dir.display()))?;
    for entry in entries {
        let entry = entry.map_err(|error| format!("read_dir entry: {error}"))?;
        let name = entry.file_name().to_string_lossy().to_string();
        if name == "vendor" || name == "tests" {
            continue;
        }
        let path = entry.path();
        if path.is_dir() {
            walk_js(&path, out)?;
        } else if name.ends_with(".js") {
            out.push(path);
        }
    }
    Ok(())
}

fn read_any(root: &Path, rels: &[&str]) -> Result<Option<(String, String)>, String> {
    for rel in rels {
        let path = root.join(rel);
        if path.is_file() {
            return Ok(Some(((*rel).to_string(), fs::read_to_string(&path).map_err(|e| format!("read {rel}: {e}"))?)));
        }
    }
    Ok(None)
}

pub fn run_3655(root: &Path) -> Result<(), String> {
    let token_re = regex(LOCAL_TOKEN_READ)?;
    require(token_re.is_match(r#"localStorage.getItem("gb-access-token")"#), "guard recognises access token")?;
    require(token_re.is_match("sessionStorage.getItem('management_token')"), "guard recognises management token")?;
    require(!token_re.is_match(r#"localStorage.getItem("gb-sticky-notes")"#), "guard ignores non-token keys")?;

    let ids = registry_ids(root)?;
    let unique: BTreeSet<String> = ids.iter().cloned().collect();
    require(ids.len() == 71, format!("expected 71 registry apps, found {}", ids.len()))?;
    require(unique.len() == ids.len(), "registry has duplicate ids")?;
    for id in ["automations", "canvas", "integrations", "lists", "memory", "notes", "photos", "terminal", "translation"] {
        require(unique.contains(id), format!("registry lost {id}"))?;
    }

    for spec in &APPS {
        for rel in spec.files {
            let source = read_suite(root, rel)?;
            let hits: Vec<String> = token_re.find_iter(&source).map(|m| m.as_str().to_string()).collect();
            require(hits.is_empty(), format!("{} still reads token storage in {rel}: {}", spec.name, hits.join(", ")))?;
            require(
                spec.shared.iter().any(|marker| source.contains(marker)),
                format!("{} {rel} does not call {}", spec.name, spec.shared.join(" or ")),
            )?;
        }
    }

    let regression = read_rel(root, "botui/ui/suite/tests/issue_3655_shared_session_offline.js")?;
    require(line_count(&regression) <= 450, "issue_3655 regression exceeds 450 lines")?;

    let integrations = read_suite(root, "integrations/modules/01_state.js")?;
    require(integrations.contains("security.buildAuthHeaders"), "integrations authHeaders does not delegate to GBSecurity")?;
    require(!integrations.contains("csrf_token="), "integrations still parses the csrf cookie itself")?;
    require(!integrations.contains("management_token"), "integrations still knows the legacy management token key")?;
    require(integrations.contains("namespace.hasSession"), "integrations lost cookie-session retry predicate")?;

    let picker = read_suite(root, "terminal/modules/01_vm_picker.js")?;
    let tabs = read_suite(root, "terminal/modules/02_terminal_tabs.js")?;
    require(picker.contains("GBSession.fetch"), "terminal VM lookups bypass GBSession.fetch")?;
    require(tabs.contains("terminalAuthHeaders"), "terminal requests lost shared header builder")?;
    require(!tabs.contains("localStorage.getItem('token')"), "terminal still reads legacy local token")?;

    let tokens = read_suite(root, "js/security-bootstrap/01_tokens.js")?;
    for (needle, label) in [
        ("buildAuthHeaders: function", "GBSecurity.buildAuthHeaders is missing"),
        ("getToken: function", "GBSecurity.getToken is missing"),
        ("getCsrfToken: function", "GBSecurity.getCsrfToken is missing"),
        ("fetch: function (input, init)", "GBSession.fetch is missing"),
    ] {
        require(tokens.contains(needle), label)?;
    }
    require(
        read_suite(root, "js/security-bootstrap/01a_token_storage.js")?.contains("gb-access-token"),
        "shared storage resolver lost access-token key",
    )?;
    let send_email = read_suite(root, "js/gb-send-email.js")?;
    require(send_email.contains("GBSecurity.buildAuthHeaders"), "GBSendEmail resolves credentials on its own")?;
    require(!send_email.contains("GBSession.headers"), "GBSendEmail calls removed GBSession.headers")?;

    let guard = read_any(root, &["scripts/check_suite_infrastructure.py", "scripts/botcheck/src/bin/check-suite-infrastructure.rs"])?
        .ok_or_else(|| "suite infrastructure coverage guard not found".to_string())?;
    let (guard_name, source) = guard;
    if guard_name.ends_with(".py") {
        let tuple = regex(r"REFERENCE_APPS = \(([\s\S]*?)\n\)")?;
        let caps = tuple.captures(&source).ok_or_else(|| "REFERENCE_APPS tuple not found".to_string())?;
        let block = caps.get(1).map(|m| m.as_str()).unwrap_or("");
        let guarded: BTreeSet<String> = regex(r#""([^"]+)""#)?
            .captures_iter(block)
            .filter_map(|cap| cap.get(1).map(|m| m.as_str().to_string()))
            .collect();
        for spec in &APPS {
            require(guarded.contains(spec.name), format!("coverage guard does not guard {}", spec.name))?;
        }
    } else {
        let tuple = regex(r"const REFERENCE_APPS: \[&str; \d+\] = \[([\s\S]*?)\];")?;
        let caps = tuple.captures(&source).ok_or_else(|| "REFERENCE_APPS constant not found".to_string())?;
        let block = caps.get(1).map(|m| m.as_str()).unwrap_or("");
        let guarded: BTreeSet<String> = regex(r#""([^"]+)""#)?
            .captures_iter(block)
            .filter_map(|cap| cap.get(1).map(|m| m.as_str().to_string()))
            .collect();
        for spec in &APPS {
            require(guarded.contains(spec.name), format!("Rust coverage guard does not guard {}", spec.name))?;
        }
    }
    for key in ["gb-access-token", "gb-ws-token", "management_token", "token", "id_token", "gb_token"] {
        require(source.contains(key), format!("coverage guard lost the {key} key"))?;
    }

    if guard_name.ends_with(".py") {
        require(source.contains("if ids != set(client):"), "inventory no longer validates static registry join")?;
        require(source.contains("client.keys() | server.keys() | deployed.keys()"), "inventory no longer joins catalogs")?;
    } else {
        require(source.contains("client.keys()"), "Rust inventory no longer joins client catalog")?;
        require(source.contains("server.keys()"), "Rust inventory no longer joins server catalog")?;
        require(source.contains("deployed.keys()"), "Rust inventory no longer joins deployed catalog")?;
        require(source.contains("client_ids"), "Rust inventory no longer validates static registry join")?;
    }

    let exceptions_block = if guard_name.ends_with(".py") {
        regex(r"SHARED_SESSION_EXCEPTIONS = \{([\s\S]*?)\n\}")?
            .captures(&source)
            .and_then(|cap| cap.get(1).map(|m| m.as_str().to_string()))
            .ok_or_else(|| "SHARED_SESSION_EXCEPTIONS is missing".to_string())?
    } else {
        regex(r"const SHARED_SESSION_EXCEPTIONS: \[\(&str, &str\); \d+\] = \[([\s\S]*?)\];")?
            .captures(&source)
            .and_then(|cap| cap.get(1).map(|m| m.as_str().to_string()))
            .ok_or_else(|| "Rust SHARED_SESSION_EXCEPTIONS is missing".to_string())?
    };
    let exceptions: BTreeSet<String> = regex(r#""([^"]+)"\s*[:,]"#)?
        .captures_iter(&exceptions_block)
        .filter_map(|cap| cap.get(1).map(|m| m.as_str().to_string()))
        .collect();
    require(exceptions.contains("chat"), "chat must stay an explicit remaining lane")?;
    require(!exceptions.contains("settings"), "settings is migrated and must not be an exception")?;
    for spec in &APPS {
        require(!exceptions.contains(spec.name), format!("{} is migrated and must not be an exception", spec.name))?;
    }

    let mut offenders: BTreeSet<String> = BTreeSet::new();
    for app in &ids {
        let mut files = Vec::new();
        walk_js(&root.join("botui/ui/suite").join(app), &mut files)?;
        for file in files {
            let text = fs::read_to_string(&file).map_err(|e| format!("read {}: {e}", file.display()))?;
            if token_re.is_match(&text) {
                offenders.insert(app.clone());
            }
        }
    }
    for app in offenders {
        require(exceptions.contains(&app), format!("new app-owned credential lookup in {app}"))?;
    }
    Ok(())
}
