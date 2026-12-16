//! Destination and Drive placement for additional bots (#4232).
//!
//! A second bot in an existing Cloud workspace lives beneath the org bucket and
//! the workspace (branch) prefix: `{org}.gborg/{branch}.gbai/{bot}.gb*`. It is
//! never placed in its own `{bot}.gbai` bucket and its files never share keys
//! with a sibling bot.

use super::types::{BotCreateError, TemplateOption};
use botsecurity::path_guard::{PathGuard, PathGuardConfig};
use std::path::{Path, PathBuf};

pub const RECOMMENDED_TEMPLATE: &str = "core/default.gbai";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BotDriveLayout {
    pub org_slug: String,
    pub branch_slug: String,
    pub bot_slug: String,
    pub bucket: String,
    pub workspace_prefix: String,
    pub bot_prefix: String,
}

impl BotDriveLayout {
    pub fn new(
        org_slug: &str,
        branch_slug: &str,
        bot_slug: &str,
    ) -> Result<Self, BotCreateError> {
        for (label, value) in [
            ("organization", org_slug),
            ("workspace", branch_slug),
            ("bot", bot_slug),
        ] {
            if !safe_segment(value) {
                return Err(BotCreateError::InvalidName(format!(
                    "The {label} address is not valid for Drive storage."
                )));
            }
        }
        let bucket_label = org_slug.strip_suffix("-org").unwrap_or(org_slug);
        let bucket = format!("{bucket_label}.gborg");
        let workspace_prefix = format!("{branch_slug}.gbai/");
        let bot_prefix = format!("{workspace_prefix}{bot_slug}.");
        Ok(Self {
            org_slug: org_slug.to_string(),
            branch_slug: branch_slug.to_string(),
            bot_slug: bot_slug.to_string(),
            bucket,
            workspace_prefix,
            bot_prefix,
        })
    }

    pub fn owned_prefixes(&self) -> Vec<String> {
        ["gbdialog/", "gbkb/", "gbdrive/", "gbot/"]
            .iter()
            .map(|suffix| format!("{}{suffix}", self.bot_prefix))
            .collect()
    }

    pub fn marker_keys(&self) -> Vec<String> {
        ["gbdialog", "gbkb", "gbdrive", "gbot"]
            .iter()
            .map(|suffix| format!("{}{suffix}/.keep", self.bot_prefix))
            .collect()
    }

    /// True only for keys that belong to this exact bot's four directories.
    pub fn owns_key(&self, key: &str) -> bool {
        self.owned_prefixes()
            .iter()
            .any(|prefix| key.starts_with(prefix))
    }
}

fn safe_segment(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 120
        && value != "."
        && value != ".."
        && value
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '-' | '_' | '.'))
        && !value.contains("..")
}

#[derive(Debug, Clone)]
pub struct ValidatedTemplate {
    pub id: String,
    pub source_path: PathBuf,
}

fn template_path_guard() -> PathGuard {
    PathGuard::new(
        PathGuardConfig::new()
            .allow_hidden(true)
            .allow_symlinks(true)
            .with_denied_extensions(Vec::new())
            .with_max_depth(16),
    )
}

/// Normalizes a template selection without touching the filesystem.
pub fn normalize_template_id(requested: Option<&str>) -> Result<String, BotCreateError> {
    let raw = requested
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .unwrap_or(RECOMMENDED_TEMPLATE);
    let unavailable = || BotCreateError::TemplateUnavailable {
        template: raw.chars().take(160).collect(),
    };
    if raw.len() > 160
        || raw.starts_with('/')
        || raw.contains('\\')
        || raw.contains('\0')
        || raw.contains("//")
    {
        return Err(unavailable());
    }
    let parts: Vec<&str> = raw
        .split('/')
        .filter(|part| !part.is_empty() && *part != ".")
        .collect();
    if parts.is_empty() || parts.iter().any(|part| *part == "..") {
        return Err(unavailable());
    }
    Ok(parts.join("/"))
}

/// Validates that the selected template exists under `templates_dir`.
pub fn validate_template_availability(
    templates_dir: &str,
    requested: Option<&str>,
) -> Result<ValidatedTemplate, BotCreateError> {
    let id = normalize_template_id(requested)?;
    if templates_dir.trim().is_empty() {
        return Err(BotCreateError::TemplateUnavailable { template: id });
    }
    let base = Path::new(templates_dir);
    let resolved = template_path_guard()
        .validate_relative_under(base, Path::new(&id))
        .map_err(|_| BotCreateError::TemplateUnavailable {
            template: id.clone(),
        })?;
    if !resolved.is_dir() {
        return Err(BotCreateError::TemplateUnavailable { template: id });
    }
    Ok(ValidatedTemplate {
        id,
        source_path: resolved,
    })
}

/// Builds the available template options from the configured templates dir.
/// The recommended starter is always first; missing directories fall back to
/// that single option and validation still runs again on submission.
pub fn discover_templates(templates_dir: &str) -> Vec<TemplateOption> {
    let recommended = TemplateOption {
        id: RECOMMENDED_TEMPLATE.to_string(),
        label: template_label(RECOMMENDED_TEMPLATE),
        recommended: true,
    };
    let mut options = vec![recommended];
    if templates_dir.trim().is_empty() {
        return options;
    }
    let base = Path::new(templates_dir);
    let Ok(groups) = std::fs::read_dir(base) else {
        return options;
    };
    let mut found = Vec::new();
    for group in groups.flatten() {
        let group_path = group.path();
        if !group_path.is_dir() {
            continue;
        }
        let Some(group_name) = group.file_name().to_str().map(str::to_string) else {
            continue;
        };
        let Ok(entries) = std::fs::read_dir(&group_path) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_dir() {
                continue;
            }
            let Some(name) = entry.file_name().to_str().map(str::to_string) else {
                continue;
            };
            if !name.ends_with(".gbai") {
                continue;
            }
            let id = format!("{group_name}/{name}");
            if id == RECOMMENDED_TEMPLATE || options.iter().any(|option| option.id == id) {
                continue;
            }
            found.push(TemplateOption {
                label: template_label(&id),
                id,
                recommended: false,
            });
            if found.len() >= 200 {
                break;
            }
        }
        if found.len() >= 200 {
            break;
        }
    }
    found.sort_by(|a, b| a.id.cmp(&b.id));
    options.extend(found);
    options
}

fn template_label(id: &str) -> String {
    match id {
        RECOMMENDED_TEMPLATE => "Default starter".to_string(),
        "sales/attendance-crm.gbai" => "Attendance XRM".to_string(),
        "sales/helpdesk.gbai" => "Helpdesk".to_string(),
        "education/edu.gbai" => "Education".to_string(),
        other => {
            let last = other.rsplit('/').next().unwrap_or(other);
            let stem = last.strip_suffix(".gbai").unwrap_or(last);
            let words: Vec<String> = stem
                .split(['-', '_'])
                .filter(|word| !word.is_empty())
                .map(|word| {
                    let mut chars = word.chars();
                    match chars.next() {
                        Some(first) => format!("{}{}", first.to_uppercase(), chars.as_str()),
                        None => String::new(),
                    }
                })
                .collect();
            if words.is_empty() {
                "Template".to_string()
            } else {
                words.join(" ")
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn second_bot_is_placed_beneath_the_branch_workspace_prefix() {
        let layout = BotDriveLayout::new("acme", "sales", "zephyr").unwrap();
        assert_eq!(layout.bucket, "acme.gborg");
        assert_eq!(layout.workspace_prefix, "sales.gbai/");
        assert_eq!(layout.bot_prefix, "sales.gbai/zephyr.");
        assert_eq!(
            layout.owned_prefixes(),
            vec![
                "sales.gbai/zephyr.gbdialog/".to_string(),
                "sales.gbai/zephyr.gbkb/".to_string(),
                "sales.gbai/zephyr.gbdrive/".to_string(),
                "sales.gbai/zephyr.gbot/".to_string(),
            ]
        );
        assert!(!layout.bot_prefix.contains(".gbai/zephyr.gbai"));
    }

    #[test]
    fn legacy_org_suffix_is_not_part_of_the_bucket_label() {
        let layout = BotDriveLayout::new("acme-org", "sales", "zephyr").unwrap();
        assert_eq!(layout.bucket, "acme.gborg");
    }

    #[test]
    fn owned_keys_exclude_sibling_bots() {
        let layout = BotDriveLayout::new("acme", "sales", "zephyr").unwrap();
        assert!(layout.owns_key("sales.gbai/zephyr.gbdrive/report.pdf"));
        assert!(!layout.owns_key("sales.gbai/zephyr-two.gbdrive/report.pdf"));
        assert!(!layout.owns_key("sales.gbai/other.gbdialog/start.bas"));
    }

    #[test]
    fn hostile_path_segments_are_rejected() {
        assert!(BotDriveLayout::new("acme", "../other", "zephyr").is_err());
        assert!(BotDriveLayout::new("acme", "sales", "../zephyr").is_err());
        assert!(BotDriveLayout::new("acme", "sales", "").is_err());
    }

    #[test]
    fn template_ids_are_normalized_and_traversal_is_refused() {
        assert_eq!(
            normalize_template_id(None).unwrap(),
            RECOMMENDED_TEMPLATE
        );
        assert_eq!(
            normalize_template_id(Some("./sales/./helpdesk.gbai")).unwrap(),
            "sales/helpdesk.gbai"
        );
        assert!(normalize_template_id(Some("../secret.gbai")).is_err());
        assert!(normalize_template_id(Some("/etc/passwd")).is_err());
        assert!(normalize_template_id(Some("a\\b.gbai")).is_err());
    }

    #[test]
    fn template_availability_checks_the_existing_directory() {
        let base = std::env::temp_dir().join(format!(
            "botcloud-create-tpl-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(base.join("core/default.gbai")).expect("create template dir");
        let root = base.to_string_lossy().to_string();
        let valid = validate_template_availability(&root, None).expect("default template");
        assert_eq!(valid.id, RECOMMENDED_TEMPLATE);
        assert!(validate_template_availability(&root, Some("sales/missing.gbai")).is_err());
        let _ = std::fs::remove_dir_all(&base);
    }
}
