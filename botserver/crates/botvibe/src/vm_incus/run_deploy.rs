//! `vm_incus::run_deploy` — split per #1443 (AGENTS.md 450-line rule).

use super::*;

impl VmLifecycle {
    /// Run the project's own app inside the dev container as a REAL process
    /// (visible in the project terminal's `ps`), exposed through a host proxy
    /// device. Workspace files are pushed into `/opt/vibe/app`, the runtime is
    /// installed when missing, the app is started as a systemd service, and a
    /// `vibe-http` proxy device maps `host_port` → 127.0.0.1:3000.
    ///
    /// Static workspaces use a generated server outside the app directory.
    /// A runtime entry must pass readiness as that runtime.
    pub(crate) fn run_dev_app(
        &self,
        name: &str,
        files: &[serde_json::Value],
        host_port: u16,
        database_url: Option<&str>,
        config: &RunConfig,
    ) -> Result<String, String> {
        self.run_dev_app_phased(name, files, host_port, database_url, config)
            .map(|success| success.url)
            .map_err(|failure| failure.reason)
    }

    pub(crate) fn run_dev_app_phased(
        &self,
        name: &str,
        files: &[serde_json::Value],
        host_port: u16,
        database_url: Option<&str>,
        config: &RunConfig,
    ) -> Result<DevRunSuccess, RunFailure> {
        // #2655 — refuse a hostile package.json entry BEFORE provisioning:
        // never write an unvalidated value into the systemd unit.
        validate_manifest_entries_for(files, config)
            .map_err(|error| RunFailure::new("workspace", error))?;
        validate_run_config(config).map_err(|error| RunFailure::new("workspace", error))?;
        self.skip_if_unavailable()
            .map_err(|error| RunFailure::new("provision", error))?;
        if !self
            .linux_running(name)
            .map_err(|error| RunFailure::new("start", error))?
        {
            self.linux_start(name)
                .map_err(|error| RunFailure::new("start", error))?;
        }
        let temp = std::env::temp_dir().join(format!("vibe-run-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&temp).map_err(|error| {
            RunFailure::new("file_transfer", format!("create run temp dir: {error}"))
        })?;

        let mut deps = RunDependencies::default();
        let mut previous = ActiveRevision::Missing;
        let mut attempted = String::new();
        let mut stopped_previous = false;
        let mut start_attempted = false;
        let mut proxy_created = false;
        let result = (|| -> Result<DevRunSuccess, RunFailure> {
            // #1276 — entry resolution (node/python/static precedence) is
            // extracted into `resolve_web_entry` so the clobber rules stay
            // unit-tested without a container.
            // #2655 — refuse a project manifest whose entry could inject
            // directives into the generated systemd unit.
            super::web_entry::validate_manifest_entries_for(files, config)
                .map_err(|error| RunFailure::new("workspace", error))?;
            let resolved = resolve_web_entry_with_config(files, config);
            if let Some(reason) = &resolved.unsupported_reason {
                return Err(RunFailure::new("workspace", reason.clone()));
            }
            if !resolved.needs_static_fallback
                && !resolved.is_rust
                && !workspace_file_present(files, &resolved.entry)
            {
                return Err(RunFailure::new(
                    "workspace",
                    super::run_readiness::ENTRY_MISSING_REASON,
                ));
            }
            // Only a static workspace uses the generated HTTP server.
            let server_js = concat!(
                "const http=require('http'),fs=require('fs'),path=require('path');\n",
                "const root='/opt/vibe/app';\n",
                "const mime={'.html':'text/html','.css':'text/css','.js':'text/javascript','.mjs':'text/javascript','.json':'application/json','.svg':'image/svg+xml','.png':'image/png','.jpg':'image/jpeg','.gif':'image/gif','.ico':'image/x-icon','.woff2':'font/woff2','.woff':'font/woff','.ttf':'font/ttf','.txt':'text/plain'};\n",
                "http.createServer((req,res)=>{\n",
                "  let p=path.join(root,decodeURIComponent((req.url||'/').split('?')[0]));\n",
                "  if(p.endsWith('/'))p=path.join(p,'index.html');\n",
                "  fs.readFile(p,(e,d)=>{ if(e){\n",
                "    // No web entry point: show a helpful page instead of a dead 404 so\n",
                "    // Run never opens an empty browser for an app-less project.\n",
                "    const ents=fs.existsSync(root)?fs.readdirSync(root).map(f=>'<li>'+f+'</li>').join(''):'<li>(empty workspace)</li>';\n",
                "    const html='<!doctype html><html><head><meta charset=\"utf-8\"><title>No web app yet</title><style>body{font:16px system-ui;background:#0d1117;color:#e6edf3;display:grid;place-items:center;min-height:100vh;margin:0}main{max-width:560px;padding:28px;border:1px solid #30363d;border-radius:16px;background:#161b22}h1{color:#84d669}p{color:#8b949e}code{background:#0d1117;padding:2px 6px;border-radius:6px}ul{color:#8b949e}</style></head><body><main><h1>No web app in this project yet</h1><p>This project has no <code>index.html</code> entry point. Ask the Vibe agent in Chat to build one, then press Run again.</p><ul>'+ents+'</ul></main></body></html>';\n",
                "    res.writeHead(404,{'Content-Type':'text/html; charset=utf-8'});res.end(html);return;} \n",
                "    res.writeHead(200,{'Content-Type':mime[path.extname(p)]||'application/octet-stream'});res.end(d);});\n",
                // #2653 — bind the generated server to loopback only. The host
                // proxy device connects to 127.0.0.1:3000 inside the container,
                // so no bridge listener is needed; the isolation ACL on eth0 is
                // the authoritative guard for user apps that bind 0.0.0.0.
                "}).listen(3000, '127.0.0.1');\n",
            );
            self.ensure_run_dirs(name)
                .map_err(|error| RunFailure::new("file_transfer", error))?;
            previous = self
                .current_run_revision(name)
                .map_err(|error| RunFailure::new("file_transfer", error))?;
            log::info!(
                "Vibe Run {name} revision pending: phase=workspace previous={:?}",
                previous.serving_id()
            );
            self.prune_orphan_revisions(name, &previous);
            let prepared = prepare_run_files(files, &temp)
                .map_err(|error| RunFailure::new("file_transfer", error))?;
            attempted = prepared.revision.clone();
            log::info!(
                "Vibe Run {name} revision {attempted}: phase=file_transfer push"
            );
            self.push_run_files(name, &prepared)
                .map_err(|error| RunFailure::new("file_transfer", error))?;

            // Static apps (pure htmx/html) with no node entrypoint get a
            // generated node server so a node process is what shows up in the
            // terminal's `ps`. When the project ships its own server.js (node)
            // or a python entry it is honored (has_node_entry /
            // has_python_entry), not overwritten.
            if resolved.needs_static_fallback {
                self.push_run_static_server(name, &temp, server_js)
                    .map_err(|error| RunFailure::new("file_transfer", error))?;
            }
            if !resolved.is_rust {
                log::info!(
                    "Vibe Run {name} revision {attempted}: phase=provision staged dependencies"
                );
                deps = self
                    .install_staged_run_dependencies(name, &resolved, &prepared, &temp)
                    .map_err(|error| RunFailure::new("provision", error))?;
            }

            // Pick the web entry + runtime (extracted + unit-tested — #1276).
            // This drives the systemd ExecStart and the runtime bootstrap
            // below.
            // #1386 — the project's own database URL is injected into the
            // unit so app code reaches its per-environment database through
            // the standard `DATABASE_URL` convention.
            let db_line = database_url
                .map(|url| format!("\nEnvironment=DATABASE_URL={url}"))
                .unwrap_or_else(String::new);
            let python_line = deps
                .python_path
                .as_ref()
                .map(|path| format!("\nEnvironment=PYTHONPATH={path}"))
                .unwrap_or_else(String::new);
            let rust_line = if resolved.is_rust {
                "\nEnvironment=CARGO_TARGET_DIR=/opt/vibe/app/target"
            } else {
                ""
            };
            let working_dir = resolved
                .working_dir
                .as_deref()
                .filter(|dir| !dir.is_empty() && *dir != ".")
                .map(|dir| format!("/opt/vibe/app/{dir}"))
                .unwrap_or_else(|| "/opt/vibe/app".to_string());
            let start_override = resolved.start_command.as_deref();
            let exec_start = if resolved.needs_static_fallback {
                "ExecStart=/usr/bin/node /opt/vibe/generated-static.cjs".to_string()
            } else if resolved.is_rust {
                if let Some(command) = start_override {
                    start_command_exec_line(command, resolved.working_dir.as_deref())
                        .map_err(|error| RunFailure::new("workspace", error))?
                } else {
                    exec_start_program_line(&format!("/opt/vibe/app/{}", resolved.entry))
                        .map_err(|error| RunFailure::new("workspace", error))?
                }
            } else if let Some(command) = start_override {
                start_command_exec_line(command, resolved.working_dir.as_deref())
                    .map_err(|error| RunFailure::new("workspace", error))?
            } else {
                exec_start_line(
                    if resolved.is_python {
                        "/usr/bin/python3"
                    } else {
                        "/usr/bin/node"
                    },
                    &resolved.entry,
                )
                .map_err(|error| RunFailure::new("workspace", error))?
            };
            let unit = format!(
                "[Unit]\nDescription=Vibe application\nAfter=network.target\n\n[Service]\nType=simple\nWorkingDirectory={working_dir}\nEnvironment=PORT=3000{db_line}{python_line}{rust_line}\n{exec_start}\nRestart=always\nRestartSec=2\nStandardOutput=journal\nStandardError=journal\n\n[Install]\nWantedBy=multi-user.target\n"
            );
            self.push_run_unit(name, &temp, &unit)
                .map_err(|error| RunFailure::new("file_transfer", error))?;
            self.push_run_manifest(name, &prepared)
                .map_err(|error| RunFailure::new("file_transfer", error))?;

            let probe = self
                .push_run_health_probe(name, &temp, &resolved)
                .map_err(|error| RunFailure::new("readiness", error))?;
            let interpreter = resolved.probe_interpreter();
            self.backup_previous_run_unit(name, &previous)
                .map_err(|error| RunFailure::new("file_transfer", error))?;
            log::info!("Vibe Run {name} revision {attempted}: phase=app_process switch");
            self.run_systemctl(
                name,
                "stop previous Vibe application",
                &[&["systemctl", "stop", "vibe-app.service"]],
            )
            .map_err(|error| RunFailure::new("app_process", error))?;
            stopped_previous = true;
            self.carry_runtime_data(name, &previous, &prepared)
                .map_err(|error| RunFailure::new("file_transfer", error))?;
            self.install_staged_run_unit(name, &previous)
                .map_err(|error| RunFailure::new("file_transfer", error))?;
            self.run_health_probe(name, interpreter, &probe, "port-free")
                .map_err(|_| RunFailure::new("readiness", super::run_readiness::PORT_BUSY_REASON))?;
            self.activate_run_revision(name, &previous, &attempted)
                .map_err(|error| RunFailure::new("file_transfer", error))?;
            if resolved.is_rust {
                log::info!(
                    "Vibe Run {name} revision {attempted}: phase=provision Rust build"
                );
                self.install_run_dependencies(name, files, &resolved)
                    .map_err(|error| RunFailure::new("provision", error))?;
            }
            start_attempted = true;
            self.run_systemctl(name, "start Vibe application", &[&["systemctl", "start", "vibe-app.service"]])
                .map_err(|_| RunFailure::new("app_process", super::run_readiness::SERVICE_START_REASON))?;
            if let Err(error) = self.run_health_probe(name, interpreter, &probe, "20") {
                let diagnostic = self
                    .run_service_failure_diagnostic(name)
                    .unwrap_or_else(|| {
                        botsecurity_core::error_sanitizer::ErrorSanitizer::production()
                            .sanitize_message(&error)
                    });
                log::warn!(
                    "Vibe Run {name} revision {attempted}: phase=readiness probe failed: {diagnostic}"
                );
                return Err(RunFailure::new(
                    "readiness",
                    super::run_readiness::HTTP_DEADLINE_REASON,
                ));
            }
            self.run_systemctl(name, "check Vibe application", &[&["systemctl", "is-active", "vibe-app.service"]])
                .map_err(|_| RunFailure::new("app_process", super::run_readiness::SERVICE_EXIT_REASON))?;
            self.run_systemctl(name, "enable Vibe application", &[&["systemctl", "enable", "vibe-app.service"]])
                .map_err(|error| RunFailure::new("app_process", error))?;

            // host_port == 0: prod publish path — no proxy device is attached
            // (the app is served through the Caddy domain route → container
            // IP:3000). Attaching a device with the previous default of 80
            // failed with `bind: address already in use` on prod.
            proxy_created = self
                .attach_run_proxy_device(name, host_port)
                .map_err(|error| RunFailure::new("preview", error))?;
            // #4466 — attaching the proxy device is not readiness. Re-check
            // the managed service and probe the actual preview URL before
            // returning success, so Browser and Vibe never open a dead URL.
            self.run_systemctl(name, "recheck Vibe application", &[&["systemctl", "is-active", "vibe-app.service"]])
                .map_err(|_| RunFailure::new("app_process", super::run_readiness::SERVICE_EXIT_REASON))?;
            if host_port != 0 {
                if let Err(error) = Self::probe_host_preview(host_port) {
                    log::warn!("Vibe Run {name} preview probe failed: {error}");
                    return Err(RunFailure::new(
                        "preview",
                        super::run_readiness::PREVIEW_UNREACHABLE_REASON,
                    ));
                }
            }
            // host_port == 0 (prod publish) skips the device and returns the
            // in-container URL; every other value is allowlisted by the
            // bind-site guard before a proxy device is attached.
            let url = if host_port == 0 {
                "http://localhost:3000".to_string()
            } else {
                format!("http://localhost:{host_port}")
            };
            log::info!(
                "Vibe Run {name} revision {attempted}: phase=preview serving {url}"
            );
            Ok(DevRunSuccess {
                url,
                revision: attempted.clone(),
            })
        })();

        let result = match result {
            Ok(success) => {
                self.commit_run_revision(name, &attempted, &deps, &temp);
                Ok(success)
            }
            Err(error) => {
                let serving = if stopped_previous {
                    self.rollback_run_revision(name, &previous, &attempted, start_attempted)
                } else {
                    previous.serving_id()
                };
                if !attempted.is_empty() {
                    self.cleanup_run_attempt(name, &attempted, &deps, proxy_created, host_port);
                }
                let attempted = if attempted.is_empty() {
                    None
                } else {
                    Some(attempted)
                };
                Err(attach_run_failure_revisions(error, serving, attempted))
            }
        };
        if let Err(e) = std::fs::remove_dir_all(&temp) {
            log::warn!("Vibe: failed to remove run temp dir: {e}");
        }
        result
    }

    /// Push the prepared workspace snapshot into its own revision directory
    /// under `/opt/vibe/revisions/<id>`; `/opt/vibe/app` only starts pointing
    /// at it after every file has arrived (#4510).
    pub(crate) fn push_run_files(
        &self,
        name: &str,
        prepared: &PreparedRunFiles,
    ) -> Result<(), String> {
        let root = format!("{name}/opt/vibe/revisions/{}/", prepared.revision);
        for entry in &prepared.entries {
            let destination = format!("{root}{}", entry.rel);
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
            .map_err(|error| format!("push run file '{}': {error}", entry.rel))?;
        }
        Ok(())
    }

    /// Attach (replacing any existing) the `vibe-http` proxy device mapping
    /// `host_port` → 127.0.0.1:3000. `host_port == 0` is the prod publish
    /// path, where the app is reached through the Caddy domain route and no
    /// device is attached.
    pub(crate) fn attach_run_proxy_device(&self, name: &str, host_port: u16) -> Result<bool, String> {
        if host_port != 0 && !(crate::projects_api::DEV_VM_PORT_MIN..crate::projects_api::DEV_VM_PORT_MAX)
            .contains(&host_port)
        {
            return Err(format!("refusing to bind dev-vm host port {host_port}"));
        }
        let expected_listen = format!("tcp:0.0.0.0:{host_port}");
        let devices = self
            .incus_run(
                &[
                    "config".to_string(),
                    "device".to_string(),
                    "show".to_string(),
                    name.to_string(),
                ],
                30,
            )
            .map_err(|e| format!("inspect proxy device: {e}"))?;
        if devices.stdout.contains("vibe-http:") {
            if host_port != 0 {
                let read_setting = |key: &str| self.incus_run(
                    &["config".into(), "device".into(), "get".into(), name.into(), "vibe-http".into(), key.into()],
                    30,
                ).map(|result| result.stdout.trim().to_string())
                    .map_err(|error| format!("inspect existing preview proxy: {error}"));
                if read_setting("listen")? == expected_listen
                    && read_setting("connect")? == "tcp:127.0.0.1:3000"
                {
                    return Ok(false);
                }
                return Err("The project's existing preview proxy uses different settings. Ask an administrator to reconcile it.".to_string());
            }
            self.incus_run(
                &[
                    "config".to_string(),
                    "device".to_string(),
                    "remove".to_string(),
                    name.to_string(),
                    "vibe-http".to_string(),
                ],
                30,
            )
            .map_err(|e| format!("replace proxy device: {e}"))?;
        }
        if host_port == 0 {
            return Ok(false);
        }
        self.incus_run(
            &[
                "config".to_string(),
                "device".to_string(),
                "add".to_string(),
                name.to_string(),
                "vibe-http".to_string(),
                "proxy".to_string(),
                format!("listen={expected_listen}"),
                "connect=tcp:127.0.0.1:3000".to_string(),
            ],
            60,
        )
        .map_err(|e| format!("expose application port: {e}"))?;
        Ok(true)
    }

    /// Remove only a proxy device created by this failed attempt, and only if
    /// its settings still match the attempt. A pre-existing or subsequently
    /// changed device belongs to another lifecycle and must be preserved.
    pub(crate) fn remove_run_proxy_device_if_matches(&self, name: &str, host_port: u16) {
        if host_port == 0 {
            return;
        }
        let expected_listen = format!("tcp:0.0.0.0:{host_port}");
        let setting = |key: &str| {
            self.incus_run(
                &[
                    "config".into(),
                    "device".into(),
                    "get".into(),
                    name.into(),
                    "vibe-http".into(),
                    key.into(),
                ],
                15,
            )
            .map(|result| result.stdout.trim().to_string())
        };
        let matches_attempt = setting("listen").map(|value| value == expected_listen).unwrap_or(false)
            && setting("connect").map(|value| value == "tcp:127.0.0.1:3000").unwrap_or(false);
        if !matches_attempt {
            return;
        }
        if let Err(error) = self.incus_run(
            &[
                "config".into(),
                "device".into(),
                "remove".into(),
                name.into(),
                "vibe-http".into(),
            ],
            30,
        ) {
            log::warn!("Vibe Run {name}: remove attempt preview proxy failed: {error}");
        }
    }
}

fn attach_run_failure_revisions(
    mut failure: RunFailure,
    serving: Option<String>,
    attempted: Option<String>,
) -> RunFailure {
    let note = match serving.as_deref() {
        Some(revision) => format!("Revision '{revision}' is serving."),
        None => "No healthy revision is serving.".to_string(),
    };
    failure.reason = format!("{} {note}", failure.reason);
    failure.with_revisions(serving, attempted)
}
