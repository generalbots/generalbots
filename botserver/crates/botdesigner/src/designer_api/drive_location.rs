//! Server-owned Drive location for the Designer's bot `.gbdialog` tree (#4737).

use diesel::prelude::*;
use diesel::sql_types::{Nullable, Text};
use diesel::OptionalExtension;

use super::graph::safe_bas_file_name;
use super::store::DesignerScope;
use super::types::{designer_bot_slug, is_safe_file_name};
use crate::DesignerState;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BotDriveLocation {
    pub bucket: String,
    /// Bot `.gbdialog/` prefix including the trailing slash.
    pub key_prefix: String,
}

impl BotDriveLocation {
    pub fn app_prefix(&self) -> String {
        match self.key_prefix.strip_suffix(".gbdialog/") {
            Some(base) => format!("{base}.gbapp/"),
            None => self.key_prefix.clone(),
        }
    }

    pub fn dialog_key(&self, raw_name: &str) -> String {
        format!("{}{}", self.key_prefix, safe_bas_file_name(raw_name))
    }

    pub fn contains_key(&self, key: &str) -> bool {
        contains_key(&self.key_prefix, key) || contains_key(&self.app_prefix(), key)
    }

    pub fn bot_slug(&self) -> Option<&str> {
        let base = self.key_prefix.strip_suffix(".gbdialog/")?;
        let slug = base.rsplit('/').next().unwrap_or(base).trim();
        if slug.is_empty() {
            None
        } else {
            Some(slug)
        }
    }
}

fn contains_key(prefix: &str, key: &str) -> bool {
    if key.contains('\0') || key.contains('\\') || key.starts_with('/') || key.contains("..") {
        return false;
    }
    match key.strip_prefix(prefix) {
        Some(rest) => !rest.is_empty() && rest.split('/').all(is_safe_file_name),
        None => false,
    }
}

pub fn org_drive_bucket(org_slug: &str) -> String {
    let trimmed = org_slug.trim();
    let base = trimmed.strip_suffix("-org").unwrap_or(trimmed);
    format!("{base}.gborg")
}

pub fn location_for_parts(
    bot_name: &str,
    branch_slug: Option<&str>,
    org_slug: Option<&str>,
) -> BotDriveLocation {
    let bot = bot_name.trim();
    let bot = if bot.is_empty() { "default" } else { bot };
    match org_slug.map(str::trim).filter(|slug| !slug.is_empty()) {
        Some(org) => {
            let workspace = branch_slug
                .map(str::trim)
                .filter(|slug| !slug.is_empty())
                .unwrap_or(bot);
            BotDriveLocation {
                bucket: org_drive_bucket(org),
                key_prefix: format!("{workspace}.gbai/{bot}.gbdialog/"),
            }
        }
        None => BotDriveLocation {
            bucket: format!("{bot}.gbai"),
            key_prefix: format!("{bot}.gbdialog/"),
        },
    }
}

fn fallback_location(state: &DesignerState) -> BotDriveLocation {
    let bucket = state.bucket_name.trim();
    let slug = designer_bot_slug(bucket).unwrap_or_else(|| "default".to_string());
    let bucket = if bucket.is_empty() {
        format!("{slug}.gbai")
    } else {
        bucket.to_string()
    };
    BotDriveLocation {
        bucket,
        key_prefix: format!("{slug}.gbdialog/"),
    }
}

#[derive(QueryableByName)]
struct BotDriveRow {
    #[diesel(sql_type = Text)]
    name: String,
    #[diesel(sql_type = Nullable<Text>)]
    branch_slug: Option<String>,
    #[diesel(sql_type = Nullable<Text>)]
    org_slug: Option<String>,
}

pub fn resolve_default_drive_location(
    state: &DesignerState,
    conn: &mut PgConnection,
) -> BotDriveLocation {
    let row = diesel::sql_query(
        "SELECT b.name, br.slug AS branch_slug, o.slug AS org_slug \
         FROM bots b \
         LEFT JOIN branches br ON br.id = b.branch_id \
         LEFT JOIN organizations o ON o.org_id = b.org_id \
         WHERE b.is_default_for_branch = TRUE \
         ORDER BY b.created_at ASC LIMIT 1",
    )
    .get_result::<BotDriveRow>(conn)
    .optional();
    match row {
        Ok(Some(row)) => location_for_parts(
            &row.name,
            row.branch_slug.as_deref(),
            row.org_slug.as_deref(),
        ),
        _ => fallback_location(state),
    }
}

/// Resolve the Drive location only from the bot and tenant selected for the
/// verified request scope. A missing scoped row is an error, never a global
/// first-bot or configured-bucket fallback.
pub fn resolve_drive_location_for_scope(
    _state: &DesignerState,
    conn: &mut PgConnection,
    scope: &DesignerScope,
) -> Result<BotDriveLocation, String> {
    let row = diesel::sql_query(
        "SELECT b.name, br.slug AS branch_slug, o.slug AS org_slug \
         FROM bots b JOIN branches br ON br.id = b.branch_id AND br.org_id = b.org_id \
         JOIN organizations o ON o.org_id = b.org_id \
         WHERE b.id = $1 AND b.org_id = $2 AND b.branch_id = $3 AND b.is_active = TRUE",
    )
    .bind::<diesel::sql_types::Uuid, _>(scope.bot_id)
    .bind::<diesel::sql_types::Uuid, _>(scope.org_id)
    .bind::<diesel::sql_types::Uuid, _>(scope.branch_id)
    .get_result::<BotDriveRow>(conn)
    .optional()
    .map_err(|error| error.to_string())?
    .ok_or_else(|| "no active bot in verified Designer scope".to_string())?;
    Ok(location_for_parts(
        &row.name,
        row.branch_slug.as_deref(),
        row.org_slug.as_deref(),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn org_layout_uses_branch_workspace_and_bot_dialog_folder() {
        let location = location_for_parts("sample", Some("sample"), Some("sample"));
        assert_eq!(location.bucket, "sample.gborg");
        assert_eq!(location.key_prefix, "sample.gbai/sample.gbdialog/");
        assert_eq!(
            location.dialog_key("Welcome Dialog"),
            "sample.gbai/sample.gbdialog/Welcome-Dialog.bas"
        );
        assert!(location.contains_key("sample.gbai/sample.gbdialog/welcome.bas"));
        assert!(location.contains_key("sample.gbai/sample.gbapp/app/index.html"));
        assert!(!location.contains_key("other.gbai/sample.gbdialog/welcome.bas"));
        assert!(!location.contains_key("sample.gbai/sample.gbdialog/../escape.bas"));
    }

    #[test]
    fn standalone_layout_uses_bot_bucket() {
        let location = location_for_parts("beiner", None, None);
        assert_eq!(location.bucket, "beiner.gbai");
        assert_eq!(location.key_prefix, "beiner.gbdialog/");
        assert!(location.contains_key("beiner.gbdialog/start.bas"));
        assert!(!location.contains_key("beiner.gbdialog/start.txt"));
    }

    #[test]
    fn legacy_org_suffix_maps_to_gborg_bucket() {
        assert_eq!(org_drive_bucket("cristo-org"), "cristo.gborg");
        assert_eq!(org_drive_bucket("cristo"), "cristo.gborg");
    }
}
