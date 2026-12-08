//! Persisting an HA render next to the single-replica file (#3164).
//!
//! The writers of `proxy_config` and `dns_config` own the shipped paths; this
//! helper exists so a caller that renders the HA shape can persist it with the
//! same guarantees: identical bytes are never rewritten (no mtime churn, no
//! accidental restart), a differing file is copied to `<name>.prev-<epoch>`
//! before it is replaced, and the replacement is an atomic rename so a reader
//! never sees half a file.

use anyhow::{anyhow, Context, Result};
use std::path::{Path, PathBuf};

/// What one write did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GeneratedWrite {
    /// The file already held exactly the rendered bytes.
    Unchanged,
    /// The file was created or replaced; `backup` is the previous content, when
    /// there was one.
    Written { backup: Option<PathBuf> },
}

impl std::fmt::Display for GeneratedWrite {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Unchanged => f.write_str("unchanged"),
            Self::Written { backup: None } => f.write_str("written"),
            Self::Written { backup: Some(path) } => {
                write!(f, "written (backup {})", path.display())
            }
        }
    }
}

/// Write `content` to `path` when it differs, backing up the previous bytes.
///
/// Crate-internal on purpose (#3164): the only way to reach it from outside
/// `edge_ha` is [`super::write_validated`], which parses the render first. A
/// public unvalidated write is exactly the gap that let a bad render replace a
/// working file.
pub(crate) fn write_generated(path: &Path, content: &str) -> Result<GeneratedWrite> {
    if let Ok(existing) = std::fs::read_to_string(path) {
        if existing == content {
            return Ok(GeneratedWrite::Unchanged);
        }
    }
    let backup = if path.exists() {
        let backup = backup_path(path);
        std::fs::copy(path, &backup)
            .with_context(|| format!("back up {} to {}", path.display(), backup.display()))?;
        Some(backup)
    } else {
        None
    };
    let parent = path
        .parent()
        .ok_or_else(|| anyhow!("{} has no parent directory", path.display()))?;
    std::fs::create_dir_all(parent)
        .with_context(|| format!("create config directory {}", parent.display()))?;
    write_atomic(path, content)?;
    Ok(GeneratedWrite::Written { backup })
}

fn backup_path(path: &Path) -> PathBuf {
    let stamp = match std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH) {
        Ok(elapsed) => elapsed.as_secs(),
        Err(_) => 0,
    };
    PathBuf::from(format!("{}.prev-{stamp}", path.display()))
}

fn write_atomic(path: &Path, content: &str) -> Result<()> {
    let name = path
        .file_name()
        .and_then(|value| value.to_str())
        .ok_or_else(|| anyhow!("{} has no file name", path.display()))?;
    let temp = path.with_file_name(format!(".{name}.tmp-{}", std::process::id()));
    std::fs::write(&temp, content)
        .with_context(|| format!("stage the generated file at {}", temp.display()))?;
    set_mode(&temp, 0o644)?;
    std::fs::rename(&temp, path)
        .with_context(|| format!("move {} into {}", temp.display(), path.display()))?;
    log::info!("edge HA: wrote {}", path.display());
    Ok(())
}

#[cfg(unix)]
fn set_mode(path: &Path, mode: u32) -> Result<()> {
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode))
        .with_context(|| format!("set mode {mode:o} on {}", path.display()))
}

#[cfg(not(unix))]
fn set_mode(_path: &Path, _mode: u32) -> Result<()> {
    Ok(())
}
