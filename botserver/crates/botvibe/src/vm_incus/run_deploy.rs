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
    ) -> Result<String, String> {
        self.run_dev_app_phased(name, files, host_port, database_url)
            .map_err(|failure| failure.reason)
    }

    pub(crate) fn run_dev_app_phased(
        &self,
        name: &str,
        files: &[serde_json::Value],
        host_port: u16,
        database_url: Option<&str>,
    ) -> Result<String, RunFailure> {
        // #2655 — refuse a hostile package.json entry BEFORE provisioning:
        // never write an unvalidated value into the systemd unit.
        validate_manifest_entries(files)
            .map_err(|error| RunFailure::new("workspace", error))?;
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

        let mut start_attempted = false;
        let result = (|| -> Result<String, RunFailure> {
            self.incus_run(
                &[
                    "exec".to_string(),
                    name.to_string(),
                    "--".to_string(),
                    "mkdir".to_string(),
                    "-p".to_string(),
                    "/opt/vibe/app".to_string(),
                ],
                30,
            )
            .map_err(|e| {
                RunFailure::new("file_transfer", format!("prepare app directory: {e}"))
            })?;

            // #1276 — entry resolution (node/python/static precedence) is
            // extracted into `resolve_web_entry` so the clobber rules stay
            // unit-tested without a container.
            // #2655 — refuse a project manifest whose entry could inject
            // directives into the generated systemd unit.
            super::web_entry::validate_manifest_entries(files)
                .map_err(|error| RunFailure::new("workspace", error))?;
            let resolved = resolve_web_entry(files);
            if !resolved.needs_static_fallback
                && !workspace_file_present(files, &resolved.entry)
            {
                return Err(RunFailure::new(
                    "workspace",
                    format!(
                        "The project web entry '{}' is missing from the workspace.",
                        resolved.entry
                    ),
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
            self.push_run_files(name, files, &temp)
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

            // Pick the web entry + runtime (extracted + unit-tested — #1276).
            // This drives the systemd ExecStart and the runtime bootstrap
            // below.
            let is_python = resolved.is_python;
            let entry = resolved.entry;
            // #1386 — the project's own database URL is injected into the
            // unit so app code reaches its per-environment database through
            // the standard `DATABASE_URL` convention.
            let db_line = database_url
                .map(|url| format!("\nEnvironment=DATABASE_URL={url}"))
                .unwrap_or_else(String::new);
            let exec_start = if resolved.needs_static_fallback {
                "ExecStart=/usr/bin/node /opt/vibe/generated-static.cjs".to_string()
            } else {
                exec_start_line(
                    if is_python { "/usr/bin/python3" } else { "/usr/bin/node" },
                    &entry,
                )
                .map_err(|error| RunFailure::new("workspace", error))?
            };
            let unit = format!(
                "[Unit]\nDescription=Vibe application\nAfter=network.target\n\n[Service]\nType=simple\nWorkingDirectory=/opt/vibe/app\nEnvironment=PORT=3000{db_line}\n{exec_start}\nRestart=always\nRestartSec=2\n\n[Install]\nWantedBy=multi-user.target\n"
            );
            self.push_run_unit(name, &temp, &unit)
                .map_err(|error| RunFailure::new("file_transfer", error))?;

            // Bootstrap the project runtime and install dependencies.
            self.install_run_dependencies(name, files, is_python)
                .map_err(|error| RunFailure::new("provision", error))?;

            let probe = self
                .push_run_health_probe(name, &temp, is_python)
                .map_err(|error| RunFailure::new("readiness", error))?;
            let interpreter = if is_python { "python3" } else { "node" };
            self.run_systemctl(name, "stop previous Vibe application", &[
                &["systemctl", "daemon-reload"],
                &["systemctl", "stop", "vibe-app.service"],
            ])
            .map_err(|error| RunFailure::new("app_process", error))?;
            self.run_health_probe(name, interpreter, &probe, "port-free")
                .map_err(|_| RunFailure::new("readiness", "Port 3000 is occupied or could not be checked. Check the project VM and retry."))?;
            start_attempted = true;
            self.run_systemctl(name, "start Vibe application", &[&["systemctl", "start", "vibe-app.service"]])
                .map_err(|_| RunFailure::new("app_process", "The project service failed to start. Check vibe-app.service in Terminal."))?;
            self.run_health_probe(name, interpreter, &probe, "20")
                .map_err(|_| RunFailure::new("readiness", "The project did not answer HTTP on port 3000 before the readiness deadline. Check vibe-app.service in Terminal."))?;
            self.run_systemctl(name, "check Vibe application", &[&["systemctl", "is-active", "vibe-app.service"]])
                .map_err(|_| RunFailure::new("app_process", "The project service exited during startup. Check vibe-app.service in Terminal."))?;
            self.run_systemctl(name, "enable Vibe application", &[&["systemctl", "enable", "vibe-app.service"]])
                .map_err(|error| RunFailure::new("app_process", error))?;

            // host_port == 0: prod publish path — no proxy device is attached
            // (the app is served through the Caddy domain route → container
            // IP:3000). Attaching a device with the previous default of 80
            // failed with `bind: address already in use` on prod.
            self.attach_run_proxy_device(name, host_port)
                .map_err(|error| RunFailure::new("preview", error))?;
            // host_port == 0 (prod publish) skips the device and returns the
            // in-container URL; every other value is allowlisted by the
            // bind-site guard before a proxy device is attached.
            if host_port == 0 {
                Ok("http://localhost:3000".to_string())
            } else {
                Ok(format!("http://localhost:{host_port}"))
            }
        })();

        let result = match result {
            Err(error) if start_attempted => {
                match self.run_systemctl(name, "stop failed launch", &[&["systemctl", "stop", "vibe-app.service"]]) {
                    Ok(()) => Err(error),
                    Err(cleanup) => {
                        log::warn!("Vibe app launch cleanup failed for {name}: {cleanup}");
                        Err(RunFailure::new(
                            error.phase,
                            format!("{} The failed app service could not be stopped.", error.reason),
                        ))
                    }
                }
            }
            outcome => outcome,
        };
        if let Err(e) = std::fs::remove_dir_all(&temp) {
            log::warn!("Vibe: failed to remove run temp dir: {e}");
        }
        result
    }

    /// Push the project's files into `/opt/vibe/app` inside the dev
    /// container. Relative paths are validated so a crafted name cannot
    /// escape the app directory.
    pub(crate) fn push_run_files(
        &self,
        name: &str,
        files: &[serde_json::Value],
        temp: &std::path::Path,
    ) -> Result<(), String> {
        for file in files {
            let rel = file
                .get("path")
                .and_then(|v| v.as_str())
                .ok_or_else(|| "run file is missing path".to_string())?;
            let rel_path = std::path::Path::new(rel);
            if rel_path.is_absolute()
                || rel_path
                    .components()
                    .any(|part| matches!(part, std::path::Component::ParentDir))
            {
                return Err(format!("invalid run path '{rel}'"));
            }
            let bytes = file
                .get("content")
                .and_then(|v| v.as_array())
                .ok_or_else(|| format!("run file '{rel}' has invalid content"))?
                .iter()
                .map(|v| {
                    v.as_u64()
                        .filter(|n| *n <= u8::MAX as u64)
                        .map(|n| n as u8)
                        .ok_or_else(|| format!("run file '{rel}' has invalid byte"))
                })
                .collect::<Result<Vec<_>, _>>()?;
            let source = temp.join(rel_path);
            if let Some(parent) = source.parent() {
                std::fs::create_dir_all(parent)
                    .map_err(|e| format!("create run path for '{rel}': {e}"))?;
            }
            std::fs::write(&source, bytes).map_err(|e| format!("write run file '{rel}': {e}"))?;
            let destination = format!("{name}/opt/vibe/app/{}", rel.replace('\\', "/"));
            self.incus_run(
                &[
                    "file".to_string(),
                    "push".to_string(),
                    incus_source_path(&source)?,
                    destination,
                    "--create-dirs".to_string(),
                ],
                60,
            )
            .map_err(|e| format!("push run file '{rel}': {e}"))?;
        }
        Ok(())
    }

    /// Push the generated static file server as `/opt/vibe/generated-static.cjs`.
    pub(crate) fn push_run_static_server(
        &self,
        name: &str,
        temp: &std::path::Path,
        server_js: &str,
    ) -> Result<(), String> {
        let server_path = temp.join("server.js");
        std::fs::write(&server_path, server_js).map_err(|e| format!("write static server: {e}"))?;
        self.incus_run(
            &[
                "file".to_string(),
                "push".to_string(),
                incus_source_path(&server_path)?,
                format!("{name}/opt/vibe/generated-static.cjs"),
                "--create-dirs".to_string(),
            ],
            60,
        )
        .map_err(|e| format!("push static server: {e}"))?;
        Ok(())
    }

    /// Write a systemd unit locally and push it as `vibe-app.service`.
    pub(crate) fn push_run_unit(
        &self,
        name: &str,
        temp: &std::path::Path,
        unit: &str,
    ) -> Result<(), String> {
        let unit_path = temp.join("vibe-app.service");
        std::fs::write(&unit_path, unit).map_err(|e| format!("write service unit: {e}"))?;
        self.incus_run(
            &[
                "file".to_string(),
                "push".to_string(),
                incus_source_path(&unit_path)?,
                format!("{name}/etc/systemd/system/vibe-app.service"),
                "--create-dirs".to_string(),
            ],
            60,
        )
        .map_err(|e| format!("push service unit: {e}"))?;
        Ok(())
    }

    /// Attach (replacing any existing) the `vibe-http` proxy device mapping
    /// `host_port` → 127.0.0.1:3000. `host_port == 0` is the prod publish
    /// path, where the app is reached through the Caddy domain route and no
    /// device is attached.
    pub(crate) fn attach_run_proxy_device(&self, name: &str, host_port: u16) -> Result<(), String> {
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
                    return Ok(());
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
            return Ok(());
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
        Ok(())
    }
}

fn incus_source_path(path: &std::path::Path) -> Result<String, String> {
    #[cfg(target_os = "windows")]
    return windows_path_to_wsl(path);

    #[cfg(not(target_os = "windows"))]
    Ok(path.to_string_lossy().into_owned())
}
