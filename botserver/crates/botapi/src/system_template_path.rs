//! #3637 — confinement for the setup wizard's `bot_template` value.
//!
//! `apply_bot_template` joins a client-supplied template path to the templates
//! directory and recursively reads/uploads every file below it. `PathBuf::join`
//! discards the base for an absolute path and folds `..`, so the value is
//! validated here before any directory is opened.

use std::path::{Component, Path, PathBuf};

/// Guard for a wizard-supplied `bot_template`.
///
/// The value arrives in the `/api/setup/configure` request body. Hidden names
/// are allowed (template folders may start with a dot) and symlinks are not
/// followed; containment is enforced by canonicalization under the templates
/// directory, so an absolute path, `..` or an escaping link is refused.
fn template_path_guard() -> botsecurity::path_guard::PathGuard {
    botsecurity::path_guard::PathGuard::new(
        botsecurity::path_guard::PathGuardConfig::new()
            .allow_hidden(true)
            .allow_symlinks(false)
            .with_denied_extensions(Vec::new())
            .with_max_depth(16),
    )
}

/// Shape allowlist for a template name: one to three plain components whose
/// last component is a `.gbai` directory. This is stricter than containment:
/// even a file that exists under the templates root is not a template unless
/// it has the shipped naming shape.
fn is_allowed_template_name(template_path: &str) -> bool {
    let trimmed = template_path.trim();
    if trimmed.is_empty() || trimmed.len() > 256 {
        return false;
    }
    let candidate = Path::new(trimmed);
    if candidate.is_absolute() {
        return false;
    }
    let mut components: Vec<String> = Vec::new();
    for component in candidate.components() {
        match component {
            Component::Normal(name) => {
                let name = name.to_string_lossy();
                if name.is_empty()
                    || name.starts_with('.')
                    || !name
                        .chars()
                        .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '-' | '_' | '.'))
                {
                    return false;
                }
                components.push(name.into_owned());
            }
            Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => return false,
        }
    }
    !components.is_empty()
        && components.len() <= 3
        && components
            .last()
            .is_some_and(|component| component.ends_with(".gbai"))
}

/// Resolve `template_path` under `templates_dir`.
pub(crate) fn confined_template_dir(
    templates_dir: &str,
    template_path: &str,
) -> Result<PathBuf, String> {
    if !is_allowed_template_name(template_path) {
        return Err(format!(
            "invalid bot template name {template_path:?}: expected a relative .gbai directory"
        ));
    }
    template_path_guard()
        .validate_relative_under(Path::new(templates_dir), Path::new(template_path))
        .map_err(|error| format!("invalid bot template path {template_path:?}: {error}"))
}

#[cfg(test)]
mod template_path_tests {
    use super::confined_template_dir;
    use std::path::Path;

    const ROOT: &str = "/srv/gb/templates/bots";

    #[test]
    fn hostile_template_paths_are_rejected() {
        for hostile in [
            "../../../../opt/gbo/bin/botserver-stack/conf",
            "/opt/gbo/bin/botserver-stack/conf",
            "core/../../secret",
            "a\\b",
            "a\0b",
            "",
            ".",
            "core/default.txt",
            "a/b/c/d.gbai",
            "core/.hidden.gbai",
        ] {
            assert!(
                confined_template_dir(ROOT, hostile).is_err(),
                "{hostile:?} must be rejected"
            );
        }
    }

    #[test]
    fn valid_template_paths_resolve_under_the_templates_dir() {
        let root = Path::new(ROOT);
        assert_eq!(
            confined_template_dir(ROOT, "core/default.gbai").ok(),
            Some(root.join("core/default.gbai"))
        );
        assert_eq!(
            confined_template_dir(ROOT, "./apps/site.gbai").ok(),
            Some(root.join("apps/site.gbai"))
        );
    }

    #[cfg(unix)]
    #[test]
    fn symlinked_template_escape_is_rejected() {
        let base = std::env::temp_dir().join(format!("gb-setup-tpl-{}", std::process::id()));
        let outside = std::env::temp_dir().join(format!("gb-setup-out-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let _ = std::fs::remove_dir_all(&outside);
        std::fs::create_dir_all(&base).expect("create templates dir");
        std::fs::create_dir_all(&outside).expect("create outside dir");
        std::fs::write(outside.join("secret.gbai"), "x").expect("write outside file");
        std::os::unix::fs::symlink(&outside, base.join("escape")).expect("create symlink");

        let base = base.to_string_lossy();
        assert!(confined_template_dir(&base, "escape/secret.gbai").is_err());
        assert!(confined_template_dir(&base, "escape").is_err());

        let _ = std::fs::remove_dir_all(base.as_ref());
        let _ = std::fs::remove_dir_all(&outside);
    }
}
