//! A PTY-backed shell and its output ring.

use chrono::{DateTime, Utc};
use serde::Serialize;
use std::collections::VecDeque;
use std::io::{Read, Write};
use std::sync::{Arc, Mutex};
use tokio::sync::broadcast;
use uuid::Uuid;

use super::TERMINAL_BUFFER_LINES;

#[derive(Clone)]
pub struct TerminalLine {
    pub data: String,
    pub at: DateTime<Utc>,
}

/// Structured process outcome broadcast to attached clients.
#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
pub struct TerminalExit {
    pub code: i32,
    pub ok: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
}

/// Output and lifecycle events share one ordered stream so a WS reader can
/// flush pending output before reporting the process exit.
#[derive(Clone, Debug)]
pub enum TerminalEvent {
    Output(String),
    Exited(TerminalExit),
}

/// A shell running inside a real pseudo-terminal (PTY).
///
/// Running the shell behind a PTY (rather than raw pipes) is what makes the
/// terminal behave like a terminal: the kernel line discipline echoes typed
/// characters, supports line editing, and emits the prompt. Raw output is
/// forwarded to clients as-is (echo + newlines included), so xterm.js renders
/// it correctly without any client-side emulation.
pub struct TerminalSession {
    pub id: String,
    pub shell: String,
    pub cwd: String,
    /// Optional project VM container to attach to (`incus exec`). When set,
    /// the shell runs INSIDE that container instead of on the botserver host,
    /// so the Vibe terminal shows the project's environment, not the server.
    pub container: Option<String>,
    /// Exact user + tenant this PTY was created for. The process-wide registry
    /// only exposes a session to callers matching this scope.
    pub owner_user_id: Uuid,
    pub owner_tenant_id: Option<Uuid>,
    /// Unguessable per-session capability required on the WS handshake.
    pub capability: String,
    pub created_at: DateTime<Utc>,
    pub child: Mutex<Option<Box<dyn portable_pty::Child + Send + Sync>>>,
    pub writer: Mutex<Option<Box<dyn Write + Send>>>,
    pub master: Mutex<Option<Box<dyn portable_pty::MasterPty + Send>>>,
    pub exit: Mutex<Option<TerminalExit>>,
    pub buffer: Arc<Mutex<VecDeque<TerminalLine>>>,
    pub events: broadcast::Sender<TerminalEvent>,
}

impl TerminalSession {
    pub fn new(id: String, shell: String, cwd: String) -> Self {
        Self::new_scoped(id, shell, cwd, None, Uuid::nil(), None)
    }

    pub fn new_with_container(
        id: String,
        shell: String,
        cwd: String,
        container: Option<String>,
    ) -> Self {
        Self::new_scoped(id, shell, cwd, container, Uuid::nil(), None)
    }

    /// Constructor used by the registry: binds the session to its owner scope
    /// and issues the capability a client must present to attach over WS.
    pub fn new_scoped(
        id: String,
        shell: String,
        cwd: String,
        container: Option<String>,
        owner_user_id: Uuid,
        owner_tenant_id: Option<Uuid>,
    ) -> Self {
        let (tx, _) = broadcast::channel(1024);
        Self {
            id,
            shell,
            cwd,
            container,
            owner_user_id,
            owner_tenant_id,
            capability: super::routes::authz::new_capability(),
            created_at: Utc::now(),
            child: Mutex::new(None),
            writer: Mutex::new(None),
            master: Mutex::new(None),
            exit: Mutex::new(None),
            buffer: Arc::new(Mutex::new(VecDeque::with_capacity(TERMINAL_BUFFER_LINES))),
            events: tx,
        }
    }

    pub fn is_running(&self) -> bool {
        self.exit.lock().map(|exit| exit.is_none()).unwrap_or(false)
    }

    pub fn exit_outcome(&self) -> Option<TerminalExit> {
        self.exit.lock().ok().and_then(|exit| exit.clone())
    }

    pub(crate) fn record_exit(&self, outcome: TerminalExit) -> bool {
        let fresh = match self.exit.lock() {
            Ok(mut guard) => {
                if guard.is_none() {
                    *guard = Some(outcome.clone());
                    true
                } else {
                    false
                }
            }
            Err(_) => false,
        };
        if fresh {
            if let Err(e) = self.events.send(TerminalEvent::Exited(outcome)) {
                log::debug!("terminal session {}: exit event had no listener: {e}", self.id);
            }
        }
        fresh
    }

    pub fn history(&self) -> Vec<TerminalLine> {
        self.buffer
            .lock()
            .map(|b| b.iter().cloned().collect())
            .map_or_else(|_| Default::default(), |v| v)
    }

    pub(super) fn append_output(&self, data: String) {
        if let Ok(mut buf) = self.buffer.lock() {
            if buf.len() >= TERMINAL_BUFFER_LINES {
                buf.pop_front();
            }
            buf.push_back(TerminalLine {
                data: data.clone(),
                at: Utc::now(),
            });
        }
        if let Err(e) = self.events.send(TerminalEvent::Output(data)) {
            log::warn!("terminal session {}: broadcast failed: {e}", self.id);
        }
    }

    /// Allocate a PTY pair and spawn the shell on the slave side.
    pub fn spawn(self: &Arc<Self>) -> Result<(), String> {
        let pty_system = portable_pty::native_pty_system();
        let pair = pty_system
            .openpty(portable_pty::PtySize {
                rows: 24,
                cols: 80,
                pixel_width: 0,
                pixel_height: 0,
            })
            .map_err(|e| format!("openpty: {e}"))?;

        // Attached mode: run the shell inside the project's VM container
        // (`incus exec <container> -- bash -l`) so the terminal reflects the
        // project environment, not the botserver host filesystem. The PTY
        // wraps the incus exec client; the container's own pty handles the
        // remote side.
        let mut cmd = if let Some(container) = &self.container {
            if !container
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-')
            {
                return Err("Invalid container name".to_string());
            }
            let shell_arg = if self.shell.is_empty() {
                "/bin/bash".to_string()
            } else {
                self.shell.clone()
            };
            #[cfg(target_os = "windows")]
            let c = {
                let distro = std::env::var("GBO_WSL_DISTRO")
                    .ok()
                    .map(|value| value.trim().to_string())
                    // A distro name is letters, digits, `.`, `_` and `-`
                    // (the wrapper applies the same rule): anything else
                    // could be read by `wsl.exe` as an option.
                    .filter(|value| {
                        !value.is_empty()
                            && value.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
                    })
                    // The Lite edition owns its distro (the `incus.exe`
                    // wrapper and botagent use the same default); other
                    // builds keep the platform's `Debian`.
                    .unwrap_or_else(|| {
                        let name = if cfg!(feature = "gblite") { "GeneralBotsLite" } else { "Debian" };
                        name.to_string()
                    });
                let mut command = portable_pty::CommandBuilder::new("wsl.exe");
                command.args([
                    "-d",
                    &distro,
                    "-u",
                    "root",
                    "--",
                    "incus",
                    "exec",
                    container,
                    "--cwd",
                    "/opt/vibe/app",
                    "--",
                    "env",
                    "TERM=xterm-256color",
                    &shell_arg,
                    "-l",
                ]);
                command
            };
            #[cfg(not(target_os = "windows"))]
            let c = {
                // The caller may point the shell at the conversation folder
                // (that is where output/ and data/ live); /opt/vibe/app is the
                // fallback for a plain project VM.
                let container_cwd = if self.cwd.starts_with('/') && !self.cwd.contains("..") {
                    self.cwd.clone()
                } else {
                    "/opt/vibe/app".to_string()
                };
                let mut command = portable_pty::CommandBuilder::new("incus");
                if let Some(socket) = botlib::security::incus_socket_env() {
                    command.env("INCUS_SOCKET", socket);
                }
                command.args([
                    "exec",
                    container,
                    "--cwd",
                    &container_cwd,
                    "--",
                    "env",
                    "TERM=xterm-256color",
                    &shell_arg,
                    "-l",
                ]);
                command
            };
            c
        } else {
            let mut c = portable_pty::CommandBuilder::new(&self.shell);
            c.cwd(&self.cwd);
            c
        };
        cmd.env("TERM", "xterm-256color");
        cmd.env("PS1", "\\u@\\h:\\w \\$ ");
        // HOME must be explicit: the child inherits an empty HOME (the server
        // runs without a passwd entry in the container), so interactive bash
        // sources `/.cargo/env` (empty $HOME) and prints a spurious
        // "No such file or directory" before the prompt.
        if self.container.is_none() {
            let home = if cfg!(target_os = "windows") {
                std::env::var("USERPROFILE")
            } else {
                std::env::var("HOME")
            };
            if let Ok(home) = home {
                cmd.env("HOME", home);
            } else if !cfg!(target_os = "windows") {
                cmd.env("HOME", "/root");
            }
        }

        let child = pair
            .slave
            .spawn_command(cmd)
            .map_err(|e| format!("spawn shell: {e}"))?;
        drop(pair.slave);

        let master = pair.master;
        let mut reader = master
            .try_clone_reader()
            .map_err(|e| format!("clone reader: {e}"))?;
        let writer = master
            .take_writer()
            .map_err(|e| format!("take writer: {e}"))?;

        *self
            .child
            .lock()
            .map_err(|_| "child lock poisoned".to_string())? = Some(child);
        *self
            .writer
            .lock()
            .map_err(|_| "writer lock poisoned".to_string())? = Some(writer);
        *self
            .master
            .lock()
            .map_err(|_| "master lock poisoned".to_string())? = Some(master);
        *self
            .exit
            .lock()
            .map_err(|_| "exit lock poisoned".to_string())? = None;

        let st = self.clone();
        std::thread::spawn(move || {
            let mut buf = [0u8; 8192];
            loop {
                match reader.read(&mut buf) {
                    Ok(0) => break,
                    Ok(n) => {
                        let text = String::from_utf8_lossy(&buf[..n]).into_owned();
                        st.append_output(text);
                    }
                    Err(e) => {
                        log::debug!("terminal reader ended: {e}");
                        break;
                    }
                }
            }
            // Reader closed → the shell exited. Wait for the real child status
            // instead of inventing a default success so the WS client can show
            // an actionable structured outcome rather than green Connected.
            let (code, ok) = match st.child.lock() {
                Ok(mut guard) => match guard.as_mut() {
                    Some(child) => match child.wait() {
                        Ok(status) => {
                            let ok = status.signal().is_none() && status.exit_code() == 0;
                            let code = if status.signal().is_some() {
                                -1
                            } else {
                                status.exit_code() as i32
                            };
                            (code, ok)
                        }
                        Err(e) => {
                            log::warn!("terminal session {}: child wait failed: {e}", st.id);
                            (-1, false)
                        }
                    },
                    None => (0, true),
                },
                Err(_) => (-1, false),
            };
            let reason = if ok {
                None
            } else if st.container.is_some() {
                Some("attach_failed".to_string())
            } else {
                Some("process_exited".to_string())
            };
            st.record_exit(TerminalExit { code, ok, reason });
        });

        Ok(())
    }

    pub fn write(&self, data: &str) -> Result<(), String> {
        let mut guard = self
            .writer
            .lock()
            .map_err(|_| "writer lock poisoned".to_string())?;
        if let Some(w) = guard.as_mut() {
            w.write_all(data.as_bytes())
                .map_err(|e| format!("pty write: {e}"))?;
            if let Err(e) = w.flush() {
                log::warn!("terminal session {}: pty flush failed: {e}", self.id);
            }
        }
        Ok(())
    }

    /// Resize the PTY (forwarded from the client's `resize <cols> <rows>`).
    pub fn resize(&self, cols: u16, rows: u16) {
        if let Ok(guard) = self.master.lock() {
            if let Some(m) = guard.as_ref() {
                if let Err(e) = m.resize(portable_pty::PtySize {
                    rows,
                    cols,
                    pixel_width: 0,
                    pixel_height: 0,
                }) {
                    log::warn!("terminal session {}: pty resize failed: {e}", self.id);
                }
            }
        }
    }
}

impl Drop for TerminalSession {
    fn drop(&mut self) {
        if let Ok(mut guard) = self.child.lock() {
            if let Some(child) = guard.as_mut() {
                if let Err(e) = child.kill() {
                    log::warn!("terminal session {}: child kill failed: {e}", self.id);
                }
            }
        }
    }
}
