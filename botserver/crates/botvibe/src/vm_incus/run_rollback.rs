//! `vm_incus::run_rollback` — rollback, failed-attempt cleanup and post-switch
//! pruning for staged Vibe Run revisions (#4510).

use super::*;
use std::path::Path;

impl VmLifecycle {
    /// Restore the previous revision and service after a failed activation.
    /// Returns the revision confirmed active, if any.
    pub(crate) fn rollback_run_revision(
        &self,
        name: &str,
        previous: &ActiveRevision,
        new_revision: &str,
        stop_started_service: bool,
    ) -> Option<String> {
        if stop_started_service {
            if let Err(error) = self.incus_run(
                &[
                    "exec".to_string(),
                    name.to_string(),
                    "--".to_string(),
                    "systemctl".to_string(),
                    "stop".to_string(),
                    "vibe-app.service".to_string(),
                ],
                60,
            ) {
                log::warn!("Vibe Run {name}: stop failed new service: {error}");
            }
        }
        let unit_restored = match previous {
            ActiveRevision::Missing => self
                .incus_run(
                    &[
                        "exec".to_string(),
                        name.to_string(),
                        "--".to_string(),
                        "rm".to_string(),
                        "-f".to_string(),
                        "/etc/systemd/system/vibe-app.service".to_string(),
                    ],
                    15,
                )
                .is_ok(),
            _ => match self.incus_run(
                &[
                    "exec".to_string(),
                    name.to_string(),
                    "--".to_string(),
                    "cp".to_string(),
                    "/opt/vibe/generated/vibe-app.service.previous".to_string(),
                    "/etc/systemd/system/vibe-app.service".to_string(),
                ],
                15,
            ) {
                Ok(_) => true,
                Err(error) => {
                    log::warn!("Vibe Run {name}: restore previous service unit: {error}");
                    false
                }
            },
        };
        let path_restored = match previous {
            ActiveRevision::Missing => {
                let _ = self.incus_run(
                    &[
                        "exec".to_string(),
                        name.to_string(),
                        "--".to_string(),
                        "rm".to_string(),
                        "-f".to_string(),
                        "/opt/vibe/app".to_string(),
                    ],
                    15,
                );
                true
            }
            ActiveRevision::Revision(id) => {
                let target = format!("/opt/vibe/revisions/{id}");
                let temp_link = "/opt/vibe/.app-restore";
                let moved = self
                    .incus_run(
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
                    .and_then(|_| {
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
                    });
                match moved {
                    Ok(_) => true,
                    Err(error) => {
                        log::warn!("Vibe Run {name}: restore previous app link: {error}");
                        false
                    }
                }
            }
            ActiveRevision::Legacy => {
                let legacy = format!("/opt/vibe/revisions/legacy-{new_revision}");
                let _ = self.incus_run(
                    &[
                        "exec".to_string(),
                        name.to_string(),
                        "--".to_string(),
                        "rm".to_string(),
                        "-f".to_string(),
                        "/opt/vibe/app".to_string(),
                    ],
                    15,
                );
                let moved = self.incus_run(
                    &[
                        "exec".to_string(),
                        name.to_string(),
                        "--".to_string(),
                        "mv".to_string(),
                        legacy,
                        "/opt/vibe/app".to_string(),
                    ],
                    30,
                );
                match moved {
                    Ok(_) => true,
                    Err(_) => self
                        .run_path_kind(name, "/opt/vibe/app")
                        .map(|kind| kind == "directory")
                        .unwrap_or(false),
                }
            }
        };
        if !unit_restored || !path_restored {
            log::warn!(
                "Vibe Run {name}: rollback incomplete (unit={unit_restored}, path={path_restored})"
            );
            return None;
        }
        let _ = self.incus_run(
            &[
                "exec".to_string(),
                name.to_string(),
                "--".to_string(),
                "systemctl".to_string(),
                "daemon-reload".to_string(),
            ],
            30,
        );
        if matches!(previous, ActiveRevision::Missing) {
            return None;
        }
        let started = self
            .incus_run(
                &[
                    "exec".to_string(),
                    name.to_string(),
                    "--".to_string(),
                    "systemctl".to_string(),
                    "start".to_string(),
                    "vibe-app.service".to_string(),
                ],
                60,
            )
            .is_ok();
        let active = started
            && self
                .incus_run(
                    &[
                        "exec".to_string(),
                        name.to_string(),
                        "--".to_string(),
                        "systemctl".to_string(),
                        "is-active".to_string(),
                        "vibe-app.service".to_string(),
                    ],
                    30,
                )
                .is_ok();
        if active {
            previous.serving_id()
        } else {
            log::warn!("Vibe Run {name}: previous service did not confirm active after rollback");
            None
        }
    }

    pub(crate) fn cleanup_run_attempt(
        &self,
        name: &str,
        new_revision: &str,
        deps: &RunDependencies,
        proxy_created: bool,
        host_port: u16,
    ) {
        if new_revision.is_empty() || new_revision.contains('/') || new_revision == "." || new_revision == ".." {
            return;
        }
        let revision_dir = format!("/opt/vibe/revisions/{new_revision}");
        let _ = self.incus_run(
            &[
                "exec".to_string(),
                name.to_string(),
                "--".to_string(),
                "rm".to_string(),
                "-rf".to_string(),
                revision_dir,
            ],
            30,
        );
        for path in [
            format!("/opt/vibe/generated/manifests/{new_revision}.txt"),
            "/opt/vibe/generated/vibe-app.service.next".to_string(),
            "/opt/vibe/.app-next".to_string(),
        ] {
            let _ = self.incus_run(
                &[
                    "exec".to_string(),
                    name.to_string(),
                    "--".to_string(),
                    "rm".to_string(),
                    "-f".to_string(),
                    path,
                ],
                15,
            );
        }
        for dir in &deps.created_dirs {
            let _ = self.incus_run(
                &[
                    "exec".to_string(),
                    name.to_string(),
                    "--".to_string(),
                    "rm".to_string(),
                    "-rf".to_string(),
                    dir.clone(),
                ],
                30,
            );
        }
        if proxy_created {
            self.remove_run_proxy_device_if_matches(name, host_port);
        }
    }

    fn prune_dependency_caches(&self, name: &str, keep_dirs: &[String]) {
        let listing = match self.incus_run(
            &[
                "exec".to_string(),
                name.to_string(),
                "--".to_string(),
                "ls".to_string(),
                "-1".to_string(),
                "/opt/vibe/deps".to_string(),
            ],
            15,
        ) {
            Ok(output) => output.stdout,
            Err(error) => {
                log::warn!("Vibe Run {name}: list dependency caches failed: {error}");
                return;
            }
        };
        for entry in listing.lines().map(str::trim).filter(|line| !line.is_empty()) {
            if entry.contains('/') || entry == "." || entry == ".." {
                continue;
            }
            let path = format!("/opt/vibe/deps/{entry}");
            if keep_dirs.iter().any(|keep| keep == &path) {
                continue;
            }
            let _ = self.incus_run(
                &[
                    "exec".to_string(),
                    name.to_string(),
                    "--".to_string(),
                    "rm".to_string(),
                    "-rf".to_string(),
                    path,
                ],
                30,
            );
        }
    }

    pub(crate) fn commit_run_revision(
        &self,
        name: &str,
        new_revision: &str,
        deps: &RunDependencies,
        temp: &Path,
    ) {
        let active = ActiveRevision::Revision(new_revision.to_string());
        self.prune_orphan_revisions(name, &active);
        self.prune_dependency_caches(name, &deps.referenced_dirs);
        for path in [
            "/opt/vibe/generated/vibe-app.service.previous",
            "/opt/vibe/generated/vibe-app.service.next",
        ] {
            let _ = self.incus_run(
                &[
                    "exec".to_string(),
                    name.to_string(),
                    "--".to_string(),
                    "rm".to_string(),
                    "-f".to_string(),
                    path.to_string(),
                ],
                15,
            );
        }
        if let Err(error) = self.write_run_file_text(
            name,
            temp,
            "active-revision",
            "/opt/vibe/generated/active-revision.next",
            new_revision,
        ) {
            log::warn!("Vibe Run {name}: write active revision marker failed: {error}");
            return;
        }
        if let Err(error) = self.incus_run(
            &[
                "exec".to_string(),
                name.to_string(),
                "--".to_string(),
                "mv".to_string(),
                "-f".to_string(),
                "/opt/vibe/generated/active-revision.next".to_string(),
                "/opt/vibe/generated/active-revision".to_string(),
            ],
            15,
        ) {
            log::warn!("Vibe Run {name}: activate revision marker failed: {error}");
        }
    }
}
