//! Drive/OC provisioning for one additional bot (#4232).
//!
//! All writes are scoped to the bot's own `{branch}.gbai/{bot}.gb*` prefixes.
//! Cleanup removes those exact prefixes and nothing else, so a sibling bot in
//! the same workspace is never overwritten or deleted.

use super::placement::{BotDriveLayout, ValidatedTemplate};
use crate::SaasConfig;
use botsecurity::command_guard::SafeCommand;
use std::path::Path;
use std::process::Output;
use uuid::Uuid;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StorageError {
    AlreadyExists,
    TemplateUnavailable,
    CommandFailed(&'static str),
}

pub trait BotStorage: Send + Sync {
    fn resolve_template(
        &self,
        template: Option<&str>,
    ) -> Result<ValidatedTemplate, StorageError>;
    fn prefix_exists(&self, layout: &BotDriveLayout) -> Result<bool, StorageError>;
    fn provision_bot(
        &self,
        layout: &BotDriveLayout,
        template: &ValidatedTemplate,
        bot_name: &str,
        attempt_id: Uuid,
    ) -> Result<(), StorageError>;
    fn cleanup_bot(&self, layout: &BotDriveLayout) -> Result<(), StorageError>;
}

#[derive(Clone)]
pub struct OcBotStorage {
    config: SaasConfig,
}

impl OcBotStorage {
    pub fn new(config: SaasConfig) -> Self {
        Self { config }
    }

    fn remote(&self, layout: &BotDriveLayout, key_prefix: &str) -> String {
        format!(
            "{}/{}/{}",
            self.config.mc_alias, layout.bucket, key_prefix
        )
    }

    fn run_oc(&self, args: &[String]) -> Result<Output, StorageError> {
        let oc = crate::integration::resolve_oc_binary(&self.config.mc_path);
        let mut cmd = SafeCommand::new(&oc).map_err(|_| StorageError::CommandFailed("oc_spawn"))?;
        for arg in args {
            cmd = cmd
                .arg(arg)
                .map_err(|_| StorageError::CommandFailed("oc_arg"))?;
        }
        cmd.execute()
            .map_err(|_| StorageError::CommandFailed("oc_execute"))
    }
}

fn stderr_is_not_found(stderr: &str) -> bool {
    let lower = stderr.to_lowercase();
    lower.contains("nosuchkey")
        || lower.contains("no such file")
        || lower.contains("not found")
        || lower.contains("does not exist")
}

impl BotStorage for OcBotStorage {
    fn resolve_template(
        &self,
        template: Option<&str>,
    ) -> Result<ValidatedTemplate, StorageError> {
        crate::bot_create::placement::validate_template_availability(
            &self.config.templates_dir,
            template,
        )
        .map_err(|_| StorageError::TemplateUnavailable)
    }

    fn prefix_exists(&self, layout: &BotDriveLayout) -> Result<bool, StorageError> {
        let target = self.remote(layout, &format!("{}{}", layout.workspace_prefix, layout.bot_slug));
        let target = format!("{target}.");
        let output = self.run_oc(&[
            "ls".to_string(),
            "--recursive".to_string(),
            target,
        ])?;
        if output.status.success() {
            return Ok(!String::from_utf8_lossy(&output.stdout).trim().is_empty());
        }
        let stderr = String::from_utf8_lossy(&output.stderr);
        if stderr_is_not_found(&stderr) {
            return Ok(false);
        }
        Err(StorageError::CommandFailed("oc_ls"))
    }

    fn provision_bot(
        &self,
        layout: &BotDriveLayout,
        template: &ValidatedTemplate,
        bot_name: &str,
        attempt_id: Uuid,
    ) -> Result<(), StorageError> {
        tracing::debug!(
            "bot_create: provisioning bot {bot_name} into {} under {}",
            layout.bucket,
            layout.bot_prefix
        );
        if self.prefix_exists(layout)? {
            return Err(StorageError::AlreadyExists);
        }
        if !template.source_path.is_dir() || !template.source_path.exists() {
            return Err(StorageError::TemplateUnavailable);
        }

        let bucket_root = format!("{}/{}", self.config.mc_alias, layout.bucket);
        let mb = self.run_oc(&[
            "mb".to_string(),
            bucket_root,
            "--ignore-existing".to_string(),
        ])?;
        if !mb.status.success() {
            return Err(StorageError::CommandFailed("oc_mb"));
        }

        let tmpdir = std::env::temp_dir().join(format!(
            "gbtemplate_{}_{}",
            layout.bot_slug,
            attempt_id.simple()
        ));
        if tmpdir.exists() {
            let _ = std::fs::remove_dir_all(&tmpdir);
        }
        crate::integration::copy_dir_all(&template.source_path, &tmpdir)
            .map_err(|_| StorageError::TemplateUnavailable)?;

        let template_name = template
            .id
            .split('/')
            .next_back()
            .and_then(|name| name.strip_suffix(".gbai"))
            .unwrap_or("default");
        for ext in ["gbdialog", "gbot", "gbkb", "gbdrive"] {
            let old = tmpdir.join(format!("{template_name}.{ext}"));
            let new = tmpdir.join(format!("{}.{ext}", layout.bot_slug));
            if old.exists() {
                std::fs::rename(&old, &new)
                    .map_err(|_| StorageError::CommandFailed("template_rename"))?;
            }
        }

        let target = self.remote(layout, &layout.workspace_prefix);
        let cp = self.run_oc(&[
            "cp".to_string(),
            "--recursive".to_string(),
            tmpdir.to_string_lossy().to_string(),
            target,
        ]);
        let cleanup_temp = |path: &Path| {
            if let Err(error) = std::fs::remove_dir_all(path) {
                tracing::warn!("bot_create: temp template cleanup failed: {error}");
            }
        };
        let cp = match cp {
            Ok(output) => output,
            Err(error) => {
                cleanup_temp(&tmpdir);
                return Err(error);
            }
        };
        cleanup_temp(&tmpdir);
        if !cp.status.success() {
            return Err(StorageError::CommandFailed("oc_cp_template"));
        }

        let marker_file = std::env::temp_dir().join(format!(
            "gbmarker_{}_{}.txt",
            layout.bot_slug,
            attempt_id.simple()
        ));
        std::fs::write(&marker_file, b"")
            .map_err(|_| StorageError::CommandFailed("marker_write"))?;
        for key in layout.marker_keys() {
            let destination = self.remote(layout, &key);
            let cp_marker = self.run_oc(&[
                "cp".to_string(),
                marker_file.to_string_lossy().to_string(),
                destination,
            ]);
            match cp_marker {
                Ok(output) if output.status.success() => {}
                Ok(_) => {
                    let _ = std::fs::remove_file(&marker_file);
                    return Err(StorageError::CommandFailed("oc_cp_marker"));
                }
                Err(error) => {
                    let _ = std::fs::remove_file(&marker_file);
                    return Err(error);
                }
            }
        }
        let _ = std::fs::remove_file(&marker_file);
        Ok(())
    }

    fn cleanup_bot(&self, layout: &BotDriveLayout) -> Result<(), StorageError> {
        for prefix in layout.owned_prefixes() {
            let target = self.remote(layout, &prefix);
            let output = match self.run_oc(&[
                "rm".to_string(),
                "--recursive".to_string(),
                "--force".to_string(),
                target,
            ]) {
                Ok(output) => output,
                Err(error) => return Err(error),
            };
            if !output.status.success()
                && !stderr_is_not_found(&String::from_utf8_lossy(&output.stderr))
            {
                return Err(StorageError::CommandFailed("oc_rm"));
            }
        }
        Ok(())
    }
}

/// Exact remote targets used for cleanup. Pure helper so tests can prove no
/// sibling bot key is ever targeted.
pub fn cleanup_targets(alias: &str, layout: &BotDriveLayout) -> Vec<String> {
    layout
        .owned_prefixes()
        .into_iter()
        .map(|prefix| format!("{alias}/{}/{}", layout.bucket, prefix))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cleanup_targets_cover_only_this_bot_prefixes() {
        let layout = BotDriveLayout::new("acme", "sales", "zephyr").unwrap();
        let targets = cleanup_targets("local", &layout);
        assert_eq!(targets.len(), 4);
        for target in &targets {
            assert!(target.starts_with("local/acme.gborg/sales.gbai/zephyr.gb"));
            assert!(!target.contains("sales.gbai/other"));
            assert!(!target.contains(".gborg/zephyr.gbai"));
        }
        assert!(targets.contains(&"local/acme.gborg/sales.gbai/zephyr.gbdialog/".to_string()));
    }

    #[test]
    fn marker_keys_are_strictly_inside_the_bot_prefix() {
        let layout = BotDriveLayout::new("acme", "sales", "zephyr").unwrap();
        for key in layout.marker_keys() {
            assert!(layout.owns_key(&key), "{key}");
        }
        assert_eq!(layout.marker_keys().len(), 4);
    }

    #[test]
    fn not_found_detection_is_case_insensitive() {
        assert!(stderr_is_not_found("The specified key does not exist."));
        assert!(stderr_is_not_found("NoSuchKey"));
        assert!(!stderr_is_not_found("access denied"));
    }
}
