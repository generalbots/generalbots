//! `botserver --provision-stack`: the component sequence the first-run wizard
//! drives (issues #1586-#1591).
//!
//! Each component is installed (offline, from the bundled installers), started
//! and then awaited in dependency order. Progress is emitted as
//! `GBWIZARD:{json}` lines on stdout so the desktop shell can show a truthful
//! per-component state without parsing logs. A downstream component never
//! starts against a half-initialised dependency.

use crate::core::package_manager::{InstallMode, PackageManager};
use serde::Serialize;
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Serialize)]
struct WizardEvent {
    id: String,
    state: String,
    message: String,
    elapsed_ms: u64,
}

struct Component {
    id: &'static str,
    label: &'static str,
    timeout_secs: u64,
    optional: bool,
    /// When false the wizard only materialises the files and leaves the
    /// service to start on first use (heavy dependencies, no blocking).
    start: bool,
    /// Optional components that cannot exist on this host (no published
    /// pythonbox for Linux aarch64 / Windows arm64). The wizard reports the
    /// reason and never attempts a download that would fail or hang.
    unavailable: Option<String>,
}

fn emit(event: WizardEvent) {
    match serde_json::to_string(&event) {
        Ok(payload) => println!("GBWIZARD:{payload}"),
        Err(e) => eprintln!("provision: could not serialise progress: {e}"),
    }
}

fn progress(id: &str, state: &str, message: &str, started: Instant) {
    emit(WizardEvent {
        id: id.to_string(),
        state: state.to_string(),
        message: message.to_string(),
        elapsed_ms: started.elapsed().as_millis() as u64,
    });
}

mod component_plan;
use component_plan::component_plan;
mod stderr_log;
mod vault_gate;

/// Component ids this host's provision plan installs (#2479).
///
/// The app catalog asks this before advertising an app that needs an external
/// service (Mail needs Stalwart, Meet needs LiveKit, Vibe needs Incus): on an
/// image that never installs the component the pane would open empty and the
/// user has no terminal to find out why. Read from the live plan so the answer
/// follows `GB_WIZARD_*` switches instead of a second, drifting list.
pub(crate) fn planned_component_ids() -> Vec<&'static str> {
    component_plan().into_iter().map(|c| c.id).collect()
}

/// Returns the first failure reason without including credentials or paths that
/// the wizard cannot display.
async fn provision_component(
    pm: &PackageManager,
    component: &Component,
    started: Instant,
) -> Result<(), String> {
    progress(
        component.id,
        "pending",
        &format!("Preparing {}", component.label.to_lowercase()),
        started,
    );

    if let Some(reason) = &component.unavailable {
        // Optional component absent from this platform: never download, fail or
        // wait for it. The wizard shows the exact media gap instead.
        progress(component.id, "ready", reason, started);
        return Ok(());
    }

    let already_installed = pm.is_installed(component.id);
    if !already_installed {
        progress(
            component.id,
            "starting",
            &format!(
                "Installing {} from the bundled files",
                component.label.to_lowercase()
            ),
            started,
        );
        if let Err(e) = pm.install(component.id).await {
            let reason = format!("{} could not be installed: {e}", component.label);
            // An optional component must never block the wizard: the desktop
            // edition offers external providers, so a missing local runtime is
            // a degraded feature, not a broken install.
            if component.optional {
                // #2152 — a skipped install must leave the cause on the log;
                // it used to be discarded, which made CI-only failures
                // undiagnosable from the captured logs.
                log::error!("optional component {} skipped: {reason}", component.id);
                progress(
                    component.id,
                    "ready",
                    "Skipped (optional) — install failed",
                    started,
                );
                return Ok(());
            }
            progress(component.id, "failed", &reason, started);
            return Err(reason);
        }
    }

    // A stack reset removes conf/ and data/ but leaves bin/ intact, so
    // is_installed() returns true while the config files are gone.  Re-run the
    // pre/post-install commands for every already-installed component to
    // regenerate directories and configuration that the binary alone doesn't
    // carry.
    #[cfg(windows)]
    if already_installed && !pm.is_running(component.id) {
        progress(
            component.id,
            "starting",
            &format!("Preparing {} configuration", component.label.to_lowercase()),
            started,
        );
        if let Err(e) = pm.prepare_installed_windows_component(component.id) {
            log::warn!("Pre-install commands for {} failed: {e}", component.id);
        }
    }

    if let Some(program) = pm.executable_path(component.id) {
        if !program.exists() {
            let message = format!(
                "{} is missing its program file ({}).",
                component.label,
                program.display()
            );
            if component.optional {
                progress(
                    component.id,
                    "ready",
                    "Skipped (optional) — program file missing",
                    started,
                );
                return Ok(());
            }
            progress(component.id, "failed", &message, started);
            return Err(message);
        }
    }

    if !component.start {
        progress(
            component.id,
            "ready",
            "Bundled with offline wheels — installs on first use",
            started,
        );
        return Ok(());
    }

    let mut spawned_child = None;
    if !pm.is_running(component.id) {
        // Diagnostics for a provisioning run: read in a debug build only.
        if botlib::dev_env_present!("GB_WIZARD_DEBUG") {
            eprintln!(
                "provision: {} reports not running (stack: {}, vault_addr: {:?})",
                component.id,
                std::env::var("BOTSERVER_STACK_PATH").unwrap_or(Default::default()),
                std::env::var("VAULT_ADDR").ok()
            );
        }
        progress(
            component.id,
            "starting",
            &format!("Starting {}", component.label.to_lowercase()),
            started,
        );
        match pm.start(component.id) {
            Ok(child) => spawned_child = Some(child),
            Err(e) => {
                let message = e.to_string();
                let already_running = message.contains("Already running")
                    || message.contains("already running")
                    || message.contains("be running");
                if !already_running {
                    let reason = format!("{} could not be started: {e}", component.label);
                    progress(component.id, "failed", &reason, started);
                    return Err(reason);
                }
            }
        }
    }

    let deadline = Instant::now() + Duration::from_secs(component.timeout_secs);
    while Instant::now() < deadline {
        if pm.is_running(component.id) {
            if component.id == "vault" {
                let stack = std::path::PathBuf::from(botlib::security::get_stack_path());
                let waiting = || {
                    progress(
                        component.id,
                        "starting",
                        "Finishing local vault setup",
                        started,
                    )
                };
                if let Err(reason) = vault_gate::confirm(&stack, waiting).await {
                    progress(component.id, "failed", &reason, started);
                    return Err(reason);
                }
            }
            progress(component.id, "ready", "Ready", started);
            return Ok(());
        }
        tokio::time::sleep(Duration::from_secs(1)).await;
    }

    if component.id == "directory" {
        if let Some(mut child) = spawned_child {
            if matches!(child.try_wait(), Ok(None)) {
                match child.kill() {
                    Ok(()) => {
                        if let Err(e) = child.wait() {
                            log::warn!("could not reap timed-out identity provider: {e}");
                        }
                    }
                    Err(e) => log::warn!("could not stop timed-out identity provider: {e}"),
                }
            }
        }
    }

    let reason = format!(
        "{} did not become ready within {} seconds. Open the log folder for details.",
        component.label, component.timeout_secs
    );
    if component.optional {
        // An optional component never blocks the rest of the wizard.
        progress(component.id, "ready", "Skipped (optional)", started);
        return Ok(());
    }
    progress(component.id, "failed", &reason, started);
    Err(reason)
}

/// Saves the model the user chose on step 2 so the assistant actually uses it.
/// Local mode is seeded by the installer; free/own-key/hosted write the global
/// LLM secret (a desktop install is single-user).
async fn apply_llm_choice() {
    let mode = std::env::var("GB_WIZARD_MODEL_MODE").unwrap_or(Default::default());
    let remote_model = !std::env::var("GB_WIZARD_LLM_URL")
        .unwrap_or(Default::default())
        .trim()
        .is_empty()
        && !std::env::var("GB_WIZARD_LLM_MODEL")
            .unwrap_or(Default::default())
            .trim()
            .is_empty();
    let wants_local = if mode.trim().is_empty() {
        !remote_model
    } else {
        mode.eq_ignore_ascii_case("local")
    };
    if wants_local {
        return;
    }
    let url = std::env::var("GB_WIZARD_LLM_URL").unwrap_or(Default::default());
    let model = std::env::var("GB_WIZARD_LLM_MODEL").unwrap_or(Default::default());
    if url.trim().is_empty() || model.trim().is_empty() {
        return;
    }
    if let Ok(stack) = std::env::var("BOTSERVER_STACK_PATH") {
        // The error can quote the offending .env line, so log only the context.
        if dotenvy::from_path(std::path::PathBuf::from(stack).join(".env")).is_err() {
            log::warn!("provision: could not load the stack .env for the model choice");
        }
    } else if dotenvy::dotenv().is_err() {
        log::warn!("provision: could not load the process .env for the model choice");
    }

    // On a first run the stack `.env` (and therefore VAULT_TOKEN) is written by
    // the assistant's first boot, which happens after provisioning. The Vault
    // root token is already on disk from the install, so use it here instead of
    // silently dropping the model choice.
    let stack = std::path::PathBuf::from(
        std::env::var("BOTSERVER_STACK_PATH").unwrap_or(Default::default()),
    );
    if std::env::var("VAULT_TOKEN")
        .map(|v| v.trim().is_empty())
        .unwrap_or(true)
    {
        let init = stack.join("conf/vault/init.json");
        if let Ok(raw) = botcorepkg::protected_file::read_secret(&init) {
            if let Ok(json) = serde_json::from_str::<serde_json::Value>(&raw) {
                if let Some(token) = json.get("root_token").and_then(|t| t.as_str()) {
                    std::env::set_var("VAULT_TOKEN", token);
                }
            }
        }
    }
    if std::env::var("VAULT_ADDR")
        .map(|v| v.trim().is_empty())
        .unwrap_or(true)
    {
        // #1960 — scheme comes from the shared helper so Windows keeps HTTP.
        std::env::set_var("VAULT_ADDR", botcoresecrets::local_vault_addr());
    }
    if std::env::var("VAULT_CACERT").is_err() {
        let ca = stack.join("conf/system/certificates/ca/ca.crt");
        if ca.exists() {
            std::env::set_var("VAULT_CACERT", ca);
        }
    }
    // Build the manager from the environment we just loaded instead of the
    // process-wide singleton: provisioning calls the secret store before the
    // stack `.env` exists, so the singleton may have been cached as disabled.
    let manager = match botcoresecrets::SecretsManager::from_env() {
        Ok(manager) => manager,
        Err(e) => {
            eprintln!("provision: could not initialise secrets for the model choice: {e}");
            return;
        }
    };
    if !manager.is_enabled() {
        // Vault is not reachable from the provisioner on a first run (its
        // credentials land in the stack .env during the assistant's first
        // boot). Persist the choice on disk; the boot applies it before the
        // LLM provider is built, so the very first message already uses it.
        let stack = std::path::PathBuf::from(
            std::env::var("BOTSERVER_STACK_PATH").unwrap_or(Default::default()),
        );
        let path = stack.join("conf/system/model-choice.json");
        let payload = serde_json::json!({ "url": url, "model": model, "api_key": std::env::var("GB_WIZARD_LLM_KEY").unwrap_or(Default::default()) });
        if let Some(parent) = path.parent() {
            if let Err(e) = std::fs::create_dir_all(parent) {
                log::warn!("provision: could not create the model choice directory: {e}");
            }
        }
        match std::fs::write(&path, payload.to_string()) {
            Ok(()) => eprintln!("provision: model choice staged at {}", path.display()),
            Err(e) => eprintln!("provision: could not stage the model choice: {e}"),
        }
        return;
    }
    let mut data = std::collections::HashMap::new();
    data.insert("url".to_string(), url);
    data.insert("model".to_string(), model);
    if let Ok(key) = std::env::var("GB_WIZARD_LLM_KEY") {
        if !key.trim().is_empty() {
            data.insert("openai_key".to_string(), key);
        }
    }
    match manager.put_secret("gbo/llm", data).await {
        Ok(()) => println!(
            "GBWIZARD:{}",
            serde_json::json!({
                "id": "llm-config",
                "state": "ready",
                "message": "Model choice saved",
                "elapsed_ms": 0,
            })
        ),
        Err(e) => eprintln!("provision: could not save the model choice: {e}"),
    }
}

pub async fn run() -> std::io::Result<()> {
    let started = Instant::now();
    stderr_log::install();
    // The vault check command reads `${VAULT_ADDR}`. On a first run the wizard
    // has not written `.env` yet, so point the local component checks at the
    // stack's own vault before probing it.
    if std::env::var("VAULT_ADDR")
        .map(|value| value.trim().is_empty())
        .unwrap_or(true)
    {
        // #1960 — scheme comes from the shared helper so Windows keeps HTTP.
        std::env::set_var("VAULT_ADDR", botcoresecrets::local_vault_addr());
    }
    let tenant = std::env::var("GB_TENANT")
        .ok()
        .filter(|value| !value.trim().is_empty());
    let pm = PackageManager::new(InstallMode::Local, tenant)
        .map_err(|e| std::io::Error::other(format!("package manager: {e}")))?;

    let stack_root = botlib::security::get_stack_path();
    for failure in super::stack_layout::ensure_standard_conf_dirs(std::path::Path::new(&stack_root))
    {
        eprintln!("provision: could not create a stack folder: {failure}");
    }

    let plan = component_plan();

    // Diagnostic: report which product file is active and which services
    // were left out before the logger is initialised (the provisioner
    // returns before logging starts, so info!() calls inside
    // ProductConfig::load are lost).
    {
        let product = botcore::product::PRODUCT_CONFIG.read().ok();
        let source = product.as_ref().and_then(|c| c.source_path.as_deref());
        let services_off: Vec<String> = product
            .as_ref()
            .map(|c| c.get_services_off())
            .unwrap_or_else(Vec::new);
        match source {
            Some(path) => eprintln!("provision: product file loaded: {path}"),
            None => eprintln!("provision: no product file found, using built-in defaults"),
        }
        if services_off.is_empty() {
            eprintln!("provision: all bundled services enabled");
        } else {
            eprintln!("provision: services left out: {}", services_off.join(", "));
        }
        let ids: Vec<&str> = plan.iter().map(|c| c.id).collect();
        eprintln!("provision: component plan: {}", ids.join(", "));
    }

    for component in plan {
        if let Err(reason) = provision_component(&pm, &component, started).await {
            return Err(std::io::Error::other(reason));
        }
    }

    // Vault finishes initialization a few seconds after its process reports
    // ready; wait for the init file so the model choice can actually be saved.
    for _ in 0..120 {
        let stack = std::path::PathBuf::from(
            std::env::var("BOTSERVER_STACK_PATH").unwrap_or(Default::default()),
        );
        if stack.join("conf/vault/init.json").exists() {
            break;
        }
        tokio::time::sleep(Duration::from_secs(1)).await;
    }
    apply_llm_choice().await;

    println!(
        "GBWIZARD:{}",
        serde_json::json!({
            "id": "components",
            "state": "ready",
            "message": "All components are ready",
            "elapsed_ms": started.elapsed().as_millis() as u64,
        })
    );
    Ok(())
}
