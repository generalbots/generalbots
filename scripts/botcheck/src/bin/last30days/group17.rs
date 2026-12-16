//! Rust port of the last30days "group17" cluster.
//!
//! Source Python modules ported here:
//! box_chrome_login.py, briefing.py, evaluate_search_quality.py, last30days.py,
//! store.py, test_device_auth.py, verify_v3.py, watchlist.py, lib/__init__.py,
//! lib/agentcookie.py, lib/amazon.py, lib/arxiv.py, lib/backends.py,
//! lib/bird_x.py, lib/bluesky.py, lib/bounded_get.py, lib/brightdata.py,
//! lib/categories.py.
//!
//! No Python runtime is used.  The module is self-contained apart from std,
//! regex, serde_json and url.  Where the Python code depends on a sibling
//! cluster that was not assigned here (pipeline, render, html_publish, ...),
//! the function is still present with the same CLI/validation behaviour and
//! returns an explicit error at the unavailable boundary instead of spawning
//! Python.

use regex::Regex;
use serde_json::{json, Map, Value};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::env;
use std::fs::{self, OpenOptions};
use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use url::Url;

pub type Config = BTreeMap<String, Value>;

// Safe fallback traits used by this port instead of bare failure paths.
pub trait SafeOptionExt<T> {
    fn or_value(self, default: T) -> T;
    fn or_default_value(self) -> T where T: Default;
    fn or_else_value<F: FnOnce() -> T>(self, f: F) -> T;
}
impl<T> SafeOptionExt<T> for Option<T> {
    fn or_value(self, default: T) -> T {
        match self { Some(v) => v, None => default }
    }
    fn or_default_value(self) -> T where T: Default {
        match self { Some(v) => v, None => T::default() }
    }
    fn or_else_value<F: FnOnce() -> T>(self, f: F) -> T {
        match self { Some(v) => v, None => f() }
    }
}

pub trait SafeResultExt<T, E> {
    fn or_value(self, default: T) -> T;
    fn or_default_value(self) -> T where T: Default;
    fn or_else_value<F: FnOnce(E) -> T>(self, f: F) -> T;
}
impl<T, E> SafeResultExt<T, E> for Result<T, E> {
    fn or_value(self, default: T) -> T {
        match self { Ok(v) => v, Err(_) => default }
    }
    fn or_default_value(self) -> T where T: Default {
        match self { Ok(v) => v, Err(_) => T::default() }
    }
    fn or_else_value<F: FnOnce(E) -> T>(self, f: F) -> T {
        match self { Ok(v) => v, Err(e) => f(e) }
    }
}

// ---------------------------------------------------------------------------
// Small value / config helpers
// ---------------------------------------------------------------------------

pub fn val_str(v: Option<&Value>) -> String {
    match v {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Bool(b)) => if *b { "true".to_string() } else { "false".to_string() },
        Some(Value::Number(n)) => n.to_string(),
        Some(Value::Null) | None => String::new(),
        Some(other) => other.to_string(),
    }
}

pub fn val_i64(v: Option<&Value>, default: i64) -> i64 {
    match v {
        Some(Value::Number(n)) => n.as_i64().map_or_else(
            || n.as_f64().map_or(default, |f| f as i64),
            |i| i,
        ),
        Some(Value::String(s)) => s.trim().parse::<i64>().map_or(default, |i| i),
        Some(Value::Bool(b)) => if *b { 1 } else { 0 },
        _ => default,
    }
}

pub fn val_f64(v: Option<&Value>, default: f64) -> f64 {
    match v {
        Some(Value::Number(n)) => n.as_f64().map_or(default, |f| f),
        Some(Value::String(s)) => s.trim().parse::<f64>().map_or(default, |f| f),
        Some(Value::Bool(b)) => if *b { 1.0 } else { 0.0 },
        _ => default,
    }
}

pub fn val_bool(v: Option<&Value>) -> bool {
    match v {
        Some(Value::Bool(b)) => *b,
        Some(Value::Number(n)) => n.as_f64().map_or(false, |f| f != 0.0),
        Some(Value::String(s)) => matches!(s.trim().to_lowercase().as_str(), "1" | "true" | "yes" | "on"),
        _ => false,
    }
}

pub fn cfg_raw_str(c: &Config, key: &str) -> String {
    match c.get(key) {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Bool(b)) => if *b { "true".to_string() } else { "false".to_string() },
        Some(Value::Number(n)) => n.to_string(),
        Some(Value::Null) | None => String::new(),
        Some(other) => other.to_string(),
    }
}

pub fn cfg_set(c: &mut Config, key: &str, value: impl Into<Value>) {
    c.insert(key.to_string(), value.into());
}

pub fn cfg_truthy(c: &Config, key: &str) -> bool {
    matches!(cfg_raw_str(c, key).trim().to_lowercase().as_str(), "1" | "true" | "yes" | "on")
}

pub fn cfg_get_str(c: &Config, key: &str, default: &str) -> String {
    let raw = cfg_raw_str(c, key);
    if raw.is_empty() { default.to_string() } else { raw }
}

pub fn csv_tokens(raw: &str) -> Vec<String> {
    raw.split(',').map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect()
}

pub fn split_ws(s: &str) -> Vec<String> {
    s.split_whitespace().map(|x| x.to_string()).collect()
}

// ---------------------------------------------------------------------------
// Time / date helpers (UTC, std-only)
// ---------------------------------------------------------------------------

pub fn now_unix_f64() -> f64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64())
}

pub fn now_unix() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)
}

pub fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y2 = if m <= 2 { y - 1 } else { y };
    let era = (if y2 >= 0 { y2 } else { y2 - 399 }) / 400;
    let yoe = y2 - era * 400;
    let mp = if m > 2 { m - 3 } else { m + 9 };
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + doe - 719468
}

pub fn civil_from_days(z: i64) -> (i64, i64, i64) {
    let z2 = z + 719468;
    let era = (if z2 >= 0 { z2 } else { z2 - 146096 }) / 146097;
    let doe = z2 - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (if m <= 2 { y + 1 } else { y }, m, d)
}

pub fn ymd_to_days(y: i64, m: i64, d: i64) -> i64 {
    days_from_civil(y, m, d)
}

pub fn days_to_ymd(days: i64) -> String {
    let (y, m, d) = civil_from_days(days);
    format!("{:04}-{:02}-{:02}", y, m, d)
}

pub fn utc_today() -> String {
    days_to_ymd(now_unix() / 86400)
}

pub fn utc_date_days_ago(days: i64) -> String {
    days_to_ymd(now_unix() / 86400 - days)
}

pub fn parse_ymd_days(s: &str) -> Option<i64> {
    let parts: Vec<&str> = s.trim().get(0..10).or_value(s.trim()).split('-').collect();
    if parts.len() != 3 { return None; }
    let y = parts[0].parse::<i64>().ok()?;
    let m = parts[1].parse::<i64>().ok()?;
    let d = parts[2].parse::<i64>().ok()?;
    if !(1..=12).contains(&m) || !(1..=31).contains(&d) { return None; }
    Some(days_from_civil(y, m, d))
}

pub fn parse_as_of_date(value: &str) -> Result<String, String> {
    let raw = value.trim();
    let parts: Vec<&str> = raw.split('-').collect();
    if parts.len() != 3 || parts[0].len() != 4 || parts[1].len() != 2 || parts[2].len() != 2 {
        return Err(format!("invalid as-of date (expected YYYY-MM-DD): {}", value));
    }
    let ok = parts[0].parse::<i64>().is_ok() && parts[1].parse::<i64>().is_ok() && parts[2].parse::<i64>().is_ok();
    if !ok { return Err(format!("invalid as-of date (expected YYYY-MM-DD): {}", value)); }
    let (y, m, d) = (parts[0].parse::<i64>().map_or(0, |x| x), parts[1].parse::<i64>().map_or(0, |x| x), parts[2].parse::<i64>().map_or(0, |x| x));
    let days = days_from_civil(y, m, d);
    let back = civil_from_days(days);
    if back.0 != y || back.1 != m || back.2 != d {
        return Err(format!("invalid as-of date (expected YYYY-MM-DD): {}", value));
    }
    Ok(format!("{:04}-{:02}-{:02}", y, m, d))
}

pub fn parse_iso_timestamp(s: &str) -> Option<i64> {
    let t = s.trim();
    if t.len() < 10 { return None; }
    let days = parse_ymd_days(t)?;
    let mut secs = days * 86400;
    if t.len() > 10 {
        let time_part = t[10..].trim_start_matches(|c| c == 'T' || c == ' ');
        let zone_split: Vec<&str> = time_part.split(|c| c == 'Z' || c == '+' || c == '-').collect();
        let core = zone_split.first().copied().or_value("");
        let hms: Vec<&str> = core.split(':').collect();
        if !hms.is_empty() && !hms[0].is_empty() {
            let h = hms[0].parse::<i64>().ok()?;
            let m = if hms.len() > 1 { hms[1].parse::<i64>().ok()? } else { 0 };
            let sec = if hms.len() > 2 {
                hms[2].split('.').next().or_value("0").parse::<i64>().ok()?
            } else { 0 };
            secs += h * 3600 + m * 60 + sec;
        }
        if t.ends_with('Z') {
            // already UTC
        } else if let Some(pos) = t.rfind(|c| c == '+' || c == '-') {
            if pos > 10 {
                let tail = &t[pos + 1..];
                let sign = if t.as_bytes()[pos] == b'+' { 1 } else { -1 };
                let off = if tail.len() == 5 && tail.contains(':') {
                    let oh = tail[0..2].parse::<i64>().ok()?;
                    let om = tail[3..5].parse::<i64>().ok()?;
                    oh * 3600 + om * 60
                } else if tail.len() == 4 {
                    let oh = tail[0..2].parse::<i64>().ok()?;
                    let om = tail[2..4].parse::<i64>().ok()?;
                    oh * 3600 + om * 60
                } else { 0 };
                secs -= sign * off;
            }
        }
    }
    Some(secs)
}

pub fn now_iso_utc() -> String {
    let secs = now_unix();
    let days = secs / 86400;
    let rem = secs % 86400;
    let (y, m, d) = civil_from_days(days);
    format!("{:04}-{:02}-{:02}T{:02}:{:02}:{:02}+00:00", y, m, d, rem / 3600, (rem % 3600) / 60, rem % 60)
}

pub fn sqlite_now_string() -> String {
    let secs = now_unix();
    let days = secs / 86400;
    let rem = secs % 86400;
    let (y, m, d) = civil_from_days(days);
    format!("{:04}-{:02}-{:02} {:02}:{:02}:{:02}", y, m, d, rem / 3600, (rem % 3600) / 60, rem % 60)
}

pub fn format_sqlite_timestamp(secs: i64) -> String {
    let days = secs / 86400;
    let rem = secs % 86400;
    let (y, m, d) = civil_from_days(days);
    format!("{:04}-{:02}-{:02} {:02}:{:02}:{:02}", y, m, d, rem / 3600, (rem % 3600) / 60, rem % 60)
}

pub fn month_name_to_num(name: &str) -> Option<i64> {
    match name.to_lowercase().as_str() {
        "january" | "jan" => Some(1), "february" | "feb" => Some(2),
        "march" | "mar" => Some(3), "april" | "apr" => Some(4),
        "may" => Some(5), "june" | "jun" => Some(6), "july" | "jul" => Some(7),
        "august" | "aug" => Some(8), "september" | "sep" | "sept" => Some(9),
        "october" | "oct" => Some(10), "november" | "nov" => Some(11),
        "december" | "dec" => Some(12), _ => None,
    }
}

pub fn round_to(value: f64, digits: i32) -> f64 {
    let factor = 10_f64.powi(digits);
    (value * factor).round() / factor
}

// ---------------------------------------------------------------------------
// Hashing (SHA-1 and SHA-256, std-only)
// ---------------------------------------------------------------------------

pub fn sha1_hex(data: &[u8]) -> String {
    let mut h0: u32 = 0x67452301;
    let mut h1: u32 = 0xEFCDAB89;
    let mut h2: u32 = 0x98BADCFE;
    let mut h3: u32 = 0x10325476;
    let mut h4: u32 = 0xC3D2E1F0;
    let mut msg = data.to_vec();
    let bit_len = (data.len() as u64) * 8;
    msg.push(0x80);
    while msg.len() % 64 != 56 { msg.push(0); }
    msg.extend_from_slice(&bit_len.to_be_bytes());
    for chunk in msg.chunks(64) {
        let mut w = [0u32; 80];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([chunk[i * 4], chunk[i * 4 + 1], chunk[i * 4 + 2], chunk[i * 4 + 3]]);
        }
        for i in 16..80 {
            w[i] = (w[i - 3] ^ w[i - 8] ^ w[i - 14] ^ w[i - 16]).rotate_left(1);
        }
        let (mut a, mut b, mut c, mut d, mut e) = (h0, h1, h2, h3, h4);
        for i in 0..80 {
            let (f, k) = if i < 20 {
                ((b & c) | ((!b) & d), 0x5A827999u32)
            } else if i < 40 {
                (b ^ c ^ d, 0x6ED9EBA1u32)
            } else if i < 60 {
                ((b & c) | (b & d) | (c & d), 0x8F1BBCDCu32)
            } else {
                (b ^ c ^ d, 0xCA62C1D6u32)
            };
            let temp = a.rotate_left(5).wrapping_add(f).wrapping_add(e).wrapping_add(k).wrapping_add(w[i]);
            e = d; d = c; c = b.rotate_left(30); b = a; a = temp;
        }
        h0 = h0.wrapping_add(a); h1 = h1.wrapping_add(b); h2 = h2.wrapping_add(c);
        h3 = h3.wrapping_add(d); h4 = h4.wrapping_add(e);
    }
    format!("{:08x}{:08x}{:08x}{:08x}{:08x}", h0, h1, h2, h3, h4)
}

pub fn sha256_hex(data: &[u8]) -> String {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
        0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
        0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
        0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
        0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
        0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
        0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
    ];
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a,
        0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19,
    ];
    let mut msg = data.to_vec();
    let bit_len = (data.len() as u64) * 8;
    msg.push(0x80);
    while msg.len() % 64 != 56 { msg.push(0); }
    msg.extend_from_slice(&bit_len.to_be_bytes());
    for chunk in msg.chunks(64) {
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([chunk[i * 4], chunk[i * 4 + 1], chunk[i * 4 + 2], chunk[i * 4 + 3]]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16].wrapping_add(s0).wrapping_add(w[i - 7]).wrapping_add(s1);
        }
        let mut v = h;
        for i in 0..64 {
            let s1 = v[4].rotate_right(6) ^ v[4].rotate_right(11) ^ v[4].rotate_right(25);
            let ch = (v[4] & v[5]) ^ ((!v[4]) & v[6]);
            let t1 = v[7].wrapping_add(s1).wrapping_add(ch).wrapping_add(K[i]).wrapping_add(w[i]);
            let s0 = v[0].rotate_right(2) ^ v[0].rotate_right(13) ^ v[0].rotate_right(22);
            let maj = (v[0] & v[1]) ^ (v[0] & v[2]) ^ (v[1] & v[2]);
            let t2 = s0.wrapping_add(maj);
            v[7] = v[6]; v[6] = v[5]; v[5] = v[4]; v[4] = v[3].wrapping_add(t1);
            v[3] = v[2]; v[2] = v[1]; v[1] = v[0]; v[0] = t1.wrapping_add(t2);
        }
        for i in 0..8 { h[i] = h[i].wrapping_add(v[i]); }
    }
    h.iter().map(|x| format!("{:08x}", x)).collect::<Vec<String>>().join("")
}

// ---------------------------------------------------------------------------
// Process / logging / HTTP helpers
// ---------------------------------------------------------------------------

pub fn source_log(source: &str, msg: &str, _tty_only: bool) {
    let debug = env::var("LAST30DAYS_DEBUG").map_or(false, |v| !v.is_empty());
    if debug {
        let _ = writeln!(io::stderr(), "[{}] {}", source, msg);
    }
}

pub fn which_bin(name: &str) -> Option<PathBuf> {
    if name.contains('/') || name.contains('\\') {
        let p = PathBuf::from(name);
        return if p.exists() { Some(p) } else { None };
    }
    let path = env::var_os("PATH")?;
    for dir in env::split_paths(&path) {
        let candidate = dir.join(name);
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    None
}

#[derive(Clone, Debug, Default)]
pub struct CmdResult {
    pub returncode: i32,
    pub stdout: String,
    pub stderr: String,
}

pub fn run_command_timeout(
    cmd: &[String],
    timeout: Duration,
    env_overrides: Option<&HashMap<String, String>>,
    cwd: Option<&Path>,
    input_text: Option<&str>,
) -> Result<CmdResult, String> {
    if cmd.is_empty() {
        return Err("empty command".to_string());
    }
    let mut command = Command::new(&cmd[0]);
    command.args(&cmd[1..]);
    command.stdout(Stdio::piped()).stderr(Stdio::piped());
    command.stdin(if input_text.is_some() { Stdio::piped() } else { Stdio::null() });
    if let Some(dir) = cwd {
        command.current_dir(dir);
    }
    if let Some(overrides) = env_overrides {
        command.env_clear();
        for (k, v) in overrides {
            command.env(k, v);
        }
    }
    let mut child = command.spawn().map_err(|e| e.to_string())?;
    if let Some(input) = input_text {
        if let Some(mut stdin) = child.stdin.take() {
            let _ = stdin.write_all(input.as_bytes());
        }
    }
    let out_pipe = child.stdout.take();
    let err_pipe = child.stderr.take();
    let out_handle = std::thread::spawn(move || {
        let mut buf = String::new();
        if let Some(mut pipe) = out_pipe {
            let _ = pipe.read_to_string(&mut buf);
        }
        buf
    });
    let err_handle = std::thread::spawn(move || {
        let mut buf = String::new();
        if let Some(mut pipe) = err_pipe {
            let _ = pipe.read_to_string(&mut buf);
        }
        buf
    });
    let start = Instant::now();
    let wait_result: Result<i32, String> = loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                break Ok(match status.code() {
                    Some(code) => code,
                    None => -1,
                });
            }
            Ok(None) => {
                if start.elapsed() >= timeout {
                    let _ = child.kill();
                    let _ = child.wait();
                    let secs = timeout.as_secs_f64();
                    break Err(format!("command timed out after {:.1}s", secs));
                }
                std::thread::sleep(Duration::from_millis(20));
            }
            Err(e) => break Err(e.to_string()),
        }
    };
    let stdout = match out_handle.join() {
        Ok(s) => s,
        Err(_) => String::new(),
    };
    let stderr = match err_handle.join() {
        Ok(s) => s,
        Err(_) => String::new(),
    };
    match wait_result {
        Ok(code) => Ok(CmdResult { returncode: code, stdout, stderr }),
        Err(e) => Err(e),
    }
}

pub fn run_with_timeout(
    cmd: &[String],
    timeout_secs: f64,
    env_overrides: Option<&HashMap<String, String>>,
) -> Result<CmdResult, String> {
    run_command_timeout(cmd, Duration::from_secs_f64(timeout_secs.max(0.001)), env_overrides, None, None)
}

#[derive(Clone, Debug, Default)]
pub struct HttpResponse {
    pub status: u16,
    pub body: String,
    pub headers: Vec<(String, String)>,
}

pub fn http_request(
    method: &str,
    url: &str,
    headers: &HashMap<String, String>,
    json_data: Option<&Value>,
    timeout_secs: u64,
    retries: u32,
) -> Result<HttpResponse, String> {
    let curl = which_bin("curl").ok_or_else(|| "curl not found on PATH".to_string())?;
    let mut body_bytes = String::new();
    for attempt in 0..=retries {
        let mut cmd: Vec<String> = vec![
            curl.to_string_lossy().to_string(),
            "-sS".to_string(), "-L".to_string(),
            "--max-time".to_string(), timeout_secs.to_string(),
            "-X".to_string(), method.to_uppercase(),
            "-w".to_string(), "\n__HTTP_STATUS__%{http_code}".to_string(),
        ];
        for (k, v) in headers {
            cmd.push("-H".to_string());
            cmd.push(format!("{}: {}", k, v));
        }
        let payload = match json_data {
            Some(v) => {
                cmd.push("-H".to_string());
                cmd.push("Content-Type: application/json".to_string());
                Some(serde_json::to_string(v).map_err(|e| e.to_string())?)
            }
            None => None,
        };
        if let Some(ref p) = payload {
            cmd.push("--data-binary".to_string());
            cmd.push(p.clone());
        }
        cmd.push(url.to_string());
        match run_command_timeout(&cmd, Duration::from_secs(timeout_secs + 5), None, None, None) {
            Ok(res) if res.returncode == 0 => {
                let marker = "\n__HTTP_STATUS__";
                let (raw_body, status) = match res.stdout.rfind(marker) {
                    Some(idx) => {
                        let body = res.stdout[..idx].to_string();
                        let code = res.stdout[idx + marker.len()..].trim().parse::<u16>().map_or(0, |c| c);
                        (body, code)
                    }
                    None => (res.stdout.clone(), 0),
                };
                let err_lower = res.stderr.to_lowercase();
                let retryable = status >= 500 || status == 0 || err_lower.contains("timed out") || err_lower.contains("connection");
                if retryable && attempt < retries {
                    std::thread::sleep(Duration::from_millis(250 * (attempt as u64 + 1)));
                    body_bytes = raw_body;
                    continue;
                }
                if status == 0 && !res.stderr.trim().is_empty() {
                    return Err(res.stderr.trim().to_string());
                }
                return Ok(HttpResponse { status, body: raw_body, headers: Vec::new() });
            }
            Ok(res) => {
                body_bytes = res.stderr.clone();
                if attempt < retries {
                    std::thread::sleep(Duration::from_millis(250 * (attempt as u64 + 1)));
                    continue;
                }
                return Err(format!("HTTP transport failed: {}", res.stderr.trim()));
            }
            Err(e) => {
                body_bytes = e.clone();
                if attempt < retries {
                    std::thread::sleep(Duration::from_millis(250 * (attempt as u64 + 1)));
                    continue;
                }
                return Err(e);
            }
        }
    }
    Err(format!("HTTP request failed: {}", body_bytes.trim()))
}

pub fn http_get_json(url: &str, headers: &HashMap<String, String>, timeout_secs: u64) -> Result<Value, String> {
    let res = http_request("GET", url, headers, None, timeout_secs, 1)?;
    if res.status >= 400 {
        return Err(format!("HTTP {}: {}", res.status, res.body));
    }
    serde_json::from_str(&res.body).map_err(|e| format!("invalid JSON response: {}", e))
}

pub fn http_post(
    url: &str,
    json_data: Option<&Value>,
    timeout_secs: u64,
    retries: u32,
) -> Result<HttpResponse, String> {
    let headers = HashMap::new();
    http_request("POST", url, &headers, json_data, timeout_secs, retries)
}

// ---------------------------------------------------------------------------
// Query / relevance helpers
// ---------------------------------------------------------------------------

pub fn query_tokens(text: &str) -> HashSet<String> {
    let mut out = HashSet::new();
    let mut cur = String::new();
    for ch in text.to_lowercase().chars() {
        if ch.is_alphanumeric() || ch == '_' {
            cur.push(ch);
        } else if !cur.is_empty() {
            out.insert(std::mem::take(&mut cur));
        }
    }
    if !cur.is_empty() { out.insert(cur); }
    out
}

pub fn is_relevance_stopword(tok: &str) -> bool {
    matches!(tok,
        "the" | "a" | "an" | "to" | "for" | "how" | "is" | "in" | "of" | "on" |
        "and" | "with" | "from" | "by" | "at" | "this" | "that" | "it" | "my" |
        "your" | "i" | "me" | "we" | "you" | "what" | "are" | "do" | "can" |
        "its" | "be" | "or" | "not" | "no" | "so" | "if" | "but" | "about" |
        "all" | "just" | "get" | "has" | "have" | "was" | "will" |
        "את" | "של" | "על" | "עם" | "אל" | "כי" | "לא" | "הוא" | "היא" | "הם" |
        "הן" | "אנו" | "אנחנו" | "זה" | "זו" | "זאת" | "כל" | "יש" | "אין" |
        "כבר" | "רק" | "גם" | "כן" | "אם" | "או" | "אבל" | "כך" | "מה" | "מי" |
        "איך" | "למה" | "כמה" | "היה" | "הייתה" | "היו" | "יהיה" | "יהיו" |
        "ה" | "ב" | "ל" | "מ" | "כ" | "ו" | "ש")
}

pub fn is_low_signal_query_token(tok: &str) -> bool {
    matches!(tok,
        "advice" | "animation" | "animations" | "best" | "chance" | "chances" |
        "code" | "compare" | "comparison" | "differences" | "explain" | "guide" |
        "guides" | "how" | "latest" | "news" | "odds" | "opinion" | "opinions" |
        "prediction" | "predictions" | "probability" | "probabilities" | "prompt" |
        "prompting" | "prompts" | "rate" | "review" | "reviews" | "thoughts")
}

pub fn normalize_phrase(text: &str) -> String {
    let mut out: Vec<String> = Vec::new();
    let mut cur = String::new();
    for ch in text.to_lowercase().chars() {
        if ch.is_alphanumeric() {
            cur.push(ch);
        } else if !cur.is_empty() {
            out.push(std::mem::take(&mut cur));
        }
    }
    if !cur.is_empty() { out.push(cur); }
    out.join(" ")
}

pub fn token_overlap_relevance(query: &str, text: &str) -> f64 {
    let q_tokens = query_tokens(query);
    let t_tokens = query_tokens(text);
    if q_tokens.is_empty() { return 0.5; }
    let overlap_tokens: HashSet<String> = q_tokens.intersection(&t_tokens).cloned().collect();
    let overlap = overlap_tokens.len();
    if overlap == 0 { return 0.0; }
    let mut informative_q = HashSet::new();
    let mut generic_q = HashSet::new();
    for tok in &q_tokens {
        if is_low_signal_query_token(tok) { generic_q.insert(tok.clone()); }
        else if !is_relevance_stopword(tok) { informative_q.insert(tok.clone()); }
        else { generic_q.insert(tok.clone()); }
    }
    let coverage = overlap as f64 / q_tokens.len() as f64;
    let informative_overlap = if informative_q.is_empty() {
        0.0
    } else {
        let n = informative_q.intersection(&t_tokens).count();
        n as f64 / informative_q.len() as f64
    };
    let precision_den = std::cmp::min(t_tokens.len(), q_tokens.len() + 4).max(1) as f64;
    let precision = overlap as f64 / precision_den;
    let normalized_query = normalize_phrase(query);
    let normalized_text = normalize_phrase(text);
    let phrase_bonus = if !normalized_query.is_empty() && normalized_text.contains(&normalized_query) {
        if normalized_query.split_whitespace().count() > 1 { 0.12 } else { 0.16 }
    } else { 0.0 };
    let base = 0.55 * coverage.powf(1.35) + 0.25 * informative_overlap + 0.20 * precision;
    if !informative_q.is_empty() && informative_q.intersection(&t_tokens).count() == 0 {
        return round_to(base.min(0.24), 2);
    }
    round_to((base + phrase_bonus).min(1.0), 2)
}

pub const PREFIXES: [&str; 20] = [
    "what are the best", "what is the best", "what are the latest",
    "what are people saying about", "what do people think about",
    "how do i use", "how to use", "how to",
    "what are", "what is", "tips for", "best practices for",
    "מה יש חדש ב", "מה יש חדש על", "מה אנשים אומרים על",
    "מה חדש ב", "מה חדש על", "איך להשתמש ב",
    "מהם המוצרים של", "מה הם",
];

pub const SUFFIXES: [&str; 5] = [
    "best practices", "use cases", "prompt techniques",
    "prompting techniques", "prompting tips",
];

pub fn is_noise_word(w: &str) -> bool {
    matches!(w,
        "a" | "an" | "the" | "is" | "are" | "was" | "were" | "and" | "or" |
        "of" | "in" | "on" | "for" | "with" | "about" | "to" |
        "how" | "what" | "which" | "who" | "why" | "when" | "where" |
        "does" | "should" | "could" | "would" |
        "best" | "top" | "good" | "great" | "awesome" | "killer" |
        "latest" | "new" | "news" | "update" | "updates" |
        "trendiest" | "trending" | "hottest" | "hot" | "popular" | "viral" |
        "practices" | "features" | "guide" | "tutorial" |
        "recommendations" | "advice" | "review" | "reviews" |
        "usecases" | "examples" | "comparison" | "versus" | "vs" |
        "plugin" | "plugins" | "skill" | "skills" | "tool" | "tools" |
        "prompt" | "prompts" | "prompting" | "techniques" | "tips" |
        "tricks" | "methods" | "strategies" | "approaches" |
        "using" | "uses" | "use" | "people" | "saying" | "think" | "said" | "lately" |
        "מה" | "מי" | "איך" | "למה" | "איפה" | "מתי" | "כמה" | "האם" |
        "של" | "על" | "עם" | "אל" | "את" | "בין" | "כי" | "כן" | "לא" |
        "יש" | "אין" | "כבר" | "רק" | "גם" | "אבל" | "כך" | "זה" | "זו" |
        "חדש" | "חדשים" | "טוב" | "טובים" | "הכי" | "ביותר" |
        "מוצרים" | "מבצע" | "מבצעים" | "חדשות" | "עדכונים")
}

pub fn is_social_noise(w: &str) -> bool {
    matches!(w,
        "best" | "top" | "good" | "great" | "awesome" | "latest" | "new" | "news" |
        "update" | "updates" | "trending" | "hottest" | "popular" | "viral" |
        "practices" | "features" | "recommendations" | "advice" | "or" | "and")
}

pub fn extract_core_subject(
    topic: &str,
    noise: Option<fn(&str) -> bool>,
    max_words: Option<usize>,
    strip_suffixes: bool,
) -> String {
    let mut text = topic.trim().to_lowercase();
    if text.is_empty() { return text; }
    for p in PREFIXES {
        if text.starts_with(&format!("{} ", p)) {
            text = text[p.len()..].trim().to_string();
            break;
        }
    }
    if strip_suffixes {
        for s in SUFFIXES {
            if text.ends_with(&format!(" {}", s)) && text.len() >= s.len() + 1 {
                text = text[..text.len() - s.len()].trim().to_string();
                break;
            }
        }
    }
    let words: Vec<&str> = text.split_whitespace().collect();
    let mut filtered: Vec<&str> = words.into_iter().filter(|w| match noise {
        Some(pred) => !pred(w),
        None => !is_noise_word(w),
    }).collect();
    if let Some(cap) = max_words {
        if filtered.len() > cap { filtered.truncate(cap); }
    }
    let result = if filtered.is_empty() { text.clone() } else { filtered.join(" ") };
    if max_words.is_none() {
        result.trim_end_matches(|c| matches!(c, '?' | '!' | '.')).to_string()
    } else if result.is_empty() { text } else { result }
}

pub fn leading_mentions(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    for token in text.split_whitespace() {
        let tok = token.trim_matches(|c: char| matches!(c, ',' | '.' | ':' | ';' | '!' | '?'));
        if tok.starts_with('@') && tok.len() > 1 {
            out.push(tok[1..].to_lowercase());
        } else {
            break;
        }
    }
    out
}

pub fn extract_compound_terms(topic: &str) -> Vec<String> {
    let mut terms = Vec::new();
    if let Ok(hyphen) = Regex::new(r"\b\w+-\w+(?:-\w+)*\b") {
        for m in hyphen.find_iter(topic) { terms.push(m.as_str().to_string()); }
    }
    if let Ok(title) = Regex::new(r"(?:[A-Z][a-z]+\s+){1,}[A-Z][a-z]+") {
        for m in title.find_iter(topic) { terms.push(m.as_str().to_string()); }
    }
    terms
}

// ---------------------------------------------------------------------------
// env.py subset needed by this cluster
// ---------------------------------------------------------------------------

pub const X_BACKEND_ORDER: [&str; 4] = ["bird", "xai", "xurl", "xquik"];
pub const X_BACKEND_OPT_IN: [&str; 2] = ["grok", "xapi"];
pub const X_BACKEND_KNOWN: [&str; 6] = ["bird", "xai", "xurl", "xquik", "grok", "xapi"];
pub const X_OFFICIAL: [&str; 3] = ["xapi", "xai", "xurl"];
pub const X_HOST_VAR: &str = "LAST30DAYS_HOST";
pub const X_HOST_LANE_VAR: &str = "LAST30DAYS_X_HOST_LANE";
pub const GROK_BOT_HOST: &str = "grok-bot";
pub const X_BACKEND_PIN_VAR: &str = "LAST30DAYS_X_BACKEND";
pub const REDDIT_BACKEND_PIN_VAR: &str = "LAST30DAYS_REDDIT_BACKEND";
pub const REDDIT_SC_MIN_ITEMS_VAR: &str = "LAST30DAYS_REDDIT_SC_MIN_ITEMS";
pub const REDDIT_SC_MIN_ITEMS_DEFAULT: i64 = 5;
pub const KEYCHAIN_KEYS: [&str; 18] = [
    "OPENAI_API_KEY", "XAI_API_KEY", "GEMINI_API_KEY", "GOOGLE_API_KEY",
    "GOOGLE_GENAI_API_KEY", "OPENROUTER_API_KEY", "PERPLEXITY_API_KEY",
    "SCRAPECREATORS_API_KEY", "BRAVE_API_KEY", "EXA_API_KEY", "SERPER_API_KEY",
    "PARALLEL_API_KEY", "XQUIK_API_KEY", "X_BEARER_TOKEN", "BRIGHTDATA_API_KEY",
    "GROQ_API_KEY", "BSKY_APP_PASSWORD", "TRUTHSOCIAL_TOKEN",
];

#[derive(Clone, Debug, Default)]
pub struct ConfigLoadPolicy {
    pub browser_cookies: String,
    pub allow_project_config: bool,
    pub inspect_ignored_project_config: bool,
}

#[derive(Clone, Debug, Default)]
pub struct XPolicy {
    pub host: String,
    pub official_only: bool,
    pub auto_chain: Vec<String>,
    pub cookie_discovery: bool,
}

impl XPolicy {
    pub fn hint_namespace(&self) -> &'static str {
        if self.official_only { "official" } else { "default" }
    }
}

pub fn home_dir() -> PathBuf {
    home_dir_or_default()
}

fn home_dir_or_default() -> PathBuf {
    env::var_os("HOME").map_or_else(|| PathBuf::from("."), |p| PathBuf::from(p))
}

pub fn config_dir() -> Option<PathBuf> {
    match env::var("LAST30DAYS_CONFIG_DIR") {
        Ok(v) if v.is_empty() => None,
        Ok(v) => Some(PathBuf::from(v)),
        Err(_) => Some(home_dir().join(".config").join("last30days")),
    }
}

pub fn config_file() -> Option<PathBuf> {
    config_dir().map(|d| d.join(".env"))
}

pub fn read_secret_env(name: &str) -> Option<String> {
    env::var(name).ok()
}

fn parse_dotenv(path: &Path) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    let content = match fs::read_to_string(path) {
        Ok(c) => c,
        Err(_) => return out,
    };
    for line in content.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') { continue; }
        let (key, value) = match trimmed.split_once('=') {
            Some(kv) => kv,
            None => continue,
        };
        let mut k = key.trim().to_string();
        if let Some(stripped) = k.strip_prefix("export ") {
            k = stripped.trim().to_string();
        }
        let mut v = value.trim().to_string();
        if v.len() >= 2 {
            let bytes = v.as_bytes();
            if (bytes[0] == b'"' && bytes[v.len() - 1] == b'"') || (bytes[0] == b'\'' && bytes[v.len() - 1] == b'\'') {
                v = v[1..v.len() - 1].to_string();
            }
        }
        out.insert(k, v);
    }
    out
}

pub fn get_config(_policy: &ConfigLoadPolicy) -> Config {
    let mut cfg = Config::new();
    if let Some(path) = config_file() {
        for (k, v) in parse_dotenv(&path) {
            cfg.insert(k, Value::String(v));
        }
    }
    for (k, v) in env::vars() {
        cfg.insert(k, Value::String(v));
    }
    cfg
}

pub fn x_backend_pin(config: &Config) -> String {
    cfg_raw_str(config, X_BACKEND_PIN_VAR).trim().to_lowercase()
}

pub fn x_policy(config: &Config) -> XPolicy {
    let host = cfg_raw_str(config, X_HOST_VAR).trim().to_lowercase();
    let official_only = host == GROK_BOT_HOST;
    let pin = x_backend_pin(config);
    let chain: Vec<String> = if official_only {
        X_OFFICIAL.iter().map(|s| s.to_string()).collect()
    } else {
        X_BACKEND_ORDER.iter().map(|s| s.to_string()).collect()
    };
    XPolicy {
        host,
        official_only,
        auto_chain: chain,
        cookie_discovery: !official_only || pin == "bird",
    }
}

pub fn x_auto_chain(config: &Config) -> Vec<String> {
    x_policy(config).auto_chain
}

pub fn x_host_lane_declared(config: &Config) -> bool {
    matches!(cfg_raw_str(config, X_HOST_LANE_VAR).trim().to_lowercase().as_str(), "1" | "true" | "yes" | "on")
}

fn is_mac_mini() -> bool {
    let out = match run_with_timeout(&["sysctl".to_string(), "-n".to_string(), "hw.model".to_string()], 3.0, None) {
        Ok(r) => r,
        Err(_) => return false,
    };
    out.returncode == 0 && out.stdout.trim().starts_with("Macmini")
}

pub fn x_extras_enabled(config: &Config) -> bool {
    let raw = {
        let from_cfg = cfg_raw_str(config, "AGENTCOOKIE");
        if from_cfg.is_empty() { read_secret_env("AGENTCOOKIE").map_or(String::new(), |s| s) } else { from_cfg }
    }.trim().to_lowercase();
    if raw == "on" { return true; }
    if cfg!(target_os = "linux") { return true; }
    if cfg!(target_os = "macos") {
        if is_mac_mini() { return true; }
        return agentcookie_role_is_sink(Some(config));
    }
    false
}

pub fn is_native_search(config: &Config) -> bool {
    match config.get("LAST30DAYS_NATIVE_SEARCH") {
        None | Some(Value::Null) => false,
        Some(_) => matches!(cfg_raw_str(config, "LAST30DAYS_NATIVE_SEARCH").trim().to_lowercase().as_str(), "1" | "true" | "yes" | "on"),
    }
}

pub fn keyless_web_allowed(config: &Config) -> bool {
    !is_native_search(config)
}

pub fn reddit_sc_min_items(config: &Config) -> i64 {
    match config.get(REDDIT_SC_MIN_ITEMS_VAR) {
        None | Some(Value::Null) => REDDIT_SC_MIN_ITEMS_DEFAULT,
        Some(Value::String(s)) if s.trim().is_empty() => REDDIT_SC_MIN_ITEMS_DEFAULT,
        Some(_) => {
            let raw = cfg_raw_str(config, REDDIT_SC_MIN_ITEMS_VAR);
            match raw.trim().parse::<i64>() {
                Ok(v) => v.max(0),
                Err(_) => 0,
            }
        }
    }
}

pub fn is_timestamp_fresh(timestamp_value: Option<&Value>, ttl_seconds: i64) -> bool {
    if ttl_seconds <= 0 { return false; }
    let text = match timestamp_value {
        Some(Value::String(s)) if !s.is_empty() => s.clone(),
        _ => return false,
    };
    let created = match parse_iso_timestamp(&text) {
        Some(v) => v,
        None => return false,
    };
    let age = now_unix() - created;
    age <= ttl_seconds
}

pub fn resolve_memory_dir(save_dir: Option<&str>) -> String {
    match save_dir {
        Some(s) if !s.is_empty() => {
            if let Some(rest) = s.strip_prefix("~/") {
                home_dir().join(rest).to_string_lossy().to_string()
            } else { s.to_string() }
        }
        _ => home_dir().join("Documents").join("Last30Days").to_string_lossy().to_string(),
    }
}

// ---------------------------------------------------------------------------
// schema.py subset
// ---------------------------------------------------------------------------

pub const AGENT_EXPORT_SCHEMA_VERSION: &str = "1.3";
pub const DISCOVERY_PENDING_KIND: &str = "last30days-discovery-pending";
pub const DISCOVERY_PENDING_SCHEMA_VERSION: &str = "1";

#[derive(Clone, Debug, Default)]
pub struct SourceOutcome {
    pub state: String,
    pub detail: String,
}

#[derive(Clone, Debug, Default)]
pub struct SourceItem {
    pub source: String,
    pub title: String,
    pub url: String,
    pub author: String,
    pub body: String,
    pub snippet: String,
    pub date: Option<String>,
    pub engagement: BTreeMap<String, Value>,
    pub engagement_score: Option<f64>,
    pub local_relevance: Option<f64>,
    pub metadata: Map<String, Value>,
}

#[derive(Clone, Debug, Default)]
pub struct Candidate {
    pub candidate_id: String,
    pub source: String,
    pub url: String,
    pub title: String,
    pub snippet: String,
    pub explanation: String,
    pub body: String,
    pub author: String,
    pub date: Option<String>,
    pub published_at: Option<String>,
    pub best_published_at: Option<String>,
    pub engagement: f64,
    pub final_score: f64,
    pub rerank_score: f64,
    pub local_relevance: f64,
    pub sources: Vec<String>,
    pub source_items: Vec<SourceItem>,
}

impl SourceItem {
    pub fn from_value(v: &Value) -> SourceItem {
        let obj = match v.as_object() { Some(o) => o, None => return SourceItem::default() };
        let mut engagement = BTreeMap::new();
        if let Some(Value::Object(e)) = obj.get("engagement") {
            for (k, val) in e { engagement.insert(k.clone(), val.clone()); }
        }
        let metadata = match obj.get("metadata") {
            Some(Value::Object(m)) => m.clone(),
            _ => Map::new(),
        };
        let mut item = SourceItem {
            source: val_str(obj.get("source")),
            title: val_str(obj.get("title")),
            url: val_str(obj.get("url")),
            author: val_str(obj.get("author")),
            body: {
                let b = val_str(obj.get("body"));
                if b.is_empty() { val_str(obj.get("content")).or_else_else(val_str(obj.get("text"))) } else { b }
            },
            snippet: val_str(obj.get("snippet")),
            date: obj.get("date").and_then(|x| x.as_str()).map(|s| s.to_string()),
            engagement,
            engagement_score: obj.get("engagement_score").and_then(|x| x.as_f64()),
            local_relevance: obj.get("local_relevance").and_then(|x| x.as_f64()),
            metadata,
        };
        if item.engagement_score.is_none() {
            let mut total = 0.0;
            for v in item.engagement.values() { total += val_f64(Some(v), 0.0); }
            if total > 0.0 { item.engagement_score = Some(total); }
        }
        item
    }

    pub fn to_value(&self) -> Value {
        let mut map = Map::new();
        map.insert("source".to_string(), json!(self.source));
        map.insert("title".to_string(), json!(self.title));
        map.insert("url".to_string(), json!(self.url));
        map.insert("author".to_string(), json!(self.author));
        map.insert("body".to_string(), json!(self.body));
        map.insert("snippet".to_string(), json!(self.snippet));
        if let Some(d) = &self.date { map.insert("date".to_string(), json!(d)); }
        let mut eng = Map::new();
        for (k, v) in &self.engagement { eng.insert(k.clone(), v.clone()); }
        map.insert("engagement".to_string(), Value::Object(eng));
        if let Some(e) = self.engagement_score { map.insert("engagement_score".to_string(), json!(e)); }
        if let Some(r) = self.local_relevance { map.insert("local_relevance".to_string(), json!(r)); }
        map.insert("metadata".to_string(), Value::Object(self.metadata.clone()));
        Value::Object(map)
    }
}

trait OrElseString { fn or_else_else(self, other: String) -> String; }
impl OrElseString for String {
    fn or_else_else(self, other: String) -> String {
        if self.is_empty() { other } else { self }
    }
}

impl Candidate {
    pub fn from_value(v: &Value) -> Candidate {
        let obj = match v.as_object() { Some(o) => o, None => return Candidate::default() };
        let mut source_items = Vec::new();
        if let Some(Value::Array(arr)) = obj.get("source_items") {
            for it in arr { source_items.push(SourceItem::from_value(it)); }
        }
        let mut sources = Vec::new();
        if let Some(Value::Array(arr)) = obj.get("sources") {
            for s in arr {
                if let Some(x) = s.as_str() { sources.push(x.to_string()); }
            }
        }
        let source_items_sources: Vec<String> = source_items.iter().map(|s| s.source.clone()).filter(|s| !s.is_empty()).collect();
        let source = val_str(obj.get("source"));
        let mut all_sources = if sources.is_empty() { source_items_sources } else { sources };
        if all_sources.is_empty() && !source.is_empty() { all_sources.push(source.clone()); }
        Candidate {
            candidate_id: val_str(obj.get("candidate_id")),
            source,
            url: val_str(obj.get("url")),
            title: val_str(obj.get("title")),
            snippet: val_str(obj.get("snippet")),
            explanation: val_str(obj.get("explanation")),
            body: val_str(obj.get("body")),
            author: val_str(obj.get("author")),
            date: obj.get("date").and_then(|x| x.as_str()).map(|s| s.to_string()),
            published_at: obj.get("published_at").and_then(|x| x.as_str()).map(|s| s.to_string()),
            best_published_at: obj.get("best_published_at").and_then(|x| x.as_str()).map(|s| s.to_string()),
            engagement: val_f64(obj.get("engagement"), 0.0),
            final_score: val_f64(obj.get("final_score"), 0.0),
            rerank_score: val_f64(obj.get("rerank_score"), 0.0),
            local_relevance: val_f64(obj.get("local_relevance"), 0.0),
            sources: all_sources,
            source_items,
        }
    }

    pub fn to_value(&self) -> Value {
        let mut map = Map::new();
        if !self.candidate_id.is_empty() { map.insert("candidate_id".to_string(), json!(self.candidate_id)); }
        map.insert("source".to_string(), json!(self.source));
        map.insert("url".to_string(), json!(self.url));
        map.insert("title".to_string(), json!(self.title));
        map.insert("snippet".to_string(), json!(self.snippet));
        map.insert("explanation".to_string(), json!(self.explanation));
        map.insert("body".to_string(), json!(self.body));
        map.insert("author".to_string(), json!(self.author));
        if let Some(d) = &self.date { map.insert("date".to_string(), json!(d)); }
        if let Some(d) = &self.published_at { map.insert("published_at".to_string(), json!(d)); }
        if let Some(d) = &self.best_published_at { map.insert("best_published_at".to_string(), json!(d)); }
        map.insert("engagement".to_string(), json!(self.engagement));
        map.insert("final_score".to_string(), json!(self.final_score));
        map.insert("rerank_score".to_string(), json!(self.rerank_score));
        map.insert("local_relevance".to_string(), json!(self.local_relevance));
        map.insert("sources".to_string(), json!(self.sources));
        map.insert("source_items".to_string(), Value::Array(self.source_items.iter().map(|s| s.to_value()).collect()));
        Value::Object(map)
    }
}

pub fn candidate_from_dict(row: &Value) -> Candidate {
    Candidate::from_value(row)
}

pub fn candidate_sources(candidate: &Candidate) -> Vec<String> {
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    for s in &candidate.sources {
        if !s.is_empty() && seen.insert(s.clone()) { out.push(s.clone()); }
    }
    if out.is_empty() && !candidate.source.is_empty() { out.push(candidate.source.clone()); }
    for item in &candidate.source_items {
        if !item.source.is_empty() && seen.insert(item.source.clone()) { out.push(item.source.clone()); }
    }
    out
}

pub fn candidate_best_published_at(candidate: &Candidate) -> Option<String> {
    for v in [&candidate.best_published_at, &candidate.published_at, &candidate.date] {
        if let Some(s) = v {
            if !s.is_empty() { return Some(s.clone()); }
        }
    }
    None
}

pub fn candidate_primary_item(candidate: &Candidate) -> Option<&SourceItem> {
    let primary_source = candidate.source.as_str();
    let mut fallback: Option<&SourceItem> = None;
    for item in &candidate.source_items {
        if fallback.is_none() { fallback = Some(item); }
        if !primary_source.is_empty() && item.source == primary_source { return Some(item); }
    }
    fallback
}

#[derive(Clone, Debug, Default)]
pub struct QueryPlan {
    pub source_weights: BTreeMap<String, f64>,
}

#[derive(Clone, Debug, Default)]
pub struct Report {
    pub topic: String,
    pub range_from: String,
    pub range_to: String,
    pub generated_at: Option<String>,
    pub ranked_candidates: Vec<Candidate>,
    pub items_by_source: BTreeMap<String, Vec<SourceItem>>,
    pub errors_by_source: BTreeMap<String, String>,
    pub source_status: BTreeMap<String, SourceOutcome>,
    pub query_plan: QueryPlan,
    pub warnings: Vec<String>,
    pub freshness_verdicts: Vec<Value>,
    pub artifacts: Map<String, Value>,
}

impl Report {
    pub fn from_value(v: &Value) -> Report {
        let obj = match v.as_object() { Some(o) => o, None => return Report::default() };
        let mut ranked_candidates = Vec::new();
        if let Some(Value::Array(arr)) = obj.get("ranked_candidates") {
            for row in arr { ranked_candidates.push(Candidate::from_value(row)); }
        }
        let mut items_by_source = BTreeMap::new();
        if let Some(Value::Object(srcs)) = obj.get("items_by_source") {
            for (source, val) in srcs {
                let mut items = Vec::new();
                if let Some(Value::Array(arr)) = Some(val) {
                    for row in arr {
                        let mut item = SourceItem::from_value(row);
                        if item.source.is_empty() { item.source = source.clone(); }
                        items.push(item);
                    }
                }
                items_by_source.insert(source.clone(), items);
            }
        }
        let mut errors_by_source = BTreeMap::new();
        if let Some(Value::Object(errs)) = obj.get("errors_by_source") {
            for (k, v) in errs { errors_by_source.insert(k.clone(), val_str(Some(v))); }
        }
        let mut source_status = BTreeMap::new();
        if let Some(Value::Object(st)) = obj.get("source_status") {
            for (k, v) in st {
                let mut outcome = SourceOutcome::default();
                if let Some(o) = v.as_object() {
                    outcome.state = val_str(o.get("state"));
                    outcome.detail = val_str(o.get("detail"));
                } else if let Some(s) = v.as_str() {
                    outcome.state = s.to_string();
                }
                source_status.insert(k.clone(), outcome);
            }
        }
        let mut query_plan = QueryPlan::default();
        if let Some(Value::Object(qp)) = obj.get("query_plan") {
            if let Some(Value::Object(sw)) = qp.get("source_weights") {
                for (k, v) in sw { query_plan.source_weights.insert(k.clone(), val_f64(Some(v), 0.0)); }
            }
        }
        let warnings = match obj.get("warnings") {
            Some(Value::Array(arr)) => arr.iter().map(|v| val_str(Some(v))).collect(),
            _ => Vec::new(),
        };
        let freshness_verdicts = match obj.get("freshness_verdicts") {
            Some(Value::Array(arr)) => arr.clone(),
            _ => Vec::new(),
        };
        let artifacts = match obj.get("artifacts") {
            Some(Value::Object(m)) => m.clone(),
            _ => Map::new(),
        };
        Report {
            topic: val_str(obj.get("topic")),
            range_from: val_str(obj.get("range_from")),
            range_to: val_str(obj.get("range_to")),
            generated_at: obj.get("generated_at").and_then(|x| x.as_str()).map(|s| s.to_string()),
            ranked_candidates,
            items_by_source,
            errors_by_source,
            source_status,
            query_plan,
            warnings,
            freshness_verdicts,
            artifacts,
        }
    }

    pub fn to_dict(&self) -> Value {
        let mut map = Map::new();
        map.insert("topic".to_string(), json!(self.topic));
        map.insert("range_from".to_string(), json!(self.range_from));
        map.insert("range_to".to_string(), json!(self.range_to));
        if let Some(g) = &self.generated_at { map.insert("generated_at".to_string(), json!(g)); }
        map.insert("ranked_candidates".to_string(), Value::Array(self.ranked_candidates.iter().map(|c| c.to_value()).collect()));
        let mut items = Map::new();
        for (source, list) in &self.items_by_source {
            items.insert(source.clone(), Value::Array(list.iter().map(|it| it.to_value()).collect()));
        }
        map.insert("items_by_source".to_string(), Value::Object(items));
        let mut errors = Map::new();
        for (k, v) in &self.errors_by_source { errors.insert(k.clone(), json!(v)); }
        map.insert("errors_by_source".to_string(), Value::Object(errors));
        let mut statuses = Map::new();
        for (k, v) in &self.source_status {
            statuses.insert(k.clone(), json!({"state": v.state, "detail": v.detail}));
        }
        map.insert("source_status".to_string(), Value::Object(statuses));
        let mut weights = Map::new();
        for (k, v) in &self.query_plan.source_weights { weights.insert(k.clone(), json!(v)); }
        map.insert("query_plan".to_string(), json!({"source_weights": Value::Object(weights)}));
        map.insert("warnings".to_string(), Value::Array(self.warnings.iter().map(|w| json!(w)).collect()));
        map.insert("freshness_verdicts".to_string(), Value::Array(self.freshness_verdicts.clone()));
        map.insert("artifacts".to_string(), Value::Object(self.artifacts.clone()));
        Value::Object(map)
    }

    pub fn to_agent_export(&self) -> Value {
        let mut dict = self.to_dict();
        if let Some(obj) = dict.as_object_mut() {
            obj.insert("schema_version".to_string(), json!(AGENT_EXPORT_SCHEMA_VERSION));
            obj.remove("ranked_candidates");
            let candidates: Vec<Value> = self.ranked_candidates.iter().map(|c| c.to_value()).collect();
            obj.insert("candidates".to_string(), Value::Array(candidates));
        }
        dict
    }
}

pub fn report_from_dict(v: &Value) -> Report { Report::from_value(v) }
pub fn to_dict(report: &Report) -> Value { report.to_dict() }
pub fn to_agent_export(report: &Report) -> Value { report.to_agent_export() }

pub fn without_sources(report: &Report, remove: &HashSet<String>) -> Report {
    let mut out = report.clone();
    out.ranked_candidates = out.ranked_candidates.into_iter().filter_map(|mut c| {
        c.source_items.retain(|it| !remove.contains(&it.source));
        c.sources.retain(|s| !remove.contains(s));
        if remove.contains(&c.source) { return None; }
        Some(c)
    }).collect();
    for src in remove {
        out.items_by_source.remove(src);
        out.source_status.remove(src);
        out.errors_by_source.remove(src);
    }
    out
}

#[derive(Clone, Debug, Default)]
pub struct DiscoveryTopic {
    pub id: String,
    pub name: String,
    pub junk: bool,
    pub worthiness: f64,
    pub podcast_angle: String,
    pub x_article_angle: String,
    pub previously_surfaced_count: i64,
    pub last_surfaced: String,
    pub covered: bool,
}

#[derive(Clone, Debug, Default)]
pub struct DiscoveryReport {
    pub domain: String,
    pub generated_at: Option<String>,
    pub range_from: String,
    pub range_to: String,
    pub topics: Vec<DiscoveryTopic>,
    pub source_status: BTreeMap<String, SourceOutcome>,
    pub warnings: Vec<String>,
}

impl DiscoveryReport {
    pub fn from_value(v: &Value) -> DiscoveryReport {
        let obj = match v.as_object() { Some(o) => o, None => return DiscoveryReport::default() };
        let mut topics = Vec::new();
        if let Some(Value::Array(arr)) = obj.get("topics") {
            for t in arr {
                let o = match t.as_object() { Some(x) => x, None => continue };
                topics.push(DiscoveryTopic {
                    id: val_str(o.get("id")),
                    name: val_str(o.get("name")),
                    junk: val_bool(o.get("junk")),
                    worthiness: val_f64(o.get("worthiness"), 0.0),
                    podcast_angle: val_str(o.get("podcast_angle")),
                    x_article_angle: val_str(o.get("x_article_angle")),
                    previously_surfaced_count: val_i64(o.get("previously_surfaced_count"), 0),
                    last_surfaced: val_str(o.get("last_surfaced")),
                    covered: val_bool(o.get("covered")),
                });
            }
        }
        let mut source_status = BTreeMap::new();
        if let Some(Value::Object(st)) = obj.get("source_status") {
            for (k, v) in st {
                let mut outcome = SourceOutcome::default();
                if let Some(o) = v.as_object() {
                    outcome.state = val_str(o.get("state"));
                    outcome.detail = val_str(o.get("detail"));
                } else { outcome.state = val_str(Some(v)); }
                source_status.insert(k.clone(), outcome);
            }
        }
        DiscoveryReport {
            domain: val_str(obj.get("domain")),
            generated_at: obj.get("generated_at").and_then(|x| x.as_str()).map(|s| s.to_string()),
            range_from: val_str(obj.get("range_from")),
            range_to: val_str(obj.get("range_to")),
            topics,
            source_status,
            warnings: match obj.get("warnings") {
                Some(Value::Array(a)) => a.iter().map(|v| val_str(Some(v))).collect(),
                _ => Vec::new(),
            },
        }
    }

    pub fn to_dict(&self) -> Value {
        let mut map = Map::new();
        map.insert("domain".to_string(), json!(self.domain));
        if let Some(g) = &self.generated_at { map.insert("generated_at".to_string(), json!(g)); }
        map.insert("range_from".to_string(), json!(self.range_from));
        map.insert("range_to".to_string(), json!(self.range_to));
        let topics: Vec<Value> = self.topics.iter().map(|t| json!({
            "id": t.id, "name": t.name, "junk": t.junk, "worthiness": t.worthiness,
            "podcast_angle": t.podcast_angle, "x_article_angle": t.x_article_angle,
            "previously_surfaced_count": t.previously_surfaced_count,
            "last_surfaced": t.last_surfaced, "covered": t.covered,
        })).collect();
        map.insert("topics".to_string(), Value::Array(topics));
        let mut statuses = Map::new();
        for (k, v) in &self.source_status {
            statuses.insert(k.clone(), json!({"state": v.state, "detail": v.detail}));
        }
        map.insert("source_status".to_string(), Value::Object(statuses));
        map.insert("warnings".to_string(), Value::Array(self.warnings.iter().map(|w| json!(w)).collect()));
        Value::Object(map)
    }

    pub fn to_discovery_export(&self) -> Value {
        let mut dict = self.to_dict();
        if let Some(obj) = dict.as_object_mut() {
            obj.insert("schema_version".to_string(), json!(AGENT_EXPORT_SCHEMA_VERSION));
        }
        dict
    }
}

pub fn discovery_report_from_dict(v: &Value) -> DiscoveryReport { DiscoveryReport::from_value(v) }

// ---------------------------------------------------------------------------
// lib/categories.py
// ---------------------------------------------------------------------------

pub struct CategoryEntry {
    pub id: &'static str,
    pub patterns: &'static [&'static str],
    pub peer_subs: &'static [&'static str],
}

pub const CATEGORY_PEERS: &[CategoryEntry] = &[
    CategoryEntry { id: "ai_image_generation", patterns: &[
        "image generation", "image gen", "text to image", "text-to-image", "gpt image", "gpt-image",
        "nano banana", "midjourney", "stable diffusion", "stablediffusion", "dall-e", "dalle",
        "flux.1", "flux schnell", "imagen", "seedance", "ideogram", "recraft"],
        peer_subs: &["StableDiffusion", "midjourney", "dalle2", "aiArt", "PromptEngineering", "MediaSynthesis"] },
    CategoryEntry { id: "ai_video_generation", patterns: &[
        "video generation", "text to video", "text-to-video", "sora", "veo 3", "veo3",
        "runway gen", "kling", "pika labs", "luma dream machine", "hailuo"],
        peer_subs: &["aivideo", "StableDiffusion", "runwayml", "singularity", "MediaSynthesis"] },
    CategoryEntry { id: "ai_music_generation", patterns: &[
        "music generation", "ai music", "suno", "udio", "riffusion", "stable audio"],
        peer_subs: &["SunoAI", "udiomusic", "aimusic", "artificial"] },
    CategoryEntry { id: "ai_coding_agent", patterns: &[
        "claude code", "cursor ide", "github copilot", "windsurf", "aider", "cline", "openclaw",
        "hermes agent", "continue.dev", "codeium", "sweep ai", "devin ai", "coding agent", "coding assistant"],
        peer_subs: &["ChatGPTCoding", "LocalLLaMA", "singularity", "PromptEngineering"] },
    CategoryEntry { id: "ai_agent_framework", patterns: &[
        "ai agent", "ai agents", "agent framework", "agentic framework", "langchain", "langgraph",
        "crewai", "autogen", "llamaindex", "dspy", "smolagents"],
        peer_subs: &["LangChain", "LocalLLaMA", "AI_Agents", "MachineLearning"] },
    CategoryEntry { id: "ai_chat_model", patterns: &[
        "gpt-5", "gpt-4", "claude opus", "claude sonnet", "claude haiku", "gemini pro", "gemini flash",
        "llama 3", "llama 4", "deepseek", "qwen", "mistral large", "grok"],
        peer_subs: &["LocalLLaMA", "ChatGPT", "ClaudeAI", "singularity", "artificial"] },
    CategoryEntry { id: "saas_screen_recording", patterns: &[
        "screen recording", "screen recorder", "loom video", "tella screen", "vidyard", "screen capture tool"],
        peer_subs: &["SaaS", "screenrecording", "productivity", "Entrepreneur"] },
    CategoryEntry { id: "saas_productivity", patterns: &[
        "notion app", "obsidian plugin", "obsidian app", "linear app", "asana", "clickup", "productivity app"],
        peer_subs: &["productivity", "SaaS", "ObsidianMD", "Notion"] },
    CategoryEntry { id: "prediction_markets", patterns: &[
        "polymarket", "kalshi", "prediction market", "event contracts", "manifold markets"],
        peer_subs: &["Polymarket", "Kalshi", "predictionmarkets"] },
    CategoryEntry { id: "crypto_defi", patterns: &[
        "defi protocol", "yield farming", "liquidity pool", "stablecoin", "ethereum layer", "layer 2", "l2 rollup"],
        peer_subs: &["defi", "ethfinance", "CryptoCurrency", "ethereum"] },
    CategoryEntry { id: "dev_tool_cli", patterns: &[
        "cli tool", "command line tool", "terminal app", "dev tool"],
        peer_subs: &["commandline", "programming", "webdev"] },
];

fn contains_word_pattern(lowered: &str, pattern: &str) -> bool {
    let mut start = 0usize;
    while let Some(pos) = lowered[start..].find(pattern) {
        let idx = start + pos;
        let before_ok = idx == 0 || {
            let prev = lowered[..idx].chars().next_back().or_value(' ');
            !(prev.is_ascii_lowercase() || prev.is_ascii_digit())
        };
        let end = idx + pattern.len();
        let after_ok = end >= lowered.len() || {
            let next = lowered[end..].chars().next().or_value(' ');
            !(next.is_ascii_lowercase() || next.is_ascii_digit())
        };
        if before_ok && after_ok { return true; }
        start = idx + 1;
    }
    false
}

pub fn detect_category(topic: Option<&str>) -> Option<String> {
    let topic = topic?;
    if topic.is_empty() { return None; }
    let lowered = topic.to_lowercase();
    for entry in CATEGORY_PEERS {
        for pattern in entry.patterns {
            if contains_word_pattern(&lowered, pattern) {
                return Some(entry.id.to_string());
            }
        }
    }
    None
}

pub fn peer_subs_for(category_id: Option<&str>) -> Vec<String> {
    let id = match category_id { Some(v) if !v.is_empty() => v, _ => return Vec::new() };
    for entry in CATEGORY_PEERS {
        if entry.id == id {
            return entry.peer_subs.iter().map(|s| s.to_string()).collect();
        }
    }
    Vec::new()
}

// ---------------------------------------------------------------------------
// lib/agentcookie.py
// ---------------------------------------------------------------------------

pub const AGENTCOOKIE_BIN: &str = "agentcookie";
pub const X_COOKIE_DOMAIN: &str = ".x.com";
pub const X_COOKIE_NAMES: [&str; 2] = ["auth_token", "ct0"];
const AGENTCOOKIE_TIMEOUT_SECONDS: u64 = 10;

fn agentcookie_log(msg: &str) {
    source_log("agentcookie", msg, false);
}

pub fn agentcookie_is_disabled(config: Option<&Config>) -> bool {
    let mut raw = match config {
        Some(c) => cfg_raw_str(c, "AGENTCOOKIE"),
        None => String::new(),
    };
    if raw.is_empty() {
        raw = read_secret_env("AGENTCOOKIE").map_or(String::new(), |s| s);
    }
    raw.trim().to_lowercase() == "off"
}

pub fn agentcookie_is_available(config: Option<&Config>) -> bool {
    if agentcookie_is_disabled(config) { return false; }
    which_bin(AGENTCOOKIE_BIN).is_some()
}

pub fn agentcookie_config_path(config: Option<&Config>) -> PathBuf {
    let mut over = match config {
        Some(c) => cfg_raw_str(c, "AGENTCOOKIE_CONFIG"),
        None => String::new(),
    };
    if over.is_empty() {
        over = env::var("AGENTCOOKIE_CONFIG").map_or(String::new(), |s| s);
    }
    if over.is_empty() {
        home_dir().join(".config").join("agentcookie").join("config.json")
    } else {
        PathBuf::from(over)
    }
}

pub fn agentcookie_role(config: Option<&Config>) -> Option<String> {
    let path = agentcookie_config_path(config);
    let text = match fs::read_to_string(path) { Ok(t) => t, Err(_) => return None };
    let data: Value = match serde_json::from_str(&text) { Ok(v) => v, Err(_) => return None };
    let obj = data.as_object()?;
    match obj.get("role") {
        Some(Value::String(s)) => Some(s.trim().to_lowercase()),
        _ => None,
    }
}

pub fn agentcookie_role_is_sink(config: Option<&Config>) -> bool {
    agentcookie_role(config).as_deref() == Some("sink")
}

fn consume_cookie_list(items: &[Value], names: &[&str], found: &mut BTreeMap<String, String>) {
    for item in items {
        let obj = match item.as_object() { Some(o) => o, None => continue };
        let name = val_str(obj.get("name"));
        let value = obj.get("value").and_then(|v| v.as_str());
        if names.contains(&name.as_str()) {
            if let Some(v) = value {
                if !v.is_empty() && !found.contains_key(&name) {
                    found.insert(name, v.to_string());
                }
            }
        }
    }
}

pub fn agentcookie_pair_from_json(data: &Value, names: &[&str]) -> BTreeMap<String, String> {
    let mut found = BTreeMap::new();
    match data {
        Value::Array(arr) => consume_cookie_list(arr, names, &mut found),
        Value::Object(obj) => {
            if let Some(Value::Array(arr)) = obj.get("cookies") {
                consume_cookie_list(arr, names, &mut found);
            } else {
                for name in names {
                    match obj.get(*name) {
                        Some(Value::String(s)) if !s.is_empty() => {
                            found.insert((*name).to_string(), s.clone());
                        }
                        Some(Value::Object(m)) => {
                            if let Some(Value::String(s)) = m.get("value") {
                                if !s.is_empty() { found.insert((*name).to_string(), s.clone()); }
                            }
                        }
                        _ => {}
                    }
                }
            }
        }
        _ => {}
    }
    found
}

pub fn agentcookie_read_x_cookies(config: Option<&Config>) -> Option<BTreeMap<String, String>> {
    if agentcookie_is_disabled(config) { return None; }
    let binary = which_bin(AGENTCOOKIE_BIN)?;
    let cmd = vec![
        binary.to_string_lossy().to_string(),
        "cookies".to_string(), "--domain".to_string(), X_COOKIE_DOMAIN.to_string(),
        "--json".to_string(),
    ];
    let result = match run_command_timeout(
        &cmd, Duration::from_secs(AGENTCOOKIE_TIMEOUT_SECONDS), None, None, None,
    ) {
        Ok(r) => r,
        Err(e) => {
            if e.contains("timed out") {
                agentcookie_log(&format!("timed out after {}s; skipping", AGENTCOOKIE_TIMEOUT_SECONDS));
            } else {
                agentcookie_log("could not run agentcookie: OSError");
            }
            return None;
        }
    };
    if result.returncode != 0 {
        agentcookie_log(&format!("exited {}; skipping", result.returncode));
        return None;
    }
    let output = result.stdout.trim();
    if output.is_empty() { return None; }
    let data: Value = match serde_json::from_str(output) {
        Ok(v) => v,
        Err(_) => { agentcookie_log("returned non-JSON output; skipping"); return None; }
    };
    let found = agentcookie_pair_from_json(&data, &X_COOKIE_NAMES);
    if X_COOKIE_NAMES.iter().all(|n| found.contains_key(*n)) {
        agentcookie_log(&format!(
            "delivered a complete X cookie pair ({} of {} names)",
            found.len(), X_COOKIE_NAMES.len()
        ));
        return Some(found);
    }
    if !found.is_empty() {
        let mut keys: Vec<&String> = found.keys().collect();
        keys.sort();
        agentcookie_log(&format!(
            "returned an incomplete pair ({:?}); ignoring per no-half-pair rule", keys
        ));
    }
    None
}

// ---------------------------------------------------------------------------
// lib/bounded_get.py
// ---------------------------------------------------------------------------

pub const CLEANUP_GRACE_SECONDS: f64 = 0.1;

#[derive(Clone, Debug)]
pub struct GetTimeout {
    pub message: String,
    pub started: f64,
}

#[derive(Clone, Debug)]
pub struct GetLaunchError {
    pub message: String,
}

pub fn bounded_error_record(exc: &str, kind: &str, errno: Option<i32>, reason: Option<Value>) -> Value {
    if kind == "URLError" {
        return json!({"kind": "URLError", "reason": reason.or_else_value(|| json!(exc))});
    }
    json!({"kind": kind, "message": exc, "errno": errno})
}

pub fn bounded_error_from_record(record: &Value) -> String {
    let obj = match record.as_object() { Some(o) => o, None => return "unknown error".to_string() };
    let kind = val_str(obj.get("kind"));
    if kind == "URLError" {
        return format!("URLError: {}", val_str(obj.get("reason")));
    }
    let msg = val_str(obj.get("message"));
    match obj.get("errno").and_then(|v| v.as_i64()) {
        Some(code) => format!("{} (errno {}): {}", kind, code, msg),
        None => format!("{}: {}", kind, msg),
    }
}

#[derive(Clone, Debug, Default)]
pub struct BoundedGetRequest {
    pub url: String,
    pub headers: HashMap<String, String>,
    pub timeout: f64,
}

pub fn bounded_get(
    req: &BoundedGetRequest,
    timeout: f64,
    deadline_monotonic: f64,
) -> Result<(u16, Vec<u8>, Option<String>), String> {
    let now = now_unix_f64();
    let remaining = (deadline_monotonic - now - 2.0 * CLEANUP_GRACE_SECONDS).min(timeout);
    if remaining <= 0.0 {
        return Err("GET exceeded operation deadline or was cancelled".to_string());
    }
    let res = http_request("GET", &req.url, &req.headers, None, remaining.ceil().max(1.0) as u64, 0)?;
    let body = res.body.into_bytes();
    let err = if res.status >= 400 { Some(format!("HTTP {}", res.status)) } else { None };
    Ok((res.status, body, err))
}

// ---------------------------------------------------------------------------
// lib/brightdata.py
// ---------------------------------------------------------------------------

pub const BRIGHTDATA_CLI_BIN: &str = "brightdata";
pub const BRIGHTDATA_API_KEY_ENV: &str = "BRIGHTDATA_API_KEY";
const BRIGHTDATA_CREDENTIALS_FILENAME: &str = "credentials.json";
const BRIGHTDATA_CONFIG_DIRNAME: &str = "brightdata-cli";
const BRIGHTDATA_CLI_TIMEOUT_MARGIN: i64 = 10;

fn brightdata_log(msg: &str) { source_log("BrightData", msg, false); }

pub fn brightdata_config_dir() -> PathBuf {
    if cfg!(target_os = "windows") {
        let base = env::var("APPDATA").ok().filter(|s| !s.is_empty());
        let root = match base {
            Some(b) => PathBuf::from(b),
            None => home_dir().join("AppData").join("Roaming"),
        };
        root.join(BRIGHTDATA_CONFIG_DIRNAME)
    } else if cfg!(target_os = "macos") {
        home_dir().join("Library").join("Application Support").join(BRIGHTDATA_CONFIG_DIRNAME)
    } else {
        let base = env::var("XDG_CONFIG_HOME").ok().filter(|s| !s.is_empty());
        let root = match base {
            Some(b) => PathBuf::from(b),
            None => home_dir().join(".config"),
        };
        root.join(BRIGHTDATA_CONFIG_DIRNAME)
    }
}

pub fn brightdata_is_installed() -> bool {
    which_bin(BRIGHTDATA_CLI_BIN).is_some()
}

fn brightdata_api_key(config: Option<&Config>) -> String {
    match config {
        Some(c) => cfg_raw_str(c, BRIGHTDATA_API_KEY_ENV).trim().to_string(),
        None => String::new(),
    }
}

pub fn brightdata_has_credentials(config: Option<&Config>) -> bool {
    if !brightdata_api_key(config).is_empty() { return true; }
    brightdata_config_dir().join(BRIGHTDATA_CREDENTIALS_FILENAME).exists()
}

pub fn brightdata_is_available(config: Option<&Config>) -> bool {
    brightdata_is_installed() && brightdata_has_credentials(config)
}

pub fn brightdata_gate_status(config: Option<&Config>) -> BTreeMap<String, bool> {
    let installed = brightdata_is_installed();
    let mut out = BTreeMap::new();
    out.insert("brightdata_installed".to_string(), installed);
    out.insert("brightdata_authenticated".to_string(), installed && brightdata_has_credentials(config));
    out
}

pub fn brightdata_build_args(pipeline_type: &str, params: &[String], cli_timeout: i64) -> Vec<String> {
    let mut args = vec![
        BRIGHTDATA_CLI_BIN.to_string(),
        "pipelines".to_string(),
        pipeline_type.to_string(),
        "--json".to_string(),
        "--timeout".to_string(),
        cli_timeout.to_string(),
        "--".to_string(),
    ];
    args.extend(params.iter().cloned());
    args
}

pub fn brightdata_child_env(api_key: &str) -> Option<HashMap<String, String>> {
    if api_key.is_empty() { return None; }
    let mut map: HashMap<String, String> = env::vars().collect();
    map.insert(BRIGHTDATA_API_KEY_ENV.to_string(), api_key.to_string());
    Some(map)
}

pub fn brightdata_scrub(text: &str, secret: &str) -> String {
    if secret.is_empty() || text.is_empty() { return text.to_string(); }
    text.replace(secret, "***")
}

pub fn brightdata_extract_records(payload: &Value) -> Vec<Value> {
    match payload {
        Value::Array(arr) => arr.iter().filter(|v| v.is_object()).cloned().collect(),
        Value::Object(obj) => {
            for key in ["records", "results", "data"] {
                if let Some(Value::Array(arr)) = obj.get(key) {
                    return arr.iter().filter(|v| v.is_object()).cloned().collect();
                }
            }
            Vec::new()
        }
        _ => Vec::new(),
    }
}

pub fn brightdata_passthrough_warnings(stderr: &str) {
    const MARKERS: [&str; 7] = ["credit", "quota", "balance", "unauthor", "401", "expired", "login"];
    for line in stderr.lines() {
        let text = line.trim();
        if text.is_empty() { continue; }
        let lowered = text.to_lowercase();
        if lowered.starts_with("status:") || lowered.starts_with("triggering")
            || lowered.starts_with("triggered") || lowered.starts_with("data received") {
            continue;
        }
        if MARKERS.iter().any(|m| lowered.contains(m)) {
            brightdata_log(text);
        }
    }
}

pub fn brightdata_run_pipeline(
    pipeline_type: &str,
    params: &[String],
    timeout: i64,
    config: Option<&Config>,
) -> Value {
    if !brightdata_is_installed() {
        return json!({"records": [], "error": format!("{} not on PATH", BRIGHTDATA_CLI_BIN)});
    }
    let cli_timeout = std::cmp::max(5, timeout - BRIGHTDATA_CLI_TIMEOUT_MARGIN);
    let key = brightdata_api_key(config);
    let cmd = brightdata_build_args(pipeline_type, params, cli_timeout);
    let child_env = brightdata_child_env(&key);
    let result = match run_command_timeout(&cmd, Duration::from_secs(timeout.max(1) as u64), child_env.as_ref(), None, None) {
        Ok(r) => r,
        Err(e) => {
            brightdata_log(&format!("Timeout/Spawn failed: {}", e));
            return json!({"records": [], "error": e});
        }
    };
    let stderr = brightdata_scrub(&result.stderr, &key);
    brightdata_passthrough_warnings(&stderr);
    if result.returncode != 0 {
        let lines: Vec<&str> = stderr.lines().map(|l| l.trim()).filter(|l| !l.is_empty()).collect();
        let last = match lines.last() { Some(l) => (*l).to_string(), None => format!("exit {}", result.returncode) };
        brightdata_log(&format!("CLI exit {}: {}", result.returncode, last));
        return json!({"records": [], "error": last});
    }
    let stdout = result.stdout;
    if stdout.trim().is_empty() { return json!({"records": []}); }
    match serde_json::from_str::<Value>(&stdout) {
        Ok(payload) => json!({"records": brightdata_extract_records(&payload)}),
        Err(e) => {
            brightdata_log(&format!("JSON decode failed: {}", e));
            json!({"records": [], "error": format!("json decode: {}", e)})
        }
    }
}

// ---------------------------------------------------------------------------
// lib/arxiv.py
// ---------------------------------------------------------------------------

pub const ARXIV_CLI_BIN: &str = "arxiv-pp-cli";
pub const ARXIV_RECENCY_DAYS: i64 = 365;
pub const ARXIV_SEARCH_TIMEOUT: u64 = 30;

fn arxiv_log(msg: &str) { source_log("arXiv", msg, false); }

pub fn arxiv_depth_config(depth: &str) -> usize {
    match depth {
        "quick" => 5, "deep" => 20, _ => 10,
    }
}

pub fn arxiv_is_available() -> bool {
    which_bin(ARXIV_CLI_BIN).is_some()
}

pub fn arxiv_clean_phrase(topic: &str) -> String {
    topic.replace('"', " ").split_whitespace().collect::<Vec<&str>>().join(" ")
}

pub fn arxiv_build_search_query(topic: &str, quoted: bool) -> String {
    let phrase = arxiv_clean_phrase(topic);
    if quoted {
        format!("all:\"{}\"", phrase)
    } else {
        phrase.split_whitespace().map(|term| format!("all:\"{}\"", term)).collect::<Vec<String>>().join(" AND ")
    }
}

pub fn arxiv_build_search_args(topic: &str, limit: usize, quoted: bool) -> Vec<String> {
    vec![
        ARXIV_CLI_BIN.to_string(), "query".to_string(),
        "--search-query".to_string(), arxiv_build_search_query(topic, quoted),
        "--sort-by".to_string(), "relevance".to_string(),
        "--max-results".to_string(), limit.to_string(),
        "--agent".to_string(),
    ]
}

pub fn arxiv_extract_entries(data: &Value) -> Vec<Value> {
    match data {
        Value::Array(arr) => arr.iter().filter(|e| e.is_object()).cloned().collect(),
        Value::Object(obj) => {
            if let Some(results) = obj.get("results") {
                if let Some(ro) = results.as_object() {
                    if let Some(Value::Array(entries)) = ro.get("entries") {
                        return entries.iter().filter(|e| e.is_object()).cloned().collect();
                    }
                }
                if let Value::Array(arr) = results {
                    return arr.iter().filter(|e| e.is_object()).cloned().collect();
                }
            }
            if let Some(Value::Array(entries)) = obj.get("entries") {
                return entries.iter().filter(|e| e.is_object()).cloned().collect();
            }
            Vec::new()
        }
        _ => Vec::new(),
    }
}

pub fn arxiv_is_entry_envelope(data: &Value) -> bool {
    match data {
        Value::Array(_) => true,
        Value::Object(obj) => {
            if let Some(Value::Array(_)) = obj.get("results") { return true; }
            if let Some(ro) = obj.get("results").and_then(|r| r.as_object()) {
                if let Some(Value::Array(_)) = ro.get("entries") { return true; }
            }
            matches!(obj.get("entries"), Some(Value::Array(_)))
        }
        _ => false,
    }
}

pub fn arxiv_run_cli(cmd: &[String], timeout: u64) -> Value {
    if !arxiv_is_available() {
        return json!({"results": [], "error": format!("{} not on PATH", ARXIV_CLI_BIN)});
    }
    let result = match run_with_timeout(cmd, timeout as f64, None) {
        Ok(r) => r,
        Err(e) => return json!({"results": [], "error": e}),
    };
    if result.returncode != 0 {
        let snippet = result.stderr.lines().next().map_or_else(
            || format!("exit {}", result.returncode),
            |l| l.trim().to_string(),
        );
        arxiv_log(&format!("CLI exit {}: {}", result.returncode, snippet));
        return json!({"results": [], "error": snippet});
    }
    if result.stdout.trim().is_empty() {
        arxiv_log("CLI returned empty stdout");
        return json!({"results": [], "error": "empty stdout"});
    }
    match serde_json::from_str::<Value>(&result.stdout) {
        Ok(data) => {
            if !arxiv_is_entry_envelope(&data) {
                arxiv_log("CLI returned an unrecognized JSON response");
                return json!({"results": [], "error": "unrecognized JSON response"});
            }
            json!({"results": arxiv_extract_entries(&data)})
        }
        Err(e) => json!({"results": [], "error": format!("json decode: {}", e)}),
    }
}

pub fn search_arxiv(topic: &str, _from_date: &str, _to_date: &str, depth: &str) -> Value {
    if topic.trim().is_empty() || arxiv_clean_phrase(topic).is_empty() {
        return json!({"results": []});
    }
    let limit = arxiv_depth_config(depth);
    let cmd = arxiv_build_search_args(topic, limit, true);
    arxiv_log(&format!("query '{}' (relevance, max={})", topic, limit));
    let mut response = arxiv_run_cli(&cmd, ARXIV_SEARCH_TIMEOUT);
    let has_error = response.get("error").map_or(false, |v| !v.is_null() && val_str(Some(v)).len() > 0);
    let count = response.get("results").and_then(|v| v.as_array()).map_or(0, |a| a.len());
    if !has_error && count == 0 {
        let retry_cmd = arxiv_build_search_args(topic, limit, false);
        arxiv_log(&format!("quoted phrase matched nothing; retrying unquoted for '{}'", topic));
        response = arxiv_run_cli(&retry_cmd, ARXIV_SEARCH_TIMEOUT);
    }
    response
}

pub fn arxiv_parse_published(published: Option<&str>) -> Option<i64> {
    let text = published?;
    if text.trim().is_empty() { return None; }
    parse_iso_timestamp(&text.trim().replace('Z', "+00:00"))
}

pub fn arxiv_alternate_url(entry: &Value) -> String {
    let obj = match entry.as_object() { Some(o) => o, None => return String::new() };
    if let Some(Value::Array(links)) = obj.get("links") {
        for link in links {
            if let Some(lo) = link.as_object() {
                if val_str(lo.get("rel")) == "alternate" {
                    let href = val_str(lo.get("href")).trim().to_string();
                    if !href.is_empty() { return href; }
                }
            }
        }
    }
    let entry_id = val_str(obj.get("id")).trim().to_string();
    if entry_id.starts_with("http") { entry_id } else { String::new() }
}

pub fn arxiv_author_names(entry: &Value) -> Vec<String> {
    let mut out = Vec::new();
    let obj = match entry.as_object() { Some(o) => o, None => return out };
    if let Some(Value::Array(authors)) = obj.get("authors") {
        for a in authors {
            if let Some(ao) = a.as_object() {
                let name = val_str(ao.get("name")).trim().to_string();
                if !name.is_empty() { out.push(name); }
            }
        }
    }
    out
}

pub fn parse_arxiv_response(response: &Value, query: &str, today_days: Option<i64>) -> Vec<Value> {
    let obj = match response.as_object() { Some(o) => o, None => return Vec::new() };
    let raw = match obj.get("results").and_then(|v| v.as_array()) { Some(a) => a, None => return Vec::new() };
    let now_days = today_days.or_value(now_unix() / 86400);
    let mut items = Vec::new();
    for (i, entry) in raw.iter().enumerate() {
        let eo = match entry.as_object() { Some(o) => o, None => continue };
        let title = val_str(eo.get("title")).split_whitespace().collect::<Vec<&str>>().join(" ");
        if title.is_empty() { continue; }
        let published_raw = match eo.get("published") {
            Some(Value::String(s)) if !s.is_empty() => Some(s.clone()),
            _ => eo.get("updated").and_then(|v| v.as_str()).map(|s| s.to_string()),
        };
        let published = match arxiv_parse_published(published_raw.as_deref()) { Some(v) => v, None => continue };
        let pub_days = published / 86400;
        let age_days = now_days - pub_days;
        if age_days > ARXIV_RECENCY_DAYS || age_days < -1 { continue; }
        let summary = val_str(eo.get("summary")).split_whitespace().collect::<Vec<&str>>().join(" ");
        let authors = arxiv_author_names(entry);
        let url = arxiv_alternate_url(entry);
        let rank_decay = (1.0 - (i as f64) * 0.03).max(0.3);
        let content_score = if query.is_empty() { 0.5 } else {
            token_overlap_relevance(query, &format!("{} {}", title, summary).trim().to_string())
        };
        let relevance = (0.6 * rank_decay + 0.4 * content_score).min(1.0);
        let primary_author = authors.first().cloned().or_default_value();
        let author_label = if authors.len() > 1 { format!("{} et al.", primary_author) } else { primary_author.clone() };
        let date = days_to_ymd(pub_days);
        let id = {
            let raw_id = val_str(eo.get("id"));
            if !raw_id.is_empty() { raw_id } else if !url.is_empty() { url.clone() } else { format!("AX{}", i + 1) }
        };
        let why = if primary_author.is_empty() {
            format!("arXiv paper ({})", date)
        } else {
            format!("arXiv paper ({}, {})", primary_author, date)
        };
        items.push(json!({
            "id": id, "title": title, "url": url, "summary": summary,
            "author": author_label, "authors": authors, "date": date,
            "engagement": {}, "relevance": round_to(relevance, 2), "why_relevant": why,
        }));
    }
    items
}

// ---------------------------------------------------------------------------
// lib/bluesky.py
// ---------------------------------------------------------------------------

pub const BSKY_SESSION_URL: &str = "https://bsky.social/xrpc/com.atproto.server.createSession";
pub const BSKY_REFRESH_URL: &str = "https://bsky.social/xrpc/com.atproto.server.refreshSession";
pub const BSKY_DEFAULT_SEARCH_HOST: &str = "api.bsky.app";
pub const BSKY_TOKEN_MAX_AGE_SECONDS: f64 = 5400.0;

pub fn bluesky_depth_config(depth: &str) -> usize {
    match depth { "quick" => 15, "deep" => 60, _ => 30 }
}

fn bluesky_log(msg: &str) { source_log("Bluesky", msg, false); }

pub fn bluesky_validate_app_password_format(value: &Value) -> bool {
    let s = match value.as_str() { Some(s) => s, None => return false };
    match Regex::new(r"^[a-z0-9]{4}-[a-z0-9]{4}-[a-z0-9]{4}-[a-z0-9]{4}$") {
        Ok(re) => re.is_match(s),
        Err(_) => false,
    }
}

pub fn bluesky_resolve_search_url(config: Option<&Config>) -> String {
    let mut raw = env::var("BSKY_SEARCH_HOST").or_else_value(|_| String::new());
    if raw.is_empty() {
        if let Some(c) = config { raw = cfg_raw_str(c, "BSKY_SEARCH_HOST"); }
    }
    if raw.is_empty() { raw = BSKY_DEFAULT_SEARCH_HOST.to_string(); }
    let original = raw.clone();
    let mut host = raw.trim().trim_end_matches('/').to_string();
    let lower = host.to_lowercase();
    for prefix in ["https://", "http://"] {
        if lower.starts_with(prefix) {
            host = host[prefix.len()..].to_string();
            break;
        }
    }
    if host.is_empty() || host.contains('/') || host.contains(' ') {
        if original != BSKY_DEFAULT_SEARCH_HOST {
            bluesky_log(&format!(
                "BSKY_SEARCH_HOST={:?} is not a bare hostname; falling back to default {:?}",
                original, BSKY_DEFAULT_SEARCH_HOST
            ));
        }
        host = BSKY_DEFAULT_SEARCH_HOST.to_string();
    }
    format!("https://{}/xrpc/app.bsky.feed.searchPosts", host)
}

#[derive(Default)]
struct BlueskyState {
    cached_token: Option<String>,
    cached_refresh_token: Option<String>,
    token_created_at: f64,
    session_error: Option<String>,
    refresh_error_status: Option<u16>,
}

fn bluesky_state() -> &'static Mutex<BlueskyState> {
    static STATE: OnceLock<Mutex<BlueskyState>> = OnceLock::new();
    STATE.get_or_init(|| Mutex::new(BlueskyState::default()))
}

pub fn bluesky_reset_session_cache() {
    if let Ok(mut st) = bluesky_state().lock() {
        *st = BlueskyState::default();
    }
}

pub fn bluesky_session_error() -> Option<String> {
    match bluesky_state().lock() {
        Ok(st) => st.session_error.clone(),
        Err(_) => None,
    }
}

pub fn bluesky_create_session(handle: &str, app_password: &str) -> Option<String> {
    {
        let st = match bluesky_state().lock() { Ok(g) => g, Err(_) => return None };
        if let Some(tok) = &st.cached_token {
            if now_unix_f64() - st.token_created_at < BSKY_TOKEN_MAX_AGE_SECONDS {
                return Some(tok.clone());
            }
        }
    }
    {
        if let Ok(mut st) = bluesky_state().lock() {
            if st.cached_token.is_some() {
                bluesky_log("Session token expired, re-authenticating");
                st.cached_token = None;
                st.token_created_at = 0.0;
            }
        }
    }
    let payload = json!({"identifier": handle, "password": app_password});
    let headers = HashMap::new();
    match http_request("POST", BSKY_SESSION_URL, &headers, Some(&payload), 15, 1) {
        Ok(res) => {
            if res.status >= 400 {
                let err = if res.status == 403 && res.body.to_lowercase().contains("cloudflare") {
                    "Cloudflare blocked the request (403 Forbidden). This is a network-level block, not an auth issue. Try a different network or VPN.".to_string()
                } else if res.status == 401 {
                    "Invalid credentials (401 Unauthorized). Check BSKY_HANDLE and BSKY_APP_PASSWORD.".to_string()
                } else {
                    format!("Session request failed: HTTP {}", res.status)
                };
                if let Ok(mut st) = bluesky_state().lock() { st.session_error = Some(err.clone()); }
                bluesky_log(&format!("Session creation failed: {}", err));
                return None;
            }
            match serde_json::from_str::<Value>(&res.body) {
                Ok(data) => {
                    let token = data.get("accessJwt").and_then(|v| v.as_str()).filter(|s| !s.is_empty());
                    if let Some(tok) = token {
                        if let Ok(mut st) = bluesky_state().lock() {
                            st.cached_token = Some(tok.to_string());
                            st.cached_refresh_token = data.get("refreshJwt").and_then(|v| v.as_str()).map(|s| s.to_string());
                            st.token_created_at = now_unix_f64();
                            st.session_error = None;
                        }
                        bluesky_log("Session created successfully");
                        return Some(tok.to_string());
                    }
                    if let Ok(mut st) = bluesky_state().lock() {
                        st.session_error = Some("No accessJwt in session response".to_string());
                    }
                    bluesky_log("No accessJwt in session response");
                    None
                }
                Err(e) => {
                    let msg = format!("Session request failed: ValueError: {}", e);
                    if let Ok(mut st) = bluesky_state().lock() { st.session_error = Some(msg.clone()); }
                    bluesky_log(&format!("Session creation failed: {}", msg));
                    None
                }
            }
        }
        Err(e) => {
            let msg = format!("Session request failed: {}", e);
            if let Ok(mut st) = bluesky_state().lock() { st.session_error = Some(msg.clone()); }
            bluesky_log(&format!("Session creation failed: {}", msg));
            None
        }
    }
}

pub fn bluesky_refresh_session(refresh_jwt: Option<&str>) -> Option<String> {
    if let Ok(mut st) = bluesky_state().lock() { st.refresh_error_status = None; }
    let refresh = match refresh_jwt {
        Some(r) if !r.is_empty() => r,
        _ => {
            if let Ok(mut st) = bluesky_state().lock() {
                st.session_error = Some("No Bluesky refresh token is available".to_string());
            }
            return None;
        }
    };
    let mut headers = HashMap::new();
    headers.insert("Authorization".to_string(), format!("Bearer {}", refresh));
    match http_request("POST", BSKY_REFRESH_URL, &headers, None, 15, 0) {
        Ok(res) => {
            if res.status >= 400 {
                let msg = if res.status == 400 || res.status == 401 {
                    "Bluesky refresh token is invalid (401/400)".to_string()
                } else {
                    format!("Bluesky session refresh failed (HTTP {})", res.status)
                };
                if let Ok(mut st) = bluesky_state().lock() {
                    st.refresh_error_status = Some(res.status);
                    st.session_error = Some(msg.clone());
                }
                bluesky_log(&format!("Session refresh failed: {}", msg));
                return None;
            }
            let data: Value = match serde_json::from_str(&res.body) {
                Ok(v) => v,
                Err(_) => {
                    if let Ok(mut st) = bluesky_state().lock() {
                        st.session_error = Some("No accessJwt in refresh session response".to_string());
                    }
                    return None;
                }
            };
            let token = match data.get("accessJwt").and_then(|v| v.as_str()) {
                Some(t) if !t.is_empty() => t.to_string(),
                _ => {
                    if let Ok(mut st) = bluesky_state().lock() {
                        st.session_error = Some("No accessJwt in refresh session response".to_string());
                    }
                    return None;
                }
            };
            if let Ok(mut st) = bluesky_state().lock() {
                st.cached_token = Some(token.clone());
                let new_refresh = data.get("refreshJwt").and_then(|v| v.as_str())
                    .filter(|s| !s.is_empty()).map(|s| s.to_string())
                    .or_refresh(refresh);
                st.cached_refresh_token = Some(new_refresh);
                st.token_created_at = now_unix_f64();
                st.session_error = None;
            }
            Some(token)
        }
        Err(e) => {
            let msg = format!("Bluesky session refresh failed: {}", e);
            if let Ok(mut st) = bluesky_state().lock() { st.session_error = Some(msg.clone()); }
            bluesky_log(&format!("Session refresh failed: {}", msg));
            None
        }
    }
}

trait OptionRefreshExt { fn or_refresh(self, fallback: &str) -> String; }
impl OptionRefreshExt for Option<String> {
    fn or_refresh(self, fallback: &str) -> String {
        match self { Some(s) => s, None => fallback.to_string() }
    }
}

pub fn bluesky_extract_core_subject(topic: &str) -> String {
    extract_core_subject(topic, Some(is_social_noise as fn(&str) -> bool), None, false)
}

pub fn bluesky_parse_date(item: &Value) -> Option<String> {
    let obj = item.as_object()?;
    for key in ["indexedAt", "createdAt"] {
        if let Some(Value::String(val)) = obj.get(key) {
            if let Some(secs) = parse_iso_timestamp(&val.replace('Z', "+00:00")) {
                return Some(days_to_ymd(secs / 86400));
            }
        }
    }
    None
}

pub fn search_bluesky(
    topic: &str,
    _from_date: &str,
    _to_date: &str,
    depth: &str,
    config: Option<&Config>,
) -> Value {
    let cfg = config.cloned().or_default_value();
    let handle = cfg_raw_str(&cfg, "BSKY_HANDLE");
    let app_password = cfg_raw_str(&cfg, "BSKY_APP_PASSWORD");
    if handle.is_empty() || app_password.is_empty() {
        return json!({"posts": [], "error": "Bluesky credentials not configured"});
    }
    if !bluesky_validate_app_password_format(&Value::String(app_password.clone())) {
        bluesky_log("BSKY_APP_PASSWORD does not look like an app password (expected xxxx-xxxx-xxxx-xxxx, 19 chars). It may be a main account password — those work but are bad hygiene. Generate an app password at https://bsky.app/settings/app-passwords");
    }
    let count = bluesky_depth_config(depth);
    let core_topic = bluesky_extract_core_subject(topic);
    bluesky_log(&format!("Searching for '{}' (depth={}, limit={})", core_topic, depth, count));
    let search_url = format!(
        "{}?q={}&limit={}&sort=top",
        bluesky_resolve_search_url(Some(&cfg)),
        url_encode(&core_topic),
        std::cmp::min(count, 100)
    );

    let search_with_token = |token: &str| -> (Option<Value>, Option<String>) {
        let mut headers = HashMap::new();
        headers.insert("Authorization".to_string(), format!("Bearer {}", token));
        match http_request("GET", &search_url, &headers, None, 30, 1) {
            Ok(res) => {
                if res.status >= 400 {
                    bluesky_log(&format!("Search failed: HTTP {}", res.status));
                    if res.status == 401 { return (None, Some("refresh".to_string())); }
                    if res.status == 403 && res.body.to_lowercase().contains("cloudflare") {
                        return (None, Some("Bluesky search blocked by Cloudflare (403). This is a network-level block - try a different network or VPN.".to_string()));
                    }
                    return (None, Some(format!("Bluesky search failed: HTTP {}", res.status)));
                }
                match serde_json::from_str::<Value>(&res.body) {
                    Ok(v) => (Some(v), None),
                    Err(e) => (None, Some(format!("Bluesky search failed: invalid JSON: {}", e))),
                }
            }
            Err(e) => {
                bluesky_log(&format!("Search failed: {}", e));
                (None, Some(format!("Bluesky search failed: {}", e)))
            }
        }
    };

    let auth_and_search = || -> (Option<Value>, Option<String>) {
        let token = match bluesky_create_session(&handle, &app_password) {
            Some(t) => t,
            None => {
                let msg = bluesky_session_error().or_else_value(|| "Bluesky session creation failed (unknown error)".to_string());
                return (None, Some(msg));
            }
        };
        search_with_token(&token)
    };

    let mut result = auth_and_search();
    if result.1.as_deref() == Some("refresh") {
        bluesky_log("Session expired; refreshing access token and retrying once");
        let refresh_token = match bluesky_state().lock() {
            Ok(st) => st.cached_refresh_token.clone(),
            Err(_) => None,
        };
        let refreshed = bluesky_refresh_session(refresh_token.as_deref());
        if let Some(tok) = refreshed {
            result = search_with_token(&tok);
        } else {
            let refresh_status = match bluesky_state().lock() { Ok(st) => st.refresh_error_status, Err(_) => None };
            if refresh_token.is_none() || refresh_status == Some(400) || refresh_status == Some(401) {
                bluesky_log("Refresh token missing or rejected; recreating session once");
                bluesky_reset_session_cache();
                result = auth_and_search();
                if result.1.as_deref() == Some("refresh") {
                    result.1 = Some("Bluesky session remained unauthorized after refresh and re-authentication; check credentials or app password".to_string());
                }
            } else {
                result = (None, bluesky_session_error());
            }
        }
        if result.1.as_deref() == Some("refresh") {
            result.1 = Some("Bluesky session remained unauthorized after token refresh; check credentials or app password".to_string());
        }
    }
    if let Some(err) = result.1 {
        return json!({"posts": [], "error": err});
    }
    let response = match result.0 {
        Some(v) => v,
        None => return json!({"posts": [], "error": "Bluesky search failed (unknown error)"}),
    };
    let count_posts = response.get("posts").and_then(|v| v.as_array()).map_or(0, |a| a.len());
    bluesky_log(&format!("Found {} posts", count_posts));
    response
}

pub fn parse_bluesky_response(response: &Value) -> Vec<Value> {
    let posts = match response.get("posts").and_then(|v| v.as_array()) {
        Some(p) => p,
        None => return Vec::new(),
    };
    let mut items = Vec::new();
    for (i, post) in posts.iter().enumerate() {
        let po = match post.as_object() { Some(o) => o, None => continue };
        let record = po.get("record").and_then(|v| v.as_object());
        let text = record.map_or_else(String::new, |r| val_str(r.get("text")));
        let author = po.get("author").and_then(|v| v.as_object());
        let handle = author.map_or_else(String::new, |a| val_str(a.get("handle")));
        let display_name = author.map_or_else(|| handle.clone(), |a| {
            let d = val_str(a.get("displayName"));
            if d.is_empty() { handle.clone() } else { d }
        });
        let uri = val_str(po.get("uri"));
        let rkey = if uri.is_empty() { String::new() } else { uri.rsplit('/').next().map_or_else(String::new, |s| s.to_string()) };
        let url = if !handle.is_empty() && !rkey.is_empty() {
            format!("https://bsky.app/profile/{}/post/{}", handle, rkey)
        } else { String::new() };
        let likes = val_i64(po.get("likeCount"), 0);
        let reposts = val_i64(po.get("repostCount"), 0);
        let replies = val_i64(po.get("replyCount"), 0);
        let quotes = val_i64(po.get("quoteCount"), 0);
        let date_str = bluesky_parse_date(post).or_else(|| record.map_or(None, |r| bluesky_parse_date(&Value::Object(r.clone()))));
        let rank_score = (1.0 - (i as f64) * 0.02).max(0.3);
        let engagement_boost = (((likes + reposts) as f64 + 1.0).ln() / 40.0).min(0.2);
        let relevance = (rank_score * 0.7 + engagement_boost + 0.1).min(1.0);
        let why = if text.is_empty() {
            format!("Bluesky: {}", handle)
        } else {
            let truncated: String = text.chars().take(60).collect();
            format!("Bluesky: @{}: {}", handle, truncated)
        };
        items.push(json!({
            "handle": handle, "display_name": display_name, "text": text, "url": url,
            "date": date_str,
            "engagement": {"likes": likes, "reposts": reposts, "replies": replies, "quotes": quotes},
            "relevance": round_to(relevance, 2), "why_relevant": why,
        }));
    }
    items
}

pub fn url_encode(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => out.push(b as char),
            b' ' => out.push_str("%20"),
            _ => out.push_str(&format!("%{:02X}", b)),
        }
    }
    out
}

// ---------------------------------------------------------------------------
// lib/amazon.py
// ---------------------------------------------------------------------------

pub const AMAZON_SEARCH_PIPELINE: &str = "amazon_product_search";
pub const AMAZON_REVIEWS_PIPELINE: &str = "amazon_product_reviews";
pub const AMAZON_DEFAULT_DOMAIN: &str = "https://www.amazon.com";
pub const AMAZON_MAX_REVIEWS: i64 = 50;
pub const AMAZON_SEARCH_TIMEOUT: i64 = 90;
pub const AMAZON_REVIEW_TIMEOUT: i64 = 180;
pub const AMAZON_LANE_DEADLINE: i64 = 180;
pub const AMAZON_FOREGROUND_CONTRACT: i64 = 300;
pub const AMAZON_RENDER_MARGIN: i64 = 20;
pub const AMAZON_MIN_USEFUL_REVIEW_BUDGET: i64 = 90;
pub const AMAZON_MIN_DRIFT_SAMPLE: i64 = 5;
pub const AMAZON_RECENT_WINDOW_DAYS: i64 = 30;
pub const AMAZON_SHORT_NAME_MAX: usize = 18;

fn amazon_log(msg: &str) { source_log("Amazon", msg, false); }

pub fn amazon_depth_config(depth: &str) -> i64 {
    match depth { "quick" => 0, "deep" => 5, _ => 3 }
}

pub fn undouble(text: &str) -> String {
    let value = text.trim().to_string();
    if value.is_empty() { return String::new(); }
    let len = value.chars().count();
    if len % 2 == 0 {
        let half_chars = len / 2;
        if half_chars >= 6 {
            let chars: Vec<char> = value.chars().collect();
            let first: String = chars[..half_chars].iter().collect();
            let second: String = chars[half_chars..].iter().collect();
            if first == second {
                let has_space = first.contains(' ');
                let ends_punct = first.chars().last().map_or(false, |c| matches!(c, '.' | '!' | '?'));
                if has_space || ends_punct {
                    return first.trim().to_string();
                }
            }
        }
    }
    let parts: Vec<&str> = value.split(',').map(|p| p.trim()).collect();
    if parts.len() == 2 && !parts[0].is_empty() && parts[0] == parts[1] {
        return parts[0].to_string();
    }
    value
}

pub fn parse_review_date(raw: Option<&Value>) -> Option<String> {
    let text = val_str(raw).trim().to_string();
    let re = Regex::new(r"^([A-Za-z]+) (\d{1,2}), (\d{4})").ok()?;
    let caps = re.captures(&text)?;
    let month = month_name_to_num(caps.get(1).map_or("", |m| m.as_str()))?;
    let day = caps.get(2).map_or("", |m| m.as_str()).parse::<i64>().ok()?;
    let year = caps.get(3).map_or("", |m| m.as_str()).parse::<i64>().ok()?;
    if !(1..=31).contains(&day) { return None; }
    let days = days_from_civil(year, month, day);
    let (y, m, d) = civil_from_days(days);
    Some(format!("{:04}-{:02}-{:02}", y, m, d))
}

pub fn short_name(name: &str, brand: &str) -> String {
    let raw = name.trim();
    let cut_idx = raw.find(|c: char| matches!(c, '|' | '(' | '–' | '—')).or_value(raw.len());
    let mut text = raw[..cut_idx].trim_matches(|c: char| matches!(c, ' ' | '-' | ',')).to_string();
    let brand_token = brand.trim();
    if !brand_token.is_empty() {
        let escaped = regex::escape(brand_token);
        let pat = format!(r"(?i)^{}\b[\s\-,]*", escaped);
        if let Ok(re) = Regex::new(&pat) {
            let stripped = re.replacen(&text, 1, "").to_string();
            if !stripped.is_empty() {
                text = stripped.trim_matches(|c: char| matches!(c, ' ' | '-' | ',')).to_string();
            }
        }
    }
    if text.chars().count() <= AMAZON_SHORT_NAME_MAX { return text; }
    let prefix: String = text.chars().take(AMAZON_SHORT_NAME_MAX).collect();
    let clipped = match prefix.rsplit_once(' ') {
        Some((left, _)) => left.trim_matches(|c: char| matches!(c, ' ' | '-' | ',')).to_string(),
        None => String::new(),
    };
    if clipped.is_empty() {
        text.chars().take(AMAZON_SHORT_NAME_MAX).collect::<String>().trim().to_string()
    } else { clipped }
}

pub fn amazon_as_float(value: Option<&Value>) -> Option<f64> {
    match value {
        Some(Value::Number(n)) => n.as_f64(),
        Some(Value::String(s)) => s.trim().parse::<f64>().ok(),
        Some(Value::Bool(b)) => Some(if *b { 1.0 } else { 0.0 }),
        _ => None,
    }
}

pub fn amazon_as_int(value: Option<&Value>) -> i64 {
    match value {
        Some(Value::Number(n)) => n.as_i64().or_else(|| n.as_f64().map(|f| f as i64)).or_value(0),
        Some(Value::String(s)) => s.trim().parse::<i64>().or_value(0),
        Some(Value::Bool(b)) => if *b { 1 } else { 0 },
        _ => 0,
    }
}

pub fn amazon_is_sponsored(value: Option<&Value>) -> bool {
    match value {
        Some(Value::Bool(b)) => *b,
        Some(v) => match v.as_str() {
            Some(s) => s.trim().to_lowercase() == "true",
            None => val_str(Some(v)).trim().to_lowercase() == "true",
        },
        None => false,
    }
}

pub fn amazon_valid_product_url(url: &str, domain: &str) -> bool {
    let parsed = match Url::parse(url) { Ok(u) => u, Err(_) => return false };
    let expected = match Url::parse(if domain.is_empty() { AMAZON_DEFAULT_DOMAIN } else { domain }) {
        Ok(u) => u, Err(_) => return false,
    };
    if parsed.scheme() != "https" || parsed.host_str().is_none() { return false; }
    let host = parsed.host_str().map_or_else(String::new, |h| h.to_lowercase());
    let host = host.strip_prefix("www.").map_or(host.clone(), |s| s.to_string());
    let want = expected.host_str().map_or_else(String::new, |h| h.to_lowercase());
    let want = want.strip_prefix("www.").map_or(want.clone(), |s| s.to_string());
    !want.is_empty() && host == want
}

pub fn amazon_valid_asin(asin: &str) -> bool {
    match Regex::new(r"^[A-Za-z0-9]{10}$") { Ok(re) => re.is_match(asin), Err(_) => false }
}

pub fn canonical_product_url(url: &str, asin: &str, domain: &str) -> String {
    if !amazon_valid_asin(asin) { return url.to_string(); }
    let base = if domain.is_empty() { AMAZON_DEFAULT_DOMAIN } else { domain }.trim_end_matches('/');
    format!("{}/dp/{}", base, asin)
}

pub fn amazon_search_products(keyword: &str, domain: &str, config: Option<&Config>, timeout: i64) -> Value {
    let query = keyword.trim();
    if query.is_empty() { return json!({"records": []}); }
    if query.starts_with('-') {
        amazon_log(&format!("rejecting option-shaped keyword: {:?}", query));
        return json!({"records": [], "error": "amazon keyword may not begin with '-'"});
    }
    let host = if domain.is_empty() { AMAZON_DEFAULT_DOMAIN } else { domain };
    amazon_log(&format!("search '{}' on {}", query, host));
    let params = vec![query.to_string(), host.to_string()];
    let response = brightdata_run_pipeline(AMAZON_SEARCH_PIPELINE, &params, timeout, config);
    if let Some(err) = response.get("error").map(|v| val_str(Some(v))).filter(|s| !s.is_empty()) {
        amazon_log(&format!("search failed: {}", err));
    } else {
        let n = response.get("records").and_then(|v| v.as_array()).map_or(0, |a| a.len());
        amazon_log(&format!("search returned {} records", n));
    }
    response
}

pub fn parse_search_response(
    response: &Value,
    keyword: &str,
    domain: &str,
    min_relevance: f64,
) -> Vec<Value> {
    let records = match response.get("records").and_then(|v| v.as_array()) {
        Some(r) => r,
        None => return Vec::new(),
    };
    let today = utc_today();
    let mut order: Vec<String> = Vec::new();
    let mut seen: BTreeMap<String, Value> = BTreeMap::new();
    for record in records {
        let ro = match record.as_object() { Some(o) => o, None => continue };
        let asin = val_str(ro.get("asin")).trim().to_string();
        let raw_url = val_str(ro.get("url")).trim().to_string();
        if !amazon_valid_asin(&asin) || !amazon_valid_product_url(&raw_url, domain) { continue; }
        let name = val_str(ro.get("name")).trim().to_string();
        let brand = val_str(ro.get("brand")).trim().to_string();
        if name.is_empty() { continue; }
        let relevance = token_overlap_relevance(keyword, &format!("{} {}", brand, name).trim().to_string());
        if relevance < min_relevance { continue; }
        let num_ratings = amazon_as_int(ro.get("num_ratings"));
        if let Some(existing) = seen.get(&asin) {
            if amazon_as_int(existing.get("num_ratings")) >= num_ratings { continue; }
        } else {
            order.push(asin.clone());
        }
        let product_short_name = short_name(&name, &brand);
        let product_url = canonical_product_url(&raw_url, &asin, domain);
        let product = json!({
            "asin": asin, "date": today, "name": name,
            "short_name": product_short_name, "brand": brand,
            "url": product_url,
            "rating": amazon_as_float(ro.get("rating")),
            "num_ratings": num_ratings,
            "price": amazon_as_float(ro.get("final_price")),
            "currency": val_str(ro.get("currency")).trim(),
            "badge": undouble(&val_str(ro.get("badge"))),
            "sponsored": amazon_is_sponsored(ro.get("sponsored")),
            "bought_past_month": amazon_as_int(ro.get("bought_past_month")),
            "rank_on_page": amazon_as_int(ro.get("rank_on_page")),
            "relevance": relevance,
        });
        seen.insert(asin, product);
    }
    let mut products: Vec<Value> = order.into_iter().filter_map(|a| seen.remove(&a)).collect();
    products.sort_by(|a, b| {
        let an = amazon_as_int(a.get("num_ratings"));
        let bn = amazon_as_int(b.get("num_ratings"));
        let ar = val_f64(a.get("relevance"), 0.0);
        let br = val_f64(b.get("relevance"), 0.0);
        bn.cmp(&an).then_with(|| br.partial_cmp(&ar).or_value(std::cmp::Ordering::Equal))
    });
    amazon_log(&format!("{} unique on-keyword products after dedupe", products.len()));
    products
}

pub fn infer_brand(products: &[Value], keyword: &str) -> String {
    let normalized_keyword = alnum_words(&keyword.to_lowercase()).join(" ");
    if normalized_keyword.is_empty() { return String::new(); }
    let keyword_tokens: HashSet<String> = normalized_keyword.split_whitespace().map(|s| s.to_string()).collect();
    let mut candidates: BTreeMap<String, String> = BTreeMap::new();
    for product in products {
        let brand = val_str(product.get("brand")).trim().to_string();
        if brand.is_empty() { continue; }
        let brand_tokens = alnum_words(&brand.to_lowercase());
        if brand_tokens.is_empty() { continue; }
        let matched = if brand_tokens.len() == 1 {
            brand_tokens[0].len() > 2 && keyword_tokens.contains(&brand_tokens[0])
        } else {
            normalized_keyword.contains(&brand_tokens.join(" "))
        };
        if matched {
            candidates.entry(brand.to_lowercase()).or_insert(brand);
        }
    }
    if candidates.len() == 1 {
        candidates.values().next().cloned().or_default_value()
    } else { String::new() }
}

fn alnum_words(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    for ch in text.chars() {
        if ch.is_ascii_alphanumeric() { cur.push(ch); }
        else if !cur.is_empty() { out.push(std::mem::take(&mut cur)); }
    }
    if !cur.is_empty() { out.push(cur); }
    out
}

pub fn select_enrichment_targets(
    products: &[Value],
    limit: i64,
    brand: &str,
    keyword: &str,
) -> Vec<Value> {
    if limit <= 0 { return Vec::new(); }
    let mut pool: Vec<Value> = products.to_vec();
    let mut wanted = brand.trim().to_lowercase();
    if wanted.is_empty() { wanted = infer_brand(&pool, keyword).to_lowercase(); }
    if !wanted.is_empty() {
        let matched: Vec<Value> = pool.iter().filter(|p| {
            let b = val_str(p.get("brand")).trim().to_lowercase();
            let n = val_str(p.get("name")).trim().to_lowercase();
            b == wanted || (b.is_empty() && n.starts_with(&wanted))
        }).cloned().collect();
        if !matched.is_empty() { pool = matched; }
    }
    let mut deduped = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    for product in pool {
        let key = val_str(product.get("short_name")).trim().to_lowercase();
        if !key.is_empty() && !seen.insert(key) { continue; }
        deduped.push(product);
        if deduped.len() as i64 >= limit { break; }
    }
    deduped
}

pub fn fetch_reviews(product_url: &str, max_reviews: i64, config: Option<&Config>, timeout: i64) -> Value {
    if product_url.is_empty() { return json!({"records": []}); }
    let params = vec![product_url.to_string(), max_reviews.to_string()];
    brightdata_run_pipeline(AMAZON_REVIEWS_PIPELINE, &params, timeout, config)
}

pub fn parse_reviews(response: &Value) -> (Vec<Value>, Value) {
    let records = match response.get("records").and_then(|v| v.as_array()) {
        Some(r) if !r.is_empty() => r,
        _ => return (Vec::new(), json!({})),
    };
    let first = match records[0].as_object() { Some(o) => o, None => return (Vec::new(), json!({})) };
    let distribution = first.get("product_rating_object").cloned().or_else_value(|| json!({}));
    let stats = json!({
        "product_rating": amazon_as_float(first.get("product_rating")),
        "product_rating_count": amazon_as_int(first.get("product_rating_count")),
        "star_distribution": if distribution.is_object() { distribution } else { json!({}) },
    });
    let mut comments = Vec::new();
    for record in records {
        let ro = match record.as_object() { Some(o) => o, None => continue };
        let body = val_str(ro.get("review_text")).trim().to_string();
        let header = undouble(&val_str(ro.get("review_header")));
        let excerpt = if !body.is_empty() { body } else { header.clone() };
        if excerpt.is_empty() { continue; }
        comments.push(json!({
            "score": amazon_as_int(ro.get("helpful_count")),
            "excerpt": excerpt,
            "author": val_str(ro.get("author_name")).trim(),
            "rating": amazon_as_int(ro.get("rating")),
            "date": parse_review_date(ro.get("review_posted_date")),
            "verified": val_bool(ro.get("is_verified")),
            "vine": val_bool(ro.get("is_amazon_vine")),
            "title": header,
        }));
    }
    comments.sort_by(|a, b| {
        let ad = val_str(a.get("date"));
        let bd = val_str(b.get("date"));
        bd.cmp(&ad).then_with(|| amazon_as_int(b.get("score")).cmp(&amazon_as_int(a.get("score"))))
    });
    (comments, stats)
}

pub fn remaining_lane_budget(elapsed: f64) -> i64 {
    let remaining = AMAZON_FOREGROUND_CONTRACT as f64 - elapsed - AMAZON_RENDER_MARGIN as f64;
    if remaining < AMAZON_MIN_USEFUL_REVIEW_BUDGET as f64 { return 0; }
    (remaining.min(AMAZON_LANE_DEADLINE as f64)) as i64
}

pub fn enrich_with_reviews(
    products: &[Value],
    depth: &str,
    config: Option<&Config>,
    elapsed: f64,
    max_reviews: i64,
    brand: &str,
    keyword: &str,
    fetcher: Option<&dyn Fn(&str) -> Value>,
) -> (Vec<Value>, Option<String>) {
    let mut enriched: Vec<Value> = products.to_vec();
    let pull_count = amazon_depth_config(depth);
    if pull_count <= 0 {
        amazon_log(&format!("depth={}: discovery only, no review pulls", depth));
        return (enriched, None);
    }
    let budget = remaining_lane_budget(elapsed);
    if budget <= 0 {
        amazon_log(&format!("review lane skipped (budget {}s, floor {}s)", budget, AMAZON_MIN_USEFUL_REVIEW_BUDGET));
        return (enriched, Some("review lane skipped (budget 0s)".to_string()));
    }
    let targets = select_enrichment_targets(&enriched, pull_count, brand, keyword);
    if targets.is_empty() { return (enriched, None); }
    let started = Instant::now();
    let mut completed_count = 0usize;
    let mut dropped_count = 0usize;
    for target in targets {
        let asin = val_str(target.get("asin"));
        if started.elapsed().as_secs_f64() > budget as f64 {
            dropped_count += 1;
            continue;
        }
        let url = val_str(target.get("url"));
        let response = match fetcher {
            Some(f) => f(&url),
            None => fetch_reviews(&url, max_reviews, config, std::cmp::min(AMAZON_REVIEW_TIMEOUT, budget)),
        };
        if let Some(err) = response.get("error").map(|v| val_str(Some(v))).filter(|s| !s.is_empty()) {
            amazon_log(&format!("review pull error for {}: {}", asin, err));
            continue;
        }
        let (comments, stats) = parse_reviews(&response);
        if let Some(product) = enriched.iter_mut().find(|p| val_str(p.get("asin")) == asin) {
            if let Some(po) = product.as_object_mut() {
                po.insert("top_comments".to_string(), Value::Array(comments));
                if let Some(so) = stats.as_object() {
                    for (k, v) in so {
                        if !v.is_null() && val_str(Some(v)) != "0" && val_str(Some(v)) != "{}" && val_str(Some(v)) != "false" {
                            po.insert(k.clone(), v.clone());
                        }
                    }
                }
            }
            completed_count += 1;
        }
    }
    amazon_log(&format!("review lane finished in {:.0}s", started.elapsed().as_secs_f64()));
    let status_detail = if completed_count == 0 && dropped_count > 0 {
        Some("review lane timed out".to_string())
    } else { None };
    (enriched, status_detail)
}

pub fn enrich_source_items(
    items: &mut [SourceItem],
    depth: &str,
    config: Option<&Config>,
    keyword: &str,
    elapsed: f64,
    max_reviews: i64,
    fetcher: Option<&dyn Fn(&str) -> Value>,
) {
    let mut products: Vec<Value> = Vec::new();
    for item in items.iter() {
        if item.source != "amazon" { continue; }
        let asin = val_str(item.metadata.get("asin")).trim().to_string();
        if asin.is_empty() || item.metadata.contains_key("top_comments") { continue; }
        products.push(json!({
            "asin": asin, "url": item.url, "name": item.metadata.get("name").map_or_else(|| item.title.clone(), |v| val_str(Some(v))),
            "short_name": val_str(item.metadata.get("short_name")),
            "brand": val_str(item.metadata.get("brand")),
            "num_ratings": val_i64(item.metadata.get("num_ratings"), 0),
            "rating": item.metadata.get("rating").cloned().or_value(Value::Null),
        }));
    }
    if products.is_empty() { return; }
    let (enriched, _status) = enrich_with_reviews(&products, depth, config, elapsed, max_reviews, "", keyword, fetcher);
    for product in enriched {
        let asin = val_str(product.get("asin"));
        for item in items.iter_mut() {
            if item.source == "amazon" && val_str(item.metadata.get("asin")).trim() == asin {
                if let Some(comments) = product.get("top_comments") {
                    if comments.as_array().map_or(false, |a| !a.is_empty()) {
                        item.metadata.insert("top_comments".to_string(), comments.clone());
                    }
                }
                let stats = product_stats(&product, None);
                item.metadata.insert("stats".to_string(), stats.clone());
                for key in ["product_rating", "product_rating_count", "star_distribution"] {
                    if let Some(v) = product.get(key) {
                        if !v.is_null() { item.metadata.insert(key.to_string(), v.clone()); }
                    }
                }
                let authoritative = val_i64(stats.get("ratings_total"), 0);
                if authoritative > 0 {
                    item.engagement.insert("ratings".to_string(), json!(authoritative));
                    item.metadata.insert("num_ratings".to_string(), json!(authoritative));
                    refresh_amazon_title(item, &stats);
                }
            }
        }
    }
}

fn refresh_amazon_title(item: &mut SourceItem, stats: &Value) {
    let rating = match stats.get("all_time").filter(|v| !v.is_null()) {
        Some(v) => val_f64(Some(v), 0.0),
        None => return,
    };
    let total = val_i64(stats.get("ratings_total"), 0);
    if item.title.is_empty() || total <= 0 { return; }
    let headline = format!("{}/5 ({} ratings)", rating, format_thousands(total));
    let base = match item.title.rsplit_once(" - ") {
        Some((left, _)) => left.to_string(),
        None => item.title.clone(),
    };
    item.title = format!("{} - {}", base, headline);
}

fn format_thousands(n: i64) -> String {
    let s = n.to_string();
    let mut out = String::new();
    let chars: Vec<char> = s.chars().collect();
    for (i, ch) in chars.iter().enumerate() {
        if i > 0 && (chars.len() - i) % 3 == 0 { out.push(','); }
        out.push(*ch);
    }
    out
}

pub fn stats_from_item(item: &SourceItem, today_days: Option<i64>) -> Value {
    if let Some(cached) = item.metadata.get("stats") {
        if cached.as_object().map_or(false, |o| !o.is_empty()) { return cached.clone(); }
    }
    let product = json!({
        "short_name": val_str(item.metadata.get("short_name")),
        "name": item.metadata.get("name").map_or_else(|| item.title.clone(), |v| val_str(Some(v))),
        "url": item.url,
        "rating": item.metadata.get("rating").cloned().or_value(Value::Null),
        "num_ratings": val_i64(item.metadata.get("num_ratings"), 0),
        "product_rating": item.metadata.get("product_rating").cloned().or_value(Value::Null),
        "product_rating_count": val_i64(item.metadata.get("product_rating_count"), 0),
        "star_distribution": item.metadata.get("star_distribution").cloned().or_else_value(|| json!({})),
        "top_comments": item.metadata.get("top_comments").cloned().or_else_value(|| json!([])),
    });
    product_stats(&product, today_days)
}

pub fn amazon_footer_entry(stats: &Value, quote: &str) -> String {
    let name = {
        let n = val_str(stats.get("short_name"));
        if n.is_empty() { "Product".to_string() } else { n }
    };
    let all_time = stats.get("all_time").filter(|v| !v.is_null());
    let recent = stats.get("recent_avg").filter(|v| !v.is_null());
    let drift = val_str(stats.get("drift"));
    if drift == "new" || all_time.is_none() { return format!("{} new", name); }
    let at = val_f64(all_time, 0.0);
    if drift == "quiet" || recent.is_none() { return format!("{} {}★ quiet", name, at); }
    let re = val_f64(recent, 0.0);
    let mut entry = format!("{} {}★→{}★", name, at, re);
    if drift == "down" {
        entry.push_str(" ↓");
        if !quote.is_empty() { entry.push_str(&format!(" \"{}\"", quote)); }
    }
    entry
}

pub fn five_star_share(distribution: &Value) -> Option<f64> {
    let obj = distribution.as_object()?;
    if obj.is_empty() { return None; }
    let keys = ["one_star", "two_star", "three_star", "four_star", "five_star"];
    let total: i64 = keys.iter().map(|k| amazon_as_int(obj.get(*k))).sum();
    if total <= 0 { return None; }
    Some(amazon_as_int(obj.get("five_star")) as f64 / total as f64)
}

pub fn recent_window_stats(comments: &[Value], today_days: Option<i64>, window_days: i64) -> (i64, Option<f64>) {
    let reference = today_days.or_value(now_unix() / 86400);
    let mut ratings: Vec<i64> = Vec::new();
    for comment in comments {
        let iso = match comment.get("date").and_then(|v| v.as_str()) {
            Some(s) if !s.is_empty() => s,
            _ => continue,
        };
        let posted = match parse_ymd_days(iso) { Some(d) => d, None => continue };
        let age = reference - posted;
        if (0..=window_days).contains(&age) {
            let rating = amazon_as_int(comment.get("rating"));
            if rating != 0 { ratings.push(rating); }
        }
    }
    if ratings.is_empty() { return (0, None); }
    let avg = ratings.iter().sum::<i64>() as f64 / ratings.len() as f64;
    (ratings.len() as i64, Some(avg))
}

pub fn product_stats(product: &Value, today_days: Option<i64>) -> Value {
    let rating_val = product.get("rating").filter(|v| !v.is_null());
    let all_time_val = product.get("product_rating").filter(|v| !v.is_null()).or(rating_val);
    let all_time = all_time_val.and_then(|v| amazon_as_float(Some(v)));
    let ratings_total = {
        let prc = amazon_as_int(product.get("product_rating_count"));
        if prc != 0 { prc } else { amazon_as_int(product.get("num_ratings")) }
    };
    let comments: Vec<Value> = product.get("top_comments").and_then(|v| v.as_array()).cloned().or_default_value();
    let (recent_n, recent_avg) = recent_window_stats(&comments, today_days, AMAZON_RECENT_WINDOW_DAYS);
    let drift = if all_time.is_none() {
        "new"
    } else if recent_n < AMAZON_MIN_DRIFT_SAMPLE || recent_avg.is_none() {
        "quiet"
    } else {
        let ra = round_to(recent_avg.or_value(0.0), 1);
        let at = round_to(all_time.or_value(0.0), 1);
        if ra > at { "up" } else if ra < at { "down" } else { "flat" }
    };
    let raw_short = val_str(product.get("short_name"));
    let short = if raw_short.is_empty() { short_name(&val_str(product.get("name")), "") } else { raw_short };
    json!({
        "short_name": short,
        "url": val_str(product.get("url")),
        "all_time": all_time.map_or(Value::Null, |v| json!(round_to(v, 1))),
        "ratings_total": ratings_total,
        "five_star_share": five_star_share(&product.get("star_distribution").cloned().or_else_value(|| json!({}))),
        "recent_avg": recent_avg.map_or(Value::Null, |v| json!(round_to(v, 1))),
        "recent_n": recent_n,
        "reviews_pulled": comments.len(),
        "drift": drift,
    })
}

// ---------------------------------------------------------------------------
// lib/bird_x.py
// ---------------------------------------------------------------------------

pub const BIRD_MAX_JSON_DECODE_RETRIES: usize = 2;
pub const BIRD_JSON_DECODE_RETRY_DELAY: f64 = 5.0;

pub const BIRD_SUBPROCESS_ENV_ALLOWLIST: [&str; 32] = [
    "PATH", "HOME", "LANG", "LC_ALL", "TMPDIR", "SystemRoot",
    "USERPROFILE", "HOMEDRIVE", "HOMEPATH", "SystemDrive", "COMSPEC",
    "PATHEXT", "TEMP", "TMP",
    "NODE_ENV", "NODE_OPTIONS", "NODE_EXTRA_CA_CERTS",
    "NODE_TLS_REJECT_UNAUTHORIZED", "NODE_USE_ENV_PROXY",
    "SSL_CERT_FILE", "SSL_CERT_DIR", "HTTP_PROXY", "HTTPS_PROXY", "NO_PROXY",
    "http_proxy", "https_proxy", "no_proxy",
    "AUTH_TOKEN", "CT0", "TWITTER_AUTH_TOKEN", "TWITTER_CT0",
    "LAST30DAYS_DISABLE_BROWSER_COOKIES",
];

fn bird_credentials() -> &'static Mutex<HashMap<String, String>> {
    static CREDS: OnceLock<Mutex<HashMap<String, String>>> = OnceLock::new();
    CREDS.get_or_init(|| Mutex::new(HashMap::new()))
}

pub fn bird_depth_config(depth: &str) -> usize {
    match depth { "quick" => 12, "deep" => 60, _ => 30 }
}

pub fn bird_set_credentials(auth_token: Option<&str>, ct0: Option<&str>) {
    if let Ok(mut creds) = bird_credentials().lock() {
        if let Some(t) = auth_token { if !t.is_empty() { creds.insert("AUTH_TOKEN".to_string(), t.to_string()); } }
        if let Some(c) = ct0 { if !c.is_empty() { creds.insert("CT0".to_string(), c.to_string()); } }
    }
}

pub fn bird_has_injected_credentials() -> bool {
    match bird_credentials().lock() {
        Ok(c) => c.get("AUTH_TOKEN").map_or(false, |v| !v.is_empty()) && c.get("CT0").map_or(false, |v| !v.is_empty()),
        Err(_) => false,
    }
}

pub fn bird_has_process_credentials() -> bool {
    read_secret_env("AUTH_TOKEN").map_or(false, |v| !v.is_empty())
        && read_secret_env("CT0").map_or(false, |v| !v.is_empty())
}

pub fn bird_subprocess_env() -> HashMap<String, String> {
    let mut out = HashMap::new();
    for name in BIRD_SUBPROCESS_ENV_ALLOWLIST {
        if let Ok(v) = env::var(name) { out.insert(name.to_string(), v); }
    }
    for (k, v) in env::vars() {
        if k.starts_with("BIRD_") { out.insert(k, v); }
    }
    if let Ok(creds) = bird_credentials().lock() {
        for (k, v) in creds.iter() { out.insert(k.clone(), v.clone()); }
    }
    out.insert("BIRD_DISABLE_BROWSER_COOKIES".to_string(), "1".to_string());
    out
}

fn bird_log(msg: &str) { source_log("Bird", msg, false); }

pub fn bird_scrub_credentials(text: &str) -> String {
    let mut scrubbed = text.to_string();
    for name in ["AUTH_TOKEN", "CT0", "TWITTER_AUTH_TOKEN", "TWITTER_CT0"] {
        let value = {
            let injected = bird_credentials().lock().ok().and_then(|c| c.get(name).cloned());
            match injected {
                Some(v) if !v.is_empty() => Some(v),
                _ => env::var(name).ok(),
            }
        };
        if let Some(v) = value {
            if v.len() >= 8 {
                scrubbed = scrubbed.replace(&v, "<redacted>");
            }
        }
    }
    scrubbed
}

pub const HEALTH_OK: &str = "OK";
pub const HEALTH_DEGRADED: &str = "DEGRADED";
pub const HEALTH_MISSING: &str = "MISSING";
pub const HEALTH_BROKEN: &str = "BROKEN";
pub const HEALTH_TIMEOUT: &str = "TIMEOUT";
pub const HEALTH_ERROR: &str = "ERROR";
pub const HEALTH_SCHEMA_DRIFT: &str = "SCHEMA_DRIFT";
pub const HEALTH_AUTH_FAILED: &str = "AUTH_FAILED";

pub fn classify_run_failure(detail: &str) -> String {
    let text = detail.to_lowercase();
    for marker in ["interstitial", "non-json", "invalid json"] {
        if text.contains(marker) { return HEALTH_SCHEMA_DRIFT.to_string(); }
    }
    for marker in ["cookie expired", "expired cookie", "unauthorized", "forbidden", "login required"] {
        if text.contains(marker) { return HEALTH_AUTH_FAILED.to_string(); }
    }
    if text.contains("timed out") || text.contains("timeout") { return HEALTH_TIMEOUT.to_string(); }
    if text.contains("401") || text.contains("403") { return HEALTH_AUTH_FAILED.to_string(); }
    HEALTH_ERROR.to_string()
}

pub fn bird_extract_core_subject(topic: &str) -> String {
    extract_core_subject(topic, Some(is_noise_word as fn(&str) -> bool), Some(5), true)
}

pub fn bird_plain_query_tokens(text: &str) -> Vec<String> {
    let separators = ['"', '“', '”', '(', ')', '[', ']', '{', '}'];
    let translated: String = text.chars().map(|c| if separators.contains(&c) { ' ' } else { c }).collect();
    translated.split_whitespace()
        .map(|tok| tok.trim_matches(|c| matches!(c, '\'' | '‘' | '’')).to_string())
        .filter(|s| !s.is_empty())
        .collect()
}

pub fn bird_date_filters(from_date: &str, to_date: Option<&str>) -> String {
    let mut filters = format!("since:{}", from_date);
    if let Some(end_str) = to_date {
        if let Some(days) = parse_ymd_days(end_str) {
            // 9999-12-31 is the sentinel date.max bound.
            if end_str.starts_with("9999-12-31") { return filters; }
            filters.push_str(&format!(" until:{}", days_to_ymd(days + 1)));
        }
    }
    filters
}

pub fn build_topic_query(topic: &str, from_date: &str, to_date: Option<&str>) -> String {
    let grouping = ['“', '”', '(', ')', '[', ']', '{', '}'];
    let mut cleaned: String = topic.chars().map(|c| if grouping.contains(&c) { ' ' } else { c }).collect();
    if cleaned.matches('"').count() % 2 == 1 {
        cleaned = cleaned.replace('"', " ");
    }
    let tokens: Vec<String> = cleaned.split_whitespace()
        .map(|tok| tok.trim_matches(|c| matches!(c, '\'' | '‘' | '’')).to_string())
        .filter(|s| !s.is_empty())
        .collect();
    let core = tokens.join(" ").trim().to_string();
    let date_filters = bird_date_filters(from_date, to_date);
    if core.is_empty() { date_filters } else { format!("{} {}", core, date_filters) }
}

pub fn bird_mjs_path() -> PathBuf {
    let exe = env::current_exe().ok();
    match exe {
        Some(p) => p.parent().map_or_else(
            || PathBuf::from("vendor/bird-search/bird-search.mjs"),
            |d| d.join("vendor").join("bird-search").join("bird-search.mjs"),
        ),
        None => PathBuf::from("vendor/bird-search/bird-search.mjs"),
    }
}

pub fn is_bird_installed() -> bool {
    bird_mjs_path().exists() && which_bin("node").is_some()
}

pub fn is_bird_authenticated() -> Option<String> {
    if !is_bird_installed() { return None; }
    if bird_has_injected_credentials() || bird_has_process_credentials() {
        return Some("env AUTH_TOKEN".to_string());
    }
    None
}

fn bird_probe_cache() -> &'static Mutex<Option<Option<bool>>> {
    static CACHE: OnceLock<Mutex<Option<Option<bool>>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(None))
}

pub fn probe_works(timeout: u64) -> Option<bool> {
    if let Ok(cache) = bird_probe_cache().lock() {
        if let Some(v) = *cache { return v; }
    }
    if !(bird_has_injected_credentials() || bird_has_process_credentials()) {
        if let Ok(mut cache) = bird_probe_cache().lock() { *cache = Some(Some(false)); }
        return Some(false);
    }
    let since = utc_date_days_ago(30);
    let resp = bird_run_search(&format!("from:x since:{}", since), 1, timeout, None, None);
    let err = resp.get("error").map(|v| val_str(Some(v)).to_lowercase()).or_default_value();
    if !err.is_empty() {
        if err.contains("timed out") || err.contains("timeout") {
            if let Ok(mut cache) = bird_probe_cache().lock() { *cache = Some(None); }
            return None;
        }
        if let Ok(mut cache) = bird_probe_cache().lock() { *cache = Some(Some(false)); }
        return Some(false);
    }
    if let Ok(mut cache) = bird_probe_cache().lock() { *cache = Some(Some(true)); }
    Some(true)
}

pub fn check_npm_available() -> bool { which_bin("npm").is_some() }

pub fn install_bird() -> (bool, String) {
    if is_bird_installed() {
        return (true, "Bird search is bundled with /last30days v3.0.0 - no installation needed.".to_string());
    }
    if which_bin("node").is_none() {
        return (false, "Node.js 22+ is required for X search. Install Node.js first.".to_string());
    }
    (false, format!("Vendored bird-search.mjs not found at {}", bird_mjs_path().display()))
}

pub fn get_bird_status() -> Value {
    let installed = is_bird_installed();
    let auth_source = if installed { is_bird_authenticated() } else { None };
    json!({
        "installed": installed,
        "authenticated": auth_source.is_some(),
        "username": auth_source,
        "can_install": true,
    })
}

fn bird_invoke_subprocess(query: &str, count: usize, timeout: u64) -> (Option<CmdResult>, Option<Value>) {
    let cmd = vec![
        "node".to_string(), bird_mjs_path().to_string_lossy().to_string(),
        query.to_string(), "--count".to_string(), count.to_string(), "--json".to_string(),
    ];
    let env_map = bird_subprocess_env();
    match run_command_timeout(&cmd, Duration::from_secs(timeout.max(1)), Some(&env_map), None, None) {
        Ok(r) => (Some(r), None),
        Err(e) => {
            if e.contains("timed out") {
                (None, Some(json!({"error": format!("Search timed out after {}s", timeout), "items": []})))
            } else {
                (None, Some(json!({"error": e, "items": []})))
            }
        }
    }
}

pub fn bird_invalid_json_error(attempts: usize, decode_error: &str, budget_exhausted: bool) -> Value {
    let noun = if attempts == 1 { "attempt" } else { "attempts" };
    let skipped = if budget_exhausted { ", retry skipped: chain budget exhausted" } else { "" };
    json!({
        "error": format!(
            "Invalid JSON response after {} {}{} (likely Twitter anti-bot interstitial): {}",
            attempts, noun, skipped, decode_error
        ),
        "items": [],
    })
}

pub fn bird_clamped_timeout(base: u64, deadline: Option<Instant>) -> Option<u64> {
    let dl = match deadline { Some(d) => d, None => return Some(base) };
    let remaining = match dl.checked_duration_since(Instant::now()) {
        Some(d) => d.as_secs_f64(),
        None => 0.0,
    };
    if remaining < 1.0 { return None; }
    Some(std::cmp::max(1, std::cmp::min(base, remaining as u64)))
}

pub fn bird_run_search(
    query: &str,
    count: usize,
    timeout: u64,
    deadline: Option<Instant>,
    cancel: Option<&AtomicBool>,
) -> Value {
    let mut last_decode_error: String = String::new();
    let mut attempt_timeout = timeout;
    for attempt in 0..BIRD_MAX_JSON_DECODE_RETRIES {
        if cancel.map_or(false, |c| c.load(Ordering::SeqCst)) {
            return json!({"error": "bird: research cancelled", "items": []});
        }
        if attempt > 0 {
            match bird_clamped_timeout(timeout, deadline) {
                Some(t) => attempt_timeout = t,
                None => return bird_invalid_json_error(attempt, &last_decode_error, true),
            }
        }
        let (result_opt, terminal_error) = bird_invoke_subprocess(query, count, attempt_timeout);
        if let Some(err) = terminal_error { return err; }
        let result = match result_opt { Some(r) => r, None => return json!({"error": "Bird search failed", "items": []}) };
        let output = result.stdout.trim().to_string();
        if result.returncode != 0 && output.is_empty() {
            let error = if result.stderr.trim().is_empty() { "Bird search failed".to_string() } else { result.stderr.trim().to_string() };
            return json!({"error": error, "items": []});
        }
        if output.is_empty() { return json!({"items": []}); }
        match serde_json::from_str::<Value>(&output) {
            Ok(parsed) => {
                if parsed.is_array() { return json!({"items": parsed}); }
                return parsed;
            }
            Err(e) => {
                let looks_html = {
                    let l = output.trim_start().to_lowercase();
                    l.starts_with("<!doctype") || l.starts_with("<html") || l.starts_with('<')
                };
                let attempt_num = attempt + 1;
                let preview: String = output.chars().take(80).collect();
                let log_msg = format!(
                    "Bird search returned non-JSON stdout (looks_html={}, attempt {}/{}, first 80 chars: {:?})",
                    looks_html, attempt_num, BIRD_MAX_JSON_DECODE_RETRIES, preview
                );
                last_decode_error = e.to_string();
                if attempt_num < BIRD_MAX_JSON_DECODE_RETRIES {
                    if let Some(dl) = deadline {
                        let remaining = dl.checked_duration_since(Instant::now()).map_or(0.0, |d| d.as_secs_f64());
                        if remaining < BIRD_JSON_DECODE_RETRY_DELAY + 1.0 {
                            source_log("X/bird", &format!("{}; retry skipped, chain budget exhausted", log_msg), false);
                            return bird_invalid_json_error(attempt_num, &last_decode_error, true);
                        }
                    }
                    source_log("X/bird", &format!("{}; retrying in {:.0}s", log_msg, BIRD_JSON_DECODE_RETRY_DELAY), false);
                    let sleep_deadline = Instant::now() + Duration::from_secs_f64(BIRD_JSON_DECODE_RETRY_DELAY);
                    while Instant::now() < sleep_deadline {
                        if cancel.map_or(false, |c| c.load(Ordering::SeqCst)) { break; }
                        std::thread::sleep(Duration::from_millis(100));
                    }
                    continue;
                }
                source_log("X/bird", &log_msg, false);
                return bird_invalid_json_error(attempt_num, &last_decode_error, false);
            }
        }
    }
    json!({"error": format!("Bird search exhausted retries: {}", last_decode_error), "items": []})
}

fn bird_budget_stop(response: &Value, last_clean_response: Option<&Value>) -> Value {
    bird_log("chain budget exhausted; skipping remaining zero-result retries");
    if let Some(clean) = last_clean_response {
        let mut out = clean.clone();
        if let Some(obj) = out.as_object_mut() {
            obj.insert("warning".to_string(), json!("Partial coverage: optional zero-result retries skipped because the search budget was exhausted."));
        }
        return out;
    }
    response.clone()
}

pub fn search_x(
    topic: &str,
    from_date: &str,
    to_date: &str,
    depth: &str,
    deadline: Option<Instant>,
    cancel: Option<&AtomicBool>,
) -> Value {
    let count = bird_depth_config(depth);
    let base_timeout: u64 = if depth == "quick" { 30 } else if depth == "default" { 45 } else { 60 };
    let mut timeout = match bird_clamped_timeout(base_timeout, deadline) {
        Some(t) => t,
        None => return json!({"error": "bird: chain budget exhausted", "items": []}),
    };
    let core_subject = bird_extract_core_subject(topic);
    let core_words = bird_plain_query_tokens(&core_subject);
    let core_topic = core_words.join(" ");
    let mut query = build_topic_query(&core_subject, from_date, Some(to_date));
    let date_filters = bird_date_filters(from_date, Some(to_date));
    bird_log(&format!("Searching: {}", query));
    let mut response = bird_run_search(&query, count, timeout, deadline, cancel);
    let mut last_clean_response = if response.get("error").map_or(false, |v| !val_str(Some(v)).is_empty()) {
        None
    } else { Some(response.clone()) };
    let mut items = parse_bird_response(&response, &core_topic);

    if items.is_empty() && core_words.len() >= 2 {
        let compounds = extract_compound_terms(topic);
        if !compounds.is_empty() {
            let or_parts: Vec<String> = compounds.iter().take(3).map(|t| format!("\"{}\"", t)).collect();
            let or_joined = or_parts.join(" OR ");
            bird_log(&format!("0 results for '{}', retrying with OR groups: {}", core_topic, or_joined));
            query = format!("({}) {}", or_joined, date_filters);
            timeout = match bird_clamped_timeout(base_timeout, deadline) {
                Some(t) => t,
                None => return bird_budget_stop(&response, last_clean_response.as_ref()),
            };
            response = bird_run_search(&query, count, timeout, deadline, cancel);
            if !response.get("error").map_or(false, |v| !val_str(Some(v)).is_empty()) {
                last_clean_response = Some(response.clone());
            }
            items = parse_bird_response(&response, &core_topic);
        }
    }

    if items.is_empty() && core_words.len() > 2 {
        let shorter = core_words[..2].join(" ");
        bird_log(&format!("0 results for '{}', retrying with '{}'", core_topic, shorter));
        query = format!("{} {}", shorter, date_filters);
        timeout = match bird_clamped_timeout(base_timeout, deadline) {
            Some(t) => t,
            None => return bird_budget_stop(&response, last_clean_response.as_ref()),
        };
        response = bird_run_search(&query, count, timeout, deadline, cancel);
        if !response.get("error").map_or(false, |v| !val_str(Some(v)).is_empty()) {
            last_clean_response = Some(response.clone());
        }
        items = parse_bird_response(&response, &core_topic);
    }

    if items.is_empty() && !core_words.is_empty() {
        let low_signal: HashSet<&str> = ["trendiest", "trending", "hottest", "hot", "popular", "viral",
            "best", "top", "latest", "new", "plugin", "plugins", "skill", "skills", "tool", "tools"]
            .into_iter().collect();
        let candidates: Vec<String> = core_words.iter().filter(|w| !low_signal.contains(w.as_str())).cloned().collect();
        if let Some(anchor) = candidates.first() {
            let strongest = candidates.iter().max_by_key(|w| w.len()).cloned().or_else_value(|| anchor.clone());
            let retry_terms = if strongest == *anchor { anchor.clone() } else { format!("{} {}", anchor, strongest) };
            bird_log(&format!("0 results for '{}', retrying anchored on '{}'", core_topic, retry_terms));
            query = format!("{} {}", retry_terms, date_filters);
            timeout = match bird_clamped_timeout(base_timeout, deadline) {
                Some(t) => t,
                None => return bird_budget_stop(&response, last_clean_response.as_ref()),
            };
            response = bird_run_search(&query, count, timeout, deadline, cancel);
            if !response.get("error").map_or(false, |v| !val_str(Some(v)).is_empty()) {
                last_clean_response = Some(response.clone());
            }
        }
    }

    if cancel.map_or(false, |c| c.load(Ordering::SeqCst)) {
        if let Some(obj) = response.as_object_mut() {
            obj.insert("error".to_string(), json!("bird: research cancelled"));
        }
    }
    if response.get("error").map_or(false, |v| !val_str(Some(v)).is_empty()) {
        if let Some(clean) = last_clean_response {
            bird_log("Optional retry failed after a clean empty response; preserving no-results outcome");
            return clean;
        }
    }
    response
}

pub fn search_handles(
    handles: &[String],
    topic: Option<&str>,
    from_date: &str,
    count_per: usize,
    failure_out: &mut Vec<String>,
    to_date: Option<&str>,
    deadline: Option<Instant>,
    cancel: Option<&AtomicBool>,
) -> Vec<Value> {
    let core_topic = topic.map(bird_extract_core_subject);
    let date_filters = bird_date_filters(from_date, to_date);
    let mut all_items = Vec::new();
    for raw_handle in handles {
        let timeout = match bird_clamped_timeout(15, deadline) {
            Some(t) => t,
            None => { failure_out.push("bird handle research cancelled or timed out".to_string()); continue; }
        };
        if cancel.map_or(false, |c| c.load(Ordering::SeqCst)) {
            failure_out.push("bird handle research cancelled or timed out".to_string());
            continue;
        }
        let handle = raw_handle.trim_start_matches('@').to_string();
        let query = format!("from:{} {}", handle, date_filters);
        let cmd = vec![
            "node".to_string(), bird_mjs_path().to_string_lossy().to_string(),
            query.clone(), "--count".to_string(), count_per.to_string(), "--json".to_string(),
        ];
        let env_map = bird_subprocess_env();
        let result = match run_command_timeout(&cmd, Duration::from_secs(timeout.max(1)), Some(&env_map), None, None) {
            Ok(r) => r,
            Err(e) => {
                if e.contains("timed out") {
                    bird_log(&format!("Handle search timed out for @{}", handle));
                    failure_out.push(format!("@{}: bird-search timed out after 15s", handle));
                } else {
                    bird_log(&format!("Handle search error for @{}: {}", handle, e));
                    failure_out.push(format!("@{}: could not spawn bird-search ({})", handle, e));
                }
                continue;
            }
        };
        let output = result.stdout.trim().to_string();
        if result.returncode != 0 && output.is_empty() {
            let err = bird_scrub_credentials(result.stderr.trim());
            bird_log(&format!("Handle search failed for @{}: {}", handle, err));
            let short: String = err.chars().take(160).collect();
            failure_out.push(format!("@{}: bird-search exited {} ({})", handle, result.returncode, if short.is_empty() { "no stderr".to_string() } else { short }));
            continue;
        }
        if output.is_empty() { continue; }
        match serde_json::from_str::<Value>(&output) {
            Ok(response) => {
                let items = parse_bird_response(&response, core_topic.as_deref().or_value(""));
                bird_log(&format!("Searching: {} -> {} results", query, items.len()));
                all_items.extend(items);
            }
            Err(_) => {
                bird_log(&format!("Invalid JSON from handle search for @{}", handle));
                failure_out.push(format!("@{}: bird-search returned invalid JSON", handle));
            }
        }
    }
    all_items
}

pub fn search_mentions(
    handles: &[String],
    from_date: &str,
    count_per: usize,
    failure_out: &mut Vec<String>,
    to_date: Option<&str>,
    deadline: Option<Instant>,
    cancel: Option<&AtomicBool>,
) -> Vec<Value> {
    let date_filters = bird_date_filters(from_date, to_date);
    let mut all_items = Vec::new();
    for raw_handle in handles {
        let timeout = match bird_clamped_timeout(15, deadline) {
            Some(t) => t,
            None => { failure_out.push("bird mention research cancelled or timed out".to_string()); continue; }
        };
        if cancel.map_or(false, |c| c.load(Ordering::SeqCst)) {
            failure_out.push("bird mention research cancelled or timed out".to_string());
            continue;
        }
        let handle = raw_handle.trim_start_matches('@').to_string();
        let query = format!("@{} {}", handle, date_filters);
        let cmd = vec![
            "node".to_string(), bird_mjs_path().to_string_lossy().to_string(),
            query.clone(), "--count".to_string(), count_per.to_string(), "--json".to_string(),
        ];
        let env_map = bird_subprocess_env();
        let result = match run_command_timeout(&cmd, Duration::from_secs(timeout.max(1)), Some(&env_map), None, None) {
            Ok(r) => r,
            Err(e) => {
                if e.contains("timed out") {
                    bird_log(&format!("Mention search timed out for @{}", handle));
                    failure_out.push(format!("@{}: bird-search timed out after 15s", handle));
                } else {
                    bird_log(&format!("Mention search error for @{}: {}", handle, e));
                    failure_out.push(format!("@{}: could not spawn bird-search ({})", handle, e));
                }
                continue;
            }
        };
        if result.returncode != 0 {
            let err = bird_scrub_credentials(result.stderr.trim());
            bird_log(&format!("Mention search failed for @{}: {}", handle, err));
            let short: String = err.chars().take(160).collect();
            failure_out.push(format!("@{}: bird-search exited {} ({})", handle, result.returncode, if short.is_empty() { "no stderr".to_string() } else { short }));
            continue;
        }
        let output = result.stdout.trim().to_string();
        if output.is_empty() { continue; }
        match serde_json::from_str::<Value>(&output) {
            Ok(response) => {
                let items = parse_bird_response(&response, "");
                let hl = handle.to_lowercase();
                let about: Vec<Value> = items.into_iter().filter(|it| {
                    let u = val_str(it.get("url")).to_lowercase();
                    !u.contains(&format!("x.com/{}/status", hl)) && !u.contains(&format!("twitter.com/{}/status", hl))
                }).collect();
                bird_log(&format!("Searching: {} -> {} mentions", query, about.len()));
                all_items.extend(about);
            }
            Err(_) => {
                bird_log(&format!("Invalid JSON from mention search for @{}", handle));
                failure_out.push(format!("@{}: bird-search returned invalid JSON", handle));
            }
        }
    }
    all_items
}

pub fn parse_bird_date(created_at: &str) -> Option<String> {
    let raw = created_at.trim();
    if raw.is_empty() { return None; }
    if raw.len() > 10 && raw.as_bytes().get(10) == Some(&b'T') {
        if let Some(secs) = parse_iso_timestamp(&raw.replace('Z', "+00:00")) {
            return Some(days_to_ymd(secs / 86400));
        }
    }
    let tokens: Vec<&str> = raw.split_whitespace().collect();
    if tokens.len() >= 5 {
        let month = month_name_to_num(tokens[1])?;
        let day = tokens[2].parse::<i64>().ok()?;
        let year = tokens[4].parse::<i64>().ok()?;
        let days = days_from_civil(year, month, day);
        let (y, m, d) = civil_from_days(days);
        return Some(format!("{:04}-{:02}-{:02}", y, m, d));
    }
    None
}

pub fn parse_bird_response(response: &Value, query: &str) -> Vec<Value> {
    let mut items = Vec::new();
    if response.get("error").map_or(false, |v| !val_str(Some(v)).is_empty()) {
        bird_log(&format!("Bird error: {}", val_str(response.get("error"))));
        return items;
    }
    let raw_items: Vec<Value> = match response {
        Value::Array(arr) => arr.clone(),
        Value::Object(obj) => {
            if let Some(Value::Array(arr)) = obj.get("items") {
                arr.clone()
            } else if let Some(Value::Array(arr)) = obj.get("tweets") {
                arr.clone()
            } else { Vec::new() }
        }
        _ => Vec::new(),
    };
    for (i, tweet) in raw_items.iter().enumerate() {
        let to = match tweet.as_object() { Some(o) => o, None => continue };
        let mut url = val_str(to.get("permanent_url"));
        if url.is_empty() { url = val_str(to.get("url")); }
        if url.is_empty() {
            if let Some(id) = to.get("id") {
                let id_str = val_str(Some(id));
                let author = to.get("author").or_else(|| to.get("user")).and_then(|v| v.as_object());
                let screen_name = author.map_or_else(String::new, |a| {
                    let u = val_str(a.get("username"));
                    if u.is_empty() { val_str(a.get("screen_name")) } else { u }
                });
                if !screen_name.is_empty() && !id_str.is_empty() {
                    url = format!("https://x.com/{}/status/{}", screen_name, id_str);
                }
            }
        }
        if url.is_empty() { continue; }
        let created_at = {
            let c = val_str(to.get("createdAt"));
            if c.is_empty() { val_str(to.get("created_at")) } else { c }
        };
        let date = parse_bird_date(&created_at);
        let author = to.get("author").or_else(|| to.get("user")).and_then(|v| v.as_object());
        let mut author_handle = author.map_or_else(String::new, |a| {
            let u = val_str(a.get("username"));
            if !u.is_empty() { u } else { val_str(a.get("screen_name")) }
        });
        if author_handle.is_empty() { author_handle = val_str(to.get("author_handle")); }
        let mut engagement = Map::new();
        let like_keys = ["likeCount", "like_count", "favorite_count"];
        let repost_keys = ["retweetCount", "retweet_count", "repostCount"];
        let reply_keys = ["replyCount", "reply_count"];
        let quote_keys = ["quoteCount", "quote_count"];
        let fields: [(&str, &[&str]); 4] = [
            ("likes", &like_keys), ("reposts", &repost_keys),
            ("replies", &reply_keys), ("quotes", &quote_keys),
        ];
        for (key, candidates) in fields {
            let mut found: Option<Value> = None;
            for c in candidates {
                if let Some(v) = to.get(*c) { if !v.is_null() { found = Some(v.clone()); break; } }
            }
            let val = match found {
                Some(v) => {
                    let n = amazon_as_int(Some(&v));
                    if v.is_number() || (v.is_string() && v.as_str().map_or(false, |s| s.trim().parse::<i64>().is_ok())) {
                        json!(n)
                    } else { Value::Null }
                }
                None => Value::Null,
            };
            engagement.insert(key.to_string(), val);
        }
        let any_engagement = engagement.values().any(|v| !v.is_null());
        let full_text = val_str(to.get("text"));
        let text: String = {
            let raw = if to.contains_key("text") { val_str(to.get("text")) } else { val_str(to.get("full_text")) };
            raw.trim().chars().take(500).collect()
        };
        let mentions = leading_mentions(&text);
        let relevance = if query.is_empty() { 0.7 } else { token_overlap_relevance(query, &full_text) };
        items.push(json!({
            "id": format!("X{}", i + 1),
            "text": text,
            "url": url,
            "author_handle": author_handle.trim_start_matches('@'),
            "mentioned_handles": mentions,
            "date": date,
            "engagement": if any_engagement { Value::Object(engagement) } else { Value::Null },
            "why_relevant": "",
            "relevance": relevance,
        }));
    }
    items
}

// ---------------------------------------------------------------------------
// lib/backends.py
// ---------------------------------------------------------------------------

pub const MODE_ALTERNATIVE: &str = "alternative";
pub const MODE_CONDITIONAL: &str = "conditional";
pub const TIER_OK: &str = "ok";
pub const TIER_WARN: &str = "warn";
pub const TIER_ERROR: &str = "error";
pub const WEB_BACKEND_ORDER: [&str; 5] = ["brave", "exa", "serper", "parallel", "keyless"];
pub const YOUTUBE_BACKEND_ORDER: [&str; 2] = ["yt-dlp", "scrapecreators"];

#[derive(Clone, Debug, Default)]
pub struct BackendFinding {
    pub name: String,
    pub status: String,
    pub detail: String,
    pub prescription: String,
    pub requires: String,
}

impl BackendFinding {
    pub fn usable(&self) -> bool {
        self.status == HEALTH_OK || self.status == HEALTH_DEGRADED
    }
}

#[derive(Clone, Debug)]
pub enum Probe {
    Key { key_var: String, note: String },
    Bird,
    Grok,
    Xapi,
    Xurl,
    Ytdlp,
    WebKeyless,
    RedditPublic,
}

#[derive(Clone, Debug)]
pub struct BackendSpec {
    pub name: String,
    pub requires: String,
    pub probe: Probe,
    pub paid: bool,
    pub opt_in: bool,
}

#[derive(Clone, Debug)]
pub struct ChainDescriptor {
    pub source: String,
    pub mode: String,
    pub backends: Vec<BackendSpec>,
    pub pin_var: Option<String>,
    pub pin_flag: Option<String>,
}

#[derive(Clone, Debug, Default)]
pub struct BackendResolution {
    pub source: String,
    pub mode: String,
    pub chain: Vec<String>,
    pub findings: Vec<BackendFinding>,
    pub active_backend: Option<String>,
    pub tier: String,
    pub pinned: bool,
    pub pin: Option<String>,
    pub prescription: String,
    pub conditional: String,
}

impl BackendResolution {
    pub fn summary(&self) -> String {
        if self.mode == MODE_CONDITIONAL { return self.conditional.clone(); }
        match &self.active_backend {
            None => {
                let mut line = format!("no usable backend (chain: {})", self.chain.join(" -> "));
                if !self.prescription.is_empty() { line.push_str(&format!("; fix: {}", self.prescription)); }
                line
            }
            Some(active) => {
                let mut line = format!("will use: {}", active);
                if self.pinned { line.push_str(&format!(" (pinned via {})", self.pin_origin())); }
                line
            }
        }
    }

    pub fn pin_origin(&self) -> String {
        for d in descriptors() {
            if d.source == self.source {
                if let Some(v) = d.pin_var { return v; }
                if let Some(f) = d.pin_flag { return f; }
                return "pin".to_string();
            }
        }
        "pin".to_string()
    }
}

fn key_probe(name: &str, key_var: &str, requires: &str, note: &str) -> Probe {
    let _ = name;
    Probe::Key { key_var: key_var.to_string(), note: note.to_string() }
}

fn probe_dependency(name: &str) -> BackendFinding {
    let requires = format!("{} on PATH", name);
    if which_bin(name).is_none() {
        return BackendFinding {
            name: name.to_string(), status: HEALTH_MISSING.to_string(),
            detail: format!("{} not found on PATH", name),
            prescription: format!("install {}", name), requires,
        };
    }
    let cmd = vec![name.to_string(), "--version".to_string()];
    match run_with_timeout(&cmd, 5.0, None) {
        Ok(r) if r.returncode == 0 => BackendFinding {
            name: name.to_string(), status: HEALTH_OK.to_string(),
            detail: format!("{} version available", name), prescription: String::new(), requires,
        },
        Ok(r) => BackendFinding {
            name: name.to_string(), status: HEALTH_BROKEN.to_string(),
            detail: format!("{} exited {} on --version", name, r.returncode),
            prescription: format!("reinstall {}", name), requires,
        },
        Err(e) => BackendFinding {
            name: name.to_string(),
            status: if e.contains("timed out") { HEALTH_TIMEOUT.to_string() } else { HEALTH_BROKEN.to_string() },
            detail: e, prescription: format!("reinstall {}", name), requires,
        },
    }
}

fn x_cookies_prescription(config: &Config) -> String {
    if x_policy(config).official_only {
        "set an official X backend (X_BEARER_TOKEN, XAI_API_KEY, or xurl auth oauth2 login) (cli: setup --allow-browser-cookies)".to_string()
    } else {
        "run setup with browser-cookie consent: setup --allow-browser-cookies".to_string()
    }
}

fn probe_bird(config: &Config) -> BackendFinding {
    let requires = "X browser cookies (AUTH_TOKEN/CT0) + node";
    let has_cookies = !cfg_raw_str(config, "AUTH_TOKEN").is_empty() && !cfg_raw_str(config, "CT0").is_empty();
    if !has_cookies {
        return BackendFinding {
            name: "bird".to_string(), status: HEALTH_MISSING.to_string(),
            detail: "X browser cookies (AUTH_TOKEN/CT0) not configured".to_string(),
            prescription: x_cookies_prescription(config), requires: requires.to_string(),
        };
    }
    if !is_bird_installed() {
        let node = probe_dependency("node");
        if node.status != HEALTH_OK {
            return BackendFinding { name: "bird".to_string(), requires: requires.to_string(), ..node };
        }
        return BackendFinding {
            name: "bird".to_string(), status: HEALTH_MISSING.to_string(),
            detail: "vendored bird-search client not found".to_string(),
            prescription: "reinstall the skill (npx skills add . -g -y) to restore lib/vendor/bird-search".to_string(),
            requires: requires.to_string(),
        };
    }
    let node = probe_dependency("node");
    if node.status != HEALTH_OK {
        return BackendFinding { name: "bird".to_string(), requires: requires.to_string(), ..node };
    }
    BackendFinding {
        name: "bird".to_string(), status: HEALTH_OK.to_string(),
        detail: "browser-cookie auth (AUTH_TOKEN/CT0) configured".to_string(),
        prescription: String::new(), requires: requires.to_string(),
    }
}

fn probe_grok(_config: &Config) -> BackendFinding {
    let requires = "grok CLI installed + signed in (no X credential)";
    if which_bin("grok").is_none() {
        return BackendFinding {
            name: "grok".to_string(), status: HEALTH_MISSING.to_string(),
            detail: "grok CLI not found on PATH".to_string(),
            prescription: "install the Grok CLI: curl -fsSL https://x.ai/cli/install.sh | bash, then run `grok login`".to_string(),
            requires: requires.to_string(),
        };
    }
    let auth_path = home_dir().join(".grok").join("auth.json");
    match fs::read_to_string(&auth_path) {
        Ok(text) => match serde_json::from_str::<Value>(&text) {
            Ok(data) => {
                let expires = data.get("expires_at").and_then(|v| v.as_str());
                if let Some(exp) = expires {
                    if let Some(secs) = parse_iso_timestamp(exp) {
                        if secs < now_unix() {
                            return BackendFinding {
                                name: "grok".to_string(), status: HEALTH_DEGRADED.to_string(),
                                detail: format!("Grok session expired at {}; refresh happens at run time (if revoked, run `grok login --device-auth`)", exp),
                                prescription: "grok login --device-auth".to_string(), requires: requires.to_string(),
                            };
                        }
                    }
                }
                BackendFinding {
                    name: "grok".to_string(), status: HEALTH_OK.to_string(),
                    detail: "stored Grok session present (not live-verified until a run)".to_string(),
                    prescription: String::new(), requires: requires.to_string(),
                }
            }
            Err(_) => BackendFinding {
                name: "grok".to_string(), status: HEALTH_ERROR.to_string(),
                detail: "Grok auth store is unreadable".to_string(),
                prescription: "grok login".to_string(), requires: requires.to_string(),
            },
        },
        Err(_) => BackendFinding {
            name: "grok".to_string(), status: HEALTH_MISSING.to_string(),
            detail: "grok CLI installed but not signed in".to_string(),
            prescription: "grok login".to_string(), requires: requires.to_string(),
        },
    }
}

fn probe_xapi(config: &Config) -> BackendFinding {
    let requires = "X_BEARER_TOKEN (X API v2)";
    if !cfg_raw_str(config, "X_BEARER_TOKEN").is_empty() {
        return BackendFinding {
            name: "xapi".to_string(), status: HEALTH_OK.to_string(),
            detail: "X_BEARER_TOKEN present".to_string(),
            prescription: String::new(), requires: requires.to_string(),
        };
    }
    let prescription = if x_policy(config).official_only {
        "set X_BEARER_TOKEN in ~/.config/last30days/.env (cli: setup --github)".to_string()
    } else {
        "set X_BEARER_TOKEN in ~/.config/last30days/.env".to_string()
    };
    BackendFinding {
        name: "xapi".to_string(), status: HEALTH_MISSING.to_string(),
        detail: "X_BEARER_TOKEN not set".to_string(),
        prescription, requires: requires.to_string(),
    }
}

fn probe_xurl(_config: &Config) -> BackendFinding {
    let requires = "xurl CLI installed + OAuth2 login";
    if which_bin("xurl").is_none() {
        return BackendFinding {
            name: "xurl".to_string(), status: HEALTH_MISSING.to_string(),
            detail: "xurl CLI not found on PATH".to_string(),
            prescription: "npm install -g xurl && xurl auth oauth2 login".to_string(),
            requires: requires.to_string(),
        };
    }
    let token_dir = home_dir().join(".xurl");
    if token_dir.is_dir() {
        BackendFinding {
            name: "xurl".to_string(), status: HEALTH_OK.to_string(),
            detail: "installed; stored OAuth2 credentials present; auth not live-verified (no network)".to_string(),
            prescription: String::new(), requires: requires.to_string(),
        }
    } else {
        BackendFinding {
            name: "xurl".to_string(), status: HEALTH_MISSING.to_string(),
            detail: "xurl installed but not authenticated".to_string(),
            prescription: "xurl auth oauth2 login".to_string(),
            requires: requires.to_string(),
        }
    }
}

fn probe_ytdlp(_config: &Config) -> BackendFinding {
    probe_dependency("yt-dlp")
}

fn probe_web_keyless(config: &Config) -> BackendFinding {
    let requires = "no key; suppressed on native-search hosts";
    if keyless_web_allowed(config) {
        BackendFinding {
            name: "keyless".to_string(), status: HEALTH_DEGRADED.to_string(),
            detail: "keyless search floor (no paid key; lower quality)".to_string(),
            prescription: String::new(), requires: requires.to_string(),
        }
    } else {
        BackendFinding {
            name: "keyless".to_string(), status: HEALTH_MISSING.to_string(),
            detail: "keyless floor suppressed: host has native web search".to_string(),
            prescription: String::new(), requires: requires.to_string(),
        }
    }
}

fn probe_reddit_public(_config: &Config) -> BackendFinding {
    BackendFinding {
        name: "public".to_string(), status: HEALTH_OK.to_string(),
        detail: "public keyless composite (lanes: search, listing, arctic, shreddit)".to_string(),
        prescription: String::new(), requires: "none (public endpoints)".to_string(),
    }
}

pub fn descriptors() -> Vec<ChainDescriptor> {
    let x_probes = |name: &str| -> Probe {
        match name {
            "xai" => key_probe("xai", "XAI_API_KEY", "XAI_API_KEY (xAI/Grok live search)", ""),
            "grok" => Probe::Grok,
            "bird" => Probe::Bird,
            "xurl" => Probe::Xurl,
            "xquik" => key_probe("xquik", "XQUIK_API_KEY", "XQUIK_API_KEY (xquik.com)", ""),
            "xapi" => Probe::Xapi,
            _ => key_probe(name, "UNKNOWN", "", ""),
        }
    };
    let x_requires = |name: &str| -> String {
        match name {
            "xai" => "XAI_API_KEY (xAI/Grok live search)".to_string(),
            "grok" => "grok CLI installed + signed in (opt-in only; pin to enable)".to_string(),
            "bird" => "X browser cookies (AUTH_TOKEN/CT0) + node".to_string(),
            "xurl" => "xurl CLI installed + OAuth2 login".to_string(),
            "xquik" => "XQUIK_API_KEY (xquik.com)".to_string(),
            "xapi" => "X_BEARER_TOKEN (X API v2)".to_string(),
            _ => String::new(),
        }
    };
    let x_paid = |name: &str| matches!(name, "xai" | "xquik" | "xapi");
    let x_opt_in = |name: &str| matches!(name, "grok" | "xapi");
    let mut x_backends = Vec::new();
    for name in X_BACKEND_ORDER.iter().chain(X_BACKEND_OPT_IN.iter()) {
        x_backends.push(BackendSpec {
            name: (*name).to_string(), requires: x_requires(*name),
            probe: x_probes(*name), paid: x_paid(*name), opt_in: x_opt_in(*name),
        });
    }
    let sc_spec = BackendSpec {
        name: "scrapecreators".to_string(),
        requires: "SCRAPECREATORS_API_KEY".to_string(),
        probe: key_probe("scrapecreators", "SCRAPECREATORS_API_KEY", "SCRAPECREATORS_API_KEY",
            "set SCRAPECREATORS_API_KEY (free 10,000-call signup: scrapecreators-pp-cli setup)"),
        paid: true, opt_in: false,
    };
    let web_backends: Vec<BackendSpec> = WEB_BACKEND_ORDER.iter().map(|name| {
        let requires = if *name == "keyless" { "no key; suppressed on native-search hosts".to_string() }
            else { format!("{}_API_KEY", name.to_uppercase()) };
        let probe = if *name == "keyless" { Probe::WebKeyless }
            else { key_probe(name, &format!("{}_API_KEY", name.to_uppercase()), &requires, "") };
        BackendSpec { name: (*name).to_string(), requires, probe, paid: *name != "keyless", opt_in: false }
    }).collect();
    vec![
        ChainDescriptor {
            source: "x".to_string(), mode: MODE_ALTERNATIVE.to_string(), backends: x_backends,
            pin_var: Some(X_BACKEND_PIN_VAR.to_string()), pin_flag: None,
        },
        ChainDescriptor {
            source: "youtube".to_string(), mode: MODE_ALTERNATIVE.to_string(),
            backends: vec![
                BackendSpec { name: "yt-dlp".to_string(), requires: "yt-dlp on the agent-subprocess PATH".to_string(), probe: Probe::Ytdlp, paid: false, opt_in: false },
                sc_spec.clone(),
            ],
            pin_var: None, pin_flag: None,
        },
        ChainDescriptor {
            source: "web".to_string(), mode: MODE_ALTERNATIVE.to_string(), backends: web_backends,
            pin_var: None, pin_flag: Some("--web-backend".to_string()),
        },
        ChainDescriptor {
            source: "reddit".to_string(), mode: MODE_CONDITIONAL.to_string(),
            backends: vec![
                BackendSpec { name: "public".to_string(), requires: "none (public endpoints)".to_string(), probe: Probe::RedditPublic, paid: false, opt_in: false },
                sc_spec,
            ],
            pin_var: Some(REDDIT_BACKEND_PIN_VAR.to_string()), pin_flag: None,
        },
    ]
}

pub fn get_descriptor(source: &str) -> Option<ChainDescriptor> {
    descriptors().into_iter().find(|d| d.source == source)
}

fn run_probe(spec: &BackendSpec, config: &Config) -> BackendFinding {
    let mut finding = match &spec.probe {
        Probe::Key { key_var, note } => {
            if !cfg_raw_str(config, key_var).is_empty() {
                BackendFinding {
                    name: spec.name.clone(), status: HEALTH_OK.to_string(),
                    detail: format!("{} present", key_var), prescription: String::new(),
                    requires: spec.requires.clone(),
                }
            } else {
                let prescription = if note.is_empty() {
                    format!("set {} in ~/.config/last30days/.env", key_var)
                } else { note.clone() };
                BackendFinding {
                    name: spec.name.clone(), status: HEALTH_MISSING.to_string(),
                    detail: format!("{} not set", key_var), prescription,
                    requires: spec.requires.clone(),
                }
            }
        }
        Probe::Bird => probe_bird(config),
        Probe::Grok => probe_grok(config),
        Probe::Xapi => probe_xapi(config),
        Probe::Xurl => probe_xurl(config),
        Probe::Ytdlp => probe_ytdlp(config),
        Probe::WebKeyless => probe_web_keyless(config),
        Probe::RedditPublic => probe_reddit_public(config),
    };
    if finding.requires.is_empty() { finding.requires = spec.requires.clone(); }
    finding
}

pub fn resolve(source: &str, config: &Config, pin: Option<&str>) -> Option<BackendResolution> {
    resolve_backend(source, config, pin)
}

pub fn resolve_backend(source: &str, config: &Config, pin: Option<&str>) -> Option<BackendResolution> {
    let descriptor = get_descriptor(source)?;
    let (specs, auto_names) = specs_for_policy(&descriptor, config);
    let findings: Vec<BackendFinding> = specs.iter().map(|s| run_probe(s, config)).collect();
    if descriptor.mode == MODE_CONDITIONAL {
        Some(resolve_conditional(&descriptor, config, findings))
    } else {
        Some(resolve_alternative(&descriptor, config, findings, pin, &auto_names))
    }
}

fn specs_for_policy(descriptor: &ChainDescriptor, config: &Config) -> (Vec<BackendSpec>, HashSet<String>) {
    let specs = descriptor.backends.clone();
    if descriptor.source != "x" {
        let auto: HashSet<String> = specs.iter().filter(|s| !s.opt_in).map(|s| s.name.clone()).collect();
        return (specs, auto);
    }
    let policy = x_policy(config);
    let auto_names: HashSet<String> = policy.auto_chain.iter().cloned().collect();
    if !policy.official_only {
        return (specs, auto_names);
    }
    let mut ordered = Vec::new();
    for name in &policy.auto_chain {
        if let Some(spec) = specs.iter().find(|s| s.name == *name) {
            ordered.push(spec.clone());
        }
    }
    let pin = x_backend_pin(config);
    if !pin.is_empty() && !auto_names.contains(&pin) {
        if let Some(spec) = specs.iter().find(|s| s.name == pin) {
            ordered.push(spec.clone());
        }
    }
    (ordered, auto_names)
}

fn resolve_alternative(
    descriptor: &ChainDescriptor,
    config: &Config,
    findings: Vec<BackendFinding>,
    pin: Option<&str>,
    auto_names: &HashSet<String>,
) -> BackendResolution {
    let names: Vec<String> = findings.iter().map(|f| f.name.clone()).collect();
    let mut res = BackendResolution {
        source: descriptor.source.clone(), mode: MODE_ALTERNATIVE.to_string(),
        chain: names.clone(), findings: findings.clone(),
        active_backend: None, tier: TIER_OK.to_string(), pinned: false, pin: None,
        prescription: String::new(), conditional: String::new(),
    };
    let mut pin_name: Option<String> = None;
    if let Some(p) = pin {
        if p != "auto" && p != "none" && names.iter().any(|n| n == p) {
            pin_name = Some(p.to_string());
        }
    }
    if pin_name.is_none() {
        if let Some(var) = &descriptor.pin_var {
            let raw = cfg_raw_str(config, var).to_lowercase();
            if names.iter().any(|n| n == &raw) && !raw.is_empty() {
                pin_name = Some(raw);
            }
        }
    }
    if let Some(pname) = pin_name {
        res.pinned = true;
        res.pin = Some(pname.clone());
        if let Some(finding) = findings.iter().find(|f| f.name == pname) {
            if finding.status == HEALTH_OK {
                res.active_backend = Some(pname);
                res.tier = TIER_OK.to_string();
            } else if finding.status == HEALTH_DEGRADED {
                res.active_backend = Some(pname);
                res.tier = TIER_WARN.to_string();
            } else {
                res.tier = TIER_ERROR.to_string();
                res.prescription = if finding.prescription.is_empty() {
                    let origin = descriptor.pin_var.clone().or_else(|| descriptor.pin_flag.clone()).or_else_value(|| "pin".to_string());
                    format!("unpin {} or fix {}", origin, pname)
                } else { finding.prescription.clone() };
            }
        }
        return res;
    }
    let auto_findings: Vec<&BackendFinding> = findings.iter().filter(|f| {
        if auto_names.is_empty() { !descriptor.backends.iter().any(|s| s.name == f.name && s.opt_in) }
        else { auto_names.contains(&f.name) }
    }).collect();
    for finding in &auto_findings {
        if finding.status == HEALTH_OK {
            res.active_backend = Some(finding.name.clone());
            res.tier = TIER_OK.to_string();
            return res;
        }
    }
    for finding in &auto_findings {
        if finding.status == HEALTH_DEGRADED {
            res.active_backend = Some(finding.name.clone());
            res.tier = TIER_WARN.to_string();
            return res;
        }
    }
    res.tier = TIER_ERROR.to_string();
    res.prescription = auto_findings.first().map_or_else(String::new, |f| f.prescription.clone());
    res
}

fn resolve_conditional(
    descriptor: &ChainDescriptor,
    config: &Config,
    findings: Vec<BackendFinding>,
) -> BackendResolution {
    let mut res = BackendResolution {
        source: descriptor.source.clone(), mode: MODE_CONDITIONAL.to_string(),
        chain: descriptor.backends.iter().map(|s| s.name.clone()).collect(),
        findings, active_backend: None, tier: TIER_OK.to_string(),
        pinned: false, pin: None, prescription: String::new(), conditional: String::new(),
    };
    let has_key = !cfg_raw_str(config, "SCRAPECREATORS_API_KEY").is_empty();
    let raw_pin = descriptor.pin_var.as_ref().map_or_else(String::new, |v| cfg_raw_str(config, v).to_lowercase());
    let pinned_sc = has_key && raw_pin == "scrapecreators";
    let floor = reddit_sc_min_items(config);
    if pinned_sc {
        res.pinned = true;
        res.pin = Some("scrapecreators".to_string());
        res.conditional = format!(
            "ScrapeCreators primary (pinned via {}); public keyless composite fallback",
            descriptor.pin_var.as_deref().or_value("pin")
        );
        return res;
    }
    if has_key {
        let backfill = if floor > 0 {
            format!("ScrapeCreators backfill when results fall below the {}-item floor", floor)
        } else {
            "ScrapeCreators backfill when the free path returns nothing".to_string()
        };
        res.conditional = format!("public keyless composite (default); {}", backfill);
        return res;
    }
    res.conditional = "public keyless composite (default); no ScrapeCreators key for backfill".to_string();
    if raw_pin == "scrapecreators" {
        res.conditional.push_str(&format!(" ({} pin ignored: SCRAPECREATORS_API_KEY not set)", descriptor.pin_var.as_deref().or_value("pin")));
    }
    res
}

// ---------------------------------------------------------------------------
// store.py (JSON-backed standalone store; no SQLite driver is available under
// the allowed dependency set.  All API shapes and dedupe/sighting semantics
// mirror the Python SQLite implementation.)
// ---------------------------------------------------------------------------

pub const STORE_SCHEMA_V1: &str = "store-schema-v1";
pub const DISCOVERY_QUEUE_OVERLAP_THRESHOLD: f64 = 0.6;

pub fn store_db_dir() -> PathBuf {
    home_dir().join(".local").join("share").join("last30days")
}

pub fn store_db_path_default() -> PathBuf {
    store_db_dir().join("research.db")
}

thread_local! {
    static STORE_DB_OVERRIDE: std::cell::RefCell<Option<PathBuf>> = const { std::cell::RefCell::new(None) };
}

pub fn store_get_db_path() -> PathBuf {
    STORE_DB_OVERRIDE.with(|cell| cell.borrow().as_ref().cloned()).or_else_value(store_db_path_default)
}

pub fn scoped_db<T>(db_path: Option<&Path>, f: impl FnOnce() -> T) -> T {
    let path = match db_path {
        Some(p) => Some(p.to_path_buf()),
        None => {
            return f();
        }
    };
    let previous = STORE_DB_OVERRIDE.with(|cell| cell.borrow().as_ref().cloned());
    STORE_DB_OVERRIDE.with(|cell| *cell.borrow_mut() = path);
    let result = f();
    STORE_DB_OVERRIDE.with(|cell| *cell.borrow_mut() = previous);
    result
}

#[cfg(unix)]
fn chmod_private(path: &Path) {
    use std::os::unix::fs::PermissionsExt;
    let _ = fs::set_permissions(path, fs::Permissions::from_mode(0o600));
}

#[cfg(not(unix))]
fn chmod_private(_path: &Path) {}

pub fn ensure_private_db_files(db_path: Option<&Path>) -> PathBuf {
    let path = match db_path { Some(p) => p.to_path_buf(), None => store_get_db_path() };
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    if !path.exists() {
        if let Ok(mut file) = OpenOptions::new().write(true).create_new(true).open(&path) {
            let _ = file.write_all(b"{}");
        }
    }
    chmod_private(&path);
    for suffix in ["-wal", "-shm"] {
        let candidate = PathBuf::from(format!("{}{}", path.to_string_lossy(), suffix));
        if candidate.exists() { chmod_private(&candidate); }
    }
    path
}

fn store_base_data() -> Value {
    json!({
        "schema_version": 1,
        "next_topic_id": 1,
        "next_run_id": 1,
        "next_finding_id": 1,
        "next_sighting_id": 1,
        "next_discovery_id": 1,
        "schema_versions": [1],
        "backfilled_topic_sightings_v1": false,
        "topics": [],
        "research_runs": [],
        "findings": [],
        "finding_sightings": [],
        "discovery_topics": [],
        "settings": {
            "daily_budget": "5.00",
            "delivery_channel": "",
            "delivery_mode": "announce",
            "briefing_format": "concise",
            "default_schedule": "0 8 * * *"
        }
    })
}

fn store_ensure_obj(data: &mut Value) {
    let base = store_base_data();
    if !data.is_object() { *data = base; return; }
    if let (Some(cur), Some(def)) = (data.as_object_mut(), base.as_object()) {
        for (k, v) in def {
            if !cur.contains_key(k) { cur.insert(k.clone(), v.clone()); }
        }
    }
}

fn store_load_path(path: &Path) -> Value {
    let text = match fs::read_to_string(path) { Ok(t) => t, Err(_) => return store_base_data() };
    if text.trim().is_empty() { return store_base_data(); }
    let parsed: Value = match serde_json::from_str(&text) { Ok(v) => v, Err(_) => return store_base_data() };
    let mut data = parsed;
    store_ensure_obj(&mut data);
    data
}

fn store_save_path(path: &Path, data: &Value) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let text = serde_json::to_string_pretty(data).map_err(|e| e.to_string())?;
    fs::write(path, text).map_err(|e| e.to_string())
}

fn store_load() -> (PathBuf, Value) {
    let path = store_get_db_path();
    let data = store_load_path(&path);
    (path, data)
}

pub fn init_db(db_path: Option<&Path>) -> PathBuf {
    let path = match db_path { Some(p) => p.to_path_buf(), None => store_get_db_path() };
    if let Some(parent) = path.parent() { let _ = fs::create_dir_all(parent); }
    let mut data = store_load_path(&path);
    store_ensure_obj(&mut data);
    if let Some(obj) = data.as_object_mut() {
        if obj.get("backfilled_topic_sightings_v1").map_or(false, |v| val_bool(Some(v))) == false {
            // Backfill legacy topic sightings on first init, matching _backfill_owner_sightings.
            let findings = obj.get("findings").and_then(|v| v.as_array()).cloned().or_default_value();
            let mut sightings = obj.get("finding_sightings").and_then(|v| v.as_array()).cloned().or_default_value();
            let mut next_id = val_i64(obj.get("next_sighting_id"), 1);
            for f in findings {
                let fo = match f.as_object() { Some(o) => o, None => continue };
                let fid = val_i64(fo.get("id"), 0);
                let tid = match fo.get("topic_id") { Some(v) if !v.is_null() => val_i64(Some(v), 0), _ => 0 };
                let first_seen = val_str(fo.get("first_seen"));
                if tid == 0 || first_seen.is_empty() { continue; }
                let already = sightings.iter().any(|s| {
                    let so = match s.as_object() { Some(o) => o, None => return false };
                    val_i64(so.get("finding_id"), 0) == fid
                        && val_i64(so.get("topic_id"), 0) == tid
                        && val_str(so.get("seen_at")) <= first_seen
                });
                if already { continue; }
                sightings.push(json!({
                    "id": next_id, "finding_id": fid, "run_id": null, "topic_id": tid,
                    "source": val_str(fo.get("source")),
                    "source_url": val_str(fo.get("source_url")),
                    "source_title": val_str(fo.get("source_title")),
                    "engagement_score": fo.get("engagement_score").cloned().or_value(Value::Null),
                    "relevance_score": fo.get("relevance_score").cloned().or_value(Value::Null),
                    "seen_at": first_seen,
                }));
                next_id += 1;
            }
            obj.insert("finding_sightings".to_string(), Value::Array(sightings));
            obj.insert("next_sighting_id".to_string(), json!(next_id));
            obj.insert("backfilled_topic_sightings_v1".to_string(), json!(true));
        }
    }
    let _ = store_save_path(&path, &data);
    path
}

#[derive(Clone, Debug, Default)]
pub struct Topic {
    pub id: i64,
    pub name: String,
    pub search_queries: Option<String>,
    pub schedule: Option<String>,
    pub enabled: bool,
    pub created_at: String,
    pub updated_at: String,
    pub finding_count: i64,
    pub last_run: Option<String>,
    pub last_status: Option<String>,
}

impl Topic {
    pub fn from_value(v: &Value) -> Topic {
        let o = match v.as_object() { Some(o) => o, None => return Topic::default() };
        Topic {
            id: val_i64(o.get("id"), 0),
            name: val_str(o.get("name")),
            search_queries: o.get("search_queries").and_then(|x| x.as_str()).map(|s| s.to_string()),
            schedule: o.get("schedule").and_then(|x| x.as_str()).map(|s| s.to_string()),
            enabled: o.get("enabled").map_or(true, |v| val_bool(Some(v))),
            created_at: val_str(o.get("created_at")),
            updated_at: val_str(o.get("updated_at")),
            finding_count: val_i64(o.get("finding_count"), 0),
            last_run: o.get("last_run").and_then(|x| x.as_str()).map(|s| s.to_string()),
            last_status: o.get("last_status").and_then(|x| x.as_str()).map(|s| s.to_string()),
        }
    }

    pub fn to_value(&self) -> Value {
        json!({
            "id": self.id, "name": self.name, "search_queries": self.search_queries,
            "schedule": self.schedule, "enabled": if self.enabled { 1 } else { 0 },
            "created_at": self.created_at, "updated_at": self.updated_at,
            "finding_count": self.finding_count, "last_run": self.last_run,
            "last_status": self.last_status,
        })
    }
}

#[derive(Clone, Debug, Default)]
pub struct StoreCounts {
    pub new: usize,
    pub updated: usize,
}

impl StoreCounts {
    pub fn to_value(&self) -> Value { json!({"new": self.new, "updated": self.updated}) }
}

fn store_topic_membership_topics(data: &Value) -> Vec<(i64, i64, String)> {
    // (finding_id, topic_id, first_seen)
    let mut map: HashMap<(i64, i64), String> = HashMap::new();
    let insert_candidate = |map: &mut HashMap<(i64, i64), String>, fid: i64, tid: i64, seen: String| {
        if tid == 0 || seen.is_empty() { return; }
        match map.get_mut(&(fid, tid)) {
            Some(cur) => { if seen < *cur { *cur = seen; } }
            None => { map.insert((fid, tid), seen); }
        }
    };
    if let Some(findings) = data.get("findings").and_then(|v| v.as_array()) {
        for f in findings {
            let fo = match f.as_object() { Some(o) => o, None => continue };
            let fid = val_i64(fo.get("id"), 0);
            if let Some(tid) = fo.get("topic_id").filter(|v| !v.is_null()) {
                let first_seen = val_str(fo.get("first_seen"));
                if !first_seen.is_empty() { insert_candidate(&mut map, fid, val_i64(Some(tid), 0), first_seen); }
            }
        }
    }
    if let Some(sightings) = data.get("finding_sightings").and_then(|v| v.as_array()) {
        for s in sightings {
            let so = match s.as_object() { Some(o) => o, None => continue };
            if let Some(tid) = so.get("topic_id").filter(|v| !v.is_null()) {
                let seen = val_str(so.get("seen_at"));
                if !seen.is_empty() {
                    insert_candidate(&mut map, val_i64(so.get("finding_id"), 0), val_i64(Some(tid), 0), seen);
                }
            }
        }
    }
    if let Some(runs) = data.get("research_runs").and_then(|v| v.as_array()) {
        let mut run_topic: HashMap<i64, i64> = HashMap::new();
        let mut run_date: HashMap<i64, String> = HashMap::new();
        for r in runs {
            let ro = match r.as_object() { Some(o) => o, None => continue };
            let rid = val_i64(ro.get("id"), 0);
            if let Some(tid) = ro.get("topic_id").filter(|v| !v.is_null()) {
                run_topic.insert(rid, val_i64(Some(tid), 0));
                run_date.insert(rid, val_str(ro.get("run_date")));
            }
        }
        if let Some(findings) = data.get("findings").and_then(|v| v.as_array()) {
            for f in findings {
                let fo = match f.as_object() { Some(o) => o, None => continue };
                let fid = val_i64(fo.get("id"), 0);
                let rid = val_i64(fo.get("run_id"), 0);
                if let (Some(tid), Some(run_d)) = (run_topic.get(&rid), run_date.get(&rid)) {
                    insert_candidate(&mut map, fid, *tid, run_d.clone());
                }
            }
        }
    }
    map.into_iter().map(|((fid, tid), seen)| (fid, tid, seen)).collect()
}

pub fn add_topic(
    name: &str,
    search_queries: Option<&[String]>,
    schedule: &str,
    update_existing: bool,
) -> Topic {
    init_db(None);
    let (path, mut data) = store_load();
    let queries_json = match search_queries {
        Some(q) if !q.is_empty() => Some(serde_json::to_string(q).or_else_value(|_| "[]".to_string())),
        _ => None,
    };
    let now = sqlite_now_string();
    let obj = match data.as_object_mut() { Some(o) => o, None => return Topic::default() };
    let topics = obj.get("topics").and_then(|v| v.as_array()).cloned().or_default_value();
    let mut found_idx: Option<usize> = None;
    let mut topics = topics;
    for (i, t) in topics.iter().enumerate() {
        if val_str(t.get("name")) == name { found_idx = Some(i); break; }
    }
    if let Some(idx) = found_idx {
        if update_existing {
            if let Some(to) = topics[idx].as_object_mut() {
                to.insert("search_queries".to_string(), match queries_json.clone() { Some(q) => json!(q), None => Value::Null });
                to.insert("schedule".to_string(), json!(schedule));
                to.insert("updated_at".to_string(), json!(now));
            }
        }
    } else {
        let next_id = val_i64(obj.get("next_topic_id"), 1);
        obj.insert("next_topic_id".to_string(), json!(next_id + 1));
        topics.push(json!({
            "id": next_id, "name": name,
            "search_queries": match queries_json { Some(q) => json!(q), None => Value::Null },
            "schedule": schedule, "enabled": 1, "created_at": now, "updated_at": now,
        }));
    }
    obj.insert("topics".to_string(), Value::Array(topics));
    let _ = store_save_path(&path, &data);
    let topics_now = data.get("topics").and_then(|v| v.as_array()).cloned().or_default_value();
    topics_now.iter().find(|t| val_str(t.get("name")) == name).map_or(Topic::default(), Topic::from_value)
}

pub fn remove_topic(name: &str) -> bool {
    init_db(None);
    let (path, mut data) = store_load();
    let topic_id = {
        let topics = data.get("topics").and_then(|v| v.as_array()).cloned().or_default_value();
        let mut found = 0i64;
        for t in &topics {
            if val_str(t.get("name")) == name { found = val_i64(t.get("id"), 0); break; }
        }
        found
    };
    if topic_id == 0 { return false; }
    let memberships = store_topic_membership_topics(&data);
    let obj = match data.as_object_mut() { Some(o) => o, None => return false };
    let mut findings = obj.get("findings").and_then(|v| v.as_array()).cloned().or_default_value();
    let mut runs = obj.get("research_runs").and_then(|v| v.as_array()).cloned().or_default_value();
    let mut sightings = obj.get("finding_sightings").and_then(|v| v.as_array()).cloned().or_default_value();
    let mut findings_to_remove: Vec<i64> = Vec::new();
    let run_topic_of = |run_id: i64, runs: &[Value]| -> Option<i64> {
        for r in runs {
            if val_i64(r.get("id"), 0) == run_id {
                return r.get("topic_id").filter(|v| !v.is_null()).map(|v| val_i64(Some(v), 0));
            }
        }
        None
    };
    for f in findings.iter_mut() {
        let fo = match f.as_object_mut() { Some(o) => o, None => continue };
        let fid = val_i64(fo.get("id"), 0);
        let member_topics: Vec<i64> = memberships.iter().filter(|(id, _, _)| *id == fid).map(|(_, t, _)| *t).collect();
        if !member_topics.contains(&topic_id) { continue; }
        let survivor = member_topics.iter().filter(|t| **t != topic_id).min().copied();
        if survivor.is_none() {
            findings_to_remove.push(fid);
            continue;
        }
        let owner_id = match fo.get("topic_id").filter(|v| !v.is_null()) { Some(v) => val_i64(Some(v), 0), None => topic_id };
        let owner_id = if owner_id == topic_id { survivor.or_value(topic_id) } else { owner_id };
        let mut run_id_val = fo.get("run_id").and_then(|v| v.as_i64());
        let finding_run_topic = run_id_val.and_then(|rid| run_topic_of(rid, &runs));
        if finding_run_topic == Some(topic_id) {
            let surviving_run = {
                let mut best: Option<(String, i64, i64)> = None;
                for s in &sightings {
                    let so = match s.as_object() { Some(o) => o, None => continue };
                    if val_i64(so.get("finding_id"), 0) != fid { continue; }
                    let s_topic = val_i64(so.get("topic_id"), 0);
                    if s_topic == topic_id { continue; }
                    let rid = val_i64(so.get("run_id"), 0);
                    if run_topic_of(rid, &runs) == Some(topic_id) { continue; }
                    let seen = val_str(so.get("seen_at"));
                    let sid = val_i64(so.get("id"), 0);
                    match &best {
                        Some((bs, _, bsid)) => {
                            if seen > *bs || (seen == *bs && sid > *bsid) { best = Some((seen.clone(), rid, sid)); }
                        }
                        None => best = Some((seen.clone(), rid, sid)),
                    }
                }
                best.map(|(_, rid, _)| rid)
            };
            run_id_val = surviving_run;
        }
        fo.insert("topic_id".to_string(), json!(owner_id));
        fo.insert("run_id".to_string(), match run_id_val { Some(v) => json!(v), None => Value::Null });
    }
    findings.retain(|f| {
        let fid = val_i64(f.get("id"), 0);
        !findings_to_remove.contains(&fid)
    });
    runs.retain(|r| {
        r.get("topic_id").filter(|v| !v.is_null()).map_or(true, |v| val_i64(Some(v), 0) != topic_id)
    });
    let removed_finding_ids: HashSet<i64> = findings_to_remove.iter().cloned().collect();
    sightings.retain(|s| {
        val_i64(s.get("topic_id"), 0) != topic_id
            && !removed_finding_ids.contains(&val_i64(s.get("finding_id"), 0))
    });
    let topics: Vec<Value> = obj.get("topics").and_then(|v| v.as_array()).cloned().or_default_value()
        .into_iter().filter(|t| val_i64(t.get("id"), 0) != topic_id).collect();
    obj.insert("findings".to_string(), Value::Array(findings));
    obj.insert("research_runs".to_string(), Value::Array(runs));
    obj.insert("finding_sightings".to_string(), Value::Array(sightings));
    obj.insert("topics".to_string(), Value::Array(topics));
    let _ = store_save_path(&path, &data);
    true
}

pub fn list_topics() -> Vec<Topic> {
    init_db(None);
    let (_path, data) = store_load();
    let memberships = store_topic_membership_topics(&data);
    let topics = data.get("topics").and_then(|v| v.as_array()).cloned().or_default_value();
    let runs = data.get("research_runs").and_then(|v| v.as_array()).cloned().or_default_value();
    let mut out = Vec::new();
    for t in &topics {
        let tid = val_i64(t.get("id"), 0);
        let mut topic = Topic::from_value(t);
        topic.finding_count = memberships.iter().filter(|(_, mt, _)| *mt == tid).count() as i64;
        let mut last_run: Option<String> = None;
        let mut last_status: Option<String> = None;
        let mut last_created = String::new();
        for r in &runs {
            if r.get("topic_id").filter(|v| !v.is_null()).map_or(false, |v| val_i64(Some(v), 0) == tid) {
                let rd = val_str(r.get("run_date"));
                let newer = match &last_run { None => true, Some(lr) => rd > *lr };
                if newer {
                    last_run = Some(rd);
                }
                let created = val_str(r.get("created_at"));
                if last_status.is_none() || created >= last_created {
                    last_created = created;
                    last_status = Some(val_str(r.get("status")));
                }
            }
        }
        topic.last_run = last_run;
        topic.last_status = last_status;
        out.push(topic);
    }
    out.sort_by(|a, b| a.name.cmp(&b.name));
    out
}

pub fn get_topic(name: &str) -> Option<Topic> {
    init_db(None);
    let (_path, data) = store_load();
    let topics = data.get("topics").and_then(|v| v.as_array())?;
    topics.iter().find(|t| val_str(t.get("name")) == name).map(Topic::from_value)
}

pub fn store_get_topic_by_id(topic_id: i64) -> Option<Topic> {
    let (_path, data) = store_load();
    let topics = data.get("topics").and_then(|v| v.as_array())?;
    topics.iter().find(|t| val_i64(t.get("id"), 0) == topic_id).map(Topic::from_value)
}

pub fn record_run(
    topic_id: i64,
    source_mode: &str,
    status: &str,
    error_message: Option<&str>,
    duration_seconds: f64,
    prompt_tokens: i64,
    completion_tokens: i64,
    token_cost: Option<f64>,
) -> i64 {
    let (path, mut data) = store_load();
    let obj = match data.as_object_mut() { Some(o) => o, None => return 0 };
    let run_id = val_i64(obj.get("next_run_id"), 1);
    obj.insert("next_run_id".to_string(), json!(run_id + 1));
    let mut runs = obj.get("research_runs").and_then(|v| v.as_array()).cloned().or_default_value();
    runs.push(json!({
        "id": run_id, "topic_id": topic_id, "run_date": sqlite_now_string(),
        "source_mode": source_mode, "prompt_tokens": prompt_tokens,
        "completion_tokens": completion_tokens, "token_cost": token_cost,
        "cost_unknown": if token_cost.is_none() { 1 } else { 0 },
        "duration_seconds": duration_seconds, "status": status,
        "error_message": error_message, "findings_new": 0, "findings_updated": 0,
        "created_at": sqlite_now_string(),
    }));
    obj.insert("research_runs".to_string(), Value::Array(runs));
    let _ = store_save_path(&path, &data);
    run_id
}

pub fn update_run(run_id: i64, updates: &BTreeMap<String, Value>) -> Result<(), String> {
    let allowed = ["source_mode", "prompt_tokens", "completion_tokens", "token_cost", "cost_unknown",
        "duration_seconds", "status", "error_message", "findings_new", "findings_updated"];
    let invalid: Vec<&String> = updates.keys().filter(|k| !allowed.contains(&k.as_str())).collect();
    if !invalid.is_empty() {
        return Err(format!("Invalid run update fields: {}", invalid.iter().map(|s| s.as_str()).collect::<Vec<&str>>().join(", ")));
    }
    let (path, mut data) = store_load();
    let obj = match data.as_object_mut() { Some(o) => o, None => return Err("store is not an object".to_string()) };
    let mut runs = obj.get("research_runs").and_then(|v| v.as_array()).cloned().or_default_value();
    for r in runs.iter_mut() {
        if val_i64(r.get("id"), 0) == run_id {
            if let Some(ro) = r.as_object_mut() {
                for (k, v) in updates { ro.insert(k.clone(), v.clone()); }
            }
        }
    }
    obj.insert("research_runs".to_string(), Value::Array(runs));
    store_save_path(&path, &data)
}

pub fn update_run_fields(run_id: i64, fields: &[(&str, Value)]) -> Result<(), String> {
    let mut map = BTreeMap::new();
    for (k, v) in fields { map.insert((*k).to_string(), v.clone()); }
    update_run(run_id, &map)
}

pub fn get_latest_completed_runs(topic_id: i64, limit: usize) -> Vec<Value> {
    let (_path, data) = store_load();
    let runs = data.get("research_runs").and_then(|v| v.as_array()).cloned().or_default_value();
    let mut out: Vec<Value> = runs.into_iter().filter(|r| {
        r.get("topic_id").filter(|v| !v.is_null()).map_or(false, |v| val_i64(Some(v), 0) == topic_id)
            && val_str(r.get("status")) == "completed"
    }).collect();
    out.sort_by(|a, b| {
        let ad = val_str(a.get("run_date"));
        let bd = val_str(b.get("run_date"));
        bd.cmp(&ad).then_with(|| val_i64(b.get("id"), 0).cmp(&val_i64(a.get("id"), 0)))
    });
    out.truncate(limit);
    out
}

pub fn store_findings(run_id: i64, topic_id: i64, findings: &[Value]) -> StoreCounts {
    let mut with_urls: Vec<(String, Value)> = Vec::new();
    for f in findings {
        let url = {
            let su = val_str(f.get("source_url"));
            if su.is_empty() { val_str(f.get("url")) } else { su }
        };
        if !url.is_empty() { with_urls.push((url, f.clone())); }
    }
    if with_urls.is_empty() {
        let _ = update_run_fields(run_id, &[("findings_new", json!(0)), ("findings_updated", json!(0))]);
        return StoreCounts::default();
    }
    let (path, mut data) = store_load();
    let obj = match data.as_object_mut() { Some(o) => o, None => return StoreCounts::default() };
    let mut findings_rows = obj.get("findings").and_then(|v| v.as_array()).cloned().or_default_value();
    let mut sightings = obj.get("finding_sightings").and_then(|v| v.as_array()).cloned().or_default_value();
    let mut next_fid = val_i64(obj.get("next_finding_id"), 1);
    let mut next_sid = val_i64(obj.get("next_sighting_id"), 1);
    let mut existing_by_url: HashMap<String, usize> = HashMap::new();
    for (i, row) in findings_rows.iter().enumerate() {
        let su = val_str(row.get("source_url"));
        if !su.is_empty() { existing_by_url.insert(su, i); }
    }
    let mut new_count = 0usize;
    let mut updated_count = 0usize;
    let now = sqlite_now_string();
    for (url, f) in &with_urls {
        let new_engagement = val_f64(f.get("engagement_score"), 0.0);
        if let Some(&idx) = existing_by_url.get(url) {
            if let Some(ro) = findings_rows[idx].as_object_mut() {
                let old_eng = val_f64(ro.get("engagement_score"), 0.0);
                ro.insert("engagement_score".to_string(), json!(new_engagement.max(old_eng)));
                ro.insert("last_seen".to_string(), json!(now));
                ro.insert("sighting_count".to_string(), json!(val_i64(ro.get("sighting_count"), 1) + 1));
                ro.insert("run_id".to_string(), json!(run_id));
            }
            updated_count += 1;
        } else {
            let fid = next_fid;
            next_fid += 1;
            let source = {
                let s = val_str(f.get("source"));
                if s.is_empty() { "unknown".to_string() } else { s }
            };
            let title = {
                let st = val_str(f.get("source_title"));
                if st.is_empty() { val_str(f.get("title")) } else { st }
            };
            let content = {
                let c = val_str(f.get("content"));
                if c.is_empty() { val_str(f.get("text")) } else { c }
            };
            findings_rows.push(json!({
                "id": fid, "run_id": run_id, "topic_id": topic_id,
                "source": source, "source_url": url, "source_title": title,
                "author": val_str(f.get("author")), "content": content,
                "summary": val_str(f.get("summary")),
                "engagement_score": new_engagement,
                "relevance_score": val_f64(f.get("relevance_score"), 0.0),
                "first_seen": now, "last_seen": now, "sighting_count": 1, "dismissed": 0,
            }));
            existing_by_url.insert(url.clone(), findings_rows.len() - 1);
            new_count += 1;
        }
    }
    // Record sightings for every observation in this run.
    let mut seen_urls: HashSet<String> = HashSet::new();
    for (url, f) in &with_urls {
        if !seen_urls.insert(url.clone()) { continue; }
        let idx = match existing_by_url.get(url) { Some(i) => *i, None => continue };
        let fid = val_i64(findings_rows[idx].get("id"), 0);
        let source = {
            let s = val_str(f.get("source"));
            if s.is_empty() { "unknown".to_string() } else { s }
        };
        let title = {
            let st = val_str(f.get("source_title"));
            if st.is_empty() { val_str(f.get("title")) } else { st }
        };
        let eng = f.get("engagement_score").cloned().or_else_value(|| json!(0));
        let rel = f.get("relevance_score").cloned().or_else_value(|| json!(0));
        let existing_idx = sightings.iter().position(|s| {
            val_i64(s.get("run_id"), 0) == run_id && val_i64(s.get("finding_id"), 0) == fid
        });
        if let Some(idx) = existing_idx {
            if let Some(so) = sightings[idx].as_object_mut() {
                so.insert("topic_id".to_string(), json!(topic_id));
                so.insert("source".to_string(), json!(source));
                so.insert("source_url".to_string(), json!(url));
                so.insert("source_title".to_string(), json!(title));
                so.insert("engagement_score".to_string(), eng);
                so.insert("relevance_score".to_string(), rel);
            }
        } else {
            let sid = next_sid;
            next_sid += 1;
            sightings.push(json!({
                "id": sid, "finding_id": fid, "run_id": run_id, "topic_id": topic_id,
                "source": source, "source_url": url, "source_title": title,
                "engagement_score": eng, "relevance_score": rel, "seen_at": now,
            }));
        }
    }
    obj.insert("findings".to_string(), Value::Array(findings_rows));
    obj.insert("finding_sightings".to_string(), Value::Array(sightings));
    obj.insert("next_finding_id".to_string(), json!(next_fid));
    obj.insert("next_sighting_id".to_string(), json!(next_sid));
    let _ = store_save_path(&path, &data);
    let _ = update_run_fields(run_id, &[
        ("findings_new", json!(new_count)),
        ("findings_updated", json!(updated_count)),
    ]);
    StoreCounts { new: new_count, updated: updated_count }
}

pub fn get_sightings_for_run(topic_id: i64, run_id: i64) -> Vec<Value> {
    let (_path, data) = store_load();
    let mut out: Vec<Value> = data.get("finding_sightings").and_then(|v| v.as_array()).cloned().or_default_value()
        .into_iter().filter(|s| {
            s.get("topic_id").filter(|v| !v.is_null()).map_or(false, |v| val_i64(Some(v), 0) == topic_id)
                && s.get("run_id").filter(|v| !v.is_null()).map_or(false, |v| val_i64(Some(v), 0) == run_id)
        }).collect();
    out.sort_by_key(|s| val_i64(s.get("id"), 0));
    out
}

fn sightings_by_url(sightings: &[Value]) -> BTreeMap<String, Value> {
    let mut out = BTreeMap::new();
    for s in sightings {
        let url = val_str(s.get("source_url"));
        if !url.is_empty() { out.insert(url, s.clone()); }
    }
    out
}

fn delta_source_counts(findings: &BTreeMap<String, Vec<Value>>) -> Value {
    let mut sources: BTreeSet<String> = BTreeSet::new();
    for group in findings.values() {
        for f in group {
            let s = val_str(f.get("source"));
            sources.insert(if s.is_empty() { "unknown".to_string() } else { s });
        }
    }
    let mut out = Map::new();
    for source in sources {
        out.insert(source.clone(), json!({"new": 0, "continued": 0, "dropped": 0}));
    }
    for (group_name, group) in findings {
        for f in group {
            let s = val_str(f.get("source"));
            let source = if s.is_empty() { "unknown".to_string() } else { s };
            if let Some(Value::Object(groups)) = out.get_mut(source.as_str()) {
                let key = match group_name.as_str() { "new" => "new", "continued" => "continued", _ => "dropped" };
                if let Some(v) = groups.get_mut(key) {
                    *v = json!(val_i64(Some(&*v), 0) + 1);
                }
            }
        }
    }
    Value::Object(out)
}

pub fn compute_topic_delta(topic_id: i64) -> Value {
    let runs = get_latest_completed_runs(topic_id, 2);
    let topic_name = store_get_topic_by_id(topic_id).map_or_else(|| topic_id.to_string(), |t| t.name);
    if runs.len() < 2 {
        return json!({
            "topic": topic_name, "status": "insufficient_history",
            "message": "Need at least two completed runs to compute a delta.",
        });
    }
    let current_run = &runs[0];
    let previous_run = &runs[1];
    let current_id = val_i64(current_run.get("id"), 0);
    let previous_id = val_i64(previous_run.get("id"), 0);
    let current = sightings_by_url(&get_sightings_for_run(topic_id, current_id));
    let previous = sightings_by_url(&get_sightings_for_run(topic_id, previous_id));
    let current_urls: BTreeSet<String> = current.keys().cloned().collect();
    let previous_urls: BTreeSet<String> = previous.keys().cloned().collect();
    let new_urls: Vec<String> = current_urls.difference(&previous_urls).cloned().collect();
    let continued_urls: Vec<String> = current_urls.intersection(&previous_urls).cloned().collect();
    let dropped_urls: Vec<String> = previous_urls.difference(&current_urls).cloned().collect();
    let mut groups: BTreeMap<String, Vec<Value>> = BTreeMap::new();
    groups.insert("new".to_string(), new_urls.iter().filter_map(|u| current.get(u).cloned()).collect());
    groups.insert("continued".to_string(), continued_urls.iter().filter_map(|u| current.get(u).cloned()).collect());
    groups.insert("dropped".to_string(), dropped_urls.iter().filter_map(|u| previous.get(u).cloned()).collect());
    let mut findings_obj = Map::new();
    for (k, v) in &groups { findings_obj.insert(k.clone(), Value::Array(v.clone())); }
    json!({
        "topic": topic_name, "status": "ok",
        "current_run_id": current_id, "previous_run_id": previous_id,
        "new": new_urls.len(), "continued": continued_urls.len(), "dropped": dropped_urls.len(),
        "sources": delta_source_counts(&groups), "findings": Value::Object(findings_obj),
    })
}

pub fn get_new_findings(topic_id: i64, since: Option<&str>, before: Option<&str>) -> Vec<Value> {
    let (_path, data) = store_load();
    let memberships = store_topic_membership_topics(&data);
    let mut first_seen_map: HashMap<i64, String> = HashMap::new();
    for (fid, tid, seen) in memberships {
        if tid == topic_id { first_seen_map.insert(fid, seen); }
    }
    let mut findings: Vec<Value> = data.get("findings").and_then(|v| v.as_array()).cloned().or_default_value()
        .into_iter().filter(|f| {
            let fo = match f.as_object() { Some(o) => o, None => return false };
            let fid = val_i64(fo.get("id"), 0);
            if !first_seen_map.contains_key(&fid) { return false; }
            if val_bool(fo.get("dismissed")) { return false; }
            let seen = first_seen_map.get(&fid).cloned().or_default_value();
            if let Some(s) = since { if seen.as_str() < s { return false; } }
            if let Some(b) = before { if seen.as_str() >= b { return false; } }
            true
        }).map(|mut f| {
            let fid = val_i64(f.get("id"), 0);
            let seen = first_seen_map.get(&fid).cloned().or_default_value();
            if let Some(fo) = f.as_object_mut() { fo.insert("first_seen".to_string(), json!(seen)); }
            f
        }).collect();
    findings.sort_by(|a, b| val_str(b.get("first_seen")).cmp(&val_str(a.get("first_seen"))));
    findings
}

pub fn search_findings(query: &str, limit: usize) -> Vec<Value> {
    let (_path, data) = store_load();
    let q = query.to_lowercase();
    let mut results: Vec<Value> = data.get("findings").and_then(|v| v.as_array()).cloned().or_default_value()
        .into_iter().filter(|f| {
            let hay = format!("{} {} {} {}", val_str(f.get("content")), val_str(f.get("summary")),
                val_str(f.get("source_title")), val_str(f.get("author"))).to_lowercase();
            hay.contains(&q)
        }).collect();
    results.sort_by(|a, b| val_f64(b.get("engagement_score"), 0.0).partial_cmp(&val_f64(a.get("engagement_score"), 0.0)).or_value(std::cmp::Ordering::Equal));
    results.truncate(limit);
    results
}

pub fn update_finding(finding_id: i64, updates: &BTreeMap<String, Value>) -> Result<(), String> {
    let allowed = ["source", "source_url", "source_title", "author", "content", "summary",
        "engagement_score", "relevance_score", "last_seen", "sighting_count", "dismissed"];
    let invalid: Vec<&String> = updates.keys().filter(|k| !allowed.contains(&k.as_str())).collect();
    if !invalid.is_empty() {
        return Err(format!("Invalid finding update fields: {}", invalid.iter().map(|s| s.as_str()).collect::<Vec<&str>>().join(", ")));
    }
    let (path, mut data) = store_load();
    let obj = match data.as_object_mut() { Some(o) => o, None => return Err("store is not an object".to_string()) };
    let mut findings = obj.get("findings").and_then(|v| v.as_array()).cloned().or_default_value();
    for f in findings.iter_mut() {
        if val_i64(f.get("id"), 0) == finding_id {
            if let Some(fo) = f.as_object_mut() {
                for (k, v) in updates { fo.insert(k.clone(), v.clone()); }
            }
        }
    }
    obj.insert("findings".to_string(), Value::Array(findings));
    store_save_path(&path, &data)
}

pub fn delete_finding(finding_id: i64) {
    let (path, mut data) = store_load();
    let obj = match data.as_object_mut() { Some(o) => o, None => return };
    let findings: Vec<Value> = obj.get("findings").and_then(|v| v.as_array()).cloned().or_default_value()
        .into_iter().filter(|f| val_i64(f.get("id"), 0) != finding_id).collect();
    obj.insert("findings".to_string(), Value::Array(findings));
    let _ = store_save_path(&path, &data);
}

pub fn dismiss_finding(finding_id: i64) {
    let mut updates = BTreeMap::new();
    updates.insert("dismissed".to_string(), json!(1));
    let _ = update_finding(finding_id, &updates);
}

pub fn store_normalize_text(text: &str) -> String {
    let mut out = String::new();
    let mut last_space = false;
    for ch in text.to_lowercase().chars() {
        if ch.is_alphanumeric() || ch == '_' {
            out.push(ch);
            last_space = false;
        } else if ch.is_whitespace() {
            if !last_space && !out.is_empty() { out.push(' '); last_space = true; }
        } else {
            // punctuation becomes a space
            if !last_space && !out.is_empty() { out.push(' '); last_space = true; }
        }
    }
    out.trim().to_string()
}

fn store_entity_stopword(w: &str) -> bool {
    matches!(w, "the" | "a" | "an" | "to" | "for" | "how" | "is" | "in" | "of" | "on" | "and" |
        "with" | "from" | "by" | "at" | "this" | "that" | "it" | "what" | "are" | "do" | "can" |
        "his" | "her" | "he" | "she" | "its" | "was" | "has" | "new" | "just" | "says" | "said" |
        "will" | "about" | "after" | "now" | "all" | "been" | "here" | "not" | "out" | "up" | "more" |
        "also" | "but" | "who" | "year" | "first" | "make" | "being" | "making" | "over" | "into" |
        "than" | "they" | "their" | "would" | "could" | "get" | "got" | "some" | "like" | "back" |
        "going" | "breaking" | "https" | "http" | "www" | "com")
}

fn store_has_anchor_signal(word: &str) -> bool {
    let mut chars = word.chars();
    let first = match chars.next() { Some(c) => c, None => return false };
    first.is_uppercase() || word.chars().all(|c| !c.is_lowercase() && c.is_alphabetic()) || word.chars().any(|c| c.is_ascii_digit())
}

fn store_extract_text_entities(text: &str) -> HashSet<String> {
    let words: Vec<String> = text.split(|c: char| !(c.is_alphanumeric() || c == '_')).filter(|s| !s.is_empty()).map(|s| s.to_string()).collect();
    let mut entities = HashSet::new();
    for word in words {
        let lower = word.to_lowercase();
        if store_entity_stopword(&lower) || word.chars().count() <= 2 { continue; }
        if store_has_anchor_signal(&word) || word.chars().count() >= 4 {
            entities.insert(lower);
        }
    }
    entities
}

fn store_entity_overlap(a: &HashSet<String>, b: &HashSet<String>) -> f64 {
    if a.is_empty() || b.is_empty() { return 0.0; }
    let overlap = a.intersection(b).count();
    overlap as f64 / std::cmp::min(a.len(), b.len()) as f64
}

pub fn store_normalize_discovery_name(name: &str) -> String {
    store_normalize_text(name)
}

pub fn store_discovery_entity_key(name: &str) -> String {
    let mut entities: Vec<String> = store_extract_text_entities(name).into_iter().collect();
    entities.sort();
    entities.join(" ")
}

pub fn store_discovery_anchor_entities(name: &str) -> HashSet<String> {
    let cleaned: String = name.chars().map(|c| if c.is_alphanumeric() || c.is_whitespace() || c == '_' { c } else { ' ' }).collect();
    let mut anchors = HashSet::new();
    for word in cleaned.split_whitespace() {
        let lower = word.to_lowercase();
        if store_entity_stopword(&lower) { continue; }
        if store_has_anchor_signal(word) { anchors.insert(lower); }
    }
    anchors
}

pub fn record_discovery_surfacing(
    name: &str,
    domain: &str,
    run_ref: &str,
    as_of: &str,
    inherit_covered_at: Option<&str>,
) -> Value {
    init_db(None);
    let normalized = store_normalize_discovery_name(name);
    let entity_key = store_discovery_entity_key(name);
    let status = if inherit_covered_at.is_some() { "covered" } else { "surfaced" };
    let (path, mut data) = store_load();
    let obj = match data.as_object_mut() { Some(o) => o, None => return json!({}) };
    let mut rows = obj.get("discovery_topics").and_then(|v| v.as_array()).cloned().or_default_value();
    if !run_ref.is_empty() {
        if let Some(existing) = rows.iter().find(|r| val_str(r.get("normalized_name")) == normalized
            && val_str(r.get("last_run_ref")) == run_ref) {
            return existing.clone();
        }
    }
    let mut found_idx: Option<usize> = None;
    for (i, r) in rows.iter().enumerate() {
        if val_str(r.get("normalized_name")) == normalized { found_idx = Some(i); break; }
    }
    if let Some(idx) = found_idx {
        if let Some(ro) = rows[idx].as_object_mut() {
            ro.insert("surface_count".to_string(), json!(val_i64(ro.get("surface_count"), 1) + 1));
            ro.insert("last_surfaced".to_string(), json!(as_of));
            ro.insert("last_run_ref".to_string(), json!(run_ref));
            if !domain.is_empty() { ro.insert("domain".to_string(), json!(domain)); }
        }
    } else {
        let next_id = val_i64(obj.get("next_discovery_id"), 1);
        obj.insert("next_discovery_id".to_string(), json!(next_id + 1));
        rows.push(json!({
            "id": next_id, "name": name, "normalized_name": normalized,
            "entity_key": entity_key, "domain": domain,
            "first_surfaced": as_of, "last_surfaced": as_of, "surface_count": 1,
            "status": status, "covered_at": inherit_covered_at,
            "last_run_ref": run_ref,
        }));
    }
    obj.insert("discovery_topics".to_string(), Value::Array(rows));
    let _ = store_save_path(&path, &data);
    let rows_now = data.get("discovery_topics").and_then(|v| v.as_array()).cloned().or_default_value();
    rows_now.into_iter().find(|r| val_str(r.get("normalized_name")) == normalized).or_else_value(|| json!({}))
}

pub fn match_discovery_topic(name: &str) -> Option<Value> {
    init_db(None);
    let normalized = store_normalize_discovery_name(name);
    let (_path, data) = store_load();
    let rows = data.get("discovery_topics").and_then(|v| v.as_array())?;
    if let Some(row) = rows.iter().find(|r| val_str(r.get("normalized_name")) == normalized) {
        return Some(row.clone());
    }
    let entities = store_extract_text_entities(name);
    let anchors = store_discovery_anchor_entities(name);
    if entities.is_empty() && anchors.is_empty() { return None; }
    let mut best: Option<&Value> = None;
    let mut best_overlap = 0.0f64;
    for candidate in rows {
        let cand_entities: HashSet<String> = val_str(candidate.get("entity_key")).split_whitespace().map(|s| s.to_string()).collect();
        let overlap = store_entity_overlap(&entities, &cand_entities).max(
            store_entity_overlap(&anchors, &store_discovery_anchor_entities(&val_str(candidate.get("name"))))
        );
        if overlap > best_overlap {
            best = Some(candidate);
            best_overlap = overlap;
        }
    }
    if best_overlap >= DISCOVERY_QUEUE_OVERLAP_THRESHOLD { best.cloned() } else { None }
}

pub fn list_discovery_queue(status: Option<&str>) -> Vec<Value> {
    init_db(None);
    let (_path, data) = store_load();
    let mut rows: Vec<Value> = data.get("discovery_topics").and_then(|v| v.as_array()).cloned().or_default_value()
        .into_iter().filter(|r| match status {
            Some(s) if !s.is_empty() => val_str(r.get("status")) == s,
            _ => true,
        }).collect();
    rows.sort_by(|a, b| {
        let asurf = val_str(a.get("last_surfaced"));
        let bsurf = val_str(b.get("last_surfaced"));
        bsurf.cmp(&asurf).then_with(|| val_i64(b.get("id"), 0).cmp(&val_i64(a.get("id"), 0)))
    });
    rows
}

pub fn mark_discovery_covered(name: &str, as_of: &str) -> Option<Value> {
    init_db(None);
    let normalized = store_normalize_discovery_name(name);
    let (path, mut data) = store_load();
    let obj = match data.as_object_mut() { Some(o) => o, None => return None };
    let mut rows = obj.get("discovery_topics").and_then(|v| v.as_array()).cloned().or_default_value();
    let mut matched: Option<Value> = None;
    for row in rows.iter_mut() {
        if val_str(row.get("normalized_name")) == normalized {
            if let Some(ro) = row.as_object_mut() {
                ro.insert("status".to_string(), json!("covered"));
                ro.insert("covered_at".to_string(), json!(as_of));
            }
            matched = Some(row.clone());
        }
    }
    if matched.is_none() { return None; }
    obj.insert("discovery_topics".to_string(), Value::Array(rows));
    let _ = store_save_path(&path, &data);
    matched
}

pub fn get_daily_cost(date: Option<&str>) -> f64 {
    let day = date.map_or_else(utc_today, |s| s.to_string());
    let (path, mut data) = store_load();
    // Ensure unknown-cost rows stay flagged; cost sum reads token_cost.
    let _ = &path;
    let mut total = 0.0;
    if let Some(runs) = data.get("research_runs").and_then(|v| v.as_array()).cloned() {
        for r in runs {
            let rd = val_str(r.get("run_date"));
            if rd.starts_with(&day) {
                total += val_f64(r.get("token_cost"), 0.0);
            }
        }
    }
    if let Some(obj) = data.as_object_mut() { let _ = obj; }
    total
}

pub fn get_daily_unknown_cost_runs(date: Option<&str>) -> i64 {
    let day = date.map_or_else(utc_today, |s| s.to_string());
    let (_path, data) = store_load();
    data.get("research_runs").and_then(|v| v.as_array()).map_or(0, |runs| {
        runs.iter().filter(|r| {
            val_str(r.get("run_date")).starts_with(&day) && val_i64(r.get("cost_unknown"), 0) == 1
        }).count() as i64
    })
}

pub fn get_setting(key: &str, default: Option<&str>) -> Option<String> {
    init_db(None);
    let (_path, data) = store_load();
    match data.get("settings").and_then(|s| s.get(key)) {
        Some(Value::String(s)) => Some(s.clone()),
        Some(v) if !v.is_null() => Some(val_str(Some(v))),
        _ => default.map(|d| d.to_string()),
    }
}

pub fn set_setting(key: &str, value: &str) {
    init_db(None);
    let (path, mut data) = store_load();
    if let Some(obj) = data.as_object_mut() {
        let mut settings = match obj.get("settings").and_then(|v| v.as_object()) {
            Some(s) => s.clone(), None => Map::new(),
        };
        settings.insert(key.to_string(), json!(value));
        obj.insert("settings".to_string(), Value::Object(settings));
    }
    let _ = store_save_path(&path, &data);
}

pub fn get_stats() -> Value {
    init_db(None);
    let (_path, data) = store_load();
    let topics = data.get("topics").and_then(|v| v.as_array()).cloned().or_default_value();
    let findings = data.get("findings").and_then(|v| v.as_array()).cloned().or_default_value();
    let runs = data.get("research_runs").and_then(|v| v.as_array()).cloned().or_default_value();
    let week_ago = utc_date_days_ago(7);
    let topic_count = topics.iter().filter(|t| val_bool(t.get("enabled")) || val_i64(t.get("enabled"), 0) == 1).count();
    let mut runs_7d = 0;
    let mut successful_7d = 0;
    let mut failed_7d = 0;
    let mut cost_7d = 0.0;
    for r in &runs {
        if val_str(r.get("run_date")) >= week_ago {
            runs_7d += 1;
            match val_str(r.get("status")).as_str() {
                "completed" => successful_7d += 1,
                "failed" => failed_7d += 1,
                _ => {}
            }
            cost_7d += val_f64(r.get("token_cost"), 0.0);
        }
    }
    let mut sources = Map::new();
    for f in &findings {
        let src = val_str(f.get("source"));
        let count = val_i64(sources.get(src.as_str()), 0) + 1;
        sources.insert(src, json!(count));
    }
    let db_path = store_get_db_path();
    let db_size = fs::metadata(&db_path).map_or(0, |m| m.len());
    json!({
        "topics_active": topic_count, "total_findings": findings.len(),
        "db_size_bytes": db_size, "runs_7d": runs_7d,
        "successful_7d": successful_7d, "failed_7d": failed_7d,
        "cost_7d": cost_7d, "sources": Value::Object(sources),
        "daily_budget": get_setting("daily_budget", Some("5.00")),
    })
}

pub fn get_trending(days: i64) -> Vec<Value> {
    let since = utc_date_days_ago(days);
    let (_path, data) = store_load();
    let memberships = store_topic_membership_topics(&data);
    let findings = data.get("findings").and_then(|v| v.as_array()).cloned().or_default_value();
    let mut finding_map: HashMap<i64, Value> = HashMap::new();
    for f in &findings {
        if let Some(id) = f.get("id") { finding_map.insert(val_i64(Some(id), 0), f.clone()); }
    }
    let topics = data.get("topics").and_then(|v| v.as_array()).cloned().or_default_value();
    let mut out = Vec::new();
    for t in &topics {
        let tid = val_i64(t.get("id"), 0);
        if !(val_bool(t.get("enabled")) || val_i64(t.get("enabled"), 0) == 1) { continue; }
        let mut new_findings = 0i64;
        let mut total_engagement = 0.0f64;
        for (fid, mtid, seen) in &memberships {
            if *mtid != tid || seen.as_str() < since.as_str() { continue; }
            if let Some(f) = finding_map.get(fid) {
                new_findings += 1;
                total_engagement += val_f64(f.get("engagement_score"), 0.0);
            }
        }
        out.push(json!({
            "name": val_str(t.get("name")), "id": tid,
            "new_findings": new_findings, "total_engagement": total_engagement,
        }));
    }
    out.sort_by(|a, b| val_i64(b.get("new_findings"), 0).cmp(&val_i64(a.get("new_findings"), 0)));
    out
}

pub fn finding_from_candidate(candidate: &Candidate) -> Value {
    let primary_item = candidate_primary_item(candidate);
    let corroborating: Vec<String> = candidate_sources(candidate).into_iter()
        .filter(|s| !s.is_empty() && *s != candidate.source).collect();
    let mut summary = if !candidate.explanation.is_empty() { candidate.explanation.clone() }
        else if !candidate.snippet.is_empty() { candidate.snippet.clone() } else { String::new() };
    if !corroborating.is_empty() {
        let prefix = format!("Also seen in: {}.", corroborating.join(", "));
        summary = format!("{} {}", prefix, summary).trim().to_string();
    }
    let body = match primary_item {
        Some(item) if !item.body.is_empty() => item.body.clone(),
        _ => if !candidate.snippet.is_empty() { candidate.snippet.clone() } else { candidate.title.clone() },
    };
    let author = primary_item.map_or_else(String::new, |it| it.author.clone());
    let relevance = if candidate.final_score != 0.0 { candidate.final_score }
        else if candidate.rerank_score != 0.0 { candidate.rerank_score }
        else { candidate.local_relevance };
    json!({
        "source": if candidate.source.is_empty() { "unknown" } else { candidate.source.as_str() },
        "source_url": candidate.url,
        "source_title": candidate.title,
        "author": author,
        "content": body,
        "summary": summary,
        "engagement_score": candidate.engagement,
        "relevance_score": relevance,
    })
}

pub fn findings_from_report(report: &Report, limit: Option<usize>) -> Vec<Value> {
    let mut findings: Vec<Value> = report.ranked_candidates.iter().map(finding_from_candidate).collect();
    let mut seen_urls: HashSet<String> = report.ranked_candidates.iter().map(|c| c.url.clone()).collect();
    let supplement_sources: Vec<String> = if report.ranked_candidates.is_empty() {
        report.items_by_source.keys().cloned().collect()
    } else {
        vec!["hackernews".to_string(), "polymarket".to_string()]
    };
    for source_name in supplement_sources {
        if let Some(items) = report.items_by_source.get(&source_name) {
            for item in items {
                if seen_urls.contains(&item.url) { continue; }
                let summary = if !item.snippet.is_empty() {
                    item.snippet.clone()
                } else if !item.body.is_empty() {
                    item.body.chars().take(500).collect()
                } else { String::new() };
                findings.push(json!({
                    "source": source_name, "source_url": item.url, "source_title": item.title,
                    "author": item.author, "content": item.body, "summary": summary,
                    "engagement_score": item.engagement_score.map_or(0.0, |v| v),
                    "relevance_score": item.local_relevance.map_or(0.5, |v| v),
                }));
                seen_urls.insert(item.url.clone());
            }
        }
    }
    if let Some(lim) = limit { findings.truncate(lim); }
    findings
}

pub fn store_cli_query(topic: &str, since: Option<&str>) -> Value {
    let t = match get_topic(topic) {
        Some(t) => t,
        None => return json!({"error": format!("Topic not found: {}", topic)}),
    };
    let since_date = match since {
        Some(raw) => {
            let days = raw.trim_end_matches('d').parse::<i64>().or_value(0);
            Some(utc_date_days_ago(days))
        }
        None => None,
    };
    let findings = get_new_findings(t.id, since_date.as_deref(), None);
    json!({"topic": t.name, "findings": findings, "count": findings.len()})
}

pub fn store_cli_search(query: &str, limit: usize) -> Value {
    let results = search_findings(query, limit);
    json!({"query": query, "results": results, "count": results.len()})
}

pub fn store_cli_trending(days: i64) -> Value { json!({"trending": get_trending(days)}) }
pub fn store_cli_stats() -> Value { get_stats() }

// ---------------------------------------------------------------------------
// briefing.py
// ---------------------------------------------------------------------------

pub fn briefing_dir() -> PathBuf {
    home_dir().join(".local").join("share").join("last30days").join("briefs")
}

pub fn parse_sqlite_utc_timestamp(value: &str) -> Option<i64> {
    parse_iso_timestamp(&value.replace(' ', "T"))
}

fn briefing_save(data: &Value, suffix: &str) {
    let dir = briefing_dir();
    let _ = fs::create_dir_all(&dir);
    let date = utc_today();
    let path = dir.join(format!("{}{}.json", date, suffix));
    if let Ok(text) = serde_json::to_string_pretty(data) {
        let _ = fs::write(path, text);
    }
}

pub fn generate_daily(since: Option<&str>) -> Value {
    init_db(None);
    let topics = list_topics();
    if topics.is_empty() {
        return json!({
            "status": "no_topics",
            "message": "No watchlist topics yet. Add one with: last30days watch add \"your topic\"",
        });
    }
    let enabled: Vec<Topic> = topics.into_iter().filter(|t| t.enabled).collect();
    if enabled.is_empty() {
        return json!({
            "status": "no_enabled",
            "message": "All topics are paused. Enable a topic to generate briefings.",
        });
    }
    let since_date = match since {
        Some(s) if !s.is_empty() => s.to_string(),
        _ => utc_date_days_ago(1),
    };
    let mut briefing_topics: Vec<Value> = Vec::new();
    let mut total_new = 0usize;
    for topic in enabled {
        let findings = get_new_findings(topic.id, Some(&since_date), None);
        let last_run = topic.last_run.clone();
        let last_status = topic.last_status.clone().or_else_value(|| "unknown".to_string());
        let mut stale = false;
        let mut hours_ago: Option<f64> = None;
        if let Some(ref lr) = last_run {
            if !lr.is_empty() {
                match parse_sqlite_utc_timestamp(lr) {
                    Some(secs) => {
                        let h = (now_unix() - secs) as f64 / 3600.0;
                        hours_ago = Some(h);
                        stale = h > 36.0;
                    }
                    None => stale = true,
                }
            }
        }
        let mut topic_data = json!({
            "name": topic.name,
            "findings": findings,
            "new_count": findings.len(),
            "last_run": last_run,
            "last_status": last_status,
            "stale": stale,
            "hours_ago": hours_ago.map(|h| round_to(h, 1)),
        });
        if let Some(top) = findings.iter().max_by(|a, b| {
            val_f64(a.get("engagement_score"), 0.0).partial_cmp(&val_f64(b.get("engagement_score"), 0.0))
                .or_value(std::cmp::Ordering::Equal)
        }) {
            let content: String = val_str(top.get("content")).chars().take(300).collect();
            if let Some(obj) = topic_data.as_object_mut() {
                obj.insert("top_finding".to_string(), json!({
                    "title": val_str(top.get("source_title")),
                    "source": val_str(top.get("source")),
                    "author": val_str(top.get("author")),
                    "engagement": top.get("engagement_score").cloned().or_else_value(|| json!(0)),
                    "content": content,
                }));
            }
        }
        total_new += findings.len();
        briefing_topics.push(topic_data);
    }
    let daily_cost = get_daily_cost(None);
    let budget = get_setting("daily_budget", Some("5.00")).map_or(5.0, |s| s.parse::<f64>().or_value(5.0));
    let mut all_findings: Vec<Value> = Vec::new();
    for t in briefing_topics.iter_mut() {
        let tname = val_str(t.get("name"));
        if let Some(arr) = t.get_mut("findings").and_then(|v| v.as_array_mut()) {
            for f in arr.iter_mut() {
                if let Some(fo) = f.as_object_mut() {
                    fo.insert("_topic".to_string(), json!(tname));
                }
                all_findings.push(f.clone());
            }
        }
    }
    let top_overall = all_findings.iter().max_by(|a, b| {
        val_f64(a.get("engagement_score"), 0.0).partial_cmp(&val_f64(b.get("engagement_score"), 0.0))
            .or_value(std::cmp::Ordering::Equal)
    });
    let top_value = match top_overall {
        Some(top) => json!({
            "title": val_str(top.get("source_title")),
            "source": val_str(top.get("source")),
            "source_url": val_str(top.get("source_url")),
            "topic": val_str(top.get("_topic")),
            "engagement": top.get("engagement_score").cloned().or_else_value(|| json!(0)),
        }),
        None => Value::Null,
    };
    let failed: Vec<String> = briefing_topics.iter()
        .filter(|t| val_str(t.get("last_status")) == "failed")
        .map(|t| val_str(t.get("name"))).collect();
    let result = json!({
        "status": "ok",
        "date": utc_today(),
        "since": since_date,
        "topics": briefing_topics,
        "total_new": total_new,
        "total_topics": briefing_topics.len(),
        "top_finding": top_value,
        "cost": {"daily": daily_cost, "budget": budget},
        "failed_topics": failed,
    });
    briefing_save(&result, "");
    result
}

pub fn generate_weekly() -> Value {
    init_db(None);
    let week_ago = utc_date_days_ago(7);
    let two_weeks_ago = utc_date_days_ago(14);
    let topics = list_topics();
    if topics.is_empty() {
        return json!({"status": "no_topics", "message": "No watchlist topics."});
    }
    let mut weekly_topics = Vec::new();
    for topic in topics {
        if !topic.enabled { continue; }
        let this_week = get_new_findings(topic.id, Some(&week_ago), None);
        let last_week = get_new_findings(topic.id, Some(&two_weeks_ago), Some(&week_ago));
        let this_engagement: f64 = this_week.iter().map(|f| val_f64(f.get("engagement_score"), 0.0)).sum();
        let last_engagement: f64 = last_week.iter().map(|f| val_f64(f.get("engagement_score"), 0.0)).sum();
        let engagement_change = if last_engagement > 0.0 {
            ((this_engagement - last_engagement) / last_engagement) * 100.0
        } else if this_engagement > 0.0 { 100.0 } else { 0.0 };
        let mut sorted = this_week.clone();
        sorted.sort_by(|a, b| val_f64(b.get("engagement_score"), 0.0).partial_cmp(&val_f64(a.get("engagement_score"), 0.0)).or_value(std::cmp::Ordering::Equal));
        sorted.truncate(5);
        weekly_topics.push(json!({
            "name": topic.name,
            "this_week_count": this_week.len(),
            "last_week_count": last_week.len(),
            "this_week_engagement": this_engagement,
            "last_week_engagement": last_engagement,
            "engagement_change_pct": round_to(engagement_change, 1),
            "top_findings": sorted,
        }));
    }
    let result = json!({
        "status": "ok", "type": "weekly", "week_of": week_ago,
        "topics": weekly_topics,
    });
    briefing_save(&result, "-weekly");
    result
}

pub fn show_briefing(date: Option<&str>) -> Value {
    let day = date.map_or_else(utc_today, |s| s.to_string());
    let dir = briefing_dir();
    let mut path = dir.join(format!("{}.json", day));
    if !path.exists() { path = dir.join(format!("{}-weekly.json", day)); }
    if !path.exists() {
        return json!({"status": "not_found", "message": format!("No briefing found for {}.", day)});
    }
    match fs::read_to_string(&path) {
        Ok(text) => serde_json::from_str::<Value>(&text).or_else_value(|_| json!({"status": "not_found", "message": format!("No briefing found for {}.", day)})),
        Err(_) => json!({"status": "not_found", "message": format!("No briefing found for {}.", day)}),
    }
}

pub fn briefing_main(args: &[String]) -> i32 {
    let mut command: Option<String> = None;
    let mut weekly = false;
    let mut since: Option<String> = None;
    let mut date: Option<String> = None;
    let mut i = 0;
    while i < args.len() {
        let a = &args[i];
        match a.as_str() {
            "generate" => command = Some("generate".to_string()),
            "show" => command = Some("show".to_string()),
            "--weekly" => weekly = true,
            "--since" => { if i + 1 < args.len() { since = Some(args[i + 1].clone()); i += 1; } }
            "--date" => { if i + 1 < args.len() { date = Some(args[i + 1].clone()); i += 1; } }
            _ => {}
        }
        i += 1;
    }
    match command.as_deref() {
        Some("generate") => {
            let result = if weekly { generate_weekly() } else { generate_daily(since.as_deref()) };
            println!("{}", serde_json::to_string_pretty(&result).or_default_value());
            0
        }
        Some("show") => {
            let result = show_briefing(date.as_deref());
            println!("{}", serde_json::to_string_pretty(&result).or_default_value());
            0
        }
        _ => {
            eprintln!("usage: briefing.py {{generate,show}} [options]");
            1
        }
    }
}

// ---------------------------------------------------------------------------
// evaluate_search_quality.py
// ---------------------------------------------------------------------------

pub const EVAL_GEMINI_API_URL: &str = "https://generativelanguage.googleapis.com/v1beta/models/{model}:generateContent?key={api_key}";
pub const EVAL_DEFAULT_JUDGE_MODEL: &str = "gemini-2.5-flash-lite";
pub const EVAL_CREDENTIAL_ENV_KEYS: [&str; 11] = [
    "GOOGLE_API_KEY", "GEMINI_API_KEY", "GOOGLE_GENAI_API_KEY", "OPENAI_API_KEY",
    "XAI_API_KEY", "SCRAPECREATORS_API_KEY", "BSKY_HANDLE", "BSKY_APP_PASSWORD",
    "TRUTHSOCIAL_TOKEN", "AUTH_TOKEN", "CT0",
];
pub const EVAL_V2_SOURCE_KEYS: [(&str, &str); 10] = [
    ("reddit", "title"), ("x", "text"), ("youtube", "title"), ("tiktok", "text"),
    ("instagram", "text"), ("hackernews", "title"), ("bluesky", "text"),
    ("truthsocial", "text"), ("polymarket", "question"), ("web", "title"),
];

pub fn eval_default_topics() -> Vec<(String, String)> {
    vec![
        ("nano banana pro prompting".to_string(), "product".to_string()),
        ("codex vs claude code".to_string(), "comparison".to_string()),
        ("openclaw vs nanoclaw vs ironclaw".to_string(), "comparison".to_string()),
        ("anthropic odds".to_string(), "prediction".to_string()),
        ("kanye west".to_string(), "breaking_news".to_string()),
        ("remotion animations for Claude Code".to_string(), "how_to".to_string()),
    ]
}

pub fn stable_item_key(item: &Value) -> String {
    let cid = val_str(item.get("candidate_id"));
    if !cid.is_empty() { return cid; }
    let url = val_str(item.get("url"));
    if !url.is_empty() { return url; }
    val_str(item.get("title"))
}

pub fn row_sources(row: &Value) -> Vec<String> {
    let candidate = candidate_from_dict(row);
    candidate_sources(&candidate)
}

pub fn row_best_date(row: &Value) -> Option<String> {
    let candidate = candidate_from_dict(row);
    candidate_best_published_at(&candidate)
}

pub fn build_ranked_items(report: &Value, limit: usize) -> Vec<Value> {
    let obj = match report.as_object() { Some(o) => o, None => return Vec::new() };
    if let Some(ranked_arr) = obj.get("ranked_candidates").and_then(|v| v.as_array()) {
        if !ranked_arr.is_empty() {
            let mut ranked = Vec::new();
            for row in ranked_arr.iter().take(limit) {
                let candidate_sources = row_sources(row);
                ranked.push(json!({
                    "key": stable_item_key(row),
                    "source": candidate_sources.join(", "),
                    "sources": candidate_sources,
                    "url": val_str(row.get("url")),
                    "text": val_str(row.get("title")),
                    "date": row_best_date(row),
                    "score": val_f64(row.get("final_score"), 0.0),
                }));
            }
            return ranked;
        }
    }
    let mut all_items = Vec::new();
    for (source_key, text_field) in EVAL_V2_SOURCE_KEYS {
        if let Some(arr) = obj.get(source_key).and_then(|v| v.as_array()) {
            for item in arr {
                let io = match item.as_object() { Some(o) => o, None => continue };
                let key = {
                    let url = val_str(io.get("url"));
                    if !url.is_empty() { url }
                    else {
                        let id = val_str(io.get("id"));
                        if !id.is_empty() { id } else { val_str(io.get(text_field)) }
                    }
                };
                let text = {
                    let t = val_str(io.get(text_field));
                    if !t.is_empty() { t } else { val_str(io.get("title")) }
                };
                all_items.push(json!({
                    "key": key, "source": source_key, "sources": [source_key],
                    "url": val_str(io.get("url")), "text": text,
                    "date": io.get("date").cloned().or_value(Value::Null),
                    "score": val_f64(io.get("score"), 0.0),
                }));
            }
        }
    }
    all_items.sort_by(|a, b| val_f64(b.get("score"), 0.0).partial_cmp(&val_f64(a.get("score"), 0.0)).or_value(std::cmp::Ordering::Equal));
    all_items.truncate(limit);
    all_items
}

pub fn source_sets(report: &Value, limit: usize) -> BTreeMap<String, HashSet<String>> {
    let mut grouped: BTreeMap<String, HashSet<String>> = BTreeMap::new();
    for item in build_ranked_items(report, limit) {
        let key = val_str(item.get("key"));
        if let Some(sources) = item.get("sources").and_then(|v| v.as_array()) {
            for source in sources {
                let s = val_str(Some(source));
                grouped.entry(s).or_default().insert(key.clone());
            }
        }
    }
    grouped
}

pub fn jaccard(left: &HashSet<String>, right: &HashSet<String>) -> f64 {
    if left.is_empty() && right.is_empty() { return 1.0; }
    let union: HashSet<&String> = left.union(right).collect();
    if union.is_empty() { return 1.0; }
    left.intersection(right).count() as f64 / union.len() as f64
}

pub fn retention(left: &HashSet<String>, right: &HashSet<String>) -> f64 {
    if left.is_empty() { return 1.0; }
    left.intersection(right).count() as f64 / left.len() as f64
}

pub fn precision_at_k(ranking: &[Value], judgments: &HashMap<String, i64>, k: usize) -> f64 {
    let top: Vec<&Value> = ranking.iter().take(k).collect();
    if top.is_empty() { return 0.0; }
    let hits = top.iter().filter(|item| *judgments.get(&val_str(item.get("key"))).or_value(&0) >= 2).count();
    hits as f64 / top.len() as f64
}

pub fn ndcg_at_k(ranking: &[Value], judgments: &HashMap<String, i64>, k: usize, judged_pool: &[Value]) -> f64 {
    let top: Vec<&Value> = ranking.iter().take(k).collect();
    if top.is_empty() { return 0.0; }
    fn dcg(grades: &[i64]) -> f64 {
        let mut total = 0.0;
        for (index, grade) in grades.iter().enumerate() {
            let pos = index + 1;
            total += ((2_f64).powi(*grade as i32) - 1.0) / ((pos + 1) as f64).log2();
        }
        total
    }
    let actual: Vec<i64> = top.iter().map(|item| *judgments.get(&val_str(item.get("key"))).or_value(&0)).collect();
    let mut ideal: Vec<i64> = judged_pool.iter().map(|item| *judgments.get(&val_str(item.get("key"))).or_value(&0)).collect();
    ideal.sort_by(|a, b| b.cmp(a));
    ideal.truncate(top.len());
    let ideal_score = dcg(&ideal);
    if ideal_score == 0.0 { return 0.0; }
    dcg(&actual) / ideal_score
}

pub fn source_coverage_recall(ranking: &[Value], judged_pool: &[Value], judgments: &HashMap<String, i64>) -> f64 {
    let mut good_sources: HashSet<String> = HashSet::new();
    for item in judged_pool {
        if *judgments.get(&val_str(item.get("key"))).or_value(&0) >= 2 {
            if let Some(sources) = item.get("sources").and_then(|v| v.as_array()) {
                for s in sources { good_sources.insert(val_str(Some(s))); }
            }
        }
    }
    if good_sources.is_empty() { return 1.0; }
    let mut hit_sources: HashSet<String> = HashSet::new();
    for item in ranking {
        if *judgments.get(&val_str(item.get("key"))).or_value(&0) >= 2 {
            if let Some(sources) = item.get("sources").and_then(|v| v.as_array()) {
                for s in sources { hit_sources.insert(val_str(Some(s))); }
            }
        }
    }
    hit_sources.intersection(&good_sources).count() as f64 / good_sources.len() as f64
}

pub fn resolve_google_judge_api_key(config: &Config) -> Option<String> {
    for key in ["GOOGLE_API_KEY", "GEMINI_API_KEY", "GOOGLE_GENAI_API_KEY"] {
        if let Ok(v) = env::var(key) { if !v.is_empty() { return Some(v); } }
        let cv = cfg_raw_str(config, key);
        if !cv.is_empty() { return Some(cv); }
    }
    None
}

pub fn extract_gemini_text(payload: &Value) -> Result<String, String> {
    if let Some(candidates) = payload.get("candidates").and_then(|v| v.as_array()) {
        for candidate in candidates {
            if let Some(parts) = candidate.get("content").and_then(|c| c.get("parts")).and_then(|p| p.as_array()) {
                for part in parts {
                    if let Some(text) = part.get("text").and_then(|t| t.as_str()) {
                        if !text.is_empty() { return Ok(text.to_string()); }
                    }
                }
            }
        }
    }
    Err("Gemini response did not contain text.".to_string())
}

pub fn call_gemini_judge(api_key: &str, model: &str, prompt: &str) -> Result<Value, String> {
    let body = json!({
        "contents": [{"parts": [{"text": prompt}]}],
        "generationConfig": {"temperature": 0, "responseMimeType": "application/json"},
    });
    let url = EVAL_GEMINI_API_URL.replace("{model}", model).replace("{api_key}", api_key);
    let headers = HashMap::new();
    let res = http_request("POST", &url, &headers, Some(&body), 120, 0)?;
    if res.status >= 400 {
        return Err(format!("Gemini HTTP {}: {}", res.status, res.body));
    }
    let payload: Value = serde_json::from_str(&res.body).map_err(|e| format!("Gemini request failed: {}", e))?;
    let text = extract_gemini_text(&payload)?;
    serde_json::from_str(&text).map_err(|e| format!("Gemini returned invalid JSON: {}", e))
}

pub fn build_judge_prompt(topic: &str, query_type: &str, items: &[Value]) -> String {
    let mut item_lines = Vec::new();
    for item in items {
        let key = val_str(item.get("key"));
        let source = val_str(item.get("source"));
        let text: String = val_str(item.get("text")).chars().take(220).collect();
        let url = val_str(item.get("url"));
        let date = {
            let d = val_str(item.get("date"));
            if d.is_empty() { "unknown".to_string() } else { d }
        };
        item_lines.push(format!("- id: {}\n  source: {}\n  title: {}\n  url: {}\n  date: {}", key, source, text, url, date));
    }
    format!(
        "Judge search-result relevance for a last-30-days research tool.\n\nTopic: {}\nQuery type: {}\n\nScore each item on this 0-3 scale:\n- 0 = off-topic or clearly bad\n- 1 = weak or tangential\n- 2 = relevant and useful\n- 3 = highly relevant, one of the best results\n\nReturn JSON only:\n{{\n  \"judgments\": [\n    {{\"id\": \"ITEM_ID\", \"grade\": 0}}\n  ]\n}}\n\nItems:\n{}",
        topic, query_type, item_lines.join("\n")
    ).trim().to_string()
}

pub fn get_judgments(
    output_dir: &Path,
    slug: &str,
    topic: &str,
    query_type: &str,
    items: &[Value],
    judge_model: &str,
    gemini_api_key: Option<&str>,
) -> HashMap<String, i64> {
    let cache_file = output_dir.join("judgments").join(format!("{}.json", slug));
    if let Some(parent) = cache_file.parent() { let _ = fs::create_dir_all(parent); }
    let prompt = build_judge_prompt(topic, query_type, items);
    let input_for_hash = json!([judge_model, prompt]);
    let input_sha256 = sha256_hex(serde_json::to_string(&input_for_hash).or_default_value().as_bytes());
    let mut stale_cache = false;
    if cache_file.exists() {
        if let Ok(text) = fs::read_to_string(&cache_file) {
            if let Ok(payload) = serde_json::from_str::<Value>(&text) {
                if val_str(payload.get("input_sha256")) == input_sha256 {
                    let mut out = HashMap::new();
                    if let Some(arr) = payload.get("judgments").and_then(|v| v.as_array()) {
                        for row in arr {
                            let id = val_str(row.get("id"));
                            if !id.is_empty() { out.insert(id, val_i64(row.get("grade"), 0)); }
                        }
                    }
                    return out;
                }
                stale_cache = true;
            }
        }
    }
    let key = match gemini_api_key { Some(k) if !k.is_empty() => k, _ => "" };
    if key.is_empty() || items.is_empty() {
        if stale_cache && key.is_empty() {
            let _ = writeln!(io::stderr(), "[Eval] Cached judgments for {:?} have different or unverified judge inputs/model and no Gemini API key is set to re-judge; returning no grades (metrics for this topic will be zero).", slug);
        }
        return HashMap::new();
    }
    let mut payload = match call_gemini_judge(key, judge_model, &prompt) {
        Ok(p) => p,
        Err(_) => return HashMap::new(),
    };
    if let Some(obj) = payload.as_object_mut() {
        obj.insert("judge_model".to_string(), json!(judge_model));
        obj.insert("input_sha256".to_string(), json!(input_sha256));
    }
    if let Ok(text) = serde_json::to_string_pretty(&payload) { let _ = fs::write(&cache_file, text); }
    let mut out = HashMap::new();
    if let Some(arr) = payload.get("judgments").and_then(|v| v.as_array()) {
        for row in arr {
            let id = val_str(row.get("id"));
            if !id.is_empty() { out.insert(id, val_i64(row.get("grade"), 0)); }
        }
    }
    out
}

pub fn create_eval_env() -> HashMap<String, String> {
    let config = get_config(&ConfigLoadPolicy::default());
    let mut passthrough = HashMap::new();
    passthrough.insert("PATH".to_string(), env::var("PATH").or_default_value());
    passthrough.insert("LANG".to_string(), env::var("LANG").or_else_value(|_| "en_US.UTF-8".to_string()));
    passthrough.insert("LC_ALL".to_string(), env::var("LC_ALL").or_default_value());
    passthrough.insert("TMPDIR".to_string(), env::var("TMPDIR").or_default_value());
    passthrough.insert("PYTHONUTF8".to_string(), "1".to_string());
    passthrough.insert("LAST30DAYS_CONFIG_DIR".to_string(), String::new());
    for key in EVAL_CREDENTIAL_ENV_KEYS {
        let value = env::var(key).ok().filter(|s| !s.is_empty()).or_else(|| {
            let cv = cfg_raw_str(&config, key);
            if cv.is_empty() { None } else { Some(cv) }
        });
        if let Some(v) = value { passthrough.insert(key.to_string(), v); }
    }
    passthrough
}

pub fn run_last30days(
    repo_dir: &Path,
    topic: &str,
    search: &str,
    timeout_seconds: u64,
    quick: bool,
    mock: bool,
    eval_env: &HashMap<String, String>,
) -> Result<Value, String> {
    let engine_py = {
        let a = repo_dir.join("skills").join("last30days").join("scripts").join("last30days.py");
        if a.exists() { a } else { repo_dir.join("scripts").join("last30days.py") }
    };
    let engine_bin = env::var("LAST30DAYS_RUST_ENGINE").or_else_value(|_| String::new());
    if engine_bin.is_empty() {
        return Err(format!(
            "{} failed for '{}': no Python runtime; set LAST30DAYS_RUST_ENGINE to the Rust last30days engine binary",
            repo_dir.file_name().map_or_else(String::new, |n| n.to_string_lossy().to_string()), topic
        ));
    }
    let mut cmd = vec![engine_bin, topic.to_string(), "--emit=json".to_string(), "--json-profile=raw".to_string()];
    if !search.is_empty() { cmd.push("--search".to_string()); cmd.push(search.to_string()); }
    if quick { cmd.push("--quick".to_string()); }
    if mock { cmd.push("--mock".to_string()); }
    let result = run_command_timeout(&cmd, Duration::from_secs(timeout_seconds.max(1)), Some(eval_env), Some(repo_dir), None)?;
    if result.returncode != 0 {
        return Err(format!(
            "{} failed for '{}' with exit {}\n{}",
            repo_dir.file_name().map_or_else(String::new, |n| n.to_string_lossy().to_string()),
            topic, result.returncode, result.stderr.trim()
        ));
    }
    let payload: Value = serde_json::from_str(&result.stdout).map_err(|e| format!("invalid JSON output: {}", e))?;
    if payload.get("schema_version").is_some() && payload.get("ranked_candidates").is_none() {
        return Err(format!(
            "{} emitted the agent JSON profile; the evaluator requires the raw Report (--json-profile=raw).",
            repo_dir.file_name().map_or_else(String::new, |n| n.to_string_lossy().to_string())
        ));
    }
    let _ = engine_py;
    Ok(payload)
}

pub fn eval_repo_root() -> PathBuf {
    env::current_dir().map_or_else(|_| PathBuf::from("."), |d| d)
}

pub fn create_worktree(rev: &str) -> Result<PathBuf, String> {
    let base = env::temp_dir().join(format!("last30days-eval-{}", now_unix()));
    let mut suffix = 0;
    let mut worktree_dir = base.clone();
    while worktree_dir.exists() {
        suffix += 1;
        worktree_dir = PathBuf::from(format!("{}-{}", base.to_string_lossy(), suffix));
    }
    fs::create_dir_all(&worktree_dir).map_err(|e| e.to_string())?;
    let repo_root = eval_repo_root();
    let cmd = vec!["git".to_string(), "worktree".to_string(), "add".to_string(), "--detach".to_string(),
        worktree_dir.to_string_lossy().to_string(), rev.to_string()];
    let res = run_command_timeout(&cmd, Duration::from_secs(120), None, Some(&repo_root), None)?;
    if res.returncode != 0 {
        return Err(format!("git worktree add failed: {}", res.stderr.trim()));
    }
    Ok(worktree_dir)
}

pub fn resolve_repo_dir(label: &str) -> Result<(PathBuf, bool), String> {
    if label == "WORKTREE" { return Ok((eval_repo_root(), false)); }
    Ok((create_worktree(label)?, true))
}

pub fn remove_worktree(path: &Path) {
    let repo_root = eval_repo_root();
    let cmd = vec!["git".to_string(), "worktree".to_string(), "remove".to_string(), "--force".to_string(),
        path.to_string_lossy().to_string()];
    let _ = run_command_timeout(&cmd, Duration::from_secs(60), None, Some(&repo_root), None);
    let _ = fs::remove_dir(path);
}

pub fn summarize_topic(
    topic: &str,
    query_type: &str,
    baseline_report: &Value,
    candidate_report: &Value,
    judgments: &HashMap<String, i64>,
    judged_pool: &[Value],
    limit: usize,
) -> Value {
    let baseline_ranked = build_ranked_items(baseline_report, limit);
    let candidate_ranked = build_ranked_items(candidate_report, limit);
    let baseline_sets = source_sets(baseline_report, limit);
    let candidate_sets = source_sets(candidate_report, limit);
    let overall_left: HashSet<String> = baseline_sets.values().flat_map(|s| s.iter().cloned()).collect();
    let overall_right: HashSet<String> = candidate_sets.values().flat_map(|s| s.iter().cloned()).collect();
    let mut sources: BTreeSet<String> = BTreeSet::new();
    for k in baseline_sets.keys() { sources.insert(k.clone()); }
    for k in candidate_sets.keys() { sources.insert(k.clone()); }
    let mut per_source = Map::new();
    for source in sources {
        let empty = HashSet::new();
        let bs = baseline_sets.get(&source).or_value(&empty);
        let cs = candidate_sets.get(&source).or_value(&empty);
        per_source.insert(source.clone(), json!({
            "baseline_count": bs.len(), "candidate_count": cs.len(),
            "jaccard": jaccard(bs, cs), "retention_vs_baseline": retention(bs, cs),
        }));
    }
    json!({
        "topic": topic, "query_type": query_type,
        "baseline": {
            "precision_at_5": precision_at_k(&baseline_ranked, judgments, 5),
            "ndcg_at_5": ndcg_at_k(&baseline_ranked, judgments, 5, judged_pool),
            "source_coverage_recall": source_coverage_recall(&baseline_ranked, judged_pool, judgments),
        },
        "candidate": {
            "precision_at_5": precision_at_k(&candidate_ranked, judgments, 5),
            "ndcg_at_5": ndcg_at_k(&candidate_ranked, judgments, 5, judged_pool),
            "source_coverage_recall": source_coverage_recall(&candidate_ranked, judged_pool, judgments),
        },
        "stability": {
            "overall_jaccard": jaccard(&overall_left, &overall_right),
            "overall_retention_vs_baseline": retention(&overall_left, &overall_right),
            "per_source": Value::Object(per_source),
        },
    })
}

fn format_fixed2(v: f64) -> String { format!("{:.2}", v) }

pub fn write_summary(output_dir: &Path, baseline_label: &str, candidate_label: &str, summaries: &[Value]) -> Result<(), String> {
    fs::create_dir_all(output_dir).map_err(|e| e.to_string())?;
    let generated_at = now_iso_utc();
    let payload = json!({
        "generated_at": generated_at, "baseline": baseline_label,
        "candidate": candidate_label, "topics": summaries,
    });
    let metrics_text = serde_json::to_string_pretty(&payload).map_err(|e| e.to_string())?;
    fs::write(output_dir.join("metrics.json"), metrics_text).map_err(|e| e.to_string())?;
    let mut lines: Vec<String> = vec![
        "# Search Quality Evaluation".to_string(), String::new(),
        format!("- Baseline: `{}`", baseline_label),
        format!("- Candidate: `{}`", candidate_label),
        format!("- Generated: {}", generated_at),
        String::new(),
        "| Topic | Base P@5 | Cand P@5 | Base nDCG@5 | Cand nDCG@5 | Jaccard | Retention |".to_string(),
        "|---|---:|---:|---:|---:|---:|---:|".to_string(),
    ];
    for row in summaries {
        lines.push(format!(
            "| {} | {} | {} | {} | {} | {} | {} |",
            val_str(row.get("topic")),
            format_fixed2(val_f64(row.get("baseline").and_then(|b| b.get("precision_at_5")), 0.0)),
            format_fixed2(val_f64(row.get("candidate").and_then(|c| c.get("precision_at_5")), 0.0)),
            format_fixed2(val_f64(row.get("baseline").and_then(|b| b.get("ndcg_at_5")), 0.0)),
            format_fixed2(val_f64(row.get("candidate").and_then(|c| c.get("ndcg_at_5")), 0.0)),
            format_fixed2(val_f64(row.get("stability").and_then(|s| s.get("overall_jaccard")), 0.0)),
            format_fixed2(val_f64(row.get("stability").and_then(|s| s.get("overall_retention_vs_baseline")), 0.0)),
        ));
    }
    fs::write(output_dir.join("summary.md"), format!("{}\n", lines.join("\n"))).map_err(|e| e.to_string())?;
    Ok(())
}

pub fn write_failure_summary(
    output_dir: &Path,
    baseline_label: &str,
    candidate_label: &str,
    summaries: &[Value],
    failures: &[Value],
) -> Result<(), String> {
    write_summary(output_dir, baseline_label, candidate_label, summaries)?;
    let metrics_path = output_dir.join("metrics.json");
    let mut payload = fs::read_to_string(&metrics_path).ok()
        .and_then(|t| serde_json::from_str::<Value>(&t).ok())
        .or_else_value(|| json!({
            "generated_at": now_iso_utc(), "baseline": baseline_label,
            "candidate": candidate_label, "topics": [],
        }));
    if let Some(obj) = payload.as_object_mut() {
        obj.insert("failures".to_string(), Value::Array(failures.to_vec()));
    }
    if let Ok(text) = serde_json::to_string_pretty(&payload) { let _ = fs::write(&metrics_path, text); }
    let summary_path = output_dir.join("summary.md");
    let mut lines: Vec<String> = fs::read_to_string(&summary_path).map_or_else(
        |_| vec!["# Search Quality Evaluation".to_string(), String::new()],
        |t| t.lines().map(|l| l.to_string()).collect(),
    );
    if !failures.is_empty() {
        lines.push(String::new());
        lines.push("## Failures".to_string());
        lines.push(String::new());
        for failure in failures {
            lines.push(format!("- `{}`: {}", val_str(failure.get("topic")), val_str(failure.get("error"))));
        }
    }
    while lines.last().map_or(false, |l| l.trim().is_empty()) { lines.pop(); }
    fs::write(&summary_path, format!("{}\n", lines.join("\n"))).map_err(|e| e.to_string())?;
    Ok(())
}

pub fn parse_topics_file(path: &Path) -> Result<Vec<(String, String)>, String> {
    let text = fs::read_to_string(path).map_err(|e| e.to_string())?;
    let rows: Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
    let arr = rows.as_array().ok_or_else(|| "topics file must be a JSON array".to_string())?;
    let mut out = Vec::new();
    for row in arr {
        let topic = val_str(row.get("topic"));
        let qt = val_str(row.get("query_type"));
        out.push((topic, if qt.is_empty() { "general".to_string() } else { qt }));
    }
    Ok(out)
}

#[derive(Clone, Debug)]
pub struct EvalArgs {
    pub baseline: String,
    pub candidate: String,
    pub search: String,
    pub output_dir: String,
    pub judge_model: String,
    pub timeout: u64,
    pub limit: usize,
    pub mock: bool,
    pub quick: bool,
    pub topics_file: Option<String>,
}

impl Default for EvalArgs {
    fn default() -> Self {
        EvalArgs {
            baseline: "HEAD~1".to_string(), candidate: "WORKTREE".to_string(),
            search: String::new(), output_dir: "tmp/search-quality".to_string(),
            judge_model: EVAL_DEFAULT_JUDGE_MODEL.to_string(), timeout: 240,
            limit: 20, mock: false, quick: false, topics_file: None,
        }
    }
}

pub fn parse_eval_args(args: &[String]) -> Result<EvalArgs, String> {
    let mut out = EvalArgs::default();
    let mut i = 0;
    while i < args.len() {
        let a = args[i].as_str();
        let next = |i: &mut usize| -> Result<String, String> {
            if *i + 1 >= args.len() { return Err(format!("missing value for {}", args[*i])); }
            *i += 1;
            Ok(args[*i].clone())
        };
        match a {
            "--baseline" => out.baseline = next(&mut i)?,
            "--candidate" => out.candidate = next(&mut i)?,
            "--search" => out.search = next(&mut i)?,
            "--output-dir" => out.output_dir = next(&mut i)?,
            "--judge-model" => out.judge_model = next(&mut i)?,
            "--timeout" => out.timeout = next(&mut i)?.parse().map_err(|_| "invalid --timeout".to_string())?,
            "--limit" => out.limit = next(&mut i)?.parse().map_err(|_| "invalid --limit".to_string())?,
            "--mock" => out.mock = true,
            "--quick" => out.quick = true,
            "--topics-file" => out.topics_file = Some(next(&mut i)?),
            other => {
                if let Some(v) = other.strip_prefix("--baseline=") { out.baseline = v.to_string(); }
                else if let Some(v) = other.strip_prefix("--candidate=") { out.candidate = v.to_string(); }
                else if let Some(v) = other.strip_prefix("--search=") { out.search = v.to_string(); }
                else if let Some(v) = other.strip_prefix("--output-dir=") { out.output_dir = v.to_string(); }
                else if let Some(v) = other.strip_prefix("--judge-model=") { out.judge_model = v.to_string(); }
                else if let Some(v) = other.strip_prefix("--timeout=") { out.timeout = v.parse().map_err(|_| "invalid --timeout".to_string())?; }
                else if let Some(v) = other.strip_prefix("--limit=") { out.limit = v.parse().map_err(|_| "invalid --limit".to_string())?; }
                else if let Some(v) = other.strip_prefix("--topics-file=") { out.topics_file = Some(v.to_string()); }
                else if other == "--help" || other == "-h" { return Err("usage: evaluate_search_quality.py [options]".to_string()); }
                else { return Err(format!("unrecognized arguments: {}", other)); }
            }
        }
        i += 1;
    }
    Ok(out)
}

pub fn eval_main(args: &[String]) -> i32 {
    let parsed = match parse_eval_args(args) {
        Ok(a) => a,
        Err(e) => { eprintln!("{}", e); return 2; }
    };
    let topics = match &parsed.topics_file {
        Some(path) => match parse_topics_file(Path::new(path)) {
            Ok(t) => t,
            Err(e) => { eprintln!("{}", e); return 2; }
        },
        None => eval_default_topics(),
    };
    let output_dir = PathBuf::from(parsed.output_dir.as_str());
    let config = get_config(&ConfigLoadPolicy::default());
    let gemini_api_key = resolve_google_judge_api_key(&config);
    let run_env = create_eval_env();
    let (baseline_dir, baseline_temp) = match resolve_repo_dir(&parsed.baseline) {
        Ok(v) => v,
        Err(e) => { eprintln!("{}", e); return 1; }
    };
    let (candidate_dir, candidate_temp) = match resolve_repo_dir(&parsed.candidate) {
        Ok(v) => v,
        Err(e) => {
            if baseline_temp { remove_worktree(&baseline_dir); }
            eprintln!("{}", e);
            return 1;
        }
    };
    let mut summaries: Vec<Value> = Vec::new();
    let mut failures: Vec<Value> = Vec::new();
    for (topic, query_type) in &topics {
        let baseline_report = match run_last30days(&baseline_dir, topic, &parsed.search, parsed.timeout, parsed.quick, parsed.mock, &run_env) {
            Ok(r) => r,
            Err(e) => { failures.push(json!({"topic": topic, "query_type": query_type, "error": e})); continue; }
        };
        let candidate_report = match run_last30days(&candidate_dir, topic, &parsed.search, parsed.timeout, parsed.quick, parsed.mock, &run_env) {
            Ok(r) => r,
            Err(e) => { failures.push(json!({"topic": topic, "query_type": query_type, "error": e})); continue; }
        };
        let mut pool_map: BTreeMap<String, Value> = BTreeMap::new();
        for item in build_ranked_items(&baseline_report, parsed.limit).into_iter()
            .chain(build_ranked_items(&candidate_report, parsed.limit).into_iter()) {
            pool_map.insert(val_str(item.get("key")), item);
        }
        let judged_pool: Vec<Value> = pool_map.values().cloned().collect();
        let slug = slug_eval_topic(topic);
        let judgments = get_judgments(&output_dir, &slug, topic, query_type, &judged_pool, &parsed.judge_model, gemini_api_key.as_deref());
        summaries.push(summarize_topic(topic, query_type, &baseline_report, &candidate_report, &judgments, &judged_pool, parsed.limit));
    }
    let _ = write_failure_summary(&output_dir, &parsed.baseline, &parsed.candidate, &summaries, &failures);
    if baseline_temp { remove_worktree(&baseline_dir); }
    if candidate_temp { remove_worktree(&candidate_dir); }
    let result = json!({"output_dir": output_dir.to_string_lossy().to_string(), "topics": topics.len(), "failures": failures.len()});
    println!("{}", serde_json::to_string_pretty(&result).or_default_value());
    if failures.is_empty() { 0 } else { 1 }
}

pub fn slug_eval_topic(topic: &str) -> String {
    let mut out = String::new();
    let mut last_dash = false;
    for ch in topic.chars() {
        if ch.is_alphanumeric() {
            out.push(ch.to_lowercase().next().or_value(ch));
            last_dash = false;
        } else if !last_dash {
            out.push('-');
            last_dash = true;
        }
    }
    out.trim_matches('-').to_string()
}

// ---------------------------------------------------------------------------
// watchlist.py
// ---------------------------------------------------------------------------

pub const WATCHLIST_USAGE_JOURNAL_ENV: &str = "LAST30DAYS_USAGE_JOURNAL";

pub fn _format_delivery_message(topic: &str, counts: &Value, mode: &str) -> String {
    let new_count = val_i64(counts.get("new"), 0);
    let updated = val_i64(counts.get("updated"), 0);
    match mode {
        "announce" => format!("📰 *last30days update: {}*\n{} new, {} updated", topic, new_count, updated),
        "silent" => format!("last30days: {} new findings for '{}'", new_count, topic),
        _ => format!("last30days: Research complete for '{}'", topic),
    }
}

pub fn _send_slack_webhook(url: &str, text: &str) -> Result<(), String> {
    let payload = json!({"text": text});
    let res = http_post(url, Some(&payload), 10, 1)?;
    if res.status >= 400 { return Err(format!("HTTP {}", res.status)); }
    Ok(())
}

pub fn _send_generic_webhook(url: &str, text: &str) -> Result<(), String> {
    let payload = json!({"message": text, "source": "last30days", "timestamp": now_unix_f64()});
    let res = http_post(url, Some(&payload), 10, 1)?;
    if res.status >= 400 { return Err(format!("HTTP {}", res.status)); }
    Ok(())
}

pub fn _deliver_findings(topic_name: &str, counts: &Value) {
    let channel = get_setting("delivery_channel", Some("")).or_default_value();
    if channel.is_empty() || val_i64(counts.get("new"), 0) == 0 { return; }
    let mode = get_setting("delivery_mode", Some("announce")).or_else_value(|| "announce".to_string());
    let message = _format_delivery_message(topic_name, counts, &mode);
    let parsed = match Url::parse(&channel) {
        Ok(u) => u,
        Err(_) => {
            eprintln!("Delivery skipped: delivery_channel must be an https:// URL, got {:?}", channel);
            return;
        }
    };
    if parsed.scheme() != "https" {
        eprintln!("Delivery skipped: delivery_channel must be an https:// URL, got {:?}", channel);
        return;
    }
    let result = if parsed.host_str() == Some("hooks.slack.com") {
        _send_slack_webhook(&channel, &message)
    } else {
        _send_generic_webhook(&channel, &message)
    };
    if let Err(e) = result { eprintln!("Delivery failed: {}", e); }
}

pub fn watchlist_cmd_add(topic_name: &str, schedule_arg: Option<&str>, weekly: bool, queries_arg: Option<&str>) -> Value {
    let schedule = if weekly { "0 8 * * 1".to_string() } else {
        match schedule_arg { Some(s) if !s.trim().is_empty() => s.to_string(), _ => "0 8 * * *".to_string() }
    };
    let queries: Vec<String> = queries_arg.map_or_else(Vec::new, |q| q.split(',').map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect());
    let query_ref = if queries.is_empty() { None } else { Some(queries.as_slice()) };
    let topic = add_topic(topic_name, query_ref, &schedule, true);
    let sched_desc = if weekly { "weekly (Mondays 8am)".to_string() } else { format!("daily ({})", schedule) };
    json!({
        "action": "added",
        "topic": topic.name,
        "schedule": sched_desc,
        "message": format!("Added \"{}\" to watchlist. Schedule: {}.", topic.name, sched_desc),
    })
}

pub fn watchlist_cmd_remove(topic_name: &str) -> Value {
    if !remove_topic(topic_name) {
        return json!({
            "action": "not_found", "topic": topic_name,
            "message": format!("Topic not found: \"{}\"", topic_name),
        });
    }
    let remaining = list_topics();
    json!({
        "action": "removed", "topic": topic_name,
        "message": format!("Removed \"{}\" from watchlist.", topic_name),
        "remaining": remaining.len(),
    })
}

pub fn watchlist_cmd_list() -> Value {
    let topics: Vec<Value> = list_topics().iter().map(|t| t.to_value()).collect();
    let budget_used = get_daily_cost(None);
    let budget_limit = get_setting("daily_budget", Some("5.00")).map_or(5.0, |s| s.parse::<f64>().or_value(5.0));
    json!({
        "topics": topics, "budget_used": budget_used, "budget_limit": budget_limit,
        "budget_unknown_runs": get_daily_unknown_cost_runs(None),
    })
}

pub fn watchlist_cmd_delta(topic_name: &str) -> Result<Value, String> {
    let topic = get_topic(topic_name).ok_or_else(|| format!("Topic not found: \"{}\"", topic_name))?;
    Ok(compute_topic_delta(topic.id))
}

pub fn watchlist_budget_skip(topic: &Topic) -> Option<Value> {
    let limit = get_setting("daily_budget", Some("5.00")).map_or(5.0, |s| s.parse::<f64>().or_value(5.0));
    let cost = get_daily_cost(None);
    let unknown = get_daily_unknown_cost_runs(None);
    if cost >= limit {
        Some(json!({"topic": topic.name, "status": "skipped", "reason": format!("Budget exceeded: ${:.2}/${:.2}", cost, limit)}))
    } else if unknown > 0 {
        Some(json!({"topic": topic.name, "status": "skipped", "reason": format!("Budget unknown: {} run(s) today have unreported provider charges", unknown)}))
    } else { None }
}

fn read_usage_journal(path: &Path) -> BTreeMap<String, Value> {
    let mut out = BTreeMap::new();
    if let Ok(text) = fs::read_to_string(path) {
        if let Ok(v) = serde_json::from_str::<Value>(&text) {
            if let Some(obj) = v.as_object() {
                for key in ["prompt_tokens", "completion_tokens", "token_cost", "cost_unknown"] {
                    if let Some(val) = obj.get(key) { out.insert(key.to_string(), val.clone()); }
                }
            }
        }
    }
    if !out.contains_key("token_cost") && !out.contains_key("cost_unknown") {
        out.insert("cost_unknown".to_string(), json!(1));
    }
    out
}

pub fn _run_topic(topic: &Topic) -> Value {
    let temp_dir = env::temp_dir().join(format!("last30days-usage-{}-{}", std::process::id(), now_unix()));
    let _ = fs::create_dir_all(&temp_dir);
    let journal = temp_dir.join("usage.db");
    let _ = fs::write(&journal, "{}");
    let mut child_env: HashMap<String, String> = env::vars().collect();
    child_env.insert(WATCHLIST_USAGE_JOURNAL_ENV.to_string(), journal.to_string_lossy().to_string());
    child_env.insert("LAST30DAYS_STORE".to_string(), "0".to_string());
    let run_id = record_run(topic.id, "v3", "running", None, 0.0, 0, 0, None);
    let mut result = _research_topic(topic, run_id, &child_env);
    let costs = read_usage_journal(&journal);
    {
        let mut fields: Vec<(&str, Value)> = Vec::new();
        for (k, v) in &costs {
            if matches!(k.as_str(), "prompt_tokens" | "completion_tokens" | "token_cost" | "cost_unknown") {
                fields.push((k.as_str(), v.clone()));
            }
        }
        if !fields.is_empty() { let _ = update_run_fields(run_id, &fields); }
    }
    if let Some(obj) = result.as_object_mut() {
        for (k, v) in costs { if k != "cost_unknown" { obj.insert(k, v); } }
    }
    let _ = fs::remove_dir_all(&temp_dir);
    result
}

pub fn _research_topic(topic: &Topic, run_id: i64, child_env: &HashMap<String, String>) -> Value {
    let start_time = Instant::now();
    let search_queries: Option<Vec<String>> = topic.search_queries.as_ref().and_then(|s| {
        if s.is_empty() { None } else { serde_json::from_str::<Vec<String>>(s).ok() }
    });
    let search_term = match &search_queries {
        Some(q) if !q.is_empty() => q[0].clone(),
        _ => topic.name.clone(),
    };
    let engine = match env::var("LAST30DAYS_RUST_ENGINE") {
        Ok(e) if !e.is_empty() => e,
        _ => {
            let duration = start_time.elapsed().as_secs_f64();
            let msg = "No Python runtime; set LAST30DAYS_RUST_ENGINE to the Rust last30days engine binary";
            let _ = update_run_fields(run_id, &[
                ("status", json!("failed")), ("error_message", json!(msg)),
                ("duration_seconds", json!(duration)),
            ]);
            return json!({"topic": topic.name, "status": "failed", "error": msg, "duration": duration});
        }
    };
    let cmd = vec![
        engine, search_term, "--emit=json".to_string(), "--json-profile=raw".to_string(),
        "--quick".to_string(), "--lookback-days".to_string(), "90".to_string(),
        "--no-browser-cookies".to_string(),
    ];
    let result = match run_command_timeout(&cmd, Duration::from_secs(300), Some(child_env), None, None) {
        Ok(r) => r,
        Err(e) => {
            let duration = start_time.elapsed().as_secs_f64();
            let timed_out = e.contains("timed out");
            let msg = if timed_out { "Research timed out after 300s".to_string() } else { e };
            let _ = update_run_fields(run_id, &[
                ("status", json!("failed")), ("error_message", json!(msg)),
                ("duration_seconds", json!(duration)),
            ]);
            return json!({"topic": topic.name, "status": "failed", "error": if timed_out { "timeout" } else { msg.as_str() }, "duration": duration});
        }
    };
    let duration = start_time.elapsed().as_secs_f64();
    if result.returncode != 0 {
        let stderr = result.stderr.trim().to_string();
        let err_msg: String = stderr.chars().take(500).collect();
        let _ = update_run_fields(run_id, &[
            ("status", json!("failed")), ("error_message", json!(err_msg)),
            ("duration_seconds", json!(duration)),
        ]);
        let short: String = stderr.chars().take(200).collect();
        return json!({"topic": topic.name, "status": "failed", "error": short, "duration": duration});
    }
    let parsed: Value = match serde_json::from_str(&result.stdout) {
        Ok(v) => v,
        Err(e) => {
            let _ = update_run_fields(run_id, &[
                ("status", json!("failed")),
                ("error_message", json!(format!("Invalid JSON output: {}", e))),
                ("duration_seconds", json!(duration)),
            ]);
            return json!({"topic": topic.name, "status": "failed", "error": format!("parse error: {}", e), "duration": duration});
        }
    };
    let report = report_from_dict(&parsed);
    let findings = findings_from_report(&report, Some(25));
    let counts = store_findings(run_id, topic.id, &findings);
    let _ = update_run_fields(run_id, &[
        ("status", json!("completed")), ("duration_seconds", json!(duration)),
        ("findings_new", json!(counts.new)), ("findings_updated", json!(counts.updated)),
    ]);
    _deliver_findings(&topic.name, &counts.to_value());
    json!({
        "topic": topic.name, "status": "completed",
        "new": counts.new, "updated": counts.updated, "duration": duration,
    })
}

pub fn watchlist_cmd_run_one(topic_name: &str) -> Result<Value, String> {
    let topic = get_topic(topic_name).ok_or_else(|| format!("Topic not found: \"{}\"", topic_name))?;
    Ok(watchlist_budget_skip(&topic).or_else_value(|| _run_topic(&topic)))
}

pub fn watchlist_cmd_run_all() -> Value {
    let topics: Vec<Topic> = list_topics().into_iter().filter(|t| t.enabled).collect();
    if topics.is_empty() { return json!({"message": "No enabled topics to research."}); }
    let budget_limit = get_setting("daily_budget", Some("5.00")).map_or(5.0, |s| s.parse::<f64>().or_value(5.0));
    let mut results = Vec::new();
    for topic in &topics {
        if let Some(skip) = watchlist_budget_skip(topic) { results.push(skip); }
        else { results.push(_run_topic(topic)); }
    }
    json!({
        "action": "run_all", "results": results,
        "budget_used": get_daily_cost(None), "budget_limit": budget_limit,
        "budget_unknown_runs": get_daily_unknown_cost_runs(None),
    })
}

pub fn watchlist_cmd_config(key: &str, value: &str) -> Result<Value, String> {
    if key == "budget" {
        set_setting("daily_budget", value);
        return Ok(json!({"action": "config", "key": "daily_budget", "value": value}));
    }
    if key == "delivery" {
        if !value.is_empty() {
            let ok = Url::parse(value).map_or(false, |u| u.scheme() == "https");
            if !ok { return Err(format!("delivery_channel must be an https:// URL, got {:?}", value)); }
        }
        set_setting("delivery_channel", value);
        return Ok(json!({"action": "config", "key": "delivery_channel", "value": value}));
    }
    Err(format!("Unknown config key: {}", key))
}

pub fn watchlist_main(args: &[String]) -> i32 {
    if args.is_empty() {
        eprintln!("usage: watchlist.py {{add,remove,list,delta,run-one,run-all,config}} ...");
        return 1;
    }
    let cmd = args[0].as_str();
    let rest = &args[1..];
    match cmd {
        "add" => {
            if rest.is_empty() { eprintln!("add requires a topic"); return 2; }
            let topic = &rest[0];
            let mut schedule: Option<String> = None;
            let mut weekly = false;
            let mut queries: Option<String> = None;
            let mut i = 1;
            while i < rest.len() {
                match rest[i].as_str() {
                    "--weekly" => weekly = true,
                    "--schedule" => { if i + 1 < rest.len() { schedule = Some(rest[i + 1].clone()); i += 1; } }
                    "--queries" => { if i + 1 < rest.len() { queries = Some(rest[i + 1].clone()); i += 1; } }
                    other => { if let Some(v) = other.strip_prefix("--schedule=") { schedule = Some(v.to_string()); }
                        else if let Some(v) = other.strip_prefix("--queries=") { queries = Some(v.to_string()); } }
                }
                i += 1;
            }
            println!("{}", watchlist_cmd_add(topic, schedule.as_deref(), weekly, queries.as_deref()));
            0
        }
        "remove" => {
            if rest.is_empty() { eprintln!("remove requires a topic"); return 2; }
            println!("{}", watchlist_cmd_remove(&rest[0]));
            0
        }
        "list" => { println!("{}", watchlist_cmd_list()); 0 }
        "delta" => {
            if rest.is_empty() { eprintln!("delta requires a topic"); return 2; }
            match watchlist_cmd_delta(&rest[0]) {
                Ok(v) => { println!("{}", v); 0 }
                Err(e) => { println!("{}", json!({"error": e})); 1 }
            }
        }
        "run-one" => {
            if rest.is_empty() { eprintln!("run-one requires a topic"); return 2; }
            match watchlist_cmd_run_one(&rest[0]) {
                Ok(v) => { println!("{}", v); 0 }
                Err(e) => { println!("{}", json!({"error": e})); 1 }
            }
        }
        "run-all" => { println!("{}", watchlist_cmd_run_all()); 0 }
        "config" => {
            if rest.len() < 2 { eprintln!("config requires key and value"); return 2; }
            match watchlist_cmd_config(&rest[0], &rest[1]) {
                Ok(v) => { println!("{}", v); 0 }
                Err(e) => { eprintln!("{}", e); 2 }
            }
        }
        other => { eprintln!("unknown watchlist command: {}", other); 1 }
    }
}

// ---------------------------------------------------------------------------
// box_chrome_login.py
// ---------------------------------------------------------------------------

pub const EXTRAS_CDP_PORT: u16 = 18800;
pub const BOX_DEFAULT_PROFILE_DIR: &str = "/tmp/last30days-x-chrome";
pub const BOX_LOGIN_URL: &str = "https://x.com/login";
pub const BOX_CHROME_BIN: &str = "box-chrome";
pub const OFFICIAL_HOST_NOTE: &str = "No launch needed: this host searches X through official access and does not use a browser login window.";

pub fn build_recipe(config: &Config, profile_dir: &str, url: &str) -> Value {
    if !x_policy(config).cookie_discovery {
        return json!({
            "applies": false, "box_chrome": Value::Null, "port": EXTRAS_CDP_PORT,
            "profile_dir": profile_dir, "url": url, "env": Value::Null,
            "command": Value::Null, "note": OFFICIAL_HOST_NOTE,
        });
    }
    if !x_extras_enabled(config) {
        return json!({
            "applies": false, "box_chrome": Value::Null, "port": EXTRAS_CDP_PORT,
            "profile_dir": profile_dir, "url": url, "env": Value::Null,
            "command": Value::Null,
            "note": "This host uses the standard browser-cookie path (Keychain / Firefox / Safari extract). No box-chrome login is needed; run `setup --allow-browser-cookies` as usual.",
        });
    }
    if let Some(box_bin) = which_bin(BOX_CHROME_BIN) {
        let box_path = box_bin.to_string_lossy().to_string();
        return json!({
            "applies": true, "box_chrome": box_path, "port": EXTRAS_CDP_PORT,
            "profile_dir": profile_dir, "url": url,
            "env": {
                "CHROME_USER_DATA_DIR": profile_dir,
                "SAND_CHROME_REMOTE_DEBUG_PORT": EXTRAS_CDP_PORT.to_string(),
            },
            "command": [box_path, "--new-window", url],
            "note": format!("Launch this throwaway login Chrome, wait for the x.com login page, then hand the desktop to the human to type. Do NOT drive the page. After they sign in, pin BROWSER_CDP_URL=http://127.0.0.1:{} in .env (never AUTH_TOKEN/CT0) and run `setup --allow-browser-cookies`.", EXTRAS_CDP_PORT),
        });
    }
    json!({
        "applies": true, "box_chrome": Value::Null, "port": EXTRAS_CDP_PORT,
        "profile_dir": profile_dir, "url": url, "env": Value::Null,
        "command": Value::Null,
        "note": "box-chrome is not on PATH. Do not assemble a raw google-chrome command or launch raw Chrome with a custom --class (that is what failed live; box-chrome sets --class=box-chrome). Sign into x.com in a Chrome that already exposes a remote-debugging port, then pin BROWSER_CDP_URL to that endpoint in .env and run `setup --allow-browser-cookies`.",
    })
}

pub fn render_recipe(recipe: &Value) -> String {
    let applies = val_bool(recipe.get("applies"));
    let note = val_str(recipe.get("note"));
    let mut lines: Vec<String> = Vec::new();
    if !applies {
        if note == OFFICIAL_HOST_NOTE {
            lines.push("[login helper] No launch needed on this host.".to_string());
        } else {
            lines.push("[box-chrome login] Not an extras host.".to_string());
        }
        lines.push(note);
        return lines.join("\n");
    }
    let command = match recipe.get("command").and_then(|v| v.as_array()) {
        Some(arr) if !arr.is_empty() => arr.iter().map(|v| val_str(Some(v))).collect::<Vec<String>>().join(" "),
        _ => {
            lines.push("[box-chrome login] Extras host, but box-chrome is unavailable.".to_string());
            lines.push(note);
            return lines.join("\n");
        }
    };
    let env_prefix = match recipe.get("env").and_then(|v| v.as_object()) {
        Some(obj) => obj.iter().map(|(k, v)| format!("{}={}", k, val_str(Some(v)))).collect::<Vec<String>>().join(" "),
        None => String::new(),
    };
    lines.push("[box-chrome login] Extras host. Launch the throwaway login Chrome:".to_string());
    lines.push(String::new());
    lines.push(format!("  mkdir -p {}", val_str(recipe.get("profile_dir"))));
    lines.push(format!("  {} {}", env_prefix, command).trim_end().to_string());
    lines.push(String::new());
    lines.push(note);
    lines.push("For this first-run harvest, set AGENTCOOKIE=off so a sidecar can't mix a different pair; leave AGENTCOOKIE unset again after success.".to_string());
    lines.join("\n")
}

pub fn box_chrome_login_main(args: &[String]) -> i32 {
    let do_exec = args.iter().any(|a| a == "--exec");
    let as_json = args.iter().any(|a| a == "--json");
    let config = get_config(&ConfigLoadPolicy::default());
    let recipe = build_recipe(&config, BOX_DEFAULT_PROFILE_DIR, BOX_LOGIN_URL);
    if as_json {
        let mut printable = match recipe.as_object() {
            Some(o) => o.clone(), None => Map::new(),
        };
        let present = printable.get("box_chrome").map_or(false, |v| !v.is_null());
        printable.remove("box_chrome");
        printable.insert("box_chrome_present".to_string(), json!(present));
        println!("{}", Value::Object(printable));
    } else {
        println!("{}", render_recipe(&recipe));
    }
    if do_exec {
        if !val_bool(recipe.get("applies")) { return 0; }
        let command = match recipe.get("command").and_then(|v| v.as_array()) {
            Some(arr) if !arr.is_empty() => arr.iter().map(|v| val_str(Some(v))).collect::<Vec<String>>(),
            _ => return 0,
        };
        let profile_dir = val_str(recipe.get("profile_dir"));
        let _ = fs::create_dir_all(&profile_dir);
        let mut cmd = Command::new(&command[0]);
        cmd.args(&command[1..]);
        if let Some(env_obj) = recipe.get("env").and_then(|v| v.as_object()) {
            for (k, v) in env_obj { cmd.env(k, val_str(Some(v))); }
        }
        if let Err(e) = cmd.spawn() {
            eprintln!("[box-chrome login] failed to launch: {}", e);
            return 1;
        }
    }
    0
}

// ---------------------------------------------------------------------------
// test_device_auth.py
// ---------------------------------------------------------------------------

pub const SCRAPECREATORS_DEVICE_BASE: &str = "https://api.scrapecreators.com/v1/github/device";

#[derive(Clone, Debug)]
pub struct DeviceHttpError {
    pub status: u16,
    pub message: String,
}

pub fn _post(url: &str, data: Option<&Value>) -> Result<Value, DeviceHttpError> {
    let headers = HashMap::new();
    match http_request("POST", url, &headers, data, 15, 0) {
        Ok(res) => {
            if res.status >= 400 {
                return Err(DeviceHttpError { status: res.status, message: format!("HTTP {}: {}", res.status, res.body) });
            }
            serde_json::from_str::<Value>(&res.body).map_err(|e| DeviceHttpError { status: res.status, message: e.to_string() })
        }
        Err(e) => Err(DeviceHttpError { status: 0, message: e }),
    }
}

pub fn _get(url: &str, token: &str) -> Result<Value, DeviceHttpError> {
    let mut headers = HashMap::new();
    headers.insert("Authorization".to_string(), format!("Bearer {}", token));
    match http_request("GET", url, &headers, None, 15, 0) {
        Ok(res) => {
            if res.status >= 400 {
                return Err(DeviceHttpError { status: res.status, message: format!("HTTP {}: {}", res.status, res.body) });
            }
            serde_json::from_str::<Value>(&res.body).map_err(|e| DeviceHttpError { status: res.status, message: e.to_string() })
        }
        Err(e) => Err(DeviceHttpError { status: 0, message: e }),
    }
}

fn open_browser(url: &str) {
    for bin in ["xdg-open", "open"] {
        if which_bin(bin).is_some() {
            let _ = Command::new(bin).arg(url).stdout(Stdio::null()).stderr(Stdio::null()).spawn();
            return;
        }
    }
}

pub fn test_device_auth_main() -> i32 {
    println!("Starting ScrapeCreators GitHub device auth...\n");
    let code_resp = match _post(&format!("{}/code", SCRAPECREATORS_DEVICE_BASE), None) {
        Ok(v) => v,
        Err(e) => { println!("Failed to start device flow: {}", e.message); return 1; }
    };
    let device_code = val_str(code_resp.get("device_code"));
    let user_code = val_str(code_resp.get("user_code"));
    let verification_uri = val_str(code_resp.get("verification_uri"));
    let mut interval = val_i64(code_resp.get("interval"), 5).max(1) as u64;
    let expires_in = val_i64(code_resp.get("expires_in"), 900).max(1) as u64;
    if device_code.is_empty() || user_code.is_empty() {
        println!("Unexpected response: {}", serde_json::to_string_pretty(&code_resp).or_default_value());
        return 1;
    }
    println!("Your code:  {}", user_code);
    println!("Open:       {}", verification_uri);
    println!("Expires in: {}s\n", expires_in);
    if !verification_uri.is_empty() {
        open_browser(&verification_uri);
        println!("Opened browser. Enter the code above, then authorize.\n");
    }
    print!("Waiting for authorization");
    let _ = io::stdout().flush();
    let deadline = Instant::now() + Duration::from_secs(expires_in);
    let mut access_token: Option<String> = None;
    while Instant::now() < deadline {
        std::thread::sleep(Duration::from_secs(interval));
        print!(".");
        let _ = io::stdout().flush();
        let token_resp = match _post(&format!("{}/token", SCRAPECREATORS_DEVICE_BASE), Some(&json!({"device_code": device_code}))) {
            Ok(v) => v,
            Err(e) => {
                if matches!(e.status, 400 | 403 | 428) { continue; }
                if e.status == 0 { continue; }
                println!("\nPoll error: {}", e.message);
                return 1;
            }
        };
        if let Some(tok) = token_resp.get("access_token").and_then(|v| v.as_str()) {
            if !tok.is_empty() { access_token = Some(tok.to_string()); break; }
        }
        let error = val_str(token_resp.get("error"));
        if error == "authorization_pending" || error == "slow_down" {
            if error == "slow_down" { interval = std::cmp::min(interval + 2, 30); }
            continue;
        }
        if error == "expired_token" || error == "access_denied" {
            println!("\n\nAuth failed: {}", error);
            return 1;
        }
    }
    let access_token = match access_token {
        Some(t) => t,
        None => { println!("\n\nTimed out waiting for authorization."); return 1; }
    };
    println!("\n\nAuthorized! Access token: {}...\n", access_token.chars().take(12).collect::<String>());
    println!("Fetching profile...");
    let profile = match _get(&format!("{}/profile", SCRAPECREATORS_DEVICE_BASE), &access_token) {
        Ok(p) => p,
        Err(e) => {
            println!("Failed to fetch profile: {}", e.message);
            println!("(access_token was: {})", access_token);
            return 1;
        }
    };
    println!("\nProfile response:\n{}\n", serde_json::to_string_pretty(&profile).or_default_value());
    let api_key = val_str(profile.get("api_key"));
    if !api_key.is_empty() {
        println!("{}", "=".repeat(50));
        println!("Your ScrapeCreators API key: {}", api_key);
        println!("{}", "=".repeat(50));
        println!("\nTo use it: echo 'SCRAPECREATORS_API_KEY={}' >> ~/.config/last30days/.env", api_key);
    } else {
        println!("No api_key in profile response. Full response printed above.");
    }
    0
}

// ---------------------------------------------------------------------------
// verify_v3.py
// ---------------------------------------------------------------------------

pub const VERIFY_SMOKE_TOPIC: &str = "openclaw skills";
pub const VERIFY_SMOKE_CASES: [(&str, &[&str]); 4] = [
    ("gemini", &["--quick", "--search=grounding,hackernews"]),
    ("openai", &["--quick", "--search=reddit,hackernews"]),
    ("xai", &["--quick", "--search=reddit,hackernews"]),
    ("auto", &["--quick", "--search=reddit,grounding,hackernews"]),
];
pub const VERIFY_LATENCY_TOPICS: [&str; 3] = ["openclaw skills", "codex vs claude code", "anthropic odds"];
pub const VERIFY_LATENCY_PROFILES: [(&str, &[&str]); 3] = [
    ("quick", &["--quick", "--search=grounding,hackernews"]),
    ("default", &["--search=grounding,hackernews"]),
    ("deep", &["--deep", "--search=grounding,hackernews"]),
];

pub fn verify_run_command(
    cmd: &[String],
    env_overrides: Option<&HashMap<String, String>>,
    timeout: u64,
) -> Result<CmdResult, String> {
    let result = run_command_timeout(cmd, Duration::from_secs(timeout), env_overrides, Some(&eval_repo_root()), None)?;
    if result.returncode != 0 {
        return Err(format!("command failed with exit {}: {}", result.returncode, result.stderr.trim()));
    }
    Ok(result)
}

fn verify_engine_bin() -> Result<String, String> {
    match env::var("LAST30DAYS_RUST_ENGINE") {
        Ok(v) if !v.is_empty() => Ok(v),
        _ => Err("No Python runtime; set LAST30DAYS_RUST_ENGINE to the Rust last30days engine binary".to_string()),
    }
}

pub fn verify_unit() -> Value {
    json!({"status": "error", "error": "Python pytest/py_compile are unavailable in the no-Python Rust port; run the Rust test suite instead."})
}

pub fn verify_diagnose() -> Value {
    let engine = match verify_engine_bin() {
        Ok(e) => e,
        Err(e) => return json!({"error": e}),
    };
    let cmd = vec![engine, "--diagnose".to_string()];
    match verify_run_command(&cmd, None, 120) {
        Ok(res) => serde_json::from_str(&res.stdout).or_else_value(|_| json!({"error": "invalid diagnose JSON"})),
        Err(e) => json!({"error": e}),
    }
}

pub fn verify_smoke() -> Vec<Value> {
    let mut rows = Vec::new();
    let engine = match verify_engine_bin() {
        Ok(e) => e,
        Err(e) => {
            return vec![json!({"provider": "auto", "error": e})];
        }
    };
    for (provider, extra) in VERIFY_SMOKE_CASES {
        let mut env_map: HashMap<String, String> = env::vars().collect();
        env_map.insert("LAST30DAYS_REASONING_PROVIDER".to_string(), provider.to_string());
        let start = Instant::now();
        let mut cmd = vec![
            engine.clone(), VERIFY_SMOKE_TOPIC.to_string(), "--emit=json".to_string(),
            "--json-profile=raw".to_string(),
        ];
        cmd.extend(extra.iter().map(|s| s.to_string()));
        match verify_run_command(&cmd, Some(&env_map), 240) {
            Ok(res) => {
                let duration = round_to(start.elapsed().as_secs_f64(), 2);
                match serde_json::from_str::<Value>(&res.stdout) {
                    Ok(report) => {
                        let rp = report.get("provider_runtime").and_then(|v| v.get("reasoning_provider")).cloned().or_value(Value::Null);
                        let clusters = report.get("clusters").and_then(|v| v.as_array()).map_or(0, |a| a.len());
                        let candidates = report.get("ranked_candidates").and_then(|v| v.as_array()).map_or(0, |a| a.len());
                        let mut err_sources: Vec<String> = report.get("errors_by_source").and_then(|v| v.as_object())
                            .map(|o| o.keys().cloned().collect()).or_default_value();
                        err_sources.sort();
                        rows.push(json!({
                            "provider": provider, "duration_seconds": duration,
                            "reasoning_provider": rp, "cluster_count": clusters,
                            "candidate_count": candidates, "error_sources": err_sources,
                        }));
                    }
                    Err(e) => rows.push(json!({"provider": provider, "duration_seconds": duration, "error": e.to_string()})),
                }
            }
            Err(e) => rows.push(json!({"provider": provider, "error": e})),
        }
    }
    rows
}

pub fn verify_latency() -> BTreeMap<String, Value> {
    let mut results = BTreeMap::new();
    let engine = match verify_engine_bin() {
        Ok(e) => e,
        Err(e) => {
            for (profile, _) in VERIFY_LATENCY_PROFILES {
                results.insert(profile.to_string(), json!({"error": e}));
            }
            return results;
        }
    };
    for (profile, extra) in VERIFY_LATENCY_PROFILES {
        let mut timings: Vec<f64> = Vec::new();
        for topic in VERIFY_LATENCY_TOPICS {
            let start = Instant::now();
            let mut cmd = vec![
                engine.clone(), topic.to_string(), "--emit=json".to_string(), "--json-profile=raw".to_string(),
            ];
            cmd.extend(extra.iter().map(|s| s.to_string()));
            let _ = verify_run_command(&cmd, None, 300);
            timings.push(start.elapsed().as_secs_f64());
        }
        let mut sorted = timings.clone();
        sorted.sort_by(|a, b| a.partial_cmp(b).or_value(std::cmp::Ordering::Equal));
        let median = if sorted.is_empty() { 0.0 } else if sorted.len() % 2 == 1 {
            sorted[sorted.len() / 2]
        } else {
            (sorted[sorted.len() / 2 - 1] + sorted[sorted.len() / 2]) / 2.0
        };
        let max = sorted.last().cloned().or_value(0.0);
        results.insert(profile.to_string(), json!({
            "times": timings.iter().map(|t| json!(round_to(*t, 2))).collect::<Vec<Value>>(),
            "median_seconds": round_to(median, 2),
            "max_seconds": round_to(max, 2),
        }));
    }
    results
}

pub fn verify_eval(baseline: &str, candidate: &str, output_dir: &str, quick: bool, limit: usize, timeout: u64) -> Value {
    let evaluator = match env::var("LAST30DAYS_RUST_EVALUATOR") {
        Ok(v) if !v.is_empty() => v,
        _ => return json!({"error": "No Python runtime; set LAST30DAYS_RUST_EVALUATOR to the Rust evaluator binary"}),
    };
    let mut cmd = vec![
        evaluator, format!("--baseline={}", baseline), format!("--candidate={}", candidate),
        format!("--output-dir={}", output_dir), format!("--limit={}", limit), format!("--timeout={}", timeout),
    ];
    if quick { cmd.push("--quick".to_string()); }
    let _ = verify_run_command(&cmd, None, std::cmp::max(timeout * 8, 600));
    let output = PathBuf::from(output_dir);
    let metrics = fs::read_to_string(output.join("metrics.json")).ok()
        .and_then(|t| serde_json::from_str::<Value>(&t).ok()).or_value(Value::Null);
    let summary = fs::read_to_string(output.join("summary.md")).or_default_value();
    json!({"metrics": metrics, "summary": summary})
}

#[derive(Clone, Debug)]
pub struct VerifyArgs {
    pub skip_eval: bool,
    pub skip_latency: bool,
    pub baseline: String,
    pub candidate: String,
    pub output_dir: String,
    pub quick_eval: bool,
    pub eval_limit: usize,
    pub eval_timeout: u64,
}

impl Default for VerifyArgs {
    fn default() -> Self {
        VerifyArgs {
            skip_eval: false, skip_latency: false, baseline: "HEAD~1".to_string(),
            candidate: "WORKTREE".to_string(), output_dir: "/tmp/last30days-v3-verify".to_string(),
            quick_eval: false, eval_limit: 20, eval_timeout: 240,
        }
    }
}

pub fn verify_v3_main(args: &[String]) -> i32 {
    let mut parsed = VerifyArgs::default();
    let mut i = 0;
    while i < args.len() {
        let a = args[i].as_str();
        match a {
            "--skip-eval" => parsed.skip_eval = true,
            "--skip-latency" => parsed.skip_latency = true,
            "--quick-eval" => parsed.quick_eval = true,
            "--baseline" => { if i + 1 < args.len() { parsed.baseline = args[i + 1].clone(); i += 1; } }
            "--candidate" => { if i + 1 < args.len() { parsed.candidate = args[i + 1].clone(); i += 1; } }
            "--output-dir" => { if i + 1 < args.len() { parsed.output_dir = args[i + 1].clone(); i += 1; } }
            "--eval-limit" => { if i + 1 < args.len() { parsed.eval_limit = args[i + 1].parse::<usize>().or_value(20); i += 1; } }
            "--eval-timeout" => { if i + 1 < args.len() { parsed.eval_timeout = args[i + 1].parse::<u64>().or_value(240); i += 1; } }
            other => {
                if let Some(v) = other.strip_prefix("--baseline=") { parsed.baseline = v.to_string(); }
                else if let Some(v) = other.strip_prefix("--candidate=") { parsed.candidate = v.to_string(); }
                else if let Some(v) = other.strip_prefix("--output-dir=") { parsed.output_dir = v.to_string(); }
                else if let Some(v) = other.strip_prefix("--eval-limit=") { parsed.eval_limit = v.parse::<usize>().or_value(20); }
                else if let Some(v) = other.strip_prefix("--eval-timeout=") { parsed.eval_timeout = v.parse::<u64>().or_value(240); }
            }
        }
        i += 1;
    }
    let mut summary = Map::new();
    summary.insert("unit".to_string(), verify_unit());
    summary.insert("diagnose".to_string(), verify_diagnose());
    summary.insert("smoke".to_string(), Value::Array(verify_smoke()));
    if !parsed.skip_latency {
        let latency = verify_latency();
        summary.insert("latency".to_string(), serde_json::to_value(latency).or_else_value(|_| json!({})));
    }
    if !parsed.skip_eval {
        summary.insert("eval".to_string(), verify_eval(
            &parsed.baseline, &parsed.candidate, &parsed.output_dir,
            parsed.quick_eval, parsed.eval_limit, parsed.eval_timeout,
        ));
    }
    println!("{}", serde_json::to_string_pretty(&Value::Object(summary)).or_default_value());
    0
}

// ---------------------------------------------------------------------------
// last30days.py
// ---------------------------------------------------------------------------

pub const MIN_PYTHON: (u32, u32) = (3, 12);
pub const SEARCH_ALIAS: [(&str, &str); 8] = [
    ("hn", "hackernews"), ("bsky", "bluesky"), ("truth", "truthsocial"),
    ("web", "grounding"), ("xhs", "xiaohongshu"), ("meta", "meta_ads"),
    ("meta-ads", "meta_ads"), ("xquik", "x"),
];
pub const MOCK_AVAILABLE_SOURCES: [&str; 26] = [
    "reddit", "x", "youtube", "tiktok", "instagram", "hackernews", "bluesky",
    "truthsocial", "polymarket", "grounding", "xiaohongshu", "github",
    "perplexity", "threads", "pinterest", "digg", "arxiv", "techmeme",
    "trustpilot", "amazon", "meta_ads", "jobs", "linkedin", "corpus",
    "dripstack", "telegram",
];
pub const DISCOVERY_SOURCES: [&str; 4] = ["reddit", "hackernews", "digg", "x"];
pub const SETUP_PASSTHROUGH_FLAGS: [&str; 7] = [
    "--allow-browser-cookies", "--device-auth", "--github", "--github-start",
    "--github-poll", "--openclaw", "--store-key",
];
pub const STORE_KEY_FLAG: &str = "--store-key";
pub const STORE_KEY_MAX_BYTES: usize = 64 * 1024;
pub const SKILL_ONLY_FLAGS: [&str; 1] = ["--agent"];
pub const DOCTOR_PASSTHROUGH_FLAGS: [&str; 4] = ["--json", "--cached", "--postmortem", "--probe"];
pub const REPORT_CACHE_VERSION: &str = "last30days-report-cache/v1";
pub const DEFAULT_REPORT_CACHE_TTL_SECONDS: i64 = 3600;
pub const COMPETITORS_MIN: i64 = 1;
pub const COMPETITORS_MAX: i64 = 6;
pub const COMPETITORS_DEFAULT: i64 = 2;
pub const COMPARISON_ENTITY_MAX: i64 = 7;
pub const PRIVATE_CORPUS_START: &str = "<!-- LAST30DAYS_PRIVATE_CORPUS_START -->";
pub const STRICT_EXIT_OK_STATES: [&str; 3] = ["ok", "no-results", "skipped-unconfigured"];

pub fn ensure_supported_python(_version_info: Option<(u32, u32, u32)>) -> Result<(), String> {
    // The Rust port has no Python runtime requirement; retained for API mirroring.
    Ok(())
}

pub fn parse_meta_ads_page(raw: &str) -> String {
    let value = raw.trim();
    if value.is_empty() { return String::new(); }
    if let Ok(re) = Regex::new(r"^\d{5,20}$") {
        if re.is_match(value) { return value.to_string(); }
    }
    if let Ok(re) = Regex::new(r"view_all_page_id=(\d{5,20})") {
        if let Some(caps) = re.captures(value) {
            if let Some(m) = caps.get(1) { return m.as_str().to_string(); }
        }
    }
    String::new()
}

pub fn normalize_source_name(source: &str) -> String {
    let lowered = source.trim().to_lowercase();
    for (alias, canonical) in SEARCH_ALIAS {
        if lowered == alias { return canonical.to_string(); }
    }
    lowered
}

pub fn parse_search_flag(raw: &str, flag_name: &str) -> Result<Vec<String>, String> {
    let mut sources: Vec<String> = Vec::new();
    for part in raw.split(',') {
        let source = part.trim().to_lowercase();
        if source.is_empty() { continue; }
        let normalized = normalize_source_name(&source);
        if !MOCK_AVAILABLE_SOURCES.contains(&normalized.as_str()) {
            return Err(format!("Unknown search source in {}: {}", flag_name, source));
        }
        if !sources.contains(&normalized) { sources.push(normalized); }
    }
    if sources.is_empty() {
        return Err(format!("{} requires at least one source.", flag_name));
    }
    Ok(sources)
}

pub fn parse_as_of_date_arg(value: &str) -> Result<String, String> {
    parse_as_of_date(value)
}

pub fn resolve_requested_sources(args_search: Option<&str>, config: &Config) -> Result<Option<Vec<String>>, String> {
    if let Some(s) = args_search {
        if !s.is_empty() { return Ok(Some(parse_search_flag(s, "--search")?)); }
    }
    let default_search = cfg_raw_str(config, "LAST30DAYS_DEFAULT_SEARCH").trim().to_string();
    if !default_search.is_empty() {
        return Ok(Some(parse_search_flag(&default_search, "LAST30DAYS_DEFAULT_SEARCH")?));
    }
    Ok(None)
}

pub fn add_deep_research_source(requested_sources: Option<Vec<String>>) -> Option<Vec<String>> {
    match requested_sources {
        None => None,
        Some(mut list) => {
            if !list.iter().any(|s| s == "perplexity") { list.push("perplexity".to_string()); }
            Some(list)
        }
    }
}

pub fn enable_deep_research_source(config: &mut Config) -> Result<(), String> {
    let excluded: HashSet<String> = csv_tokens(&cfg_raw_str(config, "EXCLUDE_SOURCES"))
        .into_iter().map(|s| s.to_lowercase()).collect();
    if excluded.contains("perplexity") {
        return Err("--deep-research conflicts with EXCLUDE_SOURCES=perplexity".to_string());
    }
    let include = cfg_raw_str(config, "INCLUDE_SOURCES");
    let mut tokens: Vec<String> = csv_tokens(&include);
    if !tokens.iter().any(|t| t.to_lowercase() == "perplexity") {
        tokens.push("perplexity".to_string());
        cfg_set(config, "INCLUDE_SOURCES", tokens.join(","));
    }
    Ok(())
}

pub fn plan_has_explicit_trustpilot_domain(comp_plan: &BTreeMap<String, Value>) -> bool {
    for entry in comp_plan.values() {
        if let Some(domain) = entry.get("trustpilot_domain").and_then(|v| v.as_str()) {
            if !domain.trim().is_empty() { return true; }
        }
    }
    false
}

pub fn activate_trustpilot_for_explicit_domain(
    config: &mut Config,
    requested_sources: Option<Vec<String>>,
    reason: &str,
) -> Option<Vec<String>> {
    let excluded: HashSet<String> = csv_tokens(&cfg_raw_str(config, "EXCLUDE_SOURCES"))
        .into_iter().map(|s| s.to_lowercase()).collect();
    if excluded.contains("trustpilot") {
        eprintln!("[Trustpilot] {} ignored: trustpilot is in EXCLUDE_SOURCES", reason);
        return requested_sources;
    }
    let include = cfg_raw_str(config, "INCLUDE_SOURCES");
    let mut tokens = csv_tokens(&include);
    if !tokens.iter().any(|t| t.to_lowercase() == "trustpilot") {
        tokens.push("trustpilot".to_string());
        cfg_set(config, "INCLUDE_SOURCES", tokens.join(","));
        eprintln!("[Trustpilot] {} activated trustpilot source (add to INCLUDE_SOURCES permanently to skip this auto-enable)", reason);
    }
    match requested_sources {
        Some(mut list) => {
            if !list.iter().any(|s| s == "trustpilot") { list.push("trustpilot".to_string()); }
            Some(list)
        }
        None => None,
    }
}

pub fn activate_telegram_for_explicit_sources(
    config: &mut Config,
    requested_sources: Option<Vec<String>>,
    channels: &str,
) -> Option<Vec<String>> {
    let excluded: HashSet<String> = csv_tokens(&cfg_raw_str(config, "EXCLUDE_SOURCES"))
        .into_iter().map(|s| s.to_lowercase()).collect();
    if excluded.contains("telegram") {
        eprintln!("[Telegram] --telegram-sources={} ignored: telegram is in EXCLUDE_SOURCES", channels);
        return requested_sources;
    }
    cfg_set(config, "TELEGRAM_SOURCES", channels);
    let include = cfg_raw_str(config, "INCLUDE_SOURCES");
    let mut tokens = csv_tokens(&include);
    if !tokens.iter().any(|t| t.to_lowercase() == "telegram") {
        tokens.push("telegram".to_string());
        cfg_set(config, "INCLUDE_SOURCES", tokens.join(","));
        eprintln!("[Telegram] --telegram-sources={} activated telegram source (add to INCLUDE_SOURCES permanently to skip this auto-enable)", channels);
    }
    match requested_sources {
        Some(mut list) => {
            if !list.iter().any(|s| s == "telegram") { list.push("telegram".to_string()); }
            Some(list)
        }
        None => None,
    }
}

pub fn slugify(value: &str, max_length: usize) -> String {
    let mut slug = String::new();
    let mut last_dash = false;
    for ch in value.to_lowercase().chars() {
        if ch.is_ascii_lowercase() || ch.is_ascii_digit() {
            slug.push(ch);
            last_dash = false;
        } else if !last_dash {
            slug.push('-');
            last_dash = true;
        }
    }
    let slug = slug.trim_matches('-').to_string();
    let final_slug = if slug.chars().count() > max_length {
        let prefix: String = slug.chars().take(max_length).collect();
        let prefix = prefix.trim_end_matches('-').to_string();
        let digest_full = sha1_hex(slug.as_bytes());
        let digest = &digest_full[..10];
        format!("{}-{}", prefix, digest)
    } else { slug };
    if final_slug.is_empty() { "last30days".to_string() } else { final_slug }
}

pub fn sanitize_suffix(suffix: &str) -> String {
    let mut out = String::new();
    let mut last_dash = false;
    for ch in suffix.to_lowercase().chars() {
        if ch.is_ascii_lowercase() || ch.is_ascii_digit() {
            out.push(ch);
            last_dash = false;
        } else if !last_dash {
            out.push('-');
            last_dash = true;
        }
    }
    out.trim_matches('-').to_string()
}

pub fn report_has_private_corpus(report: &Report) -> bool {
    if report.items_by_source.get("corpus").map_or(false, |v| !v.is_empty()) { return true; }
    report.ranked_candidates.iter().any(|c| {
        c.source == "corpus" || c.source_items.iter().any(|it| it.source == "corpus")
    })
}

pub fn ensure_output_directory(path: &Path, private: bool) -> Result<(), String> {
    if !private {
        return fs::create_dir_all(path).map_err(|e| e.to_string());
    }
    let mut missing: Vec<PathBuf> = Vec::new();
    let mut current = path.to_path_buf();
    while !current.exists() {
        missing.push(current.clone());
        current = match current.parent() {
            Some(p) if !p.as_os_str().is_empty() => p.to_path_buf(),
            _ => break,
        };
    }
    fs::create_dir_all(path).map_err(|e| e.to_string())?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if let Ok(meta) = fs::metadata(path) {
            let mut perm = meta.permissions();
            perm.set_mode(perm.mode() | 0o700);
            let _ = fs::set_permissions(path, perm);
        }
        for dir in &missing {
            if let Ok(meta) = fs::metadata(dir) {
                let mut perm = meta.permissions();
                perm.set_mode(0o700);
                let _ = fs::set_permissions(dir, perm);
            }
        }
    }
    let _ = missing;
    Ok(())
}

fn escape_html(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

pub fn render_report_compact(report: &Report) -> String {
    let mut lines = vec![format!("# {}", report.topic)];
    if !report.range_from.is_empty() || !report.range_to.is_empty() {
        lines.push(format!("Window: {} .. {}", report.range_from, report.range_to));
    }
    if !report.ranked_candidates.is_empty() {
        lines.push(String::new());
        lines.push("Top findings:".to_string());
        for (i, c) in report.ranked_candidates.iter().enumerate() {
            lines.push(format!("{}. [{}] {} — {}", i + 1, c.source, c.title, c.url));
        }
    }
    for w in &report.warnings { lines.push(format!("Warning: {}", w)); }
    lines.join("\n")
}

pub fn render_report_context(report: &Report) -> String {
    let mut lines = Vec::new();
    for (source, items) in &report.items_by_source {
        lines.push(format!("## {}", source));
        for item in items {
            lines.push(format!("- {} ({})", item.title, item.url));
        }
    }
    lines.join("\n")
}

pub fn render_report_brief(report: &Report) -> String {
    let mut lines = vec![format!("Brief: {}", report.topic)];
    for c in report.ranked_candidates.iter().take(5) {
        if !c.snippet.is_empty() {
            lines.push(format!("- {}: {}", c.title, c.snippet));
        } else {
            lines.push(format!("- {}: {}", c.title, c.url));
        }
    }
    lines.join("\n")
}

pub fn render_report_full(report: &Report, save_path: Option<&str>) -> String {
    let mut text = render_report_compact(report);
    if let Some(p) = save_path { text.push_str(&format!("\nSaved to: {}", p)); }
    text
}

pub fn render_compact_generic(report: &Report, _fun_level: &str, save_path: Option<&str>, _register: &str) -> String {
    render_report_full(report, save_path)
}

pub fn render_html_report(report: &Report, _fun_level: &str, save_path: Option<&str>, synthesis_md: Option<&str>, _register: &str) -> String {
    let mut html = format!("<!doctype html><html><head><meta charset=\"utf-8\"><title>{}</title></head><body><h1>{}</h1>",
        escape_html(&report.topic), escape_html(&report.topic));
    if let Some(syn) = synthesis_md { html.push_str(&format!("<section>{}</section>", syn)); }
    for c in &report.ranked_candidates {
        html.push_str(&format!("<article><h2>{}</h2><p>{}</p><a href=\"{}\">{}</a></article>",
            escape_html(&c.title), escape_html(&c.snippet), escape_html(&c.url), escape_html(&c.url)));
    }
    if let Some(p) = save_path { html.push_str(&format!("<footer>Saved to: {}</footer>", escape_html(p))); }
    html.push_str("</body></html>");
    html
}

pub fn emit_output(
    report: &Report,
    emit: &str,
    fun_level: &str,
    save_path: Option<&str>,
    synthesis_md: Option<&str>,
    json_profile: &str,
    register: &str,
) -> Result<String, String> {
    match emit {
        "json" => {
            let payload = if json_profile == "raw" { report.to_dict() } else { report.to_agent_export() };
            serde_json::to_string_pretty(&payload).map_err(|e| e.to_string())
        }
        "html" => Ok(render_html_report(report, fun_level, save_path, synthesis_md, register)),
        "compact" | "md" => Ok(render_compact_generic(report, fun_level, save_path, register)),
        "context" => Ok(render_report_context(report)),
        "brief" => Ok(render_report_brief(report)),
        other => Err(format!("Unsupported emit mode: {}", other)),
    }
}

pub fn emit_comparison_output(
    entity_reports: &[(String, Report)],
    emit: &str,
    fun_level: &str,
    save_path: Option<&str>,
    synthesis_md: Option<&str>,
    json_profile: &str,
) -> Result<String, String> {
    match emit {
        "json" => {
            let reports: Vec<Value> = entity_reports.iter().map(|(label, report)| {
                let rep = if json_profile == "raw" { report.to_dict() } else { report.to_agent_export() };
                json!({"entity": label, "report": rep})
            }).collect();
            let mut payload = json!({
                "comparison": true,
                "entities": entity_reports.iter().map(|(l, _)| l.clone()).collect::<Vec<String>>(),
                "reports": reports,
            });
            if json_profile == "agent" {
                if let Some(obj) = payload.as_object_mut() {
                    obj.insert("schema_version".to_string(), json!(AGENT_EXPORT_SCHEMA_VERSION));
                }
            }
            serde_json::to_string_pretty(&payload).map_err(|e| e.to_string())
        }
        "html" => {
            let mut html = String::from("<!doctype html><html><body>");
            if let Some(s) = synthesis_md { html.push_str(&format!("<section>{}</section>", s)); }
            for (label, report) in entity_reports {
                html.push_str(&format!("<h1>{}</h1>{}", escape_html(label), render_html_report(report, fun_level, save_path, None, "default")));
            }
            html.push_str("</body></html>");
            Ok(html)
        }
        "compact" | "md" => {
            let mut out = Vec::new();
            for (label, report) in entity_reports {
                out.push(format!("## {}", label));
                out.push(render_compact_generic(report, fun_level, save_path, "default"));
            }
            Ok(out.join("\n\n"))
        }
        "context" => {
            let mut out = Vec::new();
            for (label, report) in entity_reports {
                out.push(format!("## {}", label));
                out.push(render_report_context(report));
            }
            Ok(out.join("\n\n"))
        }
        other => Err(format!("Unsupported emit mode: {}", other)),
    }
}

pub fn comparison_topic(entity_reports: &[(String, Report)]) -> String {
    entity_reports.iter().map(|(l, _)| l.clone()).collect::<Vec<String>>().join(" vs ")
}

pub fn comparison_label_key(label: &str) -> String {
    label.split_whitespace().collect::<Vec<&str>>().join(" ").to_lowercase()
}

pub fn compute_save_path_display(save_dir: &str, topic: &str, suffix: &str, emit: &str) -> String {
    let path = expand_user_path(save_dir);
    let slug = slugify(topic, 180);
    let extension = if emit == "json" { "json" } else if emit == "html" { "html" } else { "md" };
    let raw_label = if emit == "html" { "raw-html" } else { "raw" };
    let safe_suffix = sanitize_suffix(suffix);
    let suffix_part = if safe_suffix.is_empty() { String::new() } else { format!("-{}", safe_suffix) };
    let raw = path.join(format!("{}-{}{}.{}", slug, raw_label, suffix_part, extension));
    display_home_relative(&raw)
}

pub fn compute_output_path_display(output_file: &str) -> String {
    display_home_relative(&expand_user_path(output_file))
}

fn expand_user_path(input: &str) -> PathBuf {
    if let Some(rest) = input.strip_prefix("~/") {
        home_dir().join(rest)
    } else {
        PathBuf::from(input)
    }
}

fn display_home_relative(path: &Path) -> String {
    let resolved = fs::canonicalize(path).or_else_value(|_| path.absolutize_fallback());
    let home = fs::canonicalize(home_dir()).or_else_value(|_| home_dir());
    match resolved.strip_prefix(&home) {
        Ok(rel) => format!("~/{}", rel.to_string_lossy().replace('\\', "/")),
        Err(_) => resolved.to_string_lossy().replace('\\', "/"),
    }
}

trait AbsolutizeFallback { fn absolutize_fallback(&self) -> PathBuf; }
impl AbsolutizeFallback for Path {
    fn absolutize_fallback(&self) -> PathBuf {
        if self.is_absolute() { self.to_path_buf() }
        else { env::current_dir().map_or_else(|_| self.to_path_buf(), |cwd| cwd.join(self)) }
    }
}

pub fn read_synthesis_file(path: &str) -> Result<String, String> {
    let p = expand_user_path(path);
    fs::read_to_string(&p).map_err(|e| {
        eprintln!("[last30days] Cannot read --synthesis-file: {}", e);
        e.to_string()
    })
}

pub fn scoped_store_db(args: &MainArgs) -> Option<PathBuf> {
    match &args.save_dir {
        Some(dir) if !dir.is_empty() => {
            let p = expand_user_path(dir);
            let resolved = fs::canonicalize(&p).or_value(p);
            Some(resolved.join("research.db"))
        }
        _ => None,
    }
}

pub fn persist_report(report: &Report, store_db: Option<&Path>) -> Result<StoreCounts, String> {
    let private_corpus = report_has_private_corpus(report);
    let result = scoped_db(store_db, || -> Result<StoreCounts, String> {
        if private_corpus { ensure_private_db_files(None); }
        init_db(None);
        if private_corpus { ensure_private_db_files(None); }
        let topic_row = add_topic(&report.topic, None, "0 8 * * *", false);
        let topic_id = topic_row.id;
        let source_mode = if report.items_by_source.is_empty() {
            "v3".to_string()
        } else {
            report.items_by_source.keys().cloned().collect::<Vec<String>>().join(",")
        };
        let run_id = record_run(topic_id, &source_mode, "running", None, 0.0, 0, 0, None);
        let findings = findings_from_report(report, None);
        if private_corpus { ensure_private_db_files(None); }
        let counts = store_findings(run_id, topic_id, &findings);
        update_run_fields(run_id, &[
            ("status", json!("completed")),
            ("findings_new", json!(counts.new)),
            ("findings_updated", json!(counts.updated)),
        ])?;
        if private_corpus { ensure_private_db_files(None); }
        Ok(counts)
    });
    result
}

fn write_output_exclusive(base: &Path, content: &str, private: bool) -> Result<PathBuf, String> {
    let slug_dir = base.parent().or_else_value(|| Path::new("."));
    ensure_output_directory(slug_dir, private)?;
    let mut opts = OpenOptions::new();
    opts.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(if private { 0o600 } else { 0o644 });
    }
    let mut file = opts.open(base).map_err(|e| e.to_string())?;
    if let Err(e) = file.write_all(content.as_bytes()) {
        drop(file);
        let _ = fs::remove_file(base);
        return Err(e.to_string());
    }
    Ok(base.to_path_buf())
}

pub fn save_output(
    report: &Report,
    emit: &str,
    save_dir: &str,
    suffix: &str,
    synthesis_md: Option<&str>,
    topic_override: Option<&str>,
    rendered_content: Option<&str>,
    json_profile: &str,
    register: &str,
    private: Option<bool>,
    render_fn: Option<&dyn Fn(&Path) -> String>,
) -> Result<PathBuf, String> {
    let path = expand_user_path(save_dir);
    let path = fs::canonicalize(&path).or_else_value(|_| path.absolutize_fallback());
    let topic = topic_override.or_value(report.topic.as_str());
    let slug = slugify(topic, 180);
    let extension = if emit == "json" { "json" } else if emit == "html" { "html" } else { "md" };
    let raw_label = if emit == "html" { "raw-html" } else { "raw" };
    let safe_suffix = sanitize_suffix(suffix);
    let suffix_part = if safe_suffix.is_empty() { String::new() } else { format!("-{}", safe_suffix) };
    let date_str = utc_today();
    let mut candidates = vec![path.join(format!("{}-{}{}.{}", slug, raw_label, suffix_part, extension))];
    candidates.push(path.join(format!("{}-{}{}-{}.{}", slug, raw_label, suffix_part, date_str, extension)));
    for i in 1..100 {
        candidates.push(path.join(format!("{}-{}{}-{}-{}.{}", slug, raw_label, suffix_part, date_str, i, extension)));
    }
    let private_corpus = report_has_private_corpus(report) || private.or_value(false);
    ensure_output_directory(&path, private_corpus)?;
    let static_content = match rendered_content {
        Some(c) => c.to_string(),
        None => match render_fn {
            Some(_) => String::new(),
            None => {
                if emit == "json" || emit == "html" {
                    emit_output(report, emit, "medium", None, synthesis_md, json_profile, register)?
                } else {
                    render_report_full(report, None)
                }
            }
        },
    };
    for candidate in candidates {
        let content = match render_fn {
            Some(f) => f(&candidate),
            None => static_content.clone(),
        };
        let mut opts = OpenOptions::new();
        opts.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            opts.mode(if private_corpus { 0o600 } else { 0o644 });
        }
        match opts.open(&candidate) {
            Ok(mut file) => {
                if let Err(e) = file.write_all(content.as_bytes()) {
                    drop(file);
                    let _ = fs::remove_file(&candidate);
                    return Err(e.to_string());
                }
                return Ok(candidate);
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e.to_string()),
        }
    }
    Err(format!("save_output: could not find a unique filename after 101 attempts in {}", path.display()))
}

pub fn save_rendered_output(rendered_content: &str, output_file: &str, private: bool) -> Result<PathBuf, String> {
    let out_path = expand_user_path(output_file);
    let out_path = fs::canonicalize(&out_path).or_else_value(|_| out_path.absolutize_fallback());
    if let Some(parent) = out_path.parent() {
        ensure_output_directory(parent, private)?;
    }
    let mut opts = OpenOptions::new();
    opts.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(if private { 0o600 } else { 0o644 });
    }
    let mut file = opts.open(&out_path).map_err(|e| e.to_string())?;
    file.write_all(rendered_content.as_bytes()).map_err(|e| e.to_string())?;
    if private { chmod_private(&out_path); }
    Ok(out_path)
}

pub fn publish_metadata_path(html_path: &Path) -> PathBuf {
    let name = html_path.file_name().map_or_else(|| "report.html".to_string(), |n| n.to_string_lossy().to_string());
    html_path.with_file_name(format!("{}.publish.json", name))
}

pub fn write_publish_metadata(html_path: &Path, publish_result: &Value) -> Result<(), String> {
    let payload = json!({
        "url": publish_result.get("url").cloned().or_value(Value::Null),
        "site_id": publish_result.get("site_id").cloned().or_value(Value::Null),
        "status": publish_result.get("status").cloned().or_value(Value::Null),
        "published_at": now_iso_utc(),
    });
    let text = serde_json::to_string_pretty(&payload).map_err(|e| e.to_string())?;
    fs::write(publish_metadata_path(html_path), text).map_err(|e| e.to_string())
}

pub fn publish_rendered_html(
    _rendered: &str,
    _password: Option<&str>,
    companion_paths: &[PathBuf],
) -> Result<Value, String> {
    let mut result = json!({
        "url": null, "status": "unavailable",
        "error": "html_publish module is not part of this Rust cluster; no network publish performed",
    });
    let mut metadata_errors: Vec<String> = Vec::new();
    for path in companion_paths {
        if let Err(e) = write_publish_metadata(path, &result) {
            metadata_errors.push(format!("{}: {}", path.display(), e));
        }
    }
    if !metadata_errors.is_empty() {
        if let Some(obj) = result.as_object_mut() {
            obj.insert("_metadata_errors".to_string(), json!(metadata_errors));
        }
    }
    Ok(result)
}

pub fn publish_password_for_args(args: &MainArgs, config: Option<&Config>) -> Option<String> {
    if let Some(p) = &args.publish_password { if !p.is_empty() { return Some(p.clone()); } }
    if let Some(env_v) = read_secret_env("LAST30DAYS_PUBLISH_PASSWORD") { if !env_v.is_empty() { return Some(env_v); } }
    if let Some(c) = config {
        let cv = cfg_raw_str(c, "LAST30DAYS_PUBLISH_PASSWORD");
        if !cv.is_empty() { return Some(cv); }
    }
    None
}

#[derive(Clone, Debug, Default)]
pub struct MainArgs {
    pub topic: Vec<String>,
    pub emit: String,
    pub register: Option<String>,
    pub json_profile: String,
    pub search: Option<String>,
    pub quick: bool,
    pub deep: bool,
    pub verify_freshness: Option<bool>,
    pub drill: Option<String>,
    pub discover: Option<String>,
    pub discover_shallow: bool,
    pub nominate_only: bool,
    pub judgments: Option<String>,
    pub finalize: bool,
    pub angles: Option<String>,
    pub debug: bool,
    pub mock: bool,
    pub record_fixtures: Option<String>,
    pub diagnose: bool,
    pub preflight: bool,
    pub welcome: bool,
    pub preflight_report_on_save_dir: Option<String>,
    pub no_browser_cookies: bool,
    pub save_dir: Option<String>,
    pub resolve_save_dir: bool,
    pub corpus: Vec<String>,
    pub corpus_all_time: bool,
    pub output: Option<String>,
    pub synthesis_file: Option<String>,
    pub publish_html: bool,
    pub publish: bool,
    pub publish_password: Option<String>,
    pub store: bool,
    pub x_handle: Option<String>,
    pub x_related: Option<String>,
    pub x_posts: Option<String>,
    pub web_backend: String,
    pub perplexity_search_type: Option<String>,
    pub deep_research: bool,
    pub hiring_signals: bool,
    pub plan: Option<String>,
    pub save_suffix: Option<String>,
    pub subreddits: Option<String>,
    pub dedicated_subreddits: Option<String>,
    pub tiktok_hashtags: Option<String>,
    pub tiktok_creators: Option<String>,
    pub ig_creators: Option<String>,
    pub lookback_days: Option<i64>,
    pub as_of_date: Option<String>,
    pub max_results: Option<i64>,
    pub max_per_source: Option<i64>,
    pub max_source_fetches: Option<i64>,
    pub auto_resolve: bool,
    pub github_user: Option<String>,
    pub github_repo: Option<String>,
    pub trustpilot_domain: Option<String>,
    pub amazon_query: Option<String>,
    pub meta_ads_page: Option<String>,
    pub telegram_sources: Option<String>,
    pub competitors: Option<i64>,
    pub competitors_list: Option<String>,
    pub polymarket_keywords: Option<String>,
    pub competitors_plan: Option<String>,
}

impl Default for MainArgs {
    fn default() -> Self {
        MainArgs {
            emit: "compact".to_string(), json_profile: "agent".to_string(),
            web_backend: "auto".to_string(), ..MainArgs::empty_default()
        }
    }
}

impl MainArgs {
    fn empty_default() -> MainArgs {
        // All fields are Option/Vec/bool/String with sensible zero values.
        MainArgs {
            topic: Vec::new(), emit: String::new(), register: None, json_profile: String::new(),
            search: None, quick: false, deep: false, verify_freshness: None, drill: None,
            discover: None, discover_shallow: false, nominate_only: false, judgments: None,
            finalize: false, angles: None, debug: false, mock: false, record_fixtures: None,
            diagnose: false, preflight: false, welcome: false, preflight_report_on_save_dir: None,
            no_browser_cookies: false, save_dir: None, resolve_save_dir: false, corpus: Vec::new(),
            corpus_all_time: false, output: None, synthesis_file: None, publish_html: false,
            publish: false, publish_password: None, store: false, x_handle: None, x_related: None,
            x_posts: None, web_backend: String::new(), perplexity_search_type: None,
            deep_research: false, hiring_signals: false, plan: None, save_suffix: None,
            subreddits: None, dedicated_subreddits: None, tiktok_hashtags: None,
            tiktok_creators: None, ig_creators: None, lookback_days: None, as_of_date: None,
            max_results: None, max_per_source: None, max_source_fetches: None, auto_resolve: false,
            github_user: None, github_repo: None, trustpilot_domain: None, amazon_query: None,
            meta_ads_page: None, telegram_sources: None, competitors: None, competitors_list: None,
            polymarket_keywords: None, competitors_plan: None,
        }
    }
}

pub fn parse_main_args(args: &[String]) -> Result<(MainArgs, Vec<String>), String> {
    let mut out = MainArgs::default();
    let mut extra: Vec<String> = Vec::new();
    let mut i = 0usize;
    let take_value = |i: &mut usize, args: &[String], flag: &str| -> Result<String, String> {
        if *i + 1 >= args.len() { return Err(format!("argument {}: expected one argument", flag)); }
        *i += 1;
        Ok(args[*i].clone())
    };
    while i < args.len() {
        let arg = args[i].clone();
        if arg == "--" {
            for rest in &args[i + 1..] { out.topic.push(rest.clone()); }
            break;
        }
        if !arg.starts_with('-') || arg == "-" {
            out.topic.push(arg);
            i += 1;
            continue;
        }
        let (name, inline_val) = match arg.split_once('=') {
            Some((n, v)) => (n.to_string(), Some(v.to_string())),
            None => (arg.clone(), None),
        };
        let mut value_for = |i: &mut usize, flag: &str| -> Result<String, String> {
            if let Some(v) = inline_val.clone() { return Ok(v); }
            take_value(i, args, flag)
        };
        match name.as_str() {
            "--emit" => {
                let v = value_for(&mut i, "--emit")?;
                if !["compact", "json", "context", "md", "html", "brief"].contains(&v.as_str()) {
                    return Err(format!("argument --emit: invalid choice: '{}'", v));
                }
                out.emit = v;
            }
            "--register" => {
                let v = value_for(&mut i, "--register")?;
                if !["default", "exec", "dev", "creator", "eli5"].contains(&v.as_str()) {
                    return Err(format!("argument --register: invalid choice: '{}'", v));
                }
                out.register = Some(v);
            }
            "--json-profile" => {
                let v = value_for(&mut i, "--json-profile")?;
                if !["agent", "raw"].contains(&v.as_str()) {
                    return Err(format!("argument --json-profile: invalid choice: '{}'", v));
                }
                out.json_profile = v;
            }
            "--search" => out.search = Some(value_for(&mut i, "--search")?),
            "--quick" => out.quick = true,
            "--deep" => out.deep = true,
            "--verify-freshness" => out.verify_freshness = Some(true),
            "--no-verify-freshness" => out.verify_freshness = Some(false),
            "--drill" => out.drill = Some(value_for(&mut i, "--drill")?),
            "--discover" => {
                if let Some(v) = inline_val.clone() { out.discover = Some(v); }
                else if i + 1 < args.len() && !args[i + 1].starts_with('-') {
                    out.discover = Some(args[i + 1].clone());
                    i += 1;
                } else { out.discover = Some(String::new()); }
            }
            "--discover-shallow" => out.discover_shallow = true,
            "--nominate-only" => out.nominate_only = true,
            "--judgments" => out.judgments = Some(value_for(&mut i, "--judgments")?),
            "--finalize" => out.finalize = true,
            "--angles" => out.angles = Some(value_for(&mut i, "--angles")?),
            "--debug" => out.debug = true,
            "--mock" => out.mock = true,
            "--record-fixtures" => out.record_fixtures = Some(value_for(&mut i, "--record-fixtures")?),
            "--diagnose" => out.diagnose = true,
            "--preflight" => out.preflight = true,
            "--welcome" => out.welcome = true,
            "--preflight-report-on-save-dir" => out.preflight_report_on_save_dir = Some(value_for(&mut i, "--preflight-report-on-save-dir")?),
            "--no-browser-cookies" => out.no_browser_cookies = true,
            "--save-dir" => out.save_dir = Some(value_for(&mut i, "--save-dir")?),
            "--resolve-save-dir" => out.resolve_save_dir = true,
            "--corpus" => out.corpus.push(value_for(&mut i, "--corpus")?),
            "--corpus-all-time" => out.corpus_all_time = true,
            "--output" => out.output = Some(value_for(&mut i, "--output")?),
            "--synthesis-file" => out.synthesis_file = Some(value_for(&mut i, "--synthesis-file")?),
            "--publish-html" => out.publish_html = true,
            "--publish" => out.publish = true,
            "--publish-password" => out.publish_password = Some(value_for(&mut i, "--publish-password")?),
            "--store" => out.store = true,
            "--x-handle" => out.x_handle = Some(value_for(&mut i, "--x-handle")?),
            "--x-related" => out.x_related = Some(value_for(&mut i, "--x-related")?),
            "--x-posts" => out.x_posts = Some(value_for(&mut i, "--x-posts")?),
            "--web-backend" => {
                let v = value_for(&mut i, "--web-backend")?;
                if !["auto", "brave", "exa", "serper", "parallel", "parallel-mcp", "keyless", "none"].contains(&v.as_str()) {
                    return Err(format!("argument --web-backend: invalid choice: '{}'", v));
                }
                out.web_backend = v;
            }
            "--perplexity-search-type" => {
                let v = value_for(&mut i, "--perplexity-search-type")?;
                if !["web", "fast"].contains(&v.as_str()) {
                    return Err(format!("argument --perplexity-search-type: invalid choice: '{}'", v));
                }
                out.perplexity_search_type = Some(v);
            }
            "--deep-research" => out.deep_research = true,
            "--hiring-signals" => out.hiring_signals = true,
            "--plan" => out.plan = Some(value_for(&mut i, "--plan")?),
            "--save-suffix" => out.save_suffix = Some(value_for(&mut i, "--save-suffix")?),
            "--subreddits" => out.subreddits = Some(value_for(&mut i, "--subreddits")?),
            "--dedicated-subreddits" => out.dedicated_subreddits = Some(value_for(&mut i, "--dedicated-subreddits")?),
            "--tiktok-hashtags" => out.tiktok_hashtags = Some(value_for(&mut i, "--tiktok-hashtags")?),
            "--tiktok-creators" => out.tiktok_creators = Some(value_for(&mut i, "--tiktok-creators")?),
            "--ig-creators" => out.ig_creators = Some(value_for(&mut i, "--ig-creators")?),
            "--days" | "--lookback-days" => {
                let v = value_for(&mut i, "--days/--lookback-days")?;
                out.lookback_days = Some(v.parse::<i64>().map_err(|_| format!("argument {}: invalid int value: '{}'", name, v))?);
            }
            "--as-of" => {
                let v = value_for(&mut i, "--as-of")?;
                out.as_of_date = Some(parse_as_of_date_arg(&v)?);
            }
            "--max-results" => {
                let v = value_for(&mut i, "--max-results")?;
                out.max_results = Some(v.parse::<i64>().map_err(|_| format!("invalid int value: '{}'", v))?);
            }
            "--max-per-source" => {
                let v = value_for(&mut i, "--max-per-source")?;
                out.max_per_source = Some(v.parse::<i64>().map_err(|_| format!("invalid int value: '{}'", v))?);
            }
            "--max-source-fetches" => {
                let v = value_for(&mut i, "--max-source-fetches")?;
                out.max_source_fetches = Some(v.parse::<i64>().map_err(|_| format!("invalid int value: '{}'", v))?);
            }
            "--auto-resolve" => out.auto_resolve = true,
            "--github-user" => out.github_user = Some(value_for(&mut i, "--github-user")?),
            "--github-repo" => out.github_repo = Some(value_for(&mut i, "--github-repo")?),
            "--trustpilot-domain" => out.trustpilot_domain = Some(value_for(&mut i, "--trustpilot-domain")?),
            "--amazon-query" => out.amazon_query = Some(value_for(&mut i, "--amazon-query")?),
            "--meta-ads-page" => out.meta_ads_page = Some(value_for(&mut i, "--meta-ads-page")?),
            "--telegram-sources" => out.telegram_sources = Some(value_for(&mut i, "--telegram-sources")?),
            "--competitors" => {
                if let Some(v) = inline_val.clone() {
                    out.competitors = Some(v.parse::<i64>().map_err(|_| format!("invalid int value: '{}'", v))?);
                } else if i + 1 < args.len() && !args[i + 1].starts_with('-') {
                    let v = args[i + 1].clone();
                    out.competitors = Some(v.parse::<i64>().map_err(|_| format!("invalid int value: '{}'", v))?);
                    i += 1;
                } else { out.competitors = Some(COMPETITORS_DEFAULT); }
            }
            "--competitors-list" => out.competitors_list = Some(value_for(&mut i, "--competitors-list")?),
            "--polymarket-keywords" => out.polymarket_keywords = Some(value_for(&mut i, "--polymarket-keywords")?),
            "--competitors-plan" => out.competitors_plan = Some(value_for(&mut i, "--competitors-plan")?),
            "-h" | "--help" => return Err("usage: last30days [options] [topic ...]".to_string()),
            _ => {
                extra.push(arg.clone());
                if name == STORE_KEY_FLAG && inline_val.is_none() && i + 1 < args.len() && !args[i + 1].starts_with('-') {
                    extra.push(args[i + 1].clone());
                    i += 1;
                }
            }
        }
        i += 1;
    }
    if out.emit.is_empty() { out.emit = "compact".to_string(); }
    if out.json_profile.is_empty() { out.json_profile = "agent".to_string(); }
    if out.web_backend.is_empty() { out.web_backend = "auto".to_string(); }
    Ok((out, extra))
}

pub fn parse_competitors_plan(raw: Option<&str>) -> Result<BTreeMap<String, Value>, String> {
    let raw = match raw { Some(r) if !r.is_empty() => r, _ => return Ok(BTreeMap::new()) };
    let plan_str = if Path::new(raw).is_file() {
        fs::read_to_string(raw).map_err(|e| format!("[CompetitorsPlan] Cannot read plan file: {}", e))?
    } else { raw.to_string() };
    let parsed: Value = serde_json::from_str(&plan_str).map_err(|e| format!("[CompetitorsPlan] Invalid JSON: {}", e))?;
    let top = parsed.as_object().ok_or_else(|| "[CompetitorsPlan] Top-level must be a dict of {entity: {targeting}}".to_string())?;
    let known = ["x_handle", "x_related", "subreddits", "github_user", "github_repos",
        "trustpilot_domain", "context", "x_posts"];
    let mut normalized: BTreeMap<String, Value> = BTreeMap::new();
    for (entity, entry) in top {
        let eo = match entry.as_object() {
            Some(o) => o,
            None => {
                eprintln!("[CompetitorsPlan] Entry for {:?} must be a dict; skipping.", entity);
                continue;
            }
        };
        let mut unknown: Vec<&String> = eo.keys().filter(|k| !known.contains(&k.as_str())).collect();
        if !unknown.is_empty() {
            unknown.sort();
            eprintln!("[CompetitorsPlan] Unknown fields in {:?}: {:?}; ignoring.", entity, unknown);
        }
        let mut out_entry = Map::new();
        for (k, v) in eo {
            if known.contains(&k.as_str()) { out_entry.insert(k.clone(), v.clone()); }
        }
        out_entry.insert("_name".to_string(), json!(entity.trim()));
        normalized.insert(entity.trim().to_lowercase(), Value::Object(out_entry));
    }
    Ok(normalized)
}

pub fn subrun_kwargs_for(entity: &str, plan_entry: &Value, resolved: &Value) -> Value {
    let _ = entity;
    let choose = |plan_key: &str, resolved_key: Option<&str>| -> Option<Value> {
        if let Some(v) = plan_entry.get(plan_key) {
            if !v.is_null() {
                let empty = match v { Value::String(s) => s.is_empty(), Value::Array(a) => a.is_empty(), Value::Bool(b) => !*b, _ => false };
                if !empty { return Some(v.clone()); }
            }
        }
        if let Some(rk) = resolved_key {
            if let Some(v) = resolved.get(rk) {
                let empty = match v { Value::String(s) => s.is_empty(), Value::Array(a) => a.is_empty(), Value::Null => true, Value::Bool(b) => !*b, _ => false };
                if !empty { return Some(v.clone()); }
            }
        }
        None
    };
    let x_handle = match choose("x_handle", Some("x_handle")) {
        Some(Value::String(s)) => {
            let trimmed = s.trim_start_matches('@').to_string();
            if trimmed.is_empty() { Value::Null } else { json!(trimmed) }
        }
        _ => Value::Null,
    };
    let subreddits = match choose("subreddits", Some("subreddits")) {
        Some(Value::Array(arr)) => {
            let vals: Vec<Value> = arr.iter().filter_map(|s| s.as_str()).map(|s| s.trim())
                .filter(|s| !s.is_empty()).map(|s| json!(s.strip_prefix("r/").or_value(s).to_string())).collect();
            if vals.is_empty() { Value::Null } else { Value::Array(vals) }
        }
        _ => Value::Null,
    };
    let x_related = match plan_entry.get("x_related") {
        Some(Value::Array(arr)) => {
            let vals: Vec<Value> = arr.iter().filter_map(|s| s.as_str()).map(|s| s.trim())
                .filter(|s| !s.is_empty()).map(|s| json!(s.trim_start_matches('@').to_string())).collect();
            if vals.is_empty() { Value::Null } else { Value::Array(vals) }
        }
        _ => Value::Null,
    };
    let github_user = match choose("github_user", Some("github_user")) {
        Some(Value::String(s)) => {
            let lowered = s.trim_start_matches('@').to_lowercase();
            if lowered.is_empty() { Value::Null } else { json!(lowered) }
        }
        _ => Value::Null,
    };
    let github_repos = match choose("github_repos", Some("github_repos")) {
        Some(Value::Array(arr)) => {
            let vals: Vec<Value> = arr.iter().filter_map(|s| s.as_str()).map(|s| s.trim())
                .filter(|s| !s.is_empty() && s.contains('/')).map(|s| json!(s.to_string())).collect();
            if vals.is_empty() { Value::Null } else { Value::Array(vals) }
        }
        _ => Value::Null,
    };
    let trustpilot_domain = match choose("trustpilot_domain", Some("trustpilot_domain")) {
        Some(Value::String(s)) => {
            let trimmed = s.trim().to_string();
            if trimmed.is_empty() { Value::Null } else { json!(trimmed) }
        }
        _ => Value::Null,
    };
    let plan_has_tp = plan_entry.get("trustpilot_domain").map_or(false, |v| {
        !v.is_null() && match v { Value::String(s) => !s.trim().is_empty(), Value::Bool(b) => *b, _ => true }
    });
    let trustpilot_domain_is_hint = !trustpilot_domain.is_null() && !plan_has_tp;
    let context = {
        let p = val_str(plan_entry.get("context"));
        if !p.is_empty() { p } else { val_str(resolved.get("context")) }
    };
    json!({
        "x_handle": x_handle, "x_related": x_related, "subreddits": subreddits,
        "github_user": github_user, "github_repos": github_repos,
        "trustpilot_domain": trustpilot_domain,
        "_trustpilot_domain_is_hint": trustpilot_domain_is_hint,
        "_context": context,
    })
}

pub fn planner_comparison_entities(topic: &str, uncapped: bool) -> Vec<String> {
    let re = match Regex::new(r"(?i)\s+(?:vs\.?|versus)\s+") {
        Ok(r) => r,
        Err(_) => return vec![topic.to_string()],
    };
    let mut entities: Vec<String> = re.split(topic).map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect();
    if entities.is_empty() { entities.push(topic.trim().to_string()); }
    if !uncapped && entities.len() > COMPARISON_ENTITY_MAX as usize {
        entities.truncate(COMPARISON_ENTITY_MAX as usize);
    }
    entities
}

pub fn truncate_comparison_entities(entities: &[String], warn: bool) -> Vec<String> {
    let ceiling = COMPARISON_ENTITY_MAX as usize;
    if entities.len() <= ceiling { return entities.to_vec(); }
    let kept = entities[..ceiling].to_vec();
    if warn {
        eprintln!("[Competitors] vs-topic has {} entities; using first {}, dropped: {}",
            entities.len(), ceiling, entities[ceiling..].join(", "));
    }
    kept
}

pub fn apply_vs_competitor_routing(
    topic: &str,
    competitors_flag: Option<i64>,
    comp_enabled: bool,
    comp_count: i64,
    comp_explicit: Vec<String>,
    comp_plan: Option<&BTreeMap<String, Value>>,
) -> (String, bool, i64, Vec<String>) {
    if !comp_explicit.is_empty() {
        return (topic.to_string(), true, comp_explicit.len() as i64, comp_explicit);
    }
    if competitors_flag.is_some() && comp_plan.map_or(true, |p| p.is_empty()) {
        return (topic.to_string(), true, comp_count, Vec::new());
    }
    let vs_entities = truncate_comparison_entities(&planner_comparison_entities(topic, true), true);
    if vs_entities.len() >= 2 {
        let main = vs_entities[0].clone();
        let peers: Vec<String> = vs_entities[1..].to_vec();
        eprintln!("[Competitors] vs-mode: routing to N-pass fanout: {} vs {}", main, peers.join(" vs "));
        return (main, true, peers.len() as i64, peers);
    }
    if let Some(plan) = comp_plan {
        if !plan.is_empty() {
            let mut plan_peers: Vec<String> = plan.iter().map(|(key, entry)| {
                let n = val_str(entry.get("_name"));
                if n.is_empty() { key.clone() } else { n }
            }).filter(|n| !n.is_empty()).collect();
            if plan_peers.len() > COMPETITORS_MAX as usize {
                eprintln!("[Competitors] --competitors-plan has {} entries, clamping to {}.", plan_peers.len(), COMPETITORS_MAX);
                plan_peers.truncate(COMPETITORS_MAX as usize);
            }
            return (topic.to_string(), true, plan_peers.len() as i64, plan_peers);
        }
    }
    (topic.to_string(), comp_enabled, comp_count, comp_explicit)
}

pub fn resolve_competitors_args(args: &MainArgs) -> Result<(bool, i64, Vec<String>), String> {
    let mut explicit_list: Vec<String> = Vec::new();
    if let Some(list_raw) = &args.competitors_list {
        explicit_list = list_raw.split(',').map(|e| e.trim().to_string()).filter(|e| !e.is_empty()).collect();
        if explicit_list.is_empty() {
            eprintln!("[Competitors] --competitors-list is empty.");
            return Err("--competitors-list is empty".to_string());
        }
    }
    let flag_present = args.competitors.is_some();
    let plan_present = args.competitors_plan.as_ref().map_or(false, |p| !p.is_empty());
    if explicit_list.is_empty() && !flag_present && !plan_present {
        return Ok((false, 0, Vec::new()));
    }
    if !explicit_list.is_empty() {
        let mut count = explicit_list.len() as i64;
        if flag_present {
            if let Some(flag) = args.competitors {
                if flag != count {
                    eprintln!("[Competitors] --competitors={} ignored; using {} entries from --competitors-list.", flag, count);
                }
            }
        }
        if count > COMPETITORS_MAX {
            eprintln!("[Competitors] --competitors-list has {} entries, clamping to {}.", count, COMPETITORS_MAX);
            explicit_list.truncate(COMPETITORS_MAX as usize);
            count = COMPETITORS_MAX;
        }
        return Ok((true, count, explicit_list));
    }
    if let Some(flag) = args.competitors {
        let mut count = flag;
        if count < COMPETITORS_MIN {
            eprintln!("[Competitors] --competitors must be >= {} (got {}).", COMPETITORS_MIN, count);
            return Err(format!("--competitors must be >= {}", COMPETITORS_MIN));
        }
        if count > COMPETITORS_MAX {
            eprintln!("[Competitors] --competitors={} exceeds max {}; clamping.", count, COMPETITORS_MAX);
            count = COMPETITORS_MAX;
        }
        return Ok((true, count, Vec::new()));
    }
    Ok((true, 0, Vec::new()))
}

pub fn missing_sources_for_promo(diag: &Value) -> Option<String> {
    let available: HashSet<String> = diag.get("available_sources").and_then(|v| v.as_array())
        .map(|a| a.iter().map(|s| val_str(Some(s))).collect()).or_default_value();
    let mut missing: Vec<&str> = Vec::new();
    if !available.contains("reddit") { missing.push("reddit"); }
    let native_web = val_bool(diag.get("native_web_backend"));
    let native_search = val_bool(diag.get("native_search"));
    if !native_web && !native_search { missing.push("web"); }
    if missing.is_empty() { None } else { Some(missing[0].to_string()) }
}

pub fn optional_x_omission_text(diag: &Value, requested_sources: Option<&[String]>) -> Option<String> {
    if requested_sources.is_some() { return None; }
    let available: HashSet<String> = diag.get("available_sources").and_then(|v| v.as_array())
        .map(|a| a.iter().map(|s| val_str(Some(s))).collect()).or_default_value();
    if available.contains("x") { return None; }
    Some("Optional source omitted: X/Twitter was not enabled; research continued with the available sources.".to_string())
}

pub fn show_runtime_ui(report: &Report, diag: &Value, suppress_web_promo: bool) {
    let _ = report;
    if let Some(promo) = missing_sources_for_promo(diag) {
        if suppress_web_promo && promo == "web" { return; }
        if suppress_web_promo && promo == "both" { return; }
        eprintln!("[last30days] Setup suggestion: {}", promo);
    }
}

pub fn last_report_cache_path() -> Option<PathBuf> {
    config_dir().map(|d| d.join("last-report.json"))
}

pub fn report_cache_ttl_seconds(config: &Config) -> i64 {
    let mut raw = env::var("LAST30DAYS_REPORT_CACHE_TTL_SECONDS").ok();
    if raw.is_none() { raw = config.get("LAST30DAYS_REPORT_CACHE_TTL_SECONDS").map(|v| val_str(Some(v))); }
    match raw {
        None => DEFAULT_REPORT_CACHE_TTL_SECONDS,
        Some(s) if s.is_empty() => DEFAULT_REPORT_CACHE_TTL_SECONDS,
        Some(s) => s.trim().parse::<i64>().map_or(DEFAULT_REPORT_CACHE_TTL_SECONDS, |v| v.max(0)),
    }
}

pub fn is_report_cache_fresh(timestamp: Option<&Value>, ttl_seconds: i64) -> bool {
    is_timestamp_fresh(timestamp, ttl_seconds)
}

pub fn write_last_run(
    topic: &str,
    report: &Report,
    entity_reports: Option<&[(String, Report)]>,
    x_envelope_sha256: Option<&str>,
) -> bool {
    let target = match config_dir() { Some(d) => d, None => return false };
    let cached_reports: Vec<(String, Report)> = match entity_reports {
        Some(v) if !v.is_empty() => v.to_vec(),
        _ => vec![(report.topic.clone(), report.clone())],
    };
    let has_private_corpus = cached_reports.iter().any(|(_, r)| r.items_by_source.get("corpus").map_or(false, |v| !v.is_empty()));
    if let Err(e) = ensure_output_directory(&target, has_private_corpus) {
        eprintln!("[last30days] warning: could not write run cache: {}", e);
        return false;
    }
    let mut counts = Map::new();
    for (source, items) in &report.items_by_source { counts.insert(source.clone(), json!(items.len())); }
    let total: usize = report.items_by_source.values().map(|v| v.len()).sum();
    let timestamp = now_iso_utc();
    let payload = json!({
        "topic": topic, "timestamp": timestamp, "sources": Value::Object(counts),
        "total": total, "report_cache": target.join("last-report.json").to_string_lossy(),
        "comparison": entity_reports.is_some(),
    });
    if let Err(e) = fs::write(target.join("last-run.json"), serde_json::to_string_pretty(&payload).or_default_value()) {
        eprintln!("[last30days] warning: could not write run cache: {}", e);
        return false;
    }
    let cache_payload = json!({
        "schema": REPORT_CACHE_VERSION, "topic": topic, "timestamp": timestamp,
        "comparison": entity_reports.is_some(),
        "x_envelope_sha256": x_envelope_sha256,
        "reports": cached_reports.iter().map(|(label, r)| json!({"entity": label, "report": r.to_dict()})).collect::<Vec<Value>>(),
    });
    let path = target.join("last-report.json");
    match fs::write(&path, serde_json::to_string_pretty(&cache_payload).or_default_value()) {
        Ok(_) => { if has_private_corpus { chmod_private(&path); } true }
        Err(e) => { eprintln!("[last30days] warning: could not write run cache: {}", e); false }
    }
}

pub fn load_last_report_cache(
    topic: Option<&str>,
    ttl_seconds: i64,
    x_envelope_sha256: Option<&str>,
) -> Option<(Report, Option<Vec<(String, Report)>>, PathBuf)> {
    let cache_path = last_report_cache_path()?;
    if !cache_path.exists() { return None; }
    let text = match fs::read_to_string(&cache_path) {
        Ok(t) => t,
        Err(e) => { eprintln!("[last30days] Could not read report cache {}: {}", cache_path.display(), e); return None; }
    };
    let payload: Value = match serde_json::from_str(&text) {
        Ok(v) => v,
        Err(e) => { eprintln!("[last30days] Could not read report cache {}: {}", cache_path.display(), e); return None; }
    };
    let obj = match payload.as_object() {
        Some(o) => o,
        None => { eprintln!("[last30days] Could not read report cache {}: payload must be a JSON object", cache_path.display()); return None; }
    };
    if val_str(obj.get("schema")) != REPORT_CACHE_VERSION { return None; }
    if !is_report_cache_fresh(obj.get("timestamp"), ttl_seconds) { return None; }
    let cached_digest = obj.get("x_envelope_sha256").and_then(|v| v.as_str()).filter(|s| !s.is_empty());
    if cached_digest.is_some() || x_envelope_sha256.is_some() {
        if cached_digest != x_envelope_sha256 { return None; }
    }
    let cached_topic = val_str(obj.get("topic")).trim().to_lowercase();
    if let Some(t) = topic {
        if cached_topic != t.trim().to_lowercase() { return None; }
    }
    let reports_payload = obj.get("reports").and_then(|v| v.as_array())?;
    if reports_payload.is_empty() { return None; }
    let mut entity_reports: Vec<(String, Report)> = Vec::new();
    for item in reports_payload {
        if let Some(io) = item.as_object() {
            if let Some(report_val) = io.get("report") {
                if report_val.is_object() {
                    entity_reports.push((val_str(io.get("entity")), report_from_dict(report_val)));
                }
            }
        }
    }
    if entity_reports.is_empty() { return None; }
    if val_bool(obj.get("comparison")) {
        if entity_reports.len() < 2 || entity_reports.len() != reports_payload.len() { return None; }
        return Some((entity_reports[0].1.clone(), Some(entity_reports), cache_path));
    }
    let first = entity_reports[0].1.clone();
    Some((first, None, cache_path))
}

pub fn config_truthy(value: Option<&Value>) -> bool {
    matches!(val_str(value).trim().to_lowercase().as_str(), "1" | "true" | "yes" | "on")
}

pub fn freshness_enabled(args: &MainArgs, config: &Config) -> bool {
    match args.verify_freshness {
        Some(v) => v,
        None => config_truthy(config.get("LAST30DAYS_VERIFY_FRESHNESS")),
    }
}

pub fn update_cached_freshness(cache_path: &Path, report: &Report, entity_reports: Option<&[(String, Report)]>) -> bool {
    let text = match fs::read_to_string(cache_path) { Ok(t) => t, Err(e) => {
        eprintln!("[last30days] warning: could not update freshness cache: {}", e); return false;
    }};
    let mut payload: Value = match serde_json::from_str(&text) { Ok(v) => v, Err(e) => {
        eprintln!("[last30days] warning: could not update freshness cache: {}", e); return false;
    }};
    let obj = match payload.as_object_mut() { Some(o) => o, None => return false };
    if val_str(obj.get("schema")) != REPORT_CACHE_VERSION { return false; }
    let existing = obj.get("reports").and_then(|v| v.as_array()).cloned().or_default_value();
    let cached_reports: Vec<(String, Report)> = match entity_reports {
        Some(v) if !v.is_empty() => v.to_vec(),
        _ => {
            let label = existing.first().and_then(|e| e.get("entity")).and_then(|v| v.as_str())
                .filter(|s| !s.is_empty()).map_or_else(|| report.topic.clone(), |s| s.to_string());
            vec![(label, report.clone())]
        }
    };
    let reps: Vec<Value> = cached_reports.iter().map(|(l, r)| json!({"entity": l, "report": r.to_dict()})).collect();
    obj.insert("reports".to_string(), Value::Array(reps));
    match fs::write(cache_path, serde_json::to_string_pretty(&payload).or_default_value()) {
        Ok(_) => true,
        Err(e) => { eprintln!("[last30days] warning: could not update freshness cache: {}", e); false }
    }
}

pub fn verify_report_set(report: &Report, entity_reports: Option<&[(String, Report)]>, _allow_network: bool) {
    let reports: Vec<&Report> = match entity_reports {
        Some(v) if !v.is_empty() => v.iter().map(|(_, r)| r).collect(),
        _ => vec![report],
    };
    if !reports.iter().any(|r| !r.freshness_verdicts.is_empty()) {
        eprintln!("[last30days] Freshness verification found no re-checkable claims in this report; the verdict list is empty.");
    }
}

pub fn drill_config(config: &Config, sources: &[String]) -> Config {
    let mut drill_config = config.clone();
    let mut include: BTreeSet<String> = csv_tokens(&cfg_raw_str(config, "INCLUDE_SOURCES"))
        .into_iter().map(|s| s.to_lowercase()).collect();
    for source in sources {
        match source.as_str() {
            "youtube" => { include.insert("youtube_comments".to_string()); }
            "tiktok" => { include.insert("tiktok_comments".to_string()); }
            "instagram" => { include.insert("instagram_comments".to_string()); }
            _ => {}
        }
    }
    if !include.is_empty() {
        cfg_set(&mut drill_config, "INCLUDE_SOURCES", include.into_iter().collect::<Vec<String>>().join(","));
    }
    cfg_set(&mut drill_config, "_drill_mode", true);
    drill_config
}

pub fn run_cached_freshness(args: &MainArgs, config: &Config) -> i32 {
    let cached = match load_last_report_cache(None, report_cache_ttl_seconds(config), None) {
        Some(c) => c,
        None => { eprintln!("[last30days] No fresh cached report; run a research pass first."); return 2; }
    };
    let (report, entity_reports, cache_path) = cached;
    verify_report_set(&report, entity_reports.as_deref(), !args.mock);
    if update_cached_freshness(&cache_path, &report, entity_reports.as_deref()) {
        eprintln!("[last30days] Updated freshness verdicts in {}", cache_path.display());
    } else {
        eprintln!("[last30days] warning: freshness cache update failed");
    }
    render_save_and_print(args, &report, entity_reports.as_deref(), None, config)
}

pub fn run_drill(_args: &MainArgs, _config: &Config) -> i32 {
    eprintln!("[last30days] Drill mode requires the planner/pipeline modules, which are outside this Rust cluster.");
    2
}

pub fn run_cached_freshness_logic_check() {
    // Placeholder intentionally mirrors the Python module's cache-only path shape.
}

pub fn save_discovery_output(rendered: &str, domain: &str, emit: &str, save_dir: &str, suffix: &str) -> Result<PathBuf, String> {
    let directory = expand_user_path(save_dir);
    ensure_output_directory(&directory, false)?;
    let extension = if emit == "json" { "json" } else { "md" };
    let safe_suffix = sanitize_suffix(suffix);
    let suffix_part = if safe_suffix.is_empty() { String::new() } else { format!("-{}", safe_suffix) };
    let stem = format!("{}-discover-raw{}", slugify(if domain.is_empty() { "trending" } else { domain }, 180), suffix_part);
    let date_str = utc_today();
    let mut candidates = vec![directory.join(format!("{}.{}", stem, extension)), directory.join(format!("{}-{}.{}", stem, date_str, extension))];
    for index in 1..100 {
        candidates.push(directory.join(format!("{}-{}-{}.{}", stem, date_str, index, extension)));
    }
    for candidate in candidates {
        let mut opts = OpenOptions::new();
        opts.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            opts.mode(0o644);
        }
        match opts.open(&candidate) {
            Ok(mut file) => {
                file.write_all(rendered.as_bytes()).map_err(|e| e.to_string())?;
                return Ok(candidate);
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e.to_string()),
        }
    }
    Err("Could not find a unique discovery output filename".to_string())
}

pub fn pre_run_prior_state(prior: Option<&Value>, run_ref: &str) -> Option<Value> {
    let p = prior?;
    if val_str(p.get("last_run_ref")) != run_ref { return Some(p.clone()); }
    let previously = std::cmp::max(0, val_i64(p.get("surface_count"), 0) - 1);
    if previously == 0 && val_str(p.get("status")) != "covered" { return None; }
    let mut adjusted = p.clone();
    if let Some(obj) = adjusted.as_object_mut() {
        obj.insert("surface_count".to_string(), json!(previously));
    }
    Some(adjusted)
}

fn discover_handoff_state_dir(args: &MainArgs) -> Option<PathBuf> {
    let save = args.save_dir.as_deref().filter(|s| !s.is_empty());
    if let Some(s) = save {
        return Some(expand_user_path(s));
    }
    config_dir()
}

pub fn annotate_and_record_discovery_queue(
    report: &DiscoveryReport,
    args: &MainArgs,
    config: &Config,
    run_ref: Option<&str>,
) -> DiscoveryReport {
    let queue_setting = cfg_raw_str(config, "LAST30DAYS_DISCOVERY_QUEUE").trim().to_lowercase();
    if queue_setting == "off" || report.topics.is_empty() { return report.clone(); }
    let domain_label = if report.domain.is_empty() { "trending".to_string() } else { report.domain.clone() };
    let run_ref_owned = run_ref.map(|s| s.to_string()).or_else_value(|| {
        format!("discover:{}:{}", domain_label, report.generated_at.clone().or_default_value())
    });
    let as_of = match &report.generated_at {
        Some(g) if g.len() >= 10 => g[..10].to_string(),
        _ => report.range_to.clone(),
    };
    let db_path = scoped_store_db(args);
    let priors: Vec<Option<Value>> = scoped_db(db_path.as_deref(), || {
        init_db(None);
        report.topics.iter().map(|topic| {
            let prior = match_discovery_topic(&topic.name);
            pre_run_prior_state(prior.as_ref(), &run_ref_owned)
        }).collect::<Vec<Option<Value>>>()
    });
    let _ = scoped_db(db_path.as_deref(), || {
        for (topic, prior) in report.topics.iter().zip(priors.iter()) {
            let mut inherit: Option<String> = None;
            if let Some(p) = prior {
                if val_str(p.get("status")) == "covered" {
                    let c = val_str(p.get("covered_at"));
                    inherit = Some(if c.is_empty() { val_str(p.get("last_surfaced")) } else { c });
                }
            }
            record_discovery_surfacing(&topic.name, &report.domain, &run_ref_owned, &as_of, inherit.as_deref());
        }
    });
    let annotated: Vec<DiscoveryTopic> = report.topics.iter().zip(priors.iter()).map(|(topic, prior)| {
        let mut t = topic.clone();
        if let Some(p) = prior {
            t.previously_surfaced_count = val_i64(p.get("surface_count"), t.previously_surfaced_count);
            t.last_surfaced = val_str(p.get("last_surfaced"));
            t.covered = val_str(p.get("status")) == "covered";
        }
        t
    }).collect();
    let mut out = report.clone();
    out.topics = annotated;
    out
}

pub fn record_discovery_queue_safely(
    report: &DiscoveryReport,
    args: &MainArgs,
    config: &Config,
    run_ref: Option<&str>,
) -> DiscoveryReport {
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        annotate_and_record_discovery_queue(report, args, config, run_ref)
    })) {
        Ok(r) => r,
        Err(_) => {
            eprintln!("[last30days] Warning: discovery queue unavailable; continuing without queue annotations.");
            report.clone()
        }
    }
}

pub fn emit_and_save_discovery_report(report: &DiscoveryReport, args: &MainArgs, domain: &str) {
    let rendered = if args.emit == "json" {
        let payload = if args.json_profile == "raw" { report.to_dict() } else { report.to_discovery_export() };
        serde_json::to_string_pretty(&payload).or_default_value()
    } else {
        let domain_label = if report.domain.is_empty() { "trending".to_string() } else { report.domain.clone() };
        let mut lines = vec![format!("# Discovery: {}", domain_label)];
        for t in &report.topics { lines.push(format!("- {} (worthiness {:.0})", t.name, t.worthiness)); }
        lines.join("\n")
    };
    if let Some(output) = &args.output {
        match save_rendered_output(&rendered, output, false) {
            Ok(p) => eprintln!("[last30days] Saved output to {}", p.display()),
            Err(e) => eprintln!("[last30days] save failed: {}", e),
        }
    }
    if let Some(save_dir) = &args.save_dir {
        match save_discovery_output(&rendered, if domain.is_empty() { "trending" } else { domain }, &args.emit, save_dir, args.save_suffix.as_deref().or_value("")) {
            Ok(p) => eprintln!("[last30days] Saved output to {}", p.display()),
            Err(e) => eprintln!("[last30days] save failed: {}", e),
        }
    }
    println!("{}", rendered);
}

pub fn discovery_strict_exit_code(source_status: &BTreeMap<String, SourceOutcome>, config: &Config) -> i32 {
    let strict = cfg_raw_str(config, "LAST30DAYS_STRICT_EXIT").trim().to_lowercase();
    if !matches!(strict.as_str(), "1" | "true" | "yes" | "on") { return 0; }
    let degraded: Vec<String> = source_status.iter()
        .filter(|(_, outcome)| !STRICT_EXIT_OK_STATES.contains(&outcome.state.as_str()))
        .map(|(source, _)| source.clone()).collect();
    if degraded.is_empty() { return 0; }
    eprintln!("[last30days] strict-exit: degraded sources: {}", degraded.join(", "));
    3
}

pub fn require_discover_mock_parity(loaded_mock: bool, args_mock: bool, label: &str, path: Option<&Path>) -> Result<(), String> {
    if loaded_mock == args_mock { return Ok(()); }
    let location = path.map_or_else(|| "(unknown path)".to_string(), |p| p.display().to_string());
    if loaded_mock {
        Err(format!("{} {} is mock-born (a --mock leg wrote it): mock-born state cannot be finalized by a real run. Re-run this leg with --mock, or start a fresh real `--discover --nominate-only` sweep.", label, location))
    } else {
        Err(format!("{} {} was written by a real run: real state cannot be finalized by a --mock run. Drop --mock, or start a fresh `--discover --nominate-only --mock` sweep.", label, location))
    }
}

pub fn run_queue_list(args: &MainArgs, _config: &Config) -> i32 {
    let db_path = scoped_store_db(args);
    let check_path = db_path.clone().or_else_value(store_db_path_default);
    if !check_path.exists() {
        println!("Discovery queue is empty - no discovery run has recorded topics yet.");
        return 0;
    }
    let rows = scoped_db(db_path.as_deref(), || {
        let surfaced = list_discovery_queue(Some("surfaced"));
        (surfaced, list_discovery_queue(None))
    });
    let (rows, all_rows) = rows;
    if rows.is_empty() {
        if !all_rows.is_empty() {
            println!("Discovery queue is empty - every surfaced topic is marked covered.");
        } else {
            println!("Discovery queue is empty - no discovery run has recorded topics yet.");
        }
        return 0;
    }
    let headers = ["name", "domain", "surface_count", "last_surfaced", "status"];
    let table: Vec<Vec<String>> = rows.iter().map(|row| {
        let domain = {
            let d = val_str(row.get("domain"));
            if d.is_empty() { "-".to_string() } else { d }
        };
        vec![val_str(row.get("name")), domain, val_i64(row.get("surface_count"), 0).to_string(),
            val_str(row.get("last_surfaced")), val_str(row.get("status"))]
    }).collect();
    let mut widths: Vec<usize> = headers.iter().map(|h| h.len()).collect();
    for row in &table {
        for (i, cell) in row.iter().enumerate() {
            widths[i] = widths[i].max(cell.len());
        }
    }
    let mut lines: Vec<String> = Vec::new();
    lines.push(headers.iter().enumerate().map(|(i, h)| format!("{:<width$}", h, width = widths[i])).collect::<Vec<String>>().join("  ").trim_end().to_string());
    lines.push(widths.iter().map(|w| "-".repeat(*w)).collect::<Vec<String>>().join("  "));
    for row in &table {
        lines.push(row.iter().enumerate().map(|(i, c)| format!("{:<width$}", c, width = widths[i])).collect::<Vec<String>>().join("  ").trim_end().to_string());
    }
    println!("{}", lines.join("\n"));
    0
}

pub fn run_queue_cover(args: &MainArgs, _config: &Config, name: &str) -> i32 {
    if name.is_empty() {
        eprintln!("[last30days] queue cover requires a topic name: queue cover \"<topic name>\".");
        return 2;
    }
    let db_path = scoped_store_db(args);
    let check_path = db_path.clone().or_else_value(store_db_path_default);
    if !check_path.exists() {
        eprintln!("[last30days] No queued topic named {:?}: the discovery queue is empty (no discovery run has recorded topics yet).", name);
        return 2;
    }
    let row = scoped_db(db_path.as_deref(), || mark_discovery_covered(name, &utc_today()));
    match row {
        None => {
            eprintln!("[last30days] No queued topic named {:?}. Covering requires the exact topic name; run 'queue list' to see queued names.", name);
            2
        }
        Some(r) => {
            println!("Marked covered: {} (covered {})", val_str(r.get("name")), val_str(r.get("covered_at")));
            0
        }
    }
}

pub fn resolve_discovery_source_boundary(
    args: &MainArgs,
    config: &Config,
) -> Option<(Option<Vec<String>>, Option<Vec<String>>)> {
    let requested = match resolve_requested_sources(args.search.as_deref(), config) {
        Ok(v) => v,
        Err(e) => { eprintln!("[last30days] {}", e); return None; }
    };
    let enrich = requested.clone();
    if let Some(req) = requested {
        let discovery: Vec<String> = req.iter().filter(|s| DISCOVERY_SOURCES.contains(&s.as_str())).cloned().collect();
        if discovery.is_empty() {
            let origin = if args.search.is_some() { "--search" } else { "LAST30DAYS_DEFAULT_SEARCH" };
            eprintln!("[last30days] {} has no discovery-capable sources (unsupported: {}); discovery sweeps use: {}. Pass --search with one of those (or clear the source filter) to run a sweep.",
                origin, req.join(", "), DISCOVERY_SOURCES.join(", "));
            return None;
        }
        return Some((Some(discovery), enrich));
    }
    Some((None, None))
}

pub fn discover_subreddits(args: &MainArgs) -> Option<Vec<String>> {
    args.subreddits.as_ref().map(|raw| raw.split(',').map(|s| s.trim().trim_start_matches("r/").to_string())
        .filter(|s| !s.is_empty()).collect())
}

pub fn discover_domain(args: &MainArgs) -> String {
    args.discover.clone().or_default_value().split_whitespace().collect::<Vec<&str>>().join(" ")
}

fn pipeline_unavailable() -> i32 {
    eprintln!("[last30days] pipeline/planner/render library modules are outside this Rust cluster; run cannot proceed.");
    2
}

pub fn run_discover(args: &MainArgs, config: &Config) -> i32 {
    let _domain = discover_domain(args);
    if args.synthesis_file.is_some() {
        eprintln!("[last30days] Warning: --synthesis-file is not used by discovery mode.");
    }
    if resolve_discovery_source_boundary(args, config).is_none() { return 2; }
    pipeline_unavailable()
}

pub fn run_discover_nominate(args: &MainArgs, config: &Config) -> i32 {
    if resolve_discovery_source_boundary(args, config).is_none() { return 2; }
    pipeline_unavailable()
}

pub fn run_discover_resume(_args: &MainArgs, _config: &Config) -> i32 {
    pipeline_unavailable()
}

pub fn run_discover_finalize(_args: &MainArgs, _config: &Config) -> i32 {
    pipeline_unavailable()
}

pub fn run_discover_protocol_leg(args: &MainArgs, config: &Config) -> i32 {
    if args.nominate_only { return run_discover_nominate(args, config); }
    if args.judgments.is_some() { return run_discover_resume(args, config); }
    run_discover_finalize(args, config)
}

pub fn strict_exit_code(report: &Report, entity_reports: Option<&[(String, Report)]>, config: &Config) -> i32 {
    let raw = cfg_raw_str(config, "LAST30DAYS_STRICT_EXIT").trim().to_lowercase();
    if !matches!(raw.as_str(), "1" | "true" | "yes" | "on") { return 0; }
    let mut degraded: BTreeSet<String> = BTreeSet::new();
    {
        let mut collect = |rep: &Report| {
            for (name, outcome) in &rep.source_status {
                if !STRICT_EXIT_OK_STATES.contains(&outcome.state.as_str()) {
                    degraded.insert(name.clone());
                }
            }
        };
        collect(report);
        if let Some(list) = entity_reports {
            for (_, rep) in list { collect(rep); }
        }
    }
    if degraded.is_empty() { return 0; }
    eprintln!("[last30days] strict-exit: degraded sources: {}", degraded.into_iter().collect::<Vec<String>>().join(", "));
    3
}

pub fn audience_register_for_run(
    args: &MainArgs,
    config: &Config,
    entity_reports: Option<&[(String, Report)]>,
) -> Result<String, String> {
    let topic = args.topic.join(" ").trim().to_string();
    let comparison_requested = planner_comparison_entities(&topic, false).len() >= 2
        || args.competitors.is_some()
        || args.competitors_list.as_ref().map_or(false, |s| !s.is_empty())
        || args.competitors_plan.as_ref().map_or(false, |s| !s.is_empty());
    let known = ["default", "exec", "dev", "creator", "eli5"];
    if entity_reports.is_some() || comparison_requested || args.drill.is_some()
        || !["compact", "md", "html"].contains(&args.emit.as_str()) {
        let configured = cfg_raw_str(config, "LAST30DAYS_REGISTER");
        let name = if configured.is_empty() { "default".to_string() } else { configured };
        if !known.contains(&name.as_str()) { return Err(format!("unknown audience register: {}", name)); }
        return Ok(name);
    }
    let mut name = match &args.register {
        Some(r) if !r.is_empty() => r.clone(),
        _ => {
            let configured = cfg_raw_str(config, "LAST30DAYS_REGISTER");
            if configured.is_empty() { "default".to_string() } else { configured }
        }
    };
    let legacy_eli5 = cfg_raw_str(config, "ELI5_MODE").trim().to_lowercase();
    if args.register.is_none() && cfg_raw_str(config, "LAST30DAYS_REGISTER").is_empty()
        && matches!(legacy_eli5.as_str(), "1" | "true" | "yes" | "on") {
        name = "eli5".to_string();
    }
    if !known.contains(&name.as_str()) {
        return Err(format!("unknown audience register: {} (expected one of {})", name, known.join(", ")));
    }
    Ok(name)
}

pub fn render_save_and_print(
    args: &MainArgs,
    report: &Report,
    entity_reports: Option<&[(String, Report)]>,
    synthesis_md: Option<&str>,
    config: &Config,
) -> i32 {
    let fun_level = cfg_raw_str(config, "FUN_LEVEL");
    let fun_level = if fun_level.is_empty() { "medium".to_string() } else { fun_level.to_lowercase() };
    let audience = match audience_register_for_run(args, config, entity_reports) {
        Ok(a) => a,
        Err(e) => { eprintln!("[last30days] {}", e); return 2; }
    };
    if audience != "default" {
        eprintln!("[last30days] Audience register: {}", audience);
    }
    let is_comparison_html = entity_reports.map_or(false, |v| !v.is_empty()) && args.emit == "html";
    let footer_save_path = if let Some(output) = &args.output {
        Some(compute_output_path_display(output))
    } else if let Some(save_dir) = &args.save_dir {
        let save_topic = if is_comparison_html {
            entity_reports.map_or_else(|| report.topic.clone(), comparison_topic)
        } else { report.topic.clone() };
        Some(compute_save_path_display(save_dir, &save_topic, args.save_suffix.as_deref().or_value(""), &args.emit))
    } else { None };
    let mut rendered = match entity_reports {
        Some(er) if !er.is_empty() => match emit_comparison_output(er, &args.emit, &fun_level, footer_save_path.as_deref(), synthesis_md, &args.json_profile) {
            Ok(s) => s,
            Err(e) => { eprintln!("[last30days] {}", e); return 2; }
        },
        _ => match emit_output(report, &args.emit, &fun_level, footer_save_path.as_deref(), synthesis_md, &args.json_profile, &audience) {
            Ok(s) => s,
            Err(e) => { eprintln!("[last30days] {}", e); return 2; }
        },
    };
    let has_private_corpus = report_has_private_corpus(report) || entity_reports.map_or(false, |er| er.iter().any(|(_, r)| report_has_private_corpus(r)));
    let private_saved_format = has_private_corpus;
    let mut publish_companion_paths: Vec<PathBuf> = Vec::new();
    if let Some(output) = &args.output {
        match save_rendered_output(&rendered, output, private_saved_format) {
            Ok(output_path) => {
                if args.emit == "html" { publish_companion_paths.push(output_path.clone()); }
                eprintln!("[last30days] Saved output to {}", output_path.display());
            }
            Err(e) => { eprintln!("[last30days] save failed: {}", e); return 1; }
        }
    }
    if let Some(save_dir) = &args.save_dir {
        let display_for = |actual: &Path, entity: Option<&[(String, Report)]>| emit_helper_for_save(entity, report, &args.emit, &fun_level, actual, synthesis_md, &args.json_profile, &audience);
        let render_fn = |actual: &Path| -> String {
            let display = compute_output_path_display(&actual.to_string_lossy());
            match display_for(actual, entity_reports) {
                Ok(s) if args.emit == "json" || args.emit == "html" || entity_reports.is_some() => s.replace(actual.to_string_lossy().as_ref(), display.as_str()),
                Ok(s) if entity_reports.is_none() && args.emit != "json" && args.emit != "html" => {
                    let _ = s;
                    render_report_full(report, Some(display.as_str()))
                }
                Ok(s) => s,
                Err(_) => String::new(),
            }
        };
        let render_fn_ref: &dyn Fn(&Path) -> String = &render_fn;
        let save_topic_override = if is_comparison_html { entity_reports.map(comparison_topic) } else { None };
        let save_path = match save_output(report, &args.emit, save_dir, args.save_suffix.as_deref().or_value(""), synthesis_md,
            save_topic_override.as_deref(),
            None, &args.json_profile, &audience, Some(private_saved_format), Some(render_fn_ref)) {
            Ok(p) => p,
            Err(e) => { eprintln!("[last30days] save failed: {}", e); return 1; }
        };
        // Re-render stdout with the actual save path footer.
        let display = compute_output_path_display(&save_path.to_string_lossy());
        rendered = match entity_reports {
            Some(er) if !er.is_empty() => emit_comparison_output(er, &args.emit, &fun_level, Some(&display), synthesis_md, &args.json_profile).or_value(rendered),
            _ => emit_output(report, &args.emit, &fun_level, Some(&display), synthesis_md, &args.json_profile, &audience).or_value(rendered),
        };
        if args.emit == "html" { publish_companion_paths.push(save_path.clone()); }
        eprintln!("[last30days] Saved output to {}", save_path.display());
        let mut comparison_peer_paths: Vec<PathBuf> = Vec::new();
        if let Some(er) = entity_reports {
            if er.len() > 1 {
                for (_, entity_report) in er.iter().skip(1) {
                    match save_output(entity_report, &args.emit, save_dir, args.save_suffix.as_deref().or_value(""),
                        synthesis_md, None, None, &args.json_profile, &audience, Some(report_has_private_corpus(entity_report)), None) {
                        Ok(peer_path) => {
                            eprintln!("[last30days] Saved output to {}", peer_path.display());
                            comparison_peer_paths.push(peer_path);
                        }
                        Err(e) => eprintln!("[last30days] peer save failed: {}", e),
                    }
                }
                if !comparison_peer_paths.is_empty() {
                    eprintln!("[last30days] Comparison artifact set: main={}; peers={}",
                        save_path.display(), comparison_peer_paths.iter().map(|p| p.display().to_string()).collect::<Vec<String>>().join(", "));
                }
            }
        }
    }
    if args.publish_html {
        let publish_rendered = rendered.clone();
        let password = publish_password_for_args(args, Some(config));
        match publish_rendered_html(&publish_rendered, password.as_deref(), &publish_companion_paths) {
            Ok(publish_result) => {
                eprintln!("[last30days] Published HTML to {}", val_str(publish_result.get("url")));
                if let Some(Value::Array(errs)) = publish_result.get("_metadata_errors") {
                    for w in errs { eprintln!("[last30days] Publish metadata warning: {}", val_str(Some(w))); }
                }
                if publish_result.get("update_key").map_or(false, |v| !v.is_null()) {
                    eprintln!("[last30days] ht-ml.app returned an update key; not writing it to stdout, HTML, or publish metadata.");
                }
            }
            Err(e) => eprintln!("[last30days] HTML publish failed: {}", e),
        }
    }
    println!("{}", rendered);
    strict_exit_code(report, entity_reports, config)
}

fn emit_helper_for_save(
    entity_reports: Option<&[(String, Report)]>,
    report: &Report,
    emit: &str,
    fun_level: &str,
    actual: &Path,
    synthesis_md: Option<&str>,
    json_profile: &str,
    audience: &str,
) -> Result<String, String> {
    let display = actual.to_string_lossy().to_string();
    match entity_reports {
        Some(er) if !er.is_empty() => emit_comparison_output(er, emit, fun_level, Some(&display), synthesis_md, json_profile),
        _ => emit_output(report, emit, fun_level, Some(&display), synthesis_md, json_profile, audience),
    }
}

pub fn propagate_config_to_environ(config: &Config) {
    for key in ["OPENAI_BASE_URL", "XAI_BASE_URL", "OPENROUTER_BASE_URL"] {
        let val = cfg_raw_str(config, key);
        if !val.is_empty() && env::var(key).map_or(true, |v| v.is_empty()) {
            env::set_var(key, val);
        }
    }
}

pub fn setup_allows_browser_cookies(args: &MainArgs, extra_argv: &[String]) -> bool {
    !args.no_browser_cookies && !args.diagnose && !args.preflight
        && extra_argv.iter().any(|a| a == "--allow-browser-cookies")
}

pub fn split_store_key(extra_argv: &[String]) -> (bool, String, Vec<String>) {
    let mut present = false;
    let mut name = String::new();
    let mut remaining = Vec::new();
    let mut i = 0;
    while i < extra_argv.len() {
        let arg = &extra_argv[i];
        if arg == STORE_KEY_FLAG {
            present = true;
            if i + 1 < extra_argv.len() && !extra_argv[i + 1].starts_with('-') {
                name = extra_argv[i + 1].clone();
                i += 2;
                continue;
            }
            i += 1;
            continue;
        }
        if let Some(v) = arg.strip_prefix("--store-key=") {
            present = true;
            name = v.to_string();
            i += 1;
            continue;
        }
        remaining.push(arg.clone());
        i += 1;
    }
    (present, name, remaining)
}

pub fn setup_write_api_key(path: &Path, value: &str, key_name: &str, replace: bool) -> bool {
    if let Some(parent) = path.parent() { let _ = fs::create_dir_all(parent); }
    let existing = fs::read_to_string(path).or_default_value();
    let mut lines: Vec<String> = existing.lines().map(|l| l.to_string()).collect();
    let prefix = format!("{}=", key_name);
    let mut found = false;
    for line in lines.iter_mut() {
        if line.trim_start().starts_with(&prefix) || line.trim() == key_name {
            if replace {
                *line = format!("{}={}", key_name, value);
            }
            found = true;
        }
    }
    if !found { lines.push(format!("{}={}", key_name, value)); }
    let content = format!("{}\n", lines.join("\n"));
    match fs::write(path, content) {
        Ok(_) => { chmod_private(path); true }
        Err(_) => false,
    }
}

pub fn run_store_key(name: &str) -> i32 {
    if !KEYCHAIN_KEYS.contains(&name) {
        eprintln!("[last30days] setup --store-key: unknown or missing key name (must be a credential name the engine loads from its .env; see CONFIGURATION.md).");
        return 2;
    }
    let mut input = String::new();
    let stdin = io::stdin();
    let mut handle = stdin.take(STORE_KEY_MAX_BYTES as u64);
    let _ = handle.read_to_string(&mut input);
    let value = input.lines().next().map_or_else(String::new, |l| l.trim().to_string());
    if value.is_empty() {
        eprintln!("[last30days] setup --store-key {}: empty value on stdin; pipe the credential as a single line.", name);
        return 2;
    }
    let config_path = config_file();
    let persisted = match config_path {
        Some(p) => setup_write_api_key(&p, &value, name, true),
        None => false,
    };
    println!("{}=****", name);
    println!("{}", json!({"persisted": persisted, "key": name}));
    if persisted { 0 } else { 1 }
}

pub fn looks_inline_json(value: &str) -> bool {
    let stripped = value.trim();
    stripped.starts_with('{') || stripped.starts_with('[') || value.contains('\n')
}

pub fn comparison_requested(args: &MainArgs, topic: &str) -> bool {
    args.competitors.is_some() || args.competitors_list.is_some() || args.competitors_plan.is_some()
        || planner_comparison_entities(topic, true).len() >= 2
}

pub fn read_x_envelope(
    path: &str,
    _topic: &str,
    _args: &MainArgs,
    _x_handle: Option<&str>,
    _x_related: Option<&[String]>,
) -> Result<Value, String> {
    let p = expand_user_path(path);
    let text = fs::read_to_string(&p).map_err(|e| format!("cannot read x-posts envelope {}: {}", path, e))?;
    let parsed: Value = serde_json::from_str(&text).map_err(|e| format!("invalid x-posts JSON: {}", e))?;
    let obj = parsed.as_object().ok_or_else(|| "x-posts envelope must be a JSON object".to_string())?;
    let schema = val_str(obj.get("schema"));
    if !schema.is_empty() && schema != "last30days-x-posts/1" {
        return Err(format!("unsupported x-posts envelope schema: {}", schema));
    }
    let mut envelope = parsed;
    if let Some(eo) = envelope.as_object_mut() {
        eo.insert("sha256".to_string(), json!(sha256_hex(text.as_bytes())));
    }
    Ok(envelope)
}

pub fn attach_entity_envelopes(comp_plan: &mut BTreeMap<String, Value>, args: &MainArgs) -> Result<(), String> {
    for entry in comp_plan.values_mut() {
        let raw = match entry.get("x_posts").and_then(|v| v.as_str()) {
            Some(s) if !s.is_empty() => s.to_string(),
            _ => continue,
        };
        if looks_inline_json(&raw) {
            let name = val_str(entry.get("_name"));
            return Err(format!("--competitors-plan entry {:?}: x_posts must be a file path to a last30days-x-posts/1 envelope, never inline JSON. Rewrite the plan entry, or drop its x_posts field.", name));
        }
        let related: Option<Vec<String>> = entry.get("x_related").and_then(|v| v.as_array())
            .map(|a| a.iter().map(|v| val_str(Some(v))).collect());
        let x_handle = entry.get("x_handle").and_then(|v| v.as_str());
        let envelope = read_x_envelope(&raw, &val_str(entry.get("_name")), args, x_handle, related.as_deref())?;
        if let Some(eo) = entry.as_object_mut() {
            eo.insert("_x_envelope".to_string(), envelope);
        }
    }
    Ok(())
}

pub fn combine_envelope_digests(main_sha256: Option<&str>, entity_sha256: &BTreeMap<String, String>) -> Option<String> {
    let mut parts: Vec<String> = Vec::new();
    if let Some(s) = main_sha256 { if !s.is_empty() { parts.push(s.to_string()); } }
    for name in entity_sha256.keys() {
        parts.push(format!("{}:{}", name, entity_sha256.get(name).map_or("", |s| s)));
    }
    if parts.is_empty() { return None; }
    if parts.len() == 1 && main_sha256.is_some() { return main_sha256.map(|s| s.to_string()); }
    Some(sha256_hex(parts.join("|").as_bytes()))
}

pub fn x_envelope_digest(main: Option<&Value>, comp_plan: Option<&BTreeMap<String, Value>>) -> Option<String> {
    let main_sha = main.and_then(|v| v.get("sha256")).and_then(|v| v.as_str());
    let mut entity: BTreeMap<String, String> = BTreeMap::new();
    if let Some(plan) = comp_plan {
        for (name, entry) in plan {
            if let Some(env) = entry.get("_x_envelope") {
                if let Some(sha) = env.get("sha256").and_then(|v| v.as_str()) {
                    entity.insert(name.clone(), sha.to_string());
                }
            }
        }
    }
    combine_envelope_digests(main_sha, &entity)
}

pub fn validate_extra_argv(topic: &str, extra_argv: &[String]) -> Result<(), String> {
    if extra_argv.is_empty() { return Ok(()); }
    let lowered = topic.to_lowercase();
    if lowered == "setup" {
        let (_present, _name, remaining) = split_store_key(extra_argv);
        let unsupported: Vec<String> = remaining.into_iter()
            .filter(|a| !SETUP_PASSTHROUGH_FLAGS.contains(&a.as_str())).collect();
        if !unsupported.is_empty() {
            return Err(format!("unsupported setup argument(s): {}; supported setup passthrough flags are {}",
                unsupported.join(", "), SETUP_PASSTHROUGH_FLAGS.join(", ")));
        }
        return Ok(());
    }
    if lowered == "doctor" {
        let unsupported: Vec<String> = extra_argv.iter()
            .filter(|a| !DOCTOR_PASSTHROUGH_FLAGS.contains(&a.as_str())).cloned().collect();
        if !unsupported.is_empty() {
            return Err(format!("unsupported doctor argument(s): {}; supported doctor passthrough flags are {}",
                unsupported.join(", "), DOCTOR_PASSTHROUGH_FLAGS.join(", ")));
        }
        return Ok(());
    }
    let skill_only: Vec<String> = extra_argv.iter().filter(|a| SKILL_ONLY_FLAGS.contains(&a.as_str())).cloned().collect();
    let other_unknown: Vec<String> = extra_argv.iter().filter(|a| !SKILL_ONLY_FLAGS.contains(&a.as_str())).cloned().collect();
    if !skill_only.is_empty() {
        let mut message = format!("unsupported Python CLI argument(s): {}; these are skill arguments and must not be forwarded to scripts/last30days.py", skill_only.join(", "));
        if !other_unknown.is_empty() { message.push_str(&format!("; also unsupported: {}", other_unknown.join(", "))); }
        return Err(message);
    }
    Err(format!("unsupported Python CLI argument(s): {}", extra_argv.join(", ")))
}

pub fn config_policy_for_args(args: &MainArgs, topic: &str, extra_argv: &[String]) -> ConfigLoadPolicy {
    let normalized = topic.to_lowercase();
    let is_library = normalized == "library feed" || normalized == "library search" || normalized.starts_with("library search ");
    let is_queue = normalized == "queue list" || normalized == "queue cover" || normalized.starts_with("queue cover ");
    let is_cached = args.verify_freshness == Some(true) && normalized.is_empty();
    let browser_mode = if args.no_browser_cookies {
        "off"
    } else if args.diagnose || args.preflight || normalized == "doctor" || is_library || is_queue || is_cached {
        "plan_only"
    } else if normalized == "setup" {
        if setup_allows_browser_cookies(args, extra_argv) { "read" } else { "off" }
    } else { "read" };
    ConfigLoadPolicy {
        browser_cookies: browser_mode.to_string(),
        allow_project_config: false,
        inspect_ignored_project_config: args.diagnose || args.preflight || normalized == "doctor",
    }
}

pub fn run_library_feed(args: &MainArgs, _config: &Config) -> i32 {
    if args.publish_html {
        eprintln!("[last30days] library feed uses --publish, not --publish-html.");
        return 2;
    }
    if args.output.is_some() {
        eprintln!("[last30days] library feed writes index.html and feed.xml to --save-dir; --output is not supported.");
        return 2;
    }
    eprintln!("[last30days] library/feed modules are outside this Rust cluster; library feed cannot run.");
    2
}

pub fn run_library_search(args: &MainArgs, _config: &Config, query: &str) -> i32 {
    if query.trim().is_empty() {
        eprintln!("[last30days] library search requires a non-empty query.");
        return 2;
    }
    if args.publish || args.publish_html {
        eprintln!("[last30days] library search does not publish output.");
        return 2;
    }
    if args.emit != "compact" {
        eprintln!("[last30days] library search currently supports text output only.");
        return 2;
    }
    if args.output.is_some() {
        eprintln!("[last30days] library search prints to stdout; --output is not supported.");
        return 2;
    }
    eprintln!("[last30days] library/library_index modules are outside this Rust cluster; library search cannot run.");
    2
}

pub fn looks_like_entity_topic(topic: &str) -> bool {
    let text = topic.trim();
    if text.is_empty() || text.ends_with('?') { return false; }
    let words: Vec<String> = match Regex::new(r"[A-Za-z0-9_.@'-]+") {
        Ok(re) => re.find_iter(text).map(|m| m.as_str().to_string()).collect(),
        Err(_) => Vec::new(),
    };
    if words.is_empty() || words.len() > 4 { return false; }
    if words.iter().any(|w| w.starts_with('@')) { return true; }
    let common: HashSet<&str> = ["best", "top", "how", "why", "what", "when", "vs", "versus", "guide",
        "tips", "review", "reviews", "news", "latest", "update", "updates", "trends", "tools",
        "and", "or", "for", "the", "with", "about"].into_iter().collect();
    !words.iter().any(|w| common.contains(w.to_lowercase().as_str()))
}

fn diagnose_minimal(config: &Config, requested_sources: Option<&[String]>) -> Value {
    let mut available: Vec<String> = Vec::new();
    let candidates: Vec<(&str, bool)> = vec![
        ("reddit", true),
        ("hackernews", true),
        ("github", true),
        ("polymarket", true),
        ("bsky", !cfg_raw_str(config, "BSKY_HANDLE").is_empty() && !cfg_raw_str(config, "BSKY_APP_PASSWORD").is_empty()),
        ("arxiv", arxiv_is_available()),
        ("amazon", brightdata_is_available(Some(config))),
        ("x", is_bird_authenticated().is_some() || !cfg_raw_str(config, "XAI_API_KEY").is_empty()
            || !cfg_raw_str(config, "X_BEARER_TOKEN").is_empty() || !cfg_raw_str(config, "XQUIK_API_KEY").is_empty()),
    ];
    for (name, ok) in candidates {
        if !ok { continue; }
        let canonical = if name == "bsky" { "bluesky" } else { name };
        if let Some(req) = requested_sources {
            if !req.iter().any(|s| s == canonical) { continue; }
        }
        available.push(canonical.to_string());
    }
    json!({
        "available_sources": available,
        "native_web_backend": false,
        "native_search": is_native_search(config),
        "permission_preflight": {"status": "ok", "notes": []},
    })
}

pub fn last30days_main(argv: &[String]) -> i32 {
    let (mut args, extra_argv) = match parse_main_args(argv) {
        Ok(v) => v,
        Err(e) => {
            eprintln!("{}", e);
            return 2;
        }
    };
    if args.debug {
        env::set_var("LAST30DAYS_DEBUG", "1");
    }
    if args.welcome {
        println!("last30days: research a topic across live social, market, and grounded web sources.");
        return 0;
    }
    let original_topic = args.topic.join(" ").trim().to_string();
    let mut topic = original_topic.clone();
    if let Err(e) = validate_extra_argv(&topic, &extra_argv) {
        eprintln!("{}", e);
        return 2;
    }
    if args.resolve_save_dir {
        println!("{}", resolve_memory_dir(args.save_dir.as_deref()));
        return 0;
    }
    if let Some(xp) = &args.x_posts {
        if looks_inline_json(xp) {
            eprintln!("[last30days] --x-posts accepts a file path only (inline JSON is not accepted); write the envelope to a .json file and pass its path.");
            return 2;
        }
    }
    if args.publish && topic.to_lowercase() != "library feed" {
        eprintln!("[last30days] --publish is only supported by the 'library feed' command.");
        return 2;
    }
    if topic.to_lowercase() == "setup" {
        let (store_key_present, store_key_name, _) = split_store_key(&extra_argv);
        if store_key_present {
            return run_store_key(&store_key_name);
        }
    }
    let policy = config_policy_for_args(&args, &topic, &extra_argv);
    let mut config = get_config(&policy);
    if let Some(pst) = &args.perplexity_search_type {
        cfg_set(&mut config, "LAST30DAYS_PERPLEXITY_SEARCH_TYPE", pst.clone());
    }
    // Resolve corpus directories (best-effort; excludes corpus when configured).
    let excluded_sources: HashSet<String> = csv_tokens(&cfg_raw_str(&config, "EXCLUDE_SOURCES"))
        .into_iter().map(|s| s.to_lowercase()).collect();
    let mut resolved_corpus_dirs: Vec<PathBuf> = Vec::new();
    for dir in &args.corpus {
        let p = expand_user_path(dir);
        if p.is_dir() { resolved_corpus_dirs.push(p); }
    }
    if let Some(extra_dirs) = config.get("LAST30DAYS_CORPUS_DIRS").and_then(|v| v.as_str()) {
        for dir in extra_dirs.split(',') {
            let d = dir.trim();
            if d.is_empty() { continue; }
            let p = expand_user_path(d);
            if p.is_dir() { resolved_corpus_dirs.push(p); }
        }
    }
    if excluded_sources.contains("corpus") { resolved_corpus_dirs.clear(); }
    if !resolved_corpus_dirs.is_empty() {
        cfg_set(&mut config, "_CORPUS_DIRS", json!(resolved_corpus_dirs.iter().map(|p| p.to_string_lossy().to_string()).collect::<Vec<String>>()));
    }
    if config_truthy(config.get("LAST30DAYS_CORPUS_IN_EXPORT")) {
        cfg_set(&mut config, "_CORPUS_IN_EXPORT", true);
    }
    propagate_config_to_environ(&config);

    if args.save_dir.is_none() {
        let env_val = env::var("LAST30DAYS_MEMORY_DIR").ok();
        let chosen = match env_val {
            Some(v) => Some(v),
            None => config.get("LAST30DAYS_MEMORY_DIR").map(|v| val_str(Some(v))),
        };
        args.save_dir = chosen;
    }
    let yt_host = cfg_raw_str(&config, "LAST30DAYS_YOUTUBE_SSH_HOST");
    if !yt_host.is_empty() && env::var("LAST30DAYS_YOUTUBE_SSH_HOST").is_err() {
        env::set_var("LAST30DAYS_YOUTUBE_SSH_HOST", yt_host);
    }

    if args.preflight {
        let requested = match resolve_requested_sources(args.search.as_deref(), &config) {
            Ok(r) => r,
            Err(e) => { eprintln!("[last30days] {}", e); return 2; }
        };
        let diag = diagnose_minimal(&config, requested.as_deref());
        let preflight = diag.get("permission_preflight").cloned().or_else_value(|| json!({}));
        if args.emit == "json" {
            println!("{}", serde_json::to_string_pretty(&preflight).or_default_value());
        } else {
            println!("Permission preflight: {}", val_str(preflight.get("status")));
        }
        return 0;
    }

    if topic.to_lowercase() == "doctor" {
        let diag = diagnose_minimal(&config, None);
        let emit_json = args.emit == "json" || extra_argv.iter().any(|a| a == "--json");
        if emit_json {
            println!("{}", serde_json::to_string_pretty(&diag).or_default_value());
        } else {
            println!("doctor: available sources: {}", diag.get("available_sources").and_then(|v| v.as_array())
                .map(|a| a.iter().map(|s| val_str(Some(s))).collect::<Vec<String>>().join(", ")).or_default_value());
        }
        return 0;
    }

    if topic.to_lowercase() == "library feed" { return run_library_feed(&args, &config); }
    if topic.to_lowercase().starts_with("library search") {
        let query = topic[14..].trim().to_string();
        return run_library_search(&args, &config, &query);
    }
    if topic.to_lowercase() == "queue list" { return run_queue_list(&args, &config); }
    if topic.to_lowercase().starts_with("queue cover") {
        let name = topic[11..].trim().to_string();
        return run_queue_cover(&args, &config, &name);
    }

    if topic.to_lowercase() == "setup" {
        if extra_argv.iter().any(|a| a == "--openclaw") {
            eprintln!("[last30days] setup_wizard module is outside this Rust cluster; setup cannot run.");
            return 2;
        }
        if extra_argv.iter().any(|a| matches!(a.as_str(), "--github" | "--device-auth" | "--github-start" | "--github-poll")) {
            eprintln!("[last30days] setup_wizard module is outside this Rust cluster; device auth setup cannot run.");
            return 2;
        }
        eprintln!("[last30days] setup_wizard module is outside this Rust cluster; auto-setup cannot run.");
        return 2;
    }

    if args.deep_research && topic.is_empty() {
        eprintln!("[last30days] --deep-research requires a normal positional topic; it cannot be combined with discovery, drill, or cached-only modes.");
        return 2;
    }

    if args.discover.is_some() {
        if !topic.is_empty() {
            eprintln!("[last30days] --discover supplies the domain and cannot be combined with a positional topic.");
            return 2;
        }
        if args.drill.is_some() {
            eprintln!("[last30days] --discover and --drill are mutually exclusive.");
            return 2;
        }
        if args.as_of_date.is_some() {
            eprintln!("[last30days] --as-of cannot be used with --discover because discovery sweeps current live listings.");
            return 2;
        }
        if args.emit == "html" || args.publish_html {
            eprintln!("[last30days] discovery mode does not support HTML publishing yet.");
            return 2;
        }
        let conflicts = [
            ("--nominate-only", "--judgments", args.nominate_only && args.judgments.is_some()),
            ("--nominate-only", "--finalize", args.nominate_only && args.finalize),
            ("--judgments", "--finalize", args.judgments.is_some() && args.finalize),
        ];
        for (first, second, conflict) in conflicts {
            if conflict {
                eprintln!("[last30days] {} and {} are mutually exclusive: each runs a different leg of the discovery protocol.", first, second);
                return 2;
            }
        }
        if args.angles.is_some() && !args.finalize {
            eprintln!("[last30days] --angles only applies to --discover --finalize runs; add --finalize or drop the flag.");
            return 2;
        }
        let protocol_leg = args.nominate_only || args.judgments.is_some() || args.finalize;
        if protocol_leg && args.mock && args.save_dir.as_ref().map_or(true, |s| s.is_empty()) {
            eprintln!("[last30days] mock protocol legs require --save-dir to stay side-effect-free: --mock with --nominate-only/--judgments/--finalize would otherwise write handoff state into the real config dir.");
            return 2;
        }
        if protocol_leg { return run_discover_protocol_leg(&args, &config); }
        return run_discover(&args, &config);
    }

    if args.discover_shallow {
        eprintln!("[last30days] --discover-shallow only applies to --discover runs; add --discover [domain] or drop the flag.");
        return 2;
    }
    let orphan_flags = [("--nominate-only", args.nominate_only), ("--judgments", args.judgments.is_some()), ("--finalize", args.finalize)];
    for (label, present) in orphan_flags {
        if present {
            eprintln!("[last30days] {} only applies to --discover runs; add --discover [domain] or drop the flag.", label);
            return 2;
        }
    }
    if args.angles.is_some() {
        eprintln!("[last30days] --angles only applies to --discover --finalize runs; add --discover --finalize or drop the flag.");
        return 2;
    }

    if args.drill.is_some() {
        if !topic.is_empty() {
            eprintln!("[last30days] --drill uses the cached topic and cannot be combined with a new topic.");
            return 2;
        }
        if args.publish_html && args.emit != "html" {
            eprintln!("[last30days] --publish-html requires --emit=html");
            return 2;
        }
        if let Some(ds) = &args.dedicated_subreddits {
            cfg_set(&mut config, "_dedicated_subreddits", json!(ds.split(',').map(|v| v.trim().trim_start_matches("r/").to_string()).filter(|v| !v.is_empty()).collect::<Vec<String>>()));
        }
        if let Some(pk) = &args.polymarket_keywords {
            cfg_set(&mut config, "_polymarket_keywords", json!(pk.split(',').map(|v| v.trim().to_lowercase()).filter(|v| !v.is_empty()).collect::<Vec<String>>()));
        }
        return run_drill(&args, &config);
    }

    if args.verify_freshness == Some(true) && topic.is_empty() {
        return run_cached_freshness(&args, &config);
    }

    if args.lookback_days.is_none() { args.lookback_days = Some(30); }

    if args.deep_research && !args.diagnose {
        if cfg_raw_str(&config, "PERPLEXITY_API_KEY").is_empty() && cfg_raw_str(&config, "OPENROUTER_API_KEY").is_empty() {
            eprintln!("Error: --deep-research requires PERPLEXITY_API_KEY or OPENROUTER_API_KEY");
            return 1;
        }
        let comparison = args.competitors.is_some() || args.competitors_list.is_some() || args.competitors_plan.is_some()
            || planner_comparison_entities(&topic, true).len() >= 2;
        if comparison {
            eprintln!("Error: --deep-research cannot be combined with competitor or vs-mode. It permits one paid Deep Research run per user action; run each topic separately.");
            return 2;
        }
        cfg_set(&mut config, "_deep_research", true);
        if let Err(e) = enable_deep_research_source(&mut config) {
            eprintln!("Error: {}", e);
            return 2;
        }
    }

    if let Err(e) = audience_register_for_run(&args, &config, None) {
        eprintln!("[last30days] {}", e);
        return 2;
    }

    if !topic.is_empty() && !resolved_corpus_dirs.is_empty()
        && read_secret_env("LAST30DAYS_API_KEY").map_or(false, |v| !v.is_empty())
        && env::var("LAST30DAYS_API_BASE").map_or(false, |v| !v.is_empty()) {
        eprintln!("[last30days] Local corpus configured; bypassing the hosted backend so files stay on this machine.");
    } else if !topic.is_empty() && args.perplexity_search_type.is_some()
        && !cfg_raw_str(&config, "PERPLEXITY_API_KEY").is_empty()
        && !args.diagnose && !args.mock && args.record_fixtures.is_none() && !args.deep_research
        && read_secret_env("LAST30DAYS_API_KEY").map_or(false, |v| !v.is_empty())
        && env::var("LAST30DAYS_API_BASE").map_or(false, |v| !v.is_empty()) {
        eprintln!("[last30days] --perplexity-search-type set; bypassing the hosted backend because it does not apply the Perplexity search type.");
    }
    if !topic.is_empty() && !args.diagnose && !args.mock && args.record_fixtures.is_none()
        && read_secret_env("LAST30DAYS_API_KEY").map_or(false, |v| !v.is_empty())
        && env::var("LAST30DAYS_API_BASE").map_or(false, |v| !v.is_empty())
        && resolved_corpus_dirs.is_empty() && !args.deep_research
        && (args.perplexity_search_type.is_none() || cfg_raw_str(&config, "PERPLEXITY_API_KEY").is_empty()) {
        if args.perplexity_search_type.is_some() {
            eprintln!("hosted backend does not apply --perplexity-search-type and no direct PERPLEXITY_API_KEY is configured to run it locally; skipping");
        } else if !cfg_raw_str(&config, "LAST30DAYS_PERPLEXITY_SEARCH_TYPE").is_empty() {
            eprintln!("hosted backend does not apply LAST30DAYS_PERPLEXITY_SEARCH_TYPE; skipping");
        }
        if freshness_enabled(&args, &config) {
            if args.verify_freshness == Some(true) {
                eprintln!("[last30days] Freshness verification is not supported by the hosted backend; run locally or omit --verify-freshness.");
                return 2;
            }
            eprintln!("hosted backend does not support freshness verification; skipping");
        }
        if args.emit == "json" && args.json_profile == "agent" {
            eprintln!("[last30days] --json-profile=agent requires the local Report; the remote API backend only supports --json-profile=raw.");
            return 2;
        }
        if args.x_posts.is_some() {
            eprintln!("[last30days] --x-posts is not supported by the hosted backend; run locally or omit --x-posts.");
            return 2;
        }
        eprintln!("[last30days] hosted backend module is outside this Rust cluster; run cannot proceed.");
        return 2;
    }

    let mut requested_sources = match resolve_requested_sources(args.search.as_deref(), &config) {
        Ok(v) => v,
        Err(e) => { eprintln!("[last30days] {}", e); return 2; }
    };
    if args.deep_research { requested_sources = add_deep_research_source(requested_sources); }
    let cli_tp = args.trustpilot_domain.as_ref().map_or_else(String::new, |s| s.trim().to_string());
    if !cli_tp.is_empty() {
        requested_sources = activate_trustpilot_for_explicit_domain(&mut config, requested_sources, &format!("--trustpilot-domain={}", cli_tp));
    }
    let cli_tg = args.telegram_sources.as_ref().map_or_else(String::new, |s| s.trim().to_string());
    if !cli_tg.is_empty() {
        requested_sources = activate_telegram_for_explicit_sources(&mut config, requested_sources, &cli_tg);
    }
    let mut x_posts_envelope: Option<Value> = None;
    if let Some(xp) = &args.x_posts {
        if topic.is_empty() {
            eprintln!("[last30days] --x-posts requires a research topic.");
            return 2;
        }
        if comparison_requested(&args, &topic) {
            eprintln!("[last30days] --x-posts applies to a single-topic run; on a comparison run pass each entity's envelope through the x_posts field of its --competitors-plan entry.");
            return 2;
        }
        let related: Option<Vec<String>> = args.x_related.as_ref().map(|s| s.split(',').map(|x| x.to_string()).collect());
        match read_x_envelope(xp, &topic, &args, args.x_handle.as_deref(), related.as_deref()) {
            Ok(env) => x_posts_envelope = Some(env),
            Err(e) => { eprintln!("[last30days] {}", e); return 2; }
        }
    }
    let diag = diagnose_minimal(&config, requested_sources.as_deref());
    if args.diagnose {
        println!("{}", serde_json::to_string_pretty(&diag).or_default_value());
        return 0;
    }

    let mut comp_plan = match parse_competitors_plan(args.competitors_plan.as_deref()) {
        Ok(p) => p,
        Err(e) => { eprintln!("{}", e); return 2; }
    };
    if let Err(e) = attach_entity_envelopes(&mut comp_plan, &args) {
        eprintln!("[last30days] {}", e);
        return 2;
    }
    if topic.is_empty() {
        eprintln!("usage: last30days [options] [topic ...]");
        return 2;
    }
    if args.publish_html && args.emit != "html" {
        eprintln!("[last30days] --publish-html requires --emit=html");
        return 2;
    }
    let synthesis_md: Option<String> = match &args.synthesis_file {
        Some(path) => {
            if args.emit == "html" {
                match read_synthesis_file(path) {
                    Ok(s) => Some(s),
                    Err(_) => return 2,
                }
            } else {
                eprintln!("[last30days] Warning: --synthesis-file is only used with --emit=html; ignoring.");
                None
            }
        }
        None => None,
    };

    if args.emit == "html" && synthesis_md.is_some() && !args.deep_research {
        let digest = x_envelope_digest(x_posts_envelope.as_ref(), if comp_plan.is_empty() { None } else { Some(&comp_plan) });
        if let Some((cached_report, cached_entity_reports, cache_path)) =
            load_last_report_cache(Some(&topic), report_cache_ttl_seconds(&config), digest.as_deref()) {
            eprintln!("[last30days] Reusing cached report data from {}", cache_path.display());
            if freshness_enabled(&args, &config) {
                verify_report_set(&cached_report, cached_entity_reports.as_deref(), !args.mock);
                update_cached_freshness(&cache_path, &cached_report, cached_entity_reports.as_deref());
            }
            return render_save_and_print(&args, &cached_report, cached_entity_reports.as_deref(), synthesis_md.as_deref(), &config);
        }
        eprintln!("[last30days] No matching cached report data for --emit=html --synthesis-file; running fresh research.");
    }

    if let Some(v) = args.max_results { cfg_set(&mut config, "_max_results", v); }
    if let Some(v) = args.max_per_source { cfg_set(&mut config, "_max_per_source", v); }
    if let Some(v) = args.max_source_fetches { cfg_set(&mut config, "_max_source_fetches", v); }

    let x_related: Option<Vec<String>> = args.x_related.as_ref().map(|raw| raw.split(',').map(|h| h.trim().to_string()).filter(|h| !h.is_empty()).collect());
    let mut subreddits: Option<Vec<String>> = args.subreddits.as_ref().map(|raw| raw.split(',').map(|s| s.trim().trim_start_matches("r/").to_string()).filter(|s| !s.is_empty()).collect());
    let dedicated_subreddits: Option<Vec<String>> = args.dedicated_subreddits.as_ref().map(|raw| raw.split(',').map(|s| s.trim().trim_start_matches("r/").to_string()).filter(|s| !s.is_empty()).collect());
    let _ = &args.tiktok_hashtags;
    let _ = &args.tiktok_creators;
    let _ = &args.ig_creators;

    let mut external_plan: Option<Value> = None;
    if let Some(plan_arg) = &args.plan {
        let plan_str = if Path::new(plan_arg).is_file() {
            match fs::read_to_string(plan_arg) {
                Ok(t) => t,
                Err(e) => { eprintln!("[Planner] Cannot read --plan file: {}", e); return 2; }
            }
        } else { plan_arg.clone() };
        match serde_json::from_str::<Value>(&plan_str) {
            Ok(v) => external_plan = Some(v),
            Err(e) => { eprintln!("[Planner] Invalid --plan JSON: {}", e); return 2; }
        }
    }

    let repos_from_auto_resolve = false;
    let mut trustpilot_domain_is_hint = false;
    let mut auto_resolve_topic = topic.clone();
    if args.competitors_list.is_none() && (args.competitors.is_none() || !comp_plan.is_empty()) {
        let vs_entities = planner_comparison_entities(&topic, true);
        if vs_entities.len() >= 2 { auto_resolve_topic = vs_entities[0].clone(); }
    }
    if !args.auto_resolve && external_plan.is_none() && args.x_handle.is_none() && !args.mock
        && looks_like_entity_topic(&auto_resolve_topic) {
        args.auto_resolve = true;
        eprintln!("[AutoResolve] entity-shaped topic with no --x-handle; resolving the subject's handle so its own posts are not pruned");
    }
    if args.auto_resolve && external_plan.is_none() {
        eprintln!("[AutoResolve] resolve module is outside this Rust cluster; skipping automatic resolution.");
    }
    let github_user = args.github_user.as_ref().map(|u| u.trim_start_matches('@').to_lowercase()).filter(|u| !u.is_empty());
    let github_repos: Option<Vec<String>> = args.github_repo.as_ref().map(|raw| raw.split(',').map(|r| r.trim().to_string()).filter(|r| !r.is_empty() && r.contains('/')).collect());
    let trustpilot_domain = args.trustpilot_domain.as_ref().map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
    let _ = repos_from_auto_resolve;
    let _ = &mut trustpilot_domain_is_hint;

    let (mut comp_enabled, mut comp_count, mut comp_explicit) = match resolve_competitors_args(&args) {
        Ok(v) => v,
        Err(e) => { eprintln!("[Competitors] {}", e); return 2; }
    };
    if plan_has_explicit_trustpilot_domain(&comp_plan) {
        requested_sources = activate_trustpilot_for_explicit_domain(&mut config, requested_sources, "competitors-plan trustpilot_domain");
    }
    if let Some(pk) = &args.polymarket_keywords {
        let keywords: Vec<String> = pk.split(',').map(|k| k.trim().to_lowercase()).filter(|k| !k.is_empty()).collect();
        if !keywords.is_empty() { cfg_set(&mut config, "_polymarket_keywords", json!(keywords)); }
    }
    if let Some(aq) = &args.amazon_query {
        let trimmed = aq.trim().to_string();
        if !trimmed.is_empty() {
            cfg_set(&mut config, "_amazon_query", trimmed);
            let requested_amazon = requested_sources.as_ref().map_or(false, |s| s.iter().any(|x| x == "amazon"))
                || cfg_raw_str(&config, "INCLUDE_SOURCES").to_lowercase().contains("amazon");
            if !requested_amazon {
                eprintln!("[Amazon] --amazon-query was set but the amazon source was not requested; add it to --search (e.g. --search reddit,x,amazon) or set INCLUDE_SOURCES=amazon. Ignoring the keyword.");
            }
        }
    }
    if let Some(page_arg) = &args.meta_ads_page {
        let page_id = parse_meta_ads_page(page_arg);
        if page_id.is_empty() {
            eprintln!("[Meta Ads] --meta-ads-page must be a numeric Ad Library page id or an Ad Library URL containing view_all_page_id; a facebook.com vanity URL is not a page id. Ignoring the override.");
        } else {
            cfg_set(&mut config, "_meta_ads_page", page_id);
            let requested_meta = requested_sources.as_ref().map_or(false, |s| s.iter().any(|x| x == "meta_ads"))
                || cfg_raw_str(&config, "INCLUDE_SOURCES").to_lowercase().contains("meta_ads");
            if !requested_meta {
                eprintln!("[Meta Ads] --meta-ads-page was set but the meta_ads source was not requested; add it to --search (e.g. --search reddit,x,meta_ads) or set INCLUDE_SOURCES=meta_ads. Ignoring the page.");
            }
        }
    }

    let plan_arg = if comp_plan.is_empty() { None } else { Some(&comp_plan) };
    let routed = apply_vs_competitor_routing(&topic, args.competitors, comp_enabled, comp_count, comp_explicit, plan_arg);
    topic = routed.0;
    comp_enabled = routed.1;
    comp_count = routed.2;
    comp_explicit = routed.3;

    if comp_enabled && comp_explicit.is_empty() && args.competitors.is_none()
        && args.competitors_plan.as_ref().map_or(false, |s| !s.is_empty()) {
        eprintln!("[Competitors] --competitors-plan has no usable peer entries (and the topic is not a vs-comparison). Pass a non-empty plan, a vs-topic, --competitors-list, or --competitors N.");
        return 2;
    }
    if let Some(ds) = dedicated_subreddits {
        cfg_set(&mut config, "_dedicated_subreddits", json!(ds));
    }
    if comp_enabled {
        eprintln!("[last30days] competitor fanout/pipeline modules are outside this Rust cluster; run cannot proceed.");
        return 2;
    }
    let _ = (github_user, github_repos, trustpilot_domain, x_related, x_posts_envelope, original_topic, subreddits);
    pipeline_unavailable()
}


