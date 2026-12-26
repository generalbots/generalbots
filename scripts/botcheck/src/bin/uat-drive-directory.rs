//! Fresh Linux installer UAT for the local stack and authenticated Directory users.
//!
//! Usage: uat-drive-directory [--verify-logins]

use serde_json::{json, Value};
use std::collections::BTreeSet;
use std::env;
use std::fs::{self, File};
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

#[cfg(unix)]
#[path = "uat_directory/accounts.rs"]
mod accounts;

const REQUIRED: [&str; 6] = [
    "vault",
    "tables",
    "cache",
    "drive",
    "vector_db",
    "directory",
];

fn env_path(name: &str) -> Result<PathBuf, String> {
    env::var_os(name)
        .map(PathBuf::from)
        .ok_or_else(|| format!("{name} is required"))
}
fn run(command: &mut Command, context: &str) -> Result<(), String> {
    let status = command.status().map_err(|e| format!("{context}: {e}"))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("{context}: exited with {status}"))
    }
}
fn field<'a>(value: &'a toml::Value, key: &str, context: &str) -> Result<&'a str, String> {
    value
        .get(key)
        .and_then(toml::Value::as_str)
        .ok_or_else(|| format!("{context}: missing string field {key}"))
}
fn stage(cache: &Path) -> Result<(), String> {
    let manifest: toml::Value = toml::from_str(
        &fs::read_to_string("botserver/3rdparty.toml")
            .map_err(|e| format!("read botserver/3rdparty.toml: {e}"))?,
    )
    .map_err(|e| format!("parse botserver/3rdparty.toml: {e}"))?;
    let components = manifest
        .get("components")
        .ok_or("manifest missing components")?;
    let mut names: BTreeSet<&str> = REQUIRED
        .iter()
        .copied()
        .filter(|name| *name != "vault")
        .collect();
    names.extend(["openbao", "mc"]);
    for name in names {
        let package = components
            .get(name)
            .ok_or_else(|| format!("manifest missing component {name}"))?;
        let file_name = field(package, "filename", name)?;
        let url = field(package, "url", name)?;
        let expected = field(package, "sha256", name)?;
        let path = cache.join(file_name);
        if !path.exists() {
            if let Some(parent) = path.parent() {
                fs::create_dir_all(parent).map_err(|e| e.to_string())?;
            }
            run(
                Command::new("curl")
                    .args(["-fsSL", "--retry", "3", url, "-o"])
                    .arg(&path),
                &format!("download {name}"),
            )?;
        }
        let output = Command::new("sha256sum")
            .arg(&path)
            .output()
            .map_err(|e| format!("hash {name}: {e}"))?;
        if !output.status.success() {
            return Err(format!("hash {name}: sha256sum failed"));
        }
        let actual = String::from_utf8_lossy(&output.stdout)
            .split_whitespace()
            .next()
            .unwrap_or("")
            .to_owned();
        if actual != expected {
            return Err(format!("Checksum mismatch for {name}"));
        }
    }
    Ok(())
}
fn provision(stack: &Path) -> Result<(), String> {
    let log_path = stack.join("installer.log");
    let log = File::create(&log_path).map_err(|e| format!("create {}: {e}", log_path.display()))?;
    let mut child = Command::new("target/debug/botserver")
        .arg("--provision-stack")
        .stdout(Stdio::piped())
        .stderr(Stdio::from(log))
        .spawn()
        .map_err(|e| format!("start botserver provisioning: {e}"))?;
    let stdout = child.stdout.take().ok_or("botserver stdout unavailable")?;
    let mut ready = BTreeSet::new();
    for line in BufReader::new(stdout).lines() {
        let line = line.map_err(|e| format!("read provisioning output: {e}"))?;
        if let Some(payload) = line.strip_prefix("GBWIZARD:") {
            let event: Value = serde_json::from_str(payload)
                .map_err(|e| format!("invalid GBWIZARD event: {e}"))?;
            let id = event
                .get("id")
                .and_then(Value::as_str)
                .ok_or("GBWIZARD event missing id")?;
            let state = event
                .get("state")
                .and_then(Value::as_str)
                .ok_or("GBWIZARD event missing state")?;
            println!("{id} {state}");
            if state == "ready" {
                ready.insert(id.to_string());
            }
        }
    }
    let status = child
        .wait()
        .map_err(|e| format!("wait for botserver: {e}"))?;
    let missing: Vec<&str> = REQUIRED
        .iter()
        .copied()
        .filter(|name| !ready.contains(*name))
        .collect();
    if !status.success() || !missing.is_empty() {
        return Err(format!("Missing services: {missing:?}"));
    }

    let ca = stack.join("conf/drive/certs/CAs/ca.crt");
    let health = if ca.exists() {
        run(
            Command::new("curl")
                .args(["-fsS", "-m", "5", "--cacert"])
                .arg(&ca)
                .arg("https://127.0.0.1:9100/otterio/health/live"),
            "drive health check",
        )
    } else {
        run(
            Command::new("curl").args([
                "-fsS",
                "-m",
                "5",
                "http://127.0.0.1:9100/otterio/health/live",
            ]),
            "drive health check",
        )
    };
    health
}
fn random_password() -> Result<String, String> {
    let mut bytes = [0u8; 24];
    File::open("/dev/urandom")
        .and_then(|mut f| f.read_exact(&mut bytes))
        .map_err(|e| format!("secure random source: {e}"))?;
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut out = String::with_capacity(32);
    for chunk in bytes.chunks(3) {
        let a = chunk[0] as usize;
        let b = *chunk.get(1).unwrap_or(&0) as usize;
        let c = *chunk.get(2).unwrap_or(&0) as usize;
        out.push(TABLE[a >> 2] as char);
        out.push(TABLE[((a & 3) << 4) | (b >> 4)] as char);
        if chunk.len() > 1 {
            out.push(TABLE[((b & 15) << 2) | (c >> 6)] as char);
        }
        if chunk.len() > 2 {
            out.push(TABLE[c & 63] as char);
        }
    }
    out.push_str("Aa1!");
    Ok(out)
}
fn post(token: &str, path: &str, body: &Value) -> Result<Value, String> {
    let data = serde_json::to_string(body).map_err(|e| e.to_string())?;
    // Keep the admin credential and generated login password off argv.
    if token.chars().any(char::is_control) {
        return Err("invalid directory token".into());
    }
    let mut child = Command::new("curl")
        .args([
            "-q",
            "--config",
            "-",
            "--noproxy",
            "*",
            "-sS",
            "--max-time",
            "15",
            "-H",
            "Content-Type: application/json",
            "-w",
            "\n%{http_code}",
        ])
        .arg(format!("http://localhost:8300/v2/{path}"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .map_err(|e| format!("POST {path}: {e}"))?;
    let quote = |value: &str| value.replace('\\', "\\\\").replace('"', "\\\"");
    {
        let mut input = child.stdin.take().ok_or("cannot write curl config")?;
        writeln!(
            input,
            "header = \"Authorization: Bearer {}\"\ndata = \"{}\"",
            quote(token),
            quote(&data)
        )
        .map_err(|e| format!("POST {path}: {e}"))?;
    }
    let output = child
        .wait_with_output()
        .map_err(|e| format!("POST {path}: {e}"))?;
    if !output.status.success() {
        return Err(format!("POST {path}: curl failed with {}", output.status));
    }
    let response = String::from_utf8_lossy(&output.stdout);
    let (body_text, status) = response
        .rsplit_once('\n')
        .ok_or_else(|| format!("POST {path}: missing HTTP status"))?;
    let status: u16 = status
        .trim()
        .parse()
        .map_err(|e| format!("POST {path}: invalid HTTP status: {e}"))?;
    println!("{path} {status}");
    if !(200..300).contains(&status) {
        return Err(format!("POST {path}: HTTP {status}"));
    }
    serde_json::from_str(body_text).map_err(|e| format!("POST {path}: invalid JSON: {e}"))
}
#[cfg(not(unix))]
fn verify_logins(_stack: &Path) -> Result<(), String> {
    Err("Local Directory UAT requires a Unix host".into())
}

#[cfg(unix)]
fn verify_logins(stack: &Path) -> Result<(), String> {
    let token = fs::read_to_string(stack.join("conf/directory/admin-pat.txt"))
        .map_err(|e| format!("read Directory admin PAT: {e}"))?
        .trim()
        .to_string();
    if token.is_empty() {
        return Err("Directory admin PAT is empty".into());
    }
    let mut users = BTreeSet::new();
    let mut sessions = BTreeSet::new();
    let cache = accounts::private_cache(stack)?;
    let lock = File::open(&cache).map_err(|e| e.to_string())?;
    lock.try_lock()
        .map_err(|_| "Another UAT account setup is running")?;
    for name in ["Alice", "Bob"] {
        let user = accounts::load_or_create(&cache, name, &token)?;
        let password = field_string(&user, "password")?;
        let user_id = user
            .get("userId")
            .and_then(Value::as_str)
            .ok_or("user response missing userId")?
            .to_string();
        users.insert(user_id.clone());
        let session = post(
            &token,
            "sessions",
            &json!({
                "checks": {"user": {"userId": user_id}, "password": {"password": password}}
            }),
        )?;
        let session_id = session
            .get("sessionId")
            .and_then(Value::as_str)
            .ok_or("session response missing sessionId")?;
        sessions.insert(session_id.to_string());
    }
    if users.len() != 2
        || sessions.len() != 2
        || users.iter().chain(sessions.iter()).any(String::is_empty)
    {
        return Err("Expected two users and distinct sessions".into());
    }
    println!("PASS: two authenticated Directory users");
    Ok(())
}
fn field_string<'a>(value: &'a Value, key: &str) -> Result<&'a str, String> {
    value
        .get(key)
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| format!("Missing UAT account field {key}"))
}
fn main_result() -> Result<(), String> {
    let args: Vec<String> = env::args().skip(1).collect();
    let verify_only = match args.as_slice() {
        [] => false,
        [arg] if arg == "--verify-logins" => true,
        _ => return Err("usage: uat-drive-directory [--verify-logins]".into()),
    };
    let stack = env_path("BOTSERVER_STACK_PATH")?;
    if verify_only {
        return verify_logins(&stack);
    }
    let cache = env_path("BOTSERVER_INSTALLERS_PATH")?;
    if stack.join("bin").exists() || stack.join("data").exists() {
        return Err("Requires an unused stack directory".into());
    }
    stage(&cache)?;
    provision(&stack)?;
    verify_logins(&stack)
}
fn main() {
    if let Err(error) = main_result() {
        eprintln!("uat-drive-directory: {error}");
        std::process::exit(1);
    }
}
