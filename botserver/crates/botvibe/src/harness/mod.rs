//! #747 — Real tool harness for the Vibe agent.
//!
//! Replaces the `botvibe` stubs with real, sandboxed tools operating on a
//! per-project workspace:
//! - `file_*`: read/write/list/delete project files (workspace-scoped)
//! - `run_command`: execute a project command through the command guard
//! - `git_*`: status/log/diff/commit against the project workspace checkout
//! - `logs_*`: read/tail the project runtime logs
//! - `project_test`: run the project test suite
//!
//! All filesystem access is rooted at [`workspace_root`] (`<stack>/data/`
//! `vibe-workspaces`, or the in-process override a test sets) and confined per
//! project; commands go through `cmd::run` which enforces the same discipline
//! as `botcore`'s SafeCommand (allowlist + forbidden shell metacharacters).

pub mod cmd;
mod conditional_write;
pub mod file_tools;
pub mod git_tools;
pub mod log_tools;
pub mod run_tools;
pub mod test_tools;

pub use conditional_write::{content_revision, write_rel_file_checked, WriteRelFileOutcome};

use std::path::{Component, Path, PathBuf};

#[cfg(test)]
pub(crate) static WORKSPACE_ENV_LOCK: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

#[cfg(test)]
pub(crate) fn restore_workspace_root(previous: Option<PathBuf>) {
    crate::settings::clear_workspace_root(previous);
}

/// Point the tests at a private workspace root, returning the previous value.
#[cfg(test)]
pub(crate) fn set_workspace_root(root: &Path) -> Option<PathBuf> {
    crate::settings::set_workspace_root(root)
}

/// Root that hosts every project workspace subdirectory.
pub fn workspace_root() -> PathBuf {
    crate::settings::workspace_root()
}

/// Validate a project id/name and return its canonical workspace key.
///
/// Dotted, uppercase, spaced and punctuated names are normalized through the
/// same [`crate::vm_lifecycle::VmLifecycle::project_slug`] used by the ALM
/// repo, site slug and publish/collect paths, so every subsystem resolves the
/// identical directory. Path separators, NUL and traversal names stay refused.
pub fn sanitize_project_id(project: &str) -> Result<String, String> {
    let trimmed = project.trim();
    if trimmed.is_empty() || trimmed.len() > 128 || trimmed == "." || trimmed == ".." {
        return Err("invalid project id: empty or too long".into());
    }
    if trimmed
        .chars()
        .any(|c| c == '/' || c == '\\' || c == '\0')
    {
        return Err(format!("invalid project id: {project}"));
    }
    Ok(crate::vm_lifecycle::VmLifecycle::project_slug(trimmed))
}

/// Containment barrier: canonicalizes `path` and verifies it stays inside
/// `base`. This is the canonical defense against path injection — symlinks
/// and `..` components are resolved by the filesystem itself, so the check
/// cannot be bypassed by crafted names. Both paths must exist (or have an
/// existing ancestor) for canonicalization to succeed.
pub fn ensure_contained(path: &Path, base: &Path) -> Result<PathBuf, String> {
    let canon_path = path
        .canonicalize()
        .map_err(|e| format!("canonicalize {}: {e}", path.display()))?;
    let canon_base = base
        .canonicalize()
        .map_err(|e| format!("canonicalize {}: {e}", base.display()))?;
    if !canon_path.starts_with(&canon_base) {
        return Err(format!(
            "path {} escapes workspace root {}",
            canon_path.display(),
            canon_base.display()
        ));
    }
    Ok(canon_path)
}

/// Join a validated relative path onto `base`, refusing a symlink at any
/// component (including an existing final target) and re-checking containment
/// after canonicalization.
///
/// The textual `..`/absolute checks in [`resolve_workspace_path`] cannot see a
/// symlink materialised by a cloned repository: `src/evil -> /etc` is a
/// perfectly ordinary relative path. Every component is therefore inspected
/// with `symlink_metadata` (which does not follow links) before the caller
/// reads or writes through the result (#3635).
fn confine_to_base(base: &Path, rel: &Path) -> Result<PathBuf, String> {
    if let Ok(meta) = std::fs::symlink_metadata(base) {
        if meta.file_type().is_symlink() {
            return Err("workspace root is a symlink".to_string());
        }
    }

    let mut cursor = base.to_path_buf();
    for component in rel.components() {
        match component {
            Component::Normal(name) => {
                cursor.push(name);
                if let Ok(meta) = std::fs::symlink_metadata(&cursor) {
                    if meta.file_type().is_symlink() {
                        return Err("path escapes workspace through a symlink".to_string());
                    }
                }
            }
            Component::CurDir => {}
            _ => return Err(format!("path escapes workspace: {}", rel.display())),
        }
    }

    // Belt and braces: a symlinked ancestor resolves during canonicalization
    // even if it appeared after the walk above. Refuse an escaping target.
    if let Ok(canon_base) = base.canonicalize() {
        if let Ok(canon_target) = cursor.canonicalize() {
            if !canon_target.starts_with(&canon_base) {
                return Err("path escapes workspace root".to_string());
            }
        }
    }
    Ok(cursor)
}

/// Resolve a path inside the project workspace, refusing `..` escapes,
/// absolute paths and symlinks that leave the workspace.
pub fn resolve_workspace_path(project: &str, rel: &str) -> Result<PathBuf, String> {
    let project = sanitize_project_id(project)?;
    if rel.contains('\0') {
        return Err("path contains NUL byte".into());
    }

    #[cfg(target_os = "windows")]
    let rel = {
        let trimmed = rel.trim();
        if trimmed.starts_with("//") || trimmed.starts_with("\\\\") {
            return Err(format!("network paths are not allowed: {trimmed}"));
        }
        // Small local models commonly spell workspace-relative paths as
        // `/index.js`. On Windows that is rooted at the current drive, so
        // normalize one leading separator while still rejecting UNC paths.
        trimmed
            .strip_prefix('/')
            .or_else(|| trimmed.strip_prefix('\\'))
            .unwrap_or(trimmed)
    };

    for seg in rel.split(['/', '\\']) {
        if seg == ".." {
            return Err(format!("path escapes workspace: {rel}"));
        }
    }
    if Path::new(rel).is_absolute() {
        return Err(format!("path is absolute: {rel}"));
    }
    let root = workspace_root().join(&project);
    confine_to_base(&root, Path::new(rel))
}

/// Ensure the workspace subdir for a project exists. The project id is
/// sanitized first so a user-controlled name can never traverse outside the
/// workspaces root (path-injection guard).
pub fn ensure_workspace(project: &str) -> Result<PathBuf, String> {
    let safe = sanitize_project_id(project)?;
    let base = workspace_root();
    let root = base.join(safe);
    std::fs::create_dir_all(&root).map_err(|e| format!("create workspace: {e}"))?;
    // Containment barrier: canonicalize and verify the created workspace is
    // inside the workspaces root (path-injection defense, symlink-aware).
    ensure_contained(&root, &base)?;
    Ok(root)
}

pub fn read_rel_file(project: &str, rel: &str, max_bytes: u64) -> Result<Vec<u8>, String> {
    let path = resolve_workspace_path(project, rel)?;
    let meta = std::fs::metadata(&path).map_err(|e| format!("stat {rel}: {e}"))?;
    if meta.is_dir() {
        return Err(format!("{rel} is a directory"));
    }
    if (meta.len() as u64) > max_bytes {
        return Err(format!("{rel} exceeds {max_bytes} bytes"));
    }
    std::fs::read(&path).map_err(|e| format!("read {rel}: {e}"))
}

pub fn write_rel_file(project: &str, rel: &str, bytes: &[u8]) -> Result<(), String> {
    let path = resolve_workspace_path(project, rel)?;
    if bytes.len() > 4 * 1024 * 1024 {
        return Err("file exceeds 4 MiB write limit".into());
    }
    let write_guard = conditional_write::lock_writes()?;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("mkdir {parent:?}: {e}"))?;
    }
    std::fs::write(&path, bytes).map_err(|e| format!("write {rel}: {e}"))?;
    drop(write_guard);
    Ok(())
}

/// Write a starter file only when the path does not exist yet (#3927).
///
/// Starter creation must never replace a file the scaffold, an import or the
/// agent already produced. Returns `Ok(false)` when the path exists; the
/// existing bytes are left untouched.
pub fn write_rel_file_new(project: &str, rel: &str, bytes: &[u8]) -> Result<bool, String> {
    let path = resolve_workspace_path(project, rel)?;
    if bytes.len() > 4 * 1024 * 1024 {
        return Err("file exceeds 4 MiB write limit".into());
    }
    let write_guard = conditional_write::lock_writes()?;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("mkdir {parent:?}: {e}"))?;
    }
    let outcome = match std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&path)
    {
        Ok(mut file) => match std::io::Write::write_all(&mut file, bytes) {
            Ok(()) => Ok(true),
            Err(e) => {
                drop(file);
                let _ = std::fs::remove_file(&path);
                Err(format!("write {rel}: {e}"))
            }
        },
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => Ok(false),
        Err(e) => Err(format!("write {rel}: {e}")),
    };
    drop(write_guard);
    outcome
}

/// List entries under a workspace dir, recursively with depth limit.
pub fn list_rel(project: &str, rel: &str, depth: u8) -> Result<Vec<String>, String> {
    let dir = resolve_workspace_path(project, rel)?;
    if !dir.exists() {
        return Ok(Vec::new());
    }
    if !dir.is_dir() {
        return Err(format!("{rel} is not a directory"));
    }
    let mut out = Vec::new();
    walk(&dir, &dir, depth, &mut out)?;
    Ok(out)
}

fn walk(dir: &Path, root: &Path, depth: u8, out: &mut Vec<String>) -> Result<(), String> {
    let entries = std::fs::read_dir(dir).map_err(|e| format!("read_dir {dir:?}: {e}"))?;
    for entry in entries {
        let entry = entry.map_err(|e| format!("read_dir entry: {e}"))?;
        let file_type = entry
            .file_type()
            .map_err(|e| format!("read_dir file type: {e}"))?;
        // Never follow a symlink: a cloned repository can commit
        // `docs -> /etc` and a recursive listing would leak host names even
        // when reads below are later refused (#3635).
        if file_type.is_symlink() {
            continue;
        }
        let path = entry.path();
        let rel = path
            .strip_prefix(root)
            .map_err(|e| format!("strip prefix: {e}"))?;
        let rel = rel.to_string_lossy().to_string();
        let is_dir = file_type.is_dir();
        out.push(if is_dir { format!("{rel}/") } else { rel });
        if is_dir && depth < 6 {
            walk(&path, root, depth + 1, out)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitize_project_rejects_traversal() {
        assert!(sanitize_project_id("my-web").is_ok());
        assert!(sanitize_project_id("a/b").is_err());
        assert!(sanitize_project_id("..").is_err());
        assert!(sanitize_project_id("").is_err());
    }

    #[test]
    fn resolve_rejects_parent_escape() {
        assert!(resolve_workspace_path("proj", "../etc/passwd").is_err());
        assert!(resolve_workspace_path("proj", "a/../../x").is_err());
        assert!(resolve_workspace_path("proj", "a/./b").is_ok());
        assert!(resolve_workspace_path("proj", "src/main.rs").is_ok());
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn resolve_normalizes_model_style_rooted_path_on_windows() {
        let resolved = resolve_workspace_path("proj", "/index.js").expect("relative path");
        assert!(resolved.ends_with(std::path::Path::new("proj").join("index.js")));
        assert!(resolve_workspace_path("proj", r"\\server\share\index.js").is_err());
        assert!(resolve_workspace_path("proj", r"C:\index.js").is_err());
    }

    #[tokio::test]
    async fn write_read_list_roundtrip() {
        let _guard = WORKSPACE_ENV_LOCK.lock().await;
        let tmp = std::env::temp_dir().join(format!("vibe-harness-test-{}", uuid::Uuid::new_v4()));
        let previous = set_workspace_root(&tmp);
        let project = "proj-a";

        ensure_workspace(project).expect("ensure workspace");
        write_rel_file(project, "src/main.rs", b"fn main() {}").expect("write");
        write_rel_file(project, "README.md", b"# demo").expect("write");

        let bytes = read_rel_file(project, "src/main.rs", 1024).expect("read");
        assert_eq!(bytes, b"fn main() {}");

        let entries = list_rel(project, "", 0).expect("list");
        assert!(entries.iter().any(|e| e == "src/"));
        assert!(entries.iter().any(|e| e == "README.md"));

        let _ = std::fs::remove_dir_all(&tmp);
        restore_workspace_root(previous);
    }

    #[tokio::test]
    async fn write_new_preserves_an_existing_file() {
        let _guard = WORKSPACE_ENV_LOCK.lock().await;
        let tmp = std::env::temp_dir().join(format!("vibe-harness-test-{}", uuid::Uuid::new_v4()));
        let previous = set_workspace_root(&tmp);
        let project = "proj-new";

        ensure_workspace(project).expect("ensure workspace");
        assert!(
            write_rel_file_new(project, "project.draw", b"hand-authored").expect("create starter"),
            "a missing path is created"
        );
        assert!(
            !write_rel_file_new(project, "project.draw", b"starter").expect("second create"),
            "an existing path must not be replaced"
        );
        let bytes = read_rel_file(project, "project.draw", 1024).expect("read");
        assert_eq!(bytes, b"hand-authored");

        let _ = std::fs::remove_dir_all(&tmp);
        restore_workspace_root(previous);
    }

    #[tokio::test]
    async fn read_rejects_oversize() {
        let _guard = WORKSPACE_ENV_LOCK.lock().await;
        let tmp = std::env::temp_dir().join(format!("vibe-harness-test-{}", uuid::Uuid::new_v4()));
        let previous = set_workspace_root(&tmp);
        let project = "proj-b";
        ensure_workspace(project).expect("ensure workspace");
        write_rel_file(project, "big.bin", &vec![0u8; 4096]).expect("write");
        assert!(read_rel_file(project, "big.bin", 1024).is_err());
        let _ = std::fs::remove_dir_all(&tmp);
        restore_workspace_root(previous);
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn symlink_escape_is_rejected_for_read_write_and_list() {
        let _guard = WORKSPACE_ENV_LOCK.lock().await;
        let tmp = std::env::temp_dir().join(format!("vibe-harness-test-{}", uuid::Uuid::new_v4()));
        let previous = set_workspace_root(&tmp);
        let project = "proj-link";
        let root = ensure_workspace(project).expect("ensure workspace");

        // A "cloned repository" materialises `docs -> ../outside`; the target
        // is a host directory the tenant must never reach through the API.
        let outside = tmp.join("outside");
        std::fs::create_dir_all(&outside).expect("create outside dir");
        std::fs::write(outside.join("secret.txt"), b"host secret").expect("write secret");
        std::os::unix::fs::symlink(&outside, root.join("docs")).expect("create symlink");

        assert!(
            read_rel_file(project, "docs/secret.txt", 1024).is_err(),
            "a symlinked file read must be refused"
        );
        assert!(
            write_rel_file(project, "docs/planted.txt", b"x").is_err(),
            "a symlinked write must be refused"
        );
        assert!(
            !outside.join("planted.txt").exists(),
            "the write must not land outside the workspace"
        );

        let listed = list_rel(project, "", 0).expect("list");
        assert!(
            listed.iter().all(|entry| !entry.starts_with("docs")),
            "a symlink must not be listed or recursed into: {listed:?}"
        );

        let _ = std::fs::remove_dir_all(&tmp);
        restore_workspace_root(previous);
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn symlinked_project_root_is_rejected() {
        let _guard = WORKSPACE_ENV_LOCK.lock().await;
        let tmp = std::env::temp_dir().join(format!("vibe-harness-test-{}", uuid::Uuid::new_v4()));
        let previous = set_workspace_root(&tmp);
        let outside =
            std::env::temp_dir().join(format!("vibe-harness-out-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&outside).expect("create outside dir");
        std::fs::create_dir_all(&tmp).expect("create workspace root");
        std::os::unix::fs::symlink(&outside, tmp.join("linked-project"))
            .expect("create project symlink");

        assert!(
            resolve_workspace_path("linked-project", "file.txt").is_err(),
            "a project workspace that is itself a symlink must be refused"
        );

        let _ = std::fs::remove_dir_all(&tmp);
        let _ = std::fs::remove_dir_all(&outside);
        restore_workspace_root(previous);
    }
}
