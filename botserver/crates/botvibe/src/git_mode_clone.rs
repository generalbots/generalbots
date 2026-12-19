//! Workspace adoption for `github`/`import` checkouts (#3927).
//!
//! Split from `git_mode` so the checkout-adoption rule and its regression live
//! in one small file. A cloned or imported project owns no starter content: the
//! repository is the source of truth, so the temporary clone replaces whatever
//! an interrupted attempt left in the workspace.

use std::path::Path;

/// Replace the workspace contents with the completed clone at `tmp`.
///
/// Any non-Git leftover from an interrupted attempt is removed first, then
/// each entry of the clone is moved in. The destination does not exist yet, so
/// containment is checked on the joined path instead of canonicalizing it
/// (canonicalize needs an existing target and would abort every fresh
/// checkout).
pub(super) fn adopt_clone(tmp: &Path, cwd: &Path) -> Result<(), String> {
    let leftovers =
        std::fs::read_dir(cwd).map_err(|e| format!("read workspace {}: {e}", cwd.display()))?;
    for entry in leftovers {
        let entry = entry.map_err(|e| format!("read workspace entry: {e}"))?;
        let path = entry.path();
        let kind = entry
            .file_type()
            .map_err(|e| format!("stat {}: {e}", path.display()))?;
        // Only real directories are canonicalized: a dangling or escaping
        // symlink is removed with `remove_file` (the link itself, never its
        // target), so a cloned repository cannot make the clear follow a link.
        let cleared = if kind.is_dir() {
            crate::harness::ensure_contained(&path, cwd)?;
            std::fs::remove_dir_all(&path)
        } else {
            std::fs::remove_file(&path)
        };
        cleared.map_err(|e| format!("clear leftover {}: {e}", path.display()))?;
    }
    for entry in std::fs::read_dir(tmp).map_err(|e| format!("read temp clone: {e}"))? {
        let entry = entry.map_err(|e| format!("read temp clone entry: {e}"))?;
        let from = entry.path();
        let to = cwd.join(entry.file_name());
        if to.parent() != Some(cwd) {
            return Err("clone entry escapes the workspace".to_string());
        }
        std::fs::rename(&from, &to).map_err(|e| {
            format!(
                "move {} into workspace: {e}",
                entry.file_name().to_string_lossy()
            )
        })?;
    }
    std::fs::remove_dir_all(tmp).map_err(|e| format!("remove temp clone: {e}"))
}

/// Remove a stale or unusable temp clone safely (#4522). A symlink is removed
/// as a link and never followed; a real directory is containment-checked via
/// its existing parent before removal.
pub(super) fn clear_temp_clone(tmp: &Path, parent: &Path) -> Result<(), String> {
    match std::fs::symlink_metadata(tmp) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(format!("stat temp clone {}: {e}", tmp.display())),
        Ok(meta) if meta.file_type().is_symlink() || !meta.is_dir() => {
            std::fs::remove_file(tmp).map_err(|e| format!("clear temp clone link: {e}"))
        }
        Ok(_) => {
            crate::harness::ensure_contained(tmp, parent)?;
            std::fs::remove_dir_all(tmp).map_err(|e| format!("clear temp clone: {e}"))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::adopt_clone;

    /// #3927 — a retried import replaces the non-Git leftover (a starter, a
    /// partial tree) with the checkout and leaves exactly the repository
    /// behind. Also proves a fresh, non-existent destination is accepted.
    #[test]
    fn adopt_clone_replaces_a_starter_leftover() {
        let base = std::env::temp_dir().join(format!("vibe-clone-test-{}", uuid::Uuid::new_v4()));
        let cwd = base.join("workspace");
        let tmp = base.join(".clone");
        std::fs::create_dir_all(&cwd).expect("create workspace");
        std::fs::create_dir_all(&tmp).expect("create temp clone");
        std::fs::write(cwd.join("project.draw"), b"starter").expect("write leftover drawing");
        std::fs::write(cwd.join("README.md"), b"starter readme").expect("write leftover readme");
        std::fs::write(tmp.join("project.draw"), b"hand-authored v3")
            .expect("write cloned drawing");
        std::fs::create_dir_all(tmp.join("src")).expect("create cloned dir");
        std::fs::write(tmp.join("src/main.js"), b"export {};").expect("write cloned file");

        adopt_clone(&tmp, &cwd).expect("adopt the clone");

        assert_eq!(
            std::fs::read(cwd.join("project.draw")).expect("read drawing"),
            b"hand-authored v3",
            "the drawing comes from the repository"
        );
        assert_eq!(
            std::fs::read(cwd.join("src/main.js")).expect("read source"),
            b"export {};",
            "the checkout is complete"
        );
        assert!(
            !cwd.join("README.md").exists(),
            "the interrupted attempt's leftover must be cleared"
        );
        assert!(!tmp.exists(), "the temp clone is removed");

        let _ = std::fs::remove_dir_all(&base);
    }
}
