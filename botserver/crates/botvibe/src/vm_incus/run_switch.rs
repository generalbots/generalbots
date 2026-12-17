//! `vm_incus::run_switch` — prepare/activate helpers for staged Vibe Run
//! revisions (#4510). Rollback and cleanup live in `run_rollback.rs`.

use super::run_revision_plan::{runtime_data_to_carry, stale_paths};
use super::*;
use std::collections::BTreeSet;

impl VmLifecycle {
    pub(crate) fn backup_previous_run_unit(
        &self,
        name: &str,
        previous: &ActiveRevision,
    ) -> Result<(), String> {
        if matches!(previous, ActiveRevision::Missing) {
            return Ok(());
        }
        self.incus_run(
            &[
                "exec".to_string(),
                name.to_string(),
                "--".to_string(),
                "cp".to_string(),
                "/etc/systemd/system/vibe-app.service".to_string(),
                "/opt/vibe/generated/vibe-app.service.previous".to_string(),
            ],
            15,
        )
        .map_err(|error| format!("backup previous service unit: {error}"))?;
        Ok(())
    }

    pub(crate) fn install_staged_run_unit(
        &self,
        name: &str,
        previous: &ActiveRevision,
    ) -> Result<(), String> {
        self.incus_run(
            &[
                "exec".to_string(),
                name.to_string(),
                "--".to_string(),
                "cp".to_string(),
                "/opt/vibe/generated/vibe-app.service.next".to_string(),
                "/etc/systemd/system/vibe-app.service".to_string(),
            ],
            15,
        )
        .map_err(|error| format!("install service unit: {error}"))?;
        if !matches!(previous, ActiveRevision::Missing) {
            log::debug!("Vibe Run {name}: installed staged service unit");
        }
        self.incus_run(
            &[
                "exec".to_string(),
                name.to_string(),
                "--".to_string(),
                "systemctl".to_string(),
                "daemon-reload".to_string(),
            ],
            30,
        )
        .map_err(|error| format!("reload service manager: {error}"))?;
        Ok(())
    }

    pub(crate) fn carry_runtime_data(
        &self,
        name: &str,
        previous: &ActiveRevision,
        prepared: &PreparedRunFiles,
    ) -> Result<(), String> {
        let Some(root) = previous.root_path() else {
            return Ok(());
        };
        let previous_manifest = match previous {
            ActiveRevision::Revision(id) => self.read_run_manifest(name, id),
            _ => BTreeSet::new(),
        };
        let find = self
            .incus_run(
                &[
                    "exec".to_string(),
                    name.to_string(),
                    "--".to_string(),
                    "find".to_string(),
                    root.clone(),
                    "-mindepth".to_string(),
                    "1".to_string(),
                    "-type".to_string(),
                    "f".to_string(),
                    "-print".to_string(),
                ],
                30,
            )
            .map_err(|error| format!("list runtime data in previous revision: {error}"))?;
        let prefix = format!("{root}/");
        let existing: Vec<String> = find
            .stdout
            .lines()
            .filter_map(|line| line.trim_end_matches('\r').strip_prefix(&prefix))
            .map(str::to_string)
            .collect();
        let stale = stale_paths(&previous_manifest, &prepared.manifest);
        let carry = runtime_data_to_carry(&previous_manifest, &prepared.manifest, &existing);
        if !stale.is_empty() {
            log::info!(
                "Vibe Run {name} revision {}: dropping {} removed managed path(s)",
                prepared.revision,
                stale.len()
            );
        }
        let carry_count = carry.len();
        for rel in carry {
            if let Some((parent, _)) = rel.rsplit_once('/') {
                let parent_path = format!("/opt/vibe/revisions/{}/{}", prepared.revision, parent);
                self.incus_run(
                    &[
                        "exec".to_string(),
                        name.to_string(),
                        "--".to_string(),
                        "mkdir".to_string(),
                        "-p".to_string(),
                        parent_path,
                    ],
                    15,
                )
                .map_err(|error| format!("prepare runtime data path '{rel}': {error}"))?;
            }
            let source = format!("{root}/{rel}");
            let destination = format!("/opt/vibe/revisions/{}/{rel}", prepared.revision);
            self.incus_run(
                &[
                    "exec".to_string(),
                    name.to_string(),
                    "--".to_string(),
                    "cp".to_string(),
                    "-a".to_string(),
                    source,
                    destination,
                ],
                30,
            )
            .map_err(|error| format!("preserve runtime data '{rel}': {error}"))?;
        }
        log::info!(
            "Vibe Run {name} revision {}: carried {carry_count} runtime data file(s)",
            prepared.revision
        );
        Ok(())
    }

    pub(crate) fn activate_run_revision(
        &self,
        name: &str,
        previous: &ActiveRevision,
        new_revision: &str,
    ) -> Result<(), String> {
        if matches!(previous, ActiveRevision::Legacy) {
            let legacy = format!("/opt/vibe/revisions/legacy-{new_revision}");
            self.incus_run(
                &[
                    "exec".to_string(),
                    name.to_string(),
                    "--".to_string(),
                    "mv".to_string(),
                    "/opt/vibe/app".to_string(),
                    legacy,
                ],
                30,
            )
            .map_err(|error| format!("preserve previous app directory: {error}"))?;
        }
        let target = format!("/opt/vibe/revisions/{new_revision}");
        let temp_link = "/opt/vibe/.app-next";
        self.incus_run(
            &[
                "exec".to_string(),
                name.to_string(),
                "--".to_string(),
                "ln".to_string(),
                "-sfn".to_string(),
                target,
                temp_link.to_string(),
            ],
            15,
        )
        .map_err(|error| format!("create active revision link: {error}"))?;
        self.incus_run(
            &[
                "exec".to_string(),
                name.to_string(),
                "--".to_string(),
                "mv".to_string(),
                "-T".to_string(),
                "-f".to_string(),
                temp_link.to_string(),
                "/opt/vibe/app".to_string(),
            ],
            15,
        )
        .map_err(|error| format!("switch active revision: {error}"))?;
        Ok(())
    }
}
