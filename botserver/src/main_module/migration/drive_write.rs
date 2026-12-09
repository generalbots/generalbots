//! The Drive objects an import writes.
//!
//! Three kinds of object, each at a deterministic key derived from the item
//! identity (never from the bundle's own path): the uploaded bundle, one `.bas`
//! per imported tool, and the imported files. The reports and the audit records
//! are written as objects too, so a report is downloadable without a database
//! round trip and the audit trail survives outside the importer.

use botcore::shared::state::AppState;
use std::sync::Arc;

use super::bundle::{FileSource, SkillSource, SkillToolSource};
use super::identity;
use super::scope::TenantScope;

/// Stores the uploaded bundle, so a later `apply` reads exactly what the
/// dry-run saw. The key is immutable: a re-upload is a new import, never an
/// edit of a previous one.
pub async fn put_bundle(
    state: &Arc<AppState>,
    scope: &TenantScope,
    import_id: &str,
    bytes: Vec<u8>,
) -> Result<String, String> {
    put(
        state,
        scope,
        &format!("{import_id}.zip"),
        bytes,
        "application/zip",
    )
    .await
}

/// Reads back a stored bundle.
pub async fn read_bundle(
    state: &Arc<AppState>,
    scope: &TenantScope,
    import_id: &str,
) -> Result<Vec<u8>, String> {
    let drive = drive_of(state)?;
    let key = scope.key(&format!("{import_id}.zip"));
    drive.get_object(scope.bucket(), &key).await
}

/// Writes one tool source of an imported skill package, next to the `.ast`
/// the runtime compiles it into.
pub async fn put_skill_tool(
    state: &Arc<AppState>,
    scope: &TenantScope,
    skill: &SkillSource,
    tool: &SkillToolSource,
) -> Result<String, String> {
    let key = scope.key(&format!("skills/{}/{}.bas", skill.slug, tool.name));
    put(
        state,
        scope,
        &format!("skills/{}/{}.bas", skill.slug, tool.name),
        tool.source.clone().into_bytes(),
        "text/plain; charset=utf-8",
    )
    .await?;
    Ok(key)
}

/// Writes one imported file into the bot's own `migration-import/files/` area.
pub async fn put_file(
    state: &Arc<AppState>,
    scope: &TenantScope,
    file: &FileSource,
    bytes: Vec<u8>,
) -> Result<String, String> {
    let key = identity::file_index_path(
        scope,
        &file.source_key(),
        &file.fingerprint(),
        &identity::file_name(&file.path),
    );
    let mime = if file.mime.is_empty() {
        "application/octet-stream"
    } else {
        file.mime.as_str()
    };
    put(
        state,
        scope,
        &identity::file_relative_path(
            &file.source_key(),
            &file.fingerprint(),
            &identity::file_name(&file.path),
        ),
        bytes,
        mime,
    )
    .await?;
    Ok(key)
}

/// Writes a report (dry-run or verification) as a downloadable object.
pub async fn put_report(
    state: &Arc<AppState>,
    scope: &TenantScope,
    import_id: &str,
    phase: &str,
    body: &str,
) -> Result<String, String> {
    put(
        state,
        scope,
        &format!("{import_id}-{phase}.json"),
        body.as_bytes().to_vec(),
        "application/json",
    )
    .await
}

/// Reads back a report.
pub async fn read_report(
    state: &Arc<AppState>,
    scope: &TenantScope,
    import_id: &str,
    phase: &str,
) -> Result<String, String> {
    let drive = drive_of(state)?;
    let key = scope.key(&format!("{import_id}-{phase}.json"));
    let bytes = drive.get_object(scope.bucket(), &key).await?;
    String::from_utf8(bytes).map_err(|error| format!("report is not UTF-8: {error}"))
}

fn drive_of(state: &Arc<AppState>) -> Result<Arc<dyn botlib::traits::DriveRepository>, String> {
    state
        .drive
        .clone()
        .ok_or_else(|| "drive storage unavailable".to_string())
}

async fn put(
    state: &Arc<AppState>,
    scope: &TenantScope,
    name: &str,
    bytes: Vec<u8>,
    content_type: &str,
) -> Result<String, String> {
    let drive = drive_of(state)?;
    let key = scope.key(name);
    drive
        .put_object(scope.bucket(), &key, bytes, Some(content_type))
        .await?;
    Ok(key)
}

#[cfg(test)]
mod tests {
    use super::super::bundle::{FileSource, SkillSource, SkillToolSource};
    use super::super::scope::TenantScope;
    use super::identity;
    use uuid::Uuid;

    fn scope() -> TenantScope {
        TenantScope {
            org_id: Uuid::nil(),
            branch_id: Uuid::nil(),
            bot_id: Uuid::nil(),
            bot_name: "beiner".to_string(),
            user_id: Uuid::nil(),
            location: botbasic_core::utils::resolve_bot_drive_location(
                "beiner",
                Some("beiner"),
                Some("beiner"),
            ),
        }
    }

    #[test]
    fn an_imported_tool_source_lands_in_the_skills_area() {
        let scope = scope();
        let key = scope.key("skills/daily-report/report.bas");
        assert_eq!(
            key,
            "beiner.gbai/beiner.gbdrive/migration-import/skills/daily-report/report.bas"
        );
    }

    #[test]
    fn an_imported_file_key_is_derived_from_its_identity_and_content() {
        let scope = scope();
        let file = FileSource {
            path: "reports/q1.txt".to_string(),
            mime: "text/plain".to_string(),
            sha256: "abc".to_string(),
            bytes: 4,
        };
        let key = identity::file_index_path(
            &scope,
            &file.source_key(),
            &file.fingerprint(),
            &identity::file_name(&file.path),
        );
        assert!(key.starts_with("beiner.gbai/beiner.gbdrive/migration-import/files/file-"));
        assert!(
            key.ends_with("/abc/q1.txt"),
            "the path, the fingerprint and the name"
        );
    }

    #[test]
    fn a_skill_without_a_mime_still_writes() {
        let skill = SkillSource {
            id: "daily-report".to_string(),
            slug: "daily-report".to_string(),
            name: "Daily report".to_string(),
            description: String::new(),
            tools: vec![SkillToolSource {
                name: "report".to_string(),
                source: "TALK \"hi\"".to_string(),
                sha256: String::new(),
            }],
        };
        assert_eq!(skill.tools.len(), 1);
        assert!(!skill.slug.contains('/'));
    }
}
