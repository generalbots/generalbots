//! Deterministic provider doubles and disposable Node/Python app helpers for
//! the issue #4466 fixture. No Incus call or browser is used.

use super::run_readiness::{
    evaluate_launch, EntryKind, LaunchChecks, LaunchDecision, ProbeOutcome,
};
use super::web_entry::resolve_web_entry;
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

pub(crate) fn text_file(path: &str, content: &str) -> Value {
    let bytes: Vec<Value> = content.bytes().map(|byte| json!(byte)).collect();
    json!({ "path": path, "content": bytes })
}

#[derive(Default)]
pub(crate) struct FakeVm {
    pub(crate) checks: LaunchChecks,
    pub(crate) calls: Vec<String>,
    pub(crate) pushed: BTreeMap<String, String>,
    pub(crate) workspace: BTreeMap<String, BTreeMap<String, String>>,
    pub(crate) revisions: BTreeMap<String, BTreeMap<String, String>>,
    pub(crate) active_revision: Option<String>,
    pub(crate) managed_running: bool,
    pub(crate) unrelated_running: bool,
    pub(crate) url: Option<String>,
}

impl FakeVm {
    pub(crate) fn new(kind: EntryKind) -> Self {
        Self {
            checks: LaunchChecks {
                entry_kind: kind,
                ..LaunchChecks::default()
            },
            unrelated_running: true,
            ..Self::default()
        }
    }

    fn push_workspace(&mut self, revision: &str, files: &[Value]) {
        let mut snapshot = BTreeMap::new();
        for file in files {
            if let Some(path) = file.get("path").and_then(|v| v.as_str()) {
                let content = file
                    .get("content")
                    .and_then(|v| v.as_array())
                    .map(|bytes| {
                        bytes
                            .iter()
                            .filter_map(|b| b.as_u64().map(|n| n as u8))
                            .collect::<Vec<u8>>()
                    })
                    .map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
                    .unwrap_or_default();
                snapshot.insert(path.to_string(), content);
            }
        }
        self.workspace.insert(revision.to_string(), snapshot.clone());
        self.revisions.insert(revision.to_string(), snapshot);
        self.active_revision = Some(revision.to_string());
        self.checks.entry_present = true;
    }

    pub(crate) fn launch_with_fallback(
        &mut self,
        revision: &str,
        files: &[Value],
        fallback_would_pass: bool,
    ) -> Result<String, (&'static str, &'static str)> {
        let resolved = resolve_web_entry(files);
        let kind = if resolved.is_python {
            EntryKind::Python
        } else if resolved.needs_static_fallback {
            EntryKind::Static
        } else {
            EntryKind::Node
        };
        self.checks.entry_kind = kind;
        self.checks.fallback_used = resolved.needs_static_fallback;
        self.checks.entry_present = if resolved.needs_static_fallback {
            true
        } else {
            files.iter().any(|f| {
                f.get("path").and_then(|v| v.as_str()) == Some(resolved.entry.as_str())
            })
        };
        self.push_workspace(revision, files);
        if resolved.needs_static_fallback {
            self.pushed
                .insert("/opt/vibe/generated-static.cjs".to_string(), "static".to_string());
            self.calls.push("push static server outside app".to_string());
        }
        if !self.checks.port_free {
            self.calls.push("port-free failed".to_string());
            return self.finish_failed(revision);
        }
        self.calls.push("systemctl start vibe-app.service".to_string());
        self.checks.service_started = true;
        self.managed_running = true;
        if self.checks.http_probe == ProbeOutcome::Failed && fallback_would_pass && kind.is_runtime() {
            // Historical bug reproduction: the old path pushed a generated
            // fallback and reported success. The current decision table must
            // reject any runtime fallback even when the fallback would answer.
            self.checks.fallback_used = true;
            self.checks.http_probe = ProbeOutcome::Passed;
            self.checks.preview_probe = ProbeOutcome::Passed;
        }
        match evaluate_launch(&self.checks) {
            LaunchDecision::Ready => {
                self.calls.push("attach preview proxy".to_string());
                self.calls.push("probe host preview".to_string());
                let url = format!("http://localhost:{}", 31000 + revision.len());
                self.url = Some(url.clone());
                Ok(url)
            }
            LaunchDecision::Failed { phase, reason } => {
                self.cleanup_failed_attempt(revision);
                let _ = (phase, reason);
                Err((phase, reason))
            }
        }
    }

    fn finish_failed(
        &mut self,
        revision: &str,
    ) -> Result<String, (&'static str, &'static str)> {
        match evaluate_launch(&self.checks) {
            LaunchDecision::Ready => Ok(String::new()),
            LaunchDecision::Failed { phase, reason } => {
                self.cleanup_failed_attempt(revision);
                Err((phase, reason))
            }
        }
    }

    pub(crate) fn cleanup_failed_attempt(&mut self, revision: &str) {
        self.calls.push("stop managed vibe-app.service".to_string());
        self.managed_running = false;
        self.calls.push(format!("remove revision {revision}"));
        self.revisions.remove(revision);
        if self.active_revision.as_deref() == Some(revision) {
            self.active_revision = None;
        }
        self.checks.service_active = false;
        self.url = None;
        self.calls.push("preserve workspace".to_string());
        // Unrelated services are never touched by failure cleanup.
        assert!(self.unrelated_running);
    }
}

pub(crate) struct ChildGuard(pub(crate) Child);

impl ChildGuard {
    pub(crate) fn kill(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

impl Drop for ChildGuard {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

pub(crate) fn free_port() -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0")
        .unwrap_or_else(|error| panic!("bind ephemeral port: {error}"));
    listener
        .local_addr()
        .map(|address| address.port())
        .unwrap_or(0)
}

pub(crate) fn temp_dir(name: &str) -> PathBuf {
    let root = std::env::temp_dir().join(format!(
        "vibe-4466-{name}-{}-{}",
        std::process::id(),
        free_port()
    ));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root)
        .unwrap_or_else(|error| panic!("create temp dir {}: {error}", root.display()));
    root
}

pub(crate) fn write(path: &Path, content: &str) {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .unwrap_or_else(|error| panic!("create {}: {error}", parent.display()));
    }
    std::fs::write(path, content)
        .unwrap_or_else(|error| panic!("write {}: {error}", path.display()));
}

pub(crate) fn run_probe(
    interpreter: &str,
    script: &Path,
    mode: &str,
    port: u16,
) -> std::process::ExitStatus {
    Command::new(interpreter)
        .arg(script)
        .arg(mode)
        .arg(port.to_string())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .unwrap_or_else(|error| panic!("run {interpreter} probe: {error}"))
}

pub(crate) fn spawn_app(
    interpreter: &str,
    app: &Path,
    port: u16,
) -> ChildGuard {
    let child = Command::new(interpreter)
        .arg(app)
        .env("PORT", port.to_string())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap_or_else(|error| panic!("spawn {interpreter} {}: {error}", app.display()));
    ChildGuard(child)
}

pub(crate) fn http_marker(port: u16) -> String {
    let address = std::net::SocketAddr::from(([127, 0, 0, 1], port));
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        if let Ok(mut stream) = TcpStream::connect_timeout(&address, Duration::from_millis(250)) {
            let _ = stream.set_read_timeout(Some(Duration::from_secs(1)));
            let _ = stream.write_all(
                b"GET / HTTP/1.0\r\nHost: 127.0.0.1\r\nConnection: close\r\n\r\n",
            );
            let mut body = String::new();
            let _ = stream.read_to_string(&mut body);
            if let Some((_, payload)) = body.split_once("\r\n\r\n") {
                return payload.trim().to_string();
            }
        }
        if Instant::now() >= deadline {
            panic!("no HTTP response on port {port}");
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

pub(crate) fn wait_for_port_free(script: &Path, interpreter: &str, port: u16) {
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        if run_probe(interpreter, script, "port-free", port).success() {
            return;
        }
        if Instant::now() >= deadline {
            panic!("port {port} stayed occupied");
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}
