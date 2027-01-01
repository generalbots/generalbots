//! `vm_incus::run_health` — split from `run_deploy` per #1492 (AGENTS.md
//! 450-line rule). Runtime bootstrap and health-probe helpers used by the
//! Linux `run_dev_app` flow.

use super::run_deps::{
    plan_dependencies, run_dependency_phase, CommandResult, DependencyAction, DependencyFile,
    DependencyPlan, DependencyProvider, PackageManager,
};
use super::*;

struct IncusDependencyProvider<'a> {
    lifecycle: &'a VmLifecycle,
}

impl DependencyProvider for IncusDependencyProvider<'_> {
    fn run(
        &mut self,
        vm: &str,
        argv: &[String],
        env: &[String],
        timeout_secs: u64,
    ) -> Result<CommandResult, String> {
        self.lifecycle
            .incus_exec_outcome(vm, argv, env, timeout_secs)
    }
}

fn dependency_manifest_hash(files: &[serde_json::Value], plan: &DependencyPlan) -> String {
    let manifests = if plan.app_dir.is_empty() {
        vec!["package.json".to_string(), "package-lock.json".to_string()]
    } else {
        vec![
            format!("{}/package.json", plan.app_dir),
            format!("{}/package-lock.json", plan.app_dir),
        ]
    };
    let mut input = Vec::new();
    for manifest in &manifests {
        if let Some(file) = files
            .iter()
            .find(|file| file.get("path").and_then(|v| v.as_str()) == Some(manifest.as_str()))
        {
            if let Some(content) = file.get("content").and_then(|v| v.as_array()) {
                for byte in content {
                    input.push(byte.as_u64().unwrap_or(0) as u8);
                }
            }
        }
        input.push(b'\n');
    }
    format!("{:x}", Sha256::digest(&input))
}

fn dependency_files(files: &[serde_json::Value]) -> Vec<DependencyFile> {
    files
        .iter()
        .filter_map(|file| {
            let path = file.get("path").and_then(|v| v.as_str())?.to_string();
            let content = file
                .get("content")
                .and_then(|v| v.as_array())
                .map(|bytes| {
                    bytes
                        .iter()
                        .filter_map(|value| {
                            value
                                .as_u64()
                                .filter(|number| *number <= u8::MAX as u64)
                                .map(|number| number as u8)
                        })
                        .collect()
                })
                .unwrap_or_default();
            Some(DependencyFile { path, content })
        })
        .collect()
}

impl VmLifecycle {
    fn incus_exec_outcome(
        &self,
        vm: &str,
        argv: &[String],
        env: &[String],
        timeout_secs: u64,
    ) -> Result<CommandResult, String> {
        let mut args = vec!["exec".to_string(), vm.to_string()];
        for pair in env {
            args.push("--env".to_string());
            args.push(pair.clone());
        }
        args.push("--".to_string());
        args.extend(argv.iter().cloned());
        #[cfg(target_os = "windows")]
        let outcome = {
            let mut command = vec!["incus".to_string()];
            command.extend(args);
            run(
                "wsl",
                &wsl_exec_args(&command),
                &super::windows::driver_cwd(),
                timeout_secs,
            )
        };
        #[cfg(not(target_os = "windows"))]
        let outcome = run(
            "incus",
            &args,
            &super::windows::driver_cwd(),
            timeout_secs,
        );
        match outcome {
            Ok(output) => Ok(CommandResult {
                exit_code: output.exit_code,
                stdout: output.stdout,
                stderr: output.stderr,
            }),
            Err(error) => Err(error.to_string()),
        }
    }

    /// Install the project runtime and dependencies inside the dev container.
    ///
    /// Resolves the package manager and manifest for the actual project entry,
    /// validates cached installed state before reusing a stamp, and fails the
    /// `provision` phase when a required install fails (#4511).
    pub(crate) fn install_run_dependencies(
        &self,
        name: &str,
        files: &[serde_json::Value],
        entry: &WebEntry,
    ) -> Result<(), String> {
        if entry.is_rust {
            return self.install_rust_runtime_and_build(name, entry);
        }
        let is_python = entry.is_python;
        let parsed_files = dependency_files(files);
        let plan = match plan_dependencies(&parsed_files, is_python, Some(entry.entry.as_str())) {
            Ok(plan) => plan,
            Err(error) => {
                let diagnostic = botsecurity_core::error_sanitizer::ErrorSanitizer::production()
                    .sanitize_message(&error);
                log::warn!(
                    "Vibe {name}: dependency provisioning failed in phase provision [manager=npm]: {diagnostic}"
                );
                return Err(diagnostic);
            }
        };
        let npm_hash = plan
            .as_ref()
            .filter(|plan| plan.manager == PackageManager::Npm)
            .map(|plan| dependency_manifest_hash(files, plan));
        let mut provider = IncusDependencyProvider { lifecycle: self };
        let report = match run_dependency_phase(
            &mut provider,
            name,
            is_python,
            plan.as_ref(),
            npm_hash.as_deref(),
        ) {
            Ok(report) => report,
            Err(failure) => {
                let summary = botsecurity_core::error_sanitizer::ErrorSanitizer::production()
                    .sanitize_message(&failure.summary());
                log::warn!(
                    "Vibe {name}: dependency provisioning failed in phase {} [manager={} outcome={}]: {summary}",
                    failure.phase,
                    failure.manager.as_str(),
                    failure.exit_outcome
                );
                return Err(summary);
            }
        };
        for warning in &report.warnings {
            let safe = botsecurity_core::error_sanitizer::ErrorSanitizer::production()
                .sanitize_message(warning);
            log::warn!("Vibe {name}: {safe}");
        }
        match report.action {
            DependencyAction::NoDependencies => {
                log::info!(
                    "Vibe: {name} has no declared dependencies — skipping dependency install"
                );
            }
            DependencyAction::ReusedCache => {
                log::info!(
                    "Vibe: {name} dependencies unchanged and healthy — skipping npm install"
                );
            }
            DependencyAction::Installed => {
                if let Some(manager) = report.manager {
                    log::info!("Vibe: {name} {} dependencies installed", manager.as_str());
                }
            }
        }
        Ok(())
    }

    fn install_rust_runtime_and_build(
        &self,
        name: &str,
        entry: &WebEntry,
    ) -> Result<(), String> {
        let cargo_probe = self.incus_run(
            &[
                "exec".to_string(),
                name.to_string(),
                "--".to_string(),
                "cargo".to_string(),
                "--version".to_string(),
            ],
            30,
        );
        if cargo_probe.is_err() {
            for command in [
                vec!["apt-get", "update"],
                vec![
                    "apt-get",
                    "install",
                    "-y",
                    "cargo",
                    "rustc",
                    "build-essential",
                ],
            ] {
                let mut args = vec!["exec".to_string(), name.to_string()];
                args.push("--env".to_string());
                args.push("DEBIAN_FRONTEND=noninteractive".to_string());
                args.push("--".to_string());
                args.extend(command.into_iter().map(str::to_string));
                self.incus_run(&args, 600)
                    .map_err(|error| format!("install Rust runtime: {error}"))?;
            }
            self.incus_run(
                &[
                    "exec".to_string(),
                    name.to_string(),
                    "--".to_string(),
                    "cargo".to_string(),
                    "--version".to_string(),
                ],
                30,
            )
            .map_err(|error| format!("Rust runtime unavailable after installation: {error}"))?;
        }
        let manifest = entry.manifest.as_deref().unwrap_or("Cargo.toml");
        if !is_safe_entry(manifest) {
            return Err(format!("unsafe Cargo manifest path {manifest:?}"));
        }
        let args = vec![
            "exec".to_string(),
            name.to_string(),
            "--env".to_string(),
            "CARGO_TERM_COLOR=never".to_string(),
            "--".to_string(),
            "cargo".to_string(),
            "build".to_string(),
            "--release".to_string(),
            "--manifest-path".to_string(),
            format!("/opt/vibe/app/{manifest}"),
            "--target-dir".to_string(),
            "/opt/vibe/app/target".to_string(),
        ];
        self.incus_run(&args, 900)
            .map_err(|error| format!("build Rust application: {error}"))?;
        Ok(())
    }

    /// Push the health-check probe into the container and return the
    /// in-container path it was written to.
    #[cfg(target_os = "windows")]
    pub(crate) fn push_run_health_probe(
        &self,
        _name: &str,
        _temp: &std::path::Path,
        _entry: &WebEntry,
    ) -> Result<String, String> {
        Err("dev app health probes are not supported on Windows".to_string())
    }

    #[cfg(not(target_os = "windows"))]
    pub(crate) fn push_run_health_probe(
        &self,
        name: &str,
        temp: &std::path::Path,
        entry: &WebEntry,
    ) -> Result<String, String> {
        let (probe_file, probe_src) = if entry.is_rust {
            ("healthcheck.sh", HEALTH_PROBE_SH)
        } else if entry.is_python {
            ("healthcheck.py", HEALTH_PROBE_PYTHON)
        } else {
            ("healthcheck.js", HEALTH_PROBE_JS)
        };
        let probe_path = temp.join(format!("vibe-{probe_file}"));
        std::fs::write(&probe_path, probe_src).map_err(|e| format!("write health probe: {e}"))?;
        self.incus_run(
            &[
                "file".to_string(),
                "push".to_string(),
                probe_path.to_string_lossy().into_owned(),
                format!("{name}/opt/vibe/{probe_file}"),
                "--create-dirs".to_string(),
            ],
            60,
        )
        .map_err(|e| format!("push health probe: {e}"))?;
        Ok(format!("/opt/vibe/{probe_file}"))
    }

    /// Run the bounded HTTP or port availability probe in the container.
    pub(crate) fn run_health_probe(
        &self,
        name: &str,
        interpreter: &str,
        probe: &str,
        mode: &str,
    ) -> Result<(), String> {
        self.incus_run(
            &[
                "exec".to_string(),
                name.to_string(),
                "--".to_string(),
                interpreter.to_string(),
                probe.to_string(),
                mode.to_string(),
            ],
            60,
        )
        .map(|_| ())
        .map_err(|error| format!("VM app readiness probe: {error}"))
    }

    /// Read a small, sanitized slice of the managed service journal after a
    /// failed readiness check. The probe's exit status alone cannot explain
    /// whether a Node entry crashed or simply never bound its port.
    #[cfg(not(target_os = "windows"))]
    pub(crate) fn run_service_failure_diagnostic(&self, name: &str) -> Option<String> {
        let output = self
            .incus_run(
                &[
                    "exec".to_string(),
                    name.to_string(),
                    "--".to_string(),
                    "journalctl".to_string(),
                    "-u".to_string(),
                    "vibe-app.service".to_string(),
                    "-n".to_string(),
                    "12".to_string(),
                    "--no-pager".to_string(),
                    "-o".to_string(),
                    "cat".to_string(),
                ],
                15,
            )
            .ok()?;
        let safe = botsecurity_core::error_sanitizer::ErrorSanitizer::production()
            .sanitize_message(&output.stdout);
        let detail: String = safe.chars().take(1200).collect();
        (!detail.trim().is_empty()).then_some(detail)
    }

    #[cfg(target_os = "windows")]
    pub(crate) fn run_service_failure_diagnostic(&self, _name: &str) -> Option<String> {
        None
    }

    /// Confirm the project preview proxy actually answers HTTP on the host
    /// port after the device is attached (#4466). A successful `incus config
    /// device add` alone proves nothing about the service behind it.
    pub(crate) fn probe_host_preview(host_port: u16) -> Result<(), String> {
        use std::io::{Read, Write};
        use std::net::{SocketAddr, TcpStream};
        use std::time::Duration;

        let address = SocketAddr::from(([127, 0, 0, 1], host_port));
        let mut last = "no response".to_string();
        for attempt in 0..10 {
            match TcpStream::connect_timeout(&address, Duration::from_secs(1)) {
                Ok(mut stream) => {
                    let _ = stream.set_read_timeout(Some(Duration::from_secs(1)));
                    let _ = stream.set_write_timeout(Some(Duration::from_secs(1)));
                    let request =
                        "GET / HTTP/1.0\r\nHost: 127.0.0.1\r\nConnection: close\r\n\r\n";
                    if let Err(error) = stream.write_all(request.as_bytes()) {
                        last = format!("write preview request: {error}");
                    } else {
                        let mut buffer = [0u8; 512];
                        match stream.read(&mut buffer) {
                            Ok(0) => last = "preview closed without a response".to_string(),
                            Ok(read) => {
                                let head = String::from_utf8_lossy(&buffer[..read]);
                                let status = head
                                    .lines()
                                    .next()
                                    .and_then(|line| line.split_whitespace().nth(1))
                                    .and_then(|code| code.parse::<u16>().ok());
                                match status {
                                    Some(code) if (200..500).contains(&code) => return Ok(()),
                                    Some(code) => {
                                        last = format!("preview returned HTTP {code}");
                                    }
                                    None => last = "preview returned no HTTP status".to_string(),
                                }
                            }
                            Err(error) => last = format!("read preview response: {error}"),
                        }
                    }
                }
                Err(error) => last = format!("connect preview port: {error}"),
            }
            if attempt < 9 {
                std::thread::sleep(Duration::from_millis(200));
            }
        }
        Err(last)
    }

    /// Run a sequence of `systemctl` commands inside the dev container.
    #[cfg(target_os = "windows")]
    pub(crate) fn run_systemctl(
        &self,
        _name: &str,
        context: &str,
        _commands: &[&[&str]],
    ) -> Result<(), String> {
        Err(format!("{context}: systemctl is not supported on Windows"))
    }

    #[cfg(not(target_os = "windows"))]
    pub(crate) fn run_systemctl(
        &self,
        name: &str,
        context: &str,
        commands: &[&[&str]],
    ) -> Result<(), String> {
        for command in commands {
            let mut args = vec!["exec".to_string(), name.to_string(), "--".to_string()];
            args.extend(command.iter().map(|s| (*s).to_string()));
            self.incus_run(&args, 60)
                .map_err(|e| format!("{context}: {e}"))?;
        }
        Ok(())
    }
}
