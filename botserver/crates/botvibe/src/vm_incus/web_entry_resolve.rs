//! Entry resolution implementation for `web_entry.rs` (#4521).

use super::rust_entry::{has_cargo_manifest, has_root_cargo_manifest, resolve_rust_plan};
use super::{
    is_browser_asset, is_safe_entry, manifest_entries, manifest_json_in, normalize_rel_dir,
    path_under_dir, python_entry_of, select_workspace_entry, validate_run_config,
    workspace_file_present, RunConfig, WebEntry,
};

fn is_rust_framework(framework: Option<&str>) -> bool {
    let fw = framework.unwrap_or("").trim().to_ascii_lowercase();
    matches!(fw.as_str(), "rust" | "cargo" | "rustc" | "rust-starter")
        || fw.starts_with("rust-")
        || fw.starts_with("cargo-")
}

fn is_node_framework(framework: Option<&str>) -> bool {
    matches!(
        framework.unwrap_or("").trim().to_ascii_lowercase().as_str(),
        "node" | "nodejs" | "javascript" | "js" | "react" | "vue" | "next" | "express"
    )
}

fn is_python_framework(framework: Option<&str>) -> bool {
    matches!(
        framework.unwrap_or("").trim().to_ascii_lowercase().as_str(),
        "python" | "python3" | "flask" | "django" | "fastapi"
    )
}

fn override_entry(
    files: &[serde_json::Value],
    dir: &str,
    entry: &str,
) -> Result<String, String> {
    let trimmed = entry.trim().trim_end_matches('/');
    if trimmed.is_empty() || (trimmed != "." && !is_safe_entry(trimmed)) {
        return Err(format!("unsafe entry override {entry:?}"));
    }
    if trimmed != "." {
        let direct = trimmed.strip_prefix("./").unwrap_or(trimmed).to_string();
        if workspace_file_present(files, &direct) {
            return Ok(direct);
        }
        if dir != "." {
            let joined = format!("{dir}/{direct}");
            if workspace_file_present(files, &joined) {
                return Ok(joined);
            }
        }
    }
    Err(format!(
        "entry override '{entry}' was not found in the workspace snapshot"
    ))
}

fn unsupported_project_reason(files: &[serde_json::Value]) -> Option<String> {
    let paths: Vec<&str> = files
        .iter()
        .filter_map(|file| file.get("path").and_then(|v| v.as_str()))
        .collect();
    let has_name = |name: &str| {
        paths
            .iter()
            .any(|path| path.rsplit('/').next().unwrap_or(path) == name)
    };
    let has_ext = |ext: &str| paths.iter().any(|path| path.ends_with(ext));
    let runtime_list = "supported: Node, Python, Rust/Cargo and static HTML";
    if has_name("Cargo.toml") || has_ext(".rs") {
        return Some(
            "Rust/Cargo project is not runnable: no Cargo package with a binary target was resolved"
                .to_string(),
        );
    }
    if has_name("go.mod") || has_ext(".go") {
        return Some(format!(
            "Go project is not runnable by a supported Vibe runtime ({runtime_list})"
        ));
    }
    if has_name("pom.xml")
        || has_name("build.gradle")
        || has_name("build.gradle.kts")
        || has_ext(".java")
    {
        return Some(format!(
            "Java project is not runnable by a supported Vibe runtime ({runtime_list})"
        ));
    }
    if has_ext(".csproj") || has_ext(".sln") || has_ext(".cs") {
        return Some(format!(
            "C#/.NET project is not runnable by a supported Vibe runtime ({runtime_list})"
        ));
    }
    if has_name("Gemfile") || has_ext(".rb") {
        return Some(format!(
            "Ruby project is not runnable by a supported Vibe runtime ({runtime_list})"
        ));
    }
    if has_name("composer.json") || has_ext(".php") {
        return Some(format!(
            "PHP project is not runnable by a supported Vibe runtime ({runtime_list})"
        ));
    }
    if has_name("Package.swift") || has_ext(".swift") {
        return Some(format!(
            "Swift project is not runnable by a supported Vibe runtime ({runtime_list})"
        ));
    }
    if has_name("pyproject.toml") {
        return Some(
            "Python project has pyproject.toml but no supported entry point (app.py, server.py, main.py, api.py or run.py)"
                .to_string(),
        );
    }
    None
}

pub(super) fn resolve_with_config(
    files: &[serde_json::Value],
    config: &RunConfig,
) -> WebEntry {
    if let Err(reason) = validate_run_config(config) {
        return WebEntry::unsupported(reason);
    }
    let framework = config.framework.as_deref();
    let rust_fw = is_rust_framework(framework);
    let node_fw = is_node_framework(framework);
    let python_fw = is_python_framework(framework);
    let has_cargo = has_cargo_manifest(files);
    let has_root_cargo = has_root_cargo_manifest(files);
    let prefer_rust = has_root_cargo
        || rust_fw
        || (has_cargo
            && (config.package_dir.is_some()
                || config.start_command.is_some()
                || (!node_fw && !python_fw)));
    if prefer_rust {
        return match resolve_rust_plan(files, config) {
            Ok(plan) => {
                let working_dir = if plan.package_dir == "." {
                    None
                } else {
                    Some(plan.package_dir.clone())
                };
                WebEntry {
                    entry: plan.entry,
                    is_python: false,
                    is_rust: true,
                    needs_static_fallback: false,
                    unsupported_reason: None,
                    working_dir,
                    manifest: Some(plan.manifest),
                    package_dir: Some(plan.package_dir),
                    start_command: config
                        .start_command
                        .as_deref()
                        .map(str::trim)
                        .filter(|value| !value.is_empty())
                        .map(ToString::to_string),
                }
            }
            Err(reason) => WebEntry::unsupported(format!(
                "Rust/Cargo project is not runnable: {reason}"
            )),
        };
    }
    let dir = match config.package_dir.as_deref() {
        Some(raw) => match normalize_rel_dir(raw) {
            Ok(dir) => dir,
            Err(reason) => return WebEntry::unsupported(reason),
        },
        None => ".".to_string(),
    };
    if dir != "." {
        let prefix = format!("{dir}/");
        let exists = files.iter().any(|file| {
            file.get("path")
                .and_then(|v| v.as_str())
                .map(|path| path == dir || path.starts_with(&prefix))
                .unwrap_or(false)
        });
        if !exists {
            return WebEntry::unsupported(format!(
                "package directory '{dir}' was not found in the workspace snapshot"
            ));
        }
    }
    let working_dir = if dir == "." { None } else { Some(dir.clone()) };
    let start_command = config
        .start_command
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(ToString::to_string);
    if let Some(entry) = config
        .entry
        .as_deref()
        .map(str::trim)
        .filter(|v| !v.is_empty())
    {
        let looks_python = python_fw || entry.ends_with(".py");
        if looks_python && !node_fw {
            return match override_entry(files, &dir, entry) {
                Ok(entry) => WebEntry::python(entry, working_dir, start_command),
                Err(reason) => WebEntry::unsupported(reason),
            };
        }
        if !rust_fw {
            return match override_entry(files, &dir, entry) {
                Ok(entry) => WebEntry::node(entry, working_dir, start_command),
                Err(reason) => WebEntry::unsupported(reason),
            };
        }
    }
    let declared_entry = manifest_json_in(files, &dir)
        .flat_map(|manifest| manifest_entries(&manifest))
        .map(|entry| {
            if dir == "." {
                entry
            } else {
                format!("{dir}/{}", entry.strip_prefix("./").unwrap_or(&entry))
            }
        })
        .find(|entry| workspace_file_present(files, entry.as_str()));
    let server_entry = select_workspace_entry(files, |path| {
        !is_browser_asset(path)
            && path_under_dir(path, &dir)
            && path
                .rsplit('/')
                .next()
                .map(|name| name == "server.js")
                .unwrap_or(false)
    });
    let index_entry = select_workspace_entry(files, |path| {
        !is_browser_asset(path)
            && path_under_dir(path, &dir)
            && path
                .rsplit('/')
                .next()
                .map(|name| name == "index.js")
                .unwrap_or(false)
    });
    let python_entry = select_workspace_entry(files, |path| {
        path_under_dir(path, &dir) && python_entry_of(path).is_some()
    });
    if let Some(main) = declared_entry {
        return WebEntry::node(main, working_dir, start_command);
    }
    if let Some(entry) = server_entry {
        return WebEntry::node(entry.to_string(), working_dir, start_command);
    }
    if let Some(entry) = index_entry {
        return WebEntry::node(entry.to_string(), working_dir, start_command);
    }
    if let Some(entry) = python_entry {
        return WebEntry::python(entry.to_string(), working_dir, start_command);
    }
    if let Some(reason) = unsupported_project_reason(files) {
        return WebEntry::unsupported(reason);
    }
    WebEntry::static_fallback()
}
