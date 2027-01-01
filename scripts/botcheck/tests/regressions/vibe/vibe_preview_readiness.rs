//! Offline Rust botcheck regression for issue #4466:
//! Vibe app readiness must keep the declared runtime entry, never count the
//! generated static fallback as a working runtime, require concrete HTTP
//! readiness through the host preview before opening a URL, propagate bounded
//! failure reasons, clean up only attempt-exclusive state and preserve
//! unrelated services. Provider doubles cover the five-case matrix and a real
//! disposable Node/Python run exercises delayed start, crashing entry, stale
//! listener replacement and a changed response marker after edit + rerun.

#![cfg(any(
    feature = "runner",
    feature = "site",
    feature = "tools",
    feature = "audit"
))]

use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitStatus;

#[path = "../../../../../botserver/crates/botvibe/src/vm_incus/run_readiness.rs"]
mod run_readiness;
#[path = "../../../../../botserver/crates/botvibe/src/vm_incus/probe_scripts.rs"]
mod probe_scripts;
#[path = "../../../../../botserver/crates/botvibe/src/vm_incus/web_entry.rs"]
mod web_entry;
#[path = "../vibe/vibe_preview_readiness_support/mod.rs"]
mod support;

use run_readiness::{
    evaluate_launch, EntryKind, LaunchChecks, LaunchDecision, ProbeOutcome, ENTRY_MISSING_REASON,
    HTTP_DEADLINE_REASON, PORT_BUSY_REASON, PREVIEW_UNREACHABLE_REASON, RUNTIME_FALLBACK_REASON,
    SERVICE_EXIT_REASON, SERVICE_START_REASON,
};
use serde_json::Value;
use support::{free_port, http_marker, run_probe, spawn_app, temp_dir, text_file, wait_for_port_free, write, FakeVm};
use web_entry::resolve_web_entry;

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
}

fn read_repo(relative: &str) -> String {
    let path = repo_root().join(relative);
    fs::read_to_string(&path)
        .unwrap_or_else(|error| panic!("read {}: {error}", path.display()))
}

fn contains(haystack: &str, needle: &str, label: &str) {
    assert!(
        haystack.contains(needle),
        "missing {label}: expected to find {needle:?}"
    );
}

fn node_files() -> Vec<Value> {
    vec![
        text_file("package.json", r#"{"main":"server.js","scripts":{"start":"node server.js"}}"#),
        text_file("server.js", "const marker = 'user-server-js';"),
    ]
}

fn python_files() -> Vec<Value> {
    vec![text_file("app.py", "print('user app')")]
}

fn static_files() -> Vec<Value> {
    vec![text_file("index.html", "<h1>Static</h1>")]
}

#[test]
fn provider_double_matrix_reproduces_all_five_readiness_cases() {
    // 1. Node first probe passes: returns URL, user server.js untouched, no
    // generated static server pushed.
    let mut node_ok = FakeVm::new(EntryKind::Node);
    let url = node_ok
        .launch_with_fallback("rev-node-ok", &node_files(), false)
        .unwrap_or_else(|error| panic!("node pass should succeed: {error:?}"));
    assert!(url.starts_with("http://localhost:"));
    assert_eq!(
        node_ok.revisions["rev-node-ok"]["server.js"],
        "const marker = 'user-server-js';"
    );
    assert!(!node_ok.pushed.contains_key("/opt/vibe/generated-static.cjs"));

    // 2. Node container probe fails while a fallback server would answer:
    // the runtime fallback must never count as a working runtime.
    let mut node_fallback = FakeVm::new(EntryKind::Node);
    node_fallback.checks.http_probe = ProbeOutcome::Failed;
    let failed = node_fallback
        .launch_with_fallback("rev-node-fallback", &node_files(), true)
        .err()
        .unwrap_or_else(|| panic!("runtime fallback must not succeed"));
    assert!(
        failed == ("workspace", RUNTIME_FALLBACK_REASON)
            || failed == ("readiness", HTTP_DEADLINE_REASON),
        "unexpected fallback failure: {failed:?}"
    );
    assert!(node_fallback.url.is_none());
    assert!(!node_fallback.managed_running);
    assert!(node_fallback.unrelated_running);

    // 3. Node container probe and preview both fail: no OK URL.
    let mut node_fail = FakeVm::new(EntryKind::Node);
    node_fail.checks.http_probe = ProbeOutcome::TimedOut;
    node_fail.checks.preview_probe = ProbeOutcome::Failed;
    let failed = node_fail
        .launch_with_fallback("rev-node-fail", &node_files(), false)
        .err()
        .unwrap_or_else(|| panic!("node failure must not return a URL"));
    assert_eq!(failed, ("readiness", HTTP_DEADLINE_REASON));
    assert!(node_fail.url.is_none());

    // 4. Python probe fails: declared python entry stays intact, failure is
    // bounded, and no preview URL is returned.
    let mut python_fail = FakeVm::new(EntryKind::Python);
    python_fail.checks.http_probe = ProbeOutcome::Failed;
    let failed = python_fail
        .launch_with_fallback("rev-py-fail", &python_files(), false)
        .err()
        .unwrap_or_else(|| panic!("python failure must not return a URL"));
    assert_eq!(failed, ("readiness", HTTP_DEADLINE_REASON));
    assert_eq!(python_fail.workspace["rev-py-fail"]["app.py"], "print('user app')");
    assert!(python_fail.url.is_none());

    // 5. Static app probe fails: the generated static server is staged
    // outside /opt/vibe/app but a failed listener still returns an error.
    let mut static_fail = FakeVm::new(EntryKind::Static);
    static_fail.checks.http_probe = ProbeOutcome::Failed;
    let failed = static_fail
        .launch_with_fallback("rev-static-fail", &static_files(), false)
        .err()
        .unwrap_or_else(|| panic!("static failure must not return a URL"));
    assert_eq!(failed, ("readiness", HTTP_DEADLINE_REASON));
    assert!(static_fail.url.is_none());

    // 5b. Runtime service exit/start failure: a managed process that dies
    // during startup is tagged app_process, cleans up only the attempt and
    // preserves an unrelated service so a retry can succeed.
    let mut node_exit = FakeVm::new(EntryKind::Node);
    node_exit.checks.http_probe = ProbeOutcome::Exited;
    let failed = node_exit
        .launch_with_fallback("rev-node-exit", &node_files(), false)
        .err()
        .unwrap_or_else(|| panic!("exited service must not return a URL"));
    assert_eq!(failed, ("app_process", SERVICE_EXIT_REASON));
    assert!(node_exit.url.is_none());
    assert!(!node_exit.managed_running, "failed service is stopped");
    assert!(node_exit.unrelated_running, "unrelated service is preserved");
    assert!(!node_exit.revisions.contains_key("rev-node-exit"));
    assert!(node_exit.calls.contains(&"preserve workspace".to_string()));

    // Positive static control: genuinely static content is still served.
    let mut static_ok = FakeVm::new(EntryKind::Static);
    assert!(static_ok
        .launch_with_fallback("rev-static-ok", &static_files(), false)
        .is_ok());
    assert!(static_ok.pushed.contains_key("/opt/vibe/generated-static.cjs"));
}

#[test]
fn readiness_gate_errors_are_specific_and_bounded() {
    let mut checks = LaunchChecks::default();
    checks.entry_present = false;
    assert_eq!(
        evaluate_launch(&checks),
        LaunchDecision::Failed { phase: "workspace", reason: ENTRY_MISSING_REASON }
    );
    let mut checks = LaunchChecks::default();
    checks.port_free = false;
    assert_eq!(
        evaluate_launch(&checks),
        LaunchDecision::Failed { phase: "readiness", reason: PORT_BUSY_REASON }
    );
    let mut checks = LaunchChecks::default();
    checks.service_started = false;
    assert_eq!(
        evaluate_launch(&checks),
        LaunchDecision::Failed { phase: "app_process", reason: SERVICE_START_REASON }
    );
    let mut checks = LaunchChecks::default();
    checks.service_active = false;
    assert_eq!(
        evaluate_launch(&checks),
        LaunchDecision::Failed { phase: "app_process", reason: SERVICE_EXIT_REASON }
    );
    let mut checks = LaunchChecks::default();
    checks.preview_probe = ProbeOutcome::Failed;
    assert_eq!(
        evaluate_launch(&checks),
        LaunchDecision::Failed { phase: "preview", reason: PREVIEW_UNREACHABLE_REASON }
    );
    for reason in [
        ENTRY_MISSING_REASON,
        PORT_BUSY_REASON,
        SERVICE_START_REASON,
        SERVICE_EXIT_REASON,
        HTTP_DEADLINE_REASON,
        PREVIEW_UNREACHABLE_REASON,
    ] {
        assert!(reason.len() <= 200, "reason must stay bounded: {reason}");
        assert!(!reason.contains('\n'), "reason must stay one line: {reason}");
    }
}

#[test]
fn failed_launch_cleanup_preserves_workspace_and_unrelated_services_and_allows_retry() {
    let mut vm = FakeVm::new(EntryKind::Node);
    vm.checks.http_probe = ProbeOutcome::Failed;
    assert!(vm.launch_with_fallback("rev-bad", &node_files(), false).is_err());
    assert!(!vm.managed_running, "managed service stopped after failure");
    assert!(vm.unrelated_running, "unrelated service was not stopped");
    assert!(!vm.revisions.contains_key("rev-bad"), "attempt revision removed");
    assert!(vm.calls.contains(&"preserve workspace".to_string()));

    // Clean retry after the fault is fixed.
    let mut retry = FakeVm::new(EntryKind::Node);
    retry.unrelated_running = true;
    let url = retry
        .launch_with_fallback("rev-good", &node_files(), false)
        .unwrap_or_else(|error| panic!("clean retry failed: {error:?}"));
    assert!(url.starts_with("http://localhost:"));
    assert_eq!(retry.active_revision.as_deref(), Some("rev-good"));
    assert!(retry.unrelated_running);
    assert_eq!(
        retry.revisions["rev-good"]["server.js"],
        "const marker = 'user-server-js';"
    );

    let deploy = read_repo("botserver/crates/botvibe/src/vm_incus/run_deploy.rs");
    let rollback = read_repo("botserver/crates/botvibe/src/vm_incus/run_rollback.rs");
    let preview = read_repo("botserver/crates/botvibe/src/projects_api/workspace_preview.rs");
    let ops_preview = read_repo("botserver/crates/botvibe/src/ops_api.rs");
    let run_tier = read_repo("botserver/crates/botvibe/src/projects_api/workspace_run_tier.rs");
    let run_health = read_repo("botserver/crates/botvibe/src/vm_incus/run_health.rs");
    let shared_ui = read_repo("botui/ui/suite/vibe/vibe-shell/toolbar/01_shared.js");
    let status_ui = read_repo("botui/ui/suite/vibe/vibe-shell/toolbar/04_status.js");

    let attach = deploy
        .find("self.attach_run_proxy_device(name, host_port)")
        .unwrap_or_else(|| panic!("proxy attach missing"));
    let probe = deploy
        .find("Self::probe_host_preview(host_port)")
        .unwrap_or_else(|| panic!("host preview probe missing"));
    let success = deploy
        .find("Ok(DevRunSuccess {")
        .unwrap_or_else(|| panic!("success return missing"));
    assert!(attach < probe && probe < success, "preview must be probed before success");
    for needle in [
        "super::run_readiness::PORT_BUSY_REASON",
        "super::run_readiness::HTTP_DEADLINE_REASON",
        "super::run_readiness::SERVICE_EXIT_REASON",
        "super::run_readiness::PREVIEW_UNREACHABLE_REASON",
        "rollback_run_revision(name, &previous, &attempted, start_attempted)",
        "cleanup_run_attempt(name, &attempted, &deps, proxy_created, host_port)",
    ] {
        contains(&deploy, needle, "run_deploy readiness/recovery contract");
    }
    contains(&rollback, "\"systemctl\"", "rollback uses systemctl");
    contains(&rollback, "\"vibe-app.service\"", "rollback targets managed service only");
    for unrelated in ["nginx", "caddy", "postgres", "redis"] {
        assert!(
            !rollback.contains(unrelated),
            "failure cleanup must not stop unrelated service {unrelated}"
        );
    }
    contains(&rollback, "/opt/vibe/revisions/{new_revision}", "cleanup removes attempt revision only");
    contains(&rollback, "if proxy_created", "failed attempts clean up only proxies created by that attempt");
    contains(&rollback, "remove_run_proxy_device_if_matches(name, host_port)", "proxy cleanup is scoped to the attempted host port");
    contains(&deploy, "value == expected_listen", "proxy cleanup verifies the current listen setting");
    contains(&deploy, "value == \"tcp:127.0.0.1:3000\"", "proxy cleanup verifies the current destination");
    assert!(
        !rollback.contains("remove_dir_all"),
        "container cleanup must not delete the host workspace"
    );
    contains(&run_tier, "\"success\": false,", "Run failure response is not success");
    contains(&run_tier, "\"phase\": phase,", "Run failure carries phase");
    contains(&run_tier, "\"error\": safe,", "Run failure carries sanitized reason");
    contains(
        &deploy,
        "/opt/vibe/generated-static.cjs",
        "generated static server stays outside the app directory",
    );
    contains(
        &deploy,
        "if resolved.needs_static_fallback {",
        "static fallback is pushed only for genuinely static content",
    );
    contains(
        &run_health,
        "pub(crate) fn probe_host_preview(host_port: u16) -> Result<(), String>",
        "host preview probe exists",
    );
    for needle in [
        "GET / HTTP/1.0\\r\\nHost: 127.0.0.1\\r\\nConnection: close\\r\\n\\r\\n",
        "200..500",
        "preview returned no HTTP status",
        "preview closed without a response",
    ] {
        contains(&run_health, needle, "host preview probe requires an HTTP response");
    }
    contains(&preview, "StatusCode::BAD_GATEWAY", "Browser preview fails when service is unreachable");
    contains(&ops_preview, "Ok(report) if !report.ok", "ops preview rejects an unsuccessful VM probe");
    contains(&ops_preview, "StatusCode::BAD_GATEWAY", "ops preview exposes probe failure to callers");
    contains(&ops_preview, "\"success\": false", "ops preview never reports a failed probe as success");
    contains(&shared_ui, "function runFailureText(projectName, error)", "shared Vibe run failure text");
    contains(&shared_ui, "error && error.phase", "Vibe failure text uses the failure phase");
    contains(&status_ui, "error.phase = (data && data.phase) || (data && data.success ? \"preview\" : \"provision\");", "Browser/Vibe distinguish missing success preview URLs from provision failures");
}

#[test]
fn preview_probe_rejects_dead_listener_before_returning_url() {
    let port = free_port();
    let mut checks = LaunchChecks {
        entry_kind: EntryKind::Node,
        ..LaunchChecks::default()
    };
    checks.preview_probe = ProbeOutcome::Failed;
    assert!(matches!(
        evaluate_launch(&checks),
        LaunchDecision::Failed { phase: "preview", .. }
    ));
    // Sanity: the ephemeral port has no listener while no app is running.
    assert!(std::net::TcpStream::connect_timeout(
        &std::net::SocketAddr::from(([127, 0, 0, 1], port)),
        std::time::Duration::from_millis(100)
    )
    .is_err());
}

fn assert_probe(interpreter: &str, script: &Path, mode: &str, port: u16) -> ExitStatus {
    run_probe(interpreter, script, mode, port)
}

const NODE_APP_ONE: &str = r#"'use strict';
const http = require('http');
const port = Number(process.env.PORT);
setTimeout(() => {
  http.createServer((req, res) => {
    res.writeHead(200, {'Content-Type': 'text/plain'});
    res.end('node-marker-one');
  }).listen(port, '127.0.0.1');
}, 700);
"#;

const NODE_APP_TWO: &str = r#"'use strict';
const http = require('http');
const port = Number(process.env.PORT);
http.createServer((req, res) => {
  res.writeHead(200, {'Content-Type': 'text/plain'});
  res.end('node-marker-two');
}).listen(port, '127.0.0.1');
"#;

const NODE_CRASH: &str = r#"'use strict';
process.exit(1);
"#;

const PY_APP: &str = r#"import os, time
from http.server import BaseHTTPRequestHandler, HTTPServer

MARKER = __MARKER__
PORT = int(os.environ["PORT"])

class Handler(BaseHTTPRequestHandler):
    def do_GET(self):
        self.send_response(200)
        self.send_header("Content-Type", "text/plain")
        self.end_headers()
        self.wfile.write(MARKER.encode())
    def log_message(self, *args):
        pass

time.sleep(0.7)
HTTPServer(("127.0.0.1", PORT), Handler).serve_forever()
"#;

const PY_CRASH: &str = r#"import sys
sys.exit(1)
"#;

#[test]
fn real_disposable_node_integration_covers_delay_crash_stale_and_marker_rerun() {
    let dir = temp_dir("node");
    let probe = dir.join("health_probe.js");
    write(&probe, probe_scripts::HEALTH_PROBE_JS);
    let app = dir.join("app.js");
    write(&app, NODE_APP_ONE);
    let port = free_port();

    // Delayed start: the probe waits for the listener instead of failing on
    // the first immediate check.
    assert!(assert_probe("node", &probe, "port-free", port).success());
    let mut first = spawn_app("node", &app, port);
    assert!(
        assert_probe("node", &probe, "5", port).success(),
        "delayed Node start must become ready"
    );
    assert_eq!(http_marker(port), "node-marker-one");

    // Stale previous process: the occupied port fails the port-free gate, so
    // a rerun cannot report success against the old listener.
    assert!(
        !assert_probe("node", &probe, "port-free", port).success(),
        "stale listener must fail port-free gate"
    );

    // Stop/start survival: the same workspace and marker answer after an
    // explicit stop and a clean start on the same port.
    first.kill();
    wait_for_port_free(&probe, "node", port);
    let mut restarted = spawn_app("node", &app, port);
    assert!(
        assert_probe("node", &probe, "5", port).success(),
        "Node app must restart from the retained workspace"
    );
    assert_eq!(http_marker(port), "node-marker-one");
    restarted.kill();
    wait_for_port_free(&probe, "node", port);

    // Edit + rerun: the new response marker must be served, not the old one.
    write(&app, NODE_APP_TWO);
    let second = spawn_app("node", &app, port);
    assert!(assert_probe("node", &probe, "5", port).success());
    assert_eq!(http_marker(port), "node-marker-two");
    drop(second);

    // Crashing entry: probe fails with bounded timeout, no ready state.
    write(&app, NODE_CRASH);
    let crash_port = free_port();
    let mut crashing = spawn_app("node", &app, crash_port);
    let _ = crashing.0.wait();
    assert!(!assert_probe("node", &probe, "1", crash_port).success());
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn real_disposable_python_integration_covers_delay_crash_stale_and_marker_rerun() {
    let dir = temp_dir("python");
    let probe = dir.join("health_probe.py");
    write(&probe, probe_scripts::HEALTH_PROBE_PYTHON);
    let app = dir.join("app.py");
    write(&app, &PY_APP.replace("__MARKER__", "\"py-marker-one\""));
    let port = free_port();

    assert!(assert_probe("python3", &probe, "port-free", port).success());
    let mut first = spawn_app("python3", &app, port);
    assert!(
        assert_probe("python3", &probe, "5", port).success(),
        "delayed Python start must become ready"
    );
    assert_eq!(http_marker(port), "py-marker-one");

    assert!(!assert_probe("python3", &probe, "port-free", port).success());

    // Stop/start survival: the same workspace and marker answer after an
    // explicit stop and a clean start on the same port.
    first.kill();
    wait_for_port_free(&probe, "python3", port);
    let mut restarted = spawn_app("python3", &app, port);
    assert!(
        assert_probe("python3", &probe, "5", port).success(),
        "Python app must restart from the retained workspace"
    );
    assert_eq!(http_marker(port), "py-marker-one");
    restarted.kill();
    wait_for_port_free(&probe, "python3", port);

    // Edit + rerun: the new response marker must be served, not the old one.
    write(&app, &PY_APP.replace("__MARKER__", "\"py-marker-two\""));
    let second = spawn_app("python3", &app, port);
    assert!(assert_probe("python3", &probe, "5", port).success());
    assert_eq!(http_marker(port), "py-marker-two");
    drop(second);

    write(&app, PY_CRASH);
    let crash_port = free_port();
    let mut crashing = spawn_app("python3", &app, crash_port);
    let _ = crashing.0.wait();
    assert!(!assert_probe("python3", &probe, "1", crash_port).success());
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn runtime_entry_resolution_never_marks_static_fallback_for_node_or_python() {
    let node = resolve_web_entry(&node_files());
    assert_eq!(node.entry, "server.js");
    assert!(!node.needs_static_fallback);
    let python = resolve_web_entry(&python_files());
    assert_eq!(python.entry, "app.py");
    assert!(python.is_python);
    assert!(!python.needs_static_fallback);
    let static_site = resolve_web_entry(&static_files());
    assert!(static_site.needs_static_fallback);
}
