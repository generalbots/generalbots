//! #3638 — path confinement for the deployment API.
//!
//! `GeneratedApp::temp_dir` joins a caller-supplied `app_name` under the
//! deployment temp root, then the write loop joins every `files[].path` below
//! it. `PathBuf::join` discards the base for an absolute argument and folds
//! `..`, so both values are validated here before any filesystem call.

use std::path::{Component, Path, PathBuf};

use super::types::DeploymentError;

/// `app_name` becomes exactly one directory under the deployment temp root.
pub fn validate_app_name(name: &str) -> Result<(), DeploymentError> {
    if name.is_empty() || name.len() > 128 || name == "." || name == ".." {
        return Err(DeploymentError::ConfigurationError(
            "app_name must be a non-empty slug of at most 128 characters".to_string(),
        ));
    }
    if name
        .chars()
        .any(|c| !(c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.')))
    {
        return Err(DeploymentError::ConfigurationError(
            "app_name contains a forbidden character".to_string(),
        ));
    }
    Ok(())
}

/// Validate `files[].path` as a plain relative path.
///
/// Absolute paths, Windows roots/prefixes, `..`, backslashes and control
/// characters are refused; `.` segments are folded away. The returned path is
/// safe to join under the deployment temp dir.
pub fn validate_relative_file_path(path: &str) -> Result<PathBuf, DeploymentError> {
    if path.is_empty() || path.len() > 4096 || path.contains('\0') {
        return Err(DeploymentError::ConfigurationError(
            "file path must be a non-empty path under 4096 bytes".to_string(),
        ));
    }
    if path.contains('\\') {
        return Err(DeploymentError::ConfigurationError(
            "file path must use '/' separators".to_string(),
        ));
    }
    let candidate = Path::new(path);
    if candidate.is_absolute() || candidate.has_root() {
        return Err(DeploymentError::ConfigurationError(
            "file path must be relative to the deployment root".to_string(),
        ));
    }
    let mut relative = PathBuf::new();
    for component in candidate.components() {
        match component {
            Component::Normal(name) => relative.push(name),
            Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                return Err(DeploymentError::ConfigurationError(
                    "file path must stay inside the deployment root".to_string(),
                ));
            }
        }
    }
    if relative.as_os_str().is_empty() {
        return Err(DeploymentError::ConfigurationError(
            "file path must name a file".to_string(),
        ));
    }
    Ok(relative)
}

#[cfg(test)]
mod path_guard_tests {
    use super::{validate_app_name, validate_relative_file_path};
    use crate::types::{GeneratedApp, GeneratedFile};

    #[test]
    fn app_names_that_escape_the_temp_root_are_rejected() {
        let too_long = "a".repeat(129);
        for hostile in [
            "",
            ".",
            "..",
            "../evil",
            "../../../../tmp/evil",
            "/tmp/evil",
            "a/b",
            "a\\b",
            "a\0b",
            too_long.as_str(),
        ] {
            assert!(
                validate_app_name(hostile).is_err(),
                "{hostile:?} must be rejected"
            );
        }
        for valid in ["shop", "my-app_2", "site.example"] {
            assert!(validate_app_name(valid).is_ok(), "{valid:?} must be valid");
        }
    }

    #[test]
    fn file_paths_that_escape_the_temp_root_are_rejected() {
        let too_long = format!("{}/x", "a".repeat(4097));
        for hostile in [
            "",
            ".",
            "..",
            "../authorized_keys",
            "/home/gbuser/.ssh/authorized_keys",
            "a/../../b",
            "a\\..\\b",
            "C:\\Windows\\evil",
            "a\0b",
            too_long.as_str(),
        ] {
            assert!(
                validate_relative_file_path(hostile).is_err(),
                "{hostile:?} must be rejected"
            );
        }
        assert_eq!(
            validate_relative_file_path("./src/./main.rs").expect("relative"),
            std::path::PathBuf::from("src/main.rs")
        );
        assert!(validate_relative_file_path(".forgejo/workflows/deploy.yml").is_ok());
    }

    #[test]
    fn write_files_to_refuses_a_traversal_path() {
        let app = GeneratedApp {
            name: "shop".to_string(),
            description: "test".to_string(),
            files: vec![GeneratedFile {
                path: "../escaped.txt".to_string(),
                content: b"x".to_vec(),
            }],
        };
        let temp_dir = std::env::temp_dir().join(format!("gb-deploy-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&temp_dir);
        std::fs::create_dir_all(&temp_dir).expect("create temp dir");
        assert!(app.write_files_to(&temp_dir).is_err());
        assert!(!temp_dir
            .parent()
            .unwrap_or(&temp_dir)
            .join("escaped.txt")
            .exists());
        let _ = std::fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn write_files_to_keeps_a_plain_file_inside_the_temp_dir() {
        let app = GeneratedApp {
            name: "shop".to_string(),
            description: "test".to_string(),
            files: vec![GeneratedFile {
                path: "src/main.rs".to_string(),
                content: b"fn main() {}".to_vec(),
            }],
        };
        let temp_dir = std::env::temp_dir().join(format!("gb-deploy-ok-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&temp_dir);
        std::fs::create_dir_all(&temp_dir).expect("create temp dir");
        app.write_files_to(&temp_dir).expect("plain path writes");
        assert_eq!(
            std::fs::read(temp_dir.join("src/main.rs")).expect("read back"),
            b"fn main() {}"
        );
        let _ = std::fs::remove_dir_all(&temp_dir);
    }
}
