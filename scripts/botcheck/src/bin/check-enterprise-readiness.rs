//! Consolidated offline enterprise-readiness verification (#3557).
//! Runs each registered offline gate from the repository root and fails when
//! any gate fails or times out. Usage:
//!     check-enterprise-readiness
//!     check-enterprise-readiness --list
//!     check-enterprise-readiness --only basic-surface
//!     check-enterprise-readiness --self-test
//! Exit codes: 0 every gate passed, 1 a gate failed or timed out, 2 usage error.

use std::env;
use std::io::Read;
use std::path::Path;
use std::process::{Command, ExitCode, ExitStatus, Stdio};
use std::thread;
use std::time::{Duration, Instant};

#[derive(Clone, Copy)]
struct Gate {
    id: &'static str,
    title: &'static str,
    command: &'static [&'static str],
    timeout: u64,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Status { Pass, Fail, Timeout }

impl Status {
    fn label(self) -> &'static str {
        match self { Status::Pass => "PASS", Status::Fail => "FAIL", Status::Timeout => "TIMEOUT" }
    }
}

struct GateResult {
    gate: Gate,
    status: Status,
    elapsed: Duration,
    detail: String,
}

const GATES: &[Gate] = &[
    Gate { id: "basic-surface", title: "Every advertised BASIC form has a handler", timeout: 600,
        command: &["cargo", "run", "--locked", "--quiet", "--manifest-path", "scripts/botcheck/Cargo.toml", "--no-default-features", "--features", "tools", "--bin", "check-basic-surface"] },
    Gate { id: "basic-bindings", title: "Every advertised BASIC spelling has a verified binding", timeout: 600,
        command: &["cargo", "run", "--locked", "--quiet", "--manifest-path", "scripts/botcheck/Cargo.toml", "--no-default-features", "--features", "tools", "--bin", "check-basic-bindings"] },
    Gate { id: "basic-reference", title: "The generated BASIC reference matches the source registrations", timeout: 600,
        command: &["cargo", "run", "--locked", "--quiet", "--manifest-path", "scripts/botcheck/Cargo.toml", "--no-default-features", "--features", "tools,audit", "--bin", "content-tools", "--", "gen_basic_reference", "--check"] },
    Gate { id: "security-exceptions", title: "Every automated security exception is owned, scoped and unexpired", timeout: 600,
        command: &["cargo", "run", "--locked", "--quiet", "--manifest-path", "scripts/botcheck/Cargo.toml", "--no-default-features", "--features", "tools", "--bin", "check-security-exceptions"] },
    Gate { id: "change-trace", title: "Production request -> deploy -> rollback provenance is intact", timeout: 600,
        command: &["cargo", "run", "--locked", "--quiet", "--manifest-path", "scripts/botcheck/Cargo.toml", "--no-default-features", "--features", "tools", "--bin", "check-production-change-trace-audit"] },
    Gate { id: "record-retention", title: "Primary, copy and derived records are bounded and disposed", timeout: 600,
        command: &["cargo", "run", "--locked", "--quiet", "--manifest-path", "scripts/botcheck/Cargo.toml", "--no-default-features", "--features", "tools", "--bin", "check-record-retention-audit"] },
    Gate { id: "mobile-budget", title: "Suite mobile debt stays within the checked-in ratchet", timeout: 600,
        command: &["cargo", "run", "--locked", "--quiet", "--manifest-path", "scripts/botcheck/Cargo.toml", "--no-default-features", "--features", "tools", "--bin", "check-mobile-budget", "--", "--check"] },
    Gate { id: "botbook-guards", title: "BotBook chapters, links, versions and ports are traceable", timeout: 600,
        command: &["cargo", "run", "--locked", "--quiet", "--manifest-path", "scripts/botcheck/Cargo.toml", "--no-default-features", "--features", "tools", "--bin", "botbook-tools", "--", "botbook_guards", "--check"] },
    Gate { id: "i18n", title: "Locale catalogs and the keys the UI asks for are consistent", timeout: 600,
        command: &["bash", "scripts/check-i18n.sh"] },
];

fn command_for(gate: &Gate) -> Vec<String> {
    gate.command.iter().map(|part| (*part).to_string()).collect()
}

fn read_all<R: Read>(stream: Option<R>) -> Vec<u8> {
    let Some(mut reader) = stream else { return Vec::new(); };
    let mut bytes = Vec::new();
    let _ = reader.read_to_end(&mut bytes);
    bytes
}

fn output(stdout: Vec<u8>, stderr: Vec<u8>) -> String {
    let mut parts = Vec::new();
    for stream in [stdout, stderr] {
        let text = String::from_utf8_lossy(&stream);
        let trimmed = text.trim();
        if !trimmed.is_empty() { parts.push(trimmed.to_string()); }
    }
    parts.join("\n")
}

fn status_code(status: &ExitStatus) -> String {
    if let Some(code) = status.code() { return code.to_string(); }
    #[cfg(unix)]
    {
        use std::os::unix::process::ExitStatusExt;
        if let Some(signal) = status.signal() { return format!("-{signal}"); }
    }
    "signal".to_string()
}

fn run_gate(gate: Gate) -> GateResult {
    let started = Instant::now();
    let command = command_for(&gate);
    let Some((program, args)) = command.split_first() else {
        return GateResult { gate, status: Status::Fail, elapsed: started.elapsed(), detail: "could not execute: empty command".to_string() };
    };
    let spawned = Command::new(program.as_str())
        .args(args)
        .current_dir(Path::new(env!("CARGO_MANIFEST_DIR")).join("../.."))
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn();
    let mut child = match spawned {
        Ok(child) => child,
        Err(error) => {
            return GateResult {
                gate, status: Status::Fail, elapsed: started.elapsed(),
                detail: format!("could not execute: {error}"),
            };
        }
    };
    let stdout_handle = {
        let stream = child.stdout.take();
        thread::spawn(move || read_all(stream))
    };
    let stderr_handle = {
        let stream = child.stderr.take();
        thread::spawn(move || read_all(stream))
    };
    let mut status: Option<ExitStatus> = None;
    let mut timed_out = false;
    let mut wait_error: Option<String> = None;
    let deadline = Duration::from_secs(gate.timeout);
    loop {
        match child.try_wait() {
            Ok(Some(done)) => { status = Some(done); break; }
            Ok(None) => {
                if started.elapsed() >= deadline {
                    let _ = child.kill();
                    let _ = child.wait();
                    timed_out = true;
                    break;
                }
                thread::sleep(Duration::from_millis(10));
            }
            Err(error) => {
                let _ = child.kill();
                let _ = child.wait();
                wait_error = Some(error.to_string());
                break;
            }
        }
    }
    let stdout = match stdout_handle.join() { Ok(bytes) => bytes, Err(_) => Vec::new() };
    let stderr = match stderr_handle.join() { Ok(bytes) => bytes, Err(_) => Vec::new() };
    let elapsed = started.elapsed();
    let rendered = output(stdout, stderr);
    if timed_out {
        let mut detail = format!("exceeded {}s", gate.timeout);
        if !rendered.is_empty() { detail = format!("{detail}\n{rendered}"); }
        return GateResult { gate, status: Status::Timeout, elapsed, detail };
    }
    if let Some(error) = wait_error {
        return GateResult { gate, status: Status::Fail, elapsed, detail: format!("could not execute: {error}") };
    }
    let Some(status) = status else {
        return GateResult { gate, status: Status::Fail, elapsed, detail: "could not execute: no exit status".to_string() };
    };
    if status.success() {
        return GateResult { gate, status: Status::Pass, elapsed, detail: rendered };
    }
    let mut detail = format!("exit {}", status_code(&status));
    if !rendered.is_empty() { detail = format!("{detail}\n{rendered}"); }
    GateResult { gate, status: Status::Fail, elapsed, detail }
}

fn clip(text: &str, limit: usize) -> String {
    let trimmed = text.trim();
    let total = trimmed.chars().count();
    if total <= limit { trimmed.to_string() } else {
        let tail: String = trimmed.chars().skip(total - limit).collect();
        format!("…\n{tail}")
    }
}

fn indent(text: &str, prefix: &str) -> String {
    text.lines().map(|line| format!("{prefix}{line}")).collect::<Vec<_>>().join("\n")
}

fn run_gates(gates: &[Gate]) -> Vec<GateResult> {
    let mut results = Vec::new();
    for gate in gates {
        let result = run_gate(*gate);
        println!("{:<7} {} ({:.1}s) — {}", result.status.label(), gate.id, result.elapsed.as_secs_f64(), gate.title);
        if !result.detail.is_empty() { println!("{}", indent(&clip(&result.detail, 4000), "        ")); }
        results.push(result);
    }
    results
}

fn exit_code(results: &[GateResult]) -> i32 {
    if results.iter().all(|result| result.status == Status::Pass) { 0 } else { 1 }
}

fn summarize(results: &[GateResult]) -> i32 {
    let failed: Vec<&GateResult> = results.iter().filter(|result| result.status != Status::Pass).collect();
    let total = results.len();
    if failed.is_empty() {
        println!("\nRESULT: PASS ({total}/{total} gate(s)) — offline evidence only");
        return 0;
    }
    println!("\nRESULT: FAIL ({}/{} passed)", total - failed.len(), total);
    for result in &failed { println!("  {} {}", result.status.label(), result.gate.id); }
    println!("Live UAT, deployment and hardware evidence are not claimed by this runner.");
    1
}

fn self_test() -> i32 {
    let passed = Gate { id: "self-pass", title: "injected pass", timeout: 600, command: &["sh", "-c", "printf ok"] };
    let failed = Gate { id: "self-fail", title: "injected failure", timeout: 600,
        command: &["sh", "-c", "printf 'injected failure\\n'; exit 7"] };
    let results = vec![run_gate(passed), run_gate(failed)];
    let mut problems: Vec<&str> = Vec::new();
    let first = results.first();
    let second = results.get(1);
    if first.map(|r| r.status) != Some(Status::Pass) {
        problems.push("self-test: a successful command did not pass");
    }
    if second.map(|r| r.status) != Some(Status::Fail) || !second.map(|r| r.detail.contains("exit 7")).unwrap_or(false) {
        problems.push("self-test: a failing command was not reported with its exit code");
    }
    if exit_code(&results) != 1 { problems.push("self-test: the summary accepted a failed gate"); }
    if problems.is_empty() {
        println!("self-test: OK");
        0
    } else {
        for problem in problems { println!("{problem}"); }
        1
    }
}

fn usage() -> &'static str {
    "usage: check-enterprise-readiness [-h] [--list] [--only ID] [--self-test]\n"
}

fn usage_error(message: &str) -> ExitCode {
    eprint!("{}", usage());
    eprintln!("check-enterprise-readiness: error: {message}");
    ExitCode::from(2)
}

fn main() -> ExitCode {
    let mut list_flag = false;
    let mut self_test_flag = false;
    let mut only: Vec<String> = Vec::new();
    let mut args = env::args().skip(1);
    while let Some(arg) = args.next() {
        if arg == "-h" || arg == "--help" {
            print!("{}", usage());
            println!("\nConsolidated offline enterprise-readiness verification (#3557).\n\noptions:\n  -h, --help     show this help message and exit\n  --list         list the registered gates\n  --only ID      run only this gate; repeat to select more than one\n  --self-test    inject a failure and assert exit 1");
            return ExitCode::SUCCESS;
        } else if arg == "--list" { list_flag = true;
        } else if arg == "--self-test" { self_test_flag = true;
        } else if arg == "--only" {
            match args.next() {
                Some(value) => only.push(value),
                None => return usage_error("argument --only: expected one argument"),
            }
        } else if let Some(value) = arg.strip_prefix("--only=") { only.push(value.to_string());
        } else { return usage_error(&format!("unrecognized arguments: {arg}")); }
    }
    if self_test_flag { return if self_test() == 0 { ExitCode::SUCCESS } else { ExitCode::FAILURE }; }
    if list_flag {
        for gate in GATES { println!("{:<20} {}", gate.id, gate.title); }
        return ExitCode::SUCCESS;
    }
    let selected: Vec<Gate> = if only.is_empty() { GATES.to_vec() } else {
        let mut chosen: Vec<Gate> = Vec::new();
        for identifier in &only {
            let Some(gate) = GATES.iter().find(|gate| gate.id == identifier.as_str()) else {
                return usage_error(&format!("unknown gate: {identifier}"));
            };
            if !chosen.iter().any(|existing| existing.id == gate.id) { chosen.push(*gate); }
        }
        chosen
    };
    println!("enterprise-readiness: {} offline gate(s) (#3557)", selected.len());
    let results = run_gates(&selected);
    if summarize(&results) == 0 { ExitCode::SUCCESS } else { ExitCode::FAILURE }
}

