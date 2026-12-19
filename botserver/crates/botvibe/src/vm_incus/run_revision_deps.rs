//! `vm_incus::run_revision_deps` — staged dependency install for Vibe Run
//! (#4510). Uses the manifest planner from `run_deps` (#4511) but installs
//! into `/opt/vibe/deps/<key>` caches and links `node_modules` into the staged
//! revision before the service switch, so a failed install leaves the previous
//! healthy revision untouched.

use super::run_deps::{
    plan_dependencies, safe_module_name, DependencyFile, DependencyPlan, PackageManager,
};
use super::run_revision_plan::{
    node_dependency, node_dependency_at, python_dependency, python_dependency_at,
};
use super::*;
use std::path::Path;

impl VmLifecycle {
    fn ensure_staged_run_runtime(&self, name: &str, is_python: bool) -> Result<(), String> {
        if is_python {
            if self
                .incus_run(
                    &[
                        "exec".to_string(),
                        name.to_string(),
                        "--".to_string(),
                        "python3".to_string(),
                        "--version".to_string(),
                    ],
                    30,
                )
                .is_ok()
            {
                return Ok(());
            }
            for command in [
                vec!["apt-get", "update"],
                vec!["apt-get", "install", "-y", "python3", "python3-pip"],
            ] {
                let mut args = vec!["exec".to_string(), name.to_string()];
                args.push("--env".to_string());
                args.push("DEBIAN_FRONTEND=noninteractive".to_string());
                args.push("--".to_string());
                args.extend(command.into_iter().map(str::to_string));
                self.incus_run(&args, 300)
                    .map_err(|error| format!("install Python runtime (pip): {error}"))?;
            }
            return Ok(());
        }
        let node_ok = self
            .incus_run(
                &[
                    "exec".to_string(),
                    name.to_string(),
                    "--".to_string(),
                    "node".to_string(),
                    "--version".to_string(),
                ],
                30,
            )
            .is_ok();
        let npm_ok = node_ok
            && self
                .incus_run(
                    &[
                        "exec".to_string(),
                        name.to_string(),
                        "--".to_string(),
                        "npm".to_string(),
                        "--version".to_string(),
                    ],
                    30,
                )
                .is_ok();
        if npm_ok {
            return Ok(());
        }
        for command in [
            vec!["apt-get", "update"],
            vec!["apt-get", "install", "-y", "nodejs", "npm"],
        ] {
            let mut args = vec!["exec".to_string(), name.to_string()];
            args.push("--env".to_string());
            args.push("DEBIAN_FRONTEND=noninteractive".to_string());
            args.push("--".to_string());
            args.extend(command.into_iter().map(str::to_string));
            self.incus_run(&args, 300)
                .map_err(|error| format!("install Node runtime (npm): {error}"))?;
        }
        Ok(())
    }

    fn push_dependency_manifest(
        &self,
        name: &str,
        cache: &str,
        manifest: &str,
        prepared: &PreparedRunFiles,
    ) -> Result<(), String> {
        let entry = prepared
            .entry(manifest)
            .ok_or_else(|| format!("run file '{manifest}' is missing from snapshot"))?;
        let destination = format!("{name}{cache}/{manifest}");
        self.incus_run(
            &[
                "file".to_string(),
                "push".to_string(),
                incus_source_path(&entry.source)?,
                destination,
                "--create-dirs".to_string(),
            ],
            60,
        )
        .map_err(|error| format!("push {manifest} to dependency cache: {error}"))?;
        Ok(())
    }

    fn cache_ready(&self, name: &str, cache: &str) -> bool {
        let ready = format!("{cache}/.vibe-deps-ready");
        self.incus_run(
            &[
                "exec".to_string(),
                name.to_string(),
                "--".to_string(),
                "cat".to_string(),
                ready,
            ],
            15,
        )
        .is_ok()
    }

    fn reset_cache_dir(&self, name: &str, cache: &str) -> Result<(), String> {
        let _ = self.incus_run(
            &[
                "exec".to_string(),
                name.to_string(),
                "--".to_string(),
                "rm".to_string(),
                "-rf".to_string(),
                cache.to_string(),
            ],
            30,
        );
        self.incus_run(
            &[
                "exec".to_string(),
                name.to_string(),
                "--".to_string(),
                "mkdir".to_string(),
                "-p".to_string(),
                cache.to_string(),
            ],
            15,
        )
        .map(|_| ())
        .map_err(|error| format!("prepare dependency cache: {error}"))
    }

    fn finish_cache_marker(
        &self,
        name: &str,
        cache: &str,
        local_name: &str,
        temp: &Path,
    ) -> Result<(), String> {
        let ready = format!("{cache}/.vibe-deps-ready");
        self.write_run_file_text(name, temp, local_name, &ready, "ready")
            .map_err(|error| format!("record dependency cache: {error}"))
    }

    fn missing_node_modules(
        &self,
        name: &str,
        cache: &str,
        plan: &DependencyPlan,
    ) -> Vec<String> {
        let mut missing = Vec::new();
        for module in &plan.modules {
            if !safe_module_name(module) {
                missing.push(module.clone());
                continue;
            }
            let path = format!("{cache}/node_modules/{module}");
            let probe = self.incus_run(
                &[
                    "exec".to_string(),
                    name.to_string(),
                    "--".to_string(),
                    "test".to_string(),
                    "-d".to_string(),
                    path,
                ],
                15,
            );
            if probe.is_err() {
                missing.push(module.clone());
            }
        }
        missing
    }

    fn node_cache_healthy(&self, name: &str, cache: &str, plan: &DependencyPlan) -> bool {
        self.missing_node_modules(name, cache, plan).is_empty()
    }

    fn python_cache_healthy(&self, name: &str, cache: &str) -> bool {
        self.incus_run(
            &[
                "exec".to_string(),
                name.to_string(),
                "--".to_string(),
                "test".to_string(),
                "-d".to_string(),
                format!("{cache}/site-packages"),
            ],
            15,
        )
        .is_ok()
    }

    pub(crate) fn install_staged_run_dependencies(
        &self,
        name: &str,
        entry: &WebEntry,
        prepared: &PreparedRunFiles,
        temp: &Path,
    ) -> Result<RunDependencies, String> {
        let is_python = entry.is_python;
        self.ensure_staged_run_runtime(name, is_python)?;
        let entry_name = entry.entry.as_str();
        let dependency_files: Vec<DependencyFile> = prepared
            .sources
            .iter()
            .map(|source| DependencyFile {
                path: source.path.clone(),
                content: source.bytes.clone(),
            })
            .collect();
        let plan = plan_dependencies(&dependency_files, is_python, Some(entry_name))?;
        let Some(plan) = plan else {
            log::info!(
                "Vibe: {name} has no declared dependencies — skipping dependency install"
            );
            return Ok(RunDependencies::default());
        };
        let mut result = RunDependencies::default();
        let mut created_dirs: Vec<String> = Vec::new();
        let outcome = (|| -> Result<(), String> {
            match plan.manager {
                PackageManager::Npm => {
                    let key = if plan.manifest == "package.json" {
                        node_dependency(&prepared.sources)
                    } else {
                        node_dependency_at(&prepared.sources, &plan.manifest)
                    }
                    .ok_or_else(|| "package.json is missing from snapshot".to_string())?;
                    let cache = format!("/opt/vibe/deps/node-{}", key.key);
                    if self.cache_ready(name, &cache)
                        && self.node_cache_healthy(name, &cache, &plan)
                    {
                        log::info!(
                            "Vibe: {name} dependencies unchanged and healthy — skipping npm install"
                        );
                    } else {
                        self.reset_cache_dir(name, &cache)?;
                        created_dirs.push(cache.clone());
                        self.push_dependency_manifest(name, &cache, &plan.manifest, prepared)?;
                        let lock_path = match plan.manifest.rsplit_once('/') {
                            Some((dir, _)) => format!("{dir}/package-lock.json"),
                            None => "package-lock.json".to_string(),
                        };
                        if prepared.entry(&lock_path).is_some() {
                            self.push_dependency_manifest(name, &cache, &lock_path, prepared)?;
                        }
                        let npm_args = vec![
                            "exec".to_string(),
                            name.to_string(),
                            "--env".to_string(),
                            "DEBIAN_FRONTEND=noninteractive".to_string(),
                            "--".to_string(),
                            "npm".to_string(),
                            "install".to_string(),
                            "--prefix".to_string(),
                            cache.clone(),
                            "--no-audit".to_string(),
                            "--no-fund".to_string(),
                        ];
                        if let Err(error) = self.incus_run(&npm_args, 300) {
                            return Err(format!(
                                "install Node dependencies: npm dependency install failed: {error}"
                            ));
                        }
                        let missing = self.missing_node_modules(name, &cache, &plan);
                        if !missing.is_empty() {
                            return Err(format!(
                                "npm install completed without required modules: {}",
                                missing.join(", ")
                            ));
                        }
                        let lock_tag = if key.has_lockfile { "lock" } else { "nolock" };
                        let marker = format!("deps-ready-node-{}-{}", key.key, lock_tag);
                        self.finish_cache_marker(name, &cache, &marker, temp)?;
                    }
                    result.referenced_dirs.push(cache.clone());
                    let link_dir = if plan.app_dir.is_empty() {
                        format!("/opt/vibe/revisions/{}", prepared.revision)
                    } else {
                        format!("/opt/vibe/revisions/{}/{}", prepared.revision, plan.app_dir)
                    };
                    self.incus_run(
                        &[
                            "exec".to_string(),
                            name.to_string(),
                            "--".to_string(),
                            "mkdir".to_string(),
                            "-p".to_string(),
                            link_dir.clone(),
                        ],
                        15,
                    )
                    .map_err(|error| format!("prepare Node runtime directory: {error}"))?;
                    let link = format!("{link_dir}/node_modules");
                    let target = format!("{cache}/node_modules");
                    self.incus_run(
                        &[
                            "exec".to_string(),
                            name.to_string(),
                            "--".to_string(),
                            "ln".to_string(),
                            "-sfn".to_string(),
                            target,
                            link,
                        ],
                        15,
                    )
                    .map_err(|error| format!("link Node dependencies: {error}"))?;
                }
                PackageManager::Pip => {
                    let key = if plan.manifest == "requirements.txt" {
                        python_dependency(&prepared.sources)
                    } else {
                        python_dependency_at(&prepared.sources, &plan.manifest)
                    }
                    .ok_or_else(|| "requirements.txt is missing from snapshot".to_string())?;
                    let cache = format!("/opt/vibe/deps/py-{}", key.key);
                    if !self.cache_ready(name, &cache)
                        || !self.python_cache_healthy(name, &cache)
                    {
                        self.reset_cache_dir(name, &cache)?;
                        created_dirs.push(cache.clone());
                        let manifest_entry = prepared
                            .entry(&key.path)
                            .ok_or_else(|| {
                                format!("run file '{}' is missing from snapshot", key.path)
                            })?;
                        let destination = format!("{name}{cache}/requirements.txt");
                        self.incus_run(
                            &[
                                "file".to_string(),
                                "push".to_string(),
                                incus_source_path(&manifest_entry.source)?,
                                destination,
                                "--create-dirs".to_string(),
                            ],
                            60,
                        )
                        .map_err(|error| format!("push Python requirements: {error}"))?;
                        let pip_args = vec![
                            "exec".to_string(),
                            name.to_string(),
                            "--".to_string(),
                            "python3".to_string(),
                            "-m".to_string(),
                            "pip".to_string(),
                            "install".to_string(),
                            "--target".to_string(),
                            format!("{cache}/site-packages"),
                            "-r".to_string(),
                            format!("{cache}/requirements.txt"),
                            "--break-system-packages".to_string(),
                        ];
                        if let Err(error) = self.incus_run(&pip_args, 300) {
                            return Err(format!(
                                "install Python dependencies: pip dependency install failed: {error}"
                            ));
                        }
                        if !self.python_cache_healthy(name, &cache) {
                            return Err(
                                "pip install completed without the dependency target directory"
                                    .to_string(),
                            );
                        }
                        let marker = format!("deps-ready-py-{}", key.key);
                        self.finish_cache_marker(name, &cache, &marker, temp)?;
                    }
                    result.referenced_dirs.push(cache.clone());
                    result.python_path = Some(format!("{cache}/site-packages"));
                }
            }
            Ok(())
        })();
        match outcome {
            Ok(()) => {
                result.created_dirs = created_dirs;
                Ok(result)
            }
            Err(error) => {
                for dir in &created_dirs {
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
                Err(error)
            }
        }
    }
}
