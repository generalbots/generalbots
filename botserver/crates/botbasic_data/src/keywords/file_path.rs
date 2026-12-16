//! #3636 — one path guard for BASIC keywords that touch a local bot file.
//!
//! `IMPORT`, `EXPORT` and `DELETE` used to accept an absolute host path or a
//! `../` relative path verbatim, so a script (and therefore chat/LLM-derived
//! text) could read, write or delete any file the botserver user owns. Every
//! local path now resolves under the bot's `gbdrive` root through
//! [`PathGuard`], which refuses absolute input, `..`, control characters and
//! any symlink that escapes the root.

use std::path::{Path, PathBuf};

use botsecurity::path_guard::{PathGuard, PathGuardConfig};

/// `http://` / `https://` inputs are fetched by the HTTP client, never opened
/// as files. Only `IMPORT` uses them today.
pub(crate) fn is_remote_url(path: &str) -> bool {
    path.starts_with("http://") || path.starts_with("https://")
}

/// Guard for a script-supplied file path.
///
/// Hidden names are refused (a bot has no business reading `.env`/`.ssh`),
/// symlinks never resolve and the extension deny list is cleared because a
/// data export may legitimately use `.js`/`.sh` as a text format.
fn bot_file_guard() -> PathGuard {
    PathGuard::new(
        PathGuardConfig::new()
            .allow_hidden(false)
            .allow_symlinks(false)
            .with_denied_extensions(Vec::new()),
    )
}

/// Resolve a script-supplied **local** path under `base`.
///
/// `base` is the bot's `gbdrive` directory; the returned path is
/// `base.join(validated)`. Remote URLs are refused here so callers cannot
/// accidentally hand one to `std::fs`.
pub(crate) fn resolve_bot_local_path(base: &Path, file_path: &str) -> Result<PathBuf, String> {
    if is_remote_url(file_path) {
        return Err("remote URLs are not local files".to_string());
    }
    bot_file_guard()
        .validate_relative_under(base, Path::new(file_path))
        .map_err(|error| format!("invalid file path {file_path:?}: {error}"))
}

#[cfg(test)]
mod file_path_tests {
    use super::resolve_bot_local_path;
    use std::path::PathBuf;

    fn base() -> PathBuf {
        std::env::temp_dir().join(format!("gb-basic-files-{}", std::process::id()))
    }

    #[test]
    fn plain_relative_paths_resolve_under_the_bot_drive() {
        let base = base();
        assert_eq!(
            resolve_bot_local_path(&base, "report.csv").expect("plain name"),
            base.join("report.csv")
        );
        assert_eq!(
            resolve_bot_local_path(&base, "exports/report.csv").expect("nested name"),
            base.join("exports/report.csv")
        );
        assert_eq!(
            resolve_bot_local_path(&base, "./data/report.json").expect("dot prefix"),
            base.join("data/report.json")
        );
    }

    #[test]
    fn absolute_and_traversal_paths_are_rejected() {
        let base = base();
        for hostile in [
            "/etc/passwd",
            "/opt/gbo/bin/botserver-stack/conf/system/directory_config.json",
            "../secret.csv",
            "a/../../secret.csv",
            "data/../../../../etc/passwd",
            "..\\..\\secret.csv",
            "a\0b.csv",
            "",
            ".",
        ] {
            assert!(
                resolve_bot_local_path(&base, hostile).is_err(),
                "{hostile:?} must be rejected"
            );
        }
    }

    #[test]
    fn remote_urls_are_not_files() {
        let base = base();
        assert!(resolve_bot_local_path(&base, "https://example.com/a.csv").is_err());
        assert!(resolve_bot_local_path(&base, "http://example.com/a.csv").is_err());
    }

    #[test]
    fn hidden_names_are_rejected() {
        let base = base();
        for hostile in [".env", "data/.ssh/id_rsa", "../.config/token"] {
            assert!(
                resolve_bot_local_path(&base, hostile).is_err(),
                "{hostile:?} must be rejected"
            );
        }
    }

    #[cfg(unix)]
    #[test]
    fn escaping_symlink_is_rejected() {
        let base = base();
        let outside = std::env::temp_dir().join(format!("gb-basic-out-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let _ = std::fs::remove_dir_all(&outside);
        std::fs::create_dir_all(&base).expect("create base");
        std::fs::create_dir_all(&outside).expect("create outside");
        std::fs::write(outside.join("secret.csv"), "secret").expect("write secret");
        std::os::unix::fs::symlink(&outside, base.join("escape")).expect("create symlink");

        assert!(resolve_bot_local_path(&base, "escape/secret.csv").is_err());

        let _ = std::fs::remove_dir_all(&base);
        let _ = std::fs::remove_dir_all(&outside);
    }
}
