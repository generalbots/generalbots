//! `vm_incus::web_entry` — split per #1443 and #4521.
//!
//! Web-entry resolution for `run_dev_app` (#1276 regression surface).
//! Pure function so precedence rules stay unit-testable without a container:
//!
//! * a `package.json` `main` / `node <file>` entry wins when the file exists;
//! * `server.js` wins over `index.js`; browser assets never become servers;
//! * python entries run with `python3` when no node entry exists;
//! * Rust/Cargo manifests resolve to a crate/package directory, binary target
//!   and optional start override (`rust_entry`), never to the static fallback;
//! * only a project with no supported runtime and no unsupported manifest gets
//!   the generated static `server.js` (pure static/HTML site).

use std::collections::BTreeSet;

#[path = "run_config_rules.rs"]
mod run_config_rules;
#[path = "rust_entry.rs"]
mod rust_entry;
#[path = "rust_manifest.rs"]
mod rust_manifest;
#[path = "web_entry_resolve.rs"]
mod resolve;

pub(crate) use run_config_rules::{
    normalize_rel_dir, start_command_exec_line, validate_run_config, validate_start_command,
};
pub(crate) use rust_entry::resolve_rust_plan;

pub(crate) struct WebEntry {
    pub(crate) entry: String,
    pub(crate) is_python: bool,
    pub(crate) is_rust: bool,
    /// True when the project ships no web entry at all and needs the
    /// generated static `server.js` pushed.
    pub(crate) needs_static_fallback: bool,
    /// Explicit refusal for a project no current runtime can run.
    pub(crate) unsupported_reason: Option<String>,
    /// Workspace-relative process working directory for supported runtimes.
    pub(crate) working_dir: Option<String>,
    /// Workspace-relative Cargo.toml for Rust projects.
    pub(crate) manifest: Option<String>,
    /// Workspace-relative crate/package directory for Rust projects.
    pub(crate) package_dir: Option<String>,
    /// Explicit start command override from project configuration.
    pub(crate) start_command: Option<String>,
}

/// Run overrides read from a Vibe project (`framework` + `payload`).
#[derive(Debug, Clone, Default)]
pub(crate) struct RunConfig {
    pub(crate) framework: Option<String>,
    pub(crate) entry: Option<String>,
    pub(crate) package_dir: Option<String>,
    pub(crate) start_command: Option<String>,
}

impl WebEntry {
    fn node(entry: String, working_dir: Option<String>, start_command: Option<String>) -> Self {
        Self {
            entry,
            is_python: false,
            is_rust: false,
            needs_static_fallback: false,
            unsupported_reason: None,
            working_dir,
            manifest: None,
            package_dir: None,
            start_command,
        }
    }

    fn python(entry: String, working_dir: Option<String>, start_command: Option<String>) -> Self {
        Self {
            entry,
            is_python: true,
            is_rust: false,
            needs_static_fallback: false,
            unsupported_reason: None,
            working_dir,
            manifest: None,
            package_dir: None,
            start_command,
        }
    }

    fn static_fallback() -> Self {
        Self {
            entry: "server.js".to_string(),
            is_python: false,
            is_rust: false,
            needs_static_fallback: true,
            unsupported_reason: None,
            working_dir: None,
            manifest: None,
            package_dir: None,
            start_command: None,
        }
    }

    pub(crate) fn unsupported(reason: String) -> Self {
        Self {
            entry: String::new(),
            is_python: false,
            is_rust: false,
            needs_static_fallback: false,
            unsupported_reason: Some(reason),
            working_dir: None,
            manifest: None,
            package_dir: None,
            start_command: None,
        }
    }

    pub(crate) fn probe_interpreter(&self) -> &'static str {
        if self.is_rust {
            "bash"
        } else if self.is_python {
            "python3"
        } else {
            "node"
        }
    }
}

pub(crate) fn python_entry_of(path: &str) -> Option<&str> {
    if !is_safe_entry(path) {
        return None;
    }
    let name = path.rsplit('/').next().unwrap_or(path);
    match name {
        "app.py" | "server.py" | "main.py" | "api.py" | "run.py" => Some(path),
        _ => None,
    }
}

/// Check a project-declared web entry before it reaches a systemd unit (#2655).
/// The value is interpolated into `ExecStart`, so it must be a plain relative
/// path: no absolute paths, no `..` traversal, no whitespace/newlines, no NUL,
/// no shell metacharacters and no systemd specifiers (`%`).
pub(crate) fn is_safe_entry(entry: &str) -> bool {
    !entry.is_empty()
        && !entry.starts_with('/')
        && entry
            .split('/')
            .all(|part| !part.is_empty() && part != "..")
        && entry
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'.' | b'/' | b'-'))
}

fn manifest_path_for(dir: &str, name: &str) -> String {
    if dir == "." || dir.is_empty() {
        name.to_string()
    } else {
        format!("{dir}/{name}")
    }
}

/// Parse `package.json` in `dir`, ignoring malformed manifests.
fn manifest_json_in<'a>(
    files: &'a [serde_json::Value],
    dir: &str,
) -> impl Iterator<Item = serde_json::Value> + 'a {
    let expected = manifest_path_for(dir, "package.json");
    files
        .iter()
        .filter(move |file| file.get("path").and_then(|v| v.as_str()) == Some(expected.as_str()))
        .filter_map(|file| {
            let content = file.get("content").and_then(|v| v.as_array())?;
            let bytes: Vec<u8> = content
                .iter()
                .filter_map(|v| v.as_u64().filter(|n| *n <= u8::MAX as u64).map(|n| n as u8))
                .collect();
            serde_json::from_slice(&bytes).ok()
        })
}

/// All project-declared entry candidates (`main` first, then a `node <file>`
/// start script). Both are validated so a hostile value in either is refused.
fn manifest_entries(manifest: &serde_json::Value) -> Vec<String> {
    let mut entries = Vec::new();
    if let Some(main) = manifest.get("main").and_then(|v| v.as_str()) {
        entries.push(main.to_string());
    }
    if let Some(start) = manifest
        .get("scripts")
        .and_then(|s| s.get("start"))
        .and_then(|v| v.as_str())
    {
        if let Some(entry) = start.strip_prefix("node ") {
            entries.push(entry.to_string());
        }
    }
    entries
}

/// Fail-closed gate called before a VM is provisioned (#2655): a single unsafe
/// `main` / `node <file>` entry aborts the deployment instead of being written
/// into `vibe-app.service`.
pub(crate) fn validate_manifest_entries(files: &[serde_json::Value]) -> Result<(), String> {
    validate_manifest_entries_for(files, &RunConfig::default())
}

pub(crate) fn validate_manifest_entries_for(
    files: &[serde_json::Value],
    config: &RunConfig,
) -> Result<(), String> {
    let dir = match config.package_dir.as_deref() {
        Some(raw) => normalize_rel_dir(raw)?,
        None => ".".to_string(),
    };
    let mut dirs = BTreeSet::new();
    dirs.insert(".".to_string());
    dirs.insert(dir);
    for dir in dirs {
        for manifest in manifest_json_in(files, &dir) {
            for entry in manifest_entries(&manifest) {
                if !is_safe_entry(entry.as_str()) {
                    return Err(format!("unsafe package.json web entry rejected: {entry:?}"));
                }
            }
        }
    }
    Ok(())
}

/// Build the systemd `ExecStart` line from an already-validated entry (#2655).
/// The allowlist excludes `%`, quotes, whitespace and shell metacharacters, so
/// no quoting is required; `%` is doubled defensively in case the allowlist is
/// widened later (systemd treats `%` as a specifier).
pub(crate) fn exec_start_line(interpreter: &str, entry: &str) -> Result<String, String> {
    if !is_safe_entry(entry) {
        return Err(format!(
            "unsafe web entry cannot be used in ExecStart: {entry:?}"
        ));
    }
    let interpreter = interpreter.replace('%', "%%");
    let path = format!("/opt/vibe/app/{entry}").replace('%', "%%");
    Ok(format!("ExecStart={interpreter} {path}"))
}

/// Build an `ExecStart` line for a workspace executable (Rust release binary).
pub(crate) fn exec_start_program_line(program: &str) -> Result<String, String> {
    let Some(relative) = program.strip_prefix("/opt/vibe/app/") else {
        return Err(format!(
            "unsafe program path cannot be used in ExecStart: {program:?}"
        ));
    };
    if !is_safe_entry(relative) {
        return Err(format!(
            "unsafe program path cannot be used in ExecStart: {program:?}"
        ));
    }
    Ok(format!("ExecStart={}", program.replace('%', "%%")))
}

/// Browser asset directories are not Node server entry points.
fn is_browser_asset(path: &str) -> bool {
    let mut segments = path.rsplit('/');
    segments.next();
    segments.any(|dir| matches!(dir, "public" | "static" | "assets" | "www" | "wwwroot"))
}

fn path_under_dir(path: &str, dir: &str) -> bool {
    dir == "." || path == dir || path.starts_with(&format!("{dir}/"))
}

/// Pick one existing, safe relative path deterministically: root-level first,
/// then lexicographic. The input file order never changes the result.
fn select_workspace_entry<'a, F>(
    files: &'a [serde_json::Value],
    mut matches: F,
) -> Option<&'a str>
where
    F: FnMut(&str) -> bool,
{
    files
        .iter()
        .filter_map(|file| file.get("path").and_then(|v| v.as_str()))
        .filter(|path| is_safe_entry(path) && matches(path))
        .min_by(|left, right| {
            left.matches('/')
                .count()
                .cmp(&right.matches('/').count())
                .then_with(|| left.cmp(right))
        })
}

/// Confirm the selected relative path is present in the pushed snapshot.
pub(crate) fn workspace_file_present(files: &[serde_json::Value], entry: &str) -> bool {
    is_safe_entry(entry)
        && files
            .iter()
            .filter_map(|file| file.get("path").and_then(|v| v.as_str()))
            .any(|path| path == entry)
}

pub(crate) fn resolve_web_entry(files: &[serde_json::Value]) -> WebEntry {
    resolve_web_entry_with_config(files, &RunConfig::default())
}

pub(crate) fn resolve_web_entry_with_config(
    files: &[serde_json::Value],
    config: &RunConfig,
) -> WebEntry {
    resolve::resolve_with_config(files, config)
}

/// Readiness probe for containers that have Python without Node.
pub(crate) const HEALTH_PROBE_PYTHON: &str = r#"import http.client, socket, sys, time
mode = sys.argv[1] if len(sys.argv) > 1 else "20"
if mode == "port-free":
    with socket.socket() as listener:
        listener.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
        listener.bind(("127.0.0.1", 3000))
    sys.exit(0)
for _ in range(int(mode)):
    connection = http.client.HTTPConnection("127.0.0.1", 3000, timeout=1)
    try:
        connection.request("GET", "/")
        if 200 <= connection.getresponse().status < 500:
            sys.exit(0)
    except (OSError, http.client.HTTPException):
        pass
    finally:
        connection.close()
    time.sleep(1)
sys.exit(1)
"#;

#[cfg(test)]
#[path = "web_entry_tests.rs"]
mod entry_resolution_tests;
