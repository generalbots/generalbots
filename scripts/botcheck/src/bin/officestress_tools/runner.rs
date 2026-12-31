//! Runtime measurement primitives for the #2531 load-stress lab.

use crate::profiles::round_digits;
use regex::Regex;
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::fs;
use std::io::Read;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

pub const TIME_BINARY: &str = "/usr/bin/time";
pub const DEFAULT_TIMEOUT_S: i64 = 300;
pub const KB_PER_MB: f64 = 1024.0;
pub const STDERR_TAIL_MAX_BYTES: usize = 8 * 1024;

#[derive(Debug, Clone)]
pub struct WorkloadError(pub String);

impl std::fmt::Display for WorkloadError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

#[derive(Debug, Clone)]
pub struct Environment {
    pub time_binary: Option<String>,
    pub workload_template: Option<String>,
    pub server_pid: Option<i64>,
    pub proc_readable: bool,
    pub python: String,
}

impl Environment {
    pub fn available(&self) -> bool {
        if self.workload_template.is_none() {
            return false;
        }
        if self.server_pid.is_some() && !self.proc_readable {
            return false;
        }
        true
    }

    pub fn reason(&self) -> String {
        if self.workload_template.is_none() {
            return "no --workload-cmd supplied; runtime measurement needs a command that drives an import/export (pass --workload-cmd, or run --self-test)".to_string();
        }
        if let Some(pid) = self.server_pid {
            if !self.proc_readable {
                return format!("/proc/{pid}/status is not readable on this host");
            }
        }
        String::new()
    }
}

fn which_time() -> bool {
    let Ok(path) = std::env::var("PATH") else {
        return false;
    };
    for dir in path.split(':') {
        let candidate = Path::new(dir).join("time");
        if let Ok(meta) = fs::metadata(&candidate) {
            if meta.is_file() {
                return true;
            }
        }
    }
    false
}

pub fn detect_environment(workload_template: Option<String>, server_pid: Option<i64>) -> Environment {
    let mut readable = false;
    if let Some(pid) = server_pid {
        if pid > 0 {
            readable = Path::new(&format!("/proc/{pid}/status"))
                .metadata()
                .map(|meta| meta.is_file())
                .unwrap_or(false);
        }
    }
    let time_binary = if which_time() && fs::metadata(TIME_BINARY).map(|meta| meta.is_file()).unwrap_or(false) {
        Some(TIME_BINARY.to_string())
    } else {
        None
    };
    Environment {
        time_binary,
        workload_template: workload_template.filter(|text| !text.is_empty()),
        server_pid: server_pid.filter(|pid| *pid > 0),
        proc_readable: readable,
        python: format!("rust/{}", env!("CARGO_PKG_VERSION")),
    }
}

pub fn read_proc_rss(pid: i64) -> Option<(f64, f64)> {
    let text = fs::read_to_string(format!("/proc/{pid}/status")).ok()?;
    let mut rss = 0.0f64;
    let mut peak = 0.0f64;
    let mut saw_rss = false;
    let mut saw_peak = false;
    for line in text.lines() {
        if line.starts_with("VmRSS:") || line.starts_with("VmHWM:") {
            let parts: Vec<&str> = line.split_whitespace().collect();
            if parts.len() >= 2 {
                if let Ok(kb) = parts[1].parse::<u64>() {
                    let mb = kb as f64 / KB_PER_MB;
                    let key = line.split(':').next().unwrap_or("");
                    if key == "VmRSS" {
                        rss = mb;
                        saw_rss = true;
                    } else if key == "VmHWM" {
                        peak = mb;
                        saw_peak = true;
                    }
                }
            }
        }
    }
    if !saw_peak {
        peak = if saw_rss { rss } else { 0.0 };
    }
    if !saw_rss {
        rss = 0.0;
    }
    Some((rss, peak))
}

pub fn parse_time_stderr(text: &str) -> Option<f64> {
    let pattern = r"Maximum resident set size \(kbytes\):\s*(\d+)";
    let regex = Regex::new(pattern).ok()?;
    let captures = regex.captures(text)?;
    let group = captures.get(1)?;
    let kb = group.as_str().parse::<u64>().ok()?;
    Some(kb as f64 / KB_PER_MB)
}

/// Reads a child's stderr pipe while keeping only a bounded tail.
fn read_bounded_tail<R: Read>(mut reader: R, limit: usize) -> Vec<u8> {
    let limit = limit.max(1);
    let mut tail: Vec<u8> = Vec::new();
    let mut buffer = [0u8; 4096];
    loop {
        match reader.read(&mut buffer) {
            Ok(0) | Err(_) => break,
            Ok(read) => {
                tail.extend_from_slice(&buffer[..read]);
                if tail.len() > limit {
                    let excess = tail.len() - limit;
                    tail.drain(..excess);
                }
            }
        }
    }
    tail
}

/// Makes a captured stderr tail safe to put in a JSON report: valid UTF-8,
/// control characters normalised, bounded byte length. Fixture workload
/// diagnostics are intentionally not redacted.
pub fn format_stderr_tail(bytes: &[u8]) -> String {
    let text: String = String::from_utf8_lossy(bytes)
        .chars()
        .map(|ch| {
            if ch.is_control() && !matches!(ch, '\n' | '\r' | '\t') {
                ' '
            } else {
                ch
            }
        })
        .collect();
    let bounded = if text.len() > STDERR_TAIL_MAX_BYTES {
        let mut start = text.len() - STDERR_TAIL_MAX_BYTES;
        while start < text.len() && !text.is_char_boundary(start) {
            start += 1;
        }
        text[start..].to_string()
    } else {
        text
    };
    bounded.trim().to_string()
}

fn stderr_suffix(bytes: &[u8]) -> String {
    let tail = format_stderr_tail(bytes);
    if tail.is_empty() {
        String::new()
    } else {
        format!("; stderr tail: {tail}")
    }
}

fn format_template(template: &str, fields: &BTreeMap<String, String>) -> Result<String, String> {
    let chars: Vec<char> = template.chars().collect();
    let mut out = String::new();
    let mut index = 0usize;
    while index < chars.len() {
        let ch = chars[index];
        if ch == '{' {
            if index + 1 < chars.len() && chars[index + 1] == '{' {
                out.push('{');
                index += 2;
                continue;
            }
            let mut end = index + 1;
            while end < chars.len() && chars[end] != '}' {
                end += 1;
            }
            if end >= chars.len() {
                return Err("expected '}' before end of string".to_string());
            }
            let raw_key: String = chars[index + 1..end].iter().collect();
            if raw_key.is_empty() {
                return Err("Empty attribute in format string".to_string());
            }
            let key = raw_key
                .split(|ch| ch == '!' || ch == ':')
                .next()
                .unwrap_or("")
                .trim();
            if let Some(value) = fields.get(key) {
                out.push_str(value);
            }
            index = end + 1;
        } else if ch == '}' {
            if index + 1 < chars.len() && chars[index + 1] == '}' {
                out.push('}');
                index += 2;
                continue;
            }
            return Err("Single '}' encountered in format string".to_string());
        } else {
            out.push(ch);
            index += 1;
        }
    }
    Ok(out)
}

fn shlex_split(rendered: &str) -> Result<Vec<String>, String> {
    let chars: Vec<char> = rendered.chars().collect();
    let mut tokens: Vec<String> = Vec::new();
    let mut current = String::new();
    let mut in_token = false;
    let mut index = 0usize;
    while index < chars.len() {
        let ch = chars[index];
        match ch {
            ' ' | '\t' | '\r' | '\n' => {
                if in_token {
                    tokens.push(std::mem::take(&mut current));
                    in_token = false;
                }
                index += 1;
            }
            '\'' => {
                in_token = true;
                index += 1;
                let mut closed = false;
                while index < chars.len() {
                    if chars[index] == '\'' {
                        closed = true;
                        index += 1;
                        break;
                    }
                    current.push(chars[index]);
                    index += 1;
                }
                if !closed {
                    return Err("No closing quotation".to_string());
                }
            }
            '"' => {
                in_token = true;
                index += 1;
                let mut closed = false;
                while index < chars.len() {
                    let inner = chars[index];
                    if inner == '"' {
                        closed = true;
                        index += 1;
                        break;
                    }
                    if inner == '\\' && index + 1 < chars.len() {
                        let next = chars[index + 1];
                        if matches!(next, '$' | '`' | '"' | '\\') {
                            current.push(next);
                            index += 2;
                            continue;
                        }
                        if next == '\n' {
                            index += 2;
                            continue;
                        }
                        current.push(inner);
                        index += 1;
                        continue;
                    }
                    current.push(inner);
                    index += 1;
                }
                if !closed {
                    return Err("No closing quotation".to_string());
                }
            }
            '\\' => {
                in_token = true;
                if index + 1 >= chars.len() {
                    return Err("No escaped character".to_string());
                }
                current.push(chars[index + 1]);
                index += 2;
            }
            _ => {
                in_token = true;
                current.push(ch);
                index += 1;
            }
        }
    }
    if in_token {
        tokens.push(current);
    }
    Ok(tokens)
}

pub fn format_command(
    template: &str,
    fields: &BTreeMap<String, Value>,
) -> Result<Vec<String>, WorkloadError> {
    let string_fields: BTreeMap<String, String> = fields
        .iter()
        .map(|(key, value)| {
            let text = match value {
                Value::String(text) => text.clone(),
                other => crate::profiles::py_str(other),
            };
            (key.clone(), text)
        })
        .collect();
    let rendered = format_template(template, &string_fields)
        .map_err(|error| WorkloadError(format!("invalid --workload-cmd template: {error}")))?;
    let command = shlex_split(&rendered)
        .map_err(|error| WorkloadError(format!("--workload-cmd is not a valid shell-free command: {error}")))?;
    if command.is_empty() {
        return Err(WorkloadError(
            "--workload-cmd rendered to an empty command".to_string(),
        ));
    }
    Ok(command)
}

pub fn format_command_str(
    template: &str,
    fields: &BTreeMap<String, String>,
) -> Result<Vec<String>, WorkloadError> {
    let as_values: BTreeMap<String, Value> = fields
        .iter()
        .map(|(key, value)| (key.clone(), Value::String(value.clone())))
        .collect();
    format_command(template, &as_values)
}

mod sys {
    use std::os::raw::c_int;
    #[repr(C)]
    pub struct Timeval {
        pub tv_sec: i64,
        pub tv_usec: i64,
    }
    #[repr(C)]
    pub struct Rusage {
        pub ru_utime: Timeval,
        pub ru_stime: Timeval,
        pub ru_maxrss: i64,
        pub ru_ixrss: i64,
        pub ru_idrss: i64,
        pub ru_isrss: i64,
        pub ru_minflt: i64,
        pub ru_majflt: i64,
        pub ru_nswap: i64,
        pub ru_inblock: i64,
        pub ru_oublock: i64,
        pub ru_msgsnd: i64,
        pub ru_msgrcv: i64,
        pub ru_nsignals: i64,
        pub ru_nvcsw: i64,
        pub ru_nivcsw: i64,
    }
    extern "C" {
        pub fn wait4(
            pid: c_int,
            status: *mut c_int,
            options: c_int,
            rusage: *mut Rusage,
        ) -> c_int;
        pub fn kill(pid: c_int, sig: c_int) -> c_int;
    }
}

fn exitcode(status: i32) -> i32 {
    let signal = status & 0x7f;
    if signal == 0 {
        (status >> 8) & 0xff
    } else if signal != 0x7f {
        -signal
    } else {
        -1
    }
}

fn run_process(
    command: &[String],
    timeout: i64,
) -> Result<(i32, f64, String, String), WorkloadError> {
    let program = command.first().cloned().unwrap_or_default();
    let mut child = Command::new(&program)
        .args(&command[1..])
        .stdin(Stdio::inherit())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|error| {
            WorkloadError(format!("cannot execute '{program}': {error}"))
        })?;
    let pid = child.id() as i32;
    let stderr_pipe = child.stderr.take();
    let reader = std::thread::spawn(move || match stderr_pipe {
        Some(pipe) => read_bounded_tail(pipe, STDERR_TAIL_MAX_BYTES),
        None => Vec::new(),
    });
    let deadline = if timeout > 0 {
        Some(Instant::now() + Duration::from_secs(timeout as u64))
    } else {
        None
    };
    let mut status: i32 = 0;
    let mut usage = sys::Rusage {
        ru_utime: sys::Timeval { tv_sec: 0, tv_usec: 0 },
        ru_stime: sys::Timeval { tv_sec: 0, tv_usec: 0 },
        ru_maxrss: 0,
        ru_ixrss: 0,
        ru_idrss: 0,
        ru_isrss: 0,
        ru_minflt: 0,
        ru_majflt: 0,
        ru_nswap: 0,
        ru_inblock: 0,
        ru_oublock: 0,
        ru_msgsnd: 0,
        ru_msgrcv: 0,
        ru_nsignals: 0,
        ru_nvcsw: 0,
        ru_nivcsw: 0,
    };
    loop {
        let waited = unsafe { sys::wait4(pid, &mut status, 1, &mut usage) };
        if waited == pid {
            break;
        }
        if waited < 0 {
            let error = std::io::Error::last_os_error();
            let _ = unsafe { sys::kill(pid, 9) };
            let _ = unsafe { sys::wait4(pid, &mut status, 0, &mut usage) };
            let stderr_bytes = reader.join().unwrap_or_default();
            drop(child);
            return Err(WorkloadError(format!(
                "lost child process for '{program}': {error}{}",
                stderr_suffix(&stderr_bytes)
            )));
        }
        if let Some(limit) = deadline {
            if Instant::now() >= limit {
                unsafe {
                    sys::kill(pid, 9);
                    sys::wait4(pid, &mut status, 0, &mut usage);
                }
                let stderr_bytes = reader.join().unwrap_or_default();
                drop(child);
                return Err(WorkloadError(format!(
                    "workload '{program}' exceeded {timeout}s{}",
                    stderr_suffix(&stderr_bytes)
                )));
            }
        }
        std::thread::sleep(Duration::from_millis(2));
    }
    let stderr_bytes = reader.join().unwrap_or_default();
    let stderr_tail = format_stderr_tail(&stderr_bytes);
    drop(child);
    let code = exitcode(status);
    let peak = usage.ru_maxrss as f64 / KB_PER_MB;
    Ok((code, peak, "os.wait4(ru_maxrss)".to_string(), stderr_tail))
}

fn run_timed(
    time_binary: &str,
    command: &[String],
    timeout: i64,
) -> Result<(i32, Option<f64>, String, String), WorkloadError> {
    let mut child = Command::new(time_binary)
        .arg("-v")
        .args(command)
        .stdin(Stdio::inherit())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|error| WorkloadError(format!("cannot execute '{time_binary}': {error}")))?;
    let stderr_pipe = child.stderr.take();
    let reader = std::thread::spawn(move || match stderr_pipe {
        Some(pipe) => read_bounded_tail(pipe, STDERR_TAIL_MAX_BYTES),
        None => Vec::new(),
    });
    let deadline = Instant::now() + Duration::from_secs(timeout.max(0) as u64);
    let mut timed_out = false;
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break Some(status),
            Ok(None) => {
                if timeout > 0 && Instant::now() >= deadline {
                    timed_out = true;
                    let _ = child.kill();
                    let _ = child.wait();
                    break None;
                }
                std::thread::sleep(Duration::from_millis(2));
            }
            Err(_) => {
                let _ = child.kill();
                let _ = child.wait();
                break None;
            }
        }
    };
    let stderr_bytes = reader.join().unwrap_or_default();
    let stderr_text = String::from_utf8_lossy(&stderr_bytes);
    let stderr_tail = format_stderr_tail(&stderr_bytes);
    if timed_out {
        return Err(WorkloadError(format!(
            "timed workload exceeded {timeout}s: timed out{}",
            stderr_suffix(&stderr_bytes)
        )));
    }
    let code = match status {
        Some(status) => status.code().unwrap_or(-1),
        None => -1,
    };
    let peak = parse_time_stderr(&stderr_text);
    Ok((code, peak, "/usr/bin/time -v".to_string(), stderr_tail))
}

pub fn run_once(
    env: &Environment,
    fields: &BTreeMap<String, String>,
    timeout: i64,
    prefer_time: bool,
) -> Result<Value, WorkloadError> {
    let template = env.workload_template.clone().unwrap_or_default();
    let command = format_command_str(&template, fields)?;
    let before = env.server_pid.and_then(read_proc_rss);
    let mut source = "proc:/proc/<pid>/status".to_string();
    let exit_code: i64;
    let peak: f64;
    let baseline: f64;
    let returned: f64;
    let mut stderr_tail = String::new();
    if let Some(pid) = env.server_pid {
        let (code, _, _, tail) = run_process(&command, timeout)?;
        exit_code = code as i64;
        stderr_tail = tail;
        let after = read_proc_rss(pid).ok_or_else(|| {
            WorkloadError(format!("server PID {pid} vanished during the workload"))
        })?;
        peak = after.1;
        baseline = before.map(|values| values.0).unwrap_or(0.0);
        returned = after.0;
    } else {
        let process_peak: Option<f64>;
        if prefer_time {
            if let Some(time_binary) = &env.time_binary {
                let (code, timed_peak, timed_source, tail) =
                    run_timed(time_binary, &command, timeout)?;
                exit_code = code as i64;
                process_peak = timed_peak;
                source = timed_source;
                stderr_tail = tail;
            } else {
                let (code, waited_peak, waited_source, tail) =
                    run_process(&command, timeout)?;
                exit_code = code as i64;
                process_peak = Some(waited_peak);
                source = waited_source;
                stderr_tail = tail;
            }
        } else {
            let (code, waited_peak, waited_source, tail) = run_process(&command, timeout)?;
            exit_code = code as i64;
            process_peak = Some(waited_peak);
            source = waited_source;
            stderr_tail = tail;
        }
        let Some(process_peak) = process_peak else {
            let label = command.first().cloned().unwrap_or_default();
            return Err(WorkloadError(format!(
                "/usr/bin/time -v produced no peak RSS for '{label}'"
            )));
        };
        peak = process_peak;
        baseline = process_peak;
        returned = process_peak;
    }
    Ok(json!({
        "exit_code": exit_code,
        "peak_rss_mb": Value::from(round_digits(peak, 2)),
        "baseline_rss_mb": Value::from(round_digits(baseline, 2)),
        "return_rss_mb": Value::from(round_digits(returned, 2)),
        "rss_source": source,
        "stderr_tail": stderr_tail,
    }))
}

pub fn run_soak(
    env: &Environment,
    fields: &BTreeMap<String, String>,
    cycles: i64,
    timeout: i64,
    prefer_time: bool,
) -> Result<Value, WorkloadError> {
    if cycles < 1 {
        return Err(WorkloadError("cycles must be positive".to_string()));
    }
    let mut samples: Vec<Value> = Vec::new();
    for index in 0..cycles {
        let mut iteration = fields.clone();
        iteration.insert("mode".to_string(), "soak".to_string());
        iteration.insert("iteration".to_string(), (index + 1).to_string());
        samples.push(run_once(env, &iteration, timeout, prefer_time)?);
    }
    let first = samples.first().cloned().unwrap_or(Value::Null);
    let last = samples.last().cloned().unwrap_or(Value::Null);
    let mut peak = 0.0f64;
    let mut exit_code = 0i64;
    for sample in &samples {
        let sample_peak = sample.get("peak_rss_mb").and_then(Value::as_f64).unwrap_or(0.0);
        if sample_peak > peak {
            peak = sample_peak;
        }
        let sample_exit = sample.get("exit_code").and_then(Value::as_i64).unwrap_or(0);
        if sample_exit > exit_code {
            exit_code = sample_exit;
        }
    }
    let first_peak = first.get("peak_rss_mb").and_then(Value::as_f64).unwrap_or(0.0);
    let last_peak = last.get("peak_rss_mb").and_then(Value::as_f64).unwrap_or(0.0);
    let growth = (last_peak - first_peak).max(0.0);
    Ok(json!({
        "exit_code": exit_code,
        "peak_rss_mb": Value::from(round_digits(peak, 2)),
        "baseline_rss_mb": first.get("baseline_rss_mb").cloned().unwrap_or(Value::Null),
        "return_rss_mb": last.get("return_rss_mb").cloned().unwrap_or(Value::Null),
        "session_cache_growth_mb": Value::from(round_digits(growth, 2)),
        "rss_source": last.get("rss_source").cloned().unwrap_or(Value::Null),
        "cycles": cycles,
    }))
}
