//! #3630 — filesystem confinement for Drive sync jobs.
//!
//! A sync folder must be an absolute, existing directory inside the caller's
//! workspace, and an rsync-reported conflict path must stay under the synced
//! folder. These helpers are pure enough to unit-test the containment rules
//! without a database or a running server.

use std::path::{Component, Path, PathBuf};

use botsecurity_core::path_guard::{PathGuard, PathGuardConfig};

/// A sync folder must be an absolute, existing directory with no `..` **inside
/// the caller's workspace**.
///
/// `field_key` names the folder in the response language (#2094), so the
/// message is localized while the caller keeps its own label.
pub(crate) fn clean_dir(
    locale: &botcore::i18n::Locale,
    input: &str,
    field_key: &str,
) -> Result<PathBuf, String> {
    validate_sync_dir(locale, input, field_key, &sync_roots())
}

/// Roots a sync folder may live under.
///
/// Desktop/single-user deployments may pin one or more absolute roots with
/// `GB_DRIVE_SYNC_ROOTS` (colon-separated). By default the service user's home
/// directory is the workspace. The per-path checks below also refuse hidden
/// segments, so `~/.ssh`, `~/.config` and similar credential stores can never
/// become a sync source or target.
fn sync_roots() -> Vec<PathBuf> {
    let mut roots = Vec::new();
    if let Ok(raw) = std::env::var("GB_DRIVE_SYNC_ROOTS") {
        for part in raw.split(':') {
            let trimmed = part.trim();
            if trimmed.is_empty() {
                continue;
            }
            if let Ok(canonical) = PathBuf::from(trimmed).canonicalize() {
                roots.push(canonical);
            }
        }
    }
    if roots.is_empty() {
        if let Ok(home) = std::env::var("HOME") {
            if let Ok(canonical) = PathBuf::from(home).canonicalize() {
                roots.push(canonical);
            }
        }
    }
    roots
}

/// True when `path` (already under `root`) contains a hidden segment.
fn has_hidden_segment(path: &Path, root: &Path) -> bool {
    match path.strip_prefix(root) {
        Ok(relative) => relative.components().any(|component| {
            matches!(component, Component::Normal(name) if name.to_string_lossy().starts_with('.'))
        }),
        // Not under the root at all: treat as hidden/refused.
        Err(_) => true,
    }
}

/// Pure form of [`clean_dir`] with the allowed roots injected, so the
/// containment rule is testable without touching the environment.
fn validate_sync_dir(
    locale: &botcore::i18n::Locale,
    input: &str,
    field_key: &str,
    roots: &[PathBuf],
) -> Result<PathBuf, String> {
    let field = botcore::i18n::t(locale, field_key);
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return Err(botcore::i18n::t_args(
            locale,
            "error-drive-sync-field-required",
            &[("field", field.as_str())],
        ));
    }
    let path = PathBuf::from(trimmed);
    if !path.is_absolute() {
        return Err(botcore::i18n::t_args(
            locale,
            "error-drive-sync-field-absolute",
            &[("field", field.as_str())],
        ));
    }
    if path.components().any(|c| matches!(c, Component::ParentDir)) {
        return Err(botcore::i18n::t_args(
            locale,
            "error-drive-sync-field-parent",
            &[("field", field.as_str())],
        ));
    }
    if !path.is_dir() {
        return Err(botcore::i18n::t_args(
            locale,
            "error-drive-sync-field-not-folder",
            &[
                ("field", field.as_str()),
                ("path", path.display().to_string().as_str()),
            ],
        ));
    }
    // Canonicalize so a symlinked directory resolves to its real target; the
    // containment test then sees where the sync would actually read/write.
    let canonical = path.canonicalize().map_err(|_| {
        botcore::i18n::t_args(
            locale,
            "error-drive-sync-field-not-folder",
            &[
                ("field", field.as_str()),
                ("path", path.display().to_string().as_str()),
            ],
        )
    })?;
    let Some(root) = roots.iter().find(|root| canonical.starts_with(root)) else {
        return Err(botcore::i18n::t_args(
            locale,
            "error-drive-sync-field-outside-workspace",
            &[("field", field.as_str()), ("path", trimmed)],
        ));
    };
    if has_hidden_segment(&canonical, root) {
        return Err(botcore::i18n::t_args(
            locale,
            "error-drive-sync-field-outside-workspace",
            &[("field", field.as_str()), ("path", trimmed)],
        ));
    }
    Ok(canonical)
}

/// Resolve an rsync-reported relative path under one side of a job.
///
/// The old `starts_with` check passed even for `a/../../etc`: joining does not
/// normalize `..`. This guard folds the path and refuses absolute input, `..`
/// and symlink escapes.
pub(crate) fn confined_conflict_path(base: &Path, relative: &str) -> Result<PathBuf, String> {
    let guard = PathGuard::new(
        PathGuardConfig::new()
            .allow_hidden(true)
            .allow_symlinks(false)
            .with_denied_extensions(Vec::new())
            .with_max_depth(64),
    );
    guard
        .validate_relative_under(base, Path::new(relative))
        .map_err(|error| error.to_string())
}

#[cfg(test)]
mod workspace_guard_tests {
    use super::{confined_conflict_path, has_hidden_segment, validate_sync_dir};
    use std::path::PathBuf;

    fn temp(name: &str) -> PathBuf {
        std::env::temp_dir().join(format!("gb-drive-sync-{name}-{}", std::process::id()))
    }

    #[test]
    fn sync_folders_must_stay_inside_the_allowed_roots() {
        let locale = botcore::i18n::Locale::default();
        let root = temp("root");
        let outside = temp("outside");
        let _ = std::fs::remove_dir_all(&root);
        let _ = std::fs::remove_dir_all(&outside);
        std::fs::create_dir_all(root.join("photos")).expect("create root");
        std::fs::create_dir_all(&outside).expect("create outside");
        let roots = vec![root.canonicalize().expect("canonical root")];

        let inside = root.join("photos").to_string_lossy().to_string();
        assert_eq!(
            validate_sync_dir(&locale, &inside, "local", &roots).ok(),
            Some(
                root.join("photos")
                    .canonicalize()
                    .expect("canonical inside")
            )
        );

        let outside_str = outside.to_string_lossy().to_string();
        assert!(
            validate_sync_dir(&locale, &outside_str, "local", &roots).is_err(),
            "a directory outside every root must be refused"
        );
        for hostile in ["/etc", "/opt/gbo/conf", "/root", ""] {
            assert!(
                validate_sync_dir(&locale, hostile, "local", &roots).is_err(),
                "{hostile:?} must be refused"
            );
        }

        let _ = std::fs::remove_dir_all(&root);
        let _ = std::fs::remove_dir_all(&outside);
    }

    #[test]
    fn hidden_segments_and_parent_traversal_are_refused() {
        let locale = botcore::i18n::Locale::default();
        let root = temp("hidden");
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join(".ssh")).expect("create hidden dir");
        std::fs::create_dir_all(root.join("docs")).expect("create docs");
        let roots = vec![root.canonicalize().expect("canonical root")];

        let hidden = root.join(".ssh").to_string_lossy().to_string();
        assert!(
            validate_sync_dir(&locale, &hidden, "local", &roots).is_err(),
            "a hidden credential directory must be refused"
        );
        assert!(has_hidden_segment(
            &root.join(".ssh").canonicalize().expect("canonical hidden"),
            &roots[0]
        ));
        assert!(!has_hidden_segment(
            &root.join("docs").canonicalize().expect("canonical docs"),
            &roots[0]
        ));

        let traversal = format!("{}/../etc", root.display());
        assert!(
            validate_sync_dir(&locale, &traversal, "local", &roots).is_err(),
            "a '..' segment must be refused"
        );

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn conflict_paths_cannot_escape_a_synced_folder() {
        let base = temp("conflict");
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(base.join("photos")).expect("create base");

        assert_eq!(
            confined_conflict_path(&base, "photos/a.jpg").ok(),
            Some(base.join("photos/a.jpg"))
        );
        for hostile in [
            "../authorized_keys",
            "/etc/passwd",
            "photos/../../../../etc/passwd",
            "..\\..\\secret",
            "",
        ] {
            assert!(
                confined_conflict_path(&base, hostile).is_err(),
                "{hostile:?} must be refused"
            );
        }

        let _ = std::fs::remove_dir_all(&base);
    }

    #[cfg(unix)]
    #[test]
    fn symlinked_sync_folder_outside_the_root_is_refused() {
        let locale = botcore::i18n::Locale::default();
        let root = temp("link-root");
        let outside = temp("link-outside");
        let _ = std::fs::remove_dir_all(&root);
        let _ = std::fs::remove_dir_all(&outside);
        std::fs::create_dir_all(&root).expect("create root");
        std::fs::create_dir_all(&outside).expect("create outside");
        std::os::unix::fs::symlink(&outside, root.join("escape")).expect("create symlink");
        let roots = vec![root.canonicalize().expect("canonical root")];

        let escape = root.join("escape").to_string_lossy().to_string();
        assert!(
            validate_sync_dir(&locale, &escape, "local", &roots).is_err(),
            "a symlink out of the workspace must be refused"
        );
        assert!(confined_conflict_path(root.as_path(), "escape").is_err());

        let _ = std::fs::remove_dir_all(&root);
        let _ = std::fs::remove_dir_all(&outside);
    }
}
