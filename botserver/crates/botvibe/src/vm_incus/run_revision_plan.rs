//! Pure revision-planning helpers for Vibe Run deployments (#4510).
//!
//! Kept free of I/O, serde and Incus so the offline botcheck regression can
//! include this file directly and exercise the same source-set rules the
//! runtime uses: path validation, deterministic revision ids, managed
//! manifests, dependency-cache keys and runtime-data carry-over.

use std::collections::BTreeSet;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SourceFile {
    pub(crate) path: String,
    pub(crate) bytes: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct NodeDependency {
    pub(crate) key: String,
    pub(crate) has_lockfile: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PythonDependency {
    pub(crate) path: String,
    pub(crate) key: String,
}

/// Validate and normalise a workspace-relative path for the managed source
/// set. Backslashes are folded to `/` before traversal checks so a Windows
/// style `..\escape` cannot bypass the guard.
pub(crate) fn normalize_run_path(raw: &str) -> Result<String, String> {
    let folded = raw.replace('\\', "/");
    if folded.is_empty() || folded.starts_with('/') || folded.ends_with('/') {
        return Err(format!("invalid run path '{raw}'"));
    }
    let mut parts: Vec<&str> = Vec::new();
    for part in folded.split('/') {
        if part.is_empty() || part == ".." {
            return Err(format!("invalid run path '{raw}'"));
        }
        if part == "." {
            continue;
        }
        if part.chars().any(|ch| ch.is_control()) {
            return Err(format!("invalid run path '{raw}'"));
        }
        parts.push(part);
    }
    if parts.is_empty() {
        return Err(format!("invalid run path '{raw}'"));
    }
    Ok(parts.join("/"))
}

fn fnv1a(seed: u64, bytes: &[u8]) -> u64 {
    let mut hash = seed;
    for byte in bytes {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x100000001b3);
    }
    hash
}

fn hash_hex(bytes: &[u8]) -> String {
    let first = fnv1a(0xcbf29ce484222325, bytes);
    let second = fnv1a(0x84222325cbf29ce4, bytes);
    format!("{first:016x}{second:016x}")
}

fn canonical_files(files: &[SourceFile]) -> Vec<SourceFile> {
    let mut sorted = files.to_vec();
    sorted.sort_by(|left, right| left.path.cmp(&right.path));
    sorted
}

fn snapshot_digest(files: &[SourceFile]) -> String {
    let sorted = canonical_files(files);
    let mut buffer = Vec::new();
    for file in sorted {
        buffer.extend_from_slice(file.path.as_bytes());
        buffer.push(0);
        buffer.extend_from_slice(&(file.bytes.len() as u64).to_be_bytes());
        buffer.extend_from_slice(&file.bytes);
    }
    hash_hex(&buffer)
}

/// Unique revision directory name: content digest plus an attempt suffix so a
/// retry can never stage over the currently serving revision.
pub(crate) fn revision_id(files: &[SourceFile], attempt: &str) -> String {
    let digest = snapshot_digest(files);
    let suffix: String = attempt
        .chars()
        .filter(|ch| ch.is_ascii_alphanumeric())
        .take(8)
        .collect();
    if suffix.is_empty() {
        digest[..12].to_string()
    } else {
        format!("{}-{suffix}", &digest[..12])
    }
}

pub(crate) fn manifest_paths(files: &[SourceFile]) -> BTreeSet<String> {
    files.iter().map(|file| file.path.clone()).collect()
}

pub(crate) fn manifest_text(files: &[SourceFile]) -> String {
    let paths = manifest_paths(files);
    let mut text = String::new();
    for path in paths {
        text.push_str(&path);
        text.push('\n');
    }
    text
}

/// Paths that belonged to the previous managed source set but are absent from
/// the selected snapshot (renames, deletions, file-to-directory changes).
pub(crate) fn stale_paths(
    previous_manifest: &BTreeSet<String>,
    next_manifest: &BTreeSet<String>,
) -> Vec<String> {
    previous_manifest
        .iter()
        .filter(|path| !next_manifest.contains(*path))
        .cloned()
        .collect()
}

/// Directories/files owned by the runtime rather than the workspace snapshot.
fn is_reserved_runtime_path(rel: &str) -> bool {
    rel == "node_modules"
        || rel.starts_with("node_modules/")
        || rel == "target"
        || rel.starts_with("target/")
        || rel == ".vibe-deps-hash"
        || rel == ".vibe"
        || rel.starts_with(".vibe/")
}

/// Files present in the previous active directory that are neither managed
/// source from the previous snapshot nor replaced by the new snapshot. These
/// are arbitrary runtime/app data and must be carried to the new revision.
pub(crate) fn runtime_data_to_carry(
    previous_manifest: &BTreeSet<String>,
    next_manifest: &BTreeSet<String>,
    existing: &[String],
) -> Vec<String> {
    let mut carry: Vec<String> = existing
        .iter()
        .filter(|path| !previous_manifest.contains(*path))
        .filter(|path| !next_manifest.contains(*path))
        .filter(|path| !is_reserved_runtime_path(path))
        .cloned()
        .collect();
    carry.sort();
    carry.dedup();
    carry
}

/// Dependency cache key for a Node project at `manifest`. Removing or changing
/// the lockfile changes the key so the old lock/node_modules cache is never
/// reused.
pub(crate) fn node_dependency_at(
    files: &[SourceFile],
    manifest: &str,
) -> Option<NodeDependency> {
    let package = files.iter().find(|file| file.path == manifest)?;
    let lock_path = match manifest.rsplit_once('/') {
        Some((dir, _)) => format!("{dir}/package-lock.json"),
        None => "package-lock.json".to_string(),
    };
    let lock = files.iter().find(|file| file.path == lock_path);
    let mut buffer = Vec::new();
    buffer.extend_from_slice(&(package.bytes.len() as u64).to_be_bytes());
    buffer.extend_from_slice(&package.bytes);
    buffer.push(u8::from(lock.is_some()));
    if let Some(lock) = lock {
        buffer.extend_from_slice(&(lock.bytes.len() as u64).to_be_bytes());
        buffer.extend_from_slice(&lock.bytes);
    }
    Some(NodeDependency {
        key: hash_hex(&buffer)[..16].to_string(),
        has_lockfile: lock.is_some(),
    })
}

/// Root Node dependency key when no nested manifest was selected.
pub(crate) fn node_dependency(files: &[SourceFile]) -> Option<NodeDependency> {
    node_dependency_at(files, "package.json")
}

/// Dependency cache key for Python requirements at `manifest`.
pub(crate) fn python_dependency_at(
    files: &[SourceFile],
    manifest: &str,
) -> Option<PythonDependency> {
    let requirements = files.iter().find(|file| file.path == manifest)?;
    Some(PythonDependency {
        path: requirements.path.clone(),
        key: hash_hex(&requirements.bytes)[..16].to_string(),
    })
}

/// Dependency cache key for Python requirements, preferring the root
/// `requirements.txt` when both root and nested manifests exist.
pub(crate) fn python_dependency(files: &[SourceFile]) -> Option<PythonDependency> {
    let mut candidates: Vec<&SourceFile> = files
        .iter()
        .filter(|file| {
            file.path == "requirements.txt" || file.path.ends_with("/requirements.txt")
        })
        .collect();
    candidates.sort_by(|left, right| {
        (left.path != "requirements.txt")
            .cmp(&(right.path != "requirements.txt"))
            .then_with(|| left.path.cmp(&right.path))
    });
    let requirements = candidates.first()?;
    Some(PythonDependency {
        path: requirements.path.clone(),
        key: hash_hex(&requirements.bytes)[..16].to_string(),
    })
}
