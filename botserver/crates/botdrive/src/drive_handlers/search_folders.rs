//! Folder results for Drive search.
//!
//! Drive folders are zero-byte `<key>/` markers or implied by nested keys.
//! The search handler used to skip every key ending in `/`, so a folder the
//! user just created could never be found by name. This module turns an
//! object key into the matching folder rows without touching storage.

const INTERNAL_DIRS: [&str; 2] = [".versions", ".trash"];

fn is_internal(name: &str) -> bool {
    INTERNAL_DIRS.iter().any(|internal| *internal == name)
}

/// Folder rows `(name, full_path)` matching `query_lower` along one object
/// key. `prefix` is the listing prefix used for the search, if any; the
/// returned path keeps that prefix so it opens like a normal listing row.
pub(super) fn matching_folders(
    prefix: Option<&str>,
    key: &str,
    query_lower: &str,
) -> Vec<(String, String)> {
    if query_lower.is_empty() || key.is_empty() {
        return Vec::new();
    }
    let base = prefix.unwrap_or("").trim_end_matches('/');
    let trimmed = key.trim_end_matches('/');
    let relative = if base.is_empty() {
        trimmed.trim_start_matches('/')
    } else if trimmed.starts_with(base) {
        trimmed[base.len()..].trim_start_matches('/')
    } else {
        trimmed.trim_start_matches('/')
    };
    let parts: Vec<&str> = relative.split('/').filter(|part| !part.is_empty()).collect();
    if parts.is_empty() || parts.iter().any(|part| is_internal(part)) {
        return Vec::new();
    }
    // A slash-terminated key is itself a folder marker; a regular object only
    // contributes its parent directories.
    let folder_count = if key.ends_with('/') {
        parts.len()
    } else {
        parts.len().saturating_sub(1)
    };

    let mut matches = Vec::new();
    let mut cumulative: Vec<&str> = Vec::new();
    for part in parts.iter().take(folder_count) {
        cumulative.push(*part);
        if is_internal(part) || !part.to_lowercase().contains(query_lower) {
            continue;
        }
        let joined = cumulative.join("/");
        let path = if base.is_empty() {
            joined
        } else {
            format!("{base}/{joined}")
        };
        matches.push(((*part).to_string(), path));
    }
    matches
}

#[cfg(test)]
mod tests {
    use super::matching_folders;

    #[test]
    fn an_empty_folder_marker_matches_by_name() {
        let hits = matching_folders(
            Some("sample.gbai/sample.gbdrive/"),
            "sample.gbai/sample.gbdrive/Reports/",
            "reports",
        );
        assert_eq!(
            hits,
            vec![(
                "Reports".to_string(),
                "sample.gbai/sample.gbdrive/Reports".to_string()
            )]
        );
    }

    #[test]
    fn a_nested_file_surfaces_its_parent_folders() {
        let key = "sample.gbai/sample.gbdrive/Projects/planning/brief.pdf";
        let hits = matching_folders(Some("sample.gbai/sample.gbdrive/"), key, "planning");
        assert_eq!(
            hits,
            vec![(
                "planning".to_string(),
                "sample.gbai/sample.gbdrive/Projects/planning".to_string()
            )]
        );
        assert!(matching_folders(Some("sample.gbai/sample.gbdrive/"), key, "brief").is_empty());
    }

    #[test]
    fn internal_folders_are_never_returned() {
        let key = ".trash/user/mvp/Reports/old.txt";
        assert!(matching_folders(None, key, "reports").is_empty());
        assert!(matching_folders(None, "users/u-1/.versions/a.txt", "versions").is_empty());
    }

    #[test]
    fn a_folder_name_must_contain_the_whole_query() {
        let key = "users/u-1/Projects/";
        assert!(matching_folders(None, key, "project").len() == 1);
        assert!(matching_folders(None, key, "proj / plan").is_empty());
    }
}
