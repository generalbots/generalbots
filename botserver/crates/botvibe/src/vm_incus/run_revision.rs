//! `vm_incus::run_revision` — staged revision layout for Vibe Run (#4510).
//!
//! Each Run stages its managed source set in `/opt/vibe/revisions/<id>`,
//! installs dependencies into a separate cache under `/opt/vibe/deps`, then
//! switches the stable `/opt/vibe/app` symlink only after every push has
//! succeeded. Generated files live under `/opt/vibe/generated*`; arbitrary
//! runtime/app data is carried across revisions and `/opt/vibe/data` is kept
//! separate from source sync. Switch/rollback lives in `run_switch`; staged
//! dependency installation lives in `run_revision_deps`.

use super::run_revision_plan::{
    manifest_paths, manifest_text, normalize_run_path, revision_id, SourceFile,
};
use super::*;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone)]
pub(crate) enum ActiveRevision {
    Missing,
    Legacy,
    Revision(String),
}

impl ActiveRevision {
    pub(crate) fn serving_id(&self) -> Option<String> {
        match self {
            Self::Missing => None,
            Self::Legacy => Some("legacy".to_string()),
            Self::Revision(id) => Some(id.clone()),
        }
    }

    pub(crate) fn root_path(&self) -> Option<String> {
        match self {
            Self::Missing => None,
            Self::Legacy => Some("/opt/vibe/app".to_string()),
            Self::Revision(id) => Some(format!("/opt/vibe/revisions/{id}")),
        }
    }
}

pub(crate) struct PreparedRunFile {
    pub(crate) rel: String,
    pub(crate) source: PathBuf,
}

pub(crate) struct PreparedRunFiles {
    pub(crate) revision: String,
    pub(crate) entries: Vec<PreparedRunFile>,
    pub(crate) sources: Vec<SourceFile>,
    pub(crate) manifest: BTreeSet<String>,
    pub(crate) manifest_local: PathBuf,
}

impl PreparedRunFiles {
    pub(crate) fn entry(&self, path: &str) -> Option<&PreparedRunFile> {
        self.entries.iter().find(|entry| entry.rel == path)
    }
}

#[derive(Debug, Default)]
pub(crate) struct RunDependencies {
    pub(crate) referenced_dirs: Vec<String>,
    pub(crate) created_dirs: Vec<String>,
    pub(crate) python_path: Option<String>,
}

/// Validate the whole snapshot and write every file into the host staging
/// directory before anything is pushed into the VM. Any malformed path/byte
/// fails here with no remote side effect.
pub(crate) fn prepare_run_files(
    files: &[serde_json::Value],
    temp: &Path,
) -> Result<PreparedRunFiles, String> {
    std::fs::create_dir_all(temp)
        .map_err(|error| format!("create run temp dir: {error}"))?;
    let mut sources: Vec<SourceFile> = Vec::with_capacity(files.len());
    for file in files {
        let raw = file
            .get("path")
            .and_then(|value| value.as_str())
            .ok_or_else(|| "run file is missing path".to_string())?;
        let rel = normalize_run_path(raw)?;
        let bytes = file
            .get("content")
            .and_then(|value| value.as_array())
            .ok_or_else(|| format!("run file '{raw}' has invalid content"))?
            .iter()
            .map(|value| {
                value
                    .as_u64()
                    .filter(|number| *number <= u8::MAX as u64)
                    .map(|number| number as u8)
                    .ok_or_else(|| format!("run file '{raw}' has invalid byte"))
            })
            .collect::<Result<Vec<_>, _>>()?;
        sources.push(SourceFile { path: rel, bytes });
    }
    let manifest_body = manifest_text(&sources);
    let manifest = manifest_paths(&sources);
    let attempt = uuid::Uuid::new_v4().simple().to_string();
    let revision = revision_id(&sources, &attempt[..8]);

    let base = temp.join("revision");
    std::fs::create_dir_all(&base).map_err(|error| format!("create run temp dir: {error}"))?;
    let mut entries = Vec::with_capacity(sources.len());
    for source in &sources {
        let local = base.join(&source.path);
        if let Some(parent) = local.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|error| format!("create run path for '{}': {error}", source.path))?;
        }
        std::fs::write(&local, &source.bytes)
            .map_err(|error| format!("write run file '{}': {error}", source.path))?;
        entries.push(PreparedRunFile {
            rel: source.path.clone(),
            source: local,
        });
    }
    let manifest_local = temp.join("run-manifest.txt");
    std::fs::write(&manifest_local, &manifest_body)
        .map_err(|error| format!("write run manifest: {error}"))?;
    Ok(PreparedRunFiles {
        revision,
        entries,
        sources,
        manifest,
        manifest_local,
    })
}

impl VmLifecycle {
    pub(crate) fn ensure_run_dirs(&self, name: &str) -> Result<(), String> {
        let args = vec![
            "exec".to_string(),
            name.to_string(),
            "--".to_string(),
            "mkdir".to_string(),
            "-p".to_string(),
            "/opt/vibe/revisions".to_string(),
            "/opt/vibe/generated".to_string(),
            "/opt/vibe/generated/manifests".to_string(),
            "/opt/vibe/deps".to_string(),
            "/opt/vibe/data".to_string(),
        ];
        self.incus_run(&args, 30)
            .map_err(|error| format!("prepare app directory: {error}"))?;
        Ok(())
    }

    pub(crate) fn write_run_file_text(
        &self,
        name: &str,
        temp: &Path,
        local_name: &str,
        container_path: &str,
        content: &str,
    ) -> Result<(), String> {
        let local = temp.join(local_name);
        if let Some(parent) = local.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|error| format!("write run staging file: {error}"))?;
        }
        std::fs::write(&local, content)
            .map_err(|error| format!("write run staging file: {error}"))?;
        let destination = format!("{name}{container_path}");
        self.incus_run(
            &[
                "file".to_string(),
                "push".to_string(),
                incus_source_path(&local)?,
                destination,
                "--create-dirs".to_string(),
            ],
            60,
        )
        .map_err(|error| format!("push run file '{container_path}': {error}"))?;
        Ok(())
    }

    /// Push the generated static file server as `/opt/vibe/generated-static.cjs`.
    pub(crate) fn push_run_static_server(
        &self,
        name: &str,
        temp: &Path,
        server_js: &str,
    ) -> Result<(), String> {
        self.write_run_file_text(
            name,
            temp,
            "server.js",
            "/opt/vibe/generated-static.cjs",
            server_js,
        )
        .map_err(|error| format!("push static server: {error}"))
    }

    /// Stage the systemd unit as `vibe-app.service.next`; it is copied into
    /// `/etc/systemd/system/vibe-app.service` only at switch time.
    pub(crate) fn push_run_unit(
        &self,
        name: &str,
        temp: &Path,
        unit: &str,
    ) -> Result<(), String> {
        self.write_run_file_text(
            name,
            temp,
            "vibe-app.service",
            "/opt/vibe/generated/vibe-app.service.next",
            unit,
        )
        .map_err(|error| format!("push service unit: {error}"))
    }

    pub(crate) fn push_run_manifest(
        &self,
        name: &str,
        prepared: &PreparedRunFiles,
    ) -> Result<(), String> {
        let destination = format!(
            "{name}/opt/vibe/generated/manifests/{}.txt",
            prepared.revision
        );
        self.incus_run(
            &[
                "file".to_string(),
                "push".to_string(),
                incus_source_path(&prepared.manifest_local)?,
                destination,
                "--create-dirs".to_string(),
            ],
            60,
        )
        .map_err(|error| format!("push run manifest: {error}"))?;
        Ok(())
    }

    pub(crate) fn run_path_kind(&self, name: &str, path: &str) -> Result<String, String> {
        let out = self
            .incus_run(
                &[
                    "exec".to_string(),
                    name.to_string(),
                    "--".to_string(),
                    "stat".to_string(),
                    "-c".to_string(),
                    "%F".to_string(),
                    path.to_string(),
                ],
                15,
            )
            .map_err(|error| format!("inspect {path}: {error}"))?;
        Ok(out.stdout.trim().to_ascii_lowercase())
    }

    pub(crate) fn current_run_revision(&self, name: &str) -> Result<ActiveRevision, String> {
        let kind = match self.run_path_kind(name, "/opt/vibe/app") {
            Ok(kind) => kind,
            Err(error) => {
                log::debug!("Vibe Run {name}: no active app revision yet: {error}");
                return Ok(ActiveRevision::Missing);
            }
        };
        if kind == "directory" {
            return Ok(ActiveRevision::Legacy);
        }
        if kind != "symbolic link" {
            return Err(format!("unexpected /opt/vibe/app entry type: {kind}"));
        }
        let link = self
            .incus_run(
                &[
                    "exec".to_string(),
                    name.to_string(),
                    "--".to_string(),
                    "readlink".to_string(),
                    "/opt/vibe/app".to_string(),
                ],
                15,
            )
            .map_err(|error| format!("inspect active app revision: {error}"))?;
        let target = link.stdout.trim();
        let prefix = "/opt/vibe/revisions/";
        if let Some(id) = target.strip_prefix(prefix) {
            if !id.is_empty() && !id.contains('/') {
                return Ok(ActiveRevision::Revision(id.to_string()));
            }
        }
        Err(format!("unexpected /opt/vibe/app target: {target}"))
    }

    pub(crate) fn read_run_manifest(&self, name: &str, revision: &str) -> BTreeSet<String> {
        let path = format!("/opt/vibe/generated/manifests/{revision}.txt");
        match self.incus_run(
            &[
                "exec".to_string(),
                name.to_string(),
                "--".to_string(),
                "cat".to_string(),
                path,
            ],
            15,
        ) {
            Ok(output) => output
                .stdout
                .lines()
                .map(str::trim)
                .filter(|line| !line.is_empty())
                .map(str::to_string)
                .collect(),
            Err(error) => {
                log::warn!("Vibe Run {name}: previous manifest for {revision} unavailable: {error}");
                BTreeSet::new()
            }
        }
    }

    fn prune_orphan_manifests(&self, name: &str, keep: Option<&str>) {
        let listing = match self.incus_run(
            &[
                "exec".to_string(),
                name.to_string(),
                "--".to_string(),
                "ls".to_string(),
                "-1".to_string(),
                "/opt/vibe/generated/manifests".to_string(),
            ],
            15,
        ) {
            Ok(output) => output.stdout,
            Err(error) => {
                log::warn!("Vibe Run {name}: list manifests failed: {error}");
                return;
            }
        };
        for entry in listing.lines().map(str::trim).filter(|line| !line.is_empty()) {
            if entry.contains('/') || entry == "." || entry == ".." {
                continue;
            }
            let keep_name = keep.map(|revision| format!("{revision}.txt"));
            if keep_name.as_deref() == Some(entry) {
                continue;
            }
            let path = format!("/opt/vibe/generated/manifests/{entry}");
            if let Err(error) = self.incus_run(
                &[
                    "exec".to_string(),
                    name.to_string(),
                    "--".to_string(),
                    "rm".to_string(),
                    "-f".to_string(),
                    path,
                ],
                15,
            ) {
                log::warn!("Vibe Run {name}: remove stale manifest {entry} failed: {error}");
            }
        }
    }

    /// Remove leftover revisions/manifests that are not the active revision,
    /// keeping temporary storage bounded.
    pub(crate) fn prune_orphan_revisions(&self, name: &str, active: &ActiveRevision) {
        let keep_id = match active {
            ActiveRevision::Revision(id) => Some(id.as_str()),
            _ => None,
        };
        let listing = match self.incus_run(
            &[
                "exec".to_string(),
                name.to_string(),
                "--".to_string(),
                "ls".to_string(),
                "-1".to_string(),
                "/opt/vibe/revisions".to_string(),
            ],
            15,
        ) {
            Ok(output) => output.stdout,
            Err(error) => {
                log::warn!("Vibe Run {name}: list revisions failed: {error}");
                return;
            }
        };
        for entry in listing.lines().map(str::trim).filter(|line| !line.is_empty()) {
            if entry.contains('/') || entry == "." || entry == ".." || keep_id == Some(entry) {
                continue;
            }
            let path = format!("/opt/vibe/revisions/{entry}");
            if let Err(error) = self.incus_run(
                &[
                    "exec".to_string(),
                    name.to_string(),
                    "--".to_string(),
                    "rm".to_string(),
                    "-rf".to_string(),
                    path,
                ],
                30,
            ) {
                log::warn!("Vibe Run {name}: remove stale revision {entry} failed: {error}");
            }
        }
        self.prune_orphan_manifests(name, keep_id);
    }
}
