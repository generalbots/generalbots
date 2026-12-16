//! Resumable bot bucket provisioning (#4230).
//!
//! `create_bot_bucket_resumable` separates safe replay from template
//! recovery: a requested template that is missing returns `TemplateNotFound`
//! instead of silently substituting a generic bot. The caller records the
//! stage error and asks the user to choose a recovery path.

use super::copy_dir_all::template_path_guard;
use super::*;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BucketProvisionError {
    InvalidTemplate(String),
    TemplateNotFound(String),
    BucketUnavailable(String),
    TemplateUploadFailed(String),
    UploadFailed(String),
}

impl BucketProvisionError {
    pub fn safe_code(&self) -> &'static str {
        match self {
            Self::InvalidTemplate(_) => "invalid_template",
            Self::TemplateNotFound(_) => "template_unavailable",
            Self::BucketUnavailable(_) => "bucket_unavailable",
            Self::TemplateUploadFailed(_) => "template_upload_failed",
            Self::UploadFailed(_) => "bot_files_upload_failed",
        }
    }

    pub fn is_missing_template(&self) -> bool {
        matches!(self, Self::TemplateNotFound(_))
    }
}

impl std::fmt::Display for BucketProvisionError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::InvalidTemplate(detail)
            | Self::TemplateNotFound(detail)
            | Self::BucketUnavailable(detail)
            | Self::TemplateUploadFailed(detail)
            | Self::UploadFailed(detail) => write!(f, "{}: {detail}", self.safe_code()),
        }
    }
}

fn short_id() -> String {
    let raw = Uuid::new_v4().simple().to_string();
    raw[..8].to_string()
}

/// Idempotently ensures `{alias}/{org_slug}.gborg` and the first bot files.
/// Missing templates are not replaced with a generic bot; the caller must
/// return a recovery choice to the user.
pub fn create_bot_bucket_resumable(
    config: &SaasConfig,
    org_slug: &str,
    bot_slug: &str,
    bot_name: &str,
    template: Option<&str>,
) -> Result<(), BucketProvisionError> {
    let alias = &config.mc_alias;
    let oc = resolve_oc_binary(&config.mc_path);
    let org_bucket = format!("{alias}/{org_slug}.gborg");

    let mb = SafeCommand::new(&oc)
        .and_then(|c| c.arg("mb"))
        .and_then(|c| c.arg(&org_bucket))
        .and_then(|c| c.arg("--ignore-existing"))
        .map_err(|e| BucketProvisionError::BucketUnavailable(format!("oc mb guard: {e}")))?
        .execute()
        .map_err(|e| BucketProvisionError::BucketUnavailable(format!("oc mb failed: {e}")))?;

    if !mb.status.success() {
        let stderr = String::from_utf8_lossy(&mb.stderr).trim().to_string();
        return Err(BucketProvisionError::BucketUnavailable(stderr));
    }

    if let Some(template_path) = template {
        let templates_dir = &config.templates_dir;
        let src = template_path_guard()
            .validate_relative_under(Path::new(templates_dir), Path::new(template_path))
            .map_err(|e| {
                tracing::warn!(
                    "create_bot_bucket_resumable: rejected template path {template_path:?}: {e}"
                );
                BucketProvisionError::InvalidTemplate(format!(
                    "invalid template path: {}",
                    botsecurity::error_sanitizer::log_and_sanitize(
                        &e,
                        "botcloud::create_bot_bucket_resumable",
                        None,
                    )
                    .message
                ))
            })?;
        if !src.exists() {
            tracing::warn!("Template {template_path} not found at {templates_dir}");
            return Err(BucketProvisionError::TemplateNotFound(
                "template path not found under templates dir".to_string(),
            ));
        }
        if !src.is_dir() {
            return Err(BucketProvisionError::InvalidTemplate(
                "template path is not a directory".to_string(),
            ));
        }
        let tmpdir = format!("/tmp/gbtemplate_{bot_slug}_{}", short_id());
        if let Err(e) = copy_dir_all(&src, Path::new(&tmpdir)) {
            tracing::warn!("Failed to copy template {template_path}: {e}");
            let _ = std::fs::remove_dir_all(&tmpdir);
            return Err(BucketProvisionError::TemplateUploadFailed(
                "failed to stage the requested template".to_string(),
            ));
        }
        let template_name = template_path
            .split('/')
            .next_back()
            .and_then(|s| s.strip_suffix(".gbai"))
            .unwrap_or("default");
        for ext in &["gbdialog", "gbot", "gbkb"] {
            let old = format!("{tmpdir}/{template_name}.{ext}");
            let new = format!("{tmpdir}/{bot_slug}.{ext}");
            if Path::new(&old).exists() {
                if let Err(e) = std::fs::rename(&old, &new) {
                    tracing::warn!("create_bot_bucket_resumable: template dir rename failed: {e}");
                    let _ = std::fs::remove_dir_all(&tmpdir);
                    return Err(BucketProvisionError::TemplateUploadFailed(
                        "failed to rename staged template directories".to_string(),
                    ));
                }
            }
        }
        let cp = SafeCommand::new(&oc)
            .and_then(|c| c.arg("cp"))
            .and_then(|c| c.arg("--recursive"))
            .and_then(|c| c.arg(&tmpdir))
            .and_then(|c| c.arg(format!("{org_bucket}/{bot_slug}.gbai/")))
            .map_err(|e| BucketProvisionError::TemplateUploadFailed(format!("oc cp guard: {e}")))?
            .execute()
            .map_err(|e| BucketProvisionError::TemplateUploadFailed(format!("oc cp failed: {e}")))?;
        let _ = std::fs::remove_dir_all(&tmpdir);
        if cp.status.success() {
            return Ok(());
        }
        let stderr = String::from_utf8_lossy(&cp.stderr).trim().to_string();
        return Err(BucketProvisionError::TemplateUploadFailed(stderr));
    }

    let start_bas_content = format!("TALK \"Olá! Sou o {bot_name}. Como posso ajudar?\"");
    let remote_path = format!("{org_bucket}/{bot_slug}.gbai/{bot_slug}.gbdialog/start.bas");
    let tmpfile = format!("/tmp/start_{bot_slug}_{}.bas", short_id());
    let mut f = std::fs::File::create(&tmpfile)
        .map_err(|e| BucketProvisionError::UploadFailed(format!("Failed to create temp file: {e}")))?;
    f.write_all(start_bas_content.as_bytes())
        .map_err(|e| BucketProvisionError::UploadFailed(format!("Failed to write temp file: {e}")))?;
    drop(f);

    let cp = SafeCommand::new(&oc)
        .and_then(|c| c.arg("cp"))
        .and_then(|c| c.arg(&tmpfile))
        .and_then(|c| c.arg(&remote_path))
        .map_err(|e| BucketProvisionError::UploadFailed(format!("oc cp guard: {e}")))?
        .execute()
        .map_err(|e| BucketProvisionError::UploadFailed(format!("oc cp failed: {e}")))?;
    let _ = std::fs::remove_file(&tmpfile);
    if !cp.status.success() {
        let stderr = String::from_utf8_lossy(&cp.stderr).trim().to_string();
        return Err(BucketProvisionError::UploadFailed(stderr));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::BucketProvisionError;

    #[test]
    fn missing_template_is_a_recovery_choice_not_a_generic_fallback() {
        let error = BucketProvisionError::TemplateNotFound("missing".to_string());
        assert_eq!(error.safe_code(), "template_unavailable");
        assert!(error.is_missing_template());
        assert!(!BucketProvisionError::BucketUnavailable("x".to_string()).is_missing_template());
    }

    #[test]
    fn safe_codes_never_include_internal_details() {
        let error = BucketProvisionError::UploadFailed("/secret/path failed".to_string());
        assert_eq!(error.safe_code(), "bot_files_upload_failed");
        assert!(!error.safe_code().contains("/secret"));
    }
}
