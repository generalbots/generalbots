//! Rust/Cargo target resolution (#4521).

use serde_json::Value;

use super::rust_manifest::{
    glob_match, manifest_dir, manifest_path_for_dir, manifest_text, parse_manifest, ParsedManifest,
};
use super::RunConfig;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct RustPlan {
    pub(crate) manifest: String,
    pub(crate) package_dir: String,
    pub(crate) entry: String,
}

pub(crate) fn manifest_paths(files: &[Value]) -> Vec<String> {
    let mut paths: Vec<String> = files
        .iter()
        .filter_map(|file| file.get("path").and_then(|v| v.as_str()))
        .filter(|path| {
            (*path == "Cargo.toml" || path.ends_with("/Cargo.toml"))
                && !path.starts_with("target/")
                && !path.contains("/target/")
                && !path.starts_with("vendor/")
                && !path.contains("/vendor/")
        })
        .map(ToString::to_string)
        .collect();
    paths.sort();
    paths.dedup();
    paths
}

pub(crate) fn has_root_cargo_manifest(files: &[Value]) -> bool {
    files
        .iter()
        .any(|file| file.get("path").and_then(|v| v.as_str()) == Some("Cargo.toml"))
}

pub(crate) fn has_cargo_manifest(files: &[Value]) -> bool {
    !manifest_paths(files).is_empty()
}

pub(crate) fn resolve_rust_plan(
    files: &[Value],
    config: &RunConfig,
) -> Result<RustPlan, String> {
    let manifests = manifest_paths(files);
    if manifests.is_empty() {
        return Err("no Cargo.toml found in the workspace".to_string());
    }
    let explicit_dir = match config.package_dir.as_deref() {
        Some(raw) => Some(super::normalize_rel_dir(raw)?),
        None => None,
    };
    let entry_dir = if explicit_dir.is_none() {
        config.entry.as_deref().and_then(|entry| {
            let trimmed = entry.trim().trim_end_matches('/');
            let candidate = if trimmed == "Cargo.toml" {
                Some(".".to_string())
            } else if let Some(prefix) = trimmed.strip_suffix("/Cargo.toml") {
                super::normalize_rel_dir(prefix).ok()
            } else {
                super::normalize_rel_dir(trimmed).ok()
            }?;
            let manifest = manifest_path_for_dir(&candidate);
            manifests
                .iter()
                .any(|item| item == &manifest)
                .then_some(candidate)
        })
    } else {
        None
    };
    let selected_dir = if let Some(dir) = explicit_dir.or(entry_dir) {
        let manifest = manifest_path_for_dir(&dir);
        if !manifests.iter().any(|item| item == &manifest) {
            return Err(format!(
                "Cargo package directory '{dir}' has no Cargo.toml in this workspace"
            ));
        }
        dir
    } else {
        auto_select_dir(files, &manifests)?
    };
    let manifest_path = manifest_path_for_dir(&selected_dir);
    let text = manifest_text(files, &manifest_path)
        .ok_or_else(|| format!("Cargo manifest '{manifest_path}' is unreadable"))?;
    let parsed = parse_manifest(&text);
    if !parsed.has_package {
        return Err(format!(
            "Cargo manifest '{manifest_path}' is a workspace, not a single package; set the crate/package directory and start command"
        ));
    }
    let package_name = parsed
        .package_name
        .clone()
        .map(|name| name.trim().to_string())
        .filter(|name| !name.is_empty())
        .ok_or_else(|| format!("Cargo manifest '{manifest_path}' has no [package] name"))?;
    if !is_safe_bin_name(&package_name) {
        return Err(format!(
            "Cargo package name '{package_name}' is not a valid binary target name"
        ));
    }
    let allow_multiple = config.start_command.is_some();
    let bin_name = bin_name_for(files, &selected_dir, &package_name, &parsed, allow_multiple)?;
    if bin_name.is_none() && !allow_multiple {
        return Err(format!(
            "Cargo package '{package_name}' has no binary target (add src/main.rs, src/bin/<name>.rs or [[bin]])"
        ));
    }
    let entry = bin_name
        .as_ref()
        .map(|name| format!("target/release/{name}"))
        .unwrap_or_default();
    Ok(RustPlan {
        manifest: manifest_path,
        package_dir: selected_dir,
        entry,
    })
}

fn auto_select_dir(files: &[Value], manifests: &[String]) -> Result<String, String> {
    if let Some(root) = manifests.iter().find(|path| *path == "Cargo.toml") {
        let root_text = manifest_text(files, root)
            .ok_or_else(|| format!("Cargo manifest '{root}' is unreadable"))?;
        let parsed = parse_manifest(&root_text);
        if parsed.has_package {
            return Ok(".".to_string());
        }
        if parsed.has_workspace {
            let patterns = if !parsed.workspace_default_members.is_empty() {
                &parsed.workspace_default_members
            } else {
                &parsed.workspace_members
            };
            let mut dirs: Vec<String> = manifests
                .iter()
                .map(|path| manifest_dir(path))
                .filter(|dir| dir != ".")
                .filter(|dir| !parsed.workspace_exclude.iter().any(|pat| glob_match(pat, dir)))
                .filter(|dir| {
                    patterns.is_empty() || patterns.iter().any(|pat| glob_match(pat, dir))
                })
                .collect();
            dirs.sort();
            dirs.dedup();
            if dirs.is_empty() {
                return Err(
                    "Cargo workspace has no available member crates in the workspace snapshot"
                        .to_string(),
                );
            }
            if dirs.len() == 1 {
                return Ok(dirs.remove(0));
            }
            let runnable = runnable_dirs(files, &dirs);
            if runnable.len() == 1 {
                return Ok(runnable[0].clone());
            }
            let preview = if runnable.is_empty() {
                "none with a binary target".to_string()
            } else {
                runnable
                    .iter()
                    .take(6)
                    .cloned()
                    .collect::<Vec<_>>()
                    .join(", ")
            };
            return Err(format!(
                "Cargo workspace contains multiple crates ({preview}); set the crate/package directory and start command for the service to run"
            ));
        }
        return Err(
            "root Cargo.toml is neither a [package] nor a [workspace] manifest".to_string(),
        );
    }
    if manifests.len() == 1 {
        return Ok(manifest_dir(&manifests[0]));
    }
    let dirs: Vec<String> = manifests.iter().map(|path| manifest_dir(path)).collect();
    let runnable = runnable_dirs(files, &dirs);
    if runnable.len() == 1 {
        return Ok(runnable[0].clone());
    }
    let preview = if runnable.is_empty() {
        dirs.iter().take(6).cloned().collect::<Vec<_>>().join(", ")
    } else {
        runnable
            .iter()
            .take(6)
            .cloned()
            .collect::<Vec<_>>()
            .join(", ")
    };
    Err(format!(
        "workspace contains multiple Cargo manifests ({preview}); set the crate/package directory and start command"
    ))
}

fn runnable_dirs(files: &[Value], dirs: &[String]) -> Vec<String> {
    let mut out = Vec::new();
    for dir in dirs {
        let manifest_path = manifest_path_for_dir(dir);
        let Some(text) = manifest_text(files, &manifest_path) else {
            continue;
        };
        let parsed = parse_manifest(&text);
        if !parsed.has_package {
            continue;
        }
        let package = match parsed.package_name.as_deref() {
            Some(name) if !name.trim().is_empty() => name.trim(),
            _ => continue,
        };
        if bin_name_for(files, dir, package, &parsed, false)
            .ok()
            .flatten()
            .is_some()
        {
            out.push(dir.clone());
        }
    }
    out.sort();
    out
}

fn bin_name_for(
    files: &[Value],
    dir: &str,
    package_name: &str,
    parsed: &ParsedManifest,
    allow_multiple: bool,
) -> Result<Option<String>, String> {
    let mut bins: Vec<String> = Vec::new();
    for bin in &parsed.bins {
        if let Some(name) = bin.name.as_deref().map(str::trim).filter(|n| !n.is_empty()) {
            bins.push(name.to_string());
        } else if let Some(path) = bin.path.as_deref() {
            let path = path.trim();
            if path == "src/main.rs" || path.ends_with("/src/main.rs") {
                bins.push(package_name.to_string());
            } else if let Some(stem) = path.rsplit('/').next().and_then(|f| f.strip_suffix(".rs")) {
                bins.push(stem.to_string());
            }
        }
    }
    if bins.is_empty() && file_exists(files, &join_dir(dir, "src/main.rs")) {
        bins.push(package_name.to_string());
    }
    if bins.is_empty() {
        let prefix = if dir == "." {
            "src/bin/".to_string()
        } else {
            format!("{dir}/src/bin/")
        };
        for file in files {
            let Some(path) = file.get("path").and_then(|v| v.as_str()) else {
                continue;
            };
            if let Some(rest) = path.strip_prefix(&prefix) {
                if !rest.contains('/') {
                    if let Some(stem) = rest.strip_suffix(".rs") {
                        if !stem.is_empty() {
                            bins.push(stem.to_string());
                        }
                    }
                }
            }
        }
    }
    bins.sort();
    bins.dedup();
    if bins.is_empty() {
        return Ok(None);
    }
    if bins.len() > 1 && !allow_multiple {
        return Err(format!(
            "Cargo package '{package_name}' has multiple binary targets ({}); set the start command",
            bins.join(", ")
        ));
    }
    let name = bins.remove(0);
    if !is_safe_bin_name(&name) {
        return Err(format!(
            "Cargo binary target name '{name}' is not a safe executable name"
        ));
    }
    Ok(Some(name))
}

fn is_safe_bin_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 128
        && name
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '_' | '-' | '.'))
        && name != "."
        && name != ".."
        && !name.starts_with('-')
}

fn join_dir(dir: &str, rel: &str) -> String {
    if dir == "." || dir.is_empty() {
        rel.to_string()
    } else {
        format!("{dir}/{rel}")
    }
}

fn file_exists(files: &[Value], path: &str) -> bool {
    files
        .iter()
        .any(|file| file.get("path").and_then(|v| v.as_str()) == Some(path))
}
