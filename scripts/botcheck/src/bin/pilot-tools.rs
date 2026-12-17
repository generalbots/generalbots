//! Offline pilot tooling: capacity snapshots, cohort gates, security sign-off
//! and build-pinned sign-off evidence.
//!
//! Subcommands mirror the Python script stems:
//! `pilot_capacity_snapshot`, `pilot_cohort`, `pilot_security_signoff` and
//! `pilot_signoff_evidence` (the `pilot_signoff` package is folded into the
//! last one).

use regex::Regex;
use serde_json::{Map, Value};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fmt::Write as FmtWrite;
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

// ---------------------------------------------------------------------------
// Shared helpers
// ---------------------------------------------------------------------------

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn now_epoch() -> f64 {
    match SystemTime::now().duration_since(UNIX_EPOCH) {
        Ok(d) => d.as_secs_f64(),
        Err(_) => 0.0,
    }
}

fn round_places(value: f64, places: i32) -> f64 {
    if !value.is_finite() {
        return value;
    }
    let factor = 10f64.powi(places);
    let scaled = value * factor;
    let lower = scaled.floor();
    let diff = scaled - lower;
    let rounded = if (diff - 0.5).abs() < f64::EPSILON {
        if (lower as i64) % 2 == 0 {
            lower
        } else {
            lower + 1.0
        }
    } else if diff > 0.5 {
        lower + 1.0
    } else {
        lower
    };
    rounded / factor
}

fn jnum(value: f64) -> Value {
    match serde_json::Number::from_f64(value) {
        Some(number) => Value::Number(number),
        None => Value::Null,
    }
}

fn object() -> Map<String, Value> {
    Map::new()
}

fn obj(entries: Vec<(&str, Value)>) -> Value {
    let mut map = object();
    for (key, value) in entries {
        map.insert(key.to_string(), value);
    }
    Value::Object(map)
}

fn py_repr_str(value: &str) -> String {
    let escaped = value.replace('\\', "\\\\").replace('\'', "\\'");
    format!("'{escaped}'")
}

fn py_repr_value(value: &Value) -> String {
    match value {
        Value::Null => "None".to_string(),
        Value::Bool(true) => "True".to_string(),
        Value::Bool(false) => "False".to_string(),
        Value::Number(n) => n.to_string(),
        Value::String(s) => py_repr_str(s),
        _ => py_str_value(value),
    }
}

fn py_str_value(value: &Value) -> String {
    match value {
        Value::Null => "None".to_string(),
        Value::Bool(true) => "True".to_string(),
        Value::Bool(false) => "False".to_string(),
        Value::Number(n) => n.to_string(),
        Value::String(s) => s.clone(),
        other => serde_json::to_string(other).unwrap_or_else(|_| "None".to_string()),
    }
}

fn value_to_py_string(value: Option<&Value>) -> String {
    match value {
        None | Some(Value::Null) => String::new(),
        Some(Value::String(s)) => s.clone(),
        Some(other) => py_str_value(other),
    }
}

fn value_display(value: &Value) -> String {
    match value {
        Value::Null => "None".to_string(),
        Value::Bool(true) => "True".to_string(),
        Value::Bool(false) => "False".to_string(),
        Value::String(s) => s.clone(),
        Value::Number(n) => n.to_string(),
        other => serde_json::to_string(other).unwrap_or_default(),
    }
}

// ---------------------------------------------------------------------------
// Python-compatible JSON rendering
// ---------------------------------------------------------------------------

fn escape_json_string(text: &str, out: &mut String) {
    out.push('"');
    for ch in text.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\x08' => out.push_str("\\b"),
            '\x0c' => out.push_str("\\f"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                let _ = write!(out, "\\u{:04x}", c as u32);
            }
            c if (c as u32) < 0x7f => out.push(c),
            c => {
                let code = c as u32;
                if code <= 0xffff {
                    let _ = write!(out, "\\u{:04x}", code);
                } else {
                    let adjusted = code - 0x10000;
                    let high = 0xd800 + (adjusted >> 10);
                    let low = 0xdc00 + (adjusted & 0x3ff);
                    let _ = write!(out, "\\u{:04x}\\u{:04x}", high, low);
                }
            }
        }
    }
    out.push('"');
}

fn python_number(value: &serde_json::Number) -> String {
    if let Some(i) = value.as_i64() {
        return i.to_string();
    }
    if let Some(u) = value.as_u64() {
        return u.to_string();
    }
    if let Some(f) = value.as_f64() {
        let mut text = format!("{f}");
        if !text.contains('.') && !text.contains('e') && !text.contains('E') {
            text.push_str(".0");
        }
        return text;
    }
    value.to_string()
}

fn python_json_compact_into(value: &Value, out: &mut String) {
    match value {
        Value::Null => out.push_str("null"),
        Value::Bool(true) => out.push_str("true"),
        Value::Bool(false) => out.push_str("false"),
        Value::Number(n) => out.push_str(&python_number(n)),
        Value::String(s) => escape_json_string(s, out),
        Value::Array(items) => {
            out.push('[');
            for (index, item) in items.iter().enumerate() {
                if index > 0 {
                    out.push(',');
                }
                python_json_compact_into(item, out);
            }
            out.push(']');
        }
        Value::Object(map) => {
            out.push('{');
            let mut keys: Vec<&String> = map.keys().collect();
            keys.sort();
            for (index, key) in keys.iter().enumerate() {
                if index > 0 {
                    out.push(',');
                }
                escape_json_string(key, out);
                out.push(':');
                if let Some(item) = map.get(*key) {
                    python_json_compact_into(item, out);
                }
            }
            out.push('}');
        }
    }
}

fn python_json_compact(value: &Value) -> String {
    let mut out = String::new();
    python_json_compact_into(value, &mut out);
    out
}

fn indent(out: &mut String, level: usize) {
    for _ in 0..level * 2 {
        out.push(' ');
    }
}

fn python_json_pretty_into(value: &Value, level: usize, out: &mut String) {
    match value {
        Value::Array(items) => {
            if items.is_empty() {
                out.push_str("[]");
                return;
            }
            out.push_str("[\n");
            for (index, item) in items.iter().enumerate() {
                indent(out, level + 1);
                python_json_pretty_into(item, level + 1, out);
                if index + 1 < items.len() {
                    out.push(',');
                }
                out.push('\n');
            }
            indent(out, level);
            out.push(']');
        }
        Value::Object(map) => {
            if map.is_empty() {
                out.push_str("{}");
                return;
            }
            out.push_str("{\n");
            let mut keys: Vec<&String> = map.keys().collect();
            keys.sort();
            for (index, key) in keys.iter().enumerate() {
                indent(out, level + 1);
                escape_json_string(key, out);
                out.push_str(": ");
                if let Some(item) = map.get(*key) {
                    python_json_pretty_into(item, level + 1, out);
                }
                if index + 1 < keys.len() {
                    out.push(',');
                }
                out.push('\n');
            }
            indent(out, level);
            out.push('}');
        }
        Value::String(s) => escape_json_string(s, out),
        Value::Number(n) => out.push_str(&python_number(n)),
        Value::Bool(true) => out.push_str("true"),
        Value::Bool(false) => out.push_str("false"),
        Value::Null => out.push_str("null"),
    }
}

fn python_json_pretty(value: &Value) -> String {
    let mut out = String::new();
    python_json_pretty_into(value, 0, &mut out);
    out
}

fn write_json_file(path: &Path, value: &Value) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)
                .map_err(|error| format!("cannot create {}: {error}", parent.display()))?;
        }
    }
    let mut text = python_json_pretty(value);
    text.push('\n');
    fs::write(path, text).map_err(|error| format!("cannot write {}: {error}", path.display()))
}

// ---------------------------------------------------------------------------
// SHA-256 (std only)
// ---------------------------------------------------------------------------

fn sha256(data: &[u8]) -> [u8; 32] {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4,
        0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe,
        0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f,
        0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7,
        0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc,
        0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
        0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116,
        0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
        0xc67178f2,
    ];
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];
    let mut message = data.to_vec();
    let bit_len = (data.len() as u64).wrapping_mul(8);
    message.push(0x80);
    while message.len() % 64 != 56 {
        message.push(0);
    }
    message.extend_from_slice(&bit_len.to_be_bytes());
    for chunk in message.chunks(64) {
        let mut w = [0u32; 64];
        for (i, word) in w.iter_mut().take(16).enumerate() {
            let start = i * 4;
            if start + 4 <= chunk.len() {
                *word = u32::from_be_bytes([
                    chunk[start],
                    chunk[start + 1],
                    chunk[start + 2],
                    chunk[start + 3],
                ]);
            }
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }
        let mut a = h[0];
        let mut b = h[1];
        let mut c = h[2];
        let mut d = h[3];
        let mut e = h[4];
        let mut f = h[5];
        let mut g = h[6];
        let mut hh = h[7];
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let temp1 = hh
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let temp2 = s0.wrapping_add(maj);
            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(temp1);
            d = c;
            c = b;
            b = a;
            a = temp1.wrapping_add(temp2);
        }
        h[0] = h[0].wrapping_add(a);
        h[1] = h[1].wrapping_add(b);
        h[2] = h[2].wrapping_add(c);
        h[3] = h[3].wrapping_add(d);
        h[4] = h[4].wrapping_add(e);
        h[5] = h[5].wrapping_add(f);
        h[6] = h[6].wrapping_add(g);
        h[7] = h[7].wrapping_add(hh);
    }
    let mut out = [0u8; 32];
    for (i, word) in h.iter().enumerate() {
        out[i * 4..i * 4 + 4].copy_from_slice(&word.to_be_bytes());
    }
    out
}

fn sha256_hex(data: &[u8]) -> String {
    let digest = sha256(data);
    let mut out = String::with_capacity(64);
    for byte in digest {
        let _ = write!(out, "{byte:02x}");
    }
    out
}

fn sha256_hex_prefix16(data: &[u8]) -> String {
    let digest = sha256(data);
    let mut out = String::with_capacity(16);
    for byte in digest.iter().take(8) {
        let _ = write!(out, "{byte:02x}");
    }
    out
}

// ---------------------------------------------------------------------------
// Date and time helpers
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Date {
    year: i32,
    month: u32,
    day: u32,
}

fn is_leap(year: i32) -> bool {
    (year % 4 == 0 && year % 100 != 0) || year % 400 == 0
}

fn days_in_month(year: i32, month: u32) -> u32 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 => {
            if is_leap(year) {
                29
            } else {
                28
            }
        }
        _ => 0,
    }
}

fn days_from_civil(year: i32, month: u32, day: u32) -> i64 {
    let y = if month <= 2 { year - 1 } else { year } as i64;
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let m = month as i64;
    let d = day as i64;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + doe - 719468
}

fn civil_from_days(days: i64) -> Date {
    let z = days + 719468;
    let era = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    Date {
        year: (y + if m <= 2 { 1 } else { 0 }) as i32,
        month: m as u32,
        day: d as u32,
    }
}

impl Date {
    fn new(year: i32, month: u32, day: u32) -> Option<Self> {
        if !(1..=12).contains(&month) || day == 0 || day > days_in_month(year, month) {
            return None;
        }
        if !(1..=9999).contains(&year) {
            return None;
        }
        Some(Self { year, month, day })
    }

    fn parse(value: &str) -> Option<Self> {
        let bytes = value.as_bytes();
        if bytes.len() != 10 || bytes[4] != b'-' || bytes[7] != b'-' {
            return None;
        }
        let year: i32 = value.get(0..4)?.parse().ok()?;
        let month: u32 = value.get(5..7)?.parse().ok()?;
        let day: u32 = value.get(8..10)?.parse().ok()?;
        if !value.chars().enumerate().all(|(i, c)| {
            i == 4 || i == 7 || c.is_ascii_digit()
        }) {
            return None;
        }
        Self::new(year, month, day)
    }

    fn iso(&self) -> String {
        format!("{:04}-{:02}-{:02}", self.year, self.month, self.day)
    }

    fn ordinal(&self) -> i64 {
        days_from_civil(self.year, self.month, self.day)
    }
}

fn current_date() -> Date {
    let days = (now_epoch() / 86400.0).floor() as i64;
    civil_from_days(days)
}

fn parse_date_value(value: Option<&Value>) -> Option<Date> {
    match value {
        Some(Value::String(s)) => Date::parse(s),
        _ => None,
    }
}

/// Parse an ISO-8601 instant (naive values are UTC) into epoch seconds.
fn parse_instant(value: &str) -> Option<f64> {
    let bytes = value.as_bytes();
    if bytes.len() < 10 {
        return None;
    }
    let date = Date::parse(value.get(0..10)?)?;
    let mut seconds = date.ordinal() as f64 * 86400.0;
    if bytes.len() == 10 {
        return Some(seconds);
    }
    let sep = bytes[10];
    if sep != b'T' && sep != b't' && sep != b' ' {
        return None;
    }
    let rest = value.get(11..)?;
    let (time_part, offset_seconds) = split_timezone(rest)?;
    let mut parts = time_part.split(':');
    let hour: f64 = parts.next()?.parse().ok()?;
    let minute: f64 = parts.next()?.parse().ok()?;
    let (second, fraction) = match parts.next() {
        Some(sec) => {
            if let Some((whole, frac)) = sec.split_once('.') {
                let s: f64 = whole.parse().ok()?;
                let mut padded = String::from("0.");
                for ch in frac.chars().take(9) {
                    if !ch.is_ascii_digit() {
                        return None;
                    }
                    padded.push(ch);
                }
                let f: f64 = padded.parse().ok()?;
                (s, f)
            } else {
                (sec.parse().ok()?, 0.0)
            }
        }
        None => return None,
    };
    if parts.next().is_some() {
        return None;
    }
    if !(0.0..24.0).contains(&hour) || !(0.0..60.0).contains(&minute) || !(0.0..61.0).contains(&second)
    {
        return None;
    }
    seconds += hour * 3600.0 + minute * 60.0 + second + fraction;
    seconds -= offset_seconds as f64;
    Some(seconds)
}

fn split_timezone(rest: &str) -> Option<(&str, i32)> {
    if let Some(stripped) = rest.strip_suffix('Z').or_else(|| rest.strip_suffix('z')) {
        return Some((stripped, 0));
    }
    if let Some(pos) = rest.find(['+', '-']) {
        let time_part = rest.get(..pos)?;
        let zone = rest.get(pos..)?;
        let sign = if zone.starts_with('+') { 1 } else { -1 };
        let zone = zone.get(1..)?;
        let (hours, minutes): (i32, i32) = if let Some((h, m)) = zone.split_once(':') {
            (h.parse().ok()?, m.parse().ok()?)
        } else if zone.len() == 4 {
            (zone.get(0..2)?.parse().ok()?, zone.get(2..4)?.parse().ok()?)
        } else if zone.len() == 2 {
            (zone.parse().ok()?, 0)
        } else {
            return None;
        };
        if !(0..=23).contains(&hours) || !(0..=59).contains(&minutes) {
            return None;
        }
        return Some((time_part, sign * (hours * 3600 + minutes * 60)));
    }
    Some((rest, 0))
}

fn parse_moment_value(value: Option<&Value>) -> Option<f64> {
    match value {
        Some(Value::String(s)) => parse_instant(&s.replace('Z', "+00:00")),
        _ => None,
    }
}

fn format_iso_utc(epoch: f64) -> String {
    let total = epoch.floor() as i64;
    let days = total.div_euclid(86400);
    let secs = total.rem_euclid(86400);
    let date = civil_from_days(days);
    let hour = secs / 3600;
    let minute = (secs % 3600) / 60;
    let second = secs % 60;
    let micros = ((epoch - epoch.floor()) * 1_000_000.0).round() as i64;
    let mut out = format!(
        "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}",
        date.year, date.month, date.day, hour, minute, second
    );
    if micros > 0 {
        let _ = write!(out, ".{:06}", micros);
    }
    out.push_str("+00:00");
    out
}

// ---------------------------------------------------------------------------
// Pilot capacity snapshot (#3772)
// ---------------------------------------------------------------------------

mod capacity {
    use super::*;

    pub const SCHEMA: &str = "generalbots.pilot.capacity-snapshot/1.0";
    pub const RUNBOOK: &str =
        "botbook/src/10-configuration-deployment/operations/runbook-disk-and-queue.md";
    pub const CPU_PAUSE_THRESHOLD: f64 = 80.0;
    pub const RAM_PAUSE_THRESHOLD: f64 = 85.0;
    pub const DISK_PAUSE_THRESHOLD: f64 = 90.0;
    pub const RAM_PER_FREE_ACCOUNT_MB: f64 = 128.0;
    pub const RAM_PER_SHARED_ACCOUNT_MB: f64 = 512.0;
    pub const FREE_RAM_ALLOCATION_FRACTION: f64 = 0.70;
    pub const SAMPLE_INTERVAL_SECONDS: f64 = 10.0;
    pub const SNAPSHOT_TTL_SECONDS: f64 = 30.0;
    pub const MAX_SNAPSHOT_TTL_SECONDS: f64 = 300.0;
    pub const RETRY_AFTER_SECONDS: i64 = 300;
    pub const HEALTHY: &str = "healthy";
    pub const WARNING: &str = "warning";
    pub const CRITICAL: &str = "critical";
    pub const UNKNOWN: &str = "unknown";
    pub const ALLOWED: &str = "allowed";
    pub const PAUSED: &str = "paused";
    pub const MEASUREMENT_UNAVAILABLE: &str = "measurement_unavailable";
    pub const CPU_PRESSURE: &str = "cpu_pressure";
    pub const RAM_PRESSURE: &str = "ram_pressure";
    pub const DISK_PRESSURE: &str = "disk_pressure";
    pub const HEALTHY_REASON: &str = "healthy";
    pub const REASONS: [&str; 5] = [
        HEALTHY_REASON,
        CPU_PRESSURE,
        RAM_PRESSURE,
        DISK_PRESSURE,
        MEASUREMENT_UNAVAILABLE,
    ];
    pub const DECISIONS: [&str; 2] = [ALLOWED, PAUSED];

    #[derive(Clone, Debug, PartialEq)]
    pub enum CapacityError {
        General(String),
        Sample(String),
    }

    impl CapacityError {
        pub fn message(&self) -> &str {
            match self {
                Self::General(m) | Self::Sample(m) => m,
            }
        }
    }

    impl std::fmt::Display for CapacityError {
        fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            f.write_str(self.message())
        }
    }

    fn finite_value(value: Option<&Value>, where_: &str) -> Result<f64, CapacityError> {
        let number = match value {
            Some(Value::Number(n)) => n.as_f64(),
            _ => None,
        };
        let number = number.ok_or_else(|| {
            CapacityError::Sample(format!("{where_} must be a finite number"))
        })?;
        if !number.is_finite() {
            return Err(CapacityError::Sample(format!(
                "{where_} must be a finite number"
            )));
        }
        Ok(number)
    }

    fn non_negative(value: Option<&Value>, where_: &str) -> Result<f64, CapacityError> {
        let number = finite_value(value, where_)?;
        if number < 0.0 {
            return Err(CapacityError::Sample(format!(
                "{where_} must be non-negative"
            )));
        }
        Ok(number)
    }

    fn percentage(value: Option<&Value>, where_: &str) -> Result<f64, CapacityError> {
        let number = finite_value(value, where_)?;
        if !(0.0..=100.0).contains(&number) {
            return Err(CapacityError::Sample(format!(
                "{where_} must be between 0 and 100"
            )));
        }
        Ok(number)
    }

    fn rounded_age(value: Option<f64>) -> Option<f64> {
        value.map(|v| round_places(v, 2))
    }

    fn env_number(
        env: &BTreeMap<String, String>,
        key: &str,
        fallback: f64,
        minimum: f64,
        maximum: f64,
    ) -> f64 {
        let raw = match env.get(key) {
            Some(text) => text.trim(),
            None => return fallback,
        };
        let value: f64 = match raw.parse() {
            Ok(v) => v,
            Err(_) => return fallback,
        };
        if !value.is_finite() || value < minimum || value > maximum {
            return fallback;
        }
        value
    }

    #[derive(Clone, Debug, PartialEq)]
    pub struct CapacityConfig {
        pub cpu_pause_threshold: f64,
        pub ram_pause_threshold: f64,
        pub disk_pause_threshold: f64,
        pub ram_per_free_account_mb: f64,
        pub ram_per_shared_account_mb: f64,
        pub free_ram_allocation_fraction: f64,
        pub sample_interval_seconds: f64,
        pub snapshot_ttl_seconds: f64,
    }

    impl Default for CapacityConfig {
        fn default() -> Self {
            Self {
                cpu_pause_threshold: CPU_PAUSE_THRESHOLD,
                ram_pause_threshold: RAM_PAUSE_THRESHOLD,
                disk_pause_threshold: DISK_PAUSE_THRESHOLD,
                ram_per_free_account_mb: RAM_PER_FREE_ACCOUNT_MB,
                ram_per_shared_account_mb: RAM_PER_SHARED_ACCOUNT_MB,
                free_ram_allocation_fraction: FREE_RAM_ALLOCATION_FRACTION,
                sample_interval_seconds: SAMPLE_INTERVAL_SECONDS,
                snapshot_ttl_seconds: SNAPSHOT_TTL_SECONDS,
            }
        }
    }

    impl CapacityConfig {
        pub fn new(
            cpu_pause_threshold: f64,
            ram_pause_threshold: f64,
            disk_pause_threshold: f64,
            ram_per_free_account_mb: f64,
            ram_per_shared_account_mb: f64,
            free_ram_allocation_fraction: f64,
            sample_interval_seconds: f64,
            snapshot_ttl_seconds: f64,
        ) -> Result<Self, CapacityError> {
            let config = Self {
                cpu_pause_threshold,
                ram_pause_threshold,
                disk_pause_threshold,
                ram_per_free_account_mb,
                ram_per_shared_account_mb,
                free_ram_allocation_fraction,
                sample_interval_seconds,
                snapshot_ttl_seconds,
            };
            let problems = config.problems();
            if !problems.is_empty() {
                return Err(CapacityError::General(problems.join("; ")));
            }
            Ok(config)
        }

        pub fn problems(&self) -> Vec<String> {
            let mut problems = Vec::new();
            for (name, value) in [
                ("cpu_pause_threshold", self.cpu_pause_threshold),
                ("ram_pause_threshold", self.ram_pause_threshold),
                ("disk_pause_threshold", self.disk_pause_threshold),
            ] {
                if !value.is_finite() || !(0.0..=100.0).contains(&value) {
                    problems.push(format!(
                        "{name} must be a percentage between 0 and 100"
                    ));
                }
            }
            for (name, value) in [
                ("ram_per_free_account_mb", self.ram_per_free_account_mb),
                ("ram_per_shared_account_mb", self.ram_per_shared_account_mb),
                ("sample_interval_seconds", self.sample_interval_seconds),
                ("snapshot_ttl_seconds", self.snapshot_ttl_seconds),
            ] {
                if !value.is_finite() || value <= 0.0 {
                    problems.push(format!("{name} must be positive"));
                }
            }
            if !self.free_ram_allocation_fraction.is_finite()
                || !(self.free_ram_allocation_fraction > 0.0
                    && self.free_ram_allocation_fraction <= 1.0)
            {
                problems.push("free_ram_allocation_fraction must be in (0, 1]".to_string());
            }
            if self.snapshot_ttl_seconds < self.sample_interval_seconds {
                problems.push(
                    "snapshot_ttl_seconds must not be shorter than the sample interval"
                        .to_string(),
                );
            }
            if self.snapshot_ttl_seconds > MAX_SNAPSHOT_TTL_SECONDS {
                problems.push(format!(
                    "snapshot_ttl_seconds must not exceed {}",
                    MAX_SNAPSHOT_TTL_SECONDS
                ));
            }
            problems
        }

        pub fn from_env_map(env: &BTreeMap<String, String>) -> Result<Self, CapacityError> {
            let interval = env_number(
                env,
                "SAAS_CAPACITY_SAMPLE_INTERVAL_SECONDS",
                SAMPLE_INTERVAL_SECONDS,
                1.0,
                300.0,
            );
            let mut ttl = env_number(
                env,
                "SAAS_CAPACITY_SNAPSHOT_TTL_SECONDS",
                SNAPSHOT_TTL_SECONDS,
                2.0,
                MAX_SNAPSHOT_TTL_SECONDS,
            );
            if ttl < interval {
                ttl = SNAPSHOT_TTL_SECONDS.max(interval);
            }
            Self::new(
                env_number(env, "SAAS_CPU_PAUSE_THRESHOLD", CPU_PAUSE_THRESHOLD, 0.0, 100.0),
                env_number(env, "SAAS_RAM_PAUSE_THRESHOLD", RAM_PAUSE_THRESHOLD, 0.0, 100.0),
                env_number(
                    env,
                    "SAAS_DISK_PAUSE_THRESHOLD",
                    DISK_PAUSE_THRESHOLD,
                    0.0,
                    100.0,
                ),
                RAM_PER_FREE_ACCOUNT_MB,
                RAM_PER_SHARED_ACCOUNT_MB,
                FREE_RAM_ALLOCATION_FRACTION,
                interval,
                ttl,
            )
        }

        pub fn from_env() -> Result<Self, CapacityError> {
            let mut env = BTreeMap::new();
            for (key, value) in std::env::vars() {
                env.insert(key, value);
            }
            Self::from_env_map(&env)
        }

        pub fn with_ttl(ttl: f64, interval: f64) -> Result<Self, CapacityError> {
            Self::new(
                CPU_PAUSE_THRESHOLD,
                RAM_PAUSE_THRESHOLD,
                DISK_PAUSE_THRESHOLD,
                RAM_PER_FREE_ACCOUNT_MB,
                RAM_PER_SHARED_ACCOUNT_MB,
                FREE_RAM_ALLOCATION_FRACTION,
                interval,
                ttl,
            )
        }
    }

    #[derive(Clone, Debug, PartialEq)]
    pub struct HostSample {
        pub cpu_pct: f64,
        pub cpu_cores: i64,
        pub ram_total_gb: f64,
        pub ram_used_gb: f64,
        pub ram_free_gb: f64,
        pub disk_total_gb: f64,
        pub disk_used_gb: f64,
        pub disk_available_gb: f64,
        pub sampler_error: Option<String>,
    }

    impl HostSample {
        pub fn validate(&self) -> Result<(), CapacityError> {
            if !self.cpu_pct.is_finite() || !(0.0..=100.0).contains(&self.cpu_pct) {
                return Err(CapacityError::Sample(
                    "cpu_pct must be between 0 and 100".to_string(),
                ));
            }
            if self.cpu_cores < 1 {
                return Err(CapacityError::Sample(
                    "cpu_cores must be a positive integer".to_string(),
                ));
            }
            for (name, value) in [
                ("ram_total_gb", self.ram_total_gb),
                ("ram_used_gb", self.ram_used_gb),
                ("ram_free_gb", self.ram_free_gb),
                ("disk_total_gb", self.disk_total_gb),
                ("disk_used_gb", self.disk_used_gb),
                ("disk_available_gb", self.disk_available_gb),
            ] {
                if !value.is_finite() {
                    return Err(CapacityError::Sample(format!(
                        "{name} must be a finite number"
                    )));
                }
                if value < 0.0 {
                    return Err(CapacityError::Sample(format!(
                        "{name} must be non-negative"
                    )));
                }
            }
            if self.ram_used_gb > self.ram_total_gb {
                return Err(CapacityError::Sample(
                    "ram_used_gb cannot exceed ram_total_gb".to_string(),
                ));
            }
            if self.ram_free_gb > self.ram_total_gb {
                return Err(CapacityError::Sample(
                    "ram_free_gb cannot exceed ram_total_gb".to_string(),
                ));
            }
            if self.disk_used_gb > self.disk_total_gb {
                return Err(CapacityError::Sample(
                    "disk_used_gb cannot exceed disk_total_gb".to_string(),
                ));
            }
            if self.disk_available_gb > self.disk_total_gb {
                return Err(CapacityError::Sample(
                    "disk_available_gb cannot exceed disk_total_gb".to_string(),
                ));
            }
            if let Some(error) = &self.sampler_error {
                if error.trim().is_empty() {
                    return Err(CapacityError::Sample(
                        "sampler_error must be a non-empty string or None".to_string(),
                    ));
                }
            }
            Ok(())
        }

        pub fn ram_available_gb(&self) -> f64 {
            (self.ram_total_gb - self.ram_used_gb).max(0.0)
        }

        pub fn ram_used_pct(&self) -> f64 {
            if self.ram_total_gb != 0.0 {
                self.ram_used_gb / self.ram_total_gb * 100.0
            } else {
                0.0
            }
        }

        pub fn disk_used_pct(&self) -> f64 {
            if self.disk_total_gb != 0.0 {
                self.disk_used_gb / self.disk_total_gb * 100.0
            } else {
                0.0
            }
        }

        pub fn from_mapping(value: &Value) -> Result<Self, CapacityError> {
            let map = value.as_object().ok_or_else(|| {
                CapacityError::Sample("host sample must be a JSON object".to_string())
            })?;
            if let Some(error) = map.get("sampler_error") {
                let is_empty = match error {
                    Value::Null => true,
                    Value::String(s) => s.is_empty(),
                    _ => false,
                };
                if !is_empty {
                    return Err(CapacityError::Sample(py_str_value(error)));
                }
            }
            let required = [
                "cpu_pct",
                "ram_total_gb",
                "ram_used_gb",
                "ram_free_gb",
                "disk_total_gb",
                "disk_used_gb",
            ];
            let missing: Vec<&str> = required
                .iter()
                .filter(|key| !map.contains_key(**key))
                .copied()
                .collect();
            if !missing.is_empty() {
                return Err(CapacityError::Sample(format!(
                    "host sample is missing {}",
                    missing.join(", ")
                )));
            }
            let disk_total = non_negative(map.get("disk_total_gb"), "disk_total_gb")?;
            let disk_used = non_negative(map.get("disk_used_gb"), "disk_used_gb")?;
            let disk_available = match map.get("disk_available_gb") {
                Some(v) => non_negative(Some(v), "disk_available_gb")?,
                None => disk_total - disk_used,
            };
            let cores = match map.get("cpu_cores") {
                Some(v) => match v.as_i64() {
                    Some(n) if !v.is_boolean() => n,
                    _ => {
                        return Err(CapacityError::Sample(
                            "cpu_cores must be a positive integer".to_string(),
                        ))
                    }
                },
                None => std::thread::available_parallelism()
                    .map(|n| n.get() as i64)
                    .unwrap_or(1),
            };
            let sample = Self {
                cpu_pct: percentage(map.get("cpu_pct"), "cpu_pct")?,
                cpu_cores: cores,
                ram_total_gb: non_negative(map.get("ram_total_gb"), "ram_total_gb")?,
                ram_used_gb: non_negative(map.get("ram_used_gb"), "ram_used_gb")?,
                ram_free_gb: non_negative(map.get("ram_free_gb"), "ram_free_gb")?,
                disk_total_gb: disk_total,
                disk_used_gb: disk_used,
                disk_available_gb: disk_available,
                sampler_error: None,
            };
            sample.validate()?;
            Ok(sample)
        }

        pub fn from_dict(value: &Value) -> Result<Self, CapacityError> {
            Self::from_mapping(value)
        }

        pub fn to_dict(&self) -> Value {
            obj(vec![
                ("cpu_pct", jnum(round_places(self.cpu_pct, 4))),
                ("cpu_cores", Value::from(self.cpu_cores)),
                ("ram_total_gb", jnum(round_places(self.ram_total_gb, 4))),
                ("ram_used_gb", jnum(round_places(self.ram_used_gb, 4))),
                ("ram_free_gb", jnum(round_places(self.ram_free_gb, 4))),
                (
                    "ram_available_gb",
                    jnum(round_places(self.ram_available_gb(), 4)),
                ),
                ("disk_total_gb", jnum(round_places(self.disk_total_gb, 4))),
                ("disk_used_gb", jnum(round_places(self.disk_used_gb, 4))),
                (
                    "disk_available_gb",
                    jnum(round_places(self.disk_available_gb, 4)),
                ),
            ])
        }

        pub fn server_view(&self) -> Value {
            obj(vec![
                ("cpu_cores", Value::from(self.cpu_cores)),
                ("cpu_usage_pct", jnum(round_places(self.cpu_pct, 2))),
                ("ram_total_gb", jnum(round_places(self.ram_total_gb, 2))),
                ("ram_used_gb", jnum(round_places(self.ram_used_gb, 2))),
                (
                    "ram_available_gb",
                    jnum(round_places(self.ram_available_gb(), 2)),
                ),
                ("disk_total_gb", jnum(round_places(self.disk_total_gb, 2))),
                ("disk_used_gb", jnum(round_places(self.disk_used_gb, 2))),
                (
                    "disk_available_gb",
                    jnum(round_places(self.disk_available_gb, 2)),
                ),
            ])
        }
    }

    #[derive(Clone, Debug, PartialEq)]
    pub struct ProvisioningEstimate {
        pub raw_free_slots: i64,
        pub raw_shared_slots: i64,
        pub available_free_slots: i64,
        pub available_shared_slots: i64,
        pub allocatable_ram_mb: f64,
        pub unit: String,
        pub measured: bool,
    }

    impl ProvisioningEstimate {
        pub fn from_sample(sample: &HostSample, config: &CapacityConfig) -> Self {
            let allocatable_mb = sample.ram_free_gb * 1024.0 * config.free_ram_allocation_fraction;
            let raw_free = (allocatable_mb / config.ram_per_free_account_mb) as i64;
            let raw_shared = (allocatable_mb / config.ram_per_shared_account_mb) as i64;
            Self {
                raw_free_slots: raw_free,
                raw_shared_slots: raw_shared,
                available_free_slots: raw_free,
                available_shared_slots: raw_shared,
                allocatable_ram_mb: allocatable_mb,
                unit: "provisioning_estimate".to_string(),
                measured: false,
            }
        }

        pub fn observed(&self, load: &ObservedLoad) -> Self {
            Self {
                raw_free_slots: self.raw_free_slots,
                raw_shared_slots: self.raw_shared_slots,
                available_free_slots: (self.raw_free_slots
                    - load.active_free_accounts.max(0))
                .max(0),
                available_shared_slots: (self.raw_shared_slots
                    - load.active_shared_accounts.max(0))
                .max(0),
                allocatable_ram_mb: self.allocatable_ram_mb,
                unit: self.unit.clone(),
                measured: self.measured,
            }
        }

        pub fn to_dict(&self) -> Value {
            obj(vec![
                ("unit", Value::String(self.unit.clone())),
                ("measured", Value::Bool(self.measured)),
                (
                    "allocatable_ram_mb",
                    jnum(round_places(self.allocatable_ram_mb, 2)),
                ),
                ("raw_free_slots", Value::from(self.raw_free_slots)),
                ("raw_shared_slots", Value::from(self.raw_shared_slots)),
                (
                    "available_free_slots",
                    Value::from(self.available_free_slots),
                ),
                (
                    "available_shared_slots",
                    Value::from(self.available_shared_slots),
                ),
            ])
        }

        pub fn from_dict(value: Option<&Value>) -> Result<Self, CapacityError> {
            let map = value
                .and_then(Value::as_object)
                .ok_or_else(|| CapacityError::General("saas_capacity must be an object".to_string()))?;
            let field_int = |key: &str| -> Result<i64, CapacityError> {
                let raw = map.get(key).ok_or_else(|| {
                    CapacityError::General(format!("invalid saas_capacity: missing {key}"))
                })?;
                py_int_value(raw).ok_or_else(|| {
                    CapacityError::General(format!("invalid saas_capacity: bad {key}"))
                })
            };
            let raw_free = field_int("raw_free_slots")?;
            let raw_shared = field_int("raw_shared_slots")?;
            let available_free = field_int("available_free_slots")?;
            let available_shared = field_int("available_shared_slots")?;
            let allocatable = non_negative(map.get("allocatable_ram_mb"), "allocatable_ram_mb")
                .map_err(|e| CapacityError::General(format!("invalid saas_capacity: {}", e.message())))?;
            Ok(Self {
                raw_free_slots: raw_free,
                raw_shared_slots: raw_shared,
                available_free_slots: available_free,
                available_shared_slots: available_shared,
                allocatable_ram_mb: allocatable,
                unit: "provisioning_estimate".to_string(),
                measured: false,
            })
        }
    }

    fn py_int_value(value: &Value) -> Option<i64> {
        match value {
            Value::Bool(b) => Some(i64::from(*b)),
            Value::Number(n) => {
                if let Some(i) = n.as_i64() {
                    Some(i)
                } else {
                    n.as_f64().map(|f| f as i64)
                }
            }
            Value::String(s) => s.trim().parse::<i64>().ok(),
            _ => None,
        }
    }

    #[derive(Clone, Debug, PartialEq)]
    pub struct ObservedLoad {
        pub active_free_accounts: i64,
        pub active_shared_accounts: i64,
        pub admitted_active_sessions: i64,
        pub admitted_editors: i64,
        pub admitted_ai_turns: i64,
    }

    impl Default for ObservedLoad {
        fn default() -> Self {
            Self {
                active_free_accounts: 0,
                active_shared_accounts: 0,
                admitted_active_sessions: 0,
                admitted_editors: 0,
                admitted_ai_turns: 0,
            }
        }
    }

    impl ObservedLoad {
        pub fn validate(&self) -> Result<(), CapacityError> {
            for (name, value) in [
                ("active_free_accounts", self.active_free_accounts),
                ("active_shared_accounts", self.active_shared_accounts),
                ("admitted_active_sessions", self.admitted_active_sessions),
                ("admitted_editors", self.admitted_editors),
                ("admitted_ai_turns", self.admitted_ai_turns),
            ] {
                if value < 0 {
                    return Err(CapacityError::General(format!(
                        "{name} must be a non-negative integer"
                    )));
                }
            }
            Ok(())
        }
    }

    #[derive(Clone, Debug, PartialEq)]
    pub struct CapacitySnapshot {
        pub sampled_at: f64,
        pub ttl_seconds: f64,
        pub decision: String,
        pub reason: String,
        pub reasons: Vec<String>,
        pub capacity_health: String,
        pub pressure_index: f64,
        pub sample: HostSample,
        pub provisioning: ProvisioningEstimate,
    }

    impl CapacitySnapshot {
        pub fn age_seconds(&self, now: f64) -> f64 {
            (now - self.sampled_at).max(0.0)
        }

        pub fn is_fresh(&self, now: f64) -> bool {
            self.age_seconds(now) <= self.ttl_seconds
        }

        pub fn to_dict(&self) -> Value {
            obj(vec![
                ("schema", Value::String(SCHEMA.to_string())),
                ("sampled_at", jnum(round_places(self.sampled_at, 3))),
                ("ttl_seconds", jnum(round_places(self.ttl_seconds, 3))),
                ("decision", Value::String(self.decision.clone())),
                ("reason", Value::String(self.reason.clone())),
                (
                    "reasons",
                    Value::Array(
                        self.reasons
                            .iter()
                            .map(|r| Value::String(r.clone()))
                            .collect(),
                    ),
                ),
                (
                    "capacity_health",
                    Value::String(self.capacity_health.clone()),
                ),
                ("pressure_index", jnum(round_places(self.pressure_index, 2))),
                ("sample", self.sample.to_dict()),
                ("server", self.sample.server_view()),
                ("saas_capacity", self.provisioning.to_dict()),
            ])
        }

        pub fn from_dict(value: &Value) -> Result<Self, CapacityError> {
            let map = value.as_object().ok_or_else(|| {
                CapacityError::General("snapshot must be a JSON object".to_string())
            })?;
            if let Some(schema) = map.get("schema") {
                if !schema.is_null() && schema.as_str() != Some(SCHEMA) {
                    return Err(CapacityError::General(format!(
                        "snapshot schema must be {SCHEMA}"
                    )));
                }
            }
            let decision = map.get("decision").and_then(Value::as_str);
            if !decision.map(|d| DECISIONS.contains(&d)).unwrap_or(false) {
                return Err(CapacityError::General(
                    "snapshot decision must be allowed or paused".to_string(),
                ));
            }
            let reason = map.get("reason").and_then(Value::as_str);
            let reason = match reason {
                Some(r) if REASONS.contains(&r) => r,
                other => {
                    return Err(CapacityError::General(format!(
                        "snapshot reason is not a known code: {}",
                        other
                            .map(|s| py_repr_str(s))
                            .unwrap_or_else(|| "None".to_string())
                    )))
                }
            };
            let reasons_value = map.get("reasons");
            let reasons = match reasons_value {
                Some(Value::Array(items))
                    if items
                        .iter()
                        .all(|item| item.as_str().map(|s| REASONS.contains(&s)).unwrap_or(false)) =>
                {
                    items
                        .iter()
                        .filter_map(|item| item.as_str().map(str::to_string))
                        .collect::<Vec<_>>()
                }
                _ => {
                    return Err(CapacityError::General(
                        "snapshot reasons must be known reason codes".to_string(),
                    ))
                }
            };
            let health = map.get("capacity_health").and_then(Value::as_str);
            if !health
                .map(|h| [HEALTHY, WARNING, CRITICAL, UNKNOWN].contains(&h))
                .unwrap_or(false)
            {
                return Err(CapacityError::General(
                    "snapshot capacity_health is not known".to_string(),
                ));
            }
            let sampled_at = match map.get("sampled_at") {
                Some(v) => finite_value(Some(v), "sampled_at")?,
                None => {
                    return Err(CapacityError::General(
                        "snapshot is missing sampled_at".to_string(),
                    ))
                }
            };
            let ttl_seconds = match map.get("ttl_seconds") {
                Some(v) => non_negative(Some(v), "ttl_seconds")?,
                None => {
                    return Err(CapacityError::General(
                        "snapshot is missing ttl_seconds".to_string(),
                    ))
                }
            };
            let pressure = match map.get("pressure_index") {
                Some(v) => non_negative(Some(v), "pressure_index")?,
                None => {
                    return Err(CapacityError::General(
                        "snapshot is missing pressure_index".to_string(),
                    ))
                }
            };
            Ok(Self {
                sampled_at,
                ttl_seconds,
                decision: decision.unwrap_or(ALLOWED).to_string(),
                reason: reason.to_string(),
                reasons,
                capacity_health: health.unwrap_or(UNKNOWN).to_string(),
                pressure_index: pressure,
                sample: HostSample::from_dict(map.get("sample").unwrap_or(&Value::Null))?,
                provisioning: ProvisioningEstimate::from_dict(map.get("saas_capacity"))?,
            })
        }
    }

    pub fn build_snapshot(
        sample: &HostSample,
        sampled_at: f64,
        config: &CapacityConfig,
    ) -> Result<CapacitySnapshot, CapacityError> {
        if let Some(error) = &sample.sampler_error {
            return Err(CapacityError::Sample(error.clone()));
        }
        let ram_pct = sample.ram_used_pct();
        let disk_pct = sample.disk_used_pct();
        let mut reasons: Vec<String> = Vec::new();
        if sample.cpu_pct >= config.cpu_pause_threshold {
            reasons.push(CPU_PRESSURE.to_string());
        }
        if ram_pct >= config.ram_pause_threshold {
            reasons.push(RAM_PRESSURE.to_string());
        }
        if disk_pct >= config.disk_pause_threshold {
            reasons.push(DISK_PRESSURE.to_string());
        }
        let (decision, reason) = if !reasons.is_empty() {
            (PAUSED.to_string(), reasons[0].clone())
        } else {
            reasons = vec![HEALTHY_REASON.to_string()];
            (ALLOWED.to_string(), HEALTHY_REASON.to_string())
        };
        let pressure_index = sample.cpu_pct * 0.30 + ram_pct * 0.50 + disk_pct * 0.20;
        let health = if decision == PAUSED {
            CRITICAL
        } else if pressure_index < 60.0 {
            HEALTHY
        } else if pressure_index < 80.0 {
            WARNING
        } else {
            CRITICAL
        };
        Ok(CapacitySnapshot {
            sampled_at,
            ttl_seconds: config.snapshot_ttl_seconds,
            decision,
            reason,
            reasons,
            capacity_health: health.to_string(),
            pressure_index,
            sample: sample.clone(),
            provisioning: ProvisioningEstimate::from_sample(sample, config),
        })
    }

    #[derive(Clone, Debug, PartialEq)]
    pub struct CapacityView {
        pub snapshot: Option<CapacitySnapshot>,
        pub decision: String,
        pub reason: String,
        pub reasons: Vec<String>,
        pub sample_age_seconds: Option<f64>,
        pub last_sample_error: Option<String>,
        pub source: String,
    }

    impl CapacityView {
        pub fn signups_allowed(&self) -> bool {
            self.decision == ALLOWED
        }

        pub fn capacity_health(&self) -> String {
            match &self.snapshot {
                Some(snapshot) => snapshot.capacity_health.clone(),
                None => UNKNOWN.to_string(),
            }
        }

        pub fn operator_status(&self, load: Option<&ObservedLoad>) -> Value {
            let default_load = ObservedLoad::default();
            let load = load.unwrap_or(&default_load);
            let estimate = self
                .snapshot
                .as_ref()
                .map(|snapshot| snapshot.provisioning.observed(load));
            let null_or_slots = |picker: fn(&ProvisioningEstimate) -> i64| -> Value {
                match &estimate {
                    Some(est) => Value::from(picker(est)),
                    None => Value::Null,
                }
            };
            let pressure = match &self.snapshot {
                Some(snapshot) => jnum(round_places(snapshot.pressure_index, 2)),
                None => Value::Null,
            };
            obj(vec![
                ("source", Value::String(self.source.clone())),
                (
                    "sample_age_seconds",
                    match self.sample_age_seconds {
                        Some(age) => jnum(round_places(age, 2)),
                        None => Value::Null,
                    },
                ),
                ("decision", Value::String(self.decision.clone())),
                ("reason", Value::String(self.reason.clone())),
                (
                    "reasons",
                    Value::Array(
                        self.reasons
                            .iter()
                            .map(|r| Value::String(r.clone()))
                            .collect(),
                    ),
                ),
                ("capacity_health", Value::String(self.capacity_health())),
                ("runbook", Value::String(RUNBOOK.to_string())),
                (
                    "last_sample_error",
                    match &self.last_sample_error {
                        Some(err) => Value::String(err.clone()),
                        None => Value::Null,
                    },
                ),
                (
                    "server",
                    match &self.snapshot {
                        Some(snapshot) => snapshot.sample.server_view(),
                        None => Value::Null,
                    },
                ),
                (
                    "saas_capacity",
                    obj(vec![
                        (
                            "unit",
                            Value::String("provisioning_estimate".to_string()),
                        ),
                        ("measured", Value::Bool(false)),
                        (
                            "available_free_slots",
                            null_or_slots(|e| e.available_free_slots),
                        ),
                        (
                            "available_shared_slots",
                            null_or_slots(|e| e.available_shared_slots),
                        ),
                        ("raw_free_slots", null_or_slots(|e| e.raw_free_slots)),
                        ("raw_shared_slots", null_or_slots(|e| e.raw_shared_slots)),
                        ("pressure_index", pressure),
                        ("new_signups_allowed", Value::Bool(self.signups_allowed())),
                    ]),
                ),
                (
                    "observed_load",
                    obj(vec![
                        (
                            "active_free_accounts",
                            Value::from(load.active_free_accounts),
                        ),
                        (
                            "active_shared_accounts",
                            Value::from(load.active_shared_accounts),
                        ),
                        (
                            "admitted_active_sessions",
                            Value::from(load.admitted_active_sessions),
                        ),
                        ("admitted_editors", Value::from(load.admitted_editors)),
                        ("admitted_ai_turns", Value::from(load.admitted_ai_turns)),
                        (
                            "note",
                            Value::String(
                                "Observed separately from the provisioning estimate; these counts do not become concurrent-user capacity."
                                    .to_string(),
                            ),
                        ),
                    ]),
                ),
                (
                    "existing_work",
                    Value::String(
                        "unaffected: the signup gate never drains accepted sessions or writes"
                            .to_string(),
                    ),
                ),
            ])
        }
    }

    #[derive(Clone, Copy)]
    enum Clock {
        Fixed(f64),
        System,
    }

    impl Clock {
        fn now(&self) -> f64 {
            match self {
                Self::Fixed(value) => *value,
                Self::System => now_epoch(),
            }
        }
    }

    struct StoreInner {
        snapshot: Option<CapacitySnapshot>,
        last_sample_error: Option<String>,
        failed_samples: u64,
    }

    pub struct CapacityStore {
        pub config: CapacityConfig,
        clock: Clock,
        inner: Mutex<StoreInner>,
    }

    impl CapacityStore {
        pub fn new(config: CapacityConfig, fixed_clock: Option<f64>) -> Self {
            Self {
                config,
                clock: match fixed_clock {
                    Some(value) => Clock::Fixed(value),
                    None => Clock::System,
                },
                inner: Mutex::new(StoreInner {
                    snapshot: None,
                    last_sample_error: None,
                    failed_samples: 0,
                }),
            }
        }

        fn lock_inner(&self) -> std::sync::MutexGuard<'_, StoreInner> {
            match self.inner.lock() {
                Ok(guard) => guard,
                Err(poisoned) => poisoned.into_inner(),
            }
        }

        pub fn publish(
            &self,
            sample: HostSample,
            sampled_at: Option<f64>,
        ) -> Result<CapacitySnapshot, CapacityError> {
            let at = match sampled_at {
                Some(value) => finite_value(Some(&jnum(value)), "sampled_at")?,
                None => finite_value(Some(&jnum(self.clock.now())), "clock")?,
            };
            let snapshot = build_snapshot(&sample, at, &self.config)?;
            let mut inner = self.lock_inner();
            inner.snapshot = Some(snapshot.clone());
            inner.last_sample_error = None;
            Ok(snapshot)
        }

        pub fn restore(&self, snapshot: CapacitySnapshot) {
            let mut inner = self.lock_inner();
            inner.snapshot = Some(snapshot);
            inner.last_sample_error = None;
        }

        pub fn record_failure(&self, error: &str) {
            let trimmed = error.trim();
            let message = if trimmed.is_empty() {
                "Exception".to_string()
            } else {
                trimmed.to_string()
            };
            let mut inner = self.lock_inner();
            inner.last_sample_error = Some(message);
            inner.failed_samples += 1;
        }

        pub fn failed_samples(&self) -> u64 {
            self.lock_inner().failed_samples
        }

        pub fn latest(&self, now: Option<f64>) -> Result<CapacityView, CapacityError> {
            let at = match now {
                Some(value) => finite_value(Some(&jnum(value)), "now")?,
                None => finite_value(Some(&jnum(self.clock.now())), "clock")?,
            };
            let (snapshot, last_error) = {
                let inner = self.lock_inner();
                (inner.snapshot.clone(), inner.last_sample_error.clone())
            };
            let snapshot = match snapshot {
                Some(snapshot) => snapshot,
                None => {
                    return Ok(CapacityView {
                        snapshot: None,
                        decision: PAUSED.to_string(),
                        reason: MEASUREMENT_UNAVAILABLE.to_string(),
                        reasons: vec![MEASUREMENT_UNAVAILABLE.to_string()],
                        sample_age_seconds: None,
                        last_sample_error: last_error,
                        source: "shared_snapshot".to_string(),
                    })
                }
            };
            let age = snapshot.age_seconds(at);
            if !snapshot.is_fresh(at) {
                return Ok(CapacityView {
                    snapshot: Some(snapshot),
                    decision: PAUSED.to_string(),
                    reason: MEASUREMENT_UNAVAILABLE.to_string(),
                    reasons: vec![MEASUREMENT_UNAVAILABLE.to_string()],
                    sample_age_seconds: Some(age),
                    last_sample_error: last_error,
                    source: "shared_snapshot".to_string(),
                });
            }
            Ok(CapacityView {
                decision: snapshot.decision.clone(),
                reason: snapshot.reason.clone(),
                reasons: snapshot.reasons.clone(),
                sample_age_seconds: Some(age),
                snapshot: Some(snapshot),
                last_sample_error: last_error,
                source: "shared_snapshot".to_string(),
            })
        }
    }

    #[derive(Clone, Debug, PartialEq)]
    pub struct SignupDecision {
        pub allowed: bool,
        pub plan: String,
        pub reason: String,
        pub capacity_health: String,
        pub sample_age_seconds: Option<f64>,
        pub retry_after_seconds: i64,
        pub status_code: i64,
        pub body: Value,
    }

    impl SignupDecision {
        pub fn to_dict(&self) -> Value {
            obj(vec![
                ("allowed", Value::Bool(self.allowed)),
                ("plan", Value::String(self.plan.clone())),
                ("reason", Value::String(self.reason.clone())),
                (
                    "capacity_health",
                    Value::String(self.capacity_health.clone()),
                ),
                (
                    "sample_age_seconds",
                    match self.sample_age_seconds {
                        Some(age) => jnum(age),
                        None => Value::Null,
                    },
                ),
                (
                    "retry_after_seconds",
                    Value::from(self.retry_after_seconds),
                ),
                ("status_code", Value::from(self.status_code)),
                ("body", self.body.clone()),
            ])
        }
    }

    pub struct PilotCapacity {
        pub store: Arc<CapacityStore>,
    }

    impl PilotCapacity {
        pub fn new(store: Arc<CapacityStore>) -> Self {
            Self { store }
        }

        pub fn signup_decision(
            &self,
            plan: &str,
            now: Option<f64>,
            load: Option<&ObservedLoad>,
        ) -> Result<SignupDecision, CapacityError> {
            let raw_plan = if plan.is_empty() { "free" } else { plan };
            let plan = raw_plan.trim().to_lowercase();
            let view = self.store.latest(now)?;
            let sample_age = rounded_age(view.sample_age_seconds);
            if plan != "free" && plan != "shared" {
                return Ok(SignupDecision {
                    allowed: true,
                    plan,
                    reason: "plan_not_gated".to_string(),
                    capacity_health: view.capacity_health(),
                    sample_age_seconds: sample_age,
                    retry_after_seconds: 0,
                    status_code: 200,
                    body: Value::Object(object()),
                });
            }
            if view.signups_allowed() {
                return Ok(SignupDecision {
                    allowed: true,
                    plan,
                    reason: HEALTHY_REASON.to_string(),
                    capacity_health: view.capacity_health(),
                    sample_age_seconds: sample_age,
                    retry_after_seconds: 0,
                    status_code: 200,
                    body: Value::Object(object()),
                });
            }
            let default_load = ObservedLoad::default();
            let load = load.unwrap_or(&default_load);
            let estimate = view
                .snapshot
                .as_ref()
                .map(|snapshot| snapshot.provisioning.observed(load));
            let age_text = match view.sample_age_seconds {
                Some(age) => format!("{age:.1}s"),
                None => "no sample".to_string(),
            };
            let message = if view.reason == MEASUREMENT_UNAVAILABLE {
                format!(
                    "{plan} plan temporarily unavailable: capacity measurement is unavailable ({age_text}). Please try again later."
                )
            } else {
                let metrics = match &view.snapshot {
                    Some(snapshot) => format!(
                        "cpu {:.0}%, memory {:.0}%, disk {:.0}%",
                        snapshot.sample.cpu_pct,
                        snapshot.sample.ram_used_pct(),
                        snapshot.sample.disk_used_pct()
                    ),
                    None => "host pressure".to_string(),
                };
                format!("{plan} plan temporarily unavailable ({metrics}). Please try again later.")
            };
            let capacity_health = view.capacity_health();
            let provisioning_estimate = match &estimate {
                Some(est) => obj(vec![
                    (
                        "unit",
                        Value::String("provisioning_estimate".to_string()),
                    ),
                    (
                        "available_free_slots",
                        Value::from(est.available_free_slots),
                    ),
                    (
                        "available_shared_slots",
                        Value::from(est.available_shared_slots),
                    ),
                ]),
                None => Value::Null,
            };
            let body = obj(vec![
                ("error", Value::String("server_at_capacity".to_string())),
                ("message", Value::String(message)),
                ("reason", Value::String(view.reason.clone())),
                (
                    "reasons",
                    Value::Array(
                        view.reasons
                            .iter()
                            .map(|r| Value::String(r.clone()))
                            .collect(),
                    ),
                ),
                (
                    "capacity_health",
                    Value::String(capacity_health.clone()),
                ),
                (
                    "sample_age_seconds",
                    match sample_age {
                        Some(age) => jnum(age),
                        None => Value::Null,
                    },
                ),
                (
                    "retry_after_seconds",
                    Value::from(RETRY_AFTER_SECONDS),
                ),
                ("provisioning_estimate", provisioning_estimate),
            ]);
            Ok(SignupDecision {
                allowed: false,
                plan,
                reason: view.reason,
                capacity_health,
                sample_age_seconds: sample_age,
                retry_after_seconds: RETRY_AFTER_SECONDS,
                status_code: 503,
                body,
            })
        }

        pub fn operator_status(
            &self,
            now: Option<f64>,
            load: Option<&ObservedLoad>,
        ) -> Result<Value, CapacityError> {
            Ok(self.store.latest(now)?.operator_status(load))
        }
    }

    pub type Sampler = dyn Fn() -> Result<HostSample, String> + Send + Sync;

    pub struct CapacityProducer {
        store: Arc<CapacityStore>,
        sampler: Arc<Sampler>,
        interval: f64,
        clock: Clock,
        stop: Arc<(Mutex<bool>, Condvar)>,
        thread: Mutex<Option<std::thread::JoinHandle<()>>>,
        pub samples: Arc<AtomicU64>,
        pub failures: Arc<AtomicU64>,
    }

    impl CapacityProducer {
        pub fn new(
            store: Arc<CapacityStore>,
            sampler: Arc<Sampler>,
            interval_seconds: Option<f64>,
            fixed_clock: Option<f64>,
        ) -> Result<Self, CapacityError> {
            let interval = match interval_seconds {
                Some(value) => value,
                None => store.config.sample_interval_seconds,
            };
            if !interval.is_finite() || interval <= 0.0 {
                return Err(CapacityError::General(
                    "producer interval must be positive".to_string(),
                ));
            }
            Ok(Self {
                store,
                sampler,
                interval,
                clock: match fixed_clock {
                    Some(value) => Clock::Fixed(value),
                    None => Clock::System,
                },
                stop: Arc::new((Mutex::new(false), Condvar::new())),
                thread: Mutex::new(None),
                samples: Arc::new(AtomicU64::new(0)),
                failures: Arc::new(AtomicU64::new(0)),
            })
        }

        pub fn start(&self) -> bool {
            let mut slot = match self.thread.lock() {
                Ok(guard) => guard,
                Err(poisoned) => poisoned.into_inner(),
            };
            if let Some(handle) = slot.as_ref() {
                if !handle.is_finished() {
                    return false;
                }
            }
            {
                let (lock, _) = &*self.stop;
                let mut stopped = match lock.lock() {
                    Ok(guard) => guard,
                    Err(poisoned) => poisoned.into_inner(),
                };
                *stopped = false;
            }
            let store = Arc::clone(&self.store);
            let sampler = Arc::clone(&self.sampler);
            let stop = Arc::clone(&self.stop);
            let interval = self.interval;
            let clock = self.clock;
            let samples = Arc::clone(&self.samples);
            let failures = Arc::clone(&self.failures);
            let handle = std::thread::Builder::new()
                .name("pilot-capacity-sampler".to_string())
                .spawn(move || {
                    loop {
                        let (lock, _) = &*stop;
                        let stopped = match lock.lock() {
                            Ok(guard) => *guard,
                            Err(poisoned) => *poisoned.into_inner(),
                        };
                        if stopped {
                            break;
                        }
                        sample_once_counted(
                            &store,
                            &sampler,
                            clock,
                            Some(samples.as_ref()),
                            Some(failures.as_ref()),
                        );
                        let (lock, cvar) = &*stop;
                        let guard = match lock.lock() {
                            Ok(guard) => guard,
                            Err(poisoned) => poisoned.into_inner(),
                        };
                        if *guard {
                            break;
                        }
                        let waited = cvar.wait_timeout(guard, Duration::from_secs_f64(interval));
                        let guard = match waited {
                            Ok((guard, _)) => guard,
                            Err(poisoned) => poisoned.into_inner().0,
                        };
                        if *guard {
                            break;
                        }
                    }
                });
            match handle {
                Ok(handle) => {
                    *slot = Some(handle);
                    true
                }
                Err(_) => false,
            }
        }

        pub fn sample_once(&self) -> bool {
            sample_once_counted(
                &self.store,
                &self.sampler,
                self.clock,
                Some(self.samples.as_ref()),
                Some(self.failures.as_ref()),
            )
        }

        pub fn stop(&self) {
            {
                let (lock, cvar) = &*self.stop;
                let mut stopped = match lock.lock() {
                    Ok(guard) => guard,
                    Err(poisoned) => poisoned.into_inner(),
                };
                *stopped = true;
                cvar.notify_all();
            }
            let handle = {
                let mut slot = match self.thread.lock() {
                    Ok(guard) => guard,
                    Err(poisoned) => poisoned.into_inner(),
                };
                slot.take()
            };
            if let Some(handle) = handle {
                let _ = handle.join();
            }
        }
    }

    fn sample_once_counted(
        store: &Arc<CapacityStore>,
        sampler: &Arc<Sampler>,
        clock: Clock,
        samples: Option<&AtomicU64>,
        failures: Option<&AtomicU64>,
    ) -> bool {
        match sampler() {
            Ok(sample) => match store.publish(sample, Some(clock.now())) {
                Ok(_) => {
                    if let Some(counter) = samples {
                        counter.fetch_add(1, Ordering::SeqCst);
                    }
                    true
                }
                Err(error) => {
                    store.record_failure(error.message());
                    if let Some(counter) = failures {
                        counter.fetch_add(1, Ordering::SeqCst);
                    }
                    false
                }
            },
            Err(error) => {
                store.record_failure(&error);
                if let Some(counter) = failures {
                    counter.fetch_add(1, Ordering::SeqCst);
                }
                false
            }
        }
    }

    fn read_cpu_times() -> Result<(f64, f64), CapacityError> {
        let text = fs::read_to_string("/proc/stat").map_err(|error| {
            CapacityError::Sample(format!("cannot read /proc/stat: {error}"))
        })?;
        let line = text
            .lines()
            .next()
            .ok_or_else(|| CapacityError::Sample("/proc/stat has no aggregate cpu line".to_string()))?;
        let mut parts = line.split_whitespace();
        let first = parts.next().unwrap_or("");
        if first != "cpu" {
            return Err(CapacityError::Sample(
                "/proc/stat has no aggregate cpu line".to_string(),
            ));
        }
        let mut values: Vec<f64> = Vec::new();
        for token in parts {
            if token.is_empty() {
                continue;
            }
            let value: f64 = token.parse().map_err(|_| {
                CapacityError::Sample("/proc/stat cpu line is incomplete".to_string())
            })?;
            values.push(value);
        }
        if values.len() < 2 {
            return Err(CapacityError::Sample(
                "/proc/stat cpu line is incomplete".to_string(),
            ));
        }
        if values.len() < 4 {
            return Err(CapacityError::Sample(
                "/proc/stat cpu line is incomplete".to_string(),
            ));
        }
        let idle = if values.len() > 4 {
            values[3] + values[4]
        } else {
            values[3]
        };
        let total: f64 = values.iter().sum();
        Ok((idle, total))
    }

    pub fn sustained_cpu_pct(window_seconds: f64, samples: i64) -> Result<f64, CapacityError> {
        if window_seconds <= 0.0 || samples < 2 {
            return Err(CapacityError::Sample(
                "cpu window must be positive with at least two samples".to_string(),
            ));
        }
        let interval = window_seconds / (samples - 1) as f64;
        let (mut previous_idle, mut previous_total) = read_cpu_times()?;
        let mut values: Vec<f64> = Vec::new();
        for _ in 0..samples - 1 {
            std::thread::sleep(Duration::from_secs_f64(interval));
            let (idle, total) = read_cpu_times()?;
            let idle_delta = (idle - previous_idle).max(0.0);
            let total_delta = (total - previous_total).max(0.0);
            values.push(if total_delta == 0.0 {
                0.0
            } else {
                (1.0 - idle_delta / total_delta) * 100.0
            });
            previous_idle = idle;
            previous_total = total;
        }
        let sum: f64 = values.iter().sum();
        Ok(sum / values.len() as f64)
    }

    fn read_meminfo_gb() -> Result<(f64, f64, f64), CapacityError> {
        let raw = fs::read_to_string("/proc/meminfo")
            .map_err(|error| CapacityError::Sample(format!("cannot read /proc/meminfo: {error}")))?;
        let mut values: HashMap<String, f64> = HashMap::new();
        for line in raw.lines() {
            let Some((key, rest)) = line.split_once(':') else {
                continue;
            };
            if let Some(first) = rest.split_whitespace().next() {
                if let Ok(value) = first.parse::<f64>() {
                    values.insert(key.to_string(), value / 1024.0 / 1024.0);
                }
            }
        }
        let total = values.get("MemTotal").copied();
        let free = values.get("MemFree").copied();
        let (total, free) = match (total, free) {
            (Some(total), Some(free)) => (total, free),
            _ => {
                return Err(CapacityError::Sample(
                    "/proc/meminfo is missing MemTotal or MemFree".to_string(),
                ))
            }
        };
        let available = values.get("MemAvailable").copied().unwrap_or(free);
        let used = (total - available).max(0.0);
        Ok((total, used, free))
    }

    pub fn read_host_sample(cpu_window_seconds: f64) -> Result<HostSample, CapacityError> {
        let cpu_pct = sustained_cpu_pct(cpu_window_seconds, 3)?;
        let (ram_total, ram_used, ram_free) = read_meminfo_gb()?;
        let output = std::process::Command::new("df")
            .args(["-P", "-k", "/"])
            .output()
            .map_err(|error| {
                CapacityError::Sample(format!("cannot read root filesystem: {error}"))
            })?;
        if !output.status.success() {
            return Err(CapacityError::Sample(
                "cannot read root filesystem: df failed".to_string(),
            ));
        }
        let text = String::from_utf8_lossy(&output.stdout);
        let line = text.lines().nth(1).ok_or_else(|| {
            CapacityError::Sample("cannot read root filesystem: no df output".to_string())
        })?;
        let fields: Vec<&str> = line.split_whitespace().collect();
        if fields.len() < 4 {
            return Err(CapacityError::Sample(
                "cannot read root filesystem: short df output".to_string(),
            ));
        }
        let total_kb: f64 = fields[1].parse().unwrap_or(0.0);
        let used_kb: f64 = fields[2].parse().unwrap_or(0.0);
        let avail_kb: f64 = fields[3].parse().unwrap_or(0.0);
        let kb_to_gb = 1.0 / (1024.0 * 1024.0);
        let cores = std::thread::available_parallelism()
            .map(|n| n.get() as i64)
            .unwrap_or(1);
        let sample = HostSample {
            cpu_pct,
            cpu_cores: cores,
            ram_total_gb: ram_total,
            ram_used_gb: ram_used,
            ram_free_gb: ram_free,
            disk_total_gb: total_kb * kb_to_gb,
            disk_used_gb: used_kb * kb_to_gb,
            disk_available_gb: avail_kb * kb_to_gb,
            sampler_error: None,
        };
        sample.validate()?;
        Ok(sample)
    }

    // -----------------------------------------------------------------------
    // Self-test
    // -----------------------------------------------------------------------

    pub fn fixture_sample(overrides: &[(&str, f64)]) -> HostSample {
        let mut cpu = 20.0;
        let mut cpu_cores = 4i64;
        let mut ram_total = 16.0;
        let mut ram_used = 6.0;
        let mut ram_free = 10.0;
        let mut disk_total = 100.0;
        let mut disk_used = 50.0;
        let mut disk_available = 50.0;
        for (key, value) in overrides {
            match *key {
                "cpu_pct" => cpu = *value,
                "cpu_cores" => cpu_cores = *value as i64,
                "ram_total_gb" => ram_total = *value,
                "ram_used_gb" => ram_used = *value,
                "ram_free_gb" => ram_free = *value,
                "disk_total_gb" => disk_total = *value,
                "disk_used_gb" => disk_used = *value,
                "disk_available_gb" => disk_available = *value,
                _ => {}
            }
        }
        let sample = HostSample {
            cpu_pct: cpu,
            cpu_cores,
            ram_total_gb: ram_total,
            ram_used_gb: ram_used,
            ram_free_gb: ram_free,
            disk_total_gb: disk_total,
            disk_used_gb: disk_used,
            disk_available_gb: disk_available,
            sampler_error: None,
        };
        if sample.validate().is_ok() {
            sample
        } else {
            HostSample {
                cpu_pct: 20.0,
                cpu_cores: 4,
                ram_total_gb: 16.0,
                ram_used_gb: 6.0,
                ram_free_gb: 10.0,
                disk_total_gb: 100.0,
                disk_used_gb: 50.0,
                disk_available_gb: 50.0,
                sampler_error: None,
            }
        }
    }

    pub fn self_test(out: &mut dyn Write, _err: &mut dyn Write) -> i32 {
        let mut checks = 0usize;
        let mut failures: Vec<String> = Vec::new();
        let expect = |name: &str, condition: bool, checks: &mut usize, failures: &mut Vec<String>| {
            *checks += 1;
            if !condition {
                failures.push(name.to_string());
            }
        };
        let config = match CapacityConfig::with_ttl(30.0, 10.0) {
            Ok(c) => c,
            Err(_) => CapacityConfig::default(),
        };
        let now = 1_800_000_000.0f64;
        let store = Arc::new(CapacityStore::new(config.clone(), Some(now)));
        let service = PilotCapacity::new(Arc::clone(&store));

        let missing = service.signup_decision("free", Some(now), None);
        let missing_status = service.operator_status(Some(now), None).unwrap_or(Value::Null);
        let missing_ok = match &missing {
            Ok(decision) => {
                !decision.allowed
                    && decision.reason == MEASUREMENT_UNAVAILABLE
                    && decision.sample_age_seconds.is_none()
            }
            Err(_) => false,
        };
        expect("missing snapshot pauses signup", missing_ok, &mut checks, &mut failures);
        let status_ok = missing_status.get("decision").and_then(Value::as_str) == Some(PAUSED)
            && missing_status.get("reason").and_then(Value::as_str)
                == Some(MEASUREMENT_UNAVAILABLE);
        expect("operator agrees snapshot missing", status_ok, &mut checks, &mut failures);

        let _ = store.publish(fixture_sample(&[]), Some(now));
        let fresh = service.signup_decision("free", Some(now + 2.0), None);
        let fresh_status = service.operator_status(Some(now + 2.0), None).unwrap_or(Value::Null);
        let fresh_age = fresh.as_ref().ok().and_then(|d| d.sample_age_seconds);
        expect(
            "fresh snapshot allows signup",
            fresh.as_ref().map(|d| d.allowed).unwrap_or(false),
            &mut checks,
            &mut failures,
        );
        expect(
            "fresh signup age is 2s",
            fresh_age == Some(2.0),
            &mut checks,
            &mut failures,
        );
        expect(
            "operator reports the same age",
            fresh_status.get("sample_age_seconds").and_then(Value::as_f64) == fresh_age,
            &mut checks,
            &mut failures,
        );
        expect(
            "operator reports the same decision allowed",
            fresh_status.get("decision").and_then(Value::as_str) == Some(ALLOWED),
            &mut checks,
            &mut failures,
        );

        let stale = service.signup_decision("free", Some(now + 31.0), None);
        let stale_status = service.operator_status(Some(now + 31.0), None).unwrap_or(Value::Null);
        let stale_ok = match &stale {
            Ok(decision) => !decision.allowed && decision.reason == MEASUREMENT_UNAVAILABLE,
            Err(_) => false,
        };
        expect("stale snapshot pauses signup", stale_ok, &mut checks, &mut failures);
        expect(
            "stale age agrees",
            stale_status.get("sample_age_seconds").and_then(Value::as_f64) == Some(31.0),
            &mut checks,
            &mut failures,
        );
        expect(
            "stale operator retains last sample",
            !stale_status.get("server").map(Value::is_null).unwrap_or(true),
            &mut checks,
            &mut failures,
        );

        for (field, reason) in [
            ("cpu_pct", CPU_PRESSURE),
            ("ram_used_gb", RAM_PRESSURE),
            ("disk_used_gb", DISK_PRESSURE),
        ] {
            let value = if field == "ram_used_gb" {
                14.0
            } else if field == "disk_used_gb" {
                96.0
            } else {
                95.0
            };
            let pressure_store = Arc::new(CapacityStore::new(config.clone(), Some(now)));
            let _ = pressure_store.publish(fixture_sample(&[(field, value)]), Some(now));
            let decision = PilotCapacity::new(pressure_store).signup_decision("free", Some(now), None);
            let ok = match &decision {
                Ok(d) => !d.allowed && d.reason == reason,
                Err(_) => false,
            };
            expect(&format!("{reason} pauses signup"), ok, &mut checks, &mut failures);
        }

        let estimate_store = Arc::new(CapacityStore::new(config.clone(), Some(now)));
        let _ = estimate_store.publish(fixture_sample(&[]), Some(now));
        let load = ObservedLoad {
            active_free_accounts: 4,
            active_shared_accounts: 2,
            admitted_active_sessions: 9,
            admitted_editors: 3,
            admitted_ai_turns: 5,
        };
        let status = PilotCapacity::new(Arc::clone(&estimate_store))
            .operator_status(Some(now), Some(&load))
            .unwrap_or(Value::Null);
        let capacity = status.get("saas_capacity").cloned().unwrap_or(Value::Null);
        expect(
            "slots are labelled provisioning estimate",
            capacity.get("unit").and_then(Value::as_str) == Some("provisioning_estimate")
                && capacity.get("measured").and_then(Value::as_bool) == Some(false),
            &mut checks,
            &mut failures,
        );
        expect(
            "free slots subtract active free accounts",
            capacity.get("available_free_slots").and_then(Value::as_i64) == Some(52),
            &mut checks,
            &mut failures,
        );
        expect(
            "shared slots subtract active shared accounts",
            capacity.get("available_shared_slots").and_then(Value::as_i64) == Some(12),
            &mut checks,
            &mut failures,
        );
        let sample_dict = estimate_store
            .latest(Some(now))
            .ok()
            .and_then(|v| v.snapshot)
            .map(|s| s.to_dict())
            .unwrap_or(Value::Null);
        let restarted = CapacitySnapshot::from_dict(&sample_dict);
        expect(
            "snapshot round-trips through JSON",
            restarted.map(|s| s.decision == ALLOWED).unwrap_or(false),
            &mut checks,
            &mut failures,
        );

        let calls = Arc::new(AtomicU64::new(0));
        let sampled = Arc::new((Mutex::new(false), Condvar::new()));
        let calls_clone = Arc::clone(&calls);
        let sampled_clone = Arc::clone(&sampled);
        let sampler: Arc<Sampler> = Arc::new(move || {
            calls_clone.fetch_add(1, Ordering::SeqCst);
            {
                let (lock, cvar) = &*sampled_clone;
                let mut flag = match lock.lock() {
                    Ok(g) => g,
                    Err(p) => p.into_inner(),
                };
                *flag = true;
                cvar.notify_all();
            }
            Ok(fixture_sample(&[]))
        });
        let producer_store = Arc::new(CapacityStore::new(config.clone(), Some(now)));
        let producer = match CapacityProducer::new(
            Arc::clone(&producer_store),
            Arc::clone(&sampler),
            Some(60.0),
            Some(now),
        ) {
            Ok(p) => p,
            Err(_) => return 1,
        };
        let producer_service = PilotCapacity::new(Arc::clone(&producer_store));
        for _ in 0..20 {
            let _ = producer_service.signup_decision("free", Some(now), None);
            let _ = producer_service.operator_status(Some(now), None);
        }
        expect(
            "signup and operator status never sample in-request",
            calls.load(Ordering::SeqCst) == 0,
            &mut checks,
            &mut failures,
        );
        let started_once = producer.start() && !producer.start();
        expect("producer starts once", started_once, &mut checks, &mut failures);
        let got_sample = {
            let (lock, cvar) = &*sampled;
            let mut flag = match lock.lock() {
                Ok(g) => g,
                Err(p) => p.into_inner(),
            };
            let deadline = std::time::Instant::now() + Duration::from_secs(2);
            while !*flag {
                let remaining = deadline.saturating_duration_since(std::time::Instant::now());
                if remaining.is_zero() {
                    break;
                }
                let waited = cvar.wait_timeout(flag, remaining);
                flag = match waited {
                    Ok((g, _)) => g,
                    Err(p) => p.into_inner().0,
                };
            }
            *flag
        };
        expect(
            "producer takes one sample",
            got_sample && calls.load(Ordering::SeqCst) == 1,
            &mut checks,
            &mut failures,
        );
        producer.stop();
        expect(
            "producer samples are published",
            producer.samples.load(Ordering::SeqCst) == 1,
            &mut checks,
            &mut failures,
        );

        let failing_store = Arc::new(CapacityStore::new(config.clone(), Some(now)));
        let _ = failing_store.publish(fixture_sample(&[]), Some(now));
        failing_store.record_failure("synthetic sampler failure");
        let before_ttl = failing_store.latest(Some(now + 1.0));
        let after_ttl = failing_store.latest(Some(now + 31.0));
        expect(
            "failed sample keeps the previous snapshot until TTL",
            before_ttl.as_ref().map(|v| v.signups_allowed()).unwrap_or(false),
            &mut checks,
            &mut failures,
        );
        expect(
            "failed sample is visible to the operator",
            before_ttl
                .as_ref()
                .ok()
                .and_then(|v| v.last_sample_error.as_deref())
                == Some("synthetic sampler failure"),
            &mut checks,
            &mut failures,
        );
        expect(
            "failed sample pauses after TTL",
            !after_ttl.as_ref().map(|v| v.signups_allowed()).unwrap_or(true),
            &mut checks,
            &mut failures,
        );

        expect(
            "partial host sample is rejected",
            HostSample::from_mapping(&obj(vec![("cpu_pct", jnum(10.0))])).is_err(),
            &mut checks,
            &mut failures,
        );

        let mut env = BTreeMap::new();
        env.insert(
            "SAAS_CPU_PAUSE_THRESHOLD".to_string(),
            "not-a-number".to_string(),
        );
        env.insert("SAAS_RAM_PAUSE_THRESHOLD".to_string(), "140".to_string());
        env.insert("SAAS_CAPACITY_SNAPSHOT_TTL_SECONDS".to_string(), "1".to_string());
        let partial = CapacityConfig::from_env_map(&env);
        if let Ok(partial) = partial {
            expect(
                "invalid threshold falls back",
                partial.cpu_pause_threshold == CPU_PAUSE_THRESHOLD,
                &mut checks,
                &mut failures,
            );
            expect(
                "out-of-range threshold falls back",
                partial.ram_pause_threshold == RAM_PAUSE_THRESHOLD,
                &mut checks,
                &mut failures,
            );
            expect(
                "too-short TTL falls back a usable configuration",
                partial.snapshot_ttl_seconds >= partial.sample_interval_seconds,
                &mut checks,
                &mut failures,
            );
        }

        if !failures.is_empty() {
            let _ = writeln!(
                out,
                "pilot capacity snapshot self-test: FAIL ({}/{})",
                failures.len(),
                checks
            );
            for failure in failures {
                let _ = writeln!(out, "  - {failure}");
            }
            return 1;
        }
        let _ = writeln!(
            out,
            "pilot capacity snapshot self-test: PASS ({checks}/{checks})"
        );
        0
    }

    // -----------------------------------------------------------------------
    // CLI
    // -----------------------------------------------------------------------

    fn parse_instant_arg(value: Option<&str>) -> Result<f64, CapacityError> {
        match value {
            None => Ok(now_epoch()),
            Some(text) => {
                if let Ok(number) = text.parse::<f64>() {
                    if number.is_finite() {
                        return Ok(number);
                    }
                }
                parse_instant(&text.replace('Z', "+00:00")).ok_or_else(|| {
                    CapacityError::General(format!(
                        "time must be epoch seconds or ISO-8601: {text}"
                    ))
                })
            }
        }
    }

    fn load_json(path: &str) -> Result<Value, CapacityError> {
        let raw = fs::read_to_string(path).map_err(|error| {
            CapacityError::General(format!("cannot read {path}: {error}"))
        })?;
        serde_json::from_str(&raw)
            .map_err(|error| CapacityError::General(format!("{path}: {error}")))
    }

    #[derive(Default)]
    struct Flags {
        input: Option<String>,
        out: Option<String>,
        now: Option<String>,
        snapshot: Option<String>,
        plan: String,
        json: bool,
        active_free: i64,
        active_shared: i64,
        admitted_sessions: i64,
        admitted_editors: i64,
        admitted_ai_turns: i64,
    }

    fn parse_flags(args: &[String]) -> Result<Flags, CapacityError> {
        let mut flags = Flags {
            plan: "free".to_string(),
            ..Flags::default()
        };
        let mut index = 0usize;
        while index < args.len() {
            let token = &args[index];
            let next_value = |index: &mut usize, name: &str| -> Result<String, CapacityError> {
                *index += 1;
                args.get(*index)
                    .cloned()
                    .ok_or_else(|| CapacityError::General(format!("{name} needs a value")))
            };
            match token.as_str() {
                "--input" => flags.input = Some(next_value(&mut index, "--input")?),
                "--out" => flags.out = Some(next_value(&mut index, "--out")?),
                "--now" => flags.now = Some(next_value(&mut index, "--now")?),
                "--snapshot" => flags.snapshot = Some(next_value(&mut index, "--snapshot")?),
                "--plan" => flags.plan = next_value(&mut index, "--plan")?,
                "--json" => flags.json = true,
                "--active-free" => {
                    flags.active_free = next_value(&mut index, "--active-free")?
                        .parse()
                        .map_err(|_| {
                            CapacityError::General("--active-free must be an integer".to_string())
                        })?
                }
                "--active-shared" => {
                    flags.active_shared = next_value(&mut index, "--active-shared")?
                        .parse()
                        .map_err(|_| {
                            CapacityError::General("--active-shared must be an integer".to_string())
                        })?
                }
                "--admitted-sessions" => {
                    flags.admitted_sessions = next_value(&mut index, "--admitted-sessions")?
                        .parse()
                        .map_err(|_| {
                            CapacityError::General(
                                "--admitted-sessions must be an integer".to_string(),
                            )
                        })?
                }
                "--admitted-editors" => {
                    flags.admitted_editors = next_value(&mut index, "--admitted-editors")?
                        .parse()
                        .map_err(|_| {
                            CapacityError::General(
                                "--admitted-editors must be an integer".to_string(),
                            )
                        })?
                }
                "--admitted-ai-turns" => {
                    flags.admitted_ai_turns = next_value(&mut index, "--admitted-ai-turns")?
                        .parse()
                        .map_err(|_| {
                            CapacityError::General(
                                "--admitted-ai-turns must be an integer".to_string(),
                            )
                        })?
                }
                other => {
                    return Err(CapacityError::General(format!(
                        "unrecognized argument: {other}"
                    )))
                }
            }
            index += 1;
        }
        Ok(flags)
    }

    pub fn run(args: &[String], out: &mut dyn Write, err: &mut dyn Write) -> i32 {
        if args.first().map(String::as_str) == Some("--self-test") {
            return self_test(out, err);
        }
        let Some(command) = args.first().map(String::as_str) else {
            let _ = writeln!(
                err,
                "error: choose sample, status or decide (or --self-test)"
            );
            return 2;
        };
        if matches!(command, "--help" | "-h") {
            let _ = writeln!(
                out,
                "usage: pilot-tools pilot_capacity_snapshot [--self-test] {{sample,status,decide}}"
            );
            return 0;
        }
        let flags = match parse_flags(&args[1..]) {
            Ok(flags) => flags,
            Err(error) => {
                let _ = writeln!(err, "error: {error}");
                return 2;
            }
        };
        let result: Result<i32, CapacityError> = match command {
            "sample" => (|| {
                let sample = match &flags.input {
                    Some(path) => HostSample::from_mapping(&load_json(path)?)?,
                    None => read_host_sample(1.5)?,
                };
                let config = CapacityConfig::from_env()?;
                let store = CapacityStore::new(config, None);
                let at = parse_instant_arg(flags.now.as_deref())?;
                let snapshot = store.publish(sample, Some(at))?;
                let payload = snapshot.to_dict();
                match &flags.out {
                    Some(path) => {
                        write_json_file(Path::new(path), &payload)
                            .map_err(CapacityError::General)?;
                        let _ = writeln!(out, "wrote capacity snapshot to {path}");
                    }
                    None => {
                        let _ = writeln!(out, "{}", python_json_pretty(&payload));
                    }
                }
                Ok(0)
            })(),
            "status" | "decide" => (|| {
                let snapshot_path = flags.snapshot.as_deref().ok_or_else(|| {
                    CapacityError::General("--snapshot is required".to_string())
                })?;
                let snapshot = CapacitySnapshot::from_dict(&load_json(snapshot_path)?)?;
                let config = CapacityConfig::from_env()?;
                let store = Arc::new(CapacityStore::new(config, None));
                store.restore(snapshot);
                let service = PilotCapacity::new(store);
                let now = parse_instant_arg(flags.now.as_deref())?;
                let load = ObservedLoad {
                    active_free_accounts: flags.active_free,
                    active_shared_accounts: flags.active_shared,
                    admitted_active_sessions: flags.admitted_sessions,
                    admitted_editors: flags.admitted_editors,
                    admitted_ai_turns: flags.admitted_ai_turns,
                };
                load.validate()?;
                if command == "status" {
                    let payload = service.operator_status(Some(now), Some(&load))?;
                    if flags.json {
                        let _ = writeln!(out, "{}", python_json_pretty(&payload));
                    } else {
                        let decision = payload
                            .get("decision")
                            .and_then(Value::as_str)
                            .unwrap_or("")
                            .to_uppercase();
                        let reason = payload
                            .get("reason")
                            .and_then(Value::as_str)
                            .unwrap_or("");
                        let age = match payload.get("sample_age_seconds") {
                            Some(value) if !value.is_null() => value_display(value),
                            _ => "none".to_string(),
                        };
                        let health = payload
                            .get("capacity_health")
                            .and_then(Value::as_str)
                            .unwrap_or("");
                        let _ = writeln!(
                            out,
                            "pilot capacity: {decision} reason={reason} age={age}s health={health}"
                        );
                        let capacity = payload
                            .get("saas_capacity")
                            .cloned()
                            .unwrap_or(Value::Null);
                        let free = capacity
                            .get("available_free_slots")
                            .map(value_display)
                            .unwrap_or_else(|| "None".to_string());
                        let shared = capacity
                            .get("available_shared_slots")
                            .map(value_display)
                            .unwrap_or_else(|| "None".to_string());
                        let unit = capacity
                            .get("unit")
                            .and_then(Value::as_str)
                            .unwrap_or("");
                        let _ = writeln!(
                            out,
                            "  provisioning estimate: free={free} shared={shared} (unit={unit})"
                        );
                        if let Some(error) = payload.get("last_sample_error") {
                            if !error.is_null() {
                                let text = value_display(error);
                                if !text.is_empty() {
                                    let _ = writeln!(out, "  last sample error: {text}");
                                }
                            }
                        }
                    }
                    let decision = payload
                        .get("decision")
                        .and_then(Value::as_str)
                        .unwrap_or("");
                    Ok(if decision == ALLOWED { 0 } else { 1 })
                } else {
                    let decision =
                        service.signup_decision(&flags.plan, Some(now), Some(&load))?;
                    if flags.json {
                        let _ = writeln!(out, "{}", python_json_pretty(&decision.to_dict()));
                    } else {
                        let verdict = if decision.allowed { "ALLOW" } else { "DENY" };
                        let age = match decision.sample_age_seconds {
                            Some(age) => jnum(age).to_string(),
                            None => "None".to_string(),
                        };
                        let _ = writeln!(
                            out,
                            "{verdict} {} (age={age})",
                            decision.reason
                        );
                    }
                    Ok(if decision.allowed { 0 } else { 1 })
                }
            })(),
            _ => {
                let _ = writeln!(
                    err,
                    "error: choose sample, status or decide (or --self-test)"
                );
                return 2;
            }
        };
        match result {
            Ok(code) => code,
            Err(error) => {
                let _ = writeln!(err, "error: {}", error.message());
                2
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Pilot cohort, feature gates and rehearsed rollback (#3775)
// ---------------------------------------------------------------------------

mod cohort {
    use super::*;

    pub const MAX_COHORT_ACCOUNTS: i64 = 20;
    pub const STATUSES: [&str; 5] = ["proposed", "approved", "active", "paused", "rolled-back"];
    pub const MANDATORY_PROOFS: [&str; 6] = [
        "writes_recovery",
        "drive_desktop",
        "office",
        "mobile",
        "enterprise_ops",
        "security",
    ];
    pub const FEATURES: [(&str, &str); 10] = [
        ("docs", "office"),
        ("sheets", "office"),
        ("slides", "office"),
        ("project", "office"),
        ("mail", "office"),
        ("drive", "drive_desktop"),
        ("desktop", "drive_desktop"),
        ("mobile_android", "mobile"),
        ("mobile_ios", "mobile"),
        ("xrm", "enterprise_ops"),
    ];
    pub const PROOF_STATES: [&str; 3] = ["pass", "fail", "missing"];
    pub const RESTRICTED_PREFIXES: [&str; 2] = ["private:", "restricted:"];
    pub const REHEARSAL_NOW_STR: &str = "2026-12-14T23:00:00Z";
    pub const RUNTIME_POLICY_TTL: f64 = 60.0;
    pub const RUNTIME_METHODS: [&str; 6] = ["GET", "HEAD", "POST", "PUT", "PATCH", "DELETE"];

    pub fn default_config_path() -> PathBuf {
        repo_root().join("ops").join("pilot-cohort.yaml")
    }

    pub fn rehearsal_now() -> f64 {
        parse_instant(REHEARSAL_NOW_STR).unwrap_or(0.0)
    }

    #[derive(Clone, Debug, PartialEq, Eq)]
    pub struct PilotConfigError {
        pub problems: Vec<String>,
    }

    impl PilotConfigError {
        pub fn new(problems: Vec<String>) -> Self {
            Self { problems }
        }

        pub fn single(problem: impl Into<String>) -> Self {
            Self {
                problems: vec![problem.into()],
            }
        }

        pub fn message(&self) -> String {
            self.problems.join("; ")
        }
    }

    impl std::fmt::Display for PilotConfigError {
        fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            f.write_str(&self.message())
        }
    }

    #[derive(Clone, Debug, PartialEq, Eq)]
    pub struct Decision {
        pub allowed: bool,
        pub reason: String,
    }

    #[derive(Clone, Debug, PartialEq, Default)]
    pub struct Signals {
        pub build_sha: String,
        pub fresh: bool,
        pub within_limits: bool,
        pub unresolved_integrity_incident: bool,
        pub admitted: i64,
        pub concurrent_sessions: i64,
        pub concurrent_editors: i64,
        pub ai_turns: i64,
    }

    // --- YAML subset parser ------------------------------------------------

    fn strip_comment(line: &str) -> String {
        let chars: Vec<char> = line.chars().collect();
        let mut out = String::new();
        let mut quoted = false;
        for (index, &ch) in chars.iter().enumerate() {
            if ch == '"' {
                quoted = !quoted;
            }
            if ch == '#'
                && !quoted
                && (index == 0 || chars[index - 1] == ' ' || chars[index - 1] == '\t')
            {
                break;
            }
            out.push(ch);
        }
        out.trim_end().to_string()
    }

    fn scalar(token: &str) -> Value {
        let token = token.trim();
        let chars: Vec<char> = token.chars().collect();
        if chars.len() >= 2
            && chars[0] == chars[chars.len() - 1]
            && (chars[0] == '"' || chars[0] == '\'')
        {
            return Value::String(chars[1..chars.len() - 1].iter().collect());
        }
        let lowered = token.to_lowercase();
        if lowered == "true" {
            return Value::Bool(true);
        }
        if lowered == "false" {
            return Value::Bool(false);
        }
        if lowered == "null" || lowered == "~" || lowered.is_empty() {
            return Value::Null;
        }
        if token.starts_with('[') && token.ends_with(']') {
            let inner = token[1..token.len() - 1].trim();
            if inner.is_empty() {
                return Value::Array(Vec::new());
            }
            return Value::Array(inner.split(',').map(scalar).collect());
        }
        if let Ok(value) = token.parse::<i64>() {
            return Value::Number(serde_json::Number::from(value));
        }
        if let Ok(value) = token.parse::<f64>() {
            if let Some(number) = serde_json::Number::from_f64(value) {
                return Value::Number(number);
            }
        }
        Value::String(token.to_string())
    }

    struct YamlLine {
        indent: usize,
        text: String,
    }

    fn parse_block(
        lines: &[YamlLine],
        start: usize,
        indent: usize,
    ) -> Result<(Value, usize), String> {
        if start >= lines.len() {
            return Ok((Value::Object(Map::new()), start));
        }
        let mut index = start;
        if lines[start].text.starts_with("- ") {
            let mut items: Vec<Value> = Vec::new();
            while index < lines.len()
                && lines[index].indent == indent
                && lines[index].text.starts_with("- ")
            {
                let content = lines[index].text[2..].trim().to_string();
                index += 1;
                if !content.contains(':') {
                    items.push(scalar(&content));
                    continue;
                }
                let (key, value) = match content.split_once(':') {
                    Some((k, v)) => (k.trim().to_string(), v.to_string()),
                    None => (content.clone(), String::new()),
                };
                let mut item = Map::new();
                if !value.trim().is_empty() {
                    item.insert(key, scalar(&value));
                } else if index < lines.len() && lines[index].indent > indent {
                    let (nested, next) = parse_block(lines, index, lines[index].indent)?;
                    item.insert(key, nested);
                    index = next;
                } else {
                    item.insert(key, Value::Null);
                }
                while index < lines.len() && lines[index].indent > indent {
                    let (nested, next) = parse_block(lines, index, lines[index].indent)?;
                    index = next;
                    match nested {
                        Value::Object(map) => {
                            for (k, v) in map {
                                item.insert(k, v);
                            }
                        }
                        _ => break,
                    }
                }
                items.push(Value::Object(item));
            }
            return Ok((Value::Array(items), index));
        }
        let mut mapping = Map::new();
        while index < lines.len()
            && lines[index].indent == indent
            && !lines[index].text.starts_with("- ")
        {
            let line = &lines[index].text;
            let Some((key, value)) = line.split_once(':') else {
                return Err(format!("expected 'key: value', got {}", py_repr_str(line)));
            };
            let key = key.trim().to_string();
            index += 1;
            if !value.trim().is_empty() {
                mapping.insert(key, scalar(value));
            } else if index < lines.len() && lines[index].indent > indent {
                let (nested, next) = parse_block(lines, index, lines[index].indent)?;
                mapping.insert(key, nested);
                index = next;
            } else {
                mapping.insert(key, Value::Null);
            }
        }
        Ok((Value::Object(mapping), index))
    }

    pub fn parse_simple_yaml(text: &str) -> Result<Value, String> {
        let mut lines: Vec<YamlLine> = Vec::new();
        for raw in text.lines() {
            if raw.trim().is_empty() || raw.trim_start().starts_with('#') {
                continue;
            }
            let stripped = strip_comment(raw);
            if stripped.trim().is_empty() {
                continue;
            }
            let indent = stripped.len() - stripped.trim_start_matches(' ').len();
            lines.push(YamlLine {
                indent,
                text: stripped.trim().to_string(),
            });
        }
        let start_indent = lines.first().map(|line| line.indent).unwrap_or(0);
        let (parsed, _) = parse_block(&lines, 0, start_indent)?;
        if !parsed.is_object() {
            return Err("the SLO config must be a mapping at the top level".to_string());
        }
        Ok(parsed)
    }

    pub fn load_config(path: &Path) -> Result<Map<String, Value>, PilotConfigError> {
        let raw = fs::read_to_string(path).map_err(|error| {
            PilotConfigError::single(format!("cannot read {}: {error}", path.display()))
        })?;
        let parsed = parse_simple_yaml(&raw).map_err(|error| {
            PilotConfigError::single(format!("{}: {error}", path.display()))
        })?;
        match parsed {
            Value::Object(map) => Ok(map),
            _ => Err(PilotConfigError::single(format!(
                "{}: the decision record must be a mapping",
                path.display()
            ))),
        }
    }

    // --- Validation helpers ------------------------------------------------

    fn text_value(value: Option<&Value>) -> bool {
        matches!(value, Some(Value::String(s)) if !s.trim().is_empty())
    }

    fn integer(value: Option<&Value>, minimum: i64) -> bool {
        match value {
            Some(Value::Number(n)) => n.as_i64().map(|v| v >= minimum).unwrap_or(false),
            _ => false,
        }
    }

    fn integer_value(value: Option<&Value>) -> Option<i64> {
        match value {
            Some(Value::Number(n)) => n.as_i64(),
            _ => None,
        }
    }

    fn restricted(value: Option<&Value>) -> bool {
        match value {
            Some(Value::String(s)) if !s.trim().is_empty() => {
                let trimmed = s.trim();
                RESTRICTED_PREFIXES
                    .iter()
                    .any(|prefix| trimmed.starts_with(prefix))
            }
            _ => false,
        }
    }

    fn full_sha(value: Option<&Value>) -> bool {
        match value {
            Some(Value::String(s)) => {
                s.len() == 40 && s.chars().all(|c| c.is_ascii_digit() || ('a'..='f').contains(&c))
            }
            _ => false,
        }
    }

    fn digest_ok(value: Option<&Value>) -> bool {
        match value {
            Some(Value::String(s)) => {
                s.len() == 71
                    && s.starts_with("sha256:")
                    && s[7..]
                        .chars()
                        .all(|c| c.is_ascii_digit() || ('a'..='f').contains(&c))
            }
            _ => false,
        }
    }

    fn account_ok(value: &str) -> bool {
        let chars: Vec<char> = value.chars().collect();
        if chars.len() < 3 || chars.len() > 64 {
            return false;
        }
        let first = chars[0];
        if !(first.is_ascii_lowercase() || first.is_ascii_digit()) {
            return false;
        }
        chars
            .iter()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || *c == '-')
    }

    fn proof<'a>(
        config: &'a Map<String, Value>,
        lane: &str,
        field: &str,
    ) -> Option<&'a Value> {
        config.get(&format!("proof.{lane}.{field}"))
    }

    fn feature<'a>(
        config: &'a Map<String, Value>,
        name: &str,
        field: &str,
    ) -> Option<&'a Value> {
        config.get(&format!("feature.{name}.{field}"))
    }

    pub fn enabled_features(config: &Map<String, Value>) -> Vec<String> {
        let mut names: Vec<String> = FEATURES
            .iter()
            .filter(|(name, _)| {
                feature(config, name, "enabled")
                    .and_then(Value::as_bool)
                    == Some(true)
            })
            .map(|(name, _)| (*name).to_string())
            .collect();
        names.sort();
        names
    }

    fn lane_of_feature(name: &str) -> Option<&'static str> {
        FEATURES
            .iter()
            .find(|(feature_name, _)| *feature_name == name)
            .map(|(_, lane)| *lane)
    }

    fn feature_names() -> Vec<&'static str> {
        FEATURES.iter().map(|(name, _)| *name).collect()
    }

    pub fn validate(config: &Map<String, Value>, now: Option<f64>) -> Vec<String> {
        validate_with_root(config, now, &repo_root())
    }

    pub fn validate_with_root(
        config: &Map<String, Value>,
        now: Option<f64>,
        root: &Path,
    ) -> Vec<String> {
        validate_at(config, now, root)
    }

    fn validate_at(
        config: &Map<String, Value>,
        now: Option<f64>,
        root: &Path,
    ) -> Vec<String> {
        let now = now.unwrap_or_else(now_epoch);
        let mut problems: Vec<String> = Vec::new();
        if config.get("version").and_then(Value::as_i64) != Some(1) {
            problems.push("version must be 1".to_string());
        }
        if config.get("issue").and_then(Value::as_i64) != Some(3775) {
            problems.push("issue must be 3775".to_string());
        }
        let status = config.get("status").and_then(Value::as_str);
        if !status.map(|s| STATUSES.contains(&s)).unwrap_or(false) {
            problems.push(format!("status must be one of {}", STATUSES.join(", ")));
        }
        for key in [
            "pilot",
            "owner",
            "decision_maker",
            "technical_owner",
            "on_call_backup",
        ] {
            if !text_value(config.get(key)) {
                problems.push(format!("{key} is required"));
            }
        }
        let approved = parse_moment_value(config.get("approved_at"));
        let expires = parse_moment_value(config.get("expires_at"));
        if approved.is_none() {
            problems.push("approved_at must be an ISO-8601 timestamp".to_string());
        }
        match expires {
            None => problems.push("expires_at must be an ISO-8601 timestamp".to_string()),
            Some(value) if value <= now => {
                let raw = config
                    .get("expires_at")
                    .map(value_display)
                    .unwrap_or_else(|| "None".to_string());
                problems.push(format!("pilot decision expired at {raw}"));
            }
            _ => {}
        }
        if let (Some(approved), Some(expires)) = (approved, expires) {
            if approved >= expires {
                problems.push("approved_at must be before expires_at".to_string());
            }
        }
        if let Some(approved) = approved {
            if approved > now + 24.0 * 3600.0 {
                problems.push("approved_at is in the future".to_string());
            }
        }
        for key in ["observation_window_hours", "approval_interval_hours"] {
            if !integer(config.get(key), 1) {
                problems.push(format!("{key} must be a positive integer"));
            }
        }
        let build_sha_value = config.get("build.sha");
        if !full_sha(build_sha_value) {
            problems.push("build.sha must be a full 40-character commit SHA".to_string());
        }
        let digest = config.get("build.image_digest");
        if !digest_ok(digest) {
            problems.push("build.image_digest must be sha256:<64 lowercase hex>".to_string());
        }
        if !text_value(config.get("build.config_revision")) {
            problems.push("build.config_revision is required".to_string());
        }
        let max_accounts = config.get("cohort.max_accounts");
        if !integer(max_accounts, 1) {
            problems.push("cohort.max_accounts must be a positive integer".to_string());
        } else if let Some(value) = integer_value(max_accounts) {
            if value > MAX_COHORT_ACCOUNTS {
                problems.push(format!(
                    "cohort.max_accounts {value} exceeds the hard cap of {MAX_COHORT_ACCOUNTS}"
                ));
            }
        }
        let mut ceilings: HashMap<&str, i64> = HashMap::new();
        for key in [
            "cohort.max_concurrent_sessions",
            "cohort.max_concurrent_editors",
            "cohort.max_ai_turns",
        ] {
            let value = config.get(key);
            if !integer(value, 1) {
                problems.push(format!("{key} must be a positive integer"));
            } else if let Some(number) = integer_value(value) {
                ceilings.insert(key, number);
            }
        }
        if let (Some(sessions), Some(editors)) = (
            ceilings.get("cohort.max_concurrent_sessions"),
            ceilings.get("cohort.max_concurrent_editors"),
        ) {
            if editors > sessions {
                problems.push(
                    "cohort.max_concurrent_editors cannot exceed cohort.max_concurrent_sessions"
                        .to_string(),
                );
            }
        }
        let accounts_value = config.get("cohort.accounts");
        match accounts_value {
            Some(Value::Array(accounts)) => {
                if integer(max_accounts, 1) {
                    if let Some(max) = integer_value(max_accounts) {
                        if accounts.len() as i64 > max {
                            problems.push(format!(
                                "cohort.accounts has {} entries, above cohort.max_accounts {max}",
                                accounts.len()
                            ));
                        }
                    }
                }
                let mut seen: HashSet<String> = HashSet::new();
                for (index, account) in accounts.iter().enumerate() {
                    let valid = match account {
                        Value::String(text) if !text.trim().is_empty() && account_ok(text) => {
                            Some(text.clone())
                        }
                        _ => None,
                    };
                    let Some(account_id) = valid else {
                        problems.push(format!(
                            "cohort.accounts[{index}] must be an opaque account id"
                        ));
                        continue;
                    };
                    if seen.contains(&account_id) {
                        problems.push(format!(
                            "cohort.accounts[{index}] `{account_id}` is duplicated"
                        ));
                    }
                    seen.insert(account_id);
                }
                if seen.len() != accounts.len() {
                    problems.push("cohort.accounts contains duplicate ids".to_string());
                }
            }
            _ => problems.push("cohort.accounts must be a list".to_string()),
        }
        let admitted_value = config.get("cohort.admitted");
        if !integer(admitted_value, 0) {
            problems.push("cohort.admitted must be a non-negative integer".to_string());
        } else if let Some(admitted) = integer_value(admitted_value) {
            if integer(max_accounts, 1)
                && integer_value(max_accounts).map(|m| admitted > m).unwrap_or(false)
            {
                problems.push("cohort.admitted exceeds cohort.max_accounts".to_string());
            } else if let Some(Value::Array(accounts)) = accounts_value {
                if admitted > accounts.len() as i64 {
                    problems.push("cohort.admitted exceeds the nominated cohort".to_string());
                }
            }
        }
        let admissions_open = match config.get("cohort.admissions_open") {
            Some(Value::Bool(value)) => *value,
            _ => {
                problems.push("cohort.admissions_open must be true or false".to_string());
                false
            }
        };
        for lane in MANDATORY_PROOFS {
            let state_value = proof(config, lane, "state");
            let state = state_value.and_then(Value::as_str);
            if !state.map(|s| PROOF_STATES.contains(&s)).unwrap_or(false) {
                problems.push(format!(
                    "proof.{lane}.state must be one of {}",
                    PROOF_STATES.join(", ")
                ));
                continue;
            }
            let state = state.unwrap_or("");
            let proof_build = proof(config, lane, "build");
            let build_matches = proof_build.and_then(Value::as_str)
                == build_sha_value.and_then(Value::as_str);
            if state == "pass" && !build_matches {
                problems.push(format!(
                    "proof.{lane}.build must match build.sha for a PASS"
                ));
            } else if proof_build.is_some() && !proof_build.map(Value::is_null).unwrap_or(true) {
                if proof_build.and_then(Value::as_str) != build_sha_value.and_then(Value::as_str) {
                    problems.push(format!("proof.{lane}.build does not match build.sha"));
                }
            }
            if state == "pass" {
                if !restricted(proof(config, lane, "evidence")) {
                    problems.push(format!(
                        "proof.{lane}.evidence must be a private: or restricted: reference"
                    ));
                }
                if !text_value(proof(config, lane, "approved_by")) {
                    problems.push(format!("proof.{lane}.approved_by is required for a PASS"));
                }
                match parse_moment_value(proof(config, lane, "verified_at")) {
                    None => problems.push(format!(
                        "proof.{lane}.verified_at must be an ISO-8601 timestamp"
                    )),
                    Some(verified) if verified > now + 24.0 * 3600.0 => {
                        problems.push(format!("proof.{lane}.verified_at is in the future"))
                    }
                    _ => {}
                }
            }
            if matches!(status, Some("approved" | "active")) && state != "pass" {
                problems.push(format!(
                    "proof.{lane}.state is {state}; an approved pilot requires PASS"
                ));
            }
        }
        let known: HashSet<&str> = feature_names().into_iter().collect();
        for key in config.keys() {
            if let Some(rest) = key.strip_prefix("feature.") {
                if let Some(name) = rest.strip_suffix(".enabled") {
                    if !name.is_empty() && !name.contains('.') && !known.contains(name) {
                        problems.push(format!("unknown feature gate `{name}`"));
                    }
                }
            }
        }
        for (name, lane) in FEATURES {
            let enabled = feature(config, name, "enabled");
            let requested = feature(config, name, "requested");
            let declared_lane = feature(config, name, "lane");
            if !matches!(enabled, Some(Value::Bool(_))) {
                problems.push(format!("feature.{name}.enabled must be true or false"));
            }
            if !matches!(requested, Some(Value::Bool(_))) {
                problems.push(format!("feature.{name}.requested must be true or false"));
            }
            if declared_lane.and_then(Value::as_str) != Some(lane) {
                problems.push(format!("feature.{name}.lane must be `{lane}`"));
            }
            if enabled.and_then(Value::as_bool) != Some(true) {
                continue;
            }
            if requested.and_then(Value::as_bool) != Some(true) {
                problems.push(format!(
                    "feature.{name} cannot be enabled without being requested"
                ));
            }
            if !matches!(status, Some("approved" | "active")) {
                let shown = status.unwrap_or("None");
                problems.push(format!(
                    "feature.{name} cannot be enabled while status is {shown}"
                ));
            }
            if proof(config, lane, "state").and_then(Value::as_str) != Some("pass") {
                problems.push(format!(
                    "feature.{name} is enabled without a PASS proof for lane `{lane}`"
                ));
            }
            if let Some(proof_build) = proof(config, lane, "build") {
                if !proof_build.is_null()
                    && proof_build.as_str() != build_sha_value.and_then(Value::as_str)
                {
                    problems.push(format!(
                        "feature.{name} proof is pinned to {}, not build.sha",
                        value_display(proof_build)
                    ));
                }
            }
        }
        if matches!(status, Some("proposed" | "paused" | "rolled-back")) && admissions_open {
            let shown = status.unwrap_or("");
            problems.push(format!(
                "cohort.admissions_open must be false while status is {shown}"
            ));
        }
        if status == Some("proposed") {
            match config.get("cohort.admitted") {
                None | Some(Value::Null) => {}
                Some(Value::Number(n)) if n.as_i64() == Some(0) => {}
                _ => problems.push("cohort.admitted must be 0 while status is proposed".to_string()),
            }
        }
        if status == Some("rolled-back") && !enabled_features(config).is_empty() {
            problems.push("no feature gate may remain enabled after a rollback".to_string());
        }
        let last_good = config.get("rollback.last_known_good_sha");
        if !full_sha(last_good) {
            problems.push(
                "rollback.last_known_good_sha must be a full 40-character SHA".to_string(),
            );
        } else if last_good.and_then(Value::as_str)
            == build_sha_value.and_then(Value::as_str)
        {
            problems
                .push("rollback.last_known_good_sha must differ from build.sha".to_string());
        }
        for key in ["rollback.runbook", "rollback.drain_runbook"] {
            let relative = config.get(key);
            if !text_value(relative) {
                problems.push(format!("{key} is required"));
            } else if let Some(rel) = relative.and_then(Value::as_str) {
                if !root.join(rel).is_file() {
                    problems.push(format!("{key} `{rel}` does not exist"));
                }
            }
        }
        let rehearsed = parse_moment_value(config.get("rollback.rehearsed_at"));
        let window = config.get("rollback.rehearsal_window_days");
        if !integer(window, 1) {
            problems.push("rollback.rehearsal_window_days must be a positive integer".to_string());
        }
        match rehearsed {
            None => problems.push("rollback.rehearsed_at must be an ISO-8601 timestamp".to_string()),
            Some(value) => {
                if value > now + 24.0 * 3600.0 {
                    problems.push("rollback.rehearsed_at is in the future".to_string());
                } else if integer(window, 1) {
                    if let Some(days) = integer_value(window) {
                        if now - value > days as f64 * 86400.0 {
                            let command = config
                                .get("rollback.rehearsal_command")
                                .map(value_display)
                                .unwrap_or_else(|| "None".to_string());
                            problems.push(format!(
                                "rollback rehearsal is stale; rerun {command}"
                            ));
                        }
                    }
                }
            }
        }
        if config.get("rollback.rehearsal_state").and_then(Value::as_str) != Some("pass") {
            problems.push("rollback.rehearsal_state must be pass".to_string());
        }
        if !restricted(config.get("rollback.rehearsal_evidence")) {
            problems.push(
                "rollback.rehearsal_evidence must be a private: or restricted: reference"
                    .to_string(),
            );
        }
        let rehearsal_command = config.get("rollback.rehearsal_command");
        if !text_value(rehearsal_command) {
            problems.push("rollback.rehearsal_command is required".to_string());
        } else if let Some(command) = rehearsal_command.and_then(Value::as_str) {
            if !command.contains("rollback") || !command.contains("--dry-run") {
                problems.push(
                    "rollback.rehearsal_command must invoke the rollback dry-run".to_string(),
                );
            }
        }
        problems
    }

    fn valid_or_denied(
        config: &Map<String, Value>,
        now: Option<f64>,
    ) -> Option<Decision> {
        let problems = validate(config, now);
        if !problems.is_empty() {
            return Some(Decision {
                allowed: false,
                reason: format!("configuration-invalid: {}", problems[0]),
            });
        }
        None
    }

    pub fn admit(
        config: &Map<String, Value>,
        signals: &Signals,
        now: Option<f64>,
    ) -> Decision {
        if let Some(denied) = valid_or_denied(config, now) {
            return denied;
        }
        let status = config.get("status").and_then(Value::as_str);
        if !matches!(status, Some("approved" | "active")) {
            return Decision {
                allowed: false,
                reason: "decision-not-active".to_string(),
            };
        }
        if config.get("cohort.admissions_open").and_then(Value::as_bool) != Some(true) {
            return Decision {
                allowed: false,
                reason: "admissions-closed".to_string(),
            };
        }
        if Some(signals.build_sha.as_str()) != config.get("build.sha").and_then(Value::as_str) {
            return Decision {
                allowed: false,
                reason: "build-mismatch".to_string(),
            };
        }
        if signals.unresolved_integrity_incident {
            return Decision {
                allowed: false,
                reason: "integrity-incident".to_string(),
            };
        }
        if !signals.fresh {
            return Decision {
                allowed: false,
                reason: "signals-stale".to_string(),
            };
        }
        if !signals.within_limits {
            return Decision {
                allowed: false,
                reason: "outside-approved-limits".to_string(),
            };
        }
        let ceiling = |key: &str| config.get(key).and_then(Value::as_i64).unwrap_or(0);
        if signals.admitted >= ceiling("cohort.max_accounts") {
            return Decision {
                allowed: false,
                reason: "cohort-full".to_string(),
            };
        }
        if signals.concurrent_sessions >= ceiling("cohort.max_concurrent_sessions") {
            return Decision {
                allowed: false,
                reason: "session-ceiling".to_string(),
            };
        }
        if signals.concurrent_editors >= ceiling("cohort.max_concurrent_editors") {
            return Decision {
                allowed: false,
                reason: "editor-ceiling".to_string(),
            };
        }
        if signals.ai_turns >= ceiling("cohort.max_ai_turns") {
            return Decision {
                allowed: false,
                reason: "ai-ceiling".to_string(),
            };
        }
        Decision {
            allowed: true,
            reason: "admitted".to_string(),
        }
    }

    pub fn feature_decision(
        config: &Map<String, Value>,
        feature_name: &str,
        signals: Option<&Signals>,
        now: Option<f64>,
    ) -> Decision {
        let Some(lane) = lane_of_feature(feature_name) else {
            return Decision {
                allowed: false,
                reason: "unknown-feature".to_string(),
            };
        };
        if let Some(denied) = valid_or_denied(config, now) {
            return denied;
        }
        if !matches!(
            config.get("status").and_then(Value::as_str),
            Some("approved" | "active")
        ) {
            return Decision {
                allowed: false,
                reason: "decision-not-active".to_string(),
            };
        }
        if feature(config, feature_name, "enabled").and_then(Value::as_bool) != Some(true) {
            return Decision {
                allowed: false,
                reason: "feature-disabled".to_string(),
            };
        }
        if proof(config, lane, "state").and_then(Value::as_str) != Some("pass") {
            return Decision {
                allowed: false,
                reason: format!("proof-missing:{lane}"),
            };
        }
        if let Some(proof_build) = proof(config, lane, "build") {
            if !proof_build.is_null()
                && proof_build.as_str() != config.get("build.sha").and_then(Value::as_str)
            {
                return Decision {
                    allowed: false,
                    reason: "proof-build-mismatch".to_string(),
                };
            }
        }
        if let Some(signals) = signals {
            if Some(signals.build_sha.as_str())
                != config.get("build.sha").and_then(Value::as_str)
            {
                return Decision {
                    allowed: false,
                    reason: "build-mismatch".to_string(),
                };
            }
            if signals.unresolved_integrity_incident {
                return Decision {
                    allowed: false,
                    reason: "integrity-incident".to_string(),
                };
            }
            if !signals.fresh {
                return Decision {
                    allowed: false,
                    reason: "signals-stale".to_string(),
                };
            }
        }
        Decision {
            allowed: true,
            reason: "enabled".to_string(),
        }
    }

    struct NormalisedState {
        admissions_open: bool,
        features: Map<String, Value>,
        sessions: Vec<Value>,
        writes: Vec<Value>,
        build_sha: String,
    }

    fn normalise_state(
        config: &Map<String, Value>,
        state: &Value,
    ) -> Result<NormalisedState, PilotConfigError> {
        let map = match state.as_object() {
            Some(map) => map,
            None => {
                return Err(PilotConfigError::single(
                    "rollback state must be a JSON object",
                ))
            }
        };
        let admissions_open = match map.get("admissions_open") {
            None => false,
            Some(Value::Bool(value)) => *value,
            _ => {
                return Err(PilotConfigError::single(
                    "state.admissions_open must be true or false",
                ))
            }
        };
        let features = match map.get("features") {
            None => Map::new(),
            Some(Value::Object(features))
                if features.values().all(|value| matches!(value, Value::Bool(_))) =>
            {
                features.clone()
            }
            _ => {
                return Err(PilotConfigError::single(
                    "state.features must map feature names to booleans",
                ))
            }
        };
        let sessions = match map.get("active_sessions") {
            None => Vec::new(),
            Some(Value::Array(items)) if items.iter().all(Value::is_object) => items.clone(),
            _ => {
                return Err(PilotConfigError::single(
                    "state.active_sessions must be a list of objects",
                ))
            }
        };
        let writes = match map.get("accepted_writes") {
            None => Vec::new(),
            Some(Value::Array(items)) if items.iter().all(Value::is_object) => items.clone(),
            _ => {
                return Err(PilotConfigError::single(
                    "state.accepted_writes must be a list of objects",
                ))
            }
        };
        let build_sha = match map.get("build_sha") {
            Some(Value::String(text)) if !text.is_empty() => text.clone(),
            Some(Value::Null) | Some(Value::String(_)) | None => config
                .get("build.sha")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string(),
            Some(_) => {
                return Err(PilotConfigError::single(
                    "state.build_sha must be a full 40-character SHA",
                ))
            }
        };
        if !full_sha(Some(&Value::String(build_sha.clone()))) {
            return Err(PilotConfigError::single(
                "state.build_sha must be a full 40-character SHA",
            ));
        }
        Ok(NormalisedState {
            admissions_open,
            features,
            sessions,
            writes,
            build_sha,
        })
    }

    fn entry<'a>(value: &'a Value, key: &str) -> Option<&'a Value> {
        value.as_object().and_then(|map| map.get(key))
    }

    fn sequence_sort_key(value: &Value, field: &str, id_field: &str) -> (i64, String) {
        let sequence = entry(value, field).and_then(Value::as_i64).unwrap_or(0);
        let id = entry(value, id_field).map(py_str_value).unwrap_or_default();
        (sequence, id)
    }

    pub fn rollback_plan(
        config: &Map<String, Value>,
        state: Option<&Value>,
        now: Option<f64>,
    ) -> Result<Value, PilotConfigError> {
        let problems = validate(config, now);
        if !problems.is_empty() {
            return Err(PilotConfigError::new(problems));
        }
        let empty_state = Value::Object(Map::new());
        let data = normalise_state(config, state.unwrap_or(&empty_state))?;
        let target = config.get("rollback.last_known_good_sha").cloned().unwrap_or(Value::Null);
        let sessions = data.sessions;
        let writes = data.writes;

        let mut sequences: Vec<i64> = Vec::new();
        for entry_value in &sessions {
            if let Some(value) = entry(entry_value, "accepted_sequence").and_then(Value::as_i64) {
                if value >= 0 {
                    sequences.push(value);
                }
            }
        }
        for entry_value in &writes {
            if let Some(value) = entry(entry_value, "sequence").and_then(Value::as_i64) {
                if value >= 0 {
                    sequences.push(value);
                }
            }
        }
        let cutoff = sequences.into_iter().max().unwrap_or(0);

        let mut steps: Vec<Value> = Vec::new();
        let mut push_step = |action: &str, changed: bool, mut detail: Map<String, Value>| {
            detail.insert("action".to_string(), Value::String(action.to_string()));
            detail.insert("changed".to_string(), Value::Bool(changed));
            steps.push(Value::Object(detail));
        };
        let mut detail = Map::new();
        detail.insert(
            "detail".to_string(),
            Value::String(
                "Set admissions_open=false before the drain so no new account or session enters the cohort."
                    .to_string(),
            ),
        );
        push_step("close-admissions", data.admissions_open, detail);

        let mut enabled: Vec<String> = data
            .features
            .iter()
            .filter(|(_, value)| value.as_bool() == Some(true))
            .map(|(name, _)| name.clone())
            .collect();
        enabled.sort();
        if enabled.is_empty() {
            let mut detail = Map::new();
            detail.insert(
                "detail".to_string(),
                Value::String("No feature gate is on; nothing to pause.".to_string()),
            );
            push_step("pause-features", false, detail);
        } else {
            for feature_name in enabled {
                let mut detail = Map::new();
                detail.insert("feature".to_string(), Value::String(feature_name));
                detail.insert(
                    "detail".to_string(),
                    Value::String(
                        "Switch the gate off; in-flight work is drained below.".to_string(),
                    ),
                );
                push_step("pause-feature", true, detail);
            }
        }

        if sessions.is_empty() {
            let mut detail = Map::new();
            detail.insert(
                "detail".to_string(),
                Value::String("No active pilot session to drain.".to_string()),
            );
            push_step("drain-sessions", false, detail);
        } else {
            let mut ordered_sessions: Vec<&Value> = sessions.iter().collect();
            ordered_sessions.sort_by(|a, b| {
                sequence_sort_key(a, "accepted_sequence", "id")
                    .cmp(&sequence_sort_key(b, "accepted_sequence", "id"))
            });
            for entry_value in ordered_sessions {
                let mut detail = Map::new();
                detail.insert(
                    "session".to_string(),
                    entry(entry_value, "id").cloned().unwrap_or(Value::Null),
                );
                detail.insert(
                    "through_sequence".to_string(),
                    entry(entry_value, "accepted_sequence")
                        .cloned()
                        .unwrap_or(Value::Null),
                );
                detail.insert(
                    "detail".to_string(),
                    Value::String(
                        "Stop accepting new work for this session, wait for its acknowledged work through the cutoff, then close it."
                            .to_string(),
                    ),
                );
                push_step("drain-session", true, detail);
            }
        }

        let mut gaps: Vec<String> = Vec::new();
        let mut ordered_writes: Vec<&Value> = writes.iter().collect();
        ordered_writes.sort_by(|a, b| {
            sequence_sort_key(a, "sequence", "id").cmp(&sequence_sort_key(b, "sequence", "id"))
        });
        for entry_value in ordered_writes {
            let identifier = entry(entry_value, "id").cloned().unwrap_or(Value::Null);
            let durable = entry(entry_value, "durable").and_then(Value::as_bool) == Some(true);
            if !durable {
                gaps.push(py_str_value(&identifier));
            }
            let mut detail = Map::new();
            detail.insert("write".to_string(), identifier);
            detail.insert(
                "sequence".to_string(),
                entry(entry_value, "sequence").cloned().unwrap_or(Value::Null),
            );
            detail.insert(
                "document".to_string(),
                entry(entry_value, "document").cloned().unwrap_or(Value::Null),
            );
            detail.insert("durable".to_string(), Value::Bool(durable));
            detail.insert(
                "detail".to_string(),
                Value::String(
                    if durable {
                        "Read back the acknowledged write and keep it in place; never delete or overwrite accepted work."
                    } else {
                        "Acknowledged work is not proven durable; preserve it and escalate the gap before declaring the rollback complete."
                    }
                    .to_string(),
                ),
            );
            push_step(
                if durable { "verify-write" } else { "reconcile-gap" },
                !durable,
                detail,
            );
        }
        if writes.is_empty() {
            let mut detail = Map::new();
            detail.insert(
                "detail".to_string(),
                Value::String("No acknowledged write to reconcile.".to_string()),
            );
            push_step("reconcile-writes", false, detail);
        }

        let mut detail = Map::new();
        detail.insert(
            "source_build".to_string(),
            Value::String(data.build_sha.clone()),
        );
        detail.insert("target_build".to_string(), target.clone());
        detail.insert(
            "detail".to_string(),
            Value::String(
                "Return to the last known compatible application build. Database migrations are not rolled back; check the deploy runbook first."
                    .to_string(),
            ),
        );
        push_step(
            "rollback-build",
            data.build_sha.as_str() != target.as_str().unwrap_or(""),
            detail,
        );

        let mut checks = vec![
            "admissions_open is false".to_string(),
            "every feature gate is off".to_string(),
            "no pilot session remains active".to_string(),
            "every acknowledged write is still present".to_string(),
            "no acknowledged write was recreated or overwritten".to_string(),
            "the running build equals rollback.last_known_good_sha".to_string(),
        ];
        if !gaps.is_empty() {
            checks.push("reconciliation gaps are reported, not silently dropped".to_string());
        }
        let mut detail = Map::new();
        detail.insert(
            "checks".to_string(),
            Value::Array(checks.into_iter().map(Value::String).collect()),
        );
        detail.insert("cutoff_sequence".to_string(), Value::from(cutoff));
        push_step("verify", false, detail);

        let write_ids = || -> Vec<Value> {
            writes
                .iter()
                .map(|entry_value| {
                    entry(entry_value, "id").cloned().unwrap_or(Value::Null)
                })
                .collect()
        };
        Ok(obj(vec![
            ("dry_run", Value::Bool(true)),
            ("ready", Value::Bool(gaps.is_empty())),
            ("cutoff_sequence", Value::from(cutoff)),
            ("source_build", Value::String(data.build_sha)),
            ("target_build", target),
            (
                "cohort_max_accounts",
                config
                    .get("cohort.max_accounts")
                    .cloned()
                    .unwrap_or(Value::Null),
            ),
            ("accepted_writes", Value::Array(write_ids())),
            ("preserved_writes", Value::Array(write_ids())),
            (
                "reconcile_gaps",
                Value::Array(gaps.into_iter().map(Value::String).collect()),
            ),
            ("steps", Value::Array(steps)),
        ]))
    }

    pub fn rehearsal_config(base: &Map<String, Value>) -> Map<String, Value> {
        let mut config = base.clone();
        config.insert("status".to_string(), Value::String("approved".to_string()));
        config.insert(
            "cohort.admissions_open".to_string(),
            Value::Bool(true),
        );
        config.insert("cohort.admitted".to_string(), Value::from(5));
        let build_sha = config
            .get("build.sha")
            .cloned()
            .unwrap_or(Value::String(String::new()));
        for lane in MANDATORY_PROOFS {
            config.insert(
                format!("proof.{lane}.state"),
                Value::String("pass".to_string()),
            );
            config.insert(
                format!("proof.{lane}.evidence"),
                Value::String(format!("private:pilot/proofs/{lane}")),
            );
            config.insert(
                format!("proof.{lane}.approved_by"),
                Value::String("security-lead".to_string()),
            );
            config.insert(format!("proof.{lane}.build"), build_sha.clone());
            config.insert(
                format!("proof.{lane}.verified_at"),
                Value::String("2026-12-14T10:00:00Z".to_string()),
            );
        }
        config.insert(
            "feature.docs.enabled".to_string(),
            Value::Bool(true),
        );
        config.insert(
            "feature.sheets.enabled".to_string(),
            Value::Bool(true),
        );
        config
    }

    // --- Runtime policy ----------------------------------------------------

    fn json_int(value: &Value) -> Option<i64> {
        match value {
            Value::Number(n) => n.as_i64(),
            _ => None,
        }
    }

    fn valid_uuid(text: &str) -> Option<String> {
        let mut raw = text.trim();
        if let Some(rest) = raw.strip_prefix("urn:uuid:") {
            raw = rest;
        }
        if raw.starts_with('{') && raw.ends_with('}') && raw.len() >= 2 {
            raw = &raw[1..raw.len() - 1];
        }
        let hex: String = raw.chars().filter(|c| *c != '-').collect();
        if hex.len() != 32 || !hex.chars().all(|c| c.is_ascii_hexdigit()) {
            return None;
        }
        let lowered = hex.to_lowercase();
        let canonical = format!(
            "{}-{}-{}-{}-{}",
            &lowered[0..8],
            &lowered[8..12],
            &lowered[12..16],
            &lowered[16..20],
            &lowered[20..32]
        );
        Some(canonical)
    }

    pub fn runtime_policy(
        config: &Map<String, Value>,
        state: &Value,
        now: f64,
    ) -> Result<Value, PilotConfigError> {
        let problems = validate(config, Some(now));
        if !problems.is_empty() {
            return Err(PilotConfigError::new(problems));
        }
        let status = config.get("status").and_then(Value::as_str);
        let admissions_open = config
            .get("cohort.admissions_open")
            .and_then(Value::as_bool);
        if !matches!(status, Some("approved" | "active")) || admissions_open != Some(true) {
            return Err(PilotConfigError::single("pilot admissions are closed"));
        }
        let approved_at = parse_moment_value(config.get("approved_at"));
        let expires_at = parse_moment_value(config.get("expires_at"));
        let rehearsed_at = parse_moment_value(config.get("rollback.rehearsed_at"));
        let (approved_at, expires_at, rehearsed_at) =
            match (approved_at, expires_at, rehearsed_at) {
                (Some(a), Some(e), Some(r)) => (a, e, r),
                _ => {
                    return Err(PilotConfigError::single(
                        "missing approval or rehearsal time",
                    ))
                }
            };
        let approval_hours = config
            .get("approval_interval_hours")
            .and_then(Value::as_i64)
            .unwrap_or(0) as f64;
        let rehearsal_days = config
            .get("rollback.rehearsal_window_days")
            .and_then(Value::as_i64)
            .unwrap_or(0) as f64;
        let approval_end = approved_at + approval_hours * 3600.0;
        let rehearsal_end = rehearsed_at + rehearsal_days * 86400.0;
        if now < approved_at
            || now < rehearsed_at
            || now >= approval_end.min(rehearsal_end)
        {
            return Err(PilotConfigError::single(
                "approval or rehearsal is not current",
            ));
        }
        for lane in MANDATORY_PROOFS {
            let verified = parse_moment_value(proof(config, lane, "verified_at"));
            if verified.map(|v| v > now).unwrap_or(true) {
                return Err(PilotConfigError::single(format!(
                    "proof {lane} has not been verified"
                )));
            }
        }
        let state_map = state.as_object().ok_or_else(|| {
            PilotConfigError::single("deployment state must be a JSON object")
        })?;
        for field in ["sha", "image_digest", "config_revision"] {
            let config_key = format!("build.{field}");
            if state_map.get(field) != config.get(&config_key) {
                return Err(PilotConfigError::single(format!(
                    "deployment {field} does not match the decision"
                )));
            }
        }
        let observed = parse_moment_value(state_map.get("observed_at"));
        let observed = match observed {
            Some(value) if value <= now && now < value + RUNTIME_POLICY_TTL => value,
            _ => {
                return Err(PilotConfigError::single(
                    "deployment signal sample is stale or invalid",
                ))
            }
        };
        if state_map.get("within_limits").and_then(Value::as_bool) != Some(true)
            || state_map
                .get("unresolved_integrity_incident")
                .and_then(Value::as_bool)
                != Some(false)
        {
            return Err(PilotConfigError::single(
                "deployment signals do not permit pilot admissions",
            ));
        }
        for (key, ceiling_key) in [
            ("concurrent_sessions", "cohort.max_concurrent_sessions"),
            ("concurrent_editors", "cohort.max_concurrent_editors"),
            ("ai_turns", "cohort.max_ai_turns"),
        ] {
            let count = state_map.get(key).and_then(json_int);
            let ceiling = config.get(ceiling_key).and_then(Value::as_i64);
            match (count, ceiling) {
                (Some(value), Some(max)) if value >= 0 && value < max => {}
                _ => {
                    return Err(PilotConfigError::single(format!(
                        "{key} is missing or reached its ceiling"
                    )))
                }
            }
        }
        let deployment_limit = state_map
            .get("max_inflight_handlers_deployment")
            .and_then(json_int);
        let deployment_limit = match deployment_limit {
            Some(value) if (1..=128).contains(&value) => value,
            _ => {
                return Err(PilotConfigError::single(
                    "max_inflight_handlers_deployment must be between 1 and 128",
                ))
            }
        };
        let handler_limit = state_map
            .get("max_inflight_handlers_per_replica")
            .and_then(json_int);
        let handler_limit = match handler_limit {
            Some(value) if value >= 1 && value <= deployment_limit => value,
            _ => {
                return Err(PilotConfigError::single(
                    "max_inflight_handlers_per_replica must be within the deployment cap",
                ))
            }
        };
        let accounts = state_map.get("accounts").and_then(Value::as_object);
        let accounts = match accounts {
            Some(map) if !map.is_empty() => map,
            _ => return Err(PilotConfigError::single("an enrolled pilot roster is required")),
        };
        let admitted_count = config
            .get("cohort.admitted")
            .and_then(Value::as_i64)
            .unwrap_or(-1);
        let nominated: BTreeSet<&str> = config
            .get("cohort.accounts")
            .and_then(Value::as_array)
            .map(|items| items.iter().filter_map(Value::as_str).collect())
            .unwrap_or_default();
        if accounts.len() as i64 != admitted_count
            || !accounts.keys().all(|key| nominated.contains(key.as_str()))
        {
            return Err(PilotConfigError::single(
                "enrolled accounts must match the approved count and nominations",
            ));
        }
        let mut enrolled: HashSet<String> = HashSet::new();
        for value in accounts.values() {
            if let Value::String(text) = value {
                let parsed = valid_uuid(text).ok_or_else(|| {
                    PilotConfigError::single("invalid enrolled user UUID")
                })?;
                enrolled.insert(parsed);
            }
        }
        let nil_uuid = "00000000-0000-0000-0000-000000000000";
        if enrolled.len() != accounts.len() || enrolled.contains(nil_uuid) {
            return Err(PilotConfigError::single(
                "each enrolled account requires a distinct non-nil user UUID",
            ));
        }
        let routes = match state_map.get("routes").and_then(Value::as_array) {
            Some(routes) => routes,
            None => {
                return Err(PilotConfigError::single(
                    "a reviewed feature route matrix is required",
                ))
            }
        };
        let mut allowed_routes: Vec<Value> = Vec::new();
        let mut seen: HashSet<(String, String)> = HashSet::new();
        for entry_value in routes {
            let route = match entry_value.as_object() {
                Some(map)
                    if map.len() == 3
                        && map.contains_key("feature")
                        && map.contains_key("method")
                        && map.contains_key("path") =>
                {
                    map
                }
                _ => {
                    return Err(PilotConfigError::single(
                        "each feature route needs a feature, method and path",
                    ))
                }
            };
            let feature_name = route.get("feature").and_then(Value::as_str);
            let method = route.get("method").and_then(Value::as_str);
            let path = route.get("path").and_then(Value::as_str);
            let (feature_name, method, path) = match (feature_name, method, path) {
                (Some(f), Some(m), Some(p)) => (f, m, p),
                _ => {
                    return Err(PilotConfigError::single(
                        "route matrix fields must be strings",
                    ))
                }
            };
            if !feature_names().contains(&feature_name)
                || !RUNTIME_METHODS.contains(&method)
                || !path.starts_with('/')
                || path.chars().any(|c| matches!(c, '?' | '#' | '*'))
                || path.chars().any(|c| c.is_whitespace())
            {
                return Err(PilotConfigError::single(
                    "invalid feature route or wildcard path",
                ));
            }
            let key = (method.to_string(), path.to_string());
            if !seen.insert(key) {
                return Err(PilotConfigError::single(
                    "duplicate route in feature matrix",
                ));
            }
            if feature(config, feature_name, "enabled").and_then(Value::as_bool) == Some(true) {
                if feature(config, feature_name, "requested").and_then(Value::as_bool)
                    != Some(true)
                {
                    return Err(PilotConfigError::single(format!(
                        "enabled feature {feature_name} was not requested"
                    )));
                }
                allowed_routes.push(obj(vec![
                    ("method", Value::String(method.to_string())),
                    ("path", Value::String(path.to_string())),
                ]));
            }
        }
        let mut account_list: Vec<String> = enrolled.into_iter().collect();
        account_list.sort();
        let expiry = expires_at
            .min(approval_end)
            .min(rehearsal_end)
            .min(observed + RUNTIME_POLICY_TTL);
        Ok(obj(vec![
            ("version", Value::from(1)),
            (
                "build",
                config.get("build.sha").cloned().unwrap_or(Value::Null),
            ),
            (
                "image_digest",
                config
                    .get("build.image_digest")
                    .cloned()
                    .unwrap_or(Value::Null),
            ),
            (
                "config_revision",
                config
                    .get("build.config_revision")
                    .cloned()
                    .unwrap_or(Value::Null),
            ),
            ("issued_at", Value::String(format_iso_utc(now))),
            ("expires_at", Value::String(format_iso_utc(expiry))),
            (
                "max_accounts",
                config
                    .get("cohort.max_accounts")
                    .cloned()
                    .unwrap_or(Value::Null),
            ),
            (
                "max_inflight_handlers_per_replica",
                Value::from(handler_limit),
            ),
            (
                "max_inflight_handlers_deployment",
                Value::from(deployment_limit),
            ),
            (
                "accounts",
                Value::Array(account_list.into_iter().map(Value::String).collect()),
            ),
            ("routes", Value::Array(allowed_routes)),
        ]))
    }

    // --- Self-test ---------------------------------------------------------

    pub fn self_test(out: &mut dyn Write, err: &mut dyn Write) -> i32 {
        let base = match load_config(&default_config_path()) {
            Ok(config) => config,
            Err(error) => {
                let _ = writeln!(err, "self-test: cannot load config: {}", error.message());
                return 1;
            }
        };
        let mut problems: Vec<String> = Vec::new();
        let now = rehearsal_now();
        let base_problems = validate(&base, Some(now));
        if !base_problems.is_empty() {
            problems.push(format!(
                "shipped record is invalid: {}",
                python_json_pretty(
                    &Value::Array(base_problems.into_iter().map(Value::String).collect())
                )
            ));
        }
        if !enabled_features(&base).is_empty() {
            problems.push("shipped proposed record enables a feature".to_string());
        }
        if base.get("cohort.admissions_open").and_then(Value::as_bool) != Some(false) {
            problems.push("shipped proposed record opens admissions".to_string());
        }
        let approved = rehearsal_config(&base);
        let approved_problems = validate(&approved, Some(now));
        if !approved_problems.is_empty() {
            problems.push(format!(
                "synthetic approved record is invalid: {}",
                python_json_pretty(
                    &Value::Array(approved_problems.into_iter().map(Value::String).collect())
                )
            ));
        }
        let build_sha = approved
            .get("build.sha")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        let signals = Signals {
            build_sha: build_sha.clone(),
            fresh: true,
            within_limits: true,
            admitted: 5,
            concurrent_sessions: 7,
            concurrent_editors: 2,
            ai_turns: 1,
            unresolved_integrity_incident: false,
        };
        if !admit(&approved, &signals, Some(now)).allowed {
            problems.push("fresh in-ceiling admission was denied".to_string());
        }
        if !feature_decision(&approved, "docs", Some(&signals), Some(now)).allowed {
            problems.push("docs gate denied despite PASS proof".to_string());
        }
        let mut over_cap = approved.clone();
        over_cap.insert(
            "cohort.max_accounts".to_string(),
            Value::from(MAX_COHORT_ACCOUNTS + 1),
        );
        if !validate(&over_cap, Some(now))
            .iter()
            .any(|problem| problem.contains("hard cap"))
        {
            problems.push("raised account cap was not rejected".to_string());
        }
        let mut too_many = approved.clone();
        too_many.insert(
            "cohort.accounts".to_string(),
            Value::Array(
                (0..21)
                    .map(|index| Value::String(format!("pilot-account-{index:02}")))
                    .collect(),
            ),
        );
        if !validate(&too_many, Some(now))
            .iter()
            .any(|problem| problem.contains("above cohort.max_accounts"))
        {
            problems.push("over-full cohort was not rejected".to_string());
        }
        let mut gate_off = approved.clone();
        gate_off.insert("feature.docs.enabled".to_string(), Value::Bool(true));
        gate_off.insert(
            "proof.office.state".to_string(),
            Value::String("missing".to_string()),
        );
        if !validate(&gate_off, Some(now))
            .iter()
            .any(|problem| problem.contains("without a PASS proof"))
        {
            problems.push("enabled feature without proof was not rejected".to_string());
        }
        let stale_signals = Signals {
            build_sha: build_sha.clone(),
            fresh: false,
            within_limits: true,
            admitted: 5,
            ..Signals::default()
        };
        if admit(&approved, &stale_signals, Some(now)).allowed {
            problems.push("stale signals admitted a new account".to_string());
        }
        let mismatch_signals = Signals {
            build_sha: "0".repeat(40),
            fresh: true,
            within_limits: true,
            admitted: 5,
            ..Signals::default()
        };
        if admit(&approved, &mismatch_signals, Some(now)).allowed {
            problems.push("mismatched build admitted a new account".to_string());
        }
        let expired = now + 400.0 * 86400.0;
        if !validate(&approved, Some(expired))
            .iter()
            .any(|problem| problem.contains("expired"))
        {
            problems.push("expired pilot decision was accepted".to_string());
        }
        let mut stale = approved.clone();
        stale.insert(
            "rollback.rehearsed_at".to_string(),
            Value::String("2026-01-01T00:00:00Z".to_string()),
        );
        if !validate(&stale, Some(now))
            .iter()
            .any(|problem| problem.contains("stale"))
        {
            problems.push("stale rollback rehearsal was accepted".to_string());
        }
        let state = serde_json::json!({
            "admissions_open": true,
            "features": {"docs": true, "sheets": true},
            "active_sessions": [
                {"id": "session-1", "accepted_sequence": 41},
                {"id": "session-2", "accepted_sequence": 42}
            ],
            "accepted_writes": [
                {"id": "write-1", "sequence": 40, "durable": true, "document": "doc-a"},
                {"id": "write-2", "sequence": 42, "durable": false, "document": "doc-b"}
            ],
            "build_sha": build_sha
        });
        let plan = match rollback_plan(&approved, Some(&state), Some(now)) {
            Ok(plan) => plan,
            Err(error) => {
                let _ = writeln!(err, "self-test: rollback plan failed: {}", error.message());
                return 1;
            }
        };
        if plan.get("cutoff_sequence").and_then(Value::as_i64) != Some(42) {
            problems.push("rollback cutoff did not capture the accepted sequence".to_string());
        }
        let preserved = plan
            .get("preserved_writes")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        if preserved != vec![Value::String("write-1".to_string()), Value::String("write-2".to_string())] {
            problems.push("rollback did not preserve every acknowledged write".to_string());
        }
        let gaps = plan
            .get("reconcile_gaps")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        if gaps != vec![Value::String("write-2".to_string())] {
            problems.push("non-durable acknowledged write was not surfaced".to_string());
        }
        if plan.get("ready").and_then(Value::as_bool) == Some(true) {
            problems.push("rollback was declared ready with a reconciliation gap".to_string());
        }
        let steps = plan
            .get("steps")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        let action_names: String = steps
            .iter()
            .filter_map(|step| step.get("action").and_then(Value::as_str))
            .collect::<Vec<_>>()
            .join(" ")
            .to_lowercase();
        if ["delete", "overwrite", "drop", "truncate"]
            .iter()
            .any(|word| action_names.contains(word))
        {
            problems.push("rollback plan contains a destructive action".to_string());
        }
        let states_preserved = steps.iter().any(|step| {
            step.get("detail")
                .and_then(Value::as_str)
                .map(|detail| detail.to_lowercase().contains("never delete or overwrite"))
                .unwrap_or(false)
        });
        if !states_preserved {
            problems.push("rollback plan does not state that accepted work is preserved".to_string());
        }
        let target = approved
            .get("rollback.last_known_good_sha")
            .cloned()
            .unwrap_or(Value::Null);
        let targets_last_good = steps.iter().any(|step| {
            step.get("action").and_then(Value::as_str) == Some("rollback-build")
                && step.get("target_build") == Some(&target)
        });
        if !targets_last_good {
            problems.push("rollback did not target the last known good build".to_string());
        }
        let closed = serde_json::json!({
            "admissions_open": false,
            "features": {},
            "active_sessions": [],
            "accepted_writes": state.get("accepted_writes").cloned().unwrap_or(Value::Null),
            "build_sha": target
        });
        let second = match rollback_plan(&approved, Some(&closed), Some(now)) {
            Ok(plan) => plan,
            Err(_) => Value::Null,
        };
        let mut changed: Vec<String> = Vec::new();
        if let Some(steps) = second.get("steps").and_then(Value::as_array) {
            for step in steps {
                let action = step.get("action").and_then(Value::as_str).unwrap_or("");
                if step.get("changed").and_then(Value::as_bool) == Some(true)
                    && matches!(action, "close-admissions" | "pause-feature" | "rollback-build")
                {
                    changed.push(action.to_string());
                }
            }
        }
        changed.sort();
        changed.dedup();
        if !changed.is_empty() {
            problems.push(format!(
                "rollback is not idempotent: {} still change state",
                py_repr_str(&format!("{:?}", changed))
            ));
        }
        let admitted_count = approved
            .get("cohort.admitted")
            .and_then(Value::as_i64)
            .unwrap_or(0);
        let nominations = approved
            .get("cohort.accounts")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        let mut accounts_map = Map::new();
        for index in 0..admitted_count {
            if let Some(Value::String(name)) = nominations.get(index as usize) {
                accounts_map.insert(
                    name.clone(),
                    Value::String(format!("00000000-0000-4000-8000-{index:012}")),
                );
            }
        }
        let mut runtime = Map::new();
        runtime.insert(
            "sha".to_string(),
            approved.get("build.sha").cloned().unwrap_or(Value::Null),
        );
        runtime.insert(
            "image_digest".to_string(),
            approved
                .get("build.image_digest")
                .cloned()
                .unwrap_or(Value::Null),
        );
        runtime.insert(
            "config_revision".to_string(),
            approved
                .get("build.config_revision")
                .cloned()
                .unwrap_or(Value::Null),
        );
        runtime.insert(
            "observed_at".to_string(),
            Value::String(format_iso_utc(now - 5.0)),
        );
        runtime.insert("within_limits".to_string(), Value::Bool(true));
        runtime.insert(
            "unresolved_integrity_incident".to_string(),
            Value::Bool(false),
        );
        runtime.insert("concurrent_sessions".to_string(), Value::from(1));
        runtime.insert("concurrent_editors".to_string(), Value::from(1));
        runtime.insert("ai_turns".to_string(), Value::from(0));
        runtime.insert(
            "max_inflight_handlers_per_replica".to_string(),
            Value::from(4),
        );
        runtime.insert(
            "max_inflight_handlers_deployment".to_string(),
            Value::from(8),
        );
        runtime.insert("accounts".to_string(), Value::Object(accounts_map));
        runtime.insert(
            "routes".to_string(),
            serde_json::json!([
                {"feature": "docs", "method": "GET", "path": "/api/docs/:id"},
                {"feature": "slides", "method": "GET", "path": "/api/slides/:id"},
                {"feature": "sheets", "method": "POST", "path": "/api/sheet/:id/save"}
            ]),
        );
        let runtime_value = Value::Object(runtime);
        match runtime_policy(&approved, &runtime_value, now) {
            Err(error) => problems.push(format!(
                "synthetic runtime policy was refused: {}",
                error.message()
            )),
            Ok(policy) => {
                let routes: Vec<(String, String)> = policy
                    .get("routes")
                    .and_then(Value::as_array)
                    .map(|items| {
                        items
                            .iter()
                            .map(|route| {
                                (
                                    route
                                        .get("method")
                                        .and_then(Value::as_str)
                                        .unwrap_or("")
                                        .to_string(),
                                    route
                                        .get("path")
                                        .and_then(Value::as_str)
                                        .unwrap_or("")
                                        .to_string(),
                                )
                            })
                            .collect()
                    })
                    .unwrap_or_default();
                if routes
                    != vec![
                        ("GET".to_string(), "/api/docs/:id".to_string()),
                        ("POST".to_string(), "/api/sheet/:id/save".to_string()),
                    ]
                {
                    problems
                        .push("runtime policy admitted a disabled feature route".to_string());
                }
                let issued = parse_moment_value(policy.get("issued_at"));
                let expires = parse_moment_value(policy.get("expires_at"));
                let lifetime_ok = match (issued, expires) {
                    (Some(i), Some(e)) => {
                        let diff = e - i;
                        diff > 0.0 && diff <= 60.0
                    }
                    _ => false,
                };
                if !lifetime_ok {
                    problems.push("runtime policy is not short-lived".to_string());
                }
                let mut stale_runtime = runtime_value
                    .as_object()
                    .cloned()
                    .unwrap_or_else(Map::new);
                stale_runtime.insert(
                    "observed_at".to_string(),
                    Value::String(format_iso_utc(now - 300.0)),
                );
                if runtime_policy(&approved, &Value::Object(stale_runtime), now).is_ok() {
                    problems.push("stale deployment sample produced a runtime policy".to_string());
                }
            }
        }
        if !problems.is_empty() {
            for problem in problems {
                let _ = writeln!(err, "self-test: {problem}");
            }
            return 1;
        }
        let _ = writeln!(
            out,
            "pilot cohort self-test: cap, gates, expiry and dry-run rollback fail closed"
        );
        0
    }

    // --- CLI ---------------------------------------------------------------

    #[derive(Default)]
    struct CohortArgs {
        config: Option<String>,
        now: Option<String>,
        self_test: bool,
        json: bool,
        state: Option<String>,
        dry_run: bool,
        apply: bool,
        build: Option<String>,
        fresh: bool,
        within_limits: bool,
        integrity_incident: bool,
        admitted: i64,
        sessions: i64,
        editors: i64,
        ai_turns: i64,
        feature: Option<String>,
        command: Option<String>,
    }

    fn parse_cohort_args(args: &[String]) -> Result<CohortArgs, String> {
        let mut parsed = CohortArgs::default();
        let mut index = 0usize;
        while index < args.len() {
            let token = &args[index];
            let take = |index: &mut usize, name: &str| -> Result<String, String> {
                *index += 1;
                args.get(*index)
                    .cloned()
                    .ok_or_else(|| format!("argument {name}: expected one argument"))
            };
            match token.as_str() {
                "--config" => parsed.config = Some(take(&mut index, "--config")?),
                "--now" => parsed.now = Some(take(&mut index, "--now")?),
                "--self-test" => parsed.self_test = true,
                "--json" => parsed.json = true,
                "--state" => parsed.state = Some(take(&mut index, "--state")?),
                "--dry-run" => parsed.dry_run = true,
                "--apply" => parsed.apply = true,
                "--build" => parsed.build = Some(take(&mut index, "--build")?),
                "--fresh" => parsed.fresh = true,
                "--within-limits" => parsed.within_limits = true,
                "--integrity-incident" => parsed.integrity_incident = true,
                "--admitted" => {
                    parsed.admitted = take(&mut index, "--admitted")?
                        .parse()
                        .map_err(|_| "argument --admitted: invalid int".to_string())?
                }
                "--sessions" => {
                    parsed.sessions = take(&mut index, "--sessions")?
                        .parse()
                        .map_err(|_| "argument --sessions: invalid int".to_string())?
                }
                "--editors" => {
                    parsed.editors = take(&mut index, "--editors")?
                        .parse()
                        .map_err(|_| "argument --editors: invalid int".to_string())?
                }
                "--ai-turns" => {
                    parsed.ai_turns = take(&mut index, "--ai-turns")?
                        .parse()
                        .map_err(|_| "argument --ai-turns: invalid int".to_string())?
                }
                "--feature" => parsed.feature = Some(take(&mut index, "--feature")?),
                other if other.starts_with("--") => {
                    return Err(format!("unrecognized arguments: {other}"));
                }
                other => {
                    if parsed.command.is_none() {
                        parsed.command = Some(other.to_string());
                    } else {
                        return Err(format!("unrecognized arguments: {other}"));
                    }
                }
            }
            index += 1;
        }
        Ok(parsed)
    }

    fn load_state(path: Option<&str>) -> Result<Value, PilotConfigError> {
        let Some(path) = path else {
            return Ok(Value::Object(Map::new()));
        };
        let raw = fs::read_to_string(path).map_err(|error| {
            PilotConfigError::single(format!("cannot read state {path}: {error}"))
        })?;
        let parsed: Value = serde_json::from_str(&raw).map_err(|error| {
            PilotConfigError::single(format!("{path}: {error}"))
        })?;
        if !parsed.is_object() {
            return Err(PilotConfigError::single(format!(
                "{path}: state must be a JSON object"
            )));
        }
        Ok(parsed)
    }

    fn render_plan(plan: &Value, out: &mut dyn Write) {
        let cutoff = plan
            .get("cutoff_sequence")
            .and_then(Value::as_i64)
            .unwrap_or(0);
        let source_build = plan
            .get("source_build")
            .and_then(Value::as_str)
            .unwrap_or("");
        let target_build = plan
            .get("target_build")
            .and_then(Value::as_str)
            .unwrap_or("");
        let _ = writeln!(
            out,
            "rollback dry-run: cutoff sequence {cutoff}, {source_build} -> {target_build}"
        );
        let steps = plan
            .get("steps")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        for (index, step) in steps.iter().enumerate() {
            let changed = step.get("changed").and_then(Value::as_bool) == Some(true);
            let flag = if changed { "apply" } else { "keep " };
            let action = step.get("action").and_then(Value::as_str).unwrap_or("");
            let detail = step.get("detail").and_then(Value::as_str).unwrap_or("");
            let target = ["feature", "session", "write"]
                .iter()
                .find_map(|key| {
                    step.get(key).and_then(Value::as_str).filter(|s| !s.is_empty())
                })
                .unwrap_or("");
            let suffix = if target.is_empty() {
                String::new()
            } else {
                format!(" [{target}]")
            };
            let _ = writeln!(
                out,
                "  {:2}. {flag} {action}{suffix} — {detail}",
                index + 1
            );
        }
        let gaps: Vec<String> = plan
            .get("reconcile_gaps")
            .and_then(Value::as_array)
            .map(|items| items.iter().map(py_str_value).collect())
            .unwrap_or_default();
        if !gaps.is_empty() {
            let _ = writeln!(
                out,
                "  reconciliation gaps (preserved, escalated): {}",
                gaps.join(", ")
            );
            let _ = writeln!(
                out,
                "  REHEARSAL BLOCKED: acknowledged work did not reconcile."
            );
        } else {
            let _ = writeln!(
                out,
                "  REHEARSAL PASS: accepted work is preserved and reconciled."
            );
        }
        let _ = writeln!(out, "  no state was changed: this is a rehearsal.");
    }

    pub fn run(args: &[String], out: &mut dyn Write, err: &mut dyn Write) -> i32 {
        let parsed = match parse_cohort_args(args) {
            Ok(value) => value,
            Err(error) => {
                let _ = writeln!(err, "{error}");
                return 2;
            }
        };
        if parsed.self_test {
            return self_test(out, err);
        }
        let config_path = parsed
            .config
            .clone()
            .map(PathBuf::from)
            .unwrap_or_else(default_config_path);
        let config = match load_config(&config_path) {
            Ok(config) => config,
            Err(error) => {
                for problem in error.problems {
                    let _ = writeln!(err, "{problem}");
                }
                return 2;
            }
        };
        let now = match &parsed.now {
            Some(text) => match parse_moment_value(Some(&Value::String(text.clone()))) {
                Some(value) => Some(value),
                None => {
                    let _ = writeln!(err, "--now must be an ISO-8601 timestamp");
                    return 2;
                }
            },
            None => None,
        };
        let command = parsed.command.as_deref().unwrap_or("validate");
        if command == "validate" {
            let problems = validate(&config, now);
            if !problems.is_empty() {
                let _ = writeln!(err, "pilot cohort validation failed:");
                for problem in problems {
                    let _ = writeln!(err, "  - {problem}");
                }
                return 1;
            }
            let cap = config
                .get("cohort.max_accounts")
                .map(value_display)
                .unwrap_or_else(|| "None".to_string());
            let enabled_count = enabled_features(&config).len();
            let rehearsed = config
                .get("rollback.rehearsed_at")
                .map(value_display)
                .unwrap_or_else(|| "None".to_string());
            let _ = writeln!(
                out,
                "pilot cohort: PASS — cap {cap}, {enabled_count} feature gate(s) enabled, rollback rehearsed at {rehearsed}"
            );
            return 0;
        }
        if command == "runtime-policy" {
            if parsed.now.is_some() {
                let _ = writeln!(err, "--now is not supported for runtime policies");
                return 2;
            }
            let state_path = match parsed.state.as_deref() {
                Some(path) => path,
                None => {
                    let _ = writeln!(err, "the following arguments are required: --state");
                    return 2;
                }
            };
            let state = match load_state(Some(state_path)) {
                Ok(state) => state,
                Err(error) => {
                    for problem in error.problems {
                        let _ = writeln!(err, "{problem}");
                    }
                    return 1;
                }
            };
            match runtime_policy(&config, &state, now_epoch()) {
                Ok(policy) => {
                    let _ = writeln!(out, "{}", serde_json::to_string(&policy).unwrap_or_default());
                    return 0;
                }
                Err(error) => {
                    for problem in error.problems {
                        let _ = writeln!(err, "{problem}");
                    }
                    return 1;
                }
            }
        }
        if command == "admit" {
            let signals = Signals {
                build_sha: parsed.build.clone().unwrap_or_default(),
                fresh: parsed.fresh,
                within_limits: parsed.within_limits,
                unresolved_integrity_incident: parsed.integrity_incident,
                admitted: parsed.admitted,
                concurrent_sessions: parsed.sessions,
                concurrent_editors: parsed.editors,
                ai_turns: parsed.ai_turns,
            };
            let decision = admit(&config, &signals, now);
            if parsed.json {
                let _ = writeln!(
                    out,
                    "{}",
                    serde_json::to_string(&obj(vec![
                        ("allowed", Value::Bool(decision.allowed)),
                        ("reason", Value::String(decision.reason.clone())),
                    ]))
                    .unwrap_or_default()
                );
            }
            let verdict = if decision.allowed { "ALLOW" } else { "DENY" };
            let _ = writeln!(out, "{verdict} {}", decision.reason);
            return if decision.allowed { 0 } else { 1 };
        }
        if command == "gate" {
            let feature_name = match parsed.feature.as_deref() {
                Some(name) => name,
                None => {
                    let _ = writeln!(err, "the following arguments are required: --feature");
                    return 2;
                }
            };
            let signals = if parsed.build.is_some() || parsed.fresh || parsed.integrity_incident {
                Some(Signals {
                    build_sha: parsed.build.clone().unwrap_or_default(),
                    fresh: parsed.fresh,
                    within_limits: true,
                    unresolved_integrity_incident: parsed.integrity_incident,
                    ..Signals::default()
                })
            } else {
                None
            };
            let decision = feature_decision(&config, feature_name, signals.as_ref(), now);
            if parsed.json {
                let _ = writeln!(
                    out,
                    "{}",
                    serde_json::to_string(&obj(vec![
                        ("feature", Value::String(feature_name.to_string())),
                        ("allowed", Value::Bool(decision.allowed)),
                        ("reason", Value::String(decision.reason.clone())),
                    ]))
                    .unwrap_or_default()
                );
            }
            let verdict = if decision.allowed { "ALLOW" } else { "DENY" };
            let _ = writeln!(out, "{verdict} {}", decision.reason);
            return if decision.allowed { 0 } else { 1 };
        }
        if command == "rollback" {
            if parsed.apply || !parsed.dry_run {
                let _ = writeln!(
                    err,
                    "rollback is dry-run only; pass --dry-run (no production mutation)"
                );
                return 2;
            }
            let state = match load_state(parsed.state.as_deref()) {
                Ok(state) => state,
                Err(error) => {
                    for problem in error.problems {
                        let _ = writeln!(err, "{problem}");
                    }
                    return 2;
                }
            };
            let plan = match rollback_plan(&config, Some(&state), now) {
                Ok(plan) => plan,
                Err(error) => {
                    for problem in error.problems {
                        let _ = writeln!(err, "{problem}");
                    }
                    return 2;
                }
            };
            if parsed.json {
                let _ = writeln!(out, "{}", python_json_pretty(&plan));
            } else {
                render_plan(&plan, out);
            }
            return if plan.get("ready").and_then(Value::as_bool) == Some(true) {
                0
            } else {
                1
            };
        }
        let _ = writeln!(err, "unknown command: {command}");
        2
    }
}

// ---------------------------------------------------------------------------
// Pilot security sign-off compatibility entry point (#3773 -> #4170)
// ---------------------------------------------------------------------------

mod security_signoff {
    use super::*;

    #[derive(Default)]
    struct CompatArgs {
        record: Option<String>,
        today: Option<String>,
        json: bool,
        verbose: bool,
        public_out: Option<String>,
        migration_report: Option<String>,
    }

    fn parse_args(args: &[String]) -> Result<CompatArgs, String> {
        let mut parsed = CompatArgs::default();
        let mut index = 0usize;
        while index < args.len() {
            match args[index].as_str() {
                "--json" => parsed.json = true,
                "--verbose" => parsed.verbose = true,
                "--today" => {
                    index += 1;
                    parsed.today = Some(
                        args.get(index)
                            .cloned()
                            .ok_or_else(|| "argument --today: expected one argument".to_string())?,
                    );
                }
                "--public-out" => {
                    index += 1;
                    parsed.public_out = Some(
                        args.get(index)
                            .cloned()
                            .ok_or_else(|| {
                                "argument --public-out: expected one argument".to_string()
                            })?,
                    );
                }
                "--migration-report" => {
                    index += 1;
                    parsed.migration_report = Some(
                        args.get(index)
                            .cloned()
                            .ok_or_else(|| {
                                "argument --migration-report: expected one argument".to_string()
                            })?,
                    );
                }
                other if other.starts_with('-') => {
                    return Err(format!("unrecognized arguments: {other}"));
                }
                other => {
                    if parsed.record.is_none() {
                        parsed.record = Some(other.to_string());
                    } else {
                        return Err(format!("unrecognized arguments: {other}"));
                    }
                }
            }
            index += 1;
        }
        Ok(parsed)
    }

    /// Compatibility entry point for the earlier #3773 command.
    ///
    /// The record is read without modification, imported into the canonical
    /// `generalbots.pilot.signoff/1.0` shape when it is an unversioned legacy
    /// record, and then evaluated by the same evaluator, clock rules, decision
    /// vocabulary and public redaction as `pilot_signoff_evidence`.
    pub fn run(args: &[String], out: &mut dyn Write, err: &mut dyn Write) -> i32 {
        let parsed = match parse_args(args) {
            Ok(value) => value,
            Err(error) => {
                let _ = writeln!(err, "{error}");
                return 2;
            }
        };
        let Some(record_path) = parsed.record.as_deref() else {
            let _ = writeln!(
                err,
                "usage: pilot-tools pilot_security_signoff RECORD [--today YYYY-MM-DD] [--json] [--verbose] [--public-out PATH] [--migration-report PATH]"
            );
            let _ = writeln!(err, "error: record is required");
            return 2;
        };
        let today = match signoff::resolve_today(parsed.today.as_deref(), err) {
            Some(date) => date,
            None => return 2,
        };
        let record = match signoff::load_json(Path::new(record_path), "record") {
            Ok(value) => value,
            Err(error) => {
                let _ = writeln!(err, "sign-off: unusable record: {error}");
                return 2;
            }
        };
        let migration = signoff::migrate_record(&record);
        if let Some(report_path) = parsed.migration_report.as_deref() {
            if let Err(error) = write_json_file(Path::new(report_path), &migration.report) {
                let _ = writeln!(err, "error: {error}");
                return 2;
            }
            let _ = writeln!(out, "wrote migration report to {report_path}");
        }
        let evaluation = signoff::evaluate(&migration.record, Some(today));
        signoff::finish_run(
            &migration.record,
            &evaluation,
            today,
            parsed.json,
            parsed.verbose,
            parsed.public_out.as_deref(),
            out,
            err,
        )
    }
}

// ---------------------------------------------------------------------------
// Pilot sign-off evidence package (pilot_signoff / pilot_signoff_evidence.py)
// ---------------------------------------------------------------------------

mod signoff {
    use super::*;

    pub const SCHEMA: &str = "generalbots.pilot.signoff/1.0";
    pub const PUBLIC_SCHEMA: &str = "generalbots.pilot.signoff.public/1.0";
    pub const MIGRATION_SCHEMA: &str = "generalbots.pilot.signoff.migration/1.0";
    pub const LEGACY_TRANSITION_END: &str = "2027-06-30";
    pub const REQUIRED_LANES: [(&str, &str); 5] = [
        ("identity_boundaries", "Identity and organization boundaries"),
        ("durable_data", "Durable data and derived files"),
        ("collaboration_mobile", "Collaboration and mobile"),
        ("import_ai", "Import and AI integrations"),
        ("operations", "Operations"),
    ];
    pub const LANE_RESULTS: [&str; 3] = ["pass", "fail", "missing"];
    pub const PUBLIC_STATUSES: [&str; 4] = ["pass", "fail", "missing", "blocked"];
    pub const DECISION_STATES: [&str; 3] = ["go", "no_go", "expired"];
    pub const CANDIDATE_REQUIRED: [&str; 9] = [
        "build_id",
        "build_digest",
        "edition",
        "config_revision",
        "feature_inventory",
        "cohort",
        "review_owner",
        "reviewed_at",
        "expires",
    ];
    pub const LANE_REQUIRED: [&str; 8] = [
        "lane",
        "status",
        "build_digest",
        "config_revision",
        "private_evidence_ref",
        "approved_by",
        "reviewed_at",
        "expires",
    ];
    pub const RESIDUAL_SEVERITIES: [&str; 3] = ["high", "medium", "low"];
    const RISK_FIELDS: [&str; 5] = [
        "severity",
        "scope",
        "approved_by",
        "expires",
        "private_evidence_ref",
    ];
    const LEGACY_TOP_LEVEL_FIELDS: [&str; 3] =
        ["controls", "required_lanes", "private_evidence_root"];

    pub fn lane_ids() -> Vec<&'static str> {
        REQUIRED_LANES.iter().map(|(lane, _)| *lane).collect()
    }

    /// Normalize identifiers whose meaning is identical across record versions.
    /// Unknown identifiers are preserved verbatim so validation can reject them.
    pub fn normalize_lane_id(value: &str) -> String {
        match value.trim() {
            "identity_organization" => "identity_boundaries".to_string(),
            _ => value.to_string(),
        }
    }

    fn aliases(key: &str) -> &'static [&'static str] {
        match key {
            "build_id" => &["build_id", "buildId"],
            "build_digest" => &[
                "build_digest",
                "buildDigest",
                "artifact_digest",
                "artifactDigest",
                "digest",
            ],
            "edition" => &["edition"],
            "config_revision" => &["config_revision", "configRevision", "config"],
            "feature_inventory" => &["feature_inventory", "featureInventory"],
            "cohort" => &["cohort"],
            "review_owner" => &["review_owner", "reviewOwner", "owner"],
            "reviewed_at" => &["reviewed_at", "reviewedAt"],
            "expires" => &["expires", "expiresAt", "expiry", "expires_at"],
            "lane" => &["lane", "lane_id", "laneId"],
            "status" => &["status", "result"],
            "private_evidence_ref" => &[
                "private_evidence_ref",
                "privateEvidenceRef",
                "evidence_ref",
                "evidenceRef",
            ],
            "approved_by" => &["approved_by", "approvedBy", "reviewer"],
            "severity" => &["severity"],
            "scope" => &["scope"],
            "id" => &["id", "cohort_id", "cohortId"],
            "max_accounts" => &["max_accounts", "maxAccounts"],
            "external" => &["external", "is_external", "isExternal"],
            _ => &[],
        }
    }

    fn blank_alias_value(value: &Value) -> bool {
        match value {
            Value::Null => true,
            Value::String(text) => text.is_empty(),
            _ => false,
        }
    }

    fn alias_present_keys(record: &Map<String, Value>, key: &str) -> Vec<&'static str> {
        aliases(key)
            .iter()
            .copied()
            .filter(|alias| {
                record
                    .get(*alias)
                    .map(|value| !blank_alias_value(value))
                    .unwrap_or(false)
            })
            .collect()
    }

    fn alias_conflict_errors(
        record: &Map<String, Value>,
        keys: &[&str],
        where_: &str,
        errors: &mut Vec<String>,
    ) {
        for key in keys {
            let present = alias_present_keys(record, key);
            if present.len() > 1 {
                errors.push(format!(
                    "{where_}: mixed or conflicting aliases for {key}: {}",
                    present.join(", ")
                ));
            }
        }
    }

    fn value_for<'a>(record: &'a Map<String, Value>, keys: &[&str]) -> Option<&'a Value> {
        for key in keys {
            if let Some(value) = record.get(*key) {
                match value {
                    Value::Null => continue,
                    Value::String(s) if s.is_empty() => continue,
                    _ => return Some(value),
                }
            }
        }
        None
    }

    fn normalized_digest(value: Option<&Value>) -> Option<String> {
        let Some(Value::String(text)) = value else {
            return None;
        };
        let lower = text.trim().to_lowercase();
        let hex = lower.strip_prefix("sha256:").unwrap_or(&lower);
        if hex.len() != 64
            || !hex
                .chars()
                .all(|c| c.is_ascii_digit() || ('a'..='f').contains(&c))
        {
            return None;
        }
        Some(format!("sha256:{hex}"))
    }

    fn text_of(value: Option<&Value>) -> String {
        match value {
            Some(Value::String(text)) => text.trim().to_string(),
            _ => String::new(),
        }
    }

    fn text_value(value: Option<&Value>) -> bool {
        !text_of(value).is_empty()
    }

    fn opaque_private_ref(value: Option<&Value>) -> bool {
        match value {
            Some(Value::String(text)) => {
                let length = text.chars().count();
                (8..=240).contains(&length)
                    && !text.starts_with("http://")
                    && !text.starts_with("https://")
            }
            _ => false,
        }
    }

    fn lane_result(record: &Map<String, Value>) -> Option<String> {
        value_for(record, aliases("status")).and_then(|value| match value {
            Value::String(text) => Some(text.trim().to_lowercase()),
            _ => None,
        })
    }

    fn build_digest(record: &Map<String, Value>) -> Option<String> {
        normalized_digest(value_for(record, aliases("build_digest")))
    }

    fn config_revision(record: &Map<String, Value>) -> String {
        text_of(value_for(record, aliases("config_revision")))
    }

    fn raw_build_digest(record: &Value) -> Option<String> {
        let candidate = record
            .as_object()?
            .get("candidate")?
            .as_object()?;
        match value_for(candidate, aliases("build_digest")) {
            Some(Value::String(text)) => Some(text.clone()),
            _ => None,
        }
    }

    fn candidate_value<'a>(
        candidate: &'a Map<String, Value>,
        key: &str,
    ) -> Option<&'a Value> {
        value_for(candidate, aliases(key))
    }

    fn lane_value<'a>(record: &'a Map<String, Value>, key: &str) -> Option<&'a Value> {
        value_for(record, aliases(key))
    }

    fn risk_value<'a>(risk: &'a Map<String, Value>, key: &str) -> Option<&'a Value> {
        value_for(risk, aliases(key))
    }

    pub fn stable_ref(parts: &[String]) -> String {
        let material = parts.join("\x1f");
        format!("restricted://pilot/{}", sha256_hex_prefix16(material.as_bytes()))
    }

    pub fn artifact_digest(value: &Value) -> String {
        let encoded = python_json_compact(value);
        format!("sha256:{}", sha256_hex(encoded.as_bytes()))
    }

    fn regex_replace_all(pattern: &str, text: &str, replacement: &str) -> String {
        match Regex::new(pattern) {
            Ok(re) => re.replace_all(text, replacement).into_owned(),
            Err(_) => text.to_string(),
        }
    }

    fn regex_search(pattern: &str, text: &str) -> bool {
        match Regex::new(pattern) {
            Ok(re) => re.is_match(text),
            Err(_) => false,
        }
    }

    fn regex_fullmatch(pattern: &str, text: &str) -> bool {
        match Regex::new(pattern) {
            Ok(re) => re
                .find(text)
                .map(|m| m.start() == 0 && m.end() == text.len())
                .unwrap_or(false),
            Err(_) => false,
        }
    }

    pub fn safe_label(value: Option<&Value>) -> String {
        let mut text = match value {
            Some(Value::String(text)) => text.trim().to_string(),
            Some(Value::Null) | None => String::new(),
            Some(_) => "unknown".to_string(),
        };
        text = regex_replace_all(
            r"\b[A-Za-z0-9._%+-]+@[A-Za-z0-9.-]+\.[A-Za-z]{2,}\b",
            &text,
            "[redacted-email]",
        );
        text = regex_replace_all(
            r"\b(?:[0-9a-fA-F]{1,4}:){2,7}[0-9a-fA-F]{1,4}\b",
            &text,
            "[redacted-ip]",
        );
        text = regex_replace_all(r"\b(?:\d{1,3}\.){3}\d{1,3}\b", &text, "[redacted-ip]");
        text = regex_replace_all(
            r"\b[A-Za-z][A-Za-z0-9+.-]*://\S+",
            &text,
            "[redacted-url]",
        );
        text = regex_replace_all(
            r"(?i)\b(?:asset|tenant|doc|document|session|user)[-_]?id[:=]\S+",
            &text,
            "[redacted-id]",
        );
        text = regex_replace_all(
            r#"(^|[^A-Za-z0-9._/-])/(?:home|Users|tmp|var|etc|opt|srv)/[^\s"']*"#,
            &text,
            "$1[redacted-path]",
        );
        text = regex_replace_all(
            r#"(^|[^A-Za-z0-9._-])[A-Za-z]:\\[^\s"']*"#,
            &text,
            "$1[redacted-path]",
        );
        text = text
            .chars()
            .filter(|c| {
                let code = *c as u32;
                !(code <= 0x08
                    || code == 0x0b
                    || code == 0x0c
                    || (0x0e..=0x1f).contains(&code)
                    || code == 0x7f)
            })
            .collect();
        let collapsed = text.split_whitespace().collect::<Vec<_>>().join(" ");
        let bounded: String = collapsed.chars().take(120).collect();
        if bounded.is_empty() {
            "unknown".to_string()
        } else {
            bounded
        }
    }

    pub fn validate_candidate(candidate: &Value, where_: &str) -> Vec<String> {
        let map = match candidate.as_object() {
            Some(map) => map,
            None => return vec![format!("{where_}: must be an object")],
        };
        let mut errors: Vec<String> = Vec::new();
        alias_conflict_errors(map, &CANDIDATE_REQUIRED, where_, &mut errors);
        let missing: Vec<&str> = CANDIDATE_REQUIRED
            .iter()
            .filter(|key| candidate_value(map, key).is_none())
            .copied()
            .collect();
        if !missing.is_empty() {
            errors.push(format!("{where_}: missing {}", missing.join(", ")));
        }
        if text_of(candidate_value(map, "build_id")).is_empty() {
            errors.push(format!("{where_}: build_id must be a non-empty string"));
        }
        if build_digest(map).is_none() {
            errors.push(format!("{where_}: build_digest must be sha256:<64 hex>"));
        }
        for key in ["edition", "config_revision", "review_owner"] {
            if text_of(candidate_value(map, key)).is_empty() {
                errors.push(format!("{where_}: {key} must be a non-empty string"));
            }
        }
        match candidate_value(map, "feature_inventory") {
            Some(Value::Array(items)) if !items.is_empty() => {
                if items.iter().any(|item| match item {
                    Value::String(text) => text.trim().is_empty(),
                    _ => true,
                }) {
                    errors.push(format!(
                        "{where_}: feature_inventory entries must be non-empty strings"
                    ));
                } else {
                    let unique: HashSet<String> = items
                        .iter()
                        .filter_map(Value::as_str)
                        .map(str::to_string)
                        .collect();
                    if unique.len() != items.len() {
                        errors.push(format!(
                            "{where_}: feature_inventory contains duplicates"
                        ));
                    }
                }
            }
            _ => errors.push(format!("{where_}: feature_inventory must be a non-empty list")),
        }
        match candidate_value(map, "cohort") {
            Some(Value::String(_)) => {
                errors.push(format!(
                    "{where_}: cohort must be an object (migrate legacy cohort ids with --migrate-legacy)"
                ));
            }
            Some(Value::Object(cohort)) => {
                alias_conflict_errors(
                    cohort,
                    &["id", "max_accounts", "external"],
                    &format!("{where_}.cohort"),
                    &mut errors,
                );
                let allowed_cohort_fields: HashSet<&str> = aliases("id")
                    .iter()
                    .chain(aliases("max_accounts").iter())
                    .chain(aliases("external").iter())
                    .copied()
                    .collect();
                let mut extra_cohort_fields: Vec<&String> = cohort
                    .keys()
                    .filter(|key| !allowed_cohort_fields.contains(key.as_str()))
                    .collect();
                extra_cohort_fields.sort();
                if !extra_cohort_fields.is_empty() {
                    let names: Vec<&str> = extra_cohort_fields
                        .iter()
                        .map(|key| key.as_str())
                        .collect();
                    errors.push(format!(
                        "{where_}.cohort: unexpected fields {}",
                        names.join(", ")
                    ));
                }
                if text_of(value_for(cohort, aliases("id"))).is_empty() {
                    errors.push(format!("{where_}: cohort.id must be a non-empty string"));
                }
                let maximum = value_for(cohort, aliases("max_accounts"));
                let max_ok = match maximum {
                    Some(Value::Number(n)) => n.as_i64().map(|v| v > 0).unwrap_or(false),
                    _ => false,
                };
                if !max_ok {
                    errors.push(format!(
                        "{where_}: cohort.max_accounts must be a positive integer"
                    ));
                }
                if let Some(external) = value_for(cohort, aliases("external")) {
                    if !matches!(external, Value::Bool(_)) {
                        errors.push(format!("{where_}: cohort.external must be a boolean"));
                    }
                }
            }
            _ => errors.push(format!("{where_}: cohort must be an object")),
        }
        let reviewed = parse_date_value(candidate_value(map, "reviewed_at"));
        let expires = parse_date_value(candidate_value(map, "expires"));
        if reviewed.is_none() {
            errors.push(format!("{where_}: reviewed_at must be an ISO date"));
        }
        if expires.is_none() {
            errors.push(format!("{where_}: expires must be an ISO date"));
        }
        if let (Some(reviewed), Some(expires)) = (reviewed, expires) {
            if reviewed > expires {
                errors.push(format!(
                    "{where_}: reviewed_at must not be after expires"
                ));
            }
        }
        errors
    }

    pub fn validate_bundle(bundle: &Value) -> Vec<String> {
        let map = match bundle.as_object() {
            Some(map) => map,
            None => return vec!["bundle: must be an object".to_string()],
        };
        let mut errors: Vec<String> = Vec::new();
        let legacy_markers: Vec<&str> = LEGACY_TOP_LEVEL_FIELDS
            .iter()
            .copied()
            .filter(|key| map.contains_key(*key))
            .collect();
        for marker in &legacy_markers {
            errors.push(format!(
                "bundle: legacy field {marker:?} is not accepted in {SCHEMA}; migrate with pilot_signoff_evidence --migrate-legacy or use pilot_security_signoff"
            ));
        }
        match map.get("schema") {
            Some(Value::String(schema)) if schema.as_str() == SCHEMA => {}
            Some(Value::String(schema)) if schema.starts_with("generalbots.pilot.signoff/") => {
                errors.push(format!(
                    "bundle: stale or unsupported schema {schema:?}; only {SCHEMA} is supported (legacy unversioned #3773 records must be migrated)"
                ));
            }
            Some(Value::String(schema)) => {
                errors.push(format!(
                    "bundle: unknown schema {schema:?}; expected {SCHEMA}"
                ));
            }
            Some(_) => {
                errors.push(format!("bundle: schema must be {SCHEMA}"));
            }
            None => {
                if !legacy_markers.is_empty() {
                    errors.push(format!(
                        "bundle: missing schema; legacy #3773 records must be migrated to {SCHEMA} with pilot_signoff_evidence --migrate-legacy"
                    ));
                } else {
                    errors.push(format!("bundle: schema must be {SCHEMA}"));
                }
            }
        }
        if map.get("classification").and_then(Value::as_str) != Some("restricted") {
            errors.push("bundle: classification must be restricted".to_string());
        }
        let allowed_top_level = [
            "schema",
            "classification",
            "candidate",
            "lanes",
            "residual_risks",
            "migration_errors",
        ];
        for key in map.keys() {
            if allowed_top_level.contains(&key.as_str())
                || LEGACY_TOP_LEVEL_FIELDS.contains(&key.as_str())
            {
                continue;
            }
            if key == "decision" {
                match map.get("decision").and_then(Value::as_str) {
                    Some(legacy) if legacy == "eligible" || legacy == "blocked" => {
                        errors.push(format!(
                            "bundle: legacy decision vocabulary {legacy:?} is not accepted; computed decisions use go, no_go or expired"
                        ));
                    }
                    _ => errors.push(
                        "bundle: decision is computed and must not be supplied in the private record"
                            .to_string(),
                    ),
                }
            } else {
                errors.push(format!(
                    "bundle: unexpected top-level field {}",
                    py_repr_str(key)
                ));
            }
        }
        if let Some(migration_errors) = map.get("migration_errors") {
            match migration_errors {
                Value::Array(items) => {
                    for (index, item) in items.iter().enumerate() {
                        match item {
                            Value::String(text) if !text.trim().is_empty() => {
                                errors.push(format!("migration: {}", text.trim()));
                            }
                            _ => errors.push(format!(
                                "bundle: migration_errors[{index}] must be a non-empty string"
                            )),
                        }
                    }
                }
                _ => errors.push("bundle: migration_errors must be a list".to_string()),
            }
        }
        let null = Value::Null;
        errors.extend(validate_candidate(
            map.get("candidate").unwrap_or(&null),
            "candidate",
        ));
        let candidate_map = map.get("candidate").and_then(Value::as_object);
        let lanes = match map.get("lanes") {
            Some(Value::Array(items)) if !items.is_empty() => Some(items),
            _ => {
                errors.push("bundle: lanes must be a non-empty list".to_string());
                None
            }
        };
        let mut seen: HashSet<String> = HashSet::new();
        for (index, lane) in lanes.into_iter().flatten().enumerate() {
            let number = index + 1;
            let where_ = format!("lane {number}");
            let Some(lane_map) = lane.as_object() else {
                errors.push(format!("{where_}: must be an object"));
                continue;
            };
            alias_conflict_errors(lane_map, &LANE_REQUIRED, &where_, &mut errors);
            let raw_lane_id = text_of(lane_value(lane_map, "lane"));
            let lane_id = normalize_lane_id(&raw_lane_id);
            if !lane_ids().contains(&lane_id.as_str()) {
                errors.push(format!(
                    "{where_}: unknown lane {}",
                    py_repr_str(&raw_lane_id)
                ));
            } else if seen.contains(&lane_id) {
                errors.push(format!("{where_}: duplicate lane {lane_id}"));
            } else {
                seen.insert(lane_id.clone());
            }
            let result = lane_result(lane_map);
            let Some(result) = result.filter(|value| LANE_RESULTS.contains(&value.as_str()))
            else {
                errors.push(format!(
                    "{where_}: status must be pass, fail or missing (legacy eligible/blocked terms are not accepted)"
                ));
                continue;
            };
            if result == "missing" {
                continue;
            }
            if build_digest(lane_map).is_none() {
                errors.push(format!("{where_}: build_digest must be sha256:<64 hex>"));
            }
            if config_revision(lane_map).is_empty() {
                errors.push(format!(
                    "{where_}: config_revision must be a non-empty string"
                ));
            }
            if !text_of(lane_value(lane_map, "private_evidence_ref"))
                .starts_with("restricted://")
            {
                errors.push(format!(
                    "{where_}: private_evidence_ref must start restricted://"
                ));
            }
            if text_of(lane_value(lane_map, "approved_by")).is_empty() {
                errors.push(format!(
                    "{where_}: approved_by must be a non-empty string"
                ));
            }
            let reviewed = parse_date_value(lane_value(lane_map, "reviewed_at"));
            let expires = parse_date_value(lane_value(lane_map, "expires"));
            if reviewed.is_none() {
                errors.push(format!("{where_}: reviewed_at must be an ISO date"));
            }
            if expires.is_none() {
                errors.push(format!("{where_}: expires must be an ISO date"));
            }
            if let (Some(reviewed), Some(expires)) = (reviewed, expires) {
                if reviewed > expires {
                    errors.push(format!(
                        "{where_}: reviewed_at must not be after expires"
                    ));
                }
            }
            if let Some(candidate) = candidate_map {
                if let (Some(candidate_digest), Some(lane_digest)) =
                    (build_digest(candidate), build_digest(lane_map))
                {
                    if lane_digest != candidate_digest {
                        errors.push(format!(
                            "{where_}: build_digest does not match candidate build_digest"
                        ));
                    }
                }
                let candidate_config = config_revision(candidate);
                let lane_config = config_revision(lane_map);
                if !candidate_config.is_empty()
                    && !lane_config.is_empty()
                    && lane_config != candidate_config
                {
                    errors.push(format!(
                        "{where_}: config_revision does not match candidate config_revision"
                    ));
                }
            }
        }
        let risks_value = map.get("residual_risks");
        match risks_value {
            None => {}
            Some(Value::Array(risks)) => {
                for (index, risk) in risks.iter().enumerate() {
                    let number = index + 1;
                    let where_ = format!("residual risk {number}");
                    let Some(risk_map) = risk.as_object() else {
                        errors.push(format!("{where_}: must be an object"));
                        continue;
                    };
                    alias_conflict_errors(risk_map, &RISK_FIELDS, &where_, &mut errors);
                    let severity = risk_value(risk_map, "severity").and_then(Value::as_str);
                    if !severity
                        .map(|s| RESIDUAL_SEVERITIES.contains(&s))
                        .unwrap_or(false)
                    {
                        errors.push(format!(
                            "{where_}: severity must be high, medium or low"
                        ));
                    }
                    for key in ["scope", "approved_by", "expires", "private_evidence_ref"] {
                        if text_of(risk_value(risk_map, key)).is_empty() {
                            errors.push(format!(
                                "{where_}: {key} must be a non-empty string"
                            ));
                        }
                    }
                    let reference = text_of(risk_value(risk_map, "private_evidence_ref"));
                    if !reference.is_empty() && !reference.starts_with("restricted://") {
                        errors.push(format!(
                            "{where_}: private_evidence_ref must start restricted://"
                        ));
                    }
                    if parse_date_value(risk_value(risk_map, "expires")).is_none() {
                        errors.push(format!("{where_}: expires must be an ISO date"));
                    }
                }
            }
            Some(_) => {
                errors.push("bundle: residual_risks must be a list when present".to_string())
            }
        }
        errors
    }

    // --- Controlled migration / legacy import -----------------------------

    #[derive(Clone, Debug)]
    pub struct Migration {
        pub record: Value,
        pub report: Value,
        pub errors: Vec<String>,
    }

    fn canonicalize_field_aliases(
        map: &mut Map<String, Value>,
        keys: &[&str],
        where_: &str,
        errors: &mut Vec<String>,
        normalized: &mut Vec<Value>,
    ) {
        for key in keys {
            let present: Vec<(&'static str, Value)> = aliases(key)
                .iter()
                .copied()
                .filter_map(|alias| {
                    map.get(alias)
                        .map(|value| (alias, value.clone()))
                })
                .collect();
            if present.is_empty() {
                continue;
            }
            let non_blank: Vec<(&'static str, Value)> = present
                .iter()
                .filter(|(_, value)| !blank_alias_value(value))
                .cloned()
                .collect();
            if non_blank.len() > 1 {
                let names: Vec<&str> = non_blank.iter().map(|(name, _)| *name).collect();
                errors.push(format!(
                    "{where_}: mixed or conflicting aliases for {key}: {}",
                    names.join(", ")
                ));
                continue;
            }
            let chosen = non_blank
                .first()
                .cloned()
                .or_else(|| present.first().cloned());
            let Some((source_alias, value)) = chosen else {
                continue;
            };
            for (alias, _) in &present {
                if *alias != *key {
                    map.remove(*alias);
                }
            }
            if source_alias != *key {
                map.insert((*key).to_string(), value);
                normalized.push(obj(vec![
                    (
                        "from",
                        Value::String(format!("{where_}.{source_alias}")),
                    ),
                    ("to", Value::String(format!("{where_}.{key}"))),
                ]));
            }
        }
    }

    fn normalize_candidate_object(
        value: &Value,
        legacy: bool,
        errors: &mut Vec<String>,
        normalized: &mut Vec<Value>,
    ) -> Value {
        let Some(map) = value.as_object() else {
            return value.clone();
        };
        let mut map = map.clone();
        canonicalize_field_aliases(
            &mut map,
            &CANDIDATE_REQUIRED,
            "candidate",
            errors,
            normalized,
        );
        if legacy {
            if let Some(Value::String(cohort_id)) = map.get("cohort").cloned() {
                if !cohort_id.trim().is_empty() {
                    let mut cohort = object();
                    cohort.insert("id".to_string(), Value::String(cohort_id));
                    map.insert("cohort".to_string(), Value::Object(cohort));
                    normalized.push(obj(vec![
                        (
                            "from",
                            Value::String("candidate.cohort".to_string()),
                        ),
                        (
                            "to",
                            Value::String("candidate.cohort.id".to_string()),
                        ),
                    ]));
                }
            }
        }
        if let Some(Value::Object(cohort)) = map.get("cohort").cloned() {
            let mut cohort = cohort;
            canonicalize_field_aliases(
                &mut cohort,
                &["id", "max_accounts", "external"],
                "candidate.cohort",
                errors,
                normalized,
            );
            map.insert("cohort".to_string(), Value::Object(cohort));
        }
        Value::Object(map)
    }

    fn normalize_lane_object(
        value: &Value,
        where_: &str,
        errors: &mut Vec<String>,
        normalized: &mut Vec<Value>,
    ) -> Value {
        let Some(map) = value.as_object() else {
            return value.clone();
        };
        let mut map = map.clone();
        canonicalize_field_aliases(&mut map, &LANE_REQUIRED, where_, errors, normalized);
        if let Some(Value::String(raw)) = map.get("lane").cloned() {
            let lane_id = normalize_lane_id(&raw);
            if lane_id != raw {
                map.insert("lane".to_string(), Value::String(lane_id.clone()));
                normalized.push(obj(vec![
                    (
                        "from",
                        Value::String(format!("{where_}.lane={raw}")),
                    ),
                    (
                        "to",
                        Value::String(format!("{where_}.lane={lane_id}")),
                    ),
                ]));
            }
        }
        Value::Object(map)
    }

    fn normalize_risk_object(
        value: &Value,
        where_: &str,
        errors: &mut Vec<String>,
        normalized: &mut Vec<Value>,
    ) -> Value {
        let Some(map) = value.as_object() else {
            return value.clone();
        };
        let mut map = map.clone();
        canonicalize_field_aliases(&mut map, &RISK_FIELDS, where_, errors, normalized);
        Value::Object(map)
    }

    fn normalize_supported_record(
        record: &Value,
        errors: &mut Vec<String>,
        normalized: &mut Vec<Value>,
    ) -> Value {
        let Some(map) = record.as_object() else {
            return record.clone();
        };
        let mut target = map.clone();
        if let Some(candidate) = target.remove("candidate") {
            target.insert(
                "candidate".to_string(),
                normalize_candidate_object(&candidate, false, errors, normalized),
            );
        }
        if let Some(lanes_value) = target.remove("lanes") {
            let mapped = match lanes_value.as_array() {
                Some(items) => {
                    let mut out = Vec::with_capacity(items.len());
                    for (index, item) in items.iter().enumerate() {
                        let where_ = format!("lane {}", index + 1);
                        out.push(normalize_lane_object(
                            item,
                            &where_,
                            errors,
                            normalized,
                        ));
                    }
                    Value::Array(out)
                }
                None => lanes_value,
            };
            target.insert("lanes".to_string(), mapped);
        }
        if let Some(risks_value) = target.remove("residual_risks") {
            let mapped = match risks_value.as_array() {
                Some(risks) => {
                    let mut out = Vec::with_capacity(risks.len());
                    for (index, item) in risks.iter().enumerate() {
                        let where_ = format!("residual risk {}", index + 1);
                        out.push(normalize_risk_object(
                            item,
                            &where_,
                            errors,
                            normalized,
                        ));
                    }
                    Value::Array(out)
                }
                None => risks_value,
            };
            target.insert("residual_risks".to_string(), mapped);
        }
        Value::Object(target)
    }

    fn validate_legacy_required_lanes(value: &Value, errors: &mut Vec<String>) -> bool {
        let Some(items) = value.as_array() else {
            errors.push("required_lanes must be a list of exactly the five pilot lanes".to_string());
            return false;
        };
        if items.len() != REQUIRED_LANES.len() {
            errors.push(format!(
                "required_lanes must contain exactly the five pilot lanes; got {} entries",
                items.len()
            ));
            return false;
        }
        let mut seen: HashSet<String> = HashSet::new();
        for item in items {
            let Some(text) = item.as_str() else {
                errors.push("required_lanes entries must be strings".to_string());
                return false;
            };
            let lane_id = normalize_lane_id(text);
            if !lane_ids().contains(&lane_id.as_str()) {
                errors.push(format!(
                    "required_lanes contains unknown lane {}",
                    py_repr_str(text)
                ));
                return false;
            }
            if !seen.insert(lane_id.clone()) {
                errors.push(format!(
                    "required_lanes contains duplicate lane {}",
                    py_repr_str(text)
                ));
                return false;
            }
        }
        if seen.len() != REQUIRED_LANES.len() {
            errors.push("required_lanes must contain exactly the five pilot lanes".to_string());
            return false;
        }
        true
    }

    fn migration_report(
        source_format: &str,
        source_digest: &str,
        source_build_digest: Option<&str>,
        target_build_digest: Option<&str>,
        normalized: &[Value],
        dropped: &[Value],
        errors: &[String],
    ) -> Value {
        let same_candidate = match (source_build_digest, target_build_digest) {
            (Some(source), Some(target)) => source == target,
            _ => false,
        };
        obj(vec![
            ("schema", Value::String(MIGRATION_SCHEMA.to_string())),
            ("classification", Value::String("restricted".to_string())),
            ("source_format", Value::String(source_format.to_string())),
            ("target_schema", Value::String(SCHEMA.to_string())),
            ("source_record_sha256", Value::String(source_digest.to_string())),
            (
                "source_build_digest",
                source_build_digest
                    .map(|text| Value::String(text.to_string()))
                    .unwrap_or(Value::Null),
            ),
            (
                "target_build_digest",
                target_build_digest
                    .map(|text| Value::String(text.to_string()))
                    .unwrap_or(Value::Null),
            ),
            ("same_candidate", Value::Bool(same_candidate)),
            ("input_preserved", Value::Bool(true)),
            (
                "status",
                Value::String(if errors.is_empty() {
                    "complete".to_string()
                } else {
                    "incomplete".to_string()
                }),
            ),
            ("normalized_fields", Value::Array(normalized.to_vec())),
            ("dropped_fields", Value::Array(dropped.to_vec())),
            (
                "legacy_import_window_end",
                Value::String(LEGACY_TRANSITION_END.to_string()),
            ),
            (
                "errors",
                Value::Array(errors.iter().cloned().map(Value::String).collect()),
            ),
        ])
    }

    fn legacy_to_canonical(record: &Value) -> Migration {
        let source_digest = artifact_digest(record);
        let source_build = raw_build_digest(record);
        let Some(source_map) = record.as_object() else {
            let mut target = object();
            target.insert("schema".to_string(), Value::String(SCHEMA.to_string()));
            target.insert(
                "classification".to_string(),
                Value::String("restricted".to_string()),
            );
            let errors = vec!["record must be a JSON object".to_string()];
            target.insert(
                "migration_errors".to_string(),
                Value::Array(errors.iter().cloned().map(Value::String).collect()),
            );
            let report = migration_report(
                "not-an-object",
                &source_digest,
                source_build.as_deref(),
                None,
                &[],
                &[],
                &errors,
            );
            return Migration {
                record: Value::Object(target),
                report,
                errors,
            };
        };
        let mut errors: Vec<String> = Vec::new();
        let mut normalized: Vec<Value> = Vec::new();
        let mut dropped: Vec<Value> = Vec::new();
        let mut target = source_map.clone();
        target.insert("schema".to_string(), Value::String(SCHEMA.to_string()));
        if !target.contains_key("classification") {
            target.insert(
                "classification".to_string(),
                Value::String("restricted".to_string()),
            );
        } else if target.get("classification").and_then(Value::as_str) != Some("restricted") {
            errors.push(format!(
                "legacy classification must be restricted; got {}",
                target
                    .get("classification")
                    .map(py_repr_value)
                    .unwrap_or_else(|| "None".to_string())
            ));
        }
        if let Some(root) = target.remove("private_evidence_root") {
            if opaque_private_ref(Some(&root)) {
                dropped.push(obj(vec![
                    ("field", Value::String("private_evidence_root".to_string())),
                    (
                        "reason",
                        Value::String(
                            "versioned schema records evidence references per lane".to_string(),
                        ),
                    ),
                ]));
            } else {
                errors.push(
                    "private_evidence_root must be an opaque private reference".to_string(),
                );
            }
        } else {
            errors.push("private_evidence_root is missing in legacy record".to_string());
        }
        if let Some(required) = target.remove("required_lanes") {
            if validate_legacy_required_lanes(&required, &mut errors) {
                dropped.push(obj(vec![
                    ("field", Value::String("required_lanes".to_string())),
                    (
                        "reason",
                        Value::String(
                            "versioned schema always evaluates the five required lanes in order"
                                .to_string(),
                        ),
                    ),
                ]));
            }
        } else {
            errors.push("required_lanes is missing in legacy record".to_string());
        }
        let controls = target.remove("controls");
        let existing_lanes = target.remove("lanes");
        match (controls, existing_lanes) {
            (Some(control_value), None) => {
                let mapped = match control_value {
                    Value::Array(items) => {
                        let mut out = Vec::with_capacity(items.len());
                        for (index, item) in items.iter().enumerate() {
                            let where_ = format!("lane {}", index + 1);
                            out.push(normalize_lane_object(
                                item,
                                &where_,
                                &mut errors,
                                &mut normalized,
                            ));
                        }
                        Value::Array(out)
                    }
                    other => {
                        errors.push("legacy controls must be a list".to_string());
                        other
                    }
                };
                target.insert("lanes".to_string(), mapped);
                normalized.push(obj(vec![
                    ("from", Value::String("controls".to_string())),
                    ("to", Value::String("lanes".to_string())),
                ]));
            }
            (Some(control_value), Some(lanes)) => {
                errors.push("record mixes legacy 'controls' with versioned 'lanes'".to_string());
                target.insert("controls".to_string(), control_value);
                target.insert("lanes".to_string(), lanes);
            }
            (None, Some(lanes)) => {
                let mapped = match lanes {
                    Value::Array(items) => {
                        let mut out = Vec::with_capacity(items.len());
                        for (index, item) in items.iter().enumerate() {
                            let where_ = format!("lane {}", index + 1);
                            out.push(normalize_lane_object(
                                item,
                                &where_,
                                &mut errors,
                                &mut normalized,
                            ));
                        }
                        Value::Array(out)
                    }
                    other => other,
                };
                target.insert("lanes".to_string(), mapped);
            }
            (None, None) => {
                errors.push("legacy record has no controls list".to_string());
                target.insert("lanes".to_string(), Value::Array(Vec::new()));
            }
        }
        match target.remove("candidate") {
            Some(candidate) => {
                target.insert(
                    "candidate".to_string(),
                    normalize_candidate_object(&candidate, true, &mut errors, &mut normalized),
                );
            }
            None => errors.push("legacy record is missing candidate".to_string()),
        }
        if let Some(risks_value) = target.remove("residual_risks") {
            match risks_value {
                Value::Array(risks) => {
                    let mut out = Vec::with_capacity(risks.len());
                    for (index, risk) in risks.iter().enumerate() {
                        let where_ = format!("residual risk {}", index + 1);
                        out.push(normalize_risk_object(
                            risk,
                            &where_,
                            &mut errors,
                            &mut normalized,
                        ));
                    }
                    target.insert("residual_risks".to_string(), Value::Array(out));
                }
                other => {
                    target.insert("residual_risks".to_string(), other);
                }
            }
        }
        if !errors.is_empty() {
            target.insert(
                "migration_errors".to_string(),
                Value::Array(errors.iter().cloned().map(Value::String).collect()),
            );
        }
        let record_value = Value::Object(target);
        let mut report_errors = errors.clone();
        for error in validate_bundle(&record_value) {
            if error.starts_with("migration: ") {
                continue;
            }
            if !report_errors.contains(&error) {
                report_errors.push(error);
            }
        }
        let target_build = raw_build_digest(&record_value);
        let report = migration_report(
            "legacy-unversioned",
            &source_digest,
            source_build.as_deref(),
            target_build.as_deref(),
            &normalized,
            &dropped,
            &report_errors,
        );
        Migration {
            record: record_value,
            report,
            errors: report_errors,
        }
    }

    /// Import either a canonical versioned record or an unversioned legacy #3773
    /// record. The input value is never mutated.
    pub fn migrate_record(record: &Value) -> Migration {
        let source_digest = artifact_digest(record);
        let source_build = raw_build_digest(record);
        let Some(map) = record.as_object() else {
            return legacy_to_canonical(record);
        };
        match map.get("schema") {
            Some(Value::String(schema)) if schema.as_str() == SCHEMA => {
                let mut errors: Vec<String> = Vec::new();
                let mut normalized: Vec<Value> = Vec::new();
                let normalized_record =
                    normalize_supported_record(record, &mut errors, &mut normalized);
                for error in validate_bundle(&normalized_record) {
                    if !errors.contains(&error) {
                        errors.push(error);
                    }
                }
                let target_build = raw_build_digest(&normalized_record);
                let report = migration_report(
                    "versioned-1.0",
                    &source_digest,
                    source_build.as_deref(),
                    target_build.as_deref(),
                    &normalized,
                    &[],
                    &errors,
                );
                Migration {
                    record: normalized_record,
                    report,
                    errors,
                }
            }
            Some(Value::String(schema)) => {
                let mut errors = vec![format!(
                    "bundle: stale or unsupported schema {schema:?}; only {SCHEMA} is supported"
                )];
                for error in validate_bundle(record) {
                    if !errors.contains(&error) {
                        errors.push(error);
                    }
                }
                let report = migration_report(
                    if schema.starts_with("generalbots.pilot.signoff/") {
                        "stale-or-unsupported-schema"
                    } else {
                        "unknown-schema"
                    },
                    &source_digest,
                    source_build.as_deref(),
                    source_build.as_deref(),
                    &[],
                    &[],
                    &errors,
                );
                Migration {
                    record: record.clone(),
                    report,
                    errors,
                }
            }
            Some(_) => {
                let errors = validate_bundle(record);
                let report = migration_report(
                    "invalid-schema-field",
                    &source_digest,
                    source_build.as_deref(),
                    source_build.as_deref(),
                    &[],
                    &[],
                    &errors,
                );
                Migration {
                    record: record.clone(),
                    report,
                    errors,
                }
            }
            None => {
                if LEGACY_TOP_LEVEL_FIELDS
                    .iter()
                    .any(|key| map.contains_key(*key))
                {
                    legacy_to_canonical(record)
                } else {
                    let errors = validate_bundle(record);
                    let report = migration_report(
                        "unversioned-unknown",
                        &source_digest,
                        source_build.as_deref(),
                        source_build.as_deref(),
                        &[],
                        &[],
                        &errors,
                    );
                    Migration {
                        record: record.clone(),
                        report,
                        errors,
                    }
                }
            }
        }
    }

    #[derive(Clone, Debug, PartialEq)]
    pub struct LaneVerdict {
        pub lane: String,
        pub title: String,
        pub measured: String,
        pub status: String,
        pub eligible: bool,
        pub reasons: Vec<String>,
        pub evidence_ref: String,
    }

    impl LaneVerdict {
        pub fn as_public(&self) -> Value {
            obj(vec![
                ("lane", Value::String(self.lane.clone())),
                ("status", Value::String(self.status.clone())),
                ("evidence_ref", Value::String(self.evidence_ref.clone())),
            ])
        }
    }

    #[derive(Clone, Debug, PartialEq)]
    pub struct Evaluation {
        pub decision: String,
        pub owner: String,
        pub expires: Option<Date>,
        pub build_id: String,
        pub build_digest: Option<String>,
        pub lanes: Vec<LaneVerdict>,
        pub errors: Vec<String>,
        pub warnings: Vec<String>,
    }

    impl Evaluation {
        pub fn untested(&self) -> Vec<String> {
            self.lanes
                .iter()
                .filter(|lane| lane.measured == "missing")
                .map(|lane| lane.lane.clone())
                .collect()
        }

        pub fn blocked_lanes(&self) -> Vec<String> {
            self.lanes
                .iter()
                .filter(|lane| lane.status != "pass")
                .map(|lane| lane.lane.clone())
                .collect()
        }

        pub fn as_dict(&self) -> Value {
            obj(vec![
                ("decision", Value::String(self.decision.clone())),
                ("owner", Value::String(self.owner.clone())),
                (
                    "expires",
                    match self.expires {
                        Some(date) => Value::String(date.iso()),
                        None => Value::Null,
                    },
                ),
                ("build_id", Value::String(self.build_id.clone())),
                (
                    "build_digest",
                    match &self.build_digest {
                        Some(digest) => Value::String(digest.clone()),
                        None => Value::Null,
                    },
                ),
                (
                    "errors",
                    Value::Array(
                        self.errors
                            .iter()
                            .map(|e| Value::String(e.clone()))
                            .collect(),
                    ),
                ),
                (
                    "warnings",
                    Value::Array(
                        self.warnings
                            .iter()
                            .map(|w| Value::String(w.clone()))
                            .collect(),
                    ),
                ),
                (
                    "untested",
                    Value::Array(
                        self.untested()
                            .into_iter()
                            .map(Value::String)
                            .collect(),
                    ),
                ),
                (
                    "lanes",
                    Value::Array(
                        self.lanes
                            .iter()
                            .map(|lane| {
                                obj(vec![
                                    ("lane", Value::String(lane.lane.clone())),
                                    ("title", Value::String(lane.title.clone())),
                                    ("measured", Value::String(lane.measured.clone())),
                                    ("status", Value::String(lane.status.clone())),
                                    ("eligible", Value::Bool(lane.eligible)),
                                    (
                                        "reasons",
                                        Value::Array(
                                            lane.reasons
                                                .iter()
                                                .map(|r| Value::String(r.clone()))
                                                .collect(),
                                        ),
                                    ),
                                    (
                                        "evidence_ref",
                                        Value::String(lane.evidence_ref.clone()),
                                    ),
                                ])
                            })
                            .collect(),
                    ),
                ),
            ])
        }
    }

    fn lanes_by_id(bundle: &Value) -> HashMap<String, Map<String, Value>> {
        let mut lanes = HashMap::new();
        if let Some(items) = bundle.get("lanes").and_then(Value::as_array) {
            for lane in items {
                let Some(lane_map) = lane.as_object() else {
                    continue;
                };
                let lane_id = normalize_lane_id(&text_of(lane_value(lane_map, "lane")));
                if lane_ids().contains(&lane_id.as_str()) && !lanes.contains_key(&lane_id) {
                    lanes.insert(lane_id, lane_map.clone());
                }
            }
        }
        lanes
    }

    fn risk_blocks(risk: &Map<String, Value>, today: Date) -> Option<String> {
        if risk_value(risk, "severity").and_then(Value::as_str) != Some("high") {
            return None;
        }
        let approved = !text_of(risk_value(risk, "approved_by")).is_empty();
        let scope = !text_of(risk_value(risk, "scope")).is_empty();
        let reference = text_of(risk_value(risk, "private_evidence_ref")).starts_with("restricted://");
        let expires = parse_date_value(risk_value(risk, "expires"));
        if !(approved && scope && reference && expires.is_some()) {
            return Some(
                "high-impact residual risk lacks approval, scope, expiry or private evidence"
                    .to_string(),
            );
        }
        if let Some(date) = expires {
            if date <= today {
                return Some(format!(
                    "high-impact residual-risk approval expired on {}",
                    date.iso()
                ));
            }
        }
        None
    }

    pub fn evaluate(bundle: &Value, today: Option<Date>) -> Evaluation {
        let today = today.unwrap_or_else(current_date);
        let errors = validate_bundle(bundle);
        let Some(bundle_map) = bundle.as_object() else {
            return Evaluation {
                decision: "no_go".to_string(),
                owner: "unknown".to_string(),
                expires: None,
                build_id: "unknown".to_string(),
                build_digest: None,
                lanes: Vec::new(),
                errors,
                warnings: Vec::new(),
            };
        };
        let empty = Map::new();
        let candidate = bundle_map
            .get("candidate")
            .and_then(Value::as_object)
            .unwrap_or(&empty);
        let build_id = safe_label(candidate_value(candidate, "build_id"));
        let digest = build_digest(candidate);
        let config = config_revision(candidate);
        let owner_raw = text_of(candidate_value(candidate, "review_owner"));
        let owner = if owner_raw.is_empty() {
            "unknown".to_string()
        } else {
            owner_raw
        };
        let expires = parse_date_value(candidate_value(candidate, "expires"));
        let reviewed = parse_date_value(candidate_value(candidate, "reviewed_at"));

        let mut candidate_blocks: Vec<String> = Vec::new();
        if !errors.is_empty() {
            candidate_blocks.push("private bundle is structurally invalid".to_string());
        }
        if digest.is_none() {
            candidate_blocks.push("candidate build digest is missing or malformed".to_string());
        }
        if config.is_empty() {
            candidate_blocks.push("candidate config revision is missing".to_string());
        }
        if text_of(candidate_value(candidate, "review_owner")).is_empty() {
            candidate_blocks.push("review owner is missing".to_string());
        }
        match reviewed {
            None => candidate_blocks
                .push("candidate review date is missing or invalid".to_string()),
            Some(date) if date > today => candidate_blocks
                .push("candidate review date is in the future".to_string()),
            _ => {}
        }
        match expires {
            None => candidate_blocks
                .push("decision expiry is missing or invalid".to_string()),
            Some(date) if date <= today => {
                candidate_blocks.push(format!("decision expired on {}", date.iso()))
            }
            _ => {}
        }

        let records = lanes_by_id(bundle);
        let mut verdicts: Vec<LaneVerdict> = Vec::new();
        for (lane_id, title) in REQUIRED_LANES {
            let record = records.get(lane_id);
            let mut reasons: Vec<String> = Vec::new();
            let measured: String;
            let status: String;
            let reference: String;
            match record {
                None => {
                    measured = "missing".to_string();
                    status = "missing".to_string();
                    reasons.push("no private evidence recorded for this lane".to_string());
                    reference = stable_ref(&[
                        digest.clone().unwrap_or_else(|| "None".to_string()),
                        lane_id.to_string(),
                        "missing".to_string(),
                    ]);
                }
                Some(record_map) if lane_result(record_map).as_deref() == Some("missing") => {
                    measured = "missing".to_string();
                    status = "missing".to_string();
                    reasons.push("no private evidence recorded for this lane".to_string());
                    reference = stable_ref(&[
                        digest.clone().unwrap_or_else(|| "None".to_string()),
                        lane_id.to_string(),
                        "missing".to_string(),
                    ]);
                }
                Some(record_map) => {
                    let measured_raw = lane_result(record_map).unwrap_or_else(|| "missing".to_string());
                    let reference_text = text_of(lane_value(record_map, "private_evidence_ref"));
                    reference = stable_ref(&[
                        digest.clone().unwrap_or_else(|| "None".to_string()),
                        lane_id.to_string(),
                        reference_text,
                    ]);
                    if !LANE_RESULTS.contains(&measured_raw.as_str()) || measured_raw == "missing" {
                        measured = "missing".to_string();
                        status = "missing".to_string();
                        reasons.push("lane result is missing or invalid".to_string());
                    } else if measured_raw == "fail" {
                        measured = "fail".to_string();
                        status = "fail".to_string();
                        reasons.push("lane measured FAIL".to_string());
                    } else {
                        measured = measured_raw;
                        let mut current_status = "pass".to_string();
                        if build_digest(record_map) != digest {
                            current_status = "blocked".to_string();
                            reasons.push(
                                "evidence was collected for a different build digest".to_string(),
                            );
                        }
                        if config_revision(record_map) != config {
                            current_status = "blocked".to_string();
                            reasons.push(
                                "evidence was collected for a different config revision"
                                    .to_string(),
                            );
                        }
                        if !text_of(lane_value(record_map, "private_evidence_ref"))
                            .starts_with("restricted://")
                        {
                            current_status = "blocked".to_string();
                            reasons.push("private evidence reference is missing".to_string());
                        }
                        if text_of(lane_value(record_map, "approved_by")).is_empty() {
                            current_status = "blocked".to_string();
                            reasons.push("lane approver is missing".to_string());
                        }
                        let lane_reviewed = parse_date_value(lane_value(record_map, "reviewed_at"));
                        let lane_expires = parse_date_value(lane_value(record_map, "expires"));
                        match lane_reviewed {
                            None => {
                                current_status = "blocked".to_string();
                                reasons.push(
                                    "lane review date is missing or invalid".to_string(),
                                );
                            }
                            Some(date) if date > today => {
                                current_status = "blocked".to_string();
                                reasons.push("lane review date is in the future".to_string());
                            }
                            _ => {}
                        }
                        match lane_expires {
                            None => {
                                current_status = "blocked".to_string();
                                reasons.push(
                                    "lane evidence expiry is missing or invalid".to_string(),
                                );
                            }
                            Some(date) if date <= today => {
                                current_status = "blocked".to_string();
                                reasons.push(format!("lane evidence expired on {}", date.iso()));
                            }
                            _ => {}
                        }
                        if current_status == "pass" {
                            reasons.push(
                                "candidate build, config, approval and expiry all match"
                                    .to_string(),
                            );
                        }
                        status = current_status;
                    }
                }
            }
            verdicts.push(LaneVerdict {
                lane: lane_id.to_string(),
                title: title.to_string(),
                measured,
                eligible: status == "pass",
                status,
                reasons,
                evidence_ref: reference,
            });
        }

        let warnings: Vec<String> = Vec::new();
        if let Some(risks) = bundle_map.get("residual_risks").and_then(Value::as_array) {
            for risk in risks {
                if let Some(risk_map) = risk.as_object() {
                    if let Some(block) = risk_blocks(risk_map, today) {
                        candidate_blocks.push(block);
                    }
                }
            }
        }

        if !candidate_blocks.is_empty() {
            let mut adjusted: Vec<LaneVerdict> = Vec::new();
            for lane in verdicts {
                if lane.status == "pass" {
                    let mut reasons = lane.reasons.clone();
                    reasons.extend(candidate_blocks.iter().cloned());
                    adjusted.push(LaneVerdict {
                        lane: lane.lane,
                        title: lane.title,
                        measured: lane.measured,
                        status: "blocked".to_string(),
                        eligible: false,
                        reasons,
                        evidence_ref: lane.evidence_ref,
                    });
                } else {
                    adjusted.push(lane);
                }
            }
            verdicts = adjusted;
        }

        let decision = if expires.map(|date| date <= today).unwrap_or(false) {
            "expired".to_string()
        } else if !candidate_blocks.is_empty()
            || verdicts.iter().any(|lane| lane.status != "pass")
        {
            "no_go".to_string()
        } else {
            "go".to_string()
        };

        Evaluation {
            decision,
            owner,
            expires,
            build_id,
            build_digest: digest,
            lanes: verdicts,
            errors,
            warnings,
        }
    }

    pub fn public_report(
        bundle: &Value,
        evaluation: Option<&Evaluation>,
        today: Option<Date>,
    ) -> Result<Value, String> {
        let today = today.unwrap_or_else(current_date);
        let computed;
        let result = match evaluation {
            Some(result) => result,
            None => {
                computed = evaluate(bundle, Some(today));
                &computed
            }
        };
        let empty = Map::new();
        let candidate = bundle
            .as_object()
            .and_then(|map| map.get("candidate"))
            .and_then(Value::as_object)
            .unwrap_or(&empty);
        let report = obj(vec![
            ("schema", Value::String(PUBLIC_SCHEMA.to_string())),
            ("classification", Value::String("public".to_string())),
            ("as_of", Value::String(today.iso())),
            (
                "build_id",
                Value::String(safe_label(candidate_value(candidate, "build_id"))),
            ),
            (
                "decision",
                obj(vec![
                    ("state", Value::String(result.decision.clone())),
                    (
                        "owner",
                        Value::String(safe_label(candidate_value(candidate, "review_owner"))),
                    ),
                    (
                        "expires",
                        match result.expires {
                            Some(date) => Value::String(date.iso()),
                            None => Value::Null,
                        },
                    ),
                ]),
            ),
            (
                "lanes",
                Value::Array(result.lanes.iter().map(LaneVerdict::as_public).collect()),
            ),
            (
                "untested",
                Value::Array(result.untested().into_iter().map(Value::String).collect()),
            ),
        ]);
        let problems = public_safety_problems(&report);
        if !problems.is_empty() {
            return Err(format!(
                "refusing to emit an unsafe public record: {}",
                problems.join("; ")
            ));
        }
        Ok(report)
    }

    pub fn redact(bundle: &Value, today: Option<Date>) -> Result<Value, String> {
        public_report(bundle, None, today)
    }

    fn collect_strings(value: &Value, path: &str, found: &mut Vec<(String, String)>) {
        match value {
            Value::Object(map) => {
                for (key, item) in map {
                    let next = if path.is_empty() {
                        key.clone()
                    } else {
                        format!("{path}.{key}")
                    };
                    collect_strings(item, &next, found);
                }
            }
            Value::Array(items) => {
                for (index, item) in items.iter().enumerate() {
                    collect_strings(item, &format!("{path}[{index}]"), found);
                }
            }
            Value::String(text) => found.push((path.to_string(), text.clone())),
            _ => {}
        }
    }

    pub fn public_safety_problems(report: &Value) -> Vec<String> {
        let Some(map) = report.as_object() else {
            return vec!["public record must be an object".to_string()];
        };
        let mut problems: Vec<String> = Vec::new();
        let allowed: HashSet<&str> = [
            "schema",
            "classification",
            "as_of",
            "build_id",
            "decision",
            "lanes",
            "untested",
        ]
        .into_iter()
        .collect();
        let mut extra: Vec<&String> = map
            .keys()
            .filter(|key| !allowed.contains(key.as_str()))
            .collect();
        extra.sort();
        let mut missing: Vec<&str> = allowed
            .iter()
            .filter(|key| !map.contains_key(**key))
            .copied()
            .collect();
        missing.sort();
        if !extra.is_empty() {
            let names: Vec<&str> = extra.iter().map(|s| s.as_str()).collect();
            problems.push(format!("unexpected public keys: {}", names.join(", ")));
        }
        if !missing.is_empty() {
            problems.push(format!("missing public keys: {}", missing.join(", ")));
        }
        if map.get("schema").and_then(Value::as_str) != Some(PUBLIC_SCHEMA) {
            problems.push("public schema is wrong".to_string());
        }
        if map.get("classification").and_then(Value::as_str) != Some("public") {
            problems.push("public classification must be public".to_string());
        }
        if parse_date_value(map.get("as_of")).is_none() {
            problems.push("as_of must be an ISO date".to_string());
        }
        if !text_value(map.get("build_id")) {
            problems.push("build_id must be a non-empty identifier".to_string());
        }
        let state = map
            .get("decision")
            .and_then(Value::as_object)
            .and_then(|decision| decision.get("state"))
            .and_then(Value::as_str);
        if state == Some("go") && map.get("build_id").and_then(Value::as_str) == Some("unknown") {
            problems.push("build_id must identify the candidate for a go decision".to_string());
        }
        match map.get("decision") {
            Some(Value::Object(decision)) => {
                let keys: HashSet<&str> = decision.keys().map(String::as_str).collect();
                let expected: HashSet<&str> = ["state", "owner", "expires"].into_iter().collect();
                if keys != expected {
                    problems.push(
                        "decision must contain only state, owner and expires".to_string(),
                    );
                }
                let state = decision.get("state").and_then(Value::as_str);
                if !state.map(|s| DECISION_STATES.contains(&s)).unwrap_or(false) {
                    problems.push("decision state is invalid".to_string());
                }
                if !text_value(decision.get("owner")) {
                    problems.push("decision owner is missing".to_string());
                }
                let expires_valid = parse_date_value(decision.get("expires")).is_some();
                let expires_null_for_incomplete = state != Some("go")
                    && decision.get("expires").map(Value::is_null).unwrap_or(false);
                if !expires_valid && !expires_null_for_incomplete {
                    problems.push("decision expires must be an ISO date".to_string());
                }
            }
            _ => problems.push("decision must be an object".to_string()),
        }
        match map.get("lanes") {
            Some(Value::Array(lanes)) if lanes.len() == REQUIRED_LANES.len() => {
                let mut seen: Vec<String> = Vec::new();
                for lane in lanes {
                    let Some(lane_map) = lane.as_object() else {
                        problems.push("lane entry must be an object".to_string());
                        continue;
                    };
                    let keys: HashSet<&str> = lane_map.keys().map(String::as_str).collect();
                    let expected: HashSet<&str> =
                        ["lane", "status", "evidence_ref"].into_iter().collect();
                    if keys != expected {
                        problems.push(
                            "lane entry must contain only lane, status and evidence_ref".to_string(),
                        );
                    }
                    let lane_id = lane_map.get("lane");
                    match lane_id.and_then(Value::as_str) {
                        Some(id) if lane_ids().contains(&id) => {
                            if seen.iter().any(|seen_id| seen_id == id) {
                                problems.push(format!(
                                    "duplicate lane in public record: {id}"
                                ));
                            } else {
                                seen.push(id.to_string());
                            }
                        }
                        _ => problems.push(format!(
                            "unknown lane in public record: {}",
                            lane_id
                                .map(py_repr_value)
                                .unwrap_or_else(|| "None".to_string())
                        )),
                    }
                    let status = lane_map.get("status");
                    let status_ok = status
                        .and_then(Value::as_str)
                        .map(|s| PUBLIC_STATUSES.contains(&s))
                        .unwrap_or(false);
                    if !status_ok {
                        problems.push(format!(
                            "invalid public lane status: {}",
                            status
                                .map(py_repr_value)
                                .unwrap_or_else(|| "None".to_string())
                        ));
                    }
                    let ref_ok = match lane_map.get("evidence_ref") {
                        Some(Value::String(text)) => regex_fullmatch(
                            r"^restricted://pilot/[0-9a-f]{16}$",
                            text,
                        ),
                        _ => false,
                    };
                    if !ref_ok {
                        problems.push(
                            "evidence_ref must be an opaque restricted://pilot/<hash>".to_string(),
                        );
                    }
                }
            }
            _ => problems.push(
                "public record must list every required lane exactly once".to_string(),
            ),
        }
        match map.get("untested") {
            Some(Value::Array(items))
                if items.iter().all(|item| {
                    item.as_str()
                        .map(|s| lane_ids().contains(&s))
                        .unwrap_or(false)
                }) =>
            {
                let mut seen_untested: HashSet<&str> = HashSet::new();
                for item in items {
                    if let Some(id) = item.as_str() {
                        if !seen_untested.insert(id) {
                            problems.push(format!(
                                "untested contains duplicate lane id: {id}"
                            ));
                        }
                    }
                }
            }
            _ => problems.push("untested must be a list of required lane ids".to_string()),
        }
        let mut strings: Vec<(String, String)> = Vec::new();
        collect_strings(report, "", &mut strings);
        for (path, text) in strings {
            if regex_search(r"\b[A-Za-z0-9._%+-]+@[A-Za-z0-9.-]+\.[A-Za-z]{2,}\b", &text) {
                problems.push(format!("{path}: email address in public record"));
            }
            if regex_search(r"\b(?:\d{1,3}\.){3}\d{1,3}\b", &text)
                || regex_search(r"\b(?:[0-9a-fA-F]{1,4}:){2,7}[0-9a-fA-F]{1,4}\b", &text)
            {
                problems.push(format!("{path}: IP address in public record"));
            }
            if !regex_fullmatch(r"^restricted://pilot/[0-9a-f]{16}$", &text)
                && regex_search(r"\b[A-Za-z][A-Za-z0-9+.-]*://", &text)
            {
                problems.push(format!("{path}: URL in public record"));
            }
            if text.contains("restricted://")
                && !regex_fullmatch(r"^restricted://pilot/[0-9a-f]{16}$", &text)
            {
                problems.push(format!("{path}: non-opaque restricted reference"));
            }
            if regex_search(
                r#"(^|[^A-Za-z0-9._/-])/(?:home|Users|tmp|var|etc|opt|srv)/[^\s"']*"#,
                &text,
            ) || regex_search(
                r#"(^|[^A-Za-z0-9._-])[A-Za-z]:\\[^\s"']*"#,
                &text,
            ) {
                problems.push(format!("{path}: filesystem path in public record"));
            }
            if regex_search(
                r"(?i)\b(?:asset|tenant|doc|document|session|user)[-_]?id[:=]\S+",
                &text,
            ) {
                problems.push(format!("{path}: identifier assignment in public record"));
            }
        }
        problems
    }

    pub fn collect_evidence(
        candidate: &Value,
        records: &[Value],
        source_names: Option<&[Option<String>]>,
        strict: bool,
    ) -> Result<Value, String> {
        let candidate_errors = validate_candidate(candidate, "candidate");
        if !candidate_errors.is_empty() {
            return Err(format!(
                "invalid candidate: {}",
                candidate_errors.join("; ")
            ));
        }
        let candidate_map = candidate.as_object().ok_or_else(|| {
            "invalid candidate: candidate: must be an object".to_string()
        })?;
        let names: Vec<Option<String>> = match source_names {
            Some(names) => {
                if names.len() != records.len() {
                    return Err("source_names must match the evidence record count".to_string());
                }
                names.to_vec()
            }
            None => vec![None; records.len()],
        };
        let digest = build_digest(candidate_map)
            .ok_or_else(|| "invalid candidate: candidate: build_digest must be sha256:<64 hex>".to_string())?;
        let config = config_revision(candidate_map);
        let mut pinned: Vec<Value> = Vec::new();
        let mut seen: HashSet<String> = HashSet::new();
        for (index, record) in records.iter().enumerate() {
            let number = index + 1;
            let record_map = match record.as_object() {
                Some(map) => map,
                None => return Err(format!("evidence {number} must be an object")),
            };
            let raw_lane_id = text_of(lane_value(record_map, "lane"));
            let lane_id = normalize_lane_id(&raw_lane_id);
            if !lane_ids().contains(&lane_id.as_str()) {
                return Err(format!(
                    "evidence {number} has an unknown lane {}",
                    py_repr_str(&raw_lane_id)
                ));
            }
            if !seen.insert(lane_id.clone()) {
                return Err(format!("evidence {number} duplicates lane {lane_id}"));
            }
            let result = lane_result(record_map);
            if !result
                .as_deref()
                .map(|value| LANE_RESULTS.contains(&value))
                .unwrap_or(false)
            {
                return Err(format!(
                    "evidence {number} status must be pass, fail or missing"
                ));
            }
            if strict && result.as_deref() != Some("missing") {
                if build_digest(record_map).as_deref() != Some(digest.as_str()) {
                    return Err(format!(
                        "evidence {lane_id} was collected for a different build digest"
                    ));
                }
                if config_revision(record_map) != config {
                    return Err(format!(
                        "evidence {lane_id} was collected for a different config revision"
                    ));
                }
            }
            let mut item = record_map.clone();
            let item_value = Value::Object(item.clone());
            let raw_hash = artifact_digest(&item_value);
            item.insert(
                "evidence_sha256".to_string(),
                Value::String(raw_hash.clone()),
            );
            if text_of(lane_value(&item, "private_evidence_ref")).is_empty() {
                let name = match names.get(index) {
                    Some(Some(value)) => value.clone(),
                    _ => "None".to_string(),
                };
                item.insert(
                    "private_evidence_ref".to_string(),
                    Value::String(stable_ref(&[
                        digest.clone(),
                        lane_id.clone(),
                        raw_hash,
                        name,
                    ])),
                );
            }
            pinned.push(Value::Object(item));
        }
        Ok(obj(vec![
            ("schema", Value::String(SCHEMA.to_string())),
            ("classification", Value::String("restricted".to_string())),
            ("candidate", candidate.clone()),
            ("lanes", Value::Array(pinned)),
        ]))
    }

    // --- Self-test ---------------------------------------------------------

    pub fn candidate_fixture(digest: &str, overrides: &[(&str, Value)]) -> Value {
        let mut map = object();
        map.insert(
            "build_id".to_string(),
            Value::String("synthetic-pilot-2027-01-rc1".to_string()),
        );
        map.insert(
            "build_digest".to_string(),
            Value::String(digest.to_string()),
        );
        map.insert("edition".to_string(), Value::String("standard".to_string()));
        map.insert(
            "config_revision".to_string(),
            Value::String("synthetic-config-7".to_string()),
        );
        map.insert(
            "feature_inventory".to_string(),
            serde_json::json!(["docs", "sheets", "slides", "project", "mail"]),
        );
        map.insert(
            "cohort".to_string(),
            serde_json::json!({"id": "synthetic-pilot", "max_accounts": 20, "external": true}),
        );
        map.insert(
            "review_owner".to_string(),
            Value::String("Security lead".to_string()),
        );
        map.insert(
            "reviewed_at".to_string(),
            Value::String("2026-12-14".to_string()),
        );
        map.insert("expires".to_string(), Value::String("2027-01-31".to_string()));
        for (key, value) in overrides {
            map.insert((*key).to_string(), value.clone());
        }
        Value::Object(map)
    }

    pub fn lane_fixture(lane_id: &str, digest: &str, overrides: &[(&str, Value)]) -> Value {
        let mut map = object();
        map.insert("lane".to_string(), Value::String(lane_id.to_string()));
        map.insert("status".to_string(), Value::String("pass".to_string()));
        map.insert(
            "build_digest".to_string(),
            Value::String(digest.to_string()),
        );
        map.insert(
            "config_revision".to_string(),
            Value::String("synthetic-config-7".to_string()),
        );
        map.insert(
            "private_evidence_ref".to_string(),
            Value::String(format!("restricted://assurance/pilot/{lane_id}")),
        );
        map.insert(
            "approved_by".to_string(),
            Value::String("Security lead".to_string()),
        );
        map.insert(
            "reviewed_at".to_string(),
            Value::String("2026-12-14".to_string()),
        );
        map.insert("expires".to_string(), Value::String("2027-01-31".to_string()));
        for (key, value) in overrides {
            map.insert((*key).to_string(), value.clone());
        }
        Value::Object(map)
    }

    pub fn bundle_fixture(digest: &str) -> Value {
        let lanes: Vec<Value> = lane_ids()
            .into_iter()
            .map(|lane_id| lane_fixture(lane_id, digest, &[]))
            .collect();
        obj(vec![
            ("schema", Value::String(SCHEMA.to_string())),
            ("classification", Value::String("restricted".to_string())),
            ("candidate", candidate_fixture(digest, &[])),
            ("lanes", Value::Array(lanes)),
            ("residual_risks", Value::Array(Vec::new())),
        ])
    }

    fn set_lane(bundle: &mut Value, index: usize, lane: Value) {
        if let Some(Value::Array(lanes)) = bundle.get_mut("lanes") {
            if let Some(slot) = lanes.get_mut(index) {
                *slot = lane;
            }
        }
    }

    fn set_candidate(bundle: &mut Value, key: &str, value: Value) {
        if let Some(Value::Object(candidate)) = bundle.get_mut("candidate") {
            candidate.insert(key.to_string(), value);
        }
    }

    pub fn self_test(out: &mut dyn Write, _err: &mut dyn Write) -> i32 {
        let today = Date {
            year: 2026,
            month: 12,
            day: 14,
        };
        let digest = format!("sha256:{}", "1".repeat(64));
        let other = format!("sha256:{}", "2".repeat(64));
        let mut checks = 0usize;
        let mut failures: Vec<String> = Vec::new();
        let expect = |name: &str, condition: bool, checks: &mut usize, failures: &mut Vec<String>| {
            *checks += 1;
            if !condition {
                failures.push(name.to_string());
            }
        };

        let good = bundle_fixture(&digest);
        let result = evaluate(&good, Some(today));
        expect(
            "all matching lanes are go",
            result.decision == "go",
            &mut checks,
            &mut failures,
        );
        expect(
            "all five lanes pass",
            result.lanes.iter().all(|lane| lane.status == "pass"),
            &mut checks,
            &mut failures,
        );
        let public = public_report(&good, Some(&result), Some(today)).unwrap_or(Value::Null);
        expect(
            "public record is safe",
            public_safety_problems(&public).is_empty(),
            &mut checks,
            &mut failures,
        );
        let rendered_public = serde_json::to_string(&public).unwrap_or_default();
        expect(
            "public record has no private reference",
            !rendered_public.contains("restricted://assurance"),
            &mut checks,
            &mut failures,
        );

        let mut mismatch = bundle_fixture(&digest);
        set_lane(
            &mut mismatch,
            0,
            lane_fixture(
                "identity_boundaries",
                &digest,
                &[("build_digest", Value::String(other.clone()))],
            ),
        );
        let mismatch_result = evaluate(&mismatch, Some(today));
        expect(
            "build mismatch is blocked",
            mismatch_result.decision == "no_go",
            &mut checks,
            &mut failures,
        );
        expect(
            "mismatched lane is blocked",
            mismatch_result.lanes[0].status == "blocked",
            &mut checks,
            &mut failures,
        );

        let mut missing = bundle_fixture(&digest);
        if let Some(Value::Array(lanes)) = missing.get_mut("lanes") {
            if !lanes.is_empty() {
                lanes.remove(0);
            }
        }
        let missing_result = evaluate(&missing, Some(today));
        expect(
            "missing lane is no_go",
            missing_result.decision == "no_go",
            &mut checks,
            &mut failures,
        );
        expect(
            "missing lane stays explicit",
            missing_result.lanes[0].status == "missing",
            &mut checks,
            &mut failures,
        );
        expect(
            "missing lane is listed as untested",
            missing_result.untested().iter().any(|lane| lane == "identity_boundaries"),
            &mut checks,
            &mut failures,
        );

        let mut failed = bundle_fixture(&digest);
        set_lane(
            &mut failed,
            2,
            lane_fixture(
                "collaboration_mobile",
                &digest,
                &[("status", Value::String("fail".to_string()))],
            ),
        );
        let failed_result = evaluate(&failed, Some(today));
        expect(
            "failed lane is no_go",
            failed_result.decision == "no_go",
            &mut checks,
            &mut failures,
        );
        expect(
            "failed lane keeps fail status",
            failed_result.lanes[2].status == "fail",
            &mut checks,
            &mut failures,
        );

        let mut expired_lane = bundle_fixture(&digest);
        set_lane(
            &mut expired_lane,
            3,
            lane_fixture(
                "import_ai",
                &digest,
                &[("expires", Value::String("2026-12-14".to_string()))],
            ),
        );
        let expired_result = evaluate(&expired_lane, Some(today));
        expect(
            "expired lane evidence is blocked",
            expired_result.lanes[3].status == "blocked",
            &mut checks,
            &mut failures,
        );

        let mut expired_decision = bundle_fixture(&digest);
        set_candidate(
            &mut expired_decision,
            "expires",
            Value::String("2026-12-14".to_string()),
        );
        let expired_result = evaluate(&expired_decision, Some(today));
        expect(
            "expired decision is explicit",
            expired_result.decision == "expired",
            &mut checks,
            &mut failures,
        );
        expect(
            "expired decision blocks pass lanes",
            expired_result.lanes.iter().all(|lane| lane.status != "pass"),
            &mut checks,
            &mut failures,
        );

        let mut unapproved = bundle_fixture(&digest);
        set_lane(
            &mut unapproved,
            4,
            lane_fixture(
                "operations",
                &digest,
                &[("approved_by", Value::String(String::new()))],
            ),
        );
        expect(
            "missing lane approver is blocked",
            evaluate(&unapproved, Some(today)).lanes[4].status == "blocked",
            &mut checks,
            &mut failures,
        );

        let mut risky = bundle_fixture(&digest);
        if let Some(map) = risky.as_object_mut() {
            map.insert(
                "residual_risks".to_string(),
                serde_json::json!([{
                    "severity": "high",
                    "scope": "synthetic document export",
                    "approved_by": "Security lead",
                    "expires": "2026-12-14",
                    "private_evidence_ref": "restricted://assurance/pilot/risk"
                }]),
            );
        }
        expect(
            "expired high-risk approval is no_go",
            evaluate(&risky, Some(today)).decision == "no_go",
            &mut checks,
            &mut failures,
        );

        let mut leaky = bundle_fixture(&digest);
        set_candidate(
            &mut leaky,
            "build_id",
            Value::String("pilot@example.com /home/private/build".to_string()),
        );
        set_candidate(
            &mut leaky,
            "review_owner",
            Value::String("owner@example.com".to_string()),
        );
        set_lane(
            &mut leaky,
            0,
            lane_fixture(
                "identity_boundaries",
                &digest,
                &[("findings", Value::String("secret-acme-doc".to_string()))],
            ),
        );
        let leaky_eval = evaluate(&leaky, Some(today));
        let leaky_public =
            public_report(&leaky, Some(&leaky_eval), Some(today)).unwrap_or(Value::Null);
        let rendered = serde_json::to_string(&leaky_public).unwrap_or_default();
        expect(
            "private email and path are redacted",
            !rendered.contains("pilot@example.com") && !rendered.contains("/home/"),
            &mut checks,
            &mut failures,
        );
        expect(
            "private findings never reach public",
            !rendered.contains("secret-acme-doc"),
            &mut checks,
            &mut failures,
        );
        expect(
            "redacted public record still passes safety",
            public_safety_problems(&leaky_public).is_empty(),
            &mut checks,
            &mut failures,
        );

        let records: Vec<Value> = lane_ids()
            .into_iter()
            .map(|lane_id| lane_fixture(lane_id, &digest, &[]))
            .collect();
        let collected = collect_evidence(
            &candidate_fixture(&digest, &[]),
            &records,
            None,
            true,
        )
        .unwrap_or(Value::Null);
        let redacted_check = redact(&good, Some(today)).unwrap_or(Value::Null);
        expect(
            "redact alias emits a safe public record",
            public_safety_problems(&redacted_check).is_empty(),
            &mut checks,
            &mut failures,
        );
        let dict_check = result.as_dict();
        expect(
            "evaluation dictionary lists every lane",
            dict_check
                .get("lanes")
                .and_then(Value::as_array)
                .map(|lanes| lanes.len() == 5)
                .unwrap_or(false),
            &mut checks,
            &mut failures,
        );
        expect(
            "blocked lanes list is empty for go",
            result.blocked_lanes().is_empty(),
            &mut checks,
            &mut failures,
        );
        expect(
            "lane schema keeps all required fields",
            LANE_REQUIRED.len() == 8,
            &mut checks,
            &mut failures,
        );
        let hashes_ok = collected
            .get("lanes")
            .and_then(Value::as_array)
            .map(|items| {
                items.iter().all(|item| {
                    item.get("evidence_sha256")
                        .and_then(Value::as_str)
                        .map(|hash| hash.starts_with("sha256:"))
                        .unwrap_or(false)
                })
            })
            .unwrap_or(false);
        expect(
            "collection hashes every artifact",
            hashes_ok,
            &mut checks,
            &mut failures,
        );
        let pinned_ok = collected
            .get("lanes")
            .and_then(Value::as_array)
            .map(|items| {
                items.iter().all(|item| {
                    item.get("build_digest").and_then(Value::as_str) == Some(digest.as_str())
                })
            })
            .unwrap_or(false);
        expect(
            "collection pins the candidate digest",
            pinned_ok,
            &mut checks,
            &mut failures,
        );
        expect(
            "collected bundle is go",
            evaluate(&collected, Some(today)).decision == "go",
            &mut checks,
            &mut failures,
        );
        let other_record = lane_fixture(
            "identity_boundaries",
            &digest,
            &[("build_digest", Value::String(other.clone()))],
        );
        expect(
            "collection rejects another build",
            collect_evidence(
                &candidate_fixture(&digest, &[]),
                &[other_record],
                None,
                true,
            )
            .is_err(),
            &mut checks,
            &mut failures,
        );

        if !failures.is_empty() {
            let _ = writeln!(
                out,
                "pilot_signoff_evidence self-test: FAIL ({}/{})",
                failures.len(),
                checks
            );
            for failure in failures {
                let _ = writeln!(out, "  - {failure}");
            }
            return 1;
        }
        let _ = writeln!(
            out,
            "pilot_signoff_evidence self-test: PASS ({checks}/{checks})"
        );
        0
    }

    // --- CLI ---------------------------------------------------------------

    pub fn load_json(path: &Path, label: &str) -> Result<Value, String> {
        let raw = fs::read_to_string(path).map_err(|error| {
            format!("cannot read {label} {}: {error}", path.display())
        })?;
        serde_json::from_str(&raw)
            .map_err(|error| format!("cannot read {label} {}: {error}", path.display()))
    }

    pub fn summary(evaluation: &Evaluation) -> String {
        let mut lines = vec![format!(
            "PILOT DECISION: {} ({})",
            evaluation.decision.to_uppercase(),
            evaluation.build_id
        )];
        for lane in &evaluation.lanes {
            let detail = lane.reasons.last().cloned().unwrap_or_default();
            lines.push(format!(
                "  {:<22} {:<7} {}",
                lane.lane,
                lane.status.to_uppercase(),
                detail
            ));
        }
        let untested = evaluation.untested();
        if !untested.is_empty() {
            lines.push(format!("  untested: {}", untested.join(", ")));
        }
        lines.join("\n")
    }

    pub fn resolve_today(value: Option<&str>, err: &mut dyn Write) -> Option<Date> {
        match value {
            Some(text) => match Date::parse(text) {
                Some(date) => Some(date),
                None => {
                    let _ = writeln!(
                        err,
                        "error: --today must be YYYY-MM-DD, got {}",
                        py_repr_str(text)
                    );
                    None
                }
            },
            None => Some(current_date()),
        }
    }

    pub fn finish_run(
        bundle: &Value,
        evaluation: &Evaluation,
        today: Date,
        json: bool,
        verbose: bool,
        public_out: Option<&str>,
        out: &mut dyn Write,
        err: &mut dyn Write,
    ) -> i32 {
        let _ = writeln!(out, "{}", summary(evaluation));
        if verbose {
            for lane in &evaluation.lanes {
                for reason in &lane.reasons {
                    let _ = writeln!(out, "  {}: {reason}", lane.lane);
                }
            }
        }
        if public_out.is_some() || json {
            let public = match public_report(bundle, Some(evaluation), Some(today)) {
                Ok(public) => public,
                Err(error) => {
                    let _ = writeln!(err, "error: {error}");
                    return 2;
                }
            };
            if let Some(path_text) = public_out {
                if let Err(error) = write_json_file(Path::new(path_text), &public) {
                    let _ = writeln!(err, "error: {error}");
                    return 2;
                }
                let _ = writeln!(out, "wrote sanitized public record to {path_text}");
            }
            if json {
                let _ = writeln!(out, "{}", python_json_pretty(&public));
            }
        }
        if !evaluation.errors.is_empty() {
            for error in &evaluation.errors {
                let _ = writeln!(err, "error: {error}");
            }
        }
        if evaluation.decision == "go" {
            0
        } else {
            1
        }
    }

    #[derive(Default)]
    struct SignoffArgs {
        self_test: bool,
        collect: bool,
        candidate: Option<String>,
        evidence: Vec<String>,
        private: Option<String>,
        private_out: Option<String>,
        public_out: Option<String>,
        migration_report: Option<String>,
        migrate_legacy: Option<String>,
        today: Option<String>,
        json: bool,
        verbose: bool,
    }

    fn parse_args(args: &[String]) -> Result<SignoffArgs, String> {
        let mut parsed = SignoffArgs::default();
        let mut index = 0usize;
        while index < args.len() {
            match args[index].as_str() {
                "--self-test" => parsed.self_test = true,
                "--collect" => parsed.collect = true,
                "--json" => parsed.json = true,
                "--verbose" => parsed.verbose = true,
                "--candidate" => {
                    index += 1;
                    match args.get(index) {
                        Some(value) => parsed.candidate = Some(value.clone()),
                        None => return Err("argument --candidate: expected one argument".to_string()),
                    }
                }
                "--evidence" => {
                    index += 1;
                    let mut found = false;
                    while index < args.len() && !args[index].starts_with("--") {
                        parsed.evidence.push(args[index].clone());
                        found = true;
                        index += 1;
                    }
                    if !found {
                        return Err("argument --evidence: expected at least one argument".to_string());
                    }
                    continue;
                }
                "--private" => {
                    index += 1;
                    match args.get(index) {
                        Some(value) => parsed.private = Some(value.clone()),
                        None => return Err("argument --private: expected one argument".to_string()),
                    }
                }
                "--private-out" => {
                    index += 1;
                    match args.get(index) {
                        Some(value) => parsed.private_out = Some(value.clone()),
                        None => return Err("argument --private-out: expected one argument".to_string()),
                    }
                }
                "--public-out" => {
                    index += 1;
                    match args.get(index) {
                        Some(value) => parsed.public_out = Some(value.clone()),
                        None => return Err("argument --public-out: expected one argument".to_string()),
                    }
                }
                "--migration-report" => {
                    index += 1;
                    match args.get(index) {
                        Some(value) => parsed.migration_report = Some(value.clone()),
                        None => return Err("argument --migration-report: expected one argument".to_string()),
                    }
                }
                "--migrate-legacy" => {
                    index += 1;
                    match args.get(index) {
                        Some(value) => parsed.migrate_legacy = Some(value.clone()),
                        None => return Err("argument --migrate-legacy: expected one argument".to_string()),
                    }
                }
                "--today" => {
                    index += 1;
                    match args.get(index) {
                        Some(value) => parsed.today = Some(value.clone()),
                        None => return Err("argument --today: expected one argument".to_string()),
                    }
                }
                other => return Err(format!("unrecognized arguments: {other}")),
            }
            index += 1;
        }
        Ok(parsed)
    }

    pub fn run(args: &[String], out: &mut dyn Write, err: &mut dyn Write) -> i32 {
        let parsed = match parse_args(args) {
            Ok(value) => value,
            Err(error) => {
                let _ = writeln!(err, "{error}");
                return 2;
            }
        };
        if parsed.self_test {
            return self_test(out, err);
        }
        let today = match resolve_today(parsed.today.as_deref(), err) {
            Some(date) => date,
            None => return 2,
        };
        if let Some(legacy_path) = parsed.migrate_legacy.as_deref() {
            let Some(private_out) = parsed.private_out.as_deref() else {
                let _ = writeln!(
                    err,
                    "error: --migrate-legacy requires --private-out and --migration-report for the restricted artifacts"
                );
                return 2;
            };
            let Some(report_path) = parsed.migration_report.as_deref() else {
                let _ = writeln!(
                    err,
                    "error: --migrate-legacy requires --private-out and --migration-report for the restricted artifacts"
                );
                return 2;
            };
            let source = match load_json(Path::new(legacy_path), "legacy record") {
                Ok(value) => value,
                Err(error) => {
                    let _ = writeln!(err, "error: {error}");
                    return 2;
                }
            };
            let migration = migrate_record(&source);
            if let Err(error) = write_json_file(Path::new(private_out), &migration.record) {
                let _ = writeln!(err, "error: {error}");
                return 2;
            }
            if let Err(error) = write_json_file(Path::new(report_path), &migration.report) {
                let _ = writeln!(err, "error: {error}");
                return 2;
            }
            let _ = writeln!(
                out,
                "wrote migrated restricted record to {private_out} and migration report to {report_path}"
            );
            let result = evaluate(&migration.record, Some(today));
            return finish_run(
                &migration.record,
                &result,
                today,
                parsed.json,
                parsed.verbose,
                parsed.public_out.as_deref(),
                out,
                err,
            );
        }
        if parsed.migration_report.is_some() {
            let _ = writeln!(err, "error: --migration-report requires --migrate-legacy");
            return 2;
        }
        if parsed.collect {
            let Some(candidate_path) = parsed.candidate.as_deref() else {
                let _ = writeln!(
                    err,
                    "error: --collect needs --candidate, --evidence and --private-out"
                );
                return 2;
            };
            let Some(private_out) = parsed.private_out.as_deref() else {
                let _ = writeln!(
                    err,
                    "error: --collect needs --candidate, --evidence and --private-out"
                );
                return 2;
            };
            if parsed.evidence.is_empty() {
                let _ = writeln!(
                    err,
                    "error: --collect needs --candidate, --evidence and --private-out"
                );
                return 2;
            }
            let candidate = match load_json(Path::new(candidate_path), "candidate") {
                Ok(value) => value,
                Err(error) => {
                    let _ = writeln!(err, "error: {error}");
                    return 2;
                }
            };
            let mut records: Vec<Value> = Vec::new();
            let mut names: Vec<Option<String>> = Vec::new();
            for path_text in &parsed.evidence {
                let path = Path::new(path_text);
                match load_json(path, "evidence") {
                    Ok(value) => records.push(value),
                    Err(error) => {
                        let _ = writeln!(err, "error: {error}");
                        return 2;
                    }
                }
                names.push(path.file_name().map(|name| name.to_string_lossy().to_string()));
            }
            let bundle = match collect_evidence(&candidate, &records, Some(&names), true) {
                Ok(bundle) => bundle,
                Err(error) => {
                    let _ = writeln!(err, "error: {error}");
                    return 2;
                }
            };
            if let Err(error) = write_json_file(Path::new(private_out), &bundle) {
                let _ = writeln!(err, "error: {error}");
                return 2;
            }
            let result = evaluate(&bundle, Some(today));
            let _ = writeln!(out, "{}", summary(&result));
            let count = bundle
                .get("lanes")
                .and_then(Value::as_array)
                .map(Vec::len)
                .unwrap_or(0);
            let _ = writeln!(
                out,
                "collected {count} lane record(s) into {private_out}"
            );
            if result.decision != "go" {
                let _ = writeln!(
                    err,
                    "note: evidence is collected but the sign-off is not yet go"
                );
            }
            return 0;
        }
        let Some(private_path) = parsed.private.as_deref() else {
            let _ = writeln!(
                err,
                "usage: pilot-tools pilot_signoff_evidence [--self-test] [--collect ...] [--private BUNDLE] [--migrate-legacy RECORD --private-out PATH --migration-report PATH]"
            );
            let _ = writeln!(
                err,
                "error: --private is required unless --collect, --migrate-legacy or --self-test is used"
            );
            return 2;
        };
        let bundle = match load_json(Path::new(private_path), "private bundle") {
            Ok(value) => value,
            Err(error) => {
                let _ = writeln!(err, "error: {error}");
                return 2;
            }
        };
        let migration = migrate_record(&bundle);
        let result = evaluate(&migration.record, Some(today));
        finish_run(
            &migration.record,
            &result,
            today,
            parsed.json,
            parsed.verbose,
            parsed.public_out.as_deref(),
            out,
            err,
        )
    }
}

// ---------------------------------------------------------------------------
// Entry point
// ---------------------------------------------------------------------------

const USAGE: &str = "Usage: pilot-tools <pilot_capacity_snapshot|pilot_cohort|pilot_security_signoff|pilot_signoff_evidence> [args...]";

fn dispatch(args: &[String], out: &mut dyn Write, err: &mut dyn Write) -> i32 {
    let Some(command) = args.first().map(String::as_str) else {
        let _ = writeln!(err, "{USAGE}");
        return 2;
    };
    let rest = &args[1..];
    match command {
        "pilot_capacity_snapshot" => capacity::run(rest, out, err),
        "pilot_cohort" => cohort::run(rest, out, err),
        "pilot_security_signoff" => security_signoff::run(rest, out, err),
        "pilot_signoff_evidence" | "pilot_signoff" => signoff::run(rest, out, err),
        "--help" | "-h" | "help" => {
            let _ = writeln!(out, "{USAGE}");
            0
        }
        _ => {
            let _ = writeln!(err, "{USAGE}");
            2
        }
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let stdout = io::stdout();
    let stderr = io::stderr();
    let mut out = stdout.lock();
    let mut err = stderr.lock();
    ExitCode::from(dispatch(&args, &mut out, &mut err) as u8)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicUsize;

    struct TempDir(PathBuf);

    impl TempDir {
        fn new() -> Self {
            static NEXT: AtomicUsize = AtomicUsize::new(0);
            loop {
                let serial = NEXT.fetch_add(1, Ordering::Relaxed);
                let path = std::env::temp_dir().join(format!(
                    "pilot-tools-tests-{}-{serial}",
                    std::process::id()
                ));
                match fs::create_dir(&path) {
                    Ok(()) => return Self(path),
                    Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
                    Err(error) => panic!("create test fixture: {error}"),
                }
            }
        }

        fn path(&self) -> &Path {
            &self.0
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn text(bytes: &[u8]) -> String {
        String::from_utf8(bytes.to_vec()).expect("UTF-8 output")
    }

    // -----------------------------------------------------------------------
    // Capacity snapshot tests
    // -----------------------------------------------------------------------

    const CAP_NOW: f64 = 1_800_000_000.0;

    fn cap_config() -> capacity::CapacityConfig {
        match capacity::CapacityConfig::with_ttl(30.0, 10.0) {
            Ok(config) => config,
            Err(error) => panic!("config: {}", error.message()),
        }
    }

    fn cap_store(sample: Option<capacity::HostSample>) -> Arc<capacity::CapacityStore> {
        let store = Arc::new(capacity::CapacityStore::new(cap_config(), Some(CAP_NOW)));
        if let Some(sample) = sample {
            let _ = store.publish(sample, Some(CAP_NOW));
        }
        store
    }

    #[test]
    fn capacity_missing_snapshot_pauses_and_operator_names_same_reason() {
        let service = capacity::PilotCapacity::new(cap_store(None));
        let decision = service
            .signup_decision("free", Some(CAP_NOW), None)
            .expect("decision");
        let status = service
            .operator_status(Some(CAP_NOW), None)
            .expect("status");
        assert!(!decision.allowed);
        assert_eq!(decision.status_code, 503);
        assert_eq!(decision.reason, capacity::MEASUREMENT_UNAVAILABLE);
        assert_eq!(decision.sample_age_seconds, None);
        assert_eq!(
            status.get("decision").and_then(Value::as_str),
            Some(capacity::PAUSED)
        );
        assert_eq!(
            status.get("reason").and_then(Value::as_str),
            Some(capacity::MEASUREMENT_UNAVAILABLE)
        );
        assert!(status.get("sample_age_seconds").map(Value::is_null).unwrap_or(false));
        assert!(status.get("server").map(Value::is_null).unwrap_or(false));
    }

    #[test]
    fn capacity_fresh_snapshot_allows_and_both_consumers_agree_on_age() {
        let service = capacity::PilotCapacity::new(cap_store(Some(capacity::fixture_sample(&[]))));
        let decision = service
            .signup_decision("free", Some(CAP_NOW + 2.0), None)
            .expect("decision");
        let status = service
            .operator_status(Some(CAP_NOW + 2.0), None)
            .expect("status");
        assert!(decision.allowed, "{}", decision.reason);
        assert_eq!(decision.sample_age_seconds, Some(2.0));
        assert_eq!(
            status.get("decision").and_then(Value::as_str),
            Some(capacity::ALLOWED)
        );
        assert_eq!(
            status.get("sample_age_seconds").and_then(Value::as_f64),
            decision.sample_age_seconds
        );
        assert_eq!(
            status.get("source").and_then(Value::as_str),
            Some("shared_snapshot")
        );
    }

    #[test]
    fn capacity_fractional_sample_age_agrees_everywhere() {
        let service = capacity::PilotCapacity::new(cap_store(Some(capacity::fixture_sample(&[]))));
        let decision = service
            .signup_decision("free", Some(CAP_NOW + 2.345), None)
            .expect("decision");
        let status = service
            .operator_status(Some(CAP_NOW + 2.345), None)
            .expect("status");
        assert_eq!(decision.sample_age_seconds, Some(2.35));
        assert_eq!(
            status.get("sample_age_seconds").and_then(Value::as_f64),
            Some(2.35)
        );
    }

    #[test]
    fn capacity_snapshot_is_fresh_through_the_ttl_boundary() {
        let service = capacity::PilotCapacity::new(cap_store(Some(capacity::fixture_sample(&[]))));
        assert!(service
            .signup_decision("free", Some(CAP_NOW + 30.0), None)
            .expect("decision")
            .allowed);
        assert!(!service
            .signup_decision("free", Some(CAP_NOW + 30.001), None)
            .expect("decision")
            .allowed);
    }

    #[test]
    fn capacity_stale_snapshot_pauses_but_keeps_the_last_sample() {
        let service = capacity::PilotCapacity::new(cap_store(Some(capacity::fixture_sample(&[]))));
        let decision = service
            .signup_decision("shared", Some(CAP_NOW + 31.0), None)
            .expect("decision");
        let status = service
            .operator_status(Some(CAP_NOW + 31.0), None)
            .expect("status");
        assert!(!decision.allowed);
        assert_eq!(decision.reason, capacity::MEASUREMENT_UNAVAILABLE);
        assert_eq!(decision.sample_age_seconds, Some(31.0));
        assert_eq!(
            status.get("decision").and_then(Value::as_str),
            Some(capacity::PAUSED)
        );
        assert_eq!(
            status.get("sample_age_seconds").and_then(Value::as_f64),
            Some(31.0)
        );
        assert_eq!(
            status
                .get("server")
                .and_then(|server| server.get("cpu_usage_pct"))
                .and_then(Value::as_f64),
            Some(20.0)
        );
    }

    #[test]
    fn capacity_private_cloud_is_not_gated() {
        let service = capacity::PilotCapacity::new(cap_store(None));
        let decision = service
            .signup_decision("private-cloud", Some(CAP_NOW), None)
            .expect("decision");
        assert!(decision.allowed);
        assert_eq!(decision.reason, "plan_not_gated");
    }

    #[test]
    fn capacity_each_threshold_has_a_distinct_reason() {
        for (field, value, reason) in [
            ("cpu_pct", 80.0, capacity::CPU_PRESSURE),
            ("ram_used_gb", 13.6, capacity::RAM_PRESSURE),
            ("disk_used_gb", 90.0, capacity::DISK_PRESSURE),
        ] {
            let service = capacity::PilotCapacity::new(cap_store(Some(
                capacity::fixture_sample(&[(field, value)]),
            )));
            let decision = service
                .signup_decision("free", Some(CAP_NOW), None)
                .expect("decision");
            assert!(!decision.allowed);
            assert_eq!(decision.reason, reason);
            assert_eq!(
                decision.body.get("reason").and_then(Value::as_str),
                Some(reason)
            );
            assert_eq!(decision.capacity_health, capacity::CRITICAL);
        }
    }

    #[test]
    fn capacity_simultaneous_pressure_keeps_only_known_reason_codes() {
        let service = capacity::PilotCapacity::new(cap_store(Some(capacity::fixture_sample(&[
            ("cpu_pct", 95.0),
            ("ram_used_gb", 15.0),
            ("disk_used_gb", 99.0),
        ]))));
        let decision = service
            .signup_decision("free", Some(CAP_NOW), None)
            .expect("decision");
        let reasons: Vec<String> = decision
            .body
            .get("reasons")
            .and_then(Value::as_array)
            .map(|items| items.iter().filter_map(Value::as_str).map(str::to_string).collect())
            .unwrap_or_default();
        assert_eq!(
            reasons,
            vec![
                capacity::CPU_PRESSURE.to_string(),
                capacity::RAM_PRESSURE.to_string(),
                capacity::DISK_PRESSURE.to_string()
            ]
        );
        assert!(reasons
            .iter()
            .all(|reason| capacity::REASONS.contains(&reason.as_str())));
    }

    #[test]
    fn capacity_slots_are_a_provisioning_estimate_not_a_user_count() {
        let service = capacity::PilotCapacity::new(cap_store(Some(capacity::fixture_sample(&[]))));
        let load = capacity::ObservedLoad {
            active_free_accounts: 4,
            active_shared_accounts: 2,
            admitted_active_sessions: 9,
            admitted_editors: 3,
            admitted_ai_turns: 5,
        };
        let status = service
            .operator_status(Some(CAP_NOW), Some(&load))
            .expect("status");
        let saas = status.get("saas_capacity").cloned().unwrap_or(Value::Null);
        assert_eq!(
            saas.get("unit").and_then(Value::as_str),
            Some("provisioning_estimate")
        );
        assert_eq!(saas.get("measured").and_then(Value::as_bool), Some(false));
        assert_eq!(saas.get("raw_free_slots").and_then(Value::as_i64), Some(56));
        assert_eq!(saas.get("raw_shared_slots").and_then(Value::as_i64), Some(14));
        assert_eq!(
            saas.get("available_free_slots").and_then(Value::as_i64),
            Some(52)
        );
        assert_eq!(
            saas.get("available_shared_slots").and_then(Value::as_i64),
            Some(12)
        );
        let observed = status.get("observed_load").cloned().unwrap_or(Value::Null);
        assert_eq!(
            observed.get("admitted_active_sessions").and_then(Value::as_i64),
            Some(9)
        );
        assert!(observed
            .get("note")
            .and_then(Value::as_str)
            .map(|note| note.contains("do not become concurrent-user capacity"))
            .unwrap_or(false));
    }

    #[test]
    fn capacity_admitted_sessions_editors_and_ai_turns_do_not_change_slots() {
        let service = capacity::PilotCapacity::new(cap_store(Some(capacity::fixture_sample(&[]))));
        let base = capacity::ObservedLoad {
            active_free_accounts: 4,
            active_shared_accounts: 2,
            admitted_active_sessions: 0,
            admitted_editors: 0,
            admitted_ai_turns: 0,
        };
        let noisy = capacity::ObservedLoad {
            active_free_accounts: 4,
            active_shared_accounts: 2,
            admitted_active_sessions: 100,
            admitted_editors: 100,
            admitted_ai_turns: 100,
        };
        let first = service
            .operator_status(Some(CAP_NOW), Some(&base))
            .and_then(|status| Ok(status.get("saas_capacity").cloned().unwrap_or(Value::Null)))
            .expect("first");
        let second = service
            .operator_status(Some(CAP_NOW), Some(&noisy))
            .expect("second")
            .get("saas_capacity")
            .cloned()
            .unwrap_or(Value::Null);
        assert_eq!(
            first.get("available_free_slots"),
            second.get("available_free_slots")
        );
        assert_eq!(
            first.get("available_shared_slots"),
            second.get("available_shared_slots")
        );
    }

    #[test]
    fn capacity_overload_pauses_new_work_and_fresh_assessment_resumes_it() {
        let store = cap_store(Some(capacity::fixture_sample(&[("cpu_pct", 95.0)])));
        let service = capacity::PilotCapacity::new(Arc::clone(&store));
        let denied = service
            .signup_decision("free", Some(CAP_NOW), None)
            .expect("decision");
        assert!(!denied.allowed);
        assert_eq!(
            denied.body.get("retry_after_seconds").and_then(Value::as_i64),
            Some(capacity::RETRY_AFTER_SECONDS)
        );
        let status = service
            .operator_status(Some(CAP_NOW), None)
            .expect("status");
        assert!(status
            .get("existing_work")
            .and_then(Value::as_str)
            .map(|text| text.contains("unaffected"))
            .unwrap_or(false));
        let _ = store.publish(capacity::fixture_sample(&[("cpu_pct", 10.0)]), Some(CAP_NOW + 1.0));
        let allowed = service
            .signup_decision("free", Some(CAP_NOW + 2.0), None)
            .expect("decision");
        assert!(allowed.allowed, "{}", allowed.reason);
        assert_eq!(allowed.sample_age_seconds, Some(1.0));
    }

    #[test]
    fn capacity_in_request_reads_never_start_a_competing_sample() {
        let calls = Arc::new(AtomicU64::new(0));
        let entered = Arc::new((Mutex::new(false), Condvar::new()));
        let release = Arc::new((Mutex::new(false), Condvar::new()));
        let calls_clone = Arc::clone(&calls);
        let entered_clone = Arc::clone(&entered);
        let release_clone = Arc::clone(&release);
        let sampler: Arc<capacity::Sampler> = Arc::new(move || {
            calls_clone.fetch_add(1, Ordering::SeqCst);
            {
                let (lock, cvar) = &*entered_clone;
                let mut flag = match lock.lock() {
                    Ok(guard) => guard,
                    Err(poisoned) => poisoned.into_inner(),
                };
                *flag = true;
                cvar.notify_all();
            }
            {
                let (lock, cvar) = &*release_clone;
                let mut flag = match lock.lock() {
                    Ok(guard) => guard,
                    Err(poisoned) => poisoned.into_inner(),
                };
                let deadline = std::time::Instant::now() + Duration::from_secs(2);
                while !*flag {
                    let remaining = deadline.saturating_duration_since(std::time::Instant::now());
                    if remaining.is_zero() {
                        break;
                    }
                    let waited = cvar.wait_timeout(flag, remaining);
                    flag = match waited {
                        Ok((guard, _)) => guard,
                        Err(poisoned) => poisoned.into_inner().0,
                    };
                }
            }
            Ok(capacity::fixture_sample(&[]))
        });
        let store = Arc::new(capacity::CapacityStore::new(cap_config(), Some(CAP_NOW)));
        let service = capacity::PilotCapacity::new(Arc::clone(&store));
        let producer = capacity::CapacityProducer::new(
            Arc::clone(&store),
            Arc::clone(&sampler),
            Some(60.0),
            Some(CAP_NOW),
        )
        .expect("producer");
        for _ in 0..10 {
            let _ = service.signup_decision("free", Some(CAP_NOW), None);
            let _ = service.operator_status(Some(CAP_NOW), None);
        }
        assert_eq!(calls.load(Ordering::SeqCst), 0);
        assert!(producer.start());
        {
            let (lock, cvar) = &*entered;
            let mut flag = match lock.lock() {
                Ok(guard) => guard,
                Err(poisoned) => poisoned.into_inner(),
            };
            let deadline = std::time::Instant::now() + Duration::from_secs(2);
            while !*flag {
                let remaining = deadline.saturating_duration_since(std::time::Instant::now());
                if remaining.is_zero() {
                    break;
                }
                let waited = cvar.wait_timeout(flag, remaining);
                flag = match waited {
                    Ok((guard, _)) => guard,
                    Err(poisoned) => poisoned.into_inner().0,
                };
            }
            assert!(*flag);
        }
        assert!(!producer.start());
        for _ in 0..10 {
            let _ = service.signup_decision("free", Some(CAP_NOW), None);
            let _ = service.operator_status(Some(CAP_NOW), None);
        }
        assert_eq!(calls.load(Ordering::SeqCst), 1);
        {
            let (lock, cvar) = &*release;
            let mut flag = match lock.lock() {
                Ok(guard) => guard,
                Err(poisoned) => poisoned.into_inner(),
            };
            *flag = true;
            cvar.notify_all();
        }
        producer.stop();
        assert_eq!(calls.load(Ordering::SeqCst), 1);
        assert_eq!(producer.samples.load(Ordering::SeqCst), 1);
        assert!(service
            .signup_decision("free", Some(CAP_NOW), None)
            .expect("decision")
            .allowed);
    }

    #[test]
    fn capacity_one_failed_sample_keeps_previous_snapshot_until_ttl() {
        let store = cap_store(Some(capacity::fixture_sample(&[])));
        store.record_failure("synthetic sampler failure");
        let service = capacity::PilotCapacity::new(Arc::clone(&store));
        let fresh = store.latest(Some(CAP_NOW + 1.0)).expect("latest");
        assert!(fresh.signups_allowed());
        assert_eq!(
            fresh.last_sample_error.as_deref(),
            Some("synthetic sampler failure")
        );
        assert!(service
            .signup_decision("free", Some(CAP_NOW + 1.0), None)
            .expect("decision")
            .allowed);
        assert!(!service
            .signup_decision("free", Some(CAP_NOW + 31.0), None)
            .expect("decision")
            .allowed);
    }

    #[test]
    fn capacity_a_good_sample_clears_the_failure_and_resumes() {
        let store = cap_store(Some(capacity::fixture_sample(&[])));
        store.record_failure("synthetic sampler failure");
        let sampler: Arc<capacity::Sampler> =
            Arc::new(|| Ok(capacity::fixture_sample(&[("cpu_pct", 10.0)])));
        let producer = capacity::CapacityProducer::new(
            Arc::clone(&store),
            sampler,
            None,
            Some(CAP_NOW + 1.0),
        )
        .expect("producer");
        assert!(producer.sample_once());
        let view = store.latest(Some(CAP_NOW + 1.0)).expect("view");
        assert!(view.signups_allowed());
        assert_eq!(view.last_sample_error, None);
    }

    #[test]
    fn capacity_a_bad_sampler_does_not_kill_the_producer() {
        let calls = Arc::new(AtomicU64::new(0));
        let calls_clone = Arc::clone(&calls);
        let sampler: Arc<capacity::Sampler> = Arc::new(move || {
            let call = calls_clone.fetch_add(1, Ordering::SeqCst);
            if call == 0 {
                Err("first sample failed".to_string())
            } else {
                Ok(capacity::fixture_sample(&[]))
            }
        });
        let store = Arc::new(capacity::CapacityStore::new(cap_config(), Some(CAP_NOW)));
        let producer = capacity::CapacityProducer::new(
            Arc::clone(&store),
            sampler,
            None,
            Some(CAP_NOW),
        )
        .expect("producer");
        assert!(!producer.sample_once());
        assert_eq!(store.failed_samples(), 1);
        assert!(producer.sample_once());
        assert_eq!(producer.samples.load(Ordering::SeqCst), 1);
        assert!(store.latest(Some(CAP_NOW)).expect("view").signups_allowed());
    }

    #[test]
    fn capacity_snapshot_round_trips_without_losing_the_decision() {
        let store = cap_store(Some(capacity::fixture_sample(&[])));
        let original = store
            .latest(Some(CAP_NOW))
            .expect("view")
            .snapshot
            .expect("snapshot");
        let restored =
            capacity::CapacitySnapshot::from_dict(&original.to_dict()).expect("restored");
        assert_eq!(restored.decision, original.decision);
        assert_eq!(restored.reasons, original.reasons);
        assert_eq!(restored.sample.cpu_pct, original.sample.cpu_pct);
        assert_eq!(
            restored.provisioning.available_free_slots,
            original.provisioning.available_free_slots
        );
    }

    #[test]
    fn capacity_partial_or_error_samples_are_rejected() {
        assert!(capacity::HostSample::from_mapping(
            &serde_json::json!({"cpu_pct": 10.0})
        )
        .is_err());
        assert!(capacity::HostSample::from_mapping(
            &serde_json::json!({"sampler_error": "host probe failed"})
        )
        .is_err());
        assert!(capacity::HostSample::from_mapping(&serde_json::json!({
            "cpu_pct": 10.0,
            "ram_total_gb": 16.0,
            "ram_used_gb": 20.0,
            "ram_free_gb": 1.0,
            "disk_total_gb": 100.0,
            "disk_used_gb": 50.0
        }))
        .is_err());
    }

    #[test]
    fn capacity_invalid_thresholds_are_rejected_not_silently_disabled() {
        assert!(capacity::CapacityConfig::new(
            101.0,
            capacity::RAM_PAUSE_THRESHOLD,
            capacity::DISK_PAUSE_THRESHOLD,
            capacity::RAM_PER_FREE_ACCOUNT_MB,
            capacity::RAM_PER_SHARED_ACCOUNT_MB,
            capacity::FREE_RAM_ALLOCATION_FRACTION,
            capacity::SAMPLE_INTERVAL_SECONDS,
            capacity::SNAPSHOT_TTL_SECONDS
        )
        .is_err());
        assert!(capacity::CapacityConfig::with_ttl(5.0, 10.0).is_err());
    }

    #[test]
    fn capacity_env_thresholds_fall_back_when_malformed() {
        let mut env = BTreeMap::new();
        env.insert("SAAS_CPU_PAUSE_THRESHOLD".to_string(), "nope".to_string());
        env.insert("SAAS_RAM_PAUSE_THRESHOLD".to_string(), "101".to_string());
        env.insert("SAAS_DISK_PAUSE_THRESHOLD".to_string(), "77.5".to_string());
        env.insert("SAAS_CAPACITY_SNAPSHOT_TTL_SECONDS".to_string(), "1".to_string());
        let config = capacity::CapacityConfig::from_env_map(&env).expect("config");
        assert_eq!(config.cpu_pause_threshold, capacity::CPU_PAUSE_THRESHOLD);
        assert_eq!(config.ram_pause_threshold, capacity::RAM_PAUSE_THRESHOLD);
        assert_eq!(config.disk_pause_threshold, 77.5);
        assert_eq!(config.snapshot_ttl_seconds, capacity::SNAPSHOT_TTL_SECONDS);
    }

    #[test]
    fn capacity_env_ttl_shorter_than_interval_stays_usable() {
        let mut env = BTreeMap::new();
        env.insert(
            "SAAS_CAPACITY_SAMPLE_INTERVAL_SECONDS".to_string(),
            "120".to_string(),
        );
        env.insert(
            "SAAS_CAPACITY_SNAPSHOT_TTL_SECONDS".to_string(),
            "10".to_string(),
        );
        let config = capacity::CapacityConfig::from_env_map(&env).expect("config");
        assert!(config.snapshot_ttl_seconds >= config.sample_interval_seconds);
        assert!(config.problems().is_empty());
    }

    #[test]
    fn capacity_self_test_passes() {
        let mut out: Vec<u8> = Vec::new();
        let mut err: Vec<u8> = Vec::new();
        assert_eq!(capacity::self_test(&mut out, &mut err), 0, "{}", text(&out));
    }

    #[test]
    fn capacity_cli_sample_status_and_decide_use_same_artifact() {
        let fixture = TempDir::new();
        let host = fixture.path().join("host.json");
        let snapshot = fixture.path().join("snapshot.json");
        fs::write(
            &host,
            serde_json::json!({
                "cpu_pct": 20.0,
                "cpu_cores": 4,
                "ram_total_gb": 16.0,
                "ram_used_gb": 6.0,
                "ram_free_gb": 10.0,
                "disk_total_gb": 100.0,
                "disk_used_gb": 50.0
            })
            .to_string(),
        )
        .expect("write host");
        let mut out: Vec<u8> = Vec::new();
        let mut err: Vec<u8> = Vec::new();
        let code = capacity::run(
            &[
                "sample".to_string(),
                "--input".to_string(),
                host.display().to_string(),
                "--out".to_string(),
                snapshot.display().to_string(),
                "--now".to_string(),
                CAP_NOW.to_string(),
            ],
            &mut out,
            &mut err,
        );
        assert_eq!(code, 0, "{}", text(&out));
        assert!(snapshot.is_file());
        let mut out: Vec<u8> = Vec::new();
        let code = capacity::run(
            &[
                "status".to_string(),
                "--snapshot".to_string(),
                snapshot.display().to_string(),
                "--now".to_string(),
                (CAP_NOW + 2.0).to_string(),
                "--json".to_string(),
            ],
            &mut out,
            &mut err,
        );
        assert_eq!(code, 0, "{}", text(&out));
        let status: Value = serde_json::from_str(&text(&out)).expect("status json");
        assert_eq!(
            status.get("decision").and_then(Value::as_str),
            Some(capacity::ALLOWED)
        );
        assert_eq!(
            status.get("sample_age_seconds").and_then(Value::as_f64),
            Some(2.0)
        );
        let mut out: Vec<u8> = Vec::new();
        let code = capacity::run(
            &[
                "decide".to_string(),
                "--snapshot".to_string(),
                snapshot.display().to_string(),
                "--now".to_string(),
                (CAP_NOW + 2.0).to_string(),
                "--json".to_string(),
            ],
            &mut out,
            &mut err,
        );
        assert_eq!(code, 0, "{}", text(&out));
        let decision: Value = serde_json::from_str(&text(&out)).expect("decision json");
        assert_eq!(decision.get("allowed").and_then(Value::as_bool), Some(true));
        assert_eq!(
            decision.get("sample_age_seconds").and_then(Value::as_f64),
            status.get("sample_age_seconds").and_then(Value::as_f64)
        );
        let mut out: Vec<u8> = Vec::new();
        let code = capacity::run(
            &[
                "decide".to_string(),
                "--snapshot".to_string(),
                snapshot.display().to_string(),
                "--now".to_string(),
                (CAP_NOW + 31.0).to_string(),
            ],
            &mut out,
            &mut err,
        );
        assert_eq!(code, 1);
    }

    #[test]
    fn capacity_cli_unusable_input_returns_exit_2() {
        let mut out: Vec<u8> = Vec::new();
        let mut err: Vec<u8> = Vec::new();
        let code = capacity::run(
            &[
                "status".to_string(),
                "--snapshot".to_string(),
                "/does/not/exist.json".to_string(),
            ],
            &mut out,
            &mut err,
        );
        assert_eq!(code, 2);
        assert!(text(&err).contains("cannot read"));
    }

    // -----------------------------------------------------------------------
    // Cohort tests
    // -----------------------------------------------------------------------

    fn cohort_base() -> Map<String, Value> {
        cohort::load_config(&cohort::default_config_path()).expect("config")
    }

    fn cohort_approved() -> Map<String, Value> {
        cohort::rehearsal_config(&cohort_base())
    }

    fn cohort_now() -> f64 {
        cohort::rehearsal_now()
    }

    fn well_formed_signals(approved: &Map<String, Value>) -> cohort::Signals {
        cohort::Signals {
            build_sha: approved
                .get("build.sha")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string(),
            fresh: true,
            within_limits: true,
            admitted: 5,
            concurrent_sessions: 7,
            concurrent_editors: 2,
            ai_turns: 1,
            unresolved_integrity_incident: false,
        }
    }

    #[test]
    fn cohort_shipped_record_is_valid_and_fail_closed() {
        let base = cohort_base();
        assert_eq!(cohort::validate(&base, Some(cohort_now())), Vec::<String>::new());
        assert_eq!(base.get("status").and_then(Value::as_str), Some("proposed"));
        assert_eq!(
            base.get("cohort.admissions_open").and_then(Value::as_bool),
            Some(false)
        );
        assert_eq!(base.get("cohort.admitted").and_then(Value::as_i64), Some(0));
        assert!(cohort::enabled_features(&base).is_empty());
        let accounts = base
            .get("cohort.accounts")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        assert!(accounts.len() as i64 <= cohort::MAX_COHORT_ACCOUNTS);
        assert!(base
            .get("rollback.rehearsal_evidence")
            .and_then(Value::as_str)
            .map(|text| text.starts_with("private:"))
            .unwrap_or(false));
    }

    #[test]
    fn cohort_hard_cap_cannot_be_raised_by_config() {
        let mut config = cohort_approved();
        config.insert(
            "cohort.max_accounts".to_string(),
            Value::from(cohort::MAX_COHORT_ACCOUNTS + 1),
        );
        assert!(cohort::validate(&config, Some(cohort_now()))
            .iter()
            .any(|problem| problem.contains("hard cap")));
    }

    #[test]
    fn cohort_overfull_cohort_is_rejected_even_under_the_cap() {
        let mut config = cohort_approved();
        config.insert(
            "cohort.accounts".to_string(),
            Value::Array(
                (0..=cohort::MAX_COHORT_ACCOUNTS)
                    .map(|index| Value::String(format!("pilot-account-{index:02}")))
                    .collect(),
            ),
        );
        let problems = cohort::validate(&config, Some(cohort_now()));
        assert!(problems
            .iter()
            .any(|problem| problem.contains("above cohort.max_accounts")));
    }

    #[test]
    fn cohort_duplicate_account_is_rejected() {
        let mut config = cohort_approved();
        config.insert(
            "cohort.accounts".to_string(),
            serde_json::json!(["pilot-account-01", "pilot-account-01"]),
        );
        config.insert("cohort.admitted".to_string(), Value::from(2));
        let problems = cohort::validate(&config, Some(cohort_now()));
        assert!(problems.iter().any(|problem| problem.contains("duplicated")));
    }

    #[test]
    fn cohort_unknown_feature_gate_is_rejected() {
        let mut config = cohort_approved();
        config.insert("feature.unlisted.enabled".to_string(), Value::Bool(false));
        let problems = cohort::validate(&config, Some(cohort_now()));
        assert!(problems
            .iter()
            .any(|problem| problem.contains("unknown feature gate")));
    }

    #[test]
    fn cohort_enabled_feature_requires_pass_proof_on_same_build() {
        let mut missing = cohort_approved();
        missing.insert(
            "proof.office.state".to_string(),
            Value::String("missing".to_string()),
        );
        assert!(cohort::validate(&missing, Some(cohort_now()))
            .iter()
            .any(|problem| problem.contains("without a PASS proof")));
        let mut mismatch = cohort_approved();
        mismatch.insert(
            "proof.office.build".to_string(),
            Value::String("0".repeat(40)),
        );
        let problems = cohort::validate(&mismatch, Some(cohort_now()));
        assert!(problems.iter().any(|problem| {
            problem.contains("must match build.sha for a PASS")
                || problem.contains("does not match build.sha")
        }));
    }

    #[test]
    fn cohort_feature_lane_must_match_matrix() {
        let mut config = cohort_approved();
        config.insert(
            "feature.docs.lane".to_string(),
            Value::String("mobile".to_string()),
        );
        let problems = cohort::validate(&config, Some(cohort_now()));
        assert!(problems
            .iter()
            .any(|problem| problem.contains("feature.docs.lane must be `office`")));
    }

    #[test]
    fn cohort_expired_decision_fails_closed() {
        let approved = cohort_approved();
        let problems = cohort::validate(&approved, Some(cohort_now() + 400.0 * 86400.0));
        assert!(problems.iter().any(|problem| problem.contains("expired")));
    }

    #[test]
    fn cohort_rollback_rehearsal_must_be_recent_and_passed() {
        let mut stale = cohort_approved();
        stale.insert(
            "rollback.rehearsed_at".to_string(),
            Value::String("2026-01-01T00:00:00Z".to_string()),
        );
        assert!(cohort::validate(&stale, Some(cohort_now()))
            .iter()
            .any(|problem| problem.contains("stale")));
        let mut failed = cohort_approved();
        failed.insert(
            "rollback.rehearsal_state".to_string(),
            Value::String("fail".to_string()),
        );
        assert!(cohort::validate(&failed, Some(cohort_now()))
            .iter()
            .any(|problem| problem.contains("rehearsal_state must be pass")));
    }

    #[test]
    fn cohort_rollback_target_must_be_a_different_known_build() {
        let mut config = cohort_approved();
        let sha = config.get("build.sha").cloned().unwrap_or(Value::Null);
        config.insert("rollback.last_known_good_sha".to_string(), sha);
        assert!(cohort::validate(&config, Some(cohort_now()))
            .iter()
            .any(|problem| problem.contains("must differ")));
    }

    #[test]
    fn cohort_separate_concurrency_ceiling_is_required() {
        let mut config = cohort_approved();
        config.remove("cohort.max_concurrent_editors");
        let problems = cohort::validate(&config, Some(cohort_now()));
        assert!(problems
            .iter()
            .any(|problem| problem.contains("max_concurrent_editors")));
    }

    #[test]
    fn cohort_fresh_in_ceiling_admission_is_allowed() {
        let approved = cohort_approved();
        let signals = well_formed_signals(&approved);
        assert!(cohort::admit(&approved, &signals, Some(cohort_now())).allowed);
    }

    #[test]
    fn cohort_proposed_record_denies_admission_and_every_gate() {
        let base = cohort_base();
        let signals = well_formed_signals(&base);
        assert!(!cohort::admit(&base, &signals, Some(cohort_now())).allowed);
        assert!(!cohort::feature_decision(&base, "docs", Some(&signals), Some(cohort_now())).allowed);
    }

    #[test]
    fn cohort_stale_or_integrity_signals_fail_closed() {
        let approved = cohort_approved();
        let mut signals = well_formed_signals(&approved);
        signals.fresh = false;
        assert_eq!(
            cohort::admit(&approved, &signals, Some(cohort_now())).reason,
            "signals-stale"
        );
        let mut signals = well_formed_signals(&approved);
        signals.unresolved_integrity_incident = true;
        assert_eq!(
            cohort::admit(&approved, &signals, Some(cohort_now())).reason,
            "integrity-incident"
        );
    }

    #[test]
    fn cohort_mismatched_build_fails_closed() {
        let approved = cohort_approved();
        let mut signals = well_formed_signals(&approved);
        signals.build_sha = "0".repeat(40);
        let decision = cohort::admit(&approved, &signals, Some(cohort_now()));
        assert!(!decision.allowed);
        assert_eq!(decision.reason, "build-mismatch");
        let gate =
            cohort::feature_decision(&approved, "docs", Some(&signals), Some(cohort_now()));
        assert!(!gate.allowed);
        assert_eq!(gate.reason, "build-mismatch");
    }

    #[test]
    fn cohort_and_concurrency_ceilings_stop_admission() {
        let approved = cohort_approved();
        let mut signals = well_formed_signals(&approved);
        signals.admitted = cohort::MAX_COHORT_ACCOUNTS;
        assert_eq!(
            cohort::admit(&approved, &signals, Some(cohort_now())).reason,
            "cohort-full"
        );
        let mut signals = well_formed_signals(&approved);
        signals.concurrent_sessions = approved
            .get("cohort.max_concurrent_sessions")
            .and_then(Value::as_i64)
            .unwrap_or(0);
        assert_eq!(
            cohort::admit(&approved, &signals, Some(cohort_now())).reason,
            "session-ceiling"
        );
        let mut signals = well_formed_signals(&approved);
        signals.concurrent_editors = approved
            .get("cohort.max_concurrent_editors")
            .and_then(Value::as_i64)
            .unwrap_or(0);
        assert_eq!(
            cohort::admit(&approved, &signals, Some(cohort_now())).reason,
            "editor-ceiling"
        );
    }

    #[test]
    fn cohort_enabled_feature_gate_allows_only_with_proof() {
        let approved = cohort_approved();
        let signals = well_formed_signals(&approved);
        assert!(cohort::feature_decision(&approved, "docs", Some(&signals), Some(cohort_now()))
            .allowed);
        assert!(!cohort::feature_decision(&approved, "slides", Some(&signals), Some(cohort_now()))
            .allowed);
        assert_eq!(
            cohort::feature_decision(&approved, "unknown", None, Some(cohort_now())).reason,
            "unknown-feature"
        );
    }

    fn runtime_state(
        approved: &Map<String, Value>,
        now: f64,
        overrides: &[(&str, Value)],
    ) -> Value {
        let admitted = approved
            .get("cohort.admitted")
            .and_then(Value::as_i64)
            .unwrap_or(0);
        let nominations = approved
            .get("cohort.accounts")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        let mut accounts = Map::new();
        for index in 0..admitted {
            if let Some(Value::String(name)) = nominations.get(index as usize) {
                accounts.insert(
                    name.clone(),
                    Value::String(format!("00000000-0000-4000-8000-{index:012}")),
                );
            }
        }
        let mut map = object();
        map.insert(
            "sha".to_string(),
            approved.get("build.sha").cloned().unwrap_or(Value::Null),
        );
        map.insert(
            "image_digest".to_string(),
            approved
                .get("build.image_digest")
                .cloned()
                .unwrap_or(Value::Null),
        );
        map.insert(
            "config_revision".to_string(),
            approved
                .get("build.config_revision")
                .cloned()
                .unwrap_or(Value::Null),
        );
        map.insert(
            "observed_at".to_string(),
            Value::String(format_iso_utc(now - 5.0)),
        );
        map.insert("within_limits".to_string(), Value::Bool(true));
        map.insert(
            "unresolved_integrity_incident".to_string(),
            Value::Bool(false),
        );
        map.insert("concurrent_sessions".to_string(), Value::from(1));
        map.insert("concurrent_editors".to_string(), Value::from(1));
        map.insert("ai_turns".to_string(), Value::from(0));
        map.insert(
            "max_inflight_handlers_per_replica".to_string(),
            Value::from(4),
        );
        map.insert(
            "max_inflight_handlers_deployment".to_string(),
            Value::from(8),
        );
        map.insert("accounts".to_string(), Value::Object(accounts));
        map.insert(
            "routes".to_string(),
            serde_json::json!([
                {"feature": "docs", "method": "GET", "path": "/api/docs/:id"},
                {"feature": "slides", "method": "GET", "path": "/api/slides/:id"},
                {"feature": "sheets", "method": "POST", "path": "/api/sheet/:id/save"}
            ]),
        );
        for (key, value) in overrides {
            map.insert((*key).to_string(), value.clone());
        }
        Value::Object(map)
    }

    #[test]
    fn cohort_policy_is_short_lived_and_only_lists_enabled_features() {
        let approved = cohort_approved();
        let now = cohort_now();
        let state = runtime_state(&approved, now, &[]);
        let policy = cohort::runtime_policy(&approved, &state, now).expect("policy");
        assert_eq!(policy.get("version").and_then(Value::as_i64), Some(1));
        assert_eq!(
            policy.get("build"),
            approved.get("build.sha")
        );
        assert_eq!(policy.get("max_accounts").and_then(Value::as_i64), Some(20));
        let routes: Vec<(String, String)> = policy
            .get("routes")
            .and_then(Value::as_array)
            .map(|items| {
                items
                    .iter()
                    .map(|route| {
                        (
                            route
                                .get("method")
                                .and_then(Value::as_str)
                                .unwrap_or("")
                                .to_string(),
                            route
                                .get("path")
                                .and_then(Value::as_str)
                                .unwrap_or("")
                                .to_string(),
                        )
                    })
                    .collect()
            })
            .unwrap_or_default();
        assert_eq!(
            routes,
            vec![
                ("GET".to_string(), "/api/docs/:id".to_string()),
                ("POST".to_string(), "/api/sheet/:id/save".to_string())
            ]
        );
        let issued = parse_moment_value(policy.get("issued_at"));
        let expires = parse_moment_value(policy.get("expires_at"));
        assert!(issued.is_some() && expires.is_some());
        if let (Some(issued), Some(expires)) = (issued, expires) {
            let diff = expires - issued;
            assert!(diff > 0.0 && diff <= 60.0);
        }
    }

    #[test]
    fn cohort_stale_or_unhealthy_sample_is_refused() {
        let approved = cohort_approved();
        let now = cohort_now();
        let assert_refused = |overrides: &[(&str, Value)]| {
            let state = runtime_state(&approved, now, overrides);
            assert!(cohort::runtime_policy(&approved, &state, now).is_err());
        };
        assert_refused(&[(
            "observed_at",
            Value::String(format_iso_utc(now - 300.0)),
        )]);
        assert_refused(&[(
            "observed_at",
            Value::String(format_iso_utc(now + 1.0)),
        )]);
        assert_refused(&[("within_limits", Value::Bool(false))]);
        assert_refused(&[(
            "unresolved_integrity_incident",
            Value::Bool(true),
        )]);
        let sessions = approved
            .get("cohort.max_concurrent_sessions")
            .cloned()
            .unwrap_or(Value::Null);
        assert_refused(&[("concurrent_sessions", sessions)]);
        let editors = approved
            .get("cohort.max_concurrent_editors")
            .cloned()
            .unwrap_or(Value::Null);
        assert_refused(&[("concurrent_editors", editors)]);
        let ai = approved
            .get("cohort.max_ai_turns")
            .cloned()
            .unwrap_or(Value::Null);
        assert_refused(&[("ai_turns", ai)]);
    }

    #[test]
    fn cohort_deployment_must_match_the_decision() {
        let approved = cohort_approved();
        let now = cohort_now();
        for (key, value) in [
            ("sha", Value::String("0".repeat(40))),
            (
                "image_digest",
                Value::String(format!("sha256:{}", "0".repeat(64))),
            ),
            ("config_revision", Value::String("other-revision".to_string())),
        ] {
            let state = runtime_state(&approved, now, &[(key, value)]);
            assert!(cohort::runtime_policy(&approved, &state, now).is_err());
        }
    }

    #[test]
    fn cohort_roster_must_be_exact_and_distinct() {
        let approved = cohort_approved();
        let now = cohort_now();
        let base_state = runtime_state(&approved, now, &[]);
        let base_accounts = base_state
            .get("accounts")
            .and_then(Value::as_object)
            .cloned()
            .unwrap_or_default();
        let mut removed = base_accounts.clone();
        if let Some(first) = removed.keys().next().cloned() {
            removed.remove(&first);
        }
        let mut unknown = base_accounts.clone();
        unknown.insert(
            "pilot-account-99".to_string(),
            Value::String("00000000-0000-4000-8000-000000000099".to_string()),
        );
        let mut duplicated = base_accounts.clone();
        if let Some(first) = base_accounts.get("pilot-account-01").cloned() {
            duplicated.insert("pilot-account-05".to_string(), first);
        }
        let mut nil = base_accounts.clone();
        nil.insert(
            "pilot-account-05".to_string(),
            Value::String("00000000-0000-0000-0000-000000000000".to_string()),
        );
        for accounts in [
            removed,
            unknown,
            duplicated,
            nil,
            Map::new(),
        ] {
            let state = runtime_state(
                &approved,
                now,
                &[("accounts", Value::Object(accounts))],
            );
            assert!(cohort::runtime_policy(&approved, &state, now).is_err());
        }
    }

    #[test]
    fn cohort_handler_caps_are_bounded() {
        let approved = cohort_approved();
        let now = cohort_now();
        for overrides in [
            vec![("max_inflight_handlers_deployment", Value::from(0))],
            vec![("max_inflight_handlers_deployment", Value::from(129))],
            vec![("max_inflight_handlers_per_replica", Value::from(9))],
        ] {
            let state = runtime_state(&approved, now, &overrides);
            assert!(cohort::runtime_policy(&approved, &state, now).is_err());
        }
    }

    #[test]
    fn cohort_route_matrix_is_exact_and_reviewed() {
        let approved = cohort_approved();
        let now = cohort_now();
        for routes in [
            serde_json::json!([{"feature": "unknown", "method": "GET", "path": "/api/x"}]),
            serde_json::json!([{"feature": "docs", "method": "TRACE", "path": "/api/x"}]),
            serde_json::json!([{"feature": "docs", "method": "GET", "path": "/api/*"}]),
            serde_json::json!([
                {"feature": "docs", "method": "GET", "path": "/api/docs/:id"},
                {"feature": "docs", "method": "GET", "path": "/api/docs/:id"}
            ]),
        ] {
            let state = runtime_state(&approved, now, &[("routes", routes)]);
            assert!(cohort::runtime_policy(&approved, &state, now).is_err());
        }
    }

    #[test]
    fn cohort_enabled_feature_must_have_been_requested() {
        let mut config = cohort_approved();
        config.insert(
            "feature.docs.requested".to_string(),
            Value::Bool(false),
        );
        assert!(cohort::validate(&config, Some(cohort_now()))
            .iter()
            .any(|problem| problem.contains("without being requested")));
    }

    #[test]
    fn cohort_approval_must_still_be_current() {
        let approved = cohort_approved();
        let later = cohort_now() + 13.0 * 3600.0;
        let state = runtime_state(&approved, later, &[]);
        assert!(cohort::runtime_policy(&approved, &state, later).is_err());
    }

    #[test]
    fn cohort_cli_runtime_policy_rejects_a_clock_override() {
        let mut out: Vec<u8> = Vec::new();
        let mut err: Vec<u8> = Vec::new();
        let state_path = repo_root().join("ops").join("pilot-state.example.json");
        let code = cohort::run(
            &[
                "--now".to_string(),
                "2026-12-14T23:00:00Z".to_string(),
                "runtime-policy".to_string(),
                "--state".to_string(),
                state_path.display().to_string(),
            ],
            &mut out,
            &mut err,
        );
        assert_eq!(code, 2);
        assert!(text(&err).contains("--now is not supported"));
    }

    fn rollback_state(approved: &Map<String, Value>) -> Value {
        serde_json::json!({
            "admissions_open": true,
            "features": {"docs": true, "sheets": true},
            "active_sessions": [
                {"id": "session-1", "accepted_sequence": 41},
                {"id": "session-2", "accepted_sequence": 42}
            ],
            "accepted_writes": [
                {"id": "write-1", "sequence": 40, "durable": true, "document": "doc-a"},
                {"id": "write-2", "sequence": 42, "durable": false, "document": "doc-b"}
            ],
            "build_sha": approved.get("build.sha").cloned().unwrap_or(Value::Null)
        })
    }

    #[test]
    fn cohort_dry_run_stops_admissions_drains_and_preserves_work() {
        let approved = cohort_approved();
        let state = rollback_state(&approved);
        let plan = cohort::rollback_plan(&approved, Some(&state), Some(cohort_now())).expect("plan");
        assert_eq!(plan.get("dry_run").and_then(Value::as_bool), Some(true));
        assert_eq!(plan.get("ready").and_then(Value::as_bool), Some(false));
        assert_eq!(plan.get("cutoff_sequence").and_then(Value::as_i64), Some(42));
        assert_eq!(
            plan.get("preserved_writes"),
            Some(&serde_json::json!(["write-1", "write-2"]))
        );
        assert_eq!(
            plan.get("reconcile_gaps"),
            Some(&serde_json::json!(["write-2"]))
        );
        let actions: Vec<String> = plan
            .get("steps")
            .and_then(Value::as_array)
            .map(|steps| {
                steps
                    .iter()
                    .filter_map(|step| step.get("action").and_then(Value::as_str))
                    .map(str::to_string)
                    .collect()
            })
            .unwrap_or_default();
        let joined = actions.join(" ");
        for expected in [
            "close-admissions",
            "drain-session",
            "pause-feature",
            "rollback-build",
            "verify-write",
            "reconcile-gap",
        ] {
            assert!(actions.iter().any(|action| action == expected));
        }
        assert!(!joined.contains("delete"));
        assert!(!joined.contains("overwrite"));
    }

    #[test]
    fn cohort_rollback_targets_the_last_known_good_build() {
        let approved = cohort_approved();
        let state = rollback_state(&approved);
        let plan = cohort::rollback_plan(&approved, Some(&state), Some(cohort_now())).expect("plan");
        let step = plan
            .get("steps")
            .and_then(Value::as_array)
            .and_then(|steps| {
                steps.iter().find(|step| {
                    step.get("action").and_then(Value::as_str) == Some("rollback-build")
                })
            })
            .cloned()
            .unwrap_or(Value::Null);
        assert_eq!(
            step.get("target_build"),
            approved.get("rollback.last_known_good_sha")
        );
        assert_eq!(step.get("changed").and_then(Value::as_bool), Some(true));
    }

    #[test]
    fn cohort_rollback_is_idempotent_once_state_settled() {
        let approved = cohort_approved();
        let state = rollback_state(&approved);
        let closed = serde_json::json!({
            "admissions_open": false,
            "features": {},
            "active_sessions": [],
            "accepted_writes": state.get("accepted_writes").cloned().unwrap_or(Value::Null),
            "build_sha": approved.get("rollback.last_known_good_sha").cloned().unwrap_or(Value::Null)
        });
        let plan =
            cohort::rollback_plan(&approved, Some(&closed), Some(cohort_now())).expect("plan");
        let changed: Vec<String> = plan
            .get("steps")
            .and_then(Value::as_array)
            .map(|steps| {
                steps
                    .iter()
                    .filter(|step| {
                        let action = step.get("action").and_then(Value::as_str).unwrap_or("");
                        step.get("changed").and_then(Value::as_bool) == Some(true)
                            && matches!(
                                action,
                                "close-admissions" | "pause-feature" | "rollback-build"
                            )
                    })
                    .filter_map(|step| step.get("action").and_then(Value::as_str))
                    .map(str::to_string)
                    .collect()
            })
            .unwrap_or_default();
        assert!(changed.is_empty());
        assert_eq!(
            plan.get("preserved_writes"),
            Some(&serde_json::json!(["write-1", "write-2"]))
        );
    }

    #[test]
    fn cohort_rollback_rejects_malformed_state() {
        let approved = cohort_approved();
        let state = serde_json::json!({"active_sessions": "not-a-list"});
        assert!(cohort::rollback_plan(&approved, Some(&state), Some(cohort_now())).is_err());
    }

    #[test]
    fn cohort_cli_refuses_to_rollback_without_dry_run() {
        let mut out: Vec<u8> = Vec::new();
        let mut err: Vec<u8> = Vec::new();
        let code = cohort::run(
            &[
                "--now".to_string(),
                "2026-12-14T23:00:00Z".to_string(),
                "rollback".to_string(),
            ],
            &mut out,
            &mut err,
        );
        assert_eq!(code, 2);
        assert!(text(&err).contains("dry-run only"));
    }

    #[test]
    fn cohort_cli_validation_passes_on_shipped_record() {
        let mut out: Vec<u8> = Vec::new();
        let mut err: Vec<u8> = Vec::new();
        let code = cohort::run(
            &[
                "--now".to_string(),
                "2026-12-14T23:00:00Z".to_string(),
                "validate".to_string(),
            ],
            &mut out,
            &mut err,
        );
        assert_eq!(code, 0, "{}", text(&err));
    }

    #[test]
    fn cohort_documented_rehearsal_command_emits_dry_run_plan() {
        let mut out: Vec<u8> = Vec::new();
        let mut err: Vec<u8> = Vec::new();
        let state_path = repo_root().join("ops").join("pilot-state.example.json");
        let code = cohort::run(
            &[
                "--now".to_string(),
                "2026-12-14T23:00:00Z".to_string(),
                "rollback".to_string(),
                "--dry-run".to_string(),
                "--json".to_string(),
                "--state".to_string(),
                state_path.display().to_string(),
            ],
            &mut out,
            &mut err,
        );
        assert_eq!(code, 0, "{}", text(&err));
        let plan: Value = serde_json::from_str(&text(&out)).expect("plan json");
        assert_eq!(plan.get("dry_run").and_then(Value::as_bool), Some(true));
        assert_eq!(plan.get("ready").and_then(Value::as_bool), Some(true));
        assert_eq!(plan.get("cutoff_sequence").and_then(Value::as_i64), Some(42));
        assert_eq!(
            plan.get("preserved_writes"),
            Some(&serde_json::json!(["rehearsal-write-1", "rehearsal-write-2"]))
        );
        assert_eq!(plan.get("reconcile_gaps"), Some(&serde_json::json!([])));
    }

    #[test]
    fn cohort_self_test_passes() {
        let mut out: Vec<u8> = Vec::new();
        let mut err: Vec<u8> = Vec::new();
        assert_eq!(cohort::self_test(&mut out, &mut err), 0, "{}", text(&err));
    }

    // -----------------------------------------------------------------------
    // Sign-off evidence tests
    // -----------------------------------------------------------------------

    fn signoff_today() -> Date {
        Date {
            year: 2026,
            month: 12,
            day: 14,
        }
    }

    fn signoff_digest() -> String {
        format!("sha256:{}", "1".repeat(64))
    }

    fn signoff_other() -> String {
        format!("sha256:{}", "2".repeat(64))
    }

    fn signoff_candidate() -> Value {
        signoff::candidate_fixture(&signoff_digest(), &[])
    }

    fn signoff_lane(lane_id: &str) -> Value {
        signoff::lane_fixture(lane_id, &signoff_digest(), &[])
    }

    fn signoff_bundle() -> Value {
        signoff::bundle_fixture(&signoff_digest())
    }

    fn set_lane_field(bundle: &mut Value, index: usize, key: &str, value: Value) {
        if let Some(Value::Array(lanes)) = bundle.get_mut("lanes") {
            if let Some(Value::Object(lane)) = lanes.get_mut(index) {
                lane.insert(key.to_string(), value);
            }
        }
    }

    fn set_candidate_field(bundle: &mut Value, key: &str, value: Value) {
        if let Some(Value::Object(candidate)) = bundle.get_mut("candidate") {
            candidate.insert(key.to_string(), value);
        }
    }

    #[test]
    fn signoff_matching_build_is_go_and_has_no_blocked_lane() {
        let result = signoff::evaluate(&signoff_bundle(), Some(signoff_today()));
        assert_eq!(result.decision, "go");
        assert!(result.lanes.iter().all(|lane| lane.status == "pass"));
        assert!(result.untested().is_empty());
    }

    #[test]
    fn signoff_camel_case_evidence_is_supported() {
        let data = serde_json::json!({
            "schema": signoff::SCHEMA,
            "classification": "restricted",
            "candidate": {
                "buildId": "synthetic-pilot-2027-01-rc1",
                "buildDigest": signoff_digest(),
                "edition": "standard",
                "configRevision": "synthetic-config-7",
                "featureInventory": ["docs", "sheets"],
                "cohort": {"id": "synthetic-pilot", "max_accounts": 20},
                "reviewOwner": "Security lead",
                "reviewedAt": "2026-12-14",
                "expires": "2027-01-31"
            },
            "lanes": signoff::lane_ids().into_iter().map(|lane_id| {
                serde_json::json!({
                    "lane": lane_id,
                    "status": "pass",
                    "buildDigest": signoff_digest(),
                    "configRevision": "synthetic-config-7",
                    "privateEvidenceRef": format!("restricted://assurance/pilot/{lane_id}"),
                    "approvedBy": "Security lead",
                    "reviewedAt": "2026-12-14",
                    "expires": "2027-01-31"
                })
            }).collect::<Vec<_>>()
        });
        assert_eq!(signoff::evaluate(&data, Some(signoff_today())).decision, "go");
        let public = signoff::public_report(&data, None, Some(signoff_today())).expect("public");
        assert!(signoff::public_safety_problems(&public).is_empty());
    }

    #[test]
    fn signoff_other_build_digest_blocks_the_lane() {
        let mut data = signoff_bundle();
        if let Some(map) = data.as_object_mut() {
            if let Some(Value::Array(lanes)) = map.get_mut("lanes") {
                if let Some(slot) = lanes.get_mut(0) {
                    *slot = signoff::lane_fixture(
                        "identity_boundaries",
                        &signoff_digest(),
                        &[("build_digest", Value::String(signoff_other()))],
                    );
                }
            }
        }
        let result = signoff::evaluate(&data, Some(signoff_today()));
        assert_eq!(result.decision, "no_go");
        assert_eq!(result.lanes[0].status, "blocked");
        assert!(result.lanes[0]
            .reasons
            .iter()
            .any(|reason| reason.contains("different build digest")));
    }

    #[test]
    fn signoff_other_config_revision_blocks_the_lane() {
        let mut data = signoff_bundle();
        set_lane_field(
            &mut data,
            1,
            "config_revision",
            Value::String("synthetic-config-6".to_string()),
        );
        let result = signoff::evaluate(&data, Some(signoff_today()));
        assert_eq!(result.lanes[1].status, "blocked");
        assert_eq!(result.decision, "no_go");
    }

    #[test]
    fn signoff_missing_lane_is_missing_not_an_implicit_pass() {
        let mut data = signoff_bundle();
        if let Some(Value::Array(lanes)) = data.get_mut("lanes") {
            if !lanes.is_empty() {
                lanes.remove(0);
            }
        }
        let result = signoff::evaluate(&data, Some(signoff_today()));
        let missing = result
            .lanes
            .iter()
            .find(|lane| lane.lane == "identity_boundaries")
            .expect("missing lane");
        assert_eq!(missing.measured, "missing");
        assert_eq!(missing.status, "missing");
        assert!(result.untested().iter().any(|lane| lane == "identity_boundaries"));
        assert_eq!(result.decision, "no_go");
    }

    #[test]
    fn signoff_failed_lane_keeps_fail_status() {
        let mut data = signoff_bundle();
        set_lane_field(
            &mut data,
            2,
            "status",
            Value::String("FAIL".to_string()),
        );
        let result = signoff::evaluate(&data, Some(signoff_today()));
        assert_eq!(result.lanes[2].measured, "fail");
        assert_eq!(result.lanes[2].status, "fail");
        assert_eq!(result.decision, "no_go");
    }

    #[test]
    fn signoff_expired_lane_evidence_blocks_only_that_lane() {
        let mut data = signoff_bundle();
        set_lane_field(
            &mut data,
            3,
            "expires",
            Value::String("2026-12-14".to_string()),
        );
        let result = signoff::evaluate(&data, Some(signoff_today()));
        assert_eq!(result.lanes[3].status, "blocked");
        assert_eq!(result.lanes[2].status, "pass");
        assert_eq!(result.decision, "no_go");
    }

    #[test]
    fn signoff_expired_decision_is_explicit_and_blocks_every_pass_lane() {
        let mut data = signoff_bundle();
        set_candidate_field(
            &mut data,
            "expires",
            Value::String("2026-12-14".to_string()),
        );
        let result = signoff::evaluate(&data, Some(signoff_today()));
        assert_eq!(result.decision, "expired");
        assert!(result.lanes.iter().all(|lane| lane.status != "pass"));
    }

    #[test]
    fn signoff_future_review_date_and_missing_approver_block() {
        let mut data = signoff_bundle();
        if let Some(Value::Array(lanes)) = data.get_mut("lanes") {
            if let Some(slot) = lanes.get_mut(4) {
                *slot = signoff::lane_fixture(
                    "operations",
                    &signoff_digest(),
                    &[
                        ("reviewed_at", Value::String("2026-12-15".to_string())),
                        ("approved_by", Value::String(String::new())),
                    ],
                );
            }
        }
        let result = signoff::evaluate(&data, Some(signoff_today()));
        assert_eq!(result.lanes[4].status, "blocked");
        let reasons = result.lanes[4].reasons.join(" ");
        assert!(reasons.contains("future"));
        assert!(reasons.contains("approver"));
    }

    #[test]
    fn signoff_high_impact_residual_risk_needs_current_approval() {
        let mut data = signoff_bundle();
        if let Some(map) = data.as_object_mut() {
            map.insert(
                "residual_risks".to_string(),
                serde_json::json!([{
                    "severity": "high",
                    "scope": "synthetic document export",
                    "approved_by": "Security lead",
                    "expires": "2026-12-14",
                    "private_evidence_ref": "restricted://assurance/pilot/risk"
                }]),
            );
        }
        let result = signoff::evaluate(&data, Some(signoff_today()));
        assert_eq!(result.decision, "no_go");
        assert!(result.lanes.iter().all(|lane| lane.status == "blocked"));
    }

    #[test]
    fn signoff_invalid_bundle_returns_no_go_instead_of_raising() {
        let result = signoff::evaluate(
            &serde_json::json!({"schema": "wrong"}),
            Some(signoff_today()),
        );
        assert_eq!(result.decision, "no_go");
        assert!(!result.errors.is_empty());
    }

    #[test]
    fn signoff_collection_hashes_and_pins_each_record() {
        let records: Vec<Value> = signoff::lane_ids()
            .into_iter()
            .map(signoff_lane)
            .collect();
        let collected = signoff::collect_evidence(&signoff_candidate(), &records, None, true)
            .expect("collected");
        assert_eq!(collected.get("schema").and_then(Value::as_str), Some(signoff::SCHEMA));
        assert_eq!(
            collected.get("classification").and_then(Value::as_str),
            Some("restricted")
        );
        assert_eq!(
            collected.get("lanes").and_then(Value::as_array).map(Vec::len),
            Some(5)
        );
        let re = Regex::new(r"^sha256:[0-9a-f]{64}$").expect("regex");
        for item in collected
            .get("lanes")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default()
        {
            assert_eq!(
                item.get("build_digest").and_then(Value::as_str),
                Some(signoff_digest().as_str())
            );
            let hash = item
                .get("evidence_sha256")
                .and_then(Value::as_str)
                .unwrap_or("");
            assert!(re.is_match(hash));
            assert!(item
                .get("private_evidence_ref")
                .and_then(Value::as_str)
                .map(|text| text.starts_with("restricted://"))
                .unwrap_or(false));
        }
        assert_eq!(
            signoff::evaluate(&collected, Some(signoff_today())).decision,
            "go"
        );
    }

    #[test]
    fn signoff_collection_refuses_another_build() {
        let record = signoff::lane_fixture(
            "identity_boundaries",
            &signoff_digest(),
            &[("build_digest", Value::String(signoff_other()))],
        );
        assert!(signoff::collect_evidence(&signoff_candidate(), &[record], None, true).is_err());
    }

    #[test]
    fn signoff_collection_refuses_another_config() {
        let record = signoff::lane_fixture(
            "identity_boundaries",
            &signoff_digest(),
            &[("config_revision", Value::String("synthetic-config-6".to_string()))],
        );
        assert!(signoff::collect_evidence(&signoff_candidate(), &[record], None, true).is_err());
    }

    #[test]
    fn signoff_collection_refuses_duplicate_and_unknown_lanes() {
        let duplicate = vec![
            signoff_lane("identity_boundaries"),
            signoff_lane("identity_boundaries"),
        ];
        assert!(signoff::collect_evidence(&signoff_candidate(), &duplicate, None, true).is_err());
        let unknown = vec![signoff::lane_fixture(
            "not-a-lane",
            &signoff_digest(),
            &[],
        )];
        assert!(signoff::collect_evidence(&signoff_candidate(), &unknown, None, true).is_err());
    }

    #[test]
    fn signoff_public_record_has_only_allowlisted_fields() {
        let data = signoff_bundle();
        let result = signoff::evaluate(&data, Some(signoff_today()));
        let public =
            signoff::public_report(&data, Some(&result), Some(signoff_today())).expect("public");
        let keys: HashSet<&str> = public
            .as_object()
            .map(|map| map.keys().map(String::as_str).collect())
            .unwrap_or_default();
        let expected: HashSet<&str> = [
            "schema",
            "classification",
            "as_of",
            "build_id",
            "decision",
            "lanes",
            "untested",
        ]
        .into_iter()
        .collect();
        assert_eq!(keys, expected);
        let decision_keys: HashSet<&str> = public
            .get("decision")
            .and_then(Value::as_object)
            .map(|map| map.keys().map(String::as_str).collect())
            .unwrap_or_default();
        let expected_decision: HashSet<&str> =
            ["state", "owner", "expires"].into_iter().collect();
        assert_eq!(decision_keys, expected_decision);
        for item in public
            .get("lanes")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default()
        {
            let keys: HashSet<&str> = item
                .as_object()
                .map(|map| map.keys().map(String::as_str).collect())
                .unwrap_or_default();
            let expected_lane: HashSet<&str> =
                ["lane", "status", "evidence_ref"].into_iter().collect();
            assert_eq!(keys, expected_lane);
        }
        assert!(signoff::public_safety_problems(&public).is_empty());
    }

    #[test]
    fn signoff_private_values_and_findings_never_reach_public() {
        let mut data = signoff_bundle();
        set_candidate_field(
            &mut data,
            "build_id",
            Value::String("pilot@example.com /home/private/build".to_string()),
        );
        set_candidate_field(
            &mut data,
            "review_owner",
            Value::String("owner@example.com".to_string()),
        );
        if let Some(Value::Array(lanes)) = data.get_mut("lanes") {
            if let Some(slot) = lanes.get_mut(0) {
                *slot = signoff::lane_fixture(
                    "identity_boundaries",
                    &signoff_digest(),
                    &[
                        (
                            "findings",
                            Value::String(
                                "secret-acme-doc, tenant_id=doc-42, 10.0.0.7".to_string(),
                            ),
                        ),
                        (
                            "private_evidence_ref",
                            Value::String("restricted://assurance/private/acme".to_string()),
                        ),
                    ],
                );
            }
        }
        let result = signoff::evaluate(&data, Some(signoff_today()));
        let public =
            signoff::public_report(&data, Some(&result), Some(signoff_today())).expect("public");
        let rendered = serde_json::to_string(&public).unwrap_or_default();
        for secret in [
            "pilot@example.com",
            "owner@example.com",
            "/home/private",
            "private/build",
            "secret-acme-doc",
            "10.0.0.7",
        ] {
            assert!(!rendered.contains(secret), "leaked {secret}");
        }
        assert!(!rendered.contains("restricted://assurance"));
        assert!(signoff::public_safety_problems(&public).is_empty());
    }

    #[test]
    fn signoff_safety_check_rejects_extra_keys_and_raw_references() {
        let public =
            signoff::public_report(&signoff_bundle(), None, Some(signoff_today())).expect("public");
        let mut unsafe_value = public.clone();
        if let Some(map) = unsafe_value.as_object_mut() {
            map.insert("private_trace".to_string(), Value::String("hidden".to_string()));
        }
        assert!(signoff::public_safety_problems(&unsafe_value)
            .iter()
            .any(|problem| problem.contains("unexpected public keys")));
        let mut unsafe_value = public.clone();
        set_lane_field(
            &mut unsafe_value,
            0,
            "evidence_ref",
            Value::String("restricted://assurance/acme".to_string()),
        );
        assert!(signoff::public_safety_problems(&unsafe_value)
            .iter()
            .any(|problem| problem.contains("opaque")));
        let mut unsafe_value = public;
        if let Some(Value::Object(decision)) = unsafe_value.get_mut("decision") {
            decision.insert(
                "owner".to_string(),
                Value::String("owner@example.com".to_string()),
            );
        }
        assert!(signoff::public_safety_problems(&unsafe_value)
            .iter()
            .any(|problem| problem.contains("email")));
    }

    #[test]
    fn signoff_cli_self_test_passes() {
        let mut out: Vec<u8> = Vec::new();
        let mut err: Vec<u8> = Vec::new();
        let code = signoff::run(&["--self-test".to_string()], &mut out, &mut err);
        assert_eq!(code, 0, "{}", text(&err));
        assert!(text(&out).contains("PASS"));
    }

    #[test]
    fn signoff_cli_committed_example_verifies_and_writes_safe_public_state() {
        let fixture = TempDir::new();
        let output = fixture.path().join("public.json");
        let example = repo_root()
            .join("security")
            .join("assurance")
            .join("pilot-signoff.example.json");
        let mut out: Vec<u8> = Vec::new();
        let mut err: Vec<u8> = Vec::new();
        let code = signoff::run(
            &[
                "--private".to_string(),
                example.display().to_string(),
                "--today".to_string(),
                "2026-12-14".to_string(),
                "--public-out".to_string(),
                output.display().to_string(),
            ],
            &mut out,
            &mut err,
        );
        assert_eq!(code, 0, "{}{}", text(&out), text(&err));
        let public: Value =
            serde_json::from_str(&fs::read_to_string(&output).expect("read public"))
                .expect("public json");
        assert_eq!(
            public
                .get("decision")
                .and_then(|decision| decision.get("state"))
                .and_then(Value::as_str),
            Some("go")
        );
        assert!(signoff::public_safety_problems(&public).is_empty());
    }

    #[test]
    fn signoff_cli_returns_one_and_still_redacts_for_failed_lane() {
        let fixture = TempDir::new();
        let mut data = signoff_bundle();
        set_lane_field(
            &mut data,
            0,
            "status",
            Value::String("fail".to_string()),
        );
        let private = fixture.path().join("private.json");
        let public_path = fixture.path().join("public.json");
        fs::write(&private, serde_json::to_string(&data).expect("json")).expect("write");
        let mut out: Vec<u8> = Vec::new();
        let mut err: Vec<u8> = Vec::new();
        let code = signoff::run(
            &[
                "--private".to_string(),
                private.display().to_string(),
                "--today".to_string(),
                "2026-12-14".to_string(),
                "--public-out".to_string(),
                public_path.display().to_string(),
            ],
            &mut out,
            &mut err,
        );
        assert_eq!(code, 1);
        let rendered = fs::read_to_string(&public_path).expect("read public");
        assert!(rendered.contains("\"state\": \"no_go\""));
        assert!(!rendered.contains("restricted://assurance"));
    }

    #[test]
    fn signoff_collect_cli_writes_a_hashed_restricted_bundle() {
        let fixture = TempDir::new();
        let candidate_path = fixture.path().join("candidate.json");
        let evidence_path = fixture.path().join("evidence.json");
        let output = fixture.path().join("private.json");
        fs::write(
            &candidate_path,
            serde_json::to_string(&signoff_candidate()).expect("json"),
        )
        .expect("write candidate");
        let record = signoff::lane_fixture(
            "identity_boundaries",
            &signoff_digest(),
            &[("private_evidence_ref", Value::String(String::new()))],
        );
        fs::write(&evidence_path, serde_json::to_string(&record).expect("json"))
            .expect("write evidence");
        let mut out: Vec<u8> = Vec::new();
        let mut err: Vec<u8> = Vec::new();
        let code = signoff::run(
            &[
                "--collect".to_string(),
                "--candidate".to_string(),
                candidate_path.display().to_string(),
                "--evidence".to_string(),
                evidence_path.display().to_string(),
                "--private-out".to_string(),
                output.display().to_string(),
            ],
            &mut out,
            &mut err,
        );
        assert_eq!(code, 0, "{}{}", text(&out), text(&err));
        let collected: Value =
            serde_json::from_str(&fs::read_to_string(&output).expect("read"))
                .expect("collected json");
        let record = collected
            .get("lanes")
            .and_then(Value::as_array)
            .and_then(|lanes| lanes.first())
            .cloned()
            .unwrap_or(Value::Null);
        let hash = record
            .get("evidence_sha256")
            .and_then(Value::as_str)
            .unwrap_or("");
        let re = Regex::new(r"^sha256:[0-9a-f]{64}$").expect("regex");
        assert!(re.is_match(hash));
        assert!(record
            .get("private_evidence_ref")
            .and_then(Value::as_str)
            .map(|text| text.starts_with("restricted://pilot/"))
            .unwrap_or(false));
    }

    #[test]
    fn signoff_collect_cli_rejects_evidence_from_another_build() {
        let fixture = TempDir::new();
        let candidate_path = fixture.path().join("candidate.json");
        let evidence_path = fixture.path().join("evidence.json");
        let output = fixture.path().join("private.json");
        fs::write(
            &candidate_path,
            serde_json::to_string(&signoff_candidate()).expect("json"),
        )
        .expect("write candidate");
        let record = signoff::lane_fixture(
            "identity_boundaries",
            &signoff_digest(),
            &[("build_digest", Value::String(signoff_other()))],
        );
        fs::write(&evidence_path, serde_json::to_string(&record).expect("json"))
            .expect("write evidence");
        let mut out: Vec<u8> = Vec::new();
        let mut err: Vec<u8> = Vec::new();
        let code = signoff::run(
            &[
                "--collect".to_string(),
                "--candidate".to_string(),
                candidate_path.display().to_string(),
                "--evidence".to_string(),
                evidence_path.display().to_string(),
                "--private-out".to_string(),
                output.display().to_string(),
            ],
            &mut out,
            &mut err,
        );
        assert_eq!(code, 2);
        assert!(text(&err).contains("different build digest"));
        assert!(!output.exists());
    }

    // -----------------------------------------------------------------------
    // #4170 canonical versioned sign-off, migration and vocabulary tests
    // -----------------------------------------------------------------------

    fn legacy_control_fixture(lane_id: &str, digest: &str) -> Value {
        let legacy_lane = if lane_id == "identity_boundaries" {
            "identity_organization"
        } else {
            lane_id
        };
        serde_json::json!({
            "lane": legacy_lane,
            "result": "pass",
            "build_digest": digest,
            "config_revision": "synthetic-config-7",
            "private_evidence_ref": format!("restricted://assurance/pilot/{lane_id}"),
            "approved_by": "Security lead",
            "reviewed_at": "2026-12-14",
            "expires_at": "2027-01-31"
        })
    }

    fn legacy_complete_record() -> Value {
        let digest = signoff_digest();
        let controls: Vec<Value> = signoff::lane_ids()
            .into_iter()
            .map(|lane_id| legacy_control_fixture(lane_id, &digest))
            .collect();
        serde_json::json!({
            "candidate": {
                "build_id": "synthetic-pilot-2027-01-rc1",
                "build_digest": digest,
                "edition": "standard",
                "config_revision": "synthetic-config-7",
                "feature_inventory": ["docs", "sheets", "slides", "project", "mail"],
                "cohort": {"id": "synthetic-pilot", "max_accounts": 20, "external": true},
                "review_owner": "Security lead",
                "reviewed_at": "2026-12-14",
                "expires": "2027-01-31"
            },
            "private_evidence_root": "review://replace-with-restricted-record",
            "required_lanes": [
                "identity_organization",
                "durable_data",
                "collaboration_mobile",
                "import_ai",
                "operations"
            ],
            "controls": controls
        })
    }

    fn set_legacy_control(record: &mut Value, index: usize, key: &str, value: Value) {
        if let Some(controls) = record.get_mut("controls").and_then(Value::as_array_mut) {
            if let Some(control) = controls.get_mut(index).and_then(Value::as_object_mut) {
                control.insert(key.to_string(), value);
            }
        }
    }

    fn run_cli_pair(
        fixture: &TempDir,
        tag: &str,
        record: &Value,
        today: &str,
    ) -> (i32, String, i32, String, Value, Value) {
        let private = fixture.path().join(format!("{tag}-private.json"));
        let canonical_public = fixture.path().join(format!("{tag}-canonical-public.json"));
        let compat_public = fixture.path().join(format!("{tag}-compat-public.json"));
        fs::write(
            &private,
            serde_json::to_string(record).expect("serialize fixture"),
        )
        .expect("write fixture");
        let mut canonical_out: Vec<u8> = Vec::new();
        let mut canonical_err: Vec<u8> = Vec::new();
        let canonical_code = signoff::run(
            &[
                "--private".to_string(),
                private.display().to_string(),
                "--today".to_string(),
                today.to_string(),
                "--public-out".to_string(),
                canonical_public.display().to_string(),
            ],
            &mut canonical_out,
            &mut canonical_err,
        );
        let mut compat_out: Vec<u8> = Vec::new();
        let mut compat_err: Vec<u8> = Vec::new();
        let compat_code = security_signoff::run(
            &[
                private.display().to_string(),
                "--today".to_string(),
                today.to_string(),
                "--public-out".to_string(),
                compat_public.display().to_string(),
            ],
            &mut compat_out,
            &mut compat_err,
        );
        let canonical_public_value: Value = serde_json::from_str(
            &fs::read_to_string(&canonical_public).unwrap_or_else(|_| "null".to_string()),
        )
        .unwrap_or(Value::Null);
        let compat_public_value: Value = serde_json::from_str(
            &fs::read_to_string(&compat_public).unwrap_or_else(|_| "null".to_string()),
        )
        .unwrap_or(Value::Null);
        (
            canonical_code,
            format!("{}{}", text(&canonical_out), text(&canonical_err)),
            compat_code,
            format!("{}{}", text(&compat_out), text(&compat_err)),
            canonical_public_value,
            compat_public_value,
        )
    }

    #[test]
    fn signoff_equivalent_legacy_and_versioned_records_share_result_summary_exit_and_public_fields() {
        let legacy = legacy_complete_record();
        let versioned = signoff_bundle();
        let migration = signoff::migrate_record(&legacy);
        assert_eq!(
            migration.report.get("status").and_then(Value::as_str),
            Some("complete"),
            "{}",
            migration.report
        );
        assert_eq!(
            migration.report.get("same_candidate").and_then(Value::as_bool),
            Some(true)
        );
        assert!(migration.errors.is_empty(), "{:?}", migration.errors);
        assert_eq!(migration.record.get("schema").and_then(Value::as_str), Some(signoff::SCHEMA));
        let legacy_result = signoff::evaluate(&migration.record, Some(signoff_today()));
        let versioned_result = signoff::evaluate(&versioned, Some(signoff_today()));
        assert_eq!(legacy_result.decision, "go");
        assert_eq!(legacy_result.as_dict(), versioned_result.as_dict());
        assert_eq!(
            signoff::summary(&legacy_result),
            signoff::summary(&versioned_result)
        );
        let lane_order: Vec<&str> = legacy_result
            .lanes
            .iter()
            .map(|lane| lane.lane.as_str())
            .collect();
        assert_eq!(lane_order, signoff::lane_ids());
        let legacy_public =
            signoff::public_report(&migration.record, None, Some(signoff_today()))
                .expect("legacy public");
        let versioned_public =
            signoff::public_report(&versioned, None, Some(signoff_today()))
                .expect("versioned public");
        assert_eq!(legacy_public, versioned_public);
        assert!(signoff::public_safety_problems(&legacy_public).is_empty());

        let fixture = TempDir::new();
        let (canonical_code, _canonical_text, compat_code, _compat_text, canonical_public, compat_public) =
            run_cli_pair(&fixture, "equivalent", &legacy, "2026-12-14");
        assert_eq!(canonical_code, 0);
        assert_eq!(compat_code, 0);
        assert_eq!(canonical_public, compat_public);
        assert!(signoff::public_safety_problems(&canonical_public).is_empty());
    }

    #[test]
    fn signoff_historical_example_stays_incomplete_and_input_is_preserved() {
        let example = repo_root()
            .join("ops")
            .join("pilot-security-signoff-3773.example.json");
        let raw_before = fs::read_to_string(&example).expect("read historical example");
        let source: Value = serde_json::from_str(&raw_before).expect("parse historical example");
        let snapshot = source.clone();
        let migration = signoff::migrate_record(&source);
        assert_eq!(source, snapshot, "migration must not mutate its input");
        assert_eq!(
            migration.report.get("schema").and_then(Value::as_str),
            Some(signoff::MIGRATION_SCHEMA)
        );
        assert_eq!(
            migration.report.get("classification").and_then(Value::as_str),
            Some("restricted")
        );
        assert_eq!(
            migration.report.get("source_format").and_then(Value::as_str),
            Some("legacy-unversioned")
        );
        assert_eq!(
            migration.report.get("status").and_then(Value::as_str),
            Some("incomplete")
        );
        assert_eq!(
            migration.report.get("input_preserved").and_then(Value::as_bool),
            Some(true)
        );
        let migrated = &migration.record;
        assert_eq!(migrated.get("schema").and_then(Value::as_str), Some(signoff::SCHEMA));
        let lanes = migrated
            .get("lanes")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        assert_eq!(lanes.len(), 1);
        let first_lane = lanes[0].as_object().expect("lane object");
        assert_eq!(first_lane.get("lane").and_then(Value::as_str), Some("identity_boundaries"));
        assert_eq!(first_lane.get("status").and_then(Value::as_str), Some("missing"));
        assert_eq!(first_lane.get("expires").and_then(Value::as_str), Some("2027-01-01"));
        assert_eq!(first_lane.get("approved_by").and_then(Value::as_str), Some(""));
        assert!(first_lane.get("reviewed_at").is_none());
        let candidate = migrated
            .get("candidate")
            .and_then(Value::as_object)
            .expect("candidate object");
        assert!(candidate.get("build_id").is_none());
        assert!(candidate.get("review_owner").is_none());
        assert!(candidate.get("feature_inventory").is_none());
        assert!(candidate.get("reviewed_at").is_none());
        assert!(candidate.get("expires").is_none());
        assert_eq!(
            candidate
                .get("build_digest")
                .and_then(Value::as_str),
            Some("sha256:replace-with-candidate-digest")
        );
        assert_eq!(
            candidate.get("cohort").cloned(),
            Some(serde_json::json!({"id": "synthetic-two-organization-cohort"}))
        );
        let result = signoff::evaluate(migrated, Some(signoff_today()));
        assert_eq!(result.decision, "no_go");
        assert!(!result.errors.is_empty());
        let errors = result.errors.join(" | ");
        assert!(errors.contains("build_id"));
        assert!(errors.contains("review_owner"));
        assert!(errors.contains("feature_inventory"));
        assert!(errors.contains("cohort.max_accounts"));
        assert_eq!(
            result
                .lanes
                .iter()
                .map(|lane| lane.lane.as_str())
                .collect::<Vec<_>>(),
            signoff::lane_ids()
        );
        assert!(result.lanes.iter().all(|lane| lane.status == "missing"));

        let fixture = TempDir::new();
        let (canonical_code, _canonical_text, compat_code, _compat_text, canonical_public, compat_public) =
            run_cli_pair(&fixture, "historical", &source, "2026-12-14");
        assert_eq!(canonical_code, 1);
        assert_eq!(compat_code, 1);
        assert_eq!(canonical_public, compat_public);
        assert!(signoff::public_safety_problems(&canonical_public).is_empty());
        assert_eq!(
            canonical_public
                .get("decision")
                .and_then(|decision| decision.get("state"))
                .and_then(Value::as_str),
            Some("no_go")
        );
        assert_eq!(fs::read_to_string(&example).expect("read after"), raw_before);
    }

    #[test]
    fn signoff_migration_cli_writes_restricted_record_and_actionable_report() {
        let fixture = TempDir::new();
        let example = repo_root()
            .join("ops")
            .join("pilot-security-signoff-3773.example.json");
        let private_out = fixture.path().join("migrated.json");
        let report_out = fixture.path().join("migration-report.json");
        let mut out: Vec<u8> = Vec::new();
        let mut err: Vec<u8> = Vec::new();
        let code = signoff::run(
            &[
                "--migrate-legacy".to_string(),
                example.display().to_string(),
                "--private-out".to_string(),
                private_out.display().to_string(),
                "--migration-report".to_string(),
                report_out.display().to_string(),
                "--today".to_string(),
                "2026-12-14".to_string(),
            ],
            &mut out,
            &mut err,
        );
        assert_eq!(code, 1, "{}{}", text(&out), text(&err));
        let migrated: Value =
            serde_json::from_str(&fs::read_to_string(&private_out).expect("read migrated"))
                .expect("migrated json");
        let report: Value =
            serde_json::from_str(&fs::read_to_string(&report_out).expect("read report"))
                .expect("report json");
        assert_eq!(migrated.get("schema").and_then(Value::as_str), Some(signoff::SCHEMA));
        assert_eq!(
            report.get("schema").and_then(Value::as_str),
            Some(signoff::MIGRATION_SCHEMA)
        );
        assert_eq!(report.get("status").and_then(Value::as_str), Some("incomplete"));
        assert_eq!(report.get("input_preserved").and_then(Value::as_bool), Some(true));
        let report_errors = report
            .get("errors")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        assert!(!report_errors.is_empty());
        let normalized = report
            .get("normalized_fields")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        assert!(normalized.iter().any(|entry| {
            entry.get("from").and_then(Value::as_str) == Some("controls")
                && entry.get("to").and_then(Value::as_str) == Some("lanes")
        }));
        assert_eq!(signoff::evaluate(&migrated, Some(signoff_today())).decision, "no_go");
    }

    fn legacy_unknown_lane(record: &mut Value) {
        set_legacy_control(record, 0, "lane", Value::String("unknown_lane".to_string()));
    }

    fn legacy_duplicate_lane(record: &mut Value) {
        set_legacy_control(
            record,
            1,
            "lane",
            Value::String("identity_organization".to_string()),
        );
    }

    fn legacy_mismatched_revision(record: &mut Value) {
        set_legacy_control(record, 0, "build_digest", Value::String(signoff_other()));
    }

    fn legacy_missing_reviewer(record: &mut Value) {
        set_legacy_control(record, 0, "approved_by", Value::String(String::new()));
    }

    fn legacy_expired_evidence(record: &mut Value) {
        set_legacy_control(
            record,
            0,
            "expires_at",
            Value::String("2026-12-14".to_string()),
        );
    }

    #[test]
    fn signoff_legacy_conversion_never_promotes_bad_records_to_go() {
        let cases: Vec<(&str, fn(&mut Value), &str)> = vec![
            ("unknown lane", legacy_unknown_lane, "unknown lane"),
            ("duplicate lane", legacy_duplicate_lane, "duplicate lane"),
            (
                "mismatched revision",
                legacy_mismatched_revision,
                "build_digest does not match candidate",
            ),
            (
                "missing reviewer",
                legacy_missing_reviewer,
                "approved_by must be a non-empty string",
            ),
            (
                "expired evidence",
                legacy_expired_evidence,
                "lane evidence expired on 2026-12-14",
            ),
        ];
        for (name, mutate, expected) in cases {
            let mut legacy = legacy_complete_record();
            mutate(&mut legacy);
            let migration = signoff::migrate_record(&legacy);
            if name != "expired evidence" {
                assert_eq!(
                    migration.report.get("status").and_then(Value::as_str),
                    Some("incomplete"),
                    "{name}: {}",
                    migration.report
                );
            }
            let result = signoff::evaluate(&migration.record, Some(signoff_today()));
            assert_ne!(result.decision, "go", "{name}");
            let all_reasons = format!(
                "{} | {}",
                result.errors.join(" | "),
                result
                    .lanes
                    .iter()
                    .map(|lane| lane.reasons.join(" "))
                    .collect::<Vec<_>>()
                    .join(" | ")
            );
            if name == "mismatched revision" {
                assert!(
                    all_reasons.contains(expected)
                        || all_reasons.contains("different build digest"),
                    "{name}: {all_reasons}"
                );
            } else {
                assert!(
                    all_reasons.contains(expected),
                    "{name}: expected {expected:?} in {all_reasons}"
                );
            }
            assert_eq!(result.lanes.len(), 5);
        }
    }

    #[test]
    fn signoff_validators_reject_unknown_mixed_and_stale_records_precisely() {
        let stale = {
            let mut record = signoff_bundle();
            if let Some(map) = record.as_object_mut() {
                map.insert(
                    "schema".to_string(),
                    Value::String("generalbots.pilot.signoff/0.9".to_string()),
                );
            }
            record
        };
        let stale_errors = signoff::validate_bundle(&stale);
        assert!(stale_errors
            .iter()
            .any(|error| error.contains("stale or unsupported schema")));
        assert_eq!(signoff::evaluate(&stale, Some(signoff_today())).decision, "no_go");

        let mut mixed = signoff_bundle();
        if let Some(map) = mixed.as_object_mut() {
            map.insert("controls".to_string(), Value::Array(Vec::new()));
        }
        let mixed_errors = signoff::validate_bundle(&mixed);
        assert!(mixed_errors
            .iter()
            .any(|error| error.contains("legacy field") && error.contains("controls")));
        assert_eq!(signoff::evaluate(&mixed, Some(signoff_today())).decision, "no_go");

        let mut conflicting = signoff_bundle();
        set_lane_field(&mut conflicting, 0, "result", Value::String("fail".to_string()));
        let conflict_errors = signoff::validate_bundle(&conflicting);
        assert!(conflict_errors.iter().any(|error| {
            error.contains("mixed or conflicting aliases for status")
                && error.contains("status")
                && error.contains("result")
        }));
        assert_eq!(
            signoff::evaluate(&conflicting, Some(signoff_today())).decision,
            "no_go"
        );

        let mut legacy_words = signoff::lane_fixture("identity_boundaries", &signoff_digest(), &[]);
        if let Some(map) = legacy_words.as_object_mut() {
            map.remove("status");
            map.insert("result".to_string(), Value::String("eligible".to_string()));
        }
        let mut blend = signoff_bundle();
        if let Some(Value::Array(lanes)) = blend.get_mut("lanes") {
            if let Some(slot) = lanes.get_mut(0) {
                *slot = legacy_words;
            }
        }
        let blend_errors = signoff::validate_bundle(&blend);
        assert!(blend_errors
            .iter()
            .any(|error| error.contains("status must be pass, fail or missing")));

        let mut decision_word = signoff_bundle();
        if let Some(map) = decision_word.as_object_mut() {
            map.insert("decision".to_string(), Value::String("eligible".to_string()));
        }
        let decision_errors = signoff::validate_bundle(&decision_word);
        assert!(decision_errors
            .iter()
            .any(|error| error.contains("legacy decision vocabulary")));

        let mut missing_reviewer = signoff_bundle();
        set_candidate_field(&mut missing_reviewer, "review_owner", Value::String(String::new()));
        let reviewer_errors = signoff::validate_bundle(&missing_reviewer);
        assert!(reviewer_errors
            .iter()
            .any(|error| error.contains("review_owner must be a non-empty string")));
        assert_eq!(
            signoff::evaluate(&missing_reviewer, Some(signoff_today())).decision,
            "no_go"
        );
    }

    #[test]
    fn signoff_expiry_boundary_agrees_across_entry_points_with_fixed_clock() {
        let mut expiring = signoff_bundle();
        set_candidate_field(&mut expiring, "expires", Value::String("2026-12-15".to_string()));
        let legacy = {
            let mut value = legacy_complete_record();
            if let Some(candidate) = value.get_mut("candidate").and_then(Value::as_object_mut) {
                candidate.insert("expires".to_string(), Value::String("2026-12-15".to_string()));
            }
            value
        };
        let legacy_migrated = signoff::migrate_record(&legacy).record;
        for (date, expected_decision) in [
            ("2026-12-14", "go"),
            ("2026-12-15", "expired"),
            ("2026-12-16", "expired"),
        ] {
            let today = Date::parse(date).expect("date");
            let canonical = signoff::evaluate(&expiring, Some(today));
            let migrated = signoff::evaluate(&legacy_migrated, Some(today));
            assert_eq!(canonical.decision, expected_decision, "{date}");
            assert_eq!(migrated.decision, expected_decision, "{date}");
            assert_eq!(canonical.as_dict(), migrated.as_dict(), "{date}");
            let fixture = TempDir::new();
            let (canonical_code, _ct, compat_code, _mt, canonical_public, compat_public) =
                run_cli_pair(&fixture, &format!("expiry-{date}"), &expiring, date);
            assert_eq!(canonical_code, if expected_decision == "go" { 0 } else { 1 });
            assert_eq!(compat_code, canonical_code);
            assert_eq!(canonical_public, compat_public);
            assert_eq!(
                canonical_public
                    .get("decision")
                    .and_then(|decision| decision.get("state"))
                    .and_then(Value::as_str),
                Some(expected_decision)
            );
        }

        let mut lane_expiring = signoff_bundle();
        set_lane_field(&mut lane_expiring, 0, "expires", Value::String("2026-12-15".to_string()));
        for (date, expected_decision, expected_status) in [
            ("2026-12-14", "go", "pass"),
            ("2026-12-15", "no_go", "blocked"),
            ("2026-12-16", "no_go", "blocked"),
        ] {
            let today = Date::parse(date).expect("date");
            let result = signoff::evaluate(&lane_expiring, Some(today));
            assert_eq!(result.decision, expected_decision, "{date}");
            assert_eq!(result.lanes[0].status, expected_status, "{date}");
        }
    }

    #[test]
    fn signoff_production_evaluator_uses_current_review_date() {
        let today = current_date();
        let yesterday = civil_from_days(today.ordinal() - 1).iso();
        let tomorrow = civil_from_days(today.ordinal() + 1).iso();
        let mut expiring = signoff_bundle();
        set_candidate_field(&mut expiring, "reviewed_at", Value::String(yesterday));
        set_candidate_field(&mut expiring, "expires", Value::String(today.iso()));
        for index in 0..5 {
            set_lane_field(&mut expiring, index, "reviewed_at", Value::String(civil_from_days(today.ordinal() - 1).iso()));
            set_lane_field(&mut expiring, index, "expires", Value::String(tomorrow.clone()));
        }
        let expired = signoff::evaluate(&expiring, None);
        assert_eq!(expired.decision, "expired");

        let mut current = signoff_bundle();
        set_candidate_field(&mut current, "reviewed_at", Value::String(today.iso()));
        set_candidate_field(&mut current, "expires", Value::String(tomorrow.clone()));
        for index in 0..5 {
            set_lane_field(&mut current, index, "reviewed_at", Value::String(today.iso()));
            set_lane_field(&mut current, index, "expires", Value::String(tomorrow.clone()));
        }
        assert_eq!(signoff::evaluate(&current, None).decision, "go");
    }

    #[test]
    fn signoff_redaction_applies_to_errors_and_both_entry_points() {
        let mut error_bundle = signoff_bundle();
        set_candidate_field(
            &mut error_bundle,
            "build_id",
            Value::String("pilot@example.com /home/private/build".to_string()),
        );
        set_candidate_field(
            &mut error_bundle,
            "review_owner",
            Value::String("owner@example.com".to_string()),
        );
        set_lane_field(
            &mut error_bundle,
            0,
            "status",
            Value::String("fail".to_string()),
        );
        if let Some(Value::Array(lanes)) = error_bundle.get_mut("lanes") {
            if let Some(lane) = lanes.get_mut(0).and_then(Value::as_object_mut) {
                lane.insert(
                    "findings".to_string(),
                    Value::String(
                        "secret-acme-doc, tenant_id=doc-42, 10.0.0.7".to_string(),
                    ),
                );
                lane.insert(
                    "private_evidence_ref".to_string(),
                    Value::String("restricted://assurance/private/acme".to_string()),
                );
            }
        }
        if let Some(map) = error_bundle.as_object_mut() {
            map.insert(
                "raw_trace".to_string(),
                Value::String("secret-trace owner@example.com".to_string()),
            );
        }
        let evaluation = signoff::evaluate(&error_bundle, Some(signoff_today()));
        assert_eq!(evaluation.decision, "no_go");
        assert!(!evaluation.errors.is_empty());
        let public =
            signoff::public_report(&error_bundle, Some(&evaluation), Some(signoff_today()))
                .expect("safe error public");
        assert!(signoff::public_safety_problems(&public).is_empty());
        let rendered = serde_json::to_string(&public).expect("render public");
        for secret in [
            "pilot@example.com",
            "owner@example.com",
            "/home/private",
            "secret-acme-doc",
            "secret-trace",
            "10.0.0.7",
            "restricted://assurance/private/acme",
        ] {
            assert!(!rendered.contains(secret), "leaked {secret}");
        }
        let fixture = TempDir::new();
        let (canonical_code, _ct, compat_code, _mt, canonical_public, compat_public) =
            run_cli_pair(&fixture, "redaction-error", &error_bundle, "2026-12-14");
        assert_eq!(canonical_code, 1);
        assert_eq!(compat_code, 1);
        assert_eq!(canonical_public, compat_public);
        assert_eq!(canonical_public, public);
        assert!(signoff::public_safety_problems(&canonical_public).is_empty());
        let field_names: Vec<&str> = canonical_public
            .as_object()
            .map(|map| map.keys().map(String::as_str).collect())
            .unwrap_or_default();
        assert_eq!(field_names.len(), 7);
        assert!(!field_names.contains(&"raw_trace"));
        assert!(!field_names.contains(&"findings"));
    }

    #[test]
    fn signoff_migration_requires_legacy_required_lanes_and_fails_closed() {
        let mut legacy = legacy_complete_record();
        if let Some(map) = legacy.as_object_mut() {
            map.remove("required_lanes");
        }
        let snapshot = legacy.clone();
        let migration = signoff::migrate_record(&legacy);
        assert_eq!(legacy, snapshot, "migration must not mutate its input");
        assert_eq!(
            migration.report.get("status").and_then(Value::as_str),
            Some("incomplete")
        );
        assert!(migration
            .errors
            .iter()
            .any(|error| error.contains("required_lanes")));
        let migrated_errors = migration
            .record
            .get("migration_errors")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        assert!(migrated_errors
            .iter()
            .any(|error| error.as_str().map(|text| text.contains("required_lanes")).unwrap_or(false)));
        assert_ne!(
            signoff::evaluate(&migration.record, Some(signoff_today())).decision,
            "go"
        );

        let source = serde_json::json!(["not", "an", "object"]);
        let source_snapshot = source.clone();
        let non_object = signoff::migrate_record(&source);
        assert_eq!(source, source_snapshot);
        assert_eq!(
            non_object.report.get("source_format").and_then(Value::as_str),
            Some("not-an-object")
        );
        assert_eq!(
            non_object.report.get("same_candidate").and_then(Value::as_bool),
            Some(false)
        );
        assert_eq!(
            non_object.report.get("status").and_then(Value::as_str),
            Some("incomplete")
        );
    }

    #[test]
    fn signoff_alias_normalization_is_exact_and_conflicts_stay_incomplete() {
        assert_eq!(
            signoff::normalize_lane_id("identity_organization"),
            "identity_boundaries"
        );
        assert_eq!(
            signoff::normalize_lane_id(" identity_organization "),
            "identity_boundaries"
        );
        assert_eq!(
            signoff::normalize_lane_id(" unknown_lane "),
            " unknown_lane "
        );

        let mut legacy = legacy_complete_record();
        set_legacy_control(&mut legacy, 0, "status", Value::String("pass".to_string()));
        let migration = signoff::migrate_record(&legacy);
        assert_eq!(
            migration.report.get("status").and_then(Value::as_str),
            Some("incomplete")
        );
        assert!(migration.errors.iter().any(|error| {
            error.contains("mixed or conflicting aliases for status")
                && error.contains("status")
                && error.contains("result")
        }));
        assert_ne!(
            signoff::evaluate(&migration.record, Some(signoff_today())).decision,
            "go"
        );
    }

    #[test]
    fn signoff_migration_normalizes_supported_versioned_and_blank_aliases() {
        let mut record = signoff_bundle();
        if let Some(candidate) = record.get_mut("candidate").and_then(Value::as_object_mut) {
            if let Some(value) = candidate.remove("build_id") {
                candidate.insert("buildId".to_string(), value);
            }
            if let Some(cohort) = candidate.get_mut("cohort").and_then(Value::as_object_mut) {
                if let Some(value) = cohort.remove("max_accounts") {
                    cohort.insert("maxAccounts".to_string(), value);
                }
            }
        }
        if let Some(Value::Array(lanes)) = record.get_mut("lanes") {
            if let Some(lane) = lanes.get_mut(0).and_then(Value::as_object_mut) {
                if let Some(value) = lane.remove("status") {
                    lane.insert("result".to_string(), value);
                }
                if let Some(value) = lane.remove("expires") {
                    lane.insert("expiresAt".to_string(), value);
                }
            }
        }
        let snapshot = record.clone();
        let migration = signoff::migrate_record(&record);
        assert_eq!(record, snapshot);
        assert_eq!(
            migration.report.get("status").and_then(Value::as_str),
            Some("complete"),
            "{}",
            migration.report
        );
        assert!(migration.errors.is_empty(), "{:?}", migration.errors);
        let candidate = migration
            .record
            .get("candidate")
            .and_then(Value::as_object)
            .expect("candidate object");
        assert!(candidate.contains_key("build_id"));
        assert!(!candidate.contains_key("buildId"));
        let cohort = candidate
            .get("cohort")
            .and_then(Value::as_object)
            .expect("cohort object");
        assert!(cohort.contains_key("max_accounts"));
        assert!(!cohort.contains_key("maxAccounts"));
        let first_lane = migration
            .record
            .get("lanes")
            .and_then(Value::as_array)
            .and_then(|lanes| lanes.first())
            .and_then(Value::as_object)
            .expect("first lane");
        assert!(first_lane.contains_key("status"));
        assert!(!first_lane.contains_key("result"));
        assert!(first_lane.contains_key("expires"));
        assert!(!first_lane.contains_key("expiresAt"));
        let normalized = migration
            .report
            .get("normalized_fields")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        assert!(normalized.iter().any(|entry| {
            entry.get("from").and_then(Value::as_str) == Some("candidate.buildId")
                && entry.get("to").and_then(Value::as_str) == Some("candidate.build_id")
        }));
        assert!(normalized.iter().any(|entry| {
            entry.get("from").and_then(Value::as_str) == Some("candidate.cohort.maxAccounts")
                && entry.get("to").and_then(Value::as_str) == Some("candidate.cohort.max_accounts")
        }));
        assert!(normalized.iter().any(|entry| {
            entry.get("from").and_then(Value::as_str) == Some("lane 1.result")
                && entry.get("to").and_then(Value::as_str) == Some("lane 1.status")
        }));
        assert_eq!(
            signoff::evaluate(&migration.record, Some(signoff_today())).decision,
            "go"
        );

        let mut legacy = legacy_complete_record();
        set_legacy_control(&mut legacy, 0, "result", Value::String(String::new()));
        if let Some(controls) = legacy.get_mut("controls").and_then(Value::as_array_mut) {
            if let Some(control) = controls.get_mut(1).and_then(Value::as_object_mut) {
                control.remove("expires_at");
                control.insert("expiresAt".to_string(), Value::String(String::new()));
            }
        }
        let migration = signoff::migrate_record(&legacy);
        let lanes = migration
            .record
            .get("lanes")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        let first = lanes[0].as_object().expect("first lane");
        assert_eq!(first.get("status"), Some(&Value::String(String::new())));
        assert!(!first.contains_key("result"));
        let second = lanes[1].as_object().expect("second lane");
        assert_eq!(second.get("expires"), Some(&Value::String(String::new())));
        assert!(!second.contains_key("expiresAt"));
        assert_eq!(
            signoff::evaluate(&migration.record, Some(signoff_today())).decision,
            "no_go"
        );
    }

    #[test]
    fn signoff_validators_reject_public_risk_refs_unknown_cohort_fields_and_bad_migration_errors() {
        let mut risk_bundle = signoff_bundle();
        if let Some(map) = risk_bundle.as_object_mut() {
            map.insert(
                "residual_risks".to_string(),
                serde_json::json!([{
                    "severity": "high",
                    "scope": "synthetic export",
                    "approved_by": "Security lead",
                    "expires": "2027-01-31",
                    "private_evidence_ref": "https://example.com/evidence"
                }]),
            );
        }
        let risk_errors = signoff::validate_bundle(&risk_bundle);
        assert!(risk_errors.iter().any(|error| {
            error.contains("residual risk 1") && error.contains("restricted://")
        }));
        assert_eq!(
            signoff::evaluate(&risk_bundle, Some(signoff_today())).decision,
            "no_go"
        );

        if let Some(map) = risk_bundle.as_object_mut() {
            map.insert(
                "residual_risks".to_string(),
                serde_json::json!([{
                    "severity": "high",
                    "scope": "synthetic export",
                    "approved_by": "Security lead",
                    "expires": "2027-01-31",
                    "private_evidence_ref": "restricted://assurance/pilot/risk"
                }]),
            );
        }
        assert_eq!(
            signoff::evaluate(&risk_bundle, Some(signoff_today())).decision,
            "go"
        );

        let mut unknown_cohort = signoff_bundle();
        if let Some(candidate) = unknown_cohort
            .get_mut("candidate")
            .and_then(Value::as_object_mut)
        {
            if let Some(cohort) = candidate.get_mut("cohort").and_then(Value::as_object_mut) {
                cohort.insert(
                    "unexpected".to_string(),
                    Value::String("synthetic".to_string()),
                );
            }
        }
        let cohort_errors = signoff::validate_bundle(&unknown_cohort);
        assert!(cohort_errors
            .iter()
            .any(|error| error.contains("cohort: unexpected fields unexpected")));
        assert_eq!(
            signoff::evaluate(&unknown_cohort, Some(signoff_today())).decision,
            "no_go"
        );

        let mut bad_migration = signoff_bundle();
        if let Some(map) = bad_migration.as_object_mut() {
            map.insert(
                "migration_errors".to_string(),
                serde_json::json!([""]),
            );
        }
        let migration_errors = signoff::validate_bundle(&bad_migration);
        assert!(migration_errors
            .iter()
            .any(|error| error.contains("migration_errors[0]")));
        assert_eq!(
            signoff::evaluate(&bad_migration, Some(signoff_today())).decision,
            "no_go"
        );
    }

    #[test]
    fn signoff_residual_risk_expiry_boundary_blocks_from_expiry_day() {
        let mut bundle = signoff_bundle();
        if let Some(map) = bundle.as_object_mut() {
            map.insert(
                "residual_risks".to_string(),
                serde_json::json!([{
                    "severity": "high",
                    "scope": "synthetic export",
                    "approved_by": "Security lead",
                    "expires": "2026-12-15",
                    "private_evidence_ref": "restricted://assurance/pilot/risk"
                }]),
            );
        }
        for (date, expected_decision) in [
            ("2026-12-14", "go"),
            ("2026-12-15", "no_go"),
            ("2026-12-16", "no_go"),
        ] {
            let today = Date::parse(date).expect("date");
            assert_eq!(
                signoff::evaluate(&bundle, Some(today)).decision,
                expected_decision,
                "{date}"
            );
        }
    }

    #[test]
    fn signoff_redaction_hardens_structured_labels_schemes_paths_and_public_safety() {
        let mut bundle = signoff_bundle();
        set_candidate_field(
            &mut bundle,
            "build_id",
            serde_json::json!({"email": "secret@example.com", "tenant_id": "doc-42"}),
        );
        set_candidate_field(
            &mut bundle,
            "review_owner",
            Value::String("restricted://assurance/private/acme".to_string()),
        );
        let public = signoff::public_report(&bundle, None, Some(signoff_today()))
            .expect("safe structured public");
        let rendered = serde_json::to_string(&public).expect("render public");
        for secret in [
            "secret@example.com",
            "tenant_id",
            "doc-42",
            "restricted://assurance",
            "private/acme",
        ] {
            assert!(!rendered.contains(secret), "leaked {secret}");
        }
        assert!(signoff::public_safety_problems(&public).is_empty());

        let label = signoff::safe_label(Some(&Value::String(
            r"token=abc path=/home/private/x C:\Users\alice\secret secret@example.com file:///home/x/secret"
                .to_string(),
        )));
        assert!(!label.contains("/home/private"));
        assert!(!label.contains(r"C:\Users"));
        assert!(!label.contains("secret@example.com"));
        assert!(!label.contains("file://"));

        let mut unsafe_public =
            signoff::public_report(&signoff_bundle(), None, Some(signoff_today()))
                .expect("public");
        if let Some(map) = unsafe_public.as_object_mut() {
            map.insert(
                "untested".to_string(),
                serde_json::json!(["durable_data", "durable_data"]),
            );
        }
        assert!(signoff::public_safety_problems(&unsafe_public)
            .iter()
            .any(|problem| problem.contains("duplicate lane id")));

        let mut unsafe_public =
            signoff::public_report(&signoff_bundle(), None, Some(signoff_today()))
                .expect("public");
        if let Some(decision) = unsafe_public
            .get_mut("decision")
            .and_then(Value::as_object_mut)
        {
            decision.insert(
                "owner".to_string(),
                Value::String("tenant_id=doc-42".to_string()),
            );
        }
        assert!(signoff::public_safety_problems(&unsafe_public)
            .iter()
            .any(|problem| problem.contains("identifier assignment")));

        let mut unsafe_public =
            signoff::public_report(&signoff_bundle(), None, Some(signoff_today()))
                .expect("public");
        if let Some(decision) = unsafe_public
            .get_mut("decision")
            .and_then(Value::as_object_mut)
        {
            decision.insert(
                "owner".to_string(),
                Value::String("file:///home/private/x".to_string()),
            );
        }
        assert!(signoff::public_safety_problems(&unsafe_public)
            .iter()
            .any(|problem| problem.contains("URL in public record")));
    }
}
