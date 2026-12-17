//! Dependency resolution, installation, and cache validation for Vibe dev Run
//! (#4511).
//!
//! The package manager and manifest are resolved against the actual project
//! entry (including a nested Python app). Planning and execution are generic
//! over a command provider so the behavior can be exercised with fixtures and
//! no VM, network, or package registry.

use serde_json::Value;
use std::collections::BTreeSet;

pub(crate) const APP_ROOT: &str = "/opt/vibe/app";
pub(crate) const STAMP_FILE: &str = ".vibe-deps-hash";
const MAX_DIAGNOSTIC_CHARS: usize = 300;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct DependencyFile {
    pub(crate) path: String,
    pub(crate) content: Vec<u8>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PackageManager {
    Npm,
    Pip,
}

impl PackageManager {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::Npm => "npm",
            Self::Pip => "pip",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct DependencyPlan {
    pub(crate) manager: PackageManager,
    pub(crate) manifest: String,
    pub(crate) app_dir: String,
    pub(crate) stamp: Option<String>,
    pub(crate) modules: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct CommandResult {
    pub(crate) exit_code: Option<i32>,
    pub(crate) stdout: String,
    pub(crate) stderr: String,
}

pub(crate) trait DependencyProvider {
    fn run(
        &mut self,
        vm: &str,
        argv: &[String],
        env: &[String],
        timeout_secs: u64,
    ) -> Result<CommandResult, String>;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct DependencyFailure {
    pub(crate) phase: &'static str,
    pub(crate) manager: PackageManager,
    pub(crate) exit_outcome: String,
    pub(crate) diagnostic: String,
}

impl DependencyFailure {
    pub(crate) fn summary(&self) -> String {
        format!(
            "{} dependency installation failed during phase {} ({}): {}",
            self.manager.as_str(),
            self.phase,
            self.exit_outcome,
            self.diagnostic
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum DependencyAction {
    NoDependencies,
    Installed,
    ReusedCache,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct DependencyReport {
    pub(crate) action: DependencyAction,
    pub(crate) manager: Option<PackageManager>,
    pub(crate) warnings: Vec<String>,
}

fn valid_relative(path: &str) -> bool {
    !path.is_empty()
        && !path.starts_with('/')
        && !path.contains('\\')
        && path
            .split('/')
            .all(|part| !part.is_empty() && part != "." && part != "..")
}

fn parent_dir(path: &str) -> &str {
    path.rsplit_once('/').map(|(dir, _)| dir).unwrap_or("")
}

fn dir_chain(entry_dir: &str) -> Vec<String> {
    let mut dirs = Vec::new();
    let mut current = entry_dir;
    loop {
        dirs.push(current.to_string());
        match current.rsplit_once('/') {
            Some((parent, _)) => current = parent,
            None => break,
        }
    }
    dirs
}

fn path_in_dir(dir: &str, filename: &str) -> String {
    if dir.is_empty() {
        filename.to_string()
    } else {
        format!("{dir}/{filename}")
    }
}

fn select_manifest(candidates: &[String], filename: &str, entry: Option<&str>) -> Option<String> {
    let entry_dir = entry
        .filter(|path| valid_relative(path))
        .map(parent_dir)
        .unwrap_or("");
    for dir in dir_chain(entry_dir) {
        let wanted = path_in_dir(&dir, filename);
        if let Some(found) = candidates.iter().find(|candidate| **candidate == wanted) {
            return Some(found.clone());
        }
    }
    candidates
        .iter()
        .min_by(|left, right| {
            left.matches('/')
                .count()
                .cmp(&right.matches('/').count())
                .then_with(|| left.cmp(right))
        })
        .cloned()
}

fn requirements_has_entries(content: &[u8]) -> bool {
    String::from_utf8_lossy(content).lines().any(|line| {
        let trimmed = line.trim();
        !trimmed.is_empty() && !trimmed.starts_with('#')
    })
}

fn package_dependencies(manifest: &Value) -> Vec<String> {
    let mut modules = BTreeSet::new();
    for field in ["dependencies", "devDependencies"] {
        if let Some(entries) = manifest.get(field).and_then(Value::as_object) {
            for name in entries.keys() {
                modules.insert(name.clone());
            }
        }
    }
    modules.into_iter().collect()
}

fn has_optional_dependencies(manifest: &Value) -> bool {
    manifest
        .get("optionalDependencies")
        .and_then(Value::as_object)
        .is_some_and(|entries| !entries.is_empty())
}

/// Resolve the package manager and manifest for the project runtime.
///
/// `None` means the app genuinely declares no dependencies; a manifest that
/// exists but is invalid is an error rather than a silent skip.
pub(crate) fn plan_dependencies(
    files: &[DependencyFile],
    is_python: bool,
    entry: Option<&str>,
) -> Result<Option<DependencyPlan>, String> {
    let paths: Vec<String> = files
        .iter()
        .map(|file| file.path.clone())
        .filter(|path| valid_relative(path))
        .collect();
    if is_python {
        let candidates: Vec<String> = paths
            .into_iter()
            .filter(|path| path.rsplit('/').next() == Some("requirements.txt"))
            .collect();
        let Some(manifest) = select_manifest(&candidates, "requirements.txt", entry) else {
            return Ok(None);
        };
        let has_entries = files
            .iter()
            .find(|file| file.path == manifest)
            .map(|file| requirements_has_entries(&file.content))
            .unwrap_or(true);
        if !has_entries {
            return Ok(None);
        }
        return Ok(Some(DependencyPlan {
            manager: PackageManager::Pip,
            app_dir: parent_dir(&manifest).to_string(),
            manifest,
            stamp: None,
            modules: Vec::new(),
        }));
    }
    let candidates: Vec<String> = paths
        .into_iter()
        .filter(|path| path.rsplit('/').next() == Some("package.json"))
        .collect();
    let Some(manifest) = select_manifest(&candidates, "package.json", entry) else {
        return Ok(None);
    };
    let content = files
        .iter()
        .find(|file| file.path == manifest)
        .map(|file| file.content.as_slice())
        .unwrap_or(&[]);
    let parsed: Value = serde_json::from_slice(content)
        .map_err(|error| format!("npm manifest {manifest} is invalid JSON: {error}"))?;
    let modules = package_dependencies(&parsed);
    if modules.is_empty() && !has_optional_dependencies(&parsed) {
        return Ok(None);
    }
    let app_dir = parent_dir(&manifest).to_string();
    let stamp = if app_dir.is_empty() {
        STAMP_FILE.to_string()
    } else {
        format!("{app_dir}/{STAMP_FILE}")
    };
    Ok(Some(DependencyPlan {
        manager: PackageManager::Npm,
        manifest,
        app_dir,
        stamp: Some(stamp),
        modules,
    }))
}

mod cache;
mod install;

pub(crate) use install::run_dependency_phase;

pub(crate) fn safe_module_name(name: &str) -> bool {
    !name.is_empty()
        && !name.starts_with('/')
        && !name.contains('\\')
        && name
            .split('/')
            .all(|part| !part.is_empty() && part != "." && part != "..")
        && name
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '@' | '/' | '-' | '_' | '.'))
}

fn app_dir_path(app_dir: &str) -> String {
    if app_dir.is_empty() {
        APP_ROOT.to_string()
    } else {
        format!("{APP_ROOT}/{app_dir}")
    }
}

fn exec<P: DependencyProvider>(
    provider: &mut P,
    vm: &str,
    argv: &[&str],
    env: &[&str],
    timeout_secs: u64,
) -> Result<CommandResult, String> {
    let argv: Vec<String> = argv.iter().map(|value| (*value).to_string()).collect();
    let env: Vec<String> = env.iter().map(|value| (*value).to_string()).collect();
    provider.run(vm, &argv, &env, timeout_secs)
}

fn exec_owned<P: DependencyProvider>(
    provider: &mut P,
    vm: &str,
    argv: &[String],
    env: &[String],
    timeout_secs: u64,
) -> Result<CommandResult, String> {
    provider.run(vm, argv, env, timeout_secs)
}

fn bounded_diagnostic(text: &str) -> String {
    let line = text
        .lines()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .unwrap_or("no diagnostic output");
    let cleaned: String = line
        .chars()
        .map(|ch| if ch.is_control() { ' ' } else { ch })
        .collect();
    let trimmed = cleaned.trim();
    if trimmed.chars().count() > MAX_DIAGNOSTIC_CHARS {
        let prefix: String = trimmed.chars().take(MAX_DIAGNOSTIC_CHARS - 3).collect();
        format!("{prefix}...")
    } else {
        trimmed.to_string()
    }
}

fn result_outcome(result: &Result<CommandResult, String>) -> String {
    match result {
        Ok(output) => match output.exit_code {
            Some(code) => format!("exit code {code}"),
            None => "terminated without an exit code".to_string(),
        },
        Err(error) => {
            let lower = error.to_ascii_lowercase();
            if lower.contains("time limit") || lower.contains("timeout") {
                "timed out".to_string()
            } else if lower.contains("not allowed") {
                "command not allowed".to_string()
            } else {
                "command could not run".to_string()
            }
        }
    }
}

fn result_diagnostic(result: &Result<CommandResult, String>) -> String {
    match result {
        Ok(output) => {
            let preferred = if !output.stderr.trim().is_empty() {
                output.stderr.as_str()
            } else {
                output.stdout.as_str()
            };
            bounded_diagnostic(preferred)
        }
        Err(error) => bounded_diagnostic(error),
    }
}

fn succeeded(result: &Result<CommandResult, String>) -> bool {
    matches!(result, Ok(output) if output.exit_code == Some(0))
}

fn failure(
    manager: PackageManager,
    result: &Result<CommandResult, String>,
    context: &str,
) -> DependencyFailure {
    let raw = result_diagnostic(result);
    let diagnostic = if context.is_empty() {
        raw
    } else {
        format!("{context}: {raw}")
    };
    DependencyFailure {
        phase: "provision",
        manager,
        exit_outcome: result_outcome(result),
        diagnostic: bounded_diagnostic(&diagnostic),
    }
}

