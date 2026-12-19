//! Rust port of `scripts/security/*.py`.
//!
//! Subcommands mirror each Python entry script; library-only modules expose a
//! small validation/self-test surface. No Python runtime is used.

use regex::bytes::Regex as BytesRegex;
use regex::Regex;
use serde_json::{json, Map, Value};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::env;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

type R<T> = Result<T, String>;

#[path = "security_tools/cloud_epic_audit.rs"]
mod cloud_epic_audit;

static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..")
}

fn bundle_path() -> PathBuf {
    repo_root().join("botlib/src/security/advisory/data/advisories.json")
}

fn json_pretty(v: &Value) -> String {
    match serde_json::to_string_pretty(v) {
        Ok(s) => s,
        Err(_) => "null".to_string(),
    }
}

fn json_compact(v: &Value) -> String {
    match serde_json::to_string(v) {
        Ok(s) => s,
        Err(_) => "null".to_string(),
    }
}

fn json_default(v: &Value) -> String {
    match v {
        Value::Null => "null".to_string(),
        Value::Bool(b) => b.to_string(),
        Value::Number(n) => n.to_string(),
        Value::String(s) => json_compact(&Value::String(s.clone())),
        Value::Array(items) => {
            let parts: Vec<String> = items.iter().map(json_default).collect();
            format!("[{}]", parts.join(", "))
        }
        Value::Object(map) => {
            let mut keys: Vec<&String> = map.keys().collect();
            keys.sort();
            let parts: Vec<String> = keys
                .into_iter()
                .filter_map(|k| map.get(k).map(|val| format!("{}: {}", json_compact(&Value::String(k.clone())), json_default(val))))
                .collect();
            format!("{{{}}}", parts.join(", "))
        }
    }
}

fn py_repr(s: &str) -> String {
    let mut out = String::from("'");
    for c in s.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '\'' => out.push_str("\\'"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            other => out.push(other),
        }
    }
    out.push('\'');
    out
}

fn value_repr(v: &Value) -> String {
    match v {
        Value::String(s) => py_repr(s),
        other => json_compact(other),
    }
}

fn py_repr_list(items: &[String]) -> String {
    let parts: Vec<String> = items.iter().map(|s| py_repr(s)).collect();
    format!("[{}]", parts.join(", "))
}

fn is_truthy(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64().map(|f| f != 0.0).unwrap_or(false),
        Value::String(s) => !s.is_empty(),
        Value::Array(a) => !a.is_empty(),
        Value::Object(o) => !o.is_empty(),
    }
}

fn write_atomic(path: &Path, data: &[u8]) -> R<()> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
    }
    let file_name = path
        .file_name()
        .and_then(|s| s.to_str())
        .ok_or_else(|| format!("invalid path: {}", path.display()))?;
    let temp = path.with_file_name(format!("{file_name}.tmp"));
    fs::write(&temp, data).map_err(|e| e.to_string())?;
    fs::rename(&temp, path).map_err(|e| e.to_string())?;
    Ok(())
}

fn make_temp_dir(prefix: &str) -> R<PathBuf> {
    let base = env::temp_dir();
    for _ in 0..1000 {
        let n = TEMP_COUNTER.fetch_add(1, Ordering::SeqCst);
        let nanos = match SystemTime::now().duration_since(UNIX_EPOCH) {
            Ok(d) => d.as_nanos(),
            Err(_) => 0,
        };
        let dir = base.join(format!("{prefix}{}-{}-{n}", std::process::id(), nanos));
        if fs::create_dir(&dir).is_ok() {
            return Ok(dir);
        }
    }
    Err("cannot create temporary directory".to_string())
}

fn copy_dir_all(src: &Path, dst: &Path) -> R<()> {
    fs::create_dir_all(dst).map_err(|e| e.to_string())?;
    let entries = fs::read_dir(src).map_err(|e| e.to_string())?;
    for entry in entries {
        let entry = entry.map_err(|e| e.to_string())?;
        let path = entry.path();
        let target = dst.join(entry.file_name());
        if path.is_dir() {
            copy_dir_all(&path, &target)?;
        } else {
            fs::copy(&path, &target).map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// SHA-256, HMAC-SHA256, base64url, random bytes
// ---------------------------------------------------------------------------

const SHA256_K: [u32; 64] = [
    0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
    0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
    0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
    0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
    0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
    0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
    0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
    0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
];

fn sha256(data: &[u8]) -> [u8; 32] {
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a,
        0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19,
    ];
    let mut msg = data.to_vec();
    let bit_len = (data.len() as u64).wrapping_mul(8);
    msg.push(0x80);
    while msg.len() % 64 != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bit_len.to_be_bytes());
    for chunk in msg.chunks(64) {
        let mut w = [0u32; 64];
        for (i, word) in chunk.chunks(4).enumerate() {
            if i < 16 && word.len() == 4 {
                w[i] = u32::from_be_bytes([word[0], word[1], word[2], word[3]]);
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
            let t1 = hh
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(SHA256_K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let t2 = s0.wrapping_add(maj);
            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(t1);
            d = c;
            c = b;
            b = a;
            a = t1.wrapping_add(t2);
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

fn to_hex(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        out.push(HEX[(b >> 4) as usize] as char);
        out.push(HEX[(b & 0x0f) as usize] as char);
    }
    out
}

fn sha256_hex(data: &[u8]) -> String {
    to_hex(&sha256(data))
}

fn hmac_sha256(key: &[u8], data: &[u8]) -> [u8; 32] {
    let mut k = [0u8; 64];
    if key.len() > 64 {
        let h = sha256(key);
        k[..32].copy_from_slice(&h);
    } else {
        k[..key.len()].copy_from_slice(key);
    }
    let mut ipad = [0x36u8; 64];
    let mut opad = [0x5cu8; 64];
    for i in 0..64 {
        ipad[i] ^= k[i];
        opad[i] ^= k[i];
    }
    let mut inner = Vec::with_capacity(64 + data.len());
    inner.extend_from_slice(&ipad);
    inner.extend_from_slice(data);
    let ih = sha256(&inner);
    let mut outer = Vec::with_capacity(64 + 32);
    outer.extend_from_slice(&opad);
    outer.extend_from_slice(&ih);
    sha256(&outer)
}

fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (x, y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

fn b64url_encode(raw: &[u8]) -> String {
    const ALPHA: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut out = String::new();
    let mut i = 0;
    while i < raw.len() {
        let b0 = raw[i] as u32;
        let b1 = if i + 1 < raw.len() { raw[i + 1] as u32 } else { 0 };
        let b2 = if i + 2 < raw.len() { raw[i + 2] as u32 } else { 0 };
        let triple = (b0 << 16) | (b1 << 8) | b2;
        out.push(ALPHA[((triple >> 18) & 63) as usize] as char);
        out.push(ALPHA[((triple >> 12) & 63) as usize] as char);
        if i + 1 < raw.len() {
            out.push(ALPHA[((triple >> 6) & 63) as usize] as char);
        }
        if i + 2 < raw.len() {
            out.push(ALPHA[(triple & 63) as usize] as char);
        }
        i += 3;
    }
    out
}

fn b64url_decode(text: &str) -> R<Vec<u8>> {
    let bytes = text.as_bytes();
    if bytes.is_empty() {
        return Err("malformed base64url value".to_string());
    }
    let mut vals = Vec::with_capacity(bytes.len());
    for &c in bytes {
        let v = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'-' => 62,
            b'_' => 63,
            _ => return Err("malformed base64url value".to_string()),
        };
        vals.push(v);
    }
    if vals.len() % 4 == 1 {
        return Err("malformed base64url value".to_string());
    }
    let mut out = Vec::new();
    let mut buf = 0u32;
    let mut bits = 0u32;
    for v in vals {
        buf = (buf << 6) | (v as u32);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push(((buf >> bits) & 0xff) as u8);
        }
    }
    Ok(out)
}

fn random_bytes(n: usize) -> Vec<u8> {
    if let Ok(mut file) = fs::File::open("/dev/urandom") {
        let mut out = vec![0u8; n];
        if file.read_exact(&mut out).is_ok() {
            return out;
        }
    }
    let mut seed = match SystemTime::now().duration_since(UNIX_EPOCH) {
        Ok(d) => d.as_nanos() as u64 ^ ((std::process::id() as u64) << 32),
        Err(_) => 0x9e3779b97f4a7c15,
    };
    let mut out = Vec::with_capacity(n);
    for _ in 0..n {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        out.push((seed & 0xff) as u8);
    }
    out
}

// ---------------------------------------------------------------------------
// Time/date helpers
// ---------------------------------------------------------------------------

fn now_secs() -> i64 {
    match SystemTime::now().duration_since(UNIX_EPOCH) {
        Ok(d) => d.as_secs() as i64,
        Err(_) => 0,
    }
}

fn now_secs_f64() -> f64 {
    match SystemTime::now().duration_since(UNIX_EPOCH) {
        Ok(d) => d.as_secs_f64(),
        Err(_) => 0.0,
    }
}

fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719468;
    let era = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    let y = if m <= 2 { y + 1 } else { y };
    (y, m, d)
}

fn days_from_civil(y: i64, m: u32, d: u32) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mm = if m > 2 { m as i64 - 3 } else { m as i64 + 9 };
    let doy = (153 * mm + 2) / 5 + d as i64 - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + doe - 719468
}

fn today_utc() -> String {
    let days = now_secs().div_euclid(86400);
    let (y, m, d) = civil_from_days(days);
    format!("{y:04}-{m:02}-{d:02}")
}

fn now_iso_utc() -> String {
    let total = now_secs();
    let days = total.div_euclid(86400);
    let secs = total.rem_euclid(86400);
    let (y, m, d) = civil_from_days(days);
    let hh = secs / 3600;
    let mm = (secs % 3600) / 60;
    let ss = secs % 60;
    let nanos = match SystemTime::now().duration_since(UNIX_EPOCH) {
        Ok(d) => d.subsec_nanos(),
        Err(_) => 0,
    };
    let micros = nanos / 1000;
    if micros == 0 {
        format!("{y:04}-{m:02}-{d:02}T{hh:02}:{mm:02}:{ss:02}+00:00")
    } else {
        format!("{y:04}-{m:02}-{d:02}T{hh:02}:{mm:02}:{ss:02}.{micros:06}+00:00")
    }
}

fn is_leap_year(y: i64) -> bool {
    (y % 4 == 0 && y % 100 != 0) || y % 400 == 0
}

fn days_in_month(y: i64, m: u32) -> u32 {
    match m {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 => if is_leap_year(y) { 29 } else { 28 },
        _ => 0,
    }
}

fn parse_calendar_date(value: &str) -> R<(i64, u32, u32)> {
    let parts: Vec<&str> = value.split('-').collect();
    if parts.len() != 3 {
        return Err(format!("invalid advisory date: {}", py_repr(value)));
    }
    if !parts.iter().all(|p| !p.is_empty() && p.chars().all(|c| c.is_ascii_digit())) {
        return Err(format!("invalid advisory date: {}", py_repr(value)));
    }
    if parts[0].len() > 4 || parts[1].len() > 2 || parts[2].len() > 2 {
        return Err(format!("invalid advisory date: {}", py_repr(value)));
    }
    let y: i64 = parts[0].parse().map_err(|_| format!("invalid advisory date: {}", py_repr(value)))?;
    let m: u32 = parts[1].parse().map_err(|_| format!("invalid advisory date: {}", py_repr(value)))?;
    let d: u32 = parts[2].parse().map_err(|_| format!("invalid advisory date: {}", py_repr(value)))?;
    if y < 1 || y > 9999 || m < 1 || m > 12 || d < 1 || d > days_in_month(y, m) {
        return Err(format!("invalid advisory date: {}", py_repr(value)));
    }
    Ok((y, m, d))
}

fn date_iso_midnight(y: i64, m: u32, d: u32) -> String {
    format!("{y:04}-{m:02}-{d:02}T00:00:00+00:00")
}

fn date_rfc822(y: i64, m: u32, d: u32) -> String {
    const DAYS: [&str; 7] = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
    const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
    let days = days_from_civil(y, m, d);
    let wd = (days + 4).rem_euclid(7) as usize;
    let mon = MONTHS[(m.saturating_sub(1)) as usize];
    format!("{}, {d:02} {mon} {y:04} 00:00:00 +0000", DAYS[wd])
}

fn regex_matches(pattern: &str, value: &str) -> bool {
    match Regex::new(pattern) {
        Ok(re) => re.is_match(value),
        Err(_) => false,
    }
}

// ---------------------------------------------------------------------------
// advisory_source.py
// ---------------------------------------------------------------------------

fn advisory_slugify(value: &str) -> R<String> {
    if value.trim().is_empty() {
        return Err("product name is empty".to_string());
    }
    let re = Regex::new(r"[^a-z0-9]+").map_err(|e| e.to_string())?;
    let lower = value.trim().to_lowercase();
    let replaced = re.replace_all(&lower, "-");
    let slug = replaced.trim_matches('-').to_string();
    if slug.is_empty() || slug.chars().count() > 128 {
        return Err("product name cannot be represented as a slug".to_string());
    }
    Ok(slug)
}

fn advisory_load_bundle_from(path: &Path) -> R<Value> {
    let raw = fs::read_to_string(path).map_err(|e| format!("cannot read canonical bundle: {e}"))?;
    let bundle: Value = serde_json::from_str(&raw)
        .map_err(|e| format!("canonical bundle is not JSON: {e}"))?;
    let obj = bundle
        .as_object()
        .ok_or_else(|| "canonical bundle has no advisories array".to_string())?;
    let advisories = match obj.get("advisories").and_then(Value::as_array) {
        Some(list) => list.clone(),
        None => return Err("canonical bundle has no advisories array".to_string()),
    };
    for advisory in &advisories {
        let rec = match advisory.as_object() {
            Some(r) => r,
            None => return Err("advisory record is not an object".to_string()),
        };
        for field in ["id", "title", "severity", "product", "published"] {
            let valid = rec.get(field).and_then(Value::as_str).map(|s| !s.is_empty()).unwrap_or(false);
            if !valid {
                return Err(format!("advisory is missing {field}"));
            }
        }
        let product = rec.get("product").and_then(Value::as_str).unwrap_or("");
        if let Err(error) = advisory_slugify(product) {
            let id = rec.get("id").and_then(Value::as_str).unwrap_or("");
            return Err(format!("advisory {id}: {error}"));
        }
    }
    Ok(bundle)
}

fn advisory_load_bundle() -> R<Value> {
    advisory_load_bundle_from(&bundle_path())
}

fn advisory_records(bundle: &Value) -> R<&Vec<Value>> {
    bundle
        .get("advisories")
        .and_then(Value::as_array)
        .ok_or_else(|| "canonical bundle has no advisories array".to_string())
}

fn advisory_record_field<'a>(record: &'a Value, key: &str) -> R<&'a str> {
    record
        .get(key)
        .and_then(Value::as_str)
        .ok_or_else(|| format!("advisory is missing {key}"))
}

fn advisories_for_product(bundle: &Value, product_slug: Option<&str>) -> R<Vec<Value>> {
    let records = advisory_records(bundle)?;
    let mut selected: Vec<Value> = Vec::new();
    for record in records {
        if let Some(slug) = product_slug {
            let product = advisory_record_field(record, "product")?;
            if advisory_slugify(product)? != slug {
                continue;
            }
        }
        selected.push(record.clone());
    }
    selected.sort_by(|a, b| {
        let pa = a.get("published").and_then(Value::as_str).unwrap_or("");
        let pb = b.get("published").and_then(Value::as_str).unwrap_or("");
        let ia = a.get("id").and_then(Value::as_str).unwrap_or("");
        let ib = b.get("id").and_then(Value::as_str).unwrap_or("");
        pb.cmp(pa).then_with(|| ib.cmp(ia))
    });
    Ok(selected)
}

fn product_slugs(bundle: &Value) -> R<Vec<String>> {
    let mut slugs = BTreeSet::new();
    for record in advisory_records(bundle)? {
        let product = advisory_record_field(record, "product")?;
        slugs.insert(advisory_slugify(product)?);
    }
    Ok(slugs.into_iter().collect())
}

fn public_base() -> String {
    let value = env::var("GB_BULLETIN_URL").unwrap_or_else(|_| "https://generalbots.org/security".to_string());
    value.trim_end_matches('/').to_string()
}

fn advisory_source_cli(args: &[String]) -> i32 {
    let mut self_test = false;
    let mut index = 0;
    while index < args.len() {
        match args[index].as_str() {
            "--self-test" => {
                self_test = true;
                index += 1;
            }
            "slugify" => {
                match args.get(index + 1) {
                    Some(value) => match advisory_slugify(value) {
                        Ok(slug) => {
                            println!("{slug}");
                            return 0;
                        }
                        Err(e) => {
                            eprintln!("error: {e}");
                            return 1;
                        }
                    },
                    None => {
                        eprintln!("error: slugify requires a value");
                        return 2;
                    }
                }
            }
            "products" => match advisory_load_bundle() {
                Ok(bundle) => match product_slugs(&bundle) {
                    Ok(slugs) => {
                        for slug in slugs {
                            println!("{slug}");
                        }
                        return 0;
                    }
                    Err(e) => {
                        eprintln!("error: {e}");
                        return 1;
                    }
                },
                Err(e) => {
                    eprintln!("error: {e}");
                    return 1;
                }
            },
            other => {
                eprintln!("error: unrecognized argument {other}");
                return 2;
            }
        }
    }
    let result: R<String> = (|| {
        let bundle = advisory_load_bundle()?;
        let records = advisory_records(&bundle)?;
        let slugs = product_slugs(&bundle)?;
        if self_test {
            let slug = advisory_slugify("Bot Server!")?;
            if slug != "bot-server" {
                return Err("slugify normalization failed".to_string());
            }
            if advisory_slugify("   ").is_ok() || advisory_slugify("!!!").is_ok() {
                return Err("invalid product names were accepted".to_string());
            }
            let ordered = advisories_for_product(&bundle, None)?;
            if ordered.len() != records.len() {
                return Err("advisory listing lost records".to_string());
            }
            let base = public_base();
            if !base.starts_with("http") {
                return Err("public base is invalid".to_string());
            }
        }
        Ok(format!("advisory_source: OK ({} advisories, {} product(s))", records.len(), slugs.len()))
    })();
    match result {
        Ok(message) => {
            println!("{message}");
            0
        }
        Err(e) => {
            eprintln!("error: {e}");
            1
        }
    }
}

// ---------------------------------------------------------------------------
// csaf_records.py
// ---------------------------------------------------------------------------

const CSAF_VERSION: &str = "2.0";
const METADATA_VERSION: &str = "2.0";
const CATEGORY: &str = "csaf_security_advisory";
const PROVIDER_FILE: &str = "provider-metadata.json";
const CHANGES_FILE: &str = "changes.csv";
const ADVISORY_ID_PAT: &str = r"^GBSA-[0-9]{4}-[0-9]{4}$";
const CVE_PAT: &str = r"^CVE-[0-9]{4}-[0-9]{4,}$";
const PLACEHOLDER_CVE_PAT: &str = r"^CVE-[0-9]{4}-0{4,}$";

fn publisher_value() -> Value {
    json!({
        "category": "vendor",
        "name": "General Bots",
        "namespace": "https://generalbots.org",
        "contact_details": "security@generalbots.org"
    })
}

fn cwe_name(id: &str) -> &str {
    match id {
        "CWE-22" => "Improper Limitation of a Pathname to a Restricted Directory ('Path Traversal')",
        "CWE-79" => "Improper Neutralization of Input During Web Page Generation ('Cross-site Scripting')",
        "CWE-200" => "Exposure of Sensitive Information to an Unauthorized Actor",
        _ => id,
    }
}

fn v3_metric_field(short: &str) -> Option<&'static str> {
    match short {
        "AV" => Some("attackVector"),
        "AC" => Some("attackComplexity"),
        "PR" => Some("privilegesRequired"),
        "UI" => Some("userInteraction"),
        "S" => Some("scope"),
        "C" => Some("confidentialityImpact"),
        "I" => Some("integrityImpact"),
        "A" => Some("availabilityImpact"),
        _ => None,
    }
}

fn v3_metric_allowed(short: &str, suffix: &str) -> Option<&'static str> {
    match (short, suffix) {
        ("AV", "N") => Some("NETWORK"),
        ("AV", "A") => Some("ADJACENT_NETWORK"),
        ("AV", "L") => Some("LOCAL"),
        ("AV", "P") => Some("PHYSICAL"),
        ("AC", "L") => Some("LOW"),
        ("AC", "H") => Some("HIGH"),
        ("PR", "N") => Some("NONE"),
        ("PR", "L") => Some("LOW"),
        ("PR", "H") => Some("HIGH"),
        ("UI", "N") => Some("NONE"),
        ("UI", "R") => Some("REQUIRED"),
        ("S", "U") => Some("UNCHANGED"),
        ("S", "C") => Some("CHANGED"),
        ("C", "N") | ("I", "N") | ("A", "N") => Some("NONE"),
        ("C", "L") | ("I", "L") | ("A", "L") => Some("LOW"),
        ("C", "H") | ("I", "H") | ("A", "H") => Some("HIGH"),
        _ => None,
    }
}

fn scan_secrets(payload: &[u8]) -> R<Vec<String>> {
    let patterns: Vec<(&str, &str)> = vec![
        (r"-----BEGIN (?:RSA |EC |OPENSSH |DSA )?PRIVATE KEY-----", "private key block"),
        (r"\bAKIA[0-9A-Z]{16}\b", "AWS access key id"),
        (r"\bgh[pousr]_[A-Za-z0-9]{20,}\b", "GitHub token"),
        (r"\bxox[baprs]-[A-Za-z0-9-]{10,}\b", "Slack token"),
        (r#"(?i)\b(?:api[_-]?key|password|secret|authorization)\b\s*[:=]\s*["'][^"']{8,}["']"#, "credential field"),
        (r"\b(?:10|192\.168|172\.(?:1[6-9]|2[0-9]|3[01]))\.\d{1,3}\.\d{1,3}\b", "private IP"),
    ];
    let mut found = Vec::new();
    for (pattern, label) in patterns {
        let re = BytesRegex::new(pattern).map_err(|e| format!("invalid secret regex: {e}"))?;
        if re.is_match(payload) {
            found.push(label.to_string());
        }
    }
    Ok(found)
}

fn csaf_origin(base: &str) -> R<String> {
    let (scheme_raw, rest) = match base.split_once("://") {
        Some(pair) => pair,
        None => return Err(format!("bulletin base must be an http(s) URL: {}", py_repr(base))),
    };
    let scheme = scheme_raw.to_ascii_lowercase();
    if scheme != "http" && scheme != "https" {
        return Err(format!("bulletin base must be an http(s) URL: {}", py_repr(base)));
    }
    let end = rest.find(|c| c == '/' || c == '?' || c == '#').unwrap_or(rest.len());
    let netloc = &rest[..end];
    if netloc.is_empty() {
        return Err(format!("bulletin base must be an http(s) URL: {}", py_repr(base)));
    }
    Ok(format!("{scheme}://{netloc}"))
}

fn csaf_timestamp(value: &str, label: &str) -> R<String> {
    let ok = value.len() == 10
        && value.chars().enumerate().all(|(i, c)| if i == 4 || i == 7 { c == '-' } else { c.is_ascii_digit() });
    if !ok {
        return Err(format!("{label}: expected YYYY-MM-DD, got {}", py_repr(value)));
    }
    Ok(format!("{value}T00:00:00Z"))
}

fn csaf_advisory_id(record: &Value) -> R<String> {
    let value = record.get("id").and_then(Value::as_str).unwrap_or("");
    if !regex_matches(ADVISORY_ID_PAT, value) {
        return Err(format!("advisory id outside the GBSA token alphabet: {}", value_repr(record.get("id").unwrap_or(&Value::Null))));
    }
    Ok(value.to_string())
}

fn csaf_cwe(identifiers: &Value, label: &str) -> R<Value> {
    let list = match identifiers.as_array() {
        Some(items) if !items.is_empty() => items,
        _ => return Err(format!("{label}: no CWE recorded in the canonical advisory")),
    };
    let first_val = &list[0];
    let first = match first_val.as_str() {
        Some(s) if regex_matches(r"^CWE-[1-9][0-9]{0,5}$", s) => s,
        _ => return Err(format!("{label}: invalid CWE {}", value_repr(first_val))),
    };
    Ok(json!({"id": first, "name": cwe_name(first)}))
}

fn csaf_severity(score: f64) -> &'static str {
    if score == 0.0 {
        "NONE"
    } else if score < 4.0 {
        "LOW"
    } else if score < 7.0 {
        "MEDIUM"
    } else if score < 9.0 {
        "HIGH"
    } else {
        "CRITICAL"
    }
}

fn py_number_str(v: &Value) -> String {
    if let Some(f) = v.as_f64() {
        if v.is_f64() {
            let s = v.to_string();
            if s.contains('.') || s.contains('e') || s.contains('E') {
                s
            } else {
                format!("{s}.0")
            }
        } else {
            let _ = f;
            v.to_string()
        }
    } else {
        v.to_string()
    }
}

fn csaf_cvss(record: &Value, product_ids: &[String]) -> R<(Value, String)> {
    let advisory_id = csaf_advisory_id(record)?;
    let entries = match record.get("cvss") {
        Some(Value::Array(items)) if !items.is_empty() => items,
        _ => return Err(format!("{advisory_id}: no CVSS metric in the canonical advisory")),
    };
    let metric = match entries.first().and_then(Value::as_object) {
        Some(m) => m,
        None => return Err(format!("{advisory_id}: no CVSS metric in the canonical advisory")),
    };
    let version_val = metric.get("version").cloned().unwrap_or(Value::Null);
    let version = version_val.as_str().unwrap_or("");
    if version != "3.1" && version != "4.0" {
        return Err(format!("{advisory_id}: unsupported CVSS version {}", value_repr(&version_val)));
    }
    let vector_val = metric.get("vector").cloned().unwrap_or_else(|| json!(""));
    let vector = match vector_val.as_str() {
        Some(s) if s.starts_with(&format!("CVSS:{version}/")) => s,
        _ => return Err(format!("{advisory_id}: CVSS vector disagrees with version {version}")),
    };
    let score_val = metric.get("score").cloned().unwrap_or(Value::Null);
    let score = match score_val.as_f64() {
        Some(f) if !matches!(score_val, Value::Bool(_)) && (0.0..=10.0).contains(&f) => f,
        _ => {
            return Err(format!("{advisory_id}: CVSS score out of range: {}", value_repr(&score_val)));
        }
    };
    let mut value = Map::new();
    value.insert("version".to_string(), json!(version));
    value.insert("vectorString".to_string(), json!(vector));
    value.insert("baseScore".to_string(), score_val.clone());
    value.insert("baseSeverity".to_string(), json!(csaf_severity(score)));
    let key: &str;
    if version == "3.1" {
        for part in vector.split('/').skip(1) {
            let (short, suffix) = match part.split_once(':') {
                Some(pair) => pair,
                None => (part, ""),
            };
            if let Some(field) = v3_metric_field(short) {
                let allowed = v3_metric_allowed(short, suffix)
                    .ok_or_else(|| format!("{advisory_id}: invalid CVSS metric {part}"))?;
                value.insert(field.to_string(), json!(allowed));
            }
        }
        key = "cvss_v3";
    } else {
        key = "cvss_v4_0";
    }
    let metrics: Vec<&str> = vector
        .split('/')
        .skip(1)
        .filter(|part| {
            let head = part.split(':').next().unwrap_or("");
            matches!(head, "AV" | "AC" | "AT" | "PR" | "UI" | "VC" | "VI" | "VA")
        })
        .collect();
    let base_severity = value.get("baseSeverity").and_then(Value::as_str).unwrap_or("");
    let note = format!(
        "CVSS v{version} vector {vector} (base score {}, {base_severity}). Base metrics: {}.",
        py_number_str(&score_val),
        metrics.join(", ")
    );
    let mut score_obj = Map::new();
    score_obj.insert("products".to_string(), json!(product_ids));
    score_obj.insert(key.to_string(), Value::Object(value));
    Ok((Value::Object(score_obj), note))
}

fn item_display(item: &Map<String, Value>, key: &str, default: &str) -> String {
    match item.get(key) {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Null) | None => default.to_string(),
        Some(other) => other.to_string(),
    }
}

fn csaf_product_tree(record: &Value, advisory_id: &str) -> R<(Value, Vec<String>, Vec<String>)> {
    let product = record
        .get("product")
        .and_then(Value::as_str)
        .ok_or_else(|| format!("{advisory_id}: advisory is missing product"))?
        .to_string();
    let affected_versions = match record.get("affected_versions") {
        Some(Value::Array(items)) => items.clone(),
        None => Vec::new(),
        _ => return Err(format!("{advisory_id}: affected_versions is not an array")),
    };
    let mut branches: Vec<Value> = Vec::new();
    let mut affected: Vec<String> = Vec::new();
    let mut fixed: Vec<String> = Vec::new();
    for (index, item_val) in affected_versions.iter().enumerate() {
        let item = match item_val.as_object() {
            Some(obj) if obj.contains_key("introduced") || obj.contains_key("fixed") || obj.contains_key("range") => obj,
            _ => return Err(format!("{advisory_id}: affected version has no bound")),
        };
        let range_val = item.get("range").and_then(Value::as_str).filter(|s| !s.is_empty());
        let name = match range_val {
            Some(r) => r.to_string(),
            None => {
                let introduced = item_display(item, "introduced", "0");
                let fixed_val = item_display(item, "fixed", "*");
                format!(">= {introduced}, < {fixed_val}")
            }
        };
        let affected_id = format!("CSAFPID-{:04}", index + 1);
        affected.push(affected_id.clone());
        branches.push(json!({
            "category": "product_name",
            "name": product,
            "branches": [{
                "category": "product_version_range",
                "name": name,
                "product": {"name": format!("{product} {name}"), "product_id": affected_id}
            }]
        }));
    }
    if branches.is_empty() {
        return Err(format!("{advisory_id}: no affected products in the canonical advisory"));
    }
    let recommended = record
        .get("remediation")
        .and_then(Value::as_object)
        .and_then(|m| m.get("recommended_version"))
        .and_then(Value::as_str)
        .ok_or_else(|| format!("{advisory_id}: remediation recommended_version missing"))?
        .to_string();
    let fixed_id = format!("CSAFPID-{:04}", branches.len() + 1);
    branches.push(json!({
        "category": "product_name",
        "name": product,
        "branches": [{
            "category": "product_version",
            "name": recommended,
            "product": {"name": format!("{product} {recommended}"), "product_id": fixed_id}
        }]
    }));
    fixed.push(fixed_id);
    Ok((json!({"branches": branches}), affected, fixed))
}

fn csaf_cve(record: &Value, advisory_id: &str) -> R<Option<String>> {
    let value = match record.get("cve") {
        None | Some(Value::Null) => return Ok(None),
        Some(v) => v,
    };
    let text = match value.as_str() {
        Some(s) if regex_matches(CVE_PAT, s) && !regex_matches(PLACEHOLDER_CVE_PAT, s) => s,
        _ => {
            return Err(format!("{advisory_id}: invalid CVE alias {} in canonical advisory", value_repr(value)));
        }
    };
    Ok(Some(text.to_string()))
}

fn build_advisory(record: &Value, base: &str) -> R<(Value, String)> {
    let advisory_id = csaf_advisory_id(record)?;
    let published_raw = record
        .get("published")
        .and_then(Value::as_str)
        .ok_or_else(|| format!("{advisory_id}: advisory is missing published"))?;
    let published = csaf_timestamp(published_raw, &format!("{advisory_id}.published"))?;
    let updated_raw = match record.get("updated").and_then(Value::as_str) {
        Some(s) if !s.is_empty() => s,
        _ => published_raw,
    };
    let updated = csaf_timestamp(updated_raw, &format!("{advisory_id}.updated"))?;
    let revisions: Vec<Value> = match record.get("revisions") {
        Some(Value::Array(items)) if !items.is_empty() => items.clone(),
        _ => vec![json!({"date": published_raw, "summary": "Initial publication"})],
    };
    let (tree, affected, fixed) = csaf_product_tree(record, &advisory_id)?;
    let (score, cvss_note) = csaf_cvss(record, &affected)?;
    let cwe_val = record.get("cwe").cloned().unwrap_or_else(|| json!([]));
    let cwe = csaf_cwe(&cwe_val, &advisory_id)?;
    let title = record
        .get("title")
        .and_then(Value::as_str)
        .ok_or_else(|| format!("{advisory_id}: advisory is missing title"))?;
    let summary = record
        .get("summary")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .unwrap_or(title);
    let mut notes = vec![
        json!({"category": "description", "title": "Summary", "text": summary}),
        json!({"category": "details", "title": "CVSS vector", "text": cvss_note}),
    ];
    let cwe_list = cwe_val.as_array().cloned().unwrap_or_default();
    if cwe_list.len() > 1 {
        let extra: Vec<String> = cwe_list[1..]
            .iter()
            .map(|v| v.as_str().unwrap_or("").to_string())
            .collect();
        notes.push(json!({"category": "details", "title": "Additional CWEs", "text": extra.join(", ")}));
    }
    let remediation_text = record
        .get("remediation")
        .and_then(Value::as_object)
        .and_then(|m| m.get("text"))
        .and_then(Value::as_str)
        .ok_or_else(|| format!("{advisory_id}: remediation text missing"))?;
    let mut vulnerability = Map::new();
    vulnerability.insert(
        "ids".to_string(),
        json!([{"system_name": "General Bots Security Advisory", "text": advisory_id}]),
    );
    vulnerability.insert("notes".to_string(), Value::Array(notes));
    vulnerability.insert(
        "product_status".to_string(),
        json!({"known_affected": affected, "recommended": fixed}),
    );
    vulnerability.insert(
        "remediations".to_string(),
        json!([{"category": "vendor_fix", "details": remediation_text, "product_ids": affected}]),
    );
    vulnerability.insert("scores".to_string(), json!([score]));
    vulnerability.insert("cwe".to_string(), cwe);
    vulnerability.insert(
        "threats".to_string(),
        json!([{"category": "exploit_status", "details": cvss_note, "product_ids": affected}]),
    );
    if let Some(cve) = csaf_cve(record, &advisory_id)? {
        vulnerability.insert("cve".to_string(), json!(cve));
    }
    let mut references: Vec<String> = vec![format!("{base}/advisories/{advisory_id}")];
    if let Some(Value::Array(items)) = record.get("references") {
        for item in items {
            if let Some(url) = item.as_str() {
                if !references.iter().any(|u| u == url) {
                    references.push(url.to_string());
                }
            }
        }
    }
    let reference_objs: Vec<Value> = references
        .iter()
        .enumerate()
        .map(|(index, url)| {
            json!({
                "category": if index == 0 { "self" } else { "external" },
                "summary": if index == 0 { "Canonical advisory" } else { "Related reference" },
                "url": url
            })
        })
        .collect();
    let revision_history: R<Vec<Value>> = revisions
        .iter()
        .enumerate()
        .map(|(index, item)| {
            let item_obj = item.as_object().ok_or_else(|| "revision is not an object".to_string())?;
            let date = item_obj.get("date").and_then(Value::as_str).ok_or_else(|| "revision date missing".to_string())?;
            let summary = item_obj
                .get("summary")
                .and_then(Value::as_str)
                .ok_or_else(|| "revision summary missing".to_string())?;
            let revision_date = csaf_timestamp(date, &format!("{advisory_id}.revision"))?;
            Ok(json!({
                "date": revision_date,
                "number": (index + 1).to_string(),
                "summary": summary
            }))
        })
        .collect();
    let revision_history = revision_history?;
    let document = json!({
        "category": CATEGORY,
        "csaf_version": CSAF_VERSION,
        "distribution": {"tlp": {"label": "WHITE"}},
        "publisher": publisher_value(),
        "title": title,
        "references": reference_objs,
        "tracking": {
            "id": advisory_id,
            "status": "final",
            "version": revisions.len().to_string(),
            "initial_release_date": published,
            "current_release_date": updated,
            "revision_history": revision_history
        }
    });
    let advisory = json!({
        "document": document,
        "product_tree": tree,
        "vulnerabilities": [Value::Object(vulnerability)]
    });
    let year: String = published.chars().take(4).collect();
    let row = format!("{updated},{advisory_id},{year}/{advisory_id}.json");
    Ok((advisory, row))
}

fn provider_metadata(base: &str, last_updated: &str) -> R<Value> {
    let origin = csaf_origin(base)?;
    Ok(json!({
        "canonical_url": format!("{origin}/.well-known/csaf/provider-metadata.json"),
        "last_updated": last_updated,
        "list_on_CSAF_aggregators": true,
        "mirror_on_CSAF_aggregators": true,
        "metadata_version": METADATA_VERSION,
        "publisher": publisher_value(),
        "role": "csaf_provider",
        "distributions": [{"directory_url": format!("{}/csaf/", base.trim_end_matches('/'))}]
    }))
}

fn json_encode(document: &Value) -> Vec<u8> {
    format!("{}\n", json_pretty(document)).into_bytes()
}

fn csaf_feed_files(bundle: &Value, base: &str) -> R<BTreeMap<String, Vec<u8>>> {
    let mut records = advisory_records(bundle)?.clone();
    if records.is_empty() {
        return Err("canonical bundle has no advisories".to_string());
    }
    records.sort_by(|a, b| {
        let ia = a.get("id").and_then(Value::as_str).unwrap_or("");
        let ib = b.get("id").and_then(Value::as_str).unwrap_or("");
        ia.cmp(ib)
    });
    let mut documents: Vec<(String, Value)> = Vec::new();
    let mut rows: Vec<String> = Vec::new();
    for record in &records {
        let (advisory, row) = build_advisory(record, base)?;
        let id = record.get("id").and_then(Value::as_str).unwrap_or("");
        let published = record.get("published").and_then(Value::as_str).unwrap_or("");
        let year: String = published.chars().take(4).collect();
        documents.push((format!("{year}/{id}.json"), advisory));
        rows.push(row);
    }
    let mut latest = String::new();
    for row in &rows {
        let date_part = row.split(',').next().unwrap_or("");
        if date_part > latest.as_str() {
            latest = date_part.to_string();
        }
    }
    let mut files: BTreeMap<String, Vec<u8>> = BTreeMap::new();
    let metadata = provider_metadata(base, &latest)?;
    files.insert(PROVIDER_FILE.to_string(), json_encode(&metadata));
    for (name, document) in &documents {
        files.insert(name.clone(), json_encode(document));
    }
    let mut sorted_rows = rows.clone();
    sorted_rows.sort();
    let mut changes = String::from("date,id,path\n");
    changes.push_str(&sorted_rows.join("\n"));
    changes.push('\n');
    files.insert(CHANGES_FILE.to_string(), changes.into_bytes());
    for (name, payload) in &files {
        if name.ends_with(".json") {
            if let Err(error) = serde_json::from_slice::<Value>(payload) {
                return Err(format!("{name}: generated JSON is invalid: {error}"));
            }
        }
        let secrets = scan_secrets(payload)?;
        if !secrets.is_empty() {
            return Err(format!("{name}: generated file contains {}", secrets.join(", ")));
        }
    }
    Ok(files)
}

fn csaf_generate(feed_dir: &Path, bundle: &Value, base: &str) -> R<Vec<String>> {
    let files = csaf_feed_files(bundle, base)?;
    let expected: BTreeSet<String> = files.keys().cloned().collect();
    fs::create_dir_all(feed_dir).map_err(|e| e.to_string())?;
    let mut entries: Vec<PathBuf> = Vec::new();
    for entry in fs::read_dir(feed_dir).map_err(|e| e.to_string())? {
        entries.push(entry.map_err(|e| e.to_string())?.path());
    }
    entries.sort_by(|a, b| a.to_string_lossy().cmp(&b.to_string_lossy()));
    for directory in entries {
        if !directory.is_dir() {
            continue;
        }
        let dir_name = match directory.file_name().and_then(|s| s.to_str()) {
            Some(n) => n.to_string(),
            None => continue,
        };
        if dir_name.len() != 4 || !dir_name.chars().all(|c| c.is_ascii_digit()) {
            continue;
        }
        let mut children: Vec<PathBuf> = Vec::new();
        if let Ok(iter) = fs::read_dir(&directory) {
            for child in iter.flatten() {
                children.push(child.path());
            }
        }
        children.sort_by(|a, b| a.to_string_lossy().cmp(&b.to_string_lossy()));
        for path in children {
            let name = match path.file_name().and_then(|s| s.to_str()) {
                Some(n) => n,
                None => continue,
            };
            if !name.ends_with(".json") {
                continue;
            }
            let relative = format!("{dir_name}/{name}");
            if !expected.contains(&relative) {
                fs::remove_file(&path).map_err(|e| e.to_string())?;
            }
        }
    }
    for (name, payload) in &files {
        write_atomic(&feed_dir.join(name), payload)?;
    }
    Ok(files.keys().cloned().collect())
}

fn csaf_read_json(payload: &[u8], label: &str) -> R<Value> {
    let document: Value = serde_json::from_slice(payload)
        .map_err(|e| format!("{label}: invalid JSON: {e}"))?;
    if !document.is_object() {
        return Err(format!("{label}: expected a JSON object"));
    }
    Ok(document)
}

fn parse_csv_rows(text: &str) -> (Vec<String>, Vec<BTreeMap<String, String>>) {
    let mut lines = text.lines();
    let header_line = lines.next().unwrap_or("");
    let headers: Vec<String> = parse_csv_line(header_line);
    let mut rows = Vec::new();
    for line in lines {
        if line.is_empty() {
            continue;
        }
        let fields = parse_csv_line(line);
        let mut row = BTreeMap::new();
        for (i, header) in headers.iter().enumerate() {
            row.insert(header.clone(), fields.get(i).cloned().unwrap_or_default());
        }
        rows.push(row);
    }
    (headers, rows)
}

fn parse_csv_line(line: &str) -> Vec<String> {
    let mut fields = Vec::new();
    let mut current = String::new();
    let mut in_quotes = false;
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        if in_quotes {
            if c == '"' {
                if chars.peek() == Some(&'"') {
                    chars.next();
                    current.push('"');
                } else {
                    in_quotes = false;
                }
            } else {
                current.push(c);
            }
        } else if c == '"' {
            in_quotes = true;
        } else if c == ',' {
            fields.push(std::mem::take(&mut current));
        } else {
            current.push(c);
        }
    }
    fields.push(current);
    fields
}

fn csaf_check_structure(files: &BTreeMap<String, Vec<u8>>, bundle: &Value) -> R<Vec<String>> {
    let mut errors: Vec<String> = Vec::new();
    let provider_payload = files
        .get(PROVIDER_FILE)
        .ok_or_else(|| format!("{PROVIDER_FILE}: missing"))?;
    let meta = csaf_read_json(provider_payload, PROVIDER_FILE)?;
    let meta_obj = meta.as_object().cloned().unwrap_or_default();
    let required = [
        "canonical_url",
        "last_updated",
        "list_on_CSAF_aggregators",
        "mirror_on_CSAF_aggregators",
        "metadata_version",
        "publisher",
        "role",
        "distributions",
    ];
    for key in required {
        if !meta_obj.contains_key(key) {
            errors.push(format!("{PROVIDER_FILE}: missing {key}"));
        }
    }
    if meta_obj.get("metadata_version").and_then(Value::as_str) != Some(METADATA_VERSION) {
        errors.push(format!("{PROVIDER_FILE}: metadata_version is not {METADATA_VERSION}"));
    }
    let canonical_url = meta_obj.get("canonical_url").map(|v| v.as_str().map(|s| s.to_string()).unwrap_or_else(|| v.to_string())).unwrap_or_default();
    if !canonical_url.ends_with("/.well-known/csaf/provider-metadata.json") {
        errors.push(format!("{PROVIDER_FILE}: canonical_url is not the well-known URL"));
    }
    if meta_obj.get("role").and_then(Value::as_str) != Some("csaf_provider") {
        errors.push(format!("{PROVIDER_FILE}: role must be csaf_provider"));
    }
    let distributions_ok = match meta_obj.get("distributions").and_then(Value::as_array) {
        Some(items) => items.iter().any(|item| {
            item.as_object()
                .and_then(|m| m.get("directory_url"))
                .map(is_truthy)
                .unwrap_or(false)
        }),
        None => false,
    };
    if !distributions_ok {
        errors.push(format!("{PROVIDER_FILE}: no directory_url distribution pointer"));
    }

    let changes_payload = files.get(CHANGES_FILE).cloned().unwrap_or_default();
    let changes_text = String::from_utf8_lossy(&changes_payload).to_string();
    let (_, rows) = parse_csv_rows(&changes_text);
    let mut canonical_ids: Vec<String> = Vec::new();
    for record in advisory_records(bundle)? {
        if let Some(id) = record.get("id").and_then(Value::as_str) {
            canonical_ids.push(id.to_string());
        }
    }
    canonical_ids.sort();
    let mut row_ids: Vec<String> = rows
        .iter()
        .map(|row| row.get("id").cloned().unwrap_or_default())
        .collect();
    row_ids.sort();
    if row_ids != canonical_ids {
        errors.push(format!("{CHANGES_FILE}: ids differ from the canonical advisory set"));
    }
    for row in &rows {
        let date = row.get("date").cloned().unwrap_or_default();
        let path = row.get("path").cloned().unwrap_or_default();
        if date.is_empty() || path.is_empty() {
            errors.push(format!("{CHANGES_FILE}: row has no date or path"));
        }
    }

    for (name, payload) in files {
        if !name.ends_with(".json") || name == PROVIDER_FILE {
            continue;
        }
        let doc = csaf_read_json(payload, name)?;
        let document = doc.get("document").and_then(Value::as_object);
        let tracking = document
            .and_then(|d| d.get("tracking"))
            .and_then(Value::as_object);
        for key in ["id", "status", "version", "initial_release_date", "current_release_date", "revision_history"] {
            let present = tracking.map(|t| t.contains_key(key)).unwrap_or(false);
            if !present {
                errors.push(format!("{name}: document.tracking.{key} missing"));
            }
        }
        let tracking_id = tracking.and_then(|t| t.get("id")).and_then(Value::as_str).unwrap_or("");
        if !canonical_ids.iter().any(|id| id == tracking_id) {
            errors.push(format!("{name}: tracking.id is not a canonical advisory id"));
        }
        if document.and_then(|d| d.get("csaf_version")).and_then(Value::as_str) != Some(CSAF_VERSION) {
            errors.push(format!("{name}: csaf_version is not {CSAF_VERSION}"));
        }
        if document.and_then(|d| d.get("category")).and_then(Value::as_str) != Some(CATEGORY) {
            errors.push(format!("{name}: document.category is not {CATEGORY}"));
        }
        let branches = doc
            .get("product_tree")
            .and_then(|p| p.get("branches"))
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        let has_branches = branches.iter().any(|branch| {
            branch
                .as_object()
                .and_then(|b| b.get("branches"))
                .map(is_truthy)
                .unwrap_or(false)
        });
        if !has_branches {
            errors.push(format!("{name}: no affected product version ranges"));
        }
        let vulnerabilities = doc
            .get("vulnerabilities")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        if vulnerabilities.is_empty() {
            errors.push(format!("{name}: no vulnerabilities"));
            continue;
        }
        for vulnerability in &vulnerabilities {
            let vobj = match vulnerability.as_object() {
                Some(v) => v,
                None => continue,
            };
            if let Some(cve_val) = vobj.get("cve") {
                let ok = cve_val.as_str().map(|s| regex_matches(CVE_PAT, s)).unwrap_or(false);
                if !ok {
                    errors.push(format!("{name}: invented/invalid CVE {}", value_repr(cve_val)));
                }
            }
            let scores = vobj.get("scores").and_then(Value::as_array).cloned().unwrap_or_default();
            let has_score = scores.iter().any(|score| {
                score
                    .as_object()
                    .map(|s| s.contains_key("cvss_v3") || s.contains_key("cvss_v4_0"))
                    .unwrap_or(false)
            });
            if !has_score {
                errors.push(format!("{name}: no CVSS v3.1/v4.0 score"));
            }
            let all_products = scores.iter().all(|score| {
                score
                    .as_object()
                    .and_then(|s| s.get("products"))
                    .map(is_truthy)
                    .unwrap_or(false)
            });
            if !all_products {
                errors.push(format!("{name}: score has no products"));
            }
            if !vobj.get("cwe").map(is_truthy).unwrap_or(false) {
                errors.push(format!("{name}: no CWE"));
            }
            if !vobj.get("remediations").map(is_truthy).unwrap_or(false) {
                errors.push(format!("{name}: no remediation"));
            }
            let threats = vobj.get("threats").and_then(Value::as_array).cloned().unwrap_or_default();
            let has_exploit = threats.iter().any(|threat| {
                threat
                    .as_object()
                    .and_then(|t| t.get("category"))
                    .and_then(Value::as_str)
                    == Some("exploit_status")
            });
            if !has_exploit {
                errors.push(format!("{name}: no exploitability assessment"));
            }
        }
        for secret in scan_secrets(payload)? {
            errors.push(format!("{name}: generated file contains {secret}"));
        }
    }
    Ok(errors)
}

fn csaf_check(feed_dir: &Path, bundle: &Value, base: &str) -> Vec<String> {
    let files = match csaf_feed_files(bundle, base) {
        Ok(f) => f,
        Err(error) => return vec![format!("generator: {error}")],
    };
    let mut errors = match csaf_check_structure(&files, bundle) {
        Ok(e) => e,
        Err(error) => return vec![format!("generator: {error}")],
    };
    for (name, payload) in &files {
        let path = feed_dir.join(name);
        if !path.is_file() {
            errors.push(format!("{name}: missing (run csaf_sync.py generate)"));
        } else {
            match fs::read(&path) {
                Ok(on_disk) => {
                    if &on_disk != payload {
                        errors.push(format!("{name}: stale or hand-edited (regenerate from the canonical bundle)"));
                    }
                }
                Err(error) => errors.push(format!("{name}: cannot read: {error}")),
            }
        }
    }
    if feed_dir.is_dir() {
        let mut entries: Vec<PathBuf> = match fs::read_dir(feed_dir) {
            Ok(iter) => iter.flatten().map(|e| e.path()).collect(),
            Err(_) => Vec::new(),
        };
        entries.sort_by(|a, b| a.to_string_lossy().cmp(&b.to_string_lossy()));
        for directory in entries {
            if !directory.is_dir() {
                continue;
            }
            let name = match directory.file_name().and_then(|s| s.to_str()) {
                Some(n) => n.to_string(),
                None => continue,
            };
            if !name.chars().all(|c| c.is_ascii_digit()) || name.is_empty() {
                continue;
            }
            let mut children: Vec<PathBuf> = match fs::read_dir(&directory) {
                Ok(iter) => iter.flatten().map(|e| e.path()).collect(),
                Err(_) => Vec::new(),
            };
            children.sort_by(|a, b| a.to_string_lossy().cmp(&b.to_string_lossy()));
            for path in children {
                let child_name = match path.file_name().and_then(|s| s.to_str()) {
                    Some(n) => n,
                    None => continue,
                };
                if !child_name.ends_with(".json") {
                    continue;
                }
                let relative = format!("{name}/{child_name}");
                if !files.contains_key(&relative) {
                    errors.push(format!("{relative}: stale advisory not in canonical bundle"));
                }
            }
        }
    }
    errors
}

fn csaf_self_test() -> i32 {
    let temp = match make_temp_dir("gb-csaf-") {
        Ok(p) => p,
        Err(error) => {
            eprintln!("csaf_sync self-test FAILED: {error}");
            return 1;
        }
    };
    let result: R<usize> = (|| {
        let bundle = advisory_load_bundle()?;
        let base = public_base();
        let feed = temp.join("csaf");
        let names = csaf_generate(&feed, &bundle, &base)?;
        if names.is_empty() {
            return Err("generate produced no artifacts".to_string());
        }
        let errors = csaf_check(&feed, &bundle, &base);
        if !errors.is_empty() {
            return Err(format!("clean tree failed check: {}", errors.join("; ")));
        }
        let first_name = names.first().ok_or_else(|| "generate produced no artifacts".to_string())?.clone();
        let first = fs::read(feed.join(&first_name)).map_err(|e| e.to_string())?;
        csaf_generate(&feed, &bundle, &base)?;
        let second = fs::read(feed.join(&first_name)).map_err(|e| e.to_string())?;
        if first != second {
            return Err("generation is not deterministic".to_string());
        }
        let advisory = names
            .iter()
            .find(|n| n.ends_with(".json") && n.as_str() != PROVIDER_FILE)
            .cloned()
            .ok_or_else(|| "no advisory artifact generated".to_string())?;
        let path = feed.join(&advisory);
        let raw = fs::read(&path).map_err(|e| e.to_string())?;
        let mut tampered = csaf_read_json(&raw, &advisory)?;
        if let Some(vulns) = tampered.get_mut("vulnerabilities").and_then(Value::as_array_mut) {
            if let Some(first_vuln) = vulns.first_mut() {
                if let Some(obj) = first_vuln.as_object_mut() {
                    obj.insert("cve".to_string(), json!("CVE-2026-0000"));
                }
            }
        }
        fs::write(&path, format!("{}\n", json_pretty(&tampered))).map_err(|e| e.to_string())?;
        if csaf_check(&feed, &bundle, &base).is_empty() {
            return Err("invented CVE placeholder was not detected".to_string());
        }
        csaf_generate(&feed, &bundle, &base)?;
        fs::remove_file(&path).map_err(|e| e.to_string())?;
        if csaf_check(&feed, &bundle, &base).is_empty() {
            return Err("missing advisory was not detected".to_string());
        }
        csaf_generate(&feed, &bundle, &base)?;
        let changes = feed.join(CHANGES_FILE);
        let mut changes_text = fs::read_to_string(&changes).map_err(|e| e.to_string())?;
        changes_text.push_str("2026-01-01,GBFAKE,x.json\n");
        fs::write(&changes, changes_text).map_err(|e| e.to_string())?;
        if csaf_check(&feed, &bundle, &base).is_empty() {
            return Err("stale changes.csv row was not detected".to_string());
        }
        Ok(names.len())
    })();
    let _ = fs::remove_dir_all(&temp);
    match result {
        Ok(count) => {
            println!("csaf_sync self-test: ok ({count} artifacts, parity + fail-closed verified)");
            0
        }
        Err(error) => {
            eprintln!("csaf_sync self-test FAILED: {error}");
            1
        }
    }
}

fn usage_error(program: &str, message: &str) -> i32 {
    eprintln!("usage: security-tools {program} ...");
    eprintln!("error: {message}");
    2
}

fn csaf_sync_cli(args: &[String]) -> i32 {
    let mut command: Option<String> = None;
    let mut feed_dir = repo_root().join("security/csaf");
    let mut base = public_base();
    let mut self_test = false;
    let mut index = 0;
    while index < args.len() {
        let arg = &args[index];
        if arg == "--self-test" {
            self_test = true;
            index += 1;
        } else if arg == "--feed-dir" {
            index += 1;
            match args.get(index) {
                Some(value) => feed_dir = PathBuf::from(value.as_str()),
                None => return usage_error("csaf-sync", "--feed-dir expected one argument"),
            }
            index += 1;
        } else if let Some(value) = arg.strip_prefix("--feed-dir=") {
            feed_dir = PathBuf::from(value);
            index += 1;
        } else if arg == "--base" {
            index += 1;
            match args.get(index) {
                Some(value) => base = value.clone(),
                None => return usage_error("csaf-sync", "--base expected one argument"),
            }
            index += 1;
        } else if let Some(value) = arg.strip_prefix("--base=") {
            base = value.to_string();
            index += 1;
        } else if arg.starts_with('-') {
            return usage_error("csaf-sync", &format!("unrecognized arguments: {arg}"));
        } else if command.is_none() {
            command = Some(arg.clone());
            index += 1;
        } else {
            return usage_error("csaf-sync", &format!("unrecognized arguments: {arg}"));
        }
    }
    if let Some(cmd) = &command {
        if cmd.as_str() != "generate" && cmd.as_str() != "check" {
            return usage_error("csaf-sync", &format!("argument command: invalid choice: {cmd}"));
        }
    }
    if self_test {
        return csaf_self_test();
    }
    let cmd = match command {
        Some(c) => c,
        None => return usage_error("csaf-sync", "a command (or --self-test) is required"),
    };
    let result: R<i32> = (|| {
        let bundle = advisory_load_bundle()?;
        if cmd == "generate" {
            let names = csaf_generate(&feed_dir, &bundle, &base)?;
            println!("generated {} CSAF artifacts in {}", names.len(), feed_dir.display());
            return Ok(0);
        }
        let errors = csaf_check(&feed_dir, &bundle, &base);
        for error in &errors {
            eprintln!("FAIL: {error}");
        }
        if !errors.is_empty() {
            return Ok(1);
        }
        println!("check: ok (provider metadata, advisories, changes.csv, no invented CVE/secrets)");
        Ok(0)
    })();
    match result {
        Ok(code) => code,
        Err(error) => {
            eprintln!("error: {error}");
            1
        }
    }
}

// ---------------------------------------------------------------------------
// validate_csaf.py
// ---------------------------------------------------------------------------

fn validate_csaf_cli(_args: &[String]) -> i32 {
    let result: R<Vec<String>> = (|| {
        let feed = repo_root().join("security/csaf");
        let bundle = advisory_load_bundle()?;
        let base = public_base();
        Ok(csaf_check(&feed, &bundle, &base))
    })();
    match result {
        Ok(errors) => {
            for error in &errors {
                println!("{error}");
            }
            println!(
                "validate_csaf: {} — {} error(s)",
                if errors.is_empty() { "OK" } else { "FAIL" },
                errors.len()
            );
            if errors.is_empty() { 0 } else { 1 }
        }
        Err(error) => {
            eprintln!("error: {error}");
            1
        }
    }
}

// ---------------------------------------------------------------------------
// cve_json5.py
// ---------------------------------------------------------------------------

enum J {
    Str(String),
    Arr(Vec<J>),
    Obj(Vec<(&'static str, J)>),
}

fn j_pretty(v: &J, indent: usize, out: &mut String) {
    let pad = "  ".repeat(indent);
    match v {
        J::Str(s) => match serde_json::to_string(s) {
            Ok(quoted) => out.push_str(&quoted),
            Err(_) => out.push_str("\"\""),
        },
        J::Arr(items) => {
            if items.is_empty() {
                out.push_str("[]");
                return;
            }
            out.push_str("[\n");
            for (i, item) in items.iter().enumerate() {
                out.push_str(&"  ".repeat(indent + 1));
                j_pretty(item, indent + 1, out);
                if i + 1 < items.len() {
                    out.push(',');
                }
                out.push('\n');
            }
            out.push_str(&pad);
            out.push(']');
        }
        J::Obj(entries) => {
            if entries.is_empty() {
                out.push_str("{}");
                return;
            }
            out.push_str("{\n");
            for (i, (key, val)) in entries.iter().enumerate() {
                out.push_str(&"  ".repeat(indent + 1));
                match serde_json::to_string(key) {
                    Ok(q) => out.push_str(&q),
                    Err(_) => out.push_str("\"\""),
                }
                out.push_str(": ");
                j_pretty(val, indent + 1, out);
                if i + 1 < entries.len() {
                    out.push(',');
                }
                out.push('\n');
            }
            out.push_str(&pad);
            out.push('}');
        }
    }
}

fn cve_front_matter(path: &Path) -> R<BTreeMap<String, String>> {
    let text = fs::read_to_string(path).map_err(|e| e.to_string())?;
    if !text.starts_with("---") {
        return Err("advisory has no front matter".to_string());
    }
    let mut parts = text.splitn(3, "---");
    let _ = parts.next();
    let body = parts.next().unwrap_or("");
    let re = Regex::new(r"^([a-z_]+):\s*(.+)$").map_err(|e| e.to_string())?;
    let mut values = BTreeMap::new();
    for line in body.lines() {
        if let Some(caps) = re.captures(line) {
            let key = caps.get(1).map(|m| m.as_str()).unwrap_or("").to_string();
            let raw = caps.get(2).map(|m| m.as_str()).unwrap_or("");
            let value = raw.trim().trim_matches('"').to_string();
            values.insert(key, value);
        }
    }
    Ok(values)
}

fn cve_json5_cli(args: &[String]) -> i32 {
    if args.len() != 1 {
        println!("usage: cve_json5.py <advisory.md>");
        return 2;
    }
    let result: R<String> = (|| {
        let values = cve_front_matter(Path::new(args[0].as_str()))?;
        let required = ["id", "title", "summary", "affected_versions", "fixed_versions", "cwe", "revision_history", "author"];
        let missing: Vec<&str> = required.iter().copied().filter(|k| !values.contains_key(*k)).collect();
        if !missing.is_empty() {
            return Err(format!("missing required front matter: {}", missing.join(", ")));
        }
        let get = |key: &str| values.get(key).cloned().unwrap_or_default();
        let cve_id = values.get("cve").cloned().unwrap_or_else(|| "CVE-2026-0000".to_string());
        let doc = J::Obj(vec![
            ("format", J::Str("MITRE CVE 5.0".to_string())),
            ("dataVersion", J::Str("5.0".to_string())),
            ("cveMetadata", J::Obj(vec![
                ("cveId", J::Str(cve_id)),
                ("state", J::Str("PUBLIC".to_string())),
            ])),
            ("containers", J::Obj(vec![
                ("cna", J::Obj(vec![
                    ("title", J::Str(get("title"))),
                    ("descriptions", J::Arr(vec![J::Obj(vec![
                        ("lang", J::Str("en".to_string())),
                        ("value", J::Str(get("summary"))),
                    ])])),
                    ("affected", J::Arr(vec![J::Obj(vec![
                        ("vendor", J::Str("General Bots".to_string())),
                        ("product", J::Str("General Bots".to_string())),
                        ("versions", J::Arr(vec![J::Obj(vec![
                            ("version", J::Str(get("affected_versions"))),
                            ("status", J::Str("affected".to_string())),
                        ])])),
                    ])])),
                    ("problemTypes", J::Arr(vec![J::Obj(vec![
                        ("descriptions", J::Arr(vec![J::Obj(vec![
                            ("cweId", J::Str(get("cwe"))),
                            ("lang", J::Str("en".to_string())),
                            ("description", J::Str(get("cwe"))),
                        ])])),
                    ])])),
                    ("references", J::Arr(Vec::new())),
                    ("providerMetadata", J::Obj(vec![
                        ("orgId", J::Str("generalbots".to_string())),
                        ("shortName", J::Str("General Bots".to_string())),
                    ])),
                ])),
            ])),
        ]);
        let mut out = String::new();
        j_pretty(&doc, 0, &mut out);
        Ok(out)
    })();
    match result {
        Ok(output) => {
            println!("{output}");
            0
        }
        Err(error) => {
            println!("cve_json5: FAIL — {error}");
            1
        }
    }
}

// ---------------------------------------------------------------------------
// gen_feeds.py
// ---------------------------------------------------------------------------

const FEED_LIMIT: usize = 100;
const TITLE_MAX: usize = 256;
const SUMMARY_MAX: usize = 4096;

fn xml_escape_text(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

fn xml_escape_attr(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\r', "&#13;")
        .replace('\n', "&#10;")
        .replace('\t', "&#09;")
}

fn feed_clamp(value: &str, limit: usize) -> R<String> {
    let text = value.trim();
    if text.is_empty() {
        return Err("empty feed text".to_string());
    }
    let chars: Vec<char> = text.chars().collect();
    if chars.len() <= limit {
        Ok(text.to_string())
    } else {
        let take = limit.saturating_sub(1);
        let mut out: String = chars.into_iter().take(take).collect();
        out.push('…');
        Ok(out)
    }
}

fn feed_advisory_url(base: &str, advisory_id: &str) -> R<String> {
    let stripped: String = advisory_id.chars().filter(|c| *c != '-').collect();
    if stripped.is_empty()
        || !stripped
            .chars()
            .all(|c| c.is_alphanumeric())
    {
        return Err(format!("unsafe advisory id: {}", py_repr(advisory_id)));
    }
    Ok(format!("{base}/advisories/{advisory_id}"))
}

fn feed_updated(records: &[Value]) -> R<(i64, u32, u32)> {
    let mut best: Option<(i64, u32, u32)> = None;
    let consider = |ymd: (i64, u32, u32), best: &mut Option<(i64, u32, u32)>| {
        let score = days_from_civil(ymd.0, ymd.1, ymd.2);
        let replace = match best {
            Some(b) => score > days_from_civil(b.0, b.1, b.2),
            None => true,
        };
        if replace {
            *best = Some(ymd);
        }
    };
    for record in records {
        let published = record
            .get("published")
            .and_then(Value::as_str)
            .ok_or_else(|| "invalid advisory date: None".to_string())?;
        consider(parse_calendar_date(published)?, &mut best);
        if let Some(updated) = record.get("updated").and_then(Value::as_str).filter(|s| !s.is_empty()) {
            consider(parse_calendar_date(updated)?, &mut best);
        }
    }
    Ok(match best {
        Some(value) => value,
        None => (2026, 1, 1),
    })
}

fn record_str<'a>(record: &'a Value, key: &str) -> R<&'a str> {
    record
        .get(key)
        .and_then(Value::as_str)
        .ok_or_else(|| format!("advisory is missing {key}"))
}

fn build_atom(records: &[Value], base: &str, product_slug: Option<&str>) -> R<Vec<u8>> {
    let name = match product_slug {
        None => "All advisories".to_string(),
        Some(slug) => format!("Advisories for {slug}"),
    };
    let slug_token = product_slug.unwrap_or("all");
    let feed_id = format!("tag:generalbots.org,2026:security/feeds/{slug_token}.atom");
    let self_url = match product_slug {
        Some(slug) => format!("{base}/feeds/product-{slug}.atom"),
        None => format!("{base}/feeds/advisories.atom"),
    };
    let updated = feed_updated(records)?;
    let updated_iso = date_iso_midnight(updated.0, updated.1, updated.2);
    let mut out = String::from("<?xml version='1.0' encoding='utf-8'?>\n");
    out.push_str("<feed xmlns=\"http://www.w3.org/2005/Atom\">");
    out.push_str(&format!("<id>{}</id>", xml_escape_text(&feed_id)));
    out.push_str(&format!("<title>{}</title>", xml_escape_text(&feed_clamp(&name, TITLE_MAX)?)));
    out.push_str(&format!("<updated>{updated_iso}</updated>"));
    out.push_str("<author><name>General Bots Security</name></author>");
    out.push_str(&format!(
        "<link rel=\"self\" href=\"{}\" />",
        xml_escape_attr(&self_url)
    ));
    out.push_str(&format!(
        "<link rel=\"alternate\" href=\"{}\" />",
        xml_escape_attr(base)
    ));
    for record in records.iter().take(FEED_LIMIT) {
        let id = record_str(record, "id")?;
        let title = record_str(record, "title")?;
        let severity = record_str(record, "severity")?;
        let product = record_str(record, "product")?;
        let published_raw = record_str(record, "published")?;
        let url = feed_advisory_url(base, id)?;
        let published = parse_calendar_date(published_raw)?;
        let published_iso = date_iso_midnight(published.0, published.1, published.2);
        let updated_iso = match record.get("updated").and_then(Value::as_str).filter(|s| !s.is_empty()) {
            Some(value) => {
                let parsed = parse_calendar_date(value)?;
                date_iso_midnight(parsed.0, parsed.1, parsed.2)
            }
            None => published_iso.clone(),
        };
        let summary = record
            .get("summary")
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
            .unwrap_or(title);
        out.push_str("<entry>");
        out.push_str(&format!(
            "<id>{}</id>",
            xml_escape_text(&format!("tag:generalbots.org,2026:advisory/{id}"))
        ));
        out.push_str(&format!("<title>{}</title>", xml_escape_text(&feed_clamp(title, TITLE_MAX)?)));
        out.push_str(&format!("<published>{published_iso}</published>"));
        out.push_str(&format!("<updated>{updated_iso}</updated>"));
        out.push_str(&format!(
            "<link rel=\"alternate\" href=\"{}\" />",
            xml_escape_attr(&url)
        ));
        out.push_str(&format!(
            "<summary>{}</summary>",
            xml_escape_text(&feed_clamp(summary, SUMMARY_MAX)?)
        ));
        out.push_str(&format!("<category term=\"{}\" />", xml_escape_attr(severity)));
        out.push_str(&format!("<category term=\"{}\" />", xml_escape_attr(product)));
        out.push_str("</entry>");
    }
    out.push_str("</feed>");
    Ok(out.into_bytes())
}

fn build_rss(records: &[Value], base: &str, product_slug: Option<&str>) -> R<Vec<u8>> {
    let name = match product_slug {
        None => "General Bots security advisories".to_string(),
        Some(slug) => format!("General Bots security advisories: {slug}"),
    };
    let channel_url = match product_slug {
        None => base.to_string(),
        Some(slug) => format!("{base}/feeds/product-{slug}.rss"),
    };
    let updated = feed_updated(records)?;
    let mut out = String::from("<?xml version='1.0' encoding='utf-8'?>\n");
    out.push_str("<rss version=\"2.0\"><channel>");
    out.push_str(&format!("<title>{}</title>", xml_escape_text(&feed_clamp(&name, TITLE_MAX)?)));
    out.push_str(&format!("<link>{}</link>", xml_escape_text(&channel_url)));
    let description = format!("Security advisories generated from the canonical advisory source ({name}).");
    out.push_str(&format!(
        "<description>{}</description>",
        xml_escape_text(&feed_clamp(&description, SUMMARY_MAX)?)
    ));
    out.push_str(&format!(
        "<lastBuildDate>{}</lastBuildDate>",
        date_rfc822(updated.0, updated.1, updated.2)
    ));
    out.push_str("<generator>generalbots/gen_feeds 1.0</generator>");
    for record in records.iter().take(FEED_LIMIT) {
        let id = record_str(record, "id")?;
        let title = record_str(record, "title")?;
        let severity = record_str(record, "severity")?;
        let product = record_str(record, "product")?;
        let published_raw = record_str(record, "published")?;
        let url = feed_advisory_url(base, id)?;
        let published = parse_calendar_date(published_raw)?;
        let summary = record
            .get("summary")
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
            .unwrap_or(title);
        out.push_str("<item>");
        out.push_str(&format!("<title>{}</title>", xml_escape_text(&feed_clamp(title, TITLE_MAX)?)));
        out.push_str(&format!("<link>{}</link>", xml_escape_text(&url)));
        out.push_str(&format!(
            "<guid isPermaLink=\"false\">{}</guid>",
            xml_escape_text(id)
        ));
        out.push_str(&format!(
            "<pubDate>{}</pubDate>",
            date_rfc822(published.0, published.1, published.2)
        ));
        out.push_str(&format!(
            "<description>{}</description>",
            xml_escape_text(&feed_clamp(summary, SUMMARY_MAX)?)
        ));
        out.push_str(&format!("<category>{}</category>", xml_escape_text(severity)));
        out.push_str(&format!("<category>{}</category>", xml_escape_text(product)));
        out.push_str("</item>");
    }
    out.push_str("</channel></rss>");
    Ok(out.into_bytes())
}

fn gen_feed_files(base: &str, bundle: &Value) -> R<BTreeMap<String, Vec<u8>>> {
    let mut files: BTreeMap<String, Vec<u8>> = BTreeMap::new();
    let all_records = advisories_for_product(bundle, None)?;
    files.insert("advisories.atom".to_string(), build_atom(&all_records, base, None)?);
    files.insert("advisories.rss".to_string(), build_rss(&all_records, base, None)?);
    for slug in product_slugs(bundle)? {
        let records = advisories_for_product(bundle, Some(slug.as_str()))?;
        files.insert(
            format!("product-{slug}.atom"),
            build_atom(&records, base, Some(slug.as_str()))?,
        );
        files.insert(
            format!("product-{slug}.rss"),
            build_rss(&records, base, Some(slug.as_str()))?,
        );
    }
    Ok(files)
}

fn feed_head_links(files: &BTreeMap<String, Vec<u8>>, base: &str) -> String {
    let mut lines = vec!["<!-- #2719: include these tags verbatim in the bulletin page <head> -->".to_string()];
    for name in files.keys() {
        let mime = if name.ends_with(".atom") {
            "application/atom+xml"
        } else {
            "application/rss+xml"
        };
        lines.push(format!(
            "<link rel=\"alternate\" type=\"{mime}\" title=\"General Bots advisories ({name})\" href=\"{base}/feeds/{name}\" />"
        ));
    }
    format!("{}\n", lines.join("\n"))
}

fn feed_check_head(head_html: &str, files: &BTreeMap<String, Vec<u8>>, base: &str) -> R<()> {
    for name in files.keys() {
        let needle = format!("href=\"{base}/feeds/{name}\"");
        if !head_html.contains(&needle) {
            return Err(format!("bulletin <head> does not link {name}"));
        }
    }
    Ok(())
}

fn feed_slug(name: &str) -> Option<String> {
    if let Some(rest) = name.strip_prefix("product-") {
        if let Some((head, _)) = rest.rsplit_once('.') {
            return Some(head.to_string());
        }
    }
    None
}

fn gen_generate_feeds(out: &Path, bundle: &Value, base: &str) -> R<Vec<String>> {
    let files = gen_feed_files(base, bundle)?;
    for (name, body) in &files {
        if !body.starts_with(b"<?xml") {
            return Err(format!("{name} has the wrong XML declaration"));
        }
    }
    fs::create_dir_all(out).map_err(|e| e.to_string())?;
    for (name, body) in &files {
        write_atomic(&out.join(name), body)?;
    }
    let links = feed_head_links(&files, base);
    fs::write(out.join("head-links.html"), links).map_err(|e| e.to_string())?;
    let mut counts = Map::new();
    for name in files.keys() {
        let slug = feed_slug(name);
        let count = advisories_for_product(bundle, slug.as_deref())?.len();
        counts.insert(name.clone(), json!(count));
    }
    let feeds: Vec<String> = files.keys().cloned().collect();
    let manifest = json!({
        "schema": 1,
        "source": "botlib/src/security/advisory/data/advisories.json",
        "feeds": feeds,
        "counts": Value::Object(counts)
    });
    fs::write(
        out.join("manifest.json"),
        format!("{}\n", json_pretty(&manifest)).into_bytes(),
    )
    .map_err(|e| e.to_string())?;
    let mut names: Vec<String> = files.keys().cloned().collect();
    names.push("head-links.html".to_string());
    names.push("manifest.json".to_string());
    names.sort();
    Ok(names)
}

fn xml_root_tag(body: &[u8]) -> R<String> {
    let text = String::from_utf8_lossy(body);
    let after_decl = match text.find("?>") {
        Some(pos) => &text[pos + 2..],
        None => return Err("document has no XML declaration".to_string()),
    };
    let start = after_decl.find('<').ok_or_else(|| "document has no root element".to_string())?;
    let rest = &after_decl[start + 1..];
    let end = rest
        .find(|c: char| c == '>' || c.is_whitespace() || c == '/')
        .ok_or_else(|| "malformed root element".to_string())?;
    Ok(rest[..end].to_string())
}

fn gen_feeds_self_test() -> i32 {
    let temp = match make_temp_dir("gb-feeds-") {
        Ok(p) => p,
        Err(error) => {
            eprintln!("gen_feeds self-test FAILED: {error}");
            return 1;
        }
    };
    let result: R<usize> = (|| {
        let out = temp.join("feeds");
        let base = "https://generalbots.org/security";
        let bundle = advisory_load_bundle()?;
        let names = gen_generate_feeds(&out, &bundle, base)?;
        for name in &names {
            if name.ends_with(".atom") || name.ends_with(".rss") {
                let body = fs::read(out.join(name)).map_err(|e| e.to_string())?;
                let root = xml_root_tag(&body)?;
                let expected = if name.ends_with(".atom") { "feed" } else { "rss" };
                if root != expected {
                    return Err(format!("{name} has the wrong root element"));
                }
            }
        }
        let atom = fs::read_to_string(out.join("advisories.atom")).map_err(|e| e.to_string())?;
        if !atom.contains("<author><name>General Bots Security</name></author>") {
            return Err("Atom feed has no author name".to_string());
        }
        let entries = atom.matches("<entry>").count();
        let record_count = advisory_records(&bundle)?.len();
        if entries != record_count {
            return Err("all-feed entry count differs from the canonical bundle".to_string());
        }
        let id_re = Regex::new(r"<entry><id>([^<]*)</id>").map_err(|e| e.to_string())?;
        let mut ids = BTreeSet::new();
        let mut count = 0usize;
        for caps in id_re.captures_iter(&atom) {
            count += 1;
            ids.insert(caps.get(1).map(|m| m.as_str()).unwrap_or("").to_string());
        }
        if count != entries || ids.len() != count {
            return Err("duplicate entry ids".to_string());
        }
        let category_re = Regex::new(r#"<category term="([^"]*)" />"#).map_err(|e| e.to_string())?;
        for slug in product_slugs(&bundle)? {
            let product_atom =
                fs::read_to_string(out.join(format!("product-{slug}.atom"))).map_err(|e| e.to_string())?;
            for chunk in product_atom.split("<entry>").skip(1) {
                let entry = match chunk.split("</entry>").next() {
                    Some(e) => e,
                    None => continue,
                };
                let terms: Vec<String> = category_re
                    .captures_iter(entry)
                    .filter_map(|caps| caps.get(1).map(|m| m.as_str().to_string()))
                    .collect();
                let last = terms.last().cloned().unwrap_or_default();
                if last.is_empty() || advisory_slugify(&last)? != slug {
                    return Err(format!("product feed {slug} leaked an unrelated advisory"));
                }
            }
        }
        let links = fs::read_to_string(out.join("head-links.html")).map_err(|e| e.to_string())?;
        let feed_names = gen_feed_files(base, &bundle)?;
        let empty_files: BTreeMap<String, Vec<u8>> = feed_names
            .keys()
            .map(|name| (name.clone(), Vec::new()))
            .collect();
        feed_check_head(&links, &empty_files, base)?;
        if feed_check_head("<head></head>", &empty_files, base).is_ok() {
            return Err("empty head was accepted".to_string());
        }
        let again = gen_feed_files(base, &bundle)?;
        for (name, body) in &again {
            let on_disk = fs::read(out.join(name)).map_err(|e| e.to_string())?;
            if &on_disk != body {
                return Err(format!("{name} is not deterministic"));
            }
        }
        Ok(names.len())
    })();
    let _ = fs::remove_dir_all(&temp);
    match result {
        Ok(count) => {
            println!("gen_feeds self-test: ok ({count} artifacts)");
            0
        }
        Err(error) => {
            eprintln!("gen_feeds self-test FAILED: {error}");
            1
        }
    }
}

fn gen_feeds_cli(args: &[String]) -> i32 {
    let mut out: Option<PathBuf> = None;
    let mut check_head: Option<PathBuf> = None;
    let mut base = public_base();
    let mut self_test = false;
    let mut index = 0;
    while index < args.len() {
        let arg = &args[index];
        if arg == "--self-test" {
            self_test = true;
            index += 1;
        } else if arg == "--out" {
            index += 1;
            match args.get(index) {
                Some(value) => out = Some(PathBuf::from(value.as_str())),
                None => return usage_error("gen-feeds", "--out expected one argument"),
            }
            index += 1;
        } else if let Some(value) = arg.strip_prefix("--out=") {
            out = Some(PathBuf::from(value));
            index += 1;
        } else if arg == "--check-head" {
            index += 1;
            match args.get(index) {
                Some(value) => check_head = Some(PathBuf::from(value.as_str())),
                None => return usage_error("gen-feeds", "--check-head expected one argument"),
            }
            index += 1;
        } else if let Some(value) = arg.strip_prefix("--check-head=") {
            check_head = Some(PathBuf::from(value));
            index += 1;
        } else if arg == "--base" {
            index += 1;
            match args.get(index) {
                Some(value) => base = value.clone(),
                None => return usage_error("gen-feeds", "--base expected one argument"),
            }
            index += 1;
        } else if let Some(value) = arg.strip_prefix("--base=") {
            base = value.to_string();
            index += 1;
        } else {
            return usage_error("gen-feeds", &format!("unrecognized arguments: {arg}"));
        }
    }
    if self_test {
        return gen_feeds_self_test();
    }
    let result: R<i32> = (|| {
        let bundle = advisory_load_bundle()?;
        let files = gen_feed_files(&base, &bundle)?;
        if let Some(head_path) = &check_head {
            let text = fs::read_to_string(head_path).map_err(|e| e.to_string())?;
            feed_check_head(&text, &files, &base)?;
            println!("head links: ok ({} feeds referenced)", files.len());
            return Ok(0);
        }
        let out_dir = match &out {
            Some(path) => path,
            None => return Err("USAGE:--out or --check-head or --self-test is required".to_string()),
        };
        let written = gen_generate_feeds(out_dir, &bundle, &base)?;
        println!("generated {} feed artifacts in {}", written.len(), out_dir.display());
        Ok(0)
    })();
    match result {
        Ok(code) => code,
        Err(error) => {
            if let Some(msg) = error.strip_prefix("USAGE:") {
                return usage_error("gen-feeds", msg);
            }
            eprintln!("error: {error}");
            1
        }
    }
}

// ---------------------------------------------------------------------------
// gb_audit.py
// ---------------------------------------------------------------------------

fn audit_parse_version(value: &str) -> Vec<u64> {
    let re = match Regex::new(r"[0-9]+") {
        Ok(r) => r,
        Err(_) => return Vec::new(),
    };
    re.find_iter(value)
        .filter_map(|m| m.as_str().parse::<u64>().ok())
        .collect()
}

fn audit_affected(ranges: &Value, version: &str) -> bool {
    let items = match ranges.as_array() {
        Some(a) => a,
        None => return false,
    };
    let re = match Regex::new(r"^<\s*([0-9.]+)$") {
        Ok(r) => r,
        Err(_) => return false,
    };
    for item in items {
        let text = match item.as_str() {
            Some(s) => s.trim(),
            None => continue,
        };
        if let Some(caps) = re.captures(text) {
            let boundary = caps.get(1).map(|m| m.as_str()).unwrap_or("");
            if audit_parse_version(version) < audit_parse_version(boundary) {
                return true;
            }
        }
    }
    false
}

fn curl_get(url: &str) -> R<(String, String)> {
    let output = Command::new("curl")
        .args(["-fsSL", "--max-time", "15", url])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .output()
        .map_err(|e| e.to_string())?;
    let stdout = String::from_utf8_lossy(&output.stdout).to_string();
    let stderr = String::from_utf8_lossy(&output.stderr).to_string();
    if !output.status.success() {
        return Err(if stderr.trim().is_empty() {
            format!("curl exited with status {:?}", output.status.code())
        } else {
            stderr.trim().to_string()
        });
    }
    Ok((stdout, stderr))
}

fn audit_load(bundle: Option<&str>, api: &str) -> R<Vec<Value>> {
    let payload: Value = if let Some(path) = bundle {
        let text = fs::read_to_string(path).map_err(|e| e.to_string())?;
        let parsed: Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
        let advisories = parsed
            .get("advisories")
            .cloned()
            .ok_or_else(|| "advisories".to_string())?;
        advisories
    } else {
        let (body, _) = curl_get(api)?;
        let parsed: Value = serde_json::from_str(&body).map_err(|e| e.to_string())?;
        if parsed.is_object() {
            parsed
                .get("advisories")
                .cloned()
                .ok_or_else(|| "advisories".to_string())?
        } else {
            parsed
        }
    };
    payload
        .as_array()
        .cloned()
        .ok_or_else(|| "advisories is not an array".to_string())
}

fn gb_audit_cli(args: &[String]) -> i32 {
    let mut product: Option<String> = None;
    let mut version: Option<String> = None;
    let mut bundle: Option<String> = None;
    let mut api = "https://generalbots.org/api/advisories".to_string();
    let mut index = 0;
    while index < args.len() {
        let arg = &args[index];
        if arg == "--bundle" {
            index += 1;
            match args.get(index) {
                Some(value) => bundle = Some(value.clone()),
                None => return usage_error("gb-audit", "--bundle expected one argument"),
            }
            index += 1;
        } else if let Some(value) = arg.strip_prefix("--bundle=") {
            bundle = Some(value.to_string());
            index += 1;
        } else if arg == "--api" {
            index += 1;
            match args.get(index) {
                Some(value) => api = value.clone(),
                None => return usage_error("gb-audit", "--api expected one argument"),
            }
            index += 1;
        } else if let Some(value) = arg.strip_prefix("--api=") {
            api = value.to_string();
            index += 1;
        } else if arg.starts_with('-') {
            return usage_error("gb-audit", &format!("unrecognized arguments: {arg}"));
        } else if product.is_none() {
            product = Some(arg.clone());
            index += 1;
        } else if version.is_none() {
            version = Some(arg.clone());
            index += 1;
        } else {
            return usage_error("gb-audit", &format!("unrecognized arguments: {arg}"));
        }
    }
    let product = match product {
        Some(p) => p,
        None => return usage_error("gb-audit", "the following arguments are required: product, version"),
    };
    let version = match version {
        Some(v) => v,
        None => return usage_error("gb-audit", "the following arguments are required: version"),
    };
    let advisories = match audit_load(bundle.as_deref(), &api) {
        Ok(a) => a,
        Err(error) => {
            println!("audit: ERROR — {error}");
            return 2;
        }
    };
    let mut hits: Vec<Value> = Vec::new();
    for item in &advisories {
        let same_product = item.get("product").and_then(Value::as_str) == Some(product.as_str());
        if !same_product {
            continue;
        }
        let affected_val = item.get("affected").cloned().unwrap_or_else(|| json!([]));
        if audit_affected(&affected_val, &version) {
            hits.push(item.clone());
        }
    }
    if hits.is_empty() {
        println!("NAO AFETADO / NOT AFFECTED — {product} {version}");
        0
    } else {
        println!("AFETADO / AFFECTED — {product} {version}");
        for item in &hits {
            let id = item.get("id").and_then(Value::as_str).unwrap_or("");
            let fixed = match item.get("fixed") {
                Some(Value::String(s)) => s.clone(),
                Some(other) if *other != Value::Null => other.to_string(),
                _ => "unknown".to_string(),
            };
            println!("  {id} — fixed in {fixed}");
        }
        1
    }
}

// ---------------------------------------------------------------------------
// scan_deps.py
// ---------------------------------------------------------------------------

fn which_command(command: &str) -> Option<PathBuf> {
    if command.contains('/') {
        let path = PathBuf::from(command);
        if path.is_file() {
            return Some(path);
        }
        return None;
    }
    let path_var = env::var_os("PATH")?;
    for dir in env::split_paths(&path_var) {
        let candidate = dir.join(command);
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    None
}

fn run_capture_timeout(argv: &[String], cwd: &Path, timeout_secs: u64) -> R<(i32, String)> {
    if argv.is_empty() {
        return Err("empty command".to_string());
    }
    let mut child = Command::new(&argv[0])
        .args(&argv[1..])
        .current_dir(cwd)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| e.to_string())?;
    let stdout = child.stdout.take();
    let stderr = child.stderr.take();
    let out_handle = std::thread::spawn(move || {
        let mut buf = Vec::new();
        if let Some(mut stream) = stdout {
            let _ = stream.read_to_end(&mut buf);
        }
        buf
    });
    let err_handle = std::thread::spawn(move || {
        let mut buf = Vec::new();
        if let Some(mut stream) = stderr {
            let _ = stream.read_to_end(&mut buf);
        }
        buf
    });
    let start = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break Ok(status),
            Ok(None) => {
                if start.elapsed() > Duration::from_secs(timeout_secs) {
                    let _ = child.kill();
                    let _ = child.wait();
                    break Err("command timed out".to_string());
                }
                std::thread::sleep(Duration::from_millis(20));
            }
            Err(error) => break Err(error.to_string()),
        }
    };
    let out_buf = out_handle.join().unwrap_or_default();
    let _ = err_handle.join();
    let status = status?;
    let code = status.code().unwrap_or(-1);
    Ok((code, String::from_utf8_lossy(&out_buf).to_string()))
}

fn scan_deps_cli(args: &[String]) -> i32 {
    let mut out_arg = "/tmp/opencode/security-reports".to_string();
    let mut index = 0;
    while index < args.len() {
        let arg = &args[index];
        if arg == "--out" {
            index += 1;
            match args.get(index) {
                Some(value) => out_arg = value.clone(),
                None => return usage_error("scan-deps", "--out expected one argument"),
            }
            index += 1;
        } else if let Some(value) = arg.strip_prefix("--out=") {
            out_arg = value.to_string();
            index += 1;
        } else {
            return usage_error("scan-deps", &format!("unrecognized arguments: {arg}"));
        }
    }
    let result: R<()> = (|| {
        let root = repo_root();
        let today = today_utc();
        let tools: Vec<(&str, Vec<&str>)> = vec![
            ("cargo audit", vec!["cargo", "audit", "--json"]),
            ("pip-audit", vec!["pip-audit", "-f", "json"]),
            ("npm audit", vec!["npm", "audit", "--json"]),
            ("osv-scanner", vec!["osv-scanner", "--format", "json"]),
        ];
        let mut runs: Vec<Value> = Vec::new();
        for (name, command) in &tools {
            if which_command(command[0]).is_none() {
                runs.push(json!({"tool": name, "status": "unavailable"}));
                continue;
            }
            let argv: Vec<String> = command.iter().map(|s| s.to_string()).collect();
            match run_capture_timeout(&argv, &root, 600) {
                Ok((code, stdout)) => {
                    let chars: Vec<char> = stdout.chars().collect();
                    let tail: String = if chars.len() > 8000 {
                        chars[chars.len() - 8000..].iter().collect()
                    } else {
                        stdout
                    };
                    runs.push(json!({
                        "tool": name,
                        "status": if code == 0 { "ok" } else { "findings" },
                        "output": tail
                    }));
                }
                Err(error) => {
                    runs.push(json!({"tool": name, "status": "error", "error": error}));
                }
            }
        }
        let waiver_file = root.join("security").join("policy").join("waivers.json");
        let mut expired: Vec<Value> = Vec::new();
        if waiver_file.exists() {
            let text = fs::read_to_string(&waiver_file).map_err(|e| e.to_string())?;
            let parsed: Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
            let waivers = parsed
                .get("waivers")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default();
            let today_parts = parse_calendar_date(&today)?;
            let today_days = days_from_civil(today_parts.0, today_parts.1, today_parts.2);
            for waiver in waivers {
                let expires = waiver
                    .get("expires")
                    .and_then(Value::as_str)
                    .ok_or_else(|| "waiver is missing expires".to_string())?;
                let parts = parse_calendar_date(expires)?;
                let days = days_from_civil(parts.0, parts.1, parts.2);
                if days < today_days {
                    expired.push(waiver);
                }
            }
        }
        let report = json!({
            "date": today,
            "runs": runs,
            "findings": [],
            "expired_waivers": expired,
            "drafts": []
        });
        let out = Path::new(out_arg.as_str()).join(format!("{today}.json"));
        if let Some(parent) = out.parent() {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        fs::write(&out, format!("{}\n", json_pretty(&report)).into_bytes()).map_err(|e| e.to_string())?;
        println!(
            "scan_deps: report {} — {} tool(s), {} expired waiver(s)",
            out.display(),
            runs.len(),
            expired.len()
        );
        println!("scan_deps: drafts are never auto-published; no advisory file was created");
        Ok(())
    })();
    match result {
        Ok(()) => 0,
        Err(error) => {
            eprintln!("scan_deps: ERROR — {error}");
            1
        }
    }
}

// ---------------------------------------------------------------------------
// verify_mirror.py
// ---------------------------------------------------------------------------

fn collect_paths_sorted(dir: &Path) -> Vec<PathBuf> {
    fn walk(path: &Path, all: &mut Vec<PathBuf>) {
        if let Ok(entries) = fs::read_dir(path) {
            for entry in entries.flatten() {
                let child = entry.path();
                all.push(child.clone());
                if child.is_dir() {
                    walk(&child, all);
                }
            }
        }
    }
    let mut all = Vec::new();
    walk(dir, &mut all);
    all.sort_by(|a, b| a.to_string_lossy().cmp(&b.to_string_lossy()));
    all
}

fn verify_mirror_cli(args: &[String]) -> i32 {
    if args.len() != 1 {
        println!("usage: verify_mirror.py <mirror-dir>");
        return 2;
    }
    let mirror = PathBuf::from(args[0].as_str());
    let root = repo_root();
    let sources = ["security/csaf", "security/osv", "security/pages", "security/advisories"];
    let mut checked = 0usize;
    let mut failures = 0usize;
    for source in sources {
        for path in collect_paths_sorted(&root.join(source)) {
            if !path.is_file() {
                continue;
            }
            let relative = match path.strip_prefix(&root) {
                Ok(rel) => rel.to_path_buf(),
                Err(_) => continue,
            };
            checked += 1;
            let copy = mirror.join(&relative);
            let matches = if copy.is_file() {
                match (fs::read(&copy), fs::read(&path)) {
                    (Ok(a), Ok(b)) => sha256(&a) == sha256(&b),
                    _ => false,
                }
            } else {
                false
            };
            if !matches {
                println!("MISMATCH {}", relative.display());
                failures += 1;
            }
        }
    }
    println!(
        "verify_mirror: {} — {checked} file(s), {failures} mismatch(es)",
        if failures == 0 { "OK" } else { "FAIL" }
    );
    if failures == 0 { 0 } else { 1 }
}

// ---------------------------------------------------------------------------
// Gzip/DEFLATE, TAR, offline bundle core (offline_bundle_lib/verify/build)
// ---------------------------------------------------------------------------

const BUNDLE_SCHEMA: u64 = 1;
const BUNDLE_VERSION: &str = "v1";
const MAX_FILE: usize = 64 * 1024 * 1024;

fn crc32(data: &[u8]) -> u32 {
    let mut crc = 0xffffffffu32;
    for &b in data {
        crc ^= b as u32;
        for _ in 0..8 {
            if crc & 1 != 0 {
                crc = (crc >> 1) ^ 0xedb88320;
            } else {
                crc >>= 1;
            }
        }
    }
    !crc
}

fn gzip_compress_stored(data: &[u8]) -> Vec<u8> {
    let mut out = vec![0x1f, 0x8b, 0x08, 0x00, 0, 0, 0, 0, 0x00, 0xff];
    if data.is_empty() {
        out.push(0x01);
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&0xffffu16.to_le_bytes());
    } else {
        let mut offset = 0usize;
        while offset < data.len() {
            let end = std::cmp::min(offset + 65535, data.len());
            let final_block = end == data.len();
            let len = (end - offset) as u16;
            out.push(if final_block { 0x01 } else { 0x00 });
            out.extend_from_slice(&len.to_le_bytes());
            out.extend_from_slice(&(!len).to_le_bytes());
            out.extend_from_slice(&data[offset..end]);
            offset = end;
        }
    }
    out.extend_from_slice(&crc32(data).to_le_bytes());
    out.extend_from_slice(&(data.len() as u32).to_le_bytes());
    out
}

struct BitReader<'a> {
    data: &'a [u8],
    pos: usize,
    bit: u8,
}

impl<'a> BitReader<'a> {
    fn new(data: &'a [u8]) -> Self {
        Self { data, pos: 0, bit: 0 }
    }

    fn read_bit(&mut self) -> R<u32> {
        if self.pos >= self.data.len() {
            return Err("unexpected end of deflate stream".to_string());
        }
        let value = (self.data[self.pos] >> self.bit) & 1;
        self.bit += 1;
        if self.bit == 8 {
            self.bit = 0;
            self.pos += 1;
        }
        Ok(value as u32)
    }

    fn read_bits(&mut self, count: u8) -> R<u32> {
        let mut value = 0u32;
        for i in 0..count {
            value |= self.read_bit()? << i;
        }
        Ok(value)
    }

    fn align(&mut self) {
        if self.bit != 0 {
            self.bit = 0;
            self.pos += 1;
        }
    }

    fn read_byte(&mut self) -> R<u8> {
        if self.pos >= self.data.len() {
            return Err("unexpected end of deflate stream".to_string());
        }
        let value = self.data[self.pos];
        self.pos += 1;
        Ok(value)
    }
}

struct Huffman {
    codes: Vec<(u32, u8, usize)>,
}

fn build_huffman(lengths: &[u8]) -> R<Huffman> {
    let mut bl_count = [0u32; 16];
    for &len in lengths {
        if len > 15 {
            return Err("invalid huffman code length".to_string());
        }
        if len > 0 {
            bl_count[len as usize] += 1;
        }
    }
    let mut next = [0u32; 16];
    let mut code = 0u32;
    for bits in 1..16usize {
        code = (code + bl_count[bits - 1]) << 1;
        next[bits] = code;
    }
    let mut codes = Vec::new();
    for (sym, &len) in lengths.iter().enumerate() {
        if len > 0 {
            let c = next[len as usize];
            next[len as usize] += 1;
            codes.push((c, len, sym));
        }
    }
    Ok(Huffman { codes })
}

impl Huffman {
    fn decode(&self, reader: &mut BitReader) -> R<usize> {
        let mut code = 0u32;
        for len in 1..=15u8 {
            code = (code << 1) | reader.read_bit()?;
            for &(c, l, sym) in &self.codes {
                if l == len && c == code {
                    return Ok(sym);
                }
            }
        }
        Err("invalid huffman code".to_string())
    }
}

fn inflate_block(
    lit: &Huffman,
    dist: &Huffman,
    reader: &mut BitReader,
    out: &mut Vec<u8>,
) -> R<()> {
    const LEN_BASE: [u32; 29] = [
        3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 15, 17, 19, 23, 27, 31, 35, 43, 51, 59, 67, 83, 99, 115,
        131, 163, 195, 227, 258,
    ];
    const LEN_EXTRA: [u8; 29] = [
        0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3, 4, 4, 4, 4, 5, 5, 5, 5, 0,
    ];
    const DIST_BASE: [u32; 30] = [
        1, 2, 3, 4, 5, 7, 9, 13, 17, 25, 33, 49, 65, 97, 129, 193, 257, 385, 513, 769, 1025, 1537,
        2049, 3073, 4097, 6145, 8193, 12289, 16385, 24577,
    ];
    const DIST_EXTRA: [u8; 30] = [
        0, 0, 0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5, 6, 6, 7, 7, 8, 8, 9, 9, 10, 10, 11, 11, 12, 12,
        13, 13,
    ];
    loop {
        let sym = lit.decode(reader)?;
        if sym < 256 {
            out.push(sym as u8);
        } else if sym == 256 {
            return Ok(());
        } else if (257..=285).contains(&sym) {
            let idx = sym - 257;
            let length = LEN_BASE[idx] + reader.read_bits(LEN_EXTRA[idx])?;
            let dsym = dist.decode(reader)?;
            if dsym >= 30 {
                return Err("invalid distance code".to_string());
            }
            let distance = DIST_BASE[dsym] + reader.read_bits(DIST_EXTRA[dsym])?;
            if distance == 0 || distance as usize > out.len() {
                return Err("invalid distance".to_string());
            }
            for _ in 0..length {
                let index = out.len() - distance as usize;
                let byte = out[index];
                out.push(byte);
            }
        } else {
            return Err("invalid length code".to_string());
        }
    }
}

fn fixed_huffman() -> R<(Huffman, Huffman)> {
    let mut lit_lengths = vec![0u8; 288];
    for (i, slot) in lit_lengths.iter_mut().enumerate() {
        *slot = if i <= 143 {
            8
        } else if i <= 255 {
            9
        } else if i <= 279 {
            7
        } else {
            8
        };
    }
    let dist_lengths = vec![5u8; 32];
    Ok((build_huffman(&lit_lengths)?, build_huffman(&dist_lengths)?))
}

fn dynamic_huffman(reader: &mut BitReader) -> R<(Huffman, Huffman)> {
    let hlit = reader.read_bits(5)? as usize + 257;
    let hdist = reader.read_bits(5)? as usize + 1;
    let hclen = reader.read_bits(4)? as usize + 4;
    const ORDER: [usize; 19] = [16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15];
    let mut cl_lengths = vec![0u8; 19];
    for i in 0..hclen {
        cl_lengths[ORDER[i]] = reader.read_bits(3)? as u8;
    }
    let cl_huff = build_huffman(&cl_lengths)?;
    let total = hlit + hdist;
    let mut lengths = vec![0u8; total];
    let mut i = 0usize;
    while i < total {
        let sym = cl_huff.decode(reader)?;
        match sym {
            0..=15 => {
                lengths[i] = sym as u8;
                i += 1;
            }
            16 => {
                if i == 0 {
                    return Err("invalid code length repeat".to_string());
                }
                let prev = lengths[i - 1];
                let repeat = 3 + reader.read_bits(2)? as usize;
                if i + repeat > total {
                    return Err("code length repeat overflow".to_string());
                }
                for _ in 0..repeat {
                    lengths[i] = prev;
                    i += 1;
                }
            }
            17 => {
                let repeat = 3 + reader.read_bits(3)? as usize;
                if i + repeat > total {
                    return Err("code length repeat overflow".to_string());
                }
                i += repeat;
            }
            18 => {
                let repeat = 11 + reader.read_bits(7)? as usize;
                if i + repeat > total {
                    return Err("code length repeat overflow".to_string());
                }
                i += repeat;
            }
            _ => return Err("invalid code length symbol".to_string()),
        }
    }
    let lit = build_huffman(&lengths[..hlit])?;
    let dist = build_huffman(&lengths[hlit..total])?;
    Ok((lit, dist))
}

fn inflate_raw(data: &[u8]) -> R<Vec<u8>> {
    let mut reader = BitReader::new(data);
    let mut out = Vec::new();
    loop {
        let bfinal = reader.read_bits(1)?;
        let btype = reader.read_bits(2)?;
        match btype {
            0 => {
                reader.align();
                let len = reader.read_byte()? as u16 | ((reader.read_byte()? as u16) << 8);
                let nlen = reader.read_byte()? as u16 | ((reader.read_byte()? as u16) << 8);
                if (len ^ 0xffff) != nlen {
                    return Err("invalid stored block length".to_string());
                }
                for _ in 0..len {
                    out.push(reader.read_byte()?);
                }
            }
            1 => {
                let (lit, dist) = fixed_huffman()?;
                inflate_block(&lit, &dist, &mut reader, &mut out)?;
            }
            2 => {
                let (lit, dist) = dynamic_huffman(&mut reader)?;
                inflate_block(&lit, &dist, &mut reader, &mut out)?;
            }
            _ => return Err("invalid deflate block type".to_string()),
        }
        if bfinal == 1 {
            break;
        }
    }
    Ok(out)
}

fn gzip_decompress(data: &[u8]) -> R<Vec<u8>> {
    if data.len() < 18 || data[0] != 0x1f || data[1] != 0x8b || data[2] != 8 {
        return Err("invalid gzip header".to_string());
    }
    let flags = data[3];
    let mut pos = 10usize;
    if flags & 0x04 != 0 {
        if pos + 2 > data.len() {
            return Err("truncated gzip header".to_string());
        }
        let xlen = u16::from_le_bytes([data[pos], data[pos + 1]]) as usize;
        pos += 2 + xlen;
        if pos > data.len() {
            return Err("truncated gzip header".to_string());
        }
    }
    if flags & 0x08 != 0 {
        while pos < data.len() && data[pos] != 0 {
            pos += 1;
        }
        if pos >= data.len() {
            return Err("truncated gzip header".to_string());
        }
        pos += 1;
    }
    if flags & 0x10 != 0 {
        while pos < data.len() && data[pos] != 0 {
            pos += 1;
        }
        if pos >= data.len() {
            return Err("truncated gzip header".to_string());
        }
        pos += 1;
    }
    if flags & 0x02 != 0 {
        pos += 2;
        if pos > data.len() {
            return Err("truncated gzip header".to_string());
        }
    }
    let trailer = data.len() - 8;
    if pos > trailer {
        return Err("truncated gzip stream".to_string());
    }
    let out = inflate_raw(&data[pos..trailer])?;
    let crc_expected = u32::from_le_bytes([
        data[trailer],
        data[trailer + 1],
        data[trailer + 2],
        data[trailer + 3],
    ]);
    let size_expected = u32::from_le_bytes([
        data[trailer + 4],
        data[trailer + 5],
        data[trailer + 6],
        data[trailer + 7],
    ]);
    if crc32(&out) != crc_expected {
        return Err("gzip CRC mismatch".to_string());
    }
    if (out.len() as u32) != size_expected {
        return Err("gzip length mismatch".to_string());
    }
    Ok(out)
}

fn tar_octal_field(field: &mut [u8], value: u64) -> R<()> {
    let digits = field.len().saturating_sub(1);
    let text = format!("{:0width$o}", value, width = digits);
    if text.len() > digits {
        return Err("tar numeric field overflow".to_string());
    }
    field[..digits].copy_from_slice(text.as_bytes());
    field[digits] = 0;
    Ok(())
}

fn tar_make(files: &[(String, Vec<u8>)]) -> R<Vec<u8>> {
    let mut sorted: Vec<&(String, Vec<u8>)> = files.iter().collect();
    sorted.sort_by(|a, b| a.0.cmp(&b.0));
    let mut out = Vec::new();
    for (rel, data) in sorted {
        let rel = bundle_safe_relpath(rel.as_str())?;
        let bytes = rel.as_bytes();
        let mut name_bytes: &[u8] = bytes;
        let mut prefix_bytes: &[u8] = &[];
        if bytes.len() > 100 {
            let mut split: Option<usize> = None;
            for (idx, &b) in bytes.iter().enumerate().rev() {
                if b == b'/' {
                    let suffix_len = bytes.len() - idx - 1;
                    if idx <= 155 && suffix_len <= 100 && suffix_len > 0 {
                        split = Some(idx);
                        break;
                    }
                }
            }
            match split {
                Some(idx) => {
                    prefix_bytes = &bytes[..idx];
                    name_bytes = &bytes[idx + 1..];
                }
                None => return Err(format!("tar name too long: {rel}")),
            }
        }
        let mut header = [0u8; 512];
        header[..name_bytes.len()].copy_from_slice(name_bytes);
        if !prefix_bytes.is_empty() {
            header[345..345 + prefix_bytes.len()].copy_from_slice(prefix_bytes);
        }
        tar_octal_field(&mut header[100..108], 0o644)?;
        tar_octal_field(&mut header[108..116], 0)?;
        tar_octal_field(&mut header[116..124], 0)?;
        tar_octal_field(&mut header[124..136], data.len() as u64)?;
        tar_octal_field(&mut header[136..148], 0)?;
        for b in header[148..156].iter_mut() {
            *b = b' ';
        }
        header[156] = b'0';
        header[257..263].copy_from_slice(b"ustar\0");
        header[263..265].copy_from_slice(b"00");
        tar_octal_field(&mut header[329..337], 0)?;
        tar_octal_field(&mut header[337..345], 0)?;
        let sum: u32 = header.iter().map(|&b| b as u32).sum();
        let chk = format!("{:06o}", sum);
        if chk.len() != 6 {
            return Err("tar checksum overflow".to_string());
        }
        header[148..154].copy_from_slice(chk.as_bytes());
        header[154] = 0;
        header[155] = b' ';
        out.extend_from_slice(&header);
        out.extend_from_slice(data);
        let pad = (512 - (data.len() % 512)) % 512;
        out.extend(std::iter::repeat(0u8).take(pad));
    }
    out.extend(std::iter::repeat(0u8).take(1024));
    Ok(out)
}

fn tar_cstr(field: &[u8]) -> String {
    let end = field.iter().position(|&b| b == 0).unwrap_or(field.len());
    String::from_utf8_lossy(&field[..end]).to_string()
}

fn tar_parse(raw: &[u8]) -> R<Vec<(String, Vec<u8>)>> {
    let mut offset = 0usize;
    let mut files = Vec::new();
    while offset + 512 <= raw.len() {
        let block = &raw[offset..offset + 512];
        if block.iter().all(|&b| b == 0) {
            break;
        }
        let name = tar_cstr(&block[0..100]);
        let prefix = tar_cstr(&block[345..500]);
        let full_name = if prefix.is_empty() {
            name.clone()
        } else {
            format!("{prefix}/{name}")
        };
        let typeflag = block[156];
        if typeflag != b'0' && typeflag != 0 {
            return Err(format!("non-regular member in bundle: {full_name}"));
        }
        let size_text = tar_cstr(&block[124..136]);
        let size_trim = size_text.trim_matches(|c| c == '\0' || c == ' ');
        let size = if size_trim.is_empty() {
            0usize
        } else {
            usize::from_str_radix(size_trim, 8).map_err(|_| "invalid tar size".to_string())?
        };
        let data_start = offset + 512;
        let data_end = data_start
            .checked_add(size)
            .ok_or_else(|| "tar member too large".to_string())?;
        if data_end > raw.len() {
            return Err("truncated tar member".to_string());
        }
        files.push((full_name, raw[data_start..data_end].to_vec()));
        let padded = ((size + 511) / 512) * 512;
        offset = data_start + padded;
    }
    Ok(files)
}

fn bundle_safe_relpath(name: &str) -> R<String> {
    if name.is_empty() || name.contains('\0') || name.contains('\\') {
        return Err(format!("unsafe path: {}", py_repr(name)));
    }
    if name.starts_with('/') || name.split('/').any(|part| part.is_empty() || part == "." || part == "..") {
        return Err(format!("unsafe path: {}", py_repr(name)));
    }
    if name.ends_with('/') {
        return Err(format!("not a regular file: {}", py_repr(name)));
    }
    Ok(name.to_string())
}

fn is_lower_hex(value: &str, len: usize) -> bool {
    value.len() == len && value.chars().all(|c| matches!(c, '0'..='9' | 'a'..='f'))
}

fn canonical_sums(parsed: &BTreeMap<String, String>) -> Vec<u8> {
    let mut out = String::new();
    for (rel, digest) in parsed {
        out.push_str(&format!("{digest}  {rel}\n"));
    }
    out.into_bytes()
}

fn parse_sums(raw: &[u8]) -> R<BTreeMap<String, String>> {
    let text = std::str::from_utf8(raw).map_err(|_| "SHA256SUMS is not UTF-8".to_string())?;
    let mut result = BTreeMap::new();
    for line in text.lines() {
        if line.is_empty() {
            continue;
        }
        let pair = match line.split_once("  ") {
            Some(p) => p,
            None => return Err(format!("malformed SHA256SUMS line: {}", py_repr(line))),
        };
        if !is_lower_hex(pair.0, 64) {
            return Err(format!("malformed SHA256SUMS line: {}", py_repr(line)));
        }
        let rel = bundle_safe_relpath(pair.1)?;
        if result.contains_key(&rel) {
            return Err(format!("duplicate SHA256SUMS entry: {rel}"));
        }
        result.insert(rel, pair.0.to_string());
    }
    if result.is_empty() {
        return Err("SHA256SUMS is empty".to_string());
    }
    Ok(result)
}

fn check_offline_html(files: &[(String, Vec<u8>)]) -> R<()> {
    let patterns = [
        r#"(?is)<link\b[^>]*\bhref\s*=\s*["']?(?:https?:)?//"#,
        r"(?is)<script\b[^>]*\bsrc\s*=",
        r#"(?is)<img\b[^>]*\bsrc\s*=\s*["']?(?:https?:)?//"#,
        r"(?is)@import\b",
        r"(?is)@font-face\b",
        r#"(?is)url\(\s*["']?(?:https?:)?//"#,
        r"(?i)fonts\.(?:googleapis|gstatic)\.com",
        r"(?i)(?:cdn|unpkg|jsdelivr)\.",
    ];
    let mut compiled = Vec::new();
    for pattern in patterns {
        compiled.push((pattern, Regex::new(pattern).map_err(|e| format!("invalid HTML regex: {e}"))?));
    }
    for (rel, data) in files {
        let lower = rel.to_lowercase();
        if !lower.ends_with(".html") && !lower.ends_with(".htm") {
            continue;
        }
        let text = std::str::from_utf8(data).map_err(|_| format!("{rel}: HTML is not UTF-8"))?;
        for (pattern, re) in &compiled {
            if re.is_match(text) {
                return Err(format!("{rel}: offline HTML contains a remote asset: {pattern}"));
            }
        }
    }
    Ok(())
}

fn bundle_extract_identifier(parsed: &Value) -> String {
    let mut identifier = String::new();
    if let Some(obj) = parsed.as_object() {
        if let Some(document) = obj.get("document").and_then(Value::as_object) {
            if let Some(tracking) = document.get("tracking").and_then(Value::as_object) {
                if let Some(id) = tracking.get("id") {
                    identifier = py_str_value(id);
                }
            }
        }
        if identifier.is_empty() {
            if let Some(id) = obj.get("id") {
                identifier = py_str_value(id);
            }
        }
    }
    identifier
}

fn py_str_value(v: &Value) -> String {
    match v {
        Value::Null => "None".to_string(),
        Value::Bool(b) => if *b { "True".to_string() } else { "False".to_string() },
        Value::String(s) => s.clone(),
        Value::Number(n) => n.to_string(),
        other => json_compact(other),
    }
}

fn bundle_read_feed(feed_dir: &Path) -> R<(Vec<(String, Vec<u8>)>, Vec<String>)> {
    if !feed_dir.is_dir() {
        return Err(format!("feed directory not found: {}", feed_dir.display()));
    }
    let mut entries: Vec<(String, PathBuf)> = Vec::new();
    fn walk_feed(base: &Path, dir: &Path, entries: &mut Vec<(String, PathBuf)>) -> R<()> {
        let iter = fs::read_dir(dir).map_err(|e| e.to_string())?;
        for entry in iter {
            let entry = entry.map_err(|e| e.to_string())?;
            let path = entry.path();
            let rel_path = path.strip_prefix(base).map_err(|e| e.to_string())?;
            let rel = rel_posix(rel_path);
            entries.push((rel, path.clone()));
            let meta = fs::symlink_metadata(&path).map_err(|e| e.to_string())?;
            if meta.file_type().is_dir() {
                walk_feed(base, &path, entries)?;
            }
        }
        Ok(())
    }
    walk_feed(feed_dir, feed_dir, &mut entries)?;
    entries.sort_by(|a, b| a.0.cmp(&b.0));
    let mut files: Vec<(String, Vec<u8>)> = Vec::new();
    let mut ids: BTreeSet<String> = BTreeSet::new();
    let id_re = Regex::new(r"^GBSA-[0-9]{4}-[0-9]{4}$").map_err(|e| e.to_string())?;
    for (rel, path) in entries {
        let meta = fs::symlink_metadata(&path).map_err(|e| e.to_string())?;
        if meta.file_type().is_symlink() {
            let name = path
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("")
                .to_string();
            return Err(format!("symlink in feed tree: {name}"));
        }
        if !meta.file_type().is_file() {
            continue;
        }
        let rel = bundle_safe_relpath(&rel)?;
        let data = fs::read(&path).map_err(|e| e.to_string())?;
        if data.len() > MAX_FILE {
            return Err(format!("feed file too large: {rel}"));
        }
        if rel.to_lowercase().ends_with(".json") {
            let parsed: Value = serde_json::from_slice(&data)
                .map_err(|e| format!("{rel}: invalid JSON in feed: {e}"))?;
            let identifier = bundle_extract_identifier(&parsed);
            if id_re.is_match(&identifier) {
                ids.insert(identifier);
            }
        }
        files.push((rel, data));
    }
    if files.is_empty() {
        return Err(format!("feed directory is empty: {}", feed_dir.display()));
    }
    if ids.is_empty() {
        return Err("no CSAF/OSV advisory IDs found in the feed snapshot".to_string());
    }
    Ok((files, ids.into_iter().collect()))
}

fn rel_posix(path: &Path) -> String {
    let mut parts = Vec::new();
    for component in path.components() {
        parts.push(component.as_os_str().to_string_lossy().to_string());
    }
    parts.join("/")
}

fn bundle_advisory_paths(files: &[(String, Vec<u8>)]) -> R<BTreeMap<String, BTreeMap<String, String>>> {
    let metadata: BTreeSet<&str> = ["SHA256SUMS", "MANIFEST.json"].into_iter().collect();
    let id_re = Regex::new(r"^GBSA-[0-9]{4}-[0-9]{4}$").map_err(|e| e.to_string())?;
    let mut found: BTreeMap<String, BTreeMap<String, String>> = BTreeMap::new();
    for (rel, data) in files {
        if metadata.contains(rel.as_str()) || !rel.to_lowercase().ends_with(".json") {
            continue;
        }
        let kind = if rel.starts_with("csaf/") {
            "csaf"
        } else if rel.starts_with("osv/") {
            "osv"
        } else {
            continue;
        };
        let parsed: Value = serde_json::from_slice(data)
            .map_err(|e| format!("{rel}: invalid JSON in feed: {e}"))?;
        let identifier = bundle_extract_identifier(&parsed);
        if id_re.is_match(&identifier) {
            found.entry(identifier).or_default().insert(kind.to_string(), rel.clone());
        }
    }
    Ok(found)
}

fn bundle_render_index(
    template: &Path,
    advisory_ids: &[String],
    published: &str,
    revision: &str,
    paths: &BTreeMap<String, BTreeMap<String, String>>,
) -> R<Vec<u8>> {
    let mut text = fs::read_to_string(template)
        .map_err(|e| format!("cannot read index template {}: {e}", template.display()))?;
    let mut rows = Vec::new();
    for aid in advisory_ids {
        let csaf = paths
            .get(aid)
            .and_then(|entry| entry.get("csaf"))
            .cloned()
            .unwrap_or_else(|| format!("csaf/{aid}.json"));
        let osv = paths
            .get(aid)
            .and_then(|entry| entry.get("osv"))
            .cloned()
            .unwrap_or_else(|| format!("osv/{aid}.json"));
        rows.push(format!(
            "        <li><a href=\"{csaf}\">{aid}</a> (<a href=\"{osv}\">OSV</a>)</li>"
        ));
    }
    let rows_text = rows.join("\n");
    let count_text = advisory_ids.len().to_string();
    let replacements: [(&str, &str); 4] = [
        ("{{PUBLICATION_DATE}}", published),
        ("{{SOURCE_COMMIT}}", revision),
        ("{{ADVISORY_COUNT}}", count_text.as_str()),
        ("{{ADVISORY_ROWS}}", rows_text.as_str()),
    ];
    for (key, value) in replacements {
        text = text.replace(key, value);
    }
    if text.contains("{{") {
        return Err("index template has unrendered placeholders".to_string());
    }
    Ok(text.into_bytes())
}

fn bundle_read_static(static_dir: &Path) -> R<BTreeMap<String, Vec<u8>>> {
    if !static_dir.is_dir() {
        return Err(format!("static asset directory not found: {}", static_dir.display()));
    }
    let mut result = BTreeMap::new();
    for name in ["VERIFYING.md", "README.md", "keys/README.md"] {
        let path = static_dir.join(name);
        if !path.is_file() {
            return Err(format!("missing static bundle asset: {}", path.display()));
        }
        let data = fs::read(&path).map_err(|e| e.to_string())?;
        result.insert(name.to_string(), data);
    }
    Ok(result)
}

fn shlex_split(input: &str) -> R<Vec<String>> {
    let mut tokens = Vec::new();
    let mut current = String::new();
    let mut in_token = false;
    let mut chars = input.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            ' ' | '\t' | '\n' | '\r' | '\x0b' | '\x0c' => {
                if in_token {
                    tokens.push(std::mem::take(&mut current));
                    in_token = false;
                }
            }
            '\'' => {
                in_token = true;
                let mut closed = false;
                for ch in chars.by_ref() {
                    if ch == '\'' {
                        closed = true;
                        break;
                    }
                    current.push(ch);
                }
                if !closed {
                    return Err("No closing quotation".to_string());
                }
            }
            '"' => {
                in_token = true;
                let mut closed = false;
                while let Some(ch) = chars.next() {
                    if ch == '"' {
                        closed = true;
                        break;
                    }
                    if ch == '\\' {
                        if let Some(next) = chars.peek().copied() {
                            if next == '"' || next == '\\' || next == '$' || next == '`' {
                                current.push(next);
                                chars.next();
                            } else if next == '\n' {
                                chars.next();
                            } else {
                                current.push('\\');
                            }
                        } else {
                            current.push('\\');
                        }
                    } else {
                        current.push(ch);
                    }
                }
                if !closed {
                    return Err("No closing quotation".to_string());
                }
            }
            '\\' => {
                in_token = true;
                match chars.next() {
                    Some('\n') => {}
                    Some(next) => current.push(next),
                    None => return Err("No escaped character".to_string()),
                }
            }
            other => {
                in_token = true;
                current.push(other);
            }
        }
    }
    if in_token {
        tokens.push(current);
    }
    Ok(tokens)
}

fn shlex_quote(value: &str) -> String {
    let mut out = String::from("'");
    for c in value.chars() {
        if c == '\'' {
            out.push_str("'\\''");
        } else {
            out.push(c);
        }
    }
    out.push('\'');
    out
}

fn run_process(argv: &[String], timeout_secs: u64) -> R<(i32, String, String)> {
    if argv.is_empty() {
        return Err("empty command".to_string());
    }
    let mut child = Command::new(&argv[0])
        .args(&argv[1..])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| e.to_string())?;
    let stdout = child.stdout.take();
    let stderr = child.stderr.take();
    let out_handle = std::thread::spawn(move || {
        let mut buf = Vec::new();
        if let Some(mut stream) = stdout {
            let _ = stream.read_to_end(&mut buf);
        }
        buf
    });
    let err_handle = std::thread::spawn(move || {
        let mut buf = Vec::new();
        if let Some(mut stream) = stderr {
            let _ = stream.read_to_end(&mut buf);
        }
        buf
    });
    let start = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break Ok(status),
            Ok(None) => {
                if start.elapsed() > Duration::from_secs(timeout_secs) {
                    let _ = child.kill();
                    let _ = child.wait();
                    break Err(format!("command timed out after {timeout_secs} seconds"));
                }
                std::thread::sleep(Duration::from_millis(20));
            }
            Err(error) => break Err(error.to_string()),
        }
    };
    let out_buf = out_handle.join().unwrap_or_default();
    let err_buf = err_handle.join().unwrap_or_default();
    let status = status?;
    let code = status.code().unwrap_or(-1);
    Ok((
        code,
        String::from_utf8_lossy(&out_buf).to_string(),
        String::from_utf8_lossy(&err_buf).to_string(),
    ))
}

fn format_template_token(part: &str, tokens: &BTreeMap<&str, String>) -> R<String> {
    let chars: Vec<char> = part.chars().collect();
    let mut out = String::new();
    let mut i = 0usize;
    while i < chars.len() {
        if chars[i] == '{' {
            if i + 1 < chars.len() && chars[i + 1] == '{' {
                out.push('{');
                i += 2;
                continue;
            }
            let mut j = i + 1;
            while j < chars.len() && chars[j] != '}' {
                j += 1;
            }
            if j >= chars.len() {
                return Err("invalid command template: unmatched '{'".to_string());
            }
            let name: String = chars[i + 1..j].iter().collect();
            if name.contains(':') || name.contains('!') || name.contains('.') || name.contains('[') {
                return Err(format!("invalid command template: unsupported placeholder {name}"));
            }
            match tokens.get(name.as_str()) {
                Some(value) => out.push_str(value),
                None => return Err(format!("invalid command template: missing token {name}")),
            }
            i = j + 1;
        } else if chars[i] == '}' {
            if i + 1 < chars.len() && chars[i + 1] == '}' {
                out.push('}');
                i += 2;
            } else {
                return Err("invalid command template: single '}' encountered".to_string());
            }
        } else {
            out.push(chars[i]);
            i += 1;
        }
    }
    Ok(out)
}

fn bundle_run_template(template: &str, tokens: &BTreeMap<&str, String>) -> R<()> {
    let parts = shlex_split(template).map_err(|e| format!("invalid command template: {e}"))?;
    let mut argv = Vec::new();
    for part in parts {
        argv.push(format_template_token(&part, tokens)?);
    }
    if argv.is_empty() {
        return Err("empty command template".to_string());
    }
    let (code, _, stderr) = run_process(&argv, 120).map_err(|e| format!("command failed to run: {e}"))?;
    if code != 0 {
        return Err(format!("command exited {code}: {}", stderr.trim()));
    }
    Ok(())
}

struct BundleBuildInput<'a> {
    feed_dir: &'a Path,
    static_dir: &'a Path,
    template: &'a Path,
    out_dir: &'a Path,
    source_commit: &'a str,
    publication_date: &'a str,
    sign_command: Option<&'a str>,
    public_key: Option<&'a Path>,
    key_fingerprint: Option<&'a str>,
}

fn bundle_write_manifest(out_dir: &Path, manifest: &Value) -> R<()> {
    let raw = format!("{}\n", json_pretty(manifest)).into_bytes();
    fs::write(out_dir.join("MANIFEST.json"), &raw).map_err(|e| e.to_string())?;
    let checksum = format!("{}  MANIFEST.json\n", sha256_hex(&raw));
    fs::write(out_dir.join("MANIFEST.sha256"), checksum).map_err(|e| e.to_string())
}

fn bundle_build(input: &BundleBuildInput) -> R<Value> {
    if !(is_lower_hex(input.source_commit, 40)) {
        return Err("--source-commit must be a 40-character lowercase commit SHA".to_string());
    }
    if !regex_matches(r"^[0-9]{4}-[0-9]{2}-[0-9]{2}$", input.publication_date) {
        return Err("--publication-date must be YYYY-MM-DD".to_string());
    }
    let (feed_files, advisory_ids) = bundle_read_feed(input.feed_dir)?;
    let reserved: BTreeSet<&str> = [
        "SHA256SUMS", "MANIFEST.json", "index.html", "README.md", "VERIFYING.md", "keys/README.md",
    ]
    .into_iter()
    .collect();
    for (rel, _) in &feed_files {
        if reserved.contains(rel.as_str()) {
            return Err(format!("feed file collides with a generated bundle file: {rel}"));
        }
    }
    let mut content: BTreeMap<String, Vec<u8>> = BTreeMap::new();
    for (rel, data) in &feed_files {
        content.insert(rel.clone(), data.clone());
    }
    for (name, data) in bundle_read_static(input.static_dir)? {
        content.insert(name, data);
    }
    let paths = bundle_advisory_paths(&feed_files)?;
    let index = bundle_render_index(
        input.template,
        &advisory_ids,
        input.publication_date,
        input.source_commit,
        &paths,
    )?;
    content.insert("index.html".to_string(), index);
    if let Some(key_path) = input.public_key {
        if !key_path.is_file() {
            return Err(format!("public key not found: {}", key_path.display()));
        }
        let key_data = fs::read(key_path).map_err(|e| e.to_string())?;
        content.insert("keys/release.pub.asc".to_string(), key_data);
    }
    for (rel, data) in &content {
        if data.len() > MAX_FILE {
            return Err(format!("bundle file too large: {rel}"));
        }
    }
    let content_list: Vec<(String, Vec<u8>)> = content.iter().map(|(k, v)| (k.clone(), v.clone())).collect();
    check_offline_html(&content_list)?;
    let digest_map: BTreeMap<String, String> = content
        .iter()
        .map(|(rel, data)| (rel.clone(), sha256_hex(data)))
        .collect();
    let sums = canonical_sums(&digest_map);
    let tree = sha256_hex(&sums);
    let prefix: String = tree.chars().take(16).collect();
    let bundle_name = format!("generalbots-advisories-{BUNDLE_VERSION}-{prefix}.tar.gz");
    let mut tar_entries: Vec<(String, Vec<u8>)> = content_list.clone();
    tar_entries.push(("SHA256SUMS".to_string(), sums.clone()));
    let bundle = tar_make(&tar_entries)?;
    let gz = gzip_compress_stored(&bundle);
    let bundle_digest = sha256_hex(&gz);
    let total_bytes: usize = content.values().map(|v| v.len()).sum();
    let manifest = json!({
        "schema": BUNDLE_SCHEMA,
        "bundle_version": BUNDLE_VERSION,
        "publication_date": input.publication_date,
        "source_commit": input.source_commit,
        "advisory_ids": advisory_ids,
        "tree_digest": tree,
        "file_count": content.len(),
        "total_bytes": total_bytes,
        "bundle": bundle_name,
        "bundle_sha256": bundle_digest,
        "signature_file": "",
        "key_fingerprint": input.key_fingerprint.unwrap_or("")
    });
    fs::create_dir_all(input.out_dir).map_err(|e| e.to_string())?;
    fs::write(input.out_dir.join(&bundle_name), &gz).map_err(|e| e.to_string())?;
    fs::write(input.out_dir.join("SHA256SUMS"), &sums).map_err(|e| e.to_string())?;
    bundle_write_manifest(input.out_dir, &manifest)?;
    let mut manifest = manifest;
    if let Some(sign_command) = input.sign_command {
        let sig_path = input.out_dir.join("SHA256SUMS.sig");
        let sums_path = input.out_dir.join("SHA256SUMS");
        let mut tokens = BTreeMap::new();
        tokens.insert("file", sums_path.display().to_string());
        tokens.insert("sig", sig_path.display().to_string());
        bundle_run_template(sign_command, &tokens)?;
        if !sig_path.is_file() {
            return Err("signing command did not create SHA256SUMS.sig".to_string());
        }
        if let Some(obj) = manifest.as_object_mut() {
            obj.insert("signature_file".to_string(), json!("SHA256SUMS.sig"));
        }
        bundle_write_manifest(input.out_dir, &manifest)?;
    }
    fs::write(input.out_dir.join("latest"), format!("{bundle_name}\n")).map_err(|e| e.to_string())?;
    let latest = json!({
        "schema": BUNDLE_SCHEMA,
        "bundle": bundle_name,
        "tree_digest": tree,
        "source_commit": input.source_commit,
        "publication_date": input.publication_date,
        "advisory_count": advisory_ids.len()
    });
    fs::write(
        input.out_dir.join("latest.json"),
        format!("{}\n", json_pretty(&latest)).into_bytes(),
    )
    .map_err(|e| e.to_string())?;
    Ok(manifest)
}

fn bundle_load_manifest(bundle_dir: &Path) -> R<Value> {
    let raw = fs::read_to_string(bundle_dir.join("MANIFEST.json"))
        .map_err(|e| format!("cannot read manifest in {}: {e}", bundle_dir.display()))?;
    let manifest: Value = serde_json::from_str(&raw)
        .map_err(|e| format!("cannot read manifest in {}: {e}", bundle_dir.display()))?;
    let is_obj = manifest.as_object().is_some();
    let schema_ok = manifest.get("schema").and_then(Value::as_u64) == Some(BUNDLE_SCHEMA);
    if !is_obj || !schema_ok {
        return Err(format!("unsupported manifest schema in {}", bundle_dir.display()));
    }
    for field in ["bundle", "bundle_sha256", "tree_digest", "source_commit", "publication_date"] {
        let valid = manifest.get(field).and_then(Value::as_str).map(|s| !s.is_empty()).unwrap_or(false);
        if !valid {
            return Err(format!("manifest in {} has no {field}", bundle_dir.display()));
        }
    }
    let source_commit = manifest.get("source_commit").and_then(Value::as_str).unwrap_or("");
    if !is_lower_hex(source_commit, 40) {
        return Err("manifest source_commit is not an immutable commit SHA".to_string());
    }
    for field in ["bundle_sha256", "tree_digest"] {
        let value = manifest.get(field).and_then(Value::as_str).unwrap_or("");
        if !is_lower_hex(value, 64) {
            return Err(format!("manifest {field} is malformed"));
        }
    }
    let id_re = Regex::new(r"^GBSA-[0-9]{4}-[0-9]{4}$").map_err(|e| e.to_string())?;
    let ids_ok = match manifest.get("advisory_ids").and_then(Value::as_array) {
        Some(items) => items
            .iter()
            .all(|item| item.as_str().map(|s| id_re.is_match(s)).unwrap_or(false)),
        None => false,
    };
    if !ids_ok {
        return Err("manifest advisory_ids is not a list of advisory IDs".to_string());
    }
    Ok(manifest)
}

fn bundle_extract(bundle_dir: &Path, manifest: &Value, dest: &Path) -> R<Vec<(String, Vec<u8>)>> {
    let name = manifest.get("bundle").and_then(Value::as_str).unwrap_or("").to_string();
    let prefix_marker = format!("generalbots-advisories-{BUNDLE_VERSION}-");
    let file_name_ok = Path::new(name.as_str()).file_name().and_then(|s| s.to_str()) == Some(name.as_str());
    if !file_name_ok || !name.starts_with(&prefix_marker) || !name.ends_with(".tar.gz") {
        return Err(format!("unsafe or non-conforming bundle name: {}", py_repr(&name)));
    }
    let prefix = match name.strip_prefix(&prefix_marker).and_then(|s| s.strip_suffix(".tar.gz")) {
        Some(p) => p,
        None => return Err(format!("unsafe or non-conforming bundle name: {}", py_repr(&name))),
    };
    let tree_digest = manifest.get("tree_digest").and_then(Value::as_str).unwrap_or("");
    let tree_prefix: String = tree_digest.chars().take(16).collect();
    if prefix.len() != 16 || !is_lower_hex(prefix, 16) || prefix != tree_prefix {
        return Err("bundle filename does not match the tree digest prefix".to_string());
    }
    let raw = fs::read(bundle_dir.join(&name))
        .map_err(|e| format!("cannot read bundle {name}: {e}"))?;
    let expected_digest = manifest.get("bundle_sha256").and_then(Value::as_str).unwrap_or("");
    if sha256_hex(&raw) != expected_digest {
        return Err("bundle digest mismatch".to_string());
    }
    fs::create_dir_all(dest).map_err(|e| e.to_string())?;
    let tar_raw = gzip_decompress(&raw).map_err(|e| format!("invalid bundle tar: {e}"))?;
    let members = tar_parse(&tar_raw).map_err(|e| {
        if e.starts_with("non-regular member") {
            e
        } else {
            format!("invalid bundle tar: {e}")
        }
    })?;
    let mut files = Vec::new();
    for (member_name, data) in members {
        let rel = bundle_safe_relpath(&member_name)?;
        let target = dest.join(&rel);
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        fs::write(&target, &data).map_err(|e| e.to_string())?;
        files.push((rel, data));
    }
    files.sort_by(|a, b| a.0.cmp(&b.0));
    Ok(files)
}

fn bundle_advisory_ids_from_files(files: &[(String, Vec<u8>)]) -> R<Vec<String>> {
    let metadata: BTreeSet<&str> = ["SHA256SUMS", "MANIFEST.json"].into_iter().collect();
    let id_re = Regex::new(r"^GBSA-[0-9]{4}-[0-9]{4}$").map_err(|e| e.to_string())?;
    let mut ids: BTreeSet<String> = BTreeSet::new();
    for (rel, data) in files {
        if !rel.to_lowercase().ends_with(".json") || metadata.contains(rel.as_str()) {
            continue;
        }
        let parsed: Value = serde_json::from_slice(data)
            .map_err(|e| format!("{rel}: invalid JSON in bundle: {e}"))?;
        let identifier = bundle_extract_identifier(&parsed);
        if id_re.is_match(&identifier) {
            ids.insert(identifier);
        }
    }
    Ok(ids.into_iter().collect())
}

fn bundle_check_index_links(files: &[(String, Vec<u8>)]) -> R<()> {
    let mut content: BTreeMap<String, ()> = BTreeMap::new();
    let mut index_bytes: Option<&Vec<u8>> = None;
    for (rel, data) in files {
        content.insert(rel.clone(), ());
        if rel == "index.html" {
            index_bytes = Some(data);
        }
    }
    let index = match index_bytes {
        Some(data) => data,
        None => return Err("bundle has no offline index".to_string()),
    };
    let text = std::str::from_utf8(index).map_err(|_| "offline index is not UTF-8".to_string())?;
    let re = Regex::new(r#"(?i)href\s*=\s*"([^"]+)""#).map_err(|e| e.to_string())?;
    for caps in re.captures_iter(text) {
        let href = caps.get(1).map(|m| m.as_str()).unwrap_or("");
        if href.starts_with('#')
            || href.starts_with("//")
            || href.starts_with("http:")
            || href.starts_with("https:")
            || href.starts_with("mailto:")
        {
            continue;
        }
        let rel = bundle_safe_relpath(href)?;
        if !content.contains_key(&rel) {
            return Err(format!("offline index links to a missing file: {href}"));
        }
    }
    Ok(())
}

fn bundle_check_published_metadata(bundle_dir: &Path, manifest: &Value) -> R<Vec<u8>> {
    let sums = fs::read(bundle_dir.join("SHA256SUMS"))
        .map_err(|e| format!("cannot read published metadata: {e}"))?;
    let manifest_raw = fs::read(bundle_dir.join("MANIFEST.json"))
        .map_err(|e| format!("cannot read published metadata: {e}"))?;
    let manifest_sum = fs::read_to_string(bundle_dir.join("MANIFEST.sha256"))
        .map_err(|e| format!("cannot read published metadata: {e}"))?;
    let latest = fs::read_to_string(bundle_dir.join("latest"))
        .map_err(|e| format!("cannot read published metadata: {e}"))?;
    let latest_raw = fs::read_to_string(bundle_dir.join("latest.json"))
        .map_err(|e| format!("cannot read published metadata: {e}"))?;
    let parsed_sums = parse_sums(&sums)?;
    if canonical_sums(&parsed_sums) != sums {
        return Err("SHA256SUMS is not canonical (order/format changed)".to_string());
    }
    let tree_digest = manifest.get("tree_digest").and_then(Value::as_str).unwrap_or("");
    if sha256_hex(&sums) != tree_digest {
        return Err("SHA256SUMS does not match the signed tree digest".to_string());
    }
    if manifest_sum.trim() != format!("{}  MANIFEST.json", sha256_hex(&manifest_raw)) {
        return Err("MANIFEST.sha256 does not match MANIFEST.json".to_string());
    }
    let bundle_name = manifest.get("bundle").and_then(Value::as_str).unwrap_or("");
    if latest.trim() != bundle_name {
        return Err("latest pointer does not name the published bundle".to_string());
    }
    let pointer: Value = serde_json::from_str(&latest_raw)
        .map_err(|e| format!("latest.json is invalid: {e}"))?;
    for field in ["bundle", "tree_digest", "source_commit"] {
        if pointer.get(field) != manifest.get(field) {
            return Err(format!("latest.json {field} disagrees with the manifest"));
        }
    }
    Ok(sums)
}

fn manifest_advisory_ids(manifest: &Value) -> Vec<String> {
    manifest
        .get("advisory_ids")
        .and_then(Value::as_array)
        .map(|items| items.iter().map(py_str_value).collect())
        .unwrap_or_default()
}

fn bundle_verify(
    bundle_dir: &Path,
    expected_revision: Option<&str>,
    verify_command: Option<&str>,
    require_signature: bool,
) -> R<Value> {
    let manifest = bundle_load_manifest(bundle_dir)?;
    let revision = manifest.get("source_commit").and_then(Value::as_str).unwrap_or("").to_string();
    if let Some(expected) = expected_revision {
        if revision != expected {
            return Err(format!("source revision {revision} != expected {expected}"));
        }
    }
    let sums = bundle_check_published_metadata(bundle_dir, &manifest)?;
    let temp = make_temp_dir("offline-bundle-verify-")?;
    let check_result: R<()> = (|| {
        let files = bundle_extract(bundle_dir, &manifest, &temp)?;
        let metadata: BTreeSet<&str> = ["SHA256SUMS", "MANIFEST.json"].into_iter().collect();
        let content: Vec<(String, Vec<u8>)> = files
            .iter()
            .filter(|(rel, _)| !metadata.contains(rel.as_str()))
            .cloned()
            .collect();
        let digest_map: BTreeMap<String, String> = content
            .iter()
            .map(|(rel, data)| (rel.clone(), sha256_hex(data)))
            .collect();
        if canonical_sums(&digest_map) != sums {
            return Err("extracted content does not match SHA256SUMS".to_string());
        }
        let file_count_ok = manifest.get("file_count").and_then(Value::as_u64) == Some(content.len() as u64);
        let total: usize = content.iter().map(|(_, data)| data.len()).sum();
        let total_ok = manifest.get("total_bytes").and_then(Value::as_u64) == Some(total as u64);
        if !file_count_ok || !total_ok {
            return Err("extracted content counts do not match the manifest".to_string());
        }
        let inner_sums = files
            .iter()
            .find(|(rel, _)| rel == "SHA256SUMS")
            .map(|(_, data)| data.clone());
        if inner_sums.as_deref() != Some(sums.as_slice()) {
            return Err("SHA256SUMS inside the bundle differs from the signed copy".to_string());
        }
        check_offline_html(&content)?;
        bundle_check_index_links(&files)?;
        let mut expected_ids = manifest_advisory_ids(&manifest);
        expected_ids.sort();
        if bundle_advisory_ids_from_files(&content)? != expected_ids {
            return Err("bundle advisories differ from the manifest advisory IDs".to_string());
        }
        Ok(())
    })();
    let _ = fs::remove_dir_all(&temp);
    check_result?;
    let signature = match manifest.get("signature_file") {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Null) | None => String::new(),
        Some(other) => other.to_string(),
    };
    if !signature.is_empty() {
        let sig_path = bundle_dir.join(&signature);
        if !sig_path.is_file() {
            return Err(format!("signature file is missing: {signature}"));
        }
        if let Some(command) = verify_command {
            let mut tokens = BTreeMap::new();
            tokens.insert("sig", sig_path.display().to_string());
            tokens.insert("file", bundle_dir.join("SHA256SUMS").display().to_string());
            bundle_run_template(command, &tokens)?;
        } else if require_signature {
            return Err("signature present but --verify-command was not supplied".to_string());
        }
    } else if require_signature {
        return Err("bundle is unsigned and --require-signature was set".to_string());
    }
    Ok(manifest)
}

fn bundle_check_parity(bundle_dir: &Path, feed_dir: &Path, expected_revision: Option<&str>) -> R<Value> {
    let manifest = bundle_load_manifest(bundle_dir)?;
    let revision = manifest.get("source_commit").and_then(Value::as_str).unwrap_or("").to_string();
    if let Some(expected) = expected_revision {
        if revision != expected {
            return Err(format!("source revision {revision} != expected {expected}"));
        }
    }
    let (feed_files, feed_ids) = bundle_read_feed(feed_dir)?;
    let mut expected_ids = manifest_advisory_ids(&manifest);
    expected_ids.sort();
    if feed_ids != expected_ids {
        return Err("advisory IDs in the feed snapshot differ from the bundle manifest".to_string());
    }
    let sums_raw = fs::read(bundle_dir.join("SHA256SUMS"))
        .map_err(|e| format!("cannot read bundle SHA256SUMS: {e}"))?;
    let sums = parse_sums(&sums_raw)?;
    for (rel, data) in &feed_files {
        if sums.get(rel) != Some(&sha256_hex(data)) {
            return Err(format!("feed file {rel} differs from the bundled revision"));
        }
    }
    Ok(json!({
        "revision": revision,
        "advisory_ids": feed_ids,
        "feed_files": feed_files.len()
    }))
}

fn mock_sign_cli(args: &[String]) -> i32 {
    if args.len() != 2 {
        eprintln!("mock signer requires file and sig paths");
        return 2;
    }
    let data = match fs::read(&args[0]) {
        Ok(d) => d,
        Err(e) => {
            eprintln!("mock signer: {e}");
            return 1;
        }
    };
    let mut payload = b"key".to_vec();
    payload.extend_from_slice(&data);
    let signature = format!("TESTSIG:{}\n", sha256_hex(&payload));
    match fs::write(&args[1], signature) {
        Ok(()) => 0,
        Err(e) => {
            eprintln!("mock signer: {e}");
            1
        }
    }
}

fn mock_verify_cli(args: &[String]) -> i32 {
    if args.len() != 2 {
        eprintln!("mock verifier requires sig and file paths");
        return 2;
    }
    let sig = match fs::read_to_string(&args[0]) {
        Ok(s) => s.trim().to_string(),
        Err(_) => {
            eprintln!("mock verifier: cannot read signature");
            return 1;
        }
    };
    let data = match fs::read(&args[1]) {
        Ok(d) => d,
        Err(_) => {
            eprintln!("mock verifier: cannot read file");
            return 1;
        }
    };
    let mut payload = b"key".to_vec();
    payload.extend_from_slice(&data);
    let expected = format!("TESTSIG:{}", sha256_hex(&payload));
    if sig == expected { 0 } else { 1 }
}

fn make_self_test_input<'a>(
    revision: &'a str,
    static_dir: &'a Path,
    template: &'a Path,
    key: &'a Path,
    out: &'a Path,
    sign: Option<&'a str>,
    feed_dir: &'a Path,
) -> BundleBuildInput<'a> {
    BundleBuildInput {
        feed_dir,
        static_dir,
        template,
        out_dir: out,
        source_commit: revision,
        publication_date: "2026-11-23",
        sign_command: sign,
        public_key: Some(key),
        key_fingerprint: Some("ABCDEF0123456789"),
    }
}

fn build_offline_bundle_self_test() -> i32 {
    let result: R<()> = (|| {
        let revision = "a".repeat(40);
        let root = make_temp_dir("offline-bundle-selftest-")?;
        let cleanup = |root: &Path| {
            let _ = fs::remove_dir_all(root);
        };
        let work = (|| -> R<()> {
            let feed = root.join("feed");
            fs::create_dir_all(feed.join("csaf").join("2026")).map_err(|e| e.to_string())?;
            fs::create_dir_all(feed.join("osv")).map_err(|e| e.to_string())?;
            for number in ["0001", "0002"] {
                let advisory = format!("GBSA-2026-{number}");
                let csaf = json!({
                    "document": {
                        "tracking": {"id": advisory, "current_release_date": "2026-11-23T00:00:00Z"},
                        "title": format!("Example advisory {number}")
                    }
                });
                let osv = json!({"id": advisory, "summary": format!("Example advisory {number}")});
                fs::write(feed.join("csaf/2026").join(format!("{advisory}.json")), json_pretty(&csaf))
                    .map_err(|e| e.to_string())?;
                fs::write(feed.join("osv").join(format!("{advisory}.json")), json_pretty(&osv))
                    .map_err(|e| e.to_string())?;
            }
            fs::write(
                feed.join("csaf").join("changes.csv"),
                "path,date\n2026/GBSA-2026-0001.json,2026-11-23\n",
            )
            .map_err(|e| e.to_string())?;
            let exe = env::current_exe().map_err(|e| e.to_string())?;
            let exe_str = shlex_quote(&exe.display().to_string());
            let sign_cmd = format!("{exe_str} __mock-sign {{file}} {{sig}}");
            let verify_cmd = format!("{exe_str} __mock-verify {{sig}} {{file}}");
            let key = root.join("release.pub.asc");
            fs::write(&key, "-----BEGIN PGP PUBLIC KEY BLOCK-----\ntest\n-----END PGP PUBLIC KEY BLOCK-----\n")
                .map_err(|e| e.to_string())?;
            let out1 = root.join("out1");
            let out2 = root.join("out2");
            let static_dir = repo_root().join("security").join("offline");
            let template = static_dir.join("index.template.html");
            let first = bundle_build(&make_self_test_input(revision.as_str(), &static_dir, &template, &key, &out1, Some(sign_cmd.as_str()), &feed))?;
            let second = bundle_build(&make_self_test_input(revision.as_str(), &static_dir, &template, &key, &out2, Some(sign_cmd.as_str()), &feed))?;
            if first != second {
                return Err("self-test: builds are not deterministic".to_string());
            }
            bundle_verify(&out1, Some(revision.as_str()), Some(verify_cmd.as_str()), true)?;
            let parity = bundle_check_parity(&out1, &feed, Some(revision.as_str()))?;
            let ids = parity.get("advisory_ids").and_then(Value::as_array).cloned().unwrap_or_default();
            if ids != vec![json!("GBSA-2026-0001"), json!("GBSA-2026-0002")] {
                return Err("self-test: wrong advisory IDs".to_string());
            }
            let unsigned = root.join("unsigned");
            bundle_build(&make_self_test_input(revision.as_str(), &static_dir, &template, &key, &unsigned, None, &feed))?;
            bundle_verify(&unsigned, Some(revision.as_str()), None, false)?;
            if bundle_verify(&unsigned, Some(revision.as_str()), None, true).is_ok() {
                return Err("self-test: unsigned bundle passed --require-signature".to_string());
            }
            let bad_feed = root.join("bad-feed");
            copy_dir_all(&feed, &bad_feed)?;
            fs::write(
                bad_feed.join("notice.html"),
                "<link rel=\"stylesheet\" href=\"https://cdn.example.org/x.css\">",
            )
            .map_err(|e| e.to_string())?;
            if bundle_build(&make_self_test_input(revision.as_str(), &static_dir, &template, &key, &root.join("bad-out"), Some(sign_cmd.as_str()), &bad_feed)).is_ok() {
                return Err("self-test: remote HTML asset was accepted".to_string());
            }
            for name in ["SHA256SUMS", "MANIFEST.json", "latest", "SHA256SUMS.sig"] {
                let tampered = root.join(format!("tamper-{name}"));
                copy_dir_all(&out1, &tampered)?;
                let target = tampered.join(name);
                let raw = fs::read(&target).map_err(|e| e.to_string())?;
                let new_raw: Vec<u8> = if name == "SHA256SUMS.sig" {
                    b"BADSIG\n".to_vec()
                } else {
                    let mut replaced = raw.clone();
                    let mut done = false;
                    for byte in replaced.iter_mut() {
                        if *byte == b'a' {
                            *byte = b'b';
                            done = true;
                            break;
                        }
                    }
                    if !done {
                        if let Some(last) = replaced.last_mut() {
                            *last ^= 1;
                        }
                    }
                    replaced
                };
                fs::write(&target, new_raw).map_err(|e| e.to_string())?;
                if bundle_verify(&tampered, Some(revision.as_str()), Some(verify_cmd.as_str()), true).is_ok() {
                    return Err(format!("self-test: tampered {name} was accepted"));
                }
            }
            let drifted = root.join("drifted-feed");
            copy_dir_all(&feed, &drifted)?;
            fs::write(
                drifted.join("osv").join("GBSA-2026-0003.json"),
                serde_json::to_string(&json!({"id": "GBSA-2026-0003"})).map_err(|e| e.to_string())?,
            )
            .map_err(|e| e.to_string())?;
            if bundle_check_parity(&out1, &drifted, Some(revision.as_str())).is_ok() {
                return Err("self-test: feed drift was accepted".to_string());
            }
            Ok(())
        })();
        cleanup(&root);
        work
    })();
    match result {
        Ok(()) => {
            println!("offline bundle self-test: ok (offline, deterministic, signed, tamper-evident, parity)");
            0
        }
        Err(error) => {
            eprintln!("error: {error}");
            1
        }
    }
}

fn build_offline_bundle_help() {
    println!("usage: security-tools build-offline-bundle [--self-test] [--offline] <command> ...");
    println!("commands: build, verify, check-parity");
}

fn build_offline_bundle_cli(args: &[String]) -> i32 {
    let mut self_test = false;
    let mut offline = false;
    let mut index = 0usize;
    while index < args.len() {
        let arg = &args[index];
        if arg == "--self-test" {
            self_test = true;
            index += 1;
        } else if arg == "--offline" {
            offline = true;
            index += 1;
        } else {
            break;
        }
    }
    let _ = offline;
    if index >= args.len() {
        if self_test {
            return build_offline_bundle_self_test();
        }
        build_offline_bundle_help();
        return 2;
    }
    let command = args[index].clone();
    let rest = &args[index + 1..];
    if command != "build" && command != "verify" && command != "check-parity" {
        return usage_error("build-offline-bundle", &format!("invalid choice: {command}"));
    }
    let mut options: BTreeMap<String, String> = BTreeMap::new();
    let mut flags: BTreeSet<String> = BTreeSet::new();
    let mut i = 0usize;
    let value_options: Vec<&str> = match command.as_str() {
        "build" => vec!["feed-dir", "static-dir", "template", "out", "source-commit", "publication-date", "sign-command", "public-key", "key-fingerprint"],
        "verify" => vec!["bundle", "expected-revision", "verify-command"],
        _ => vec!["bundle", "feed-dir", "expected-revision"],
    };
    if value_options.is_empty() {
        return usage_error("build-offline-bundle", "invalid command");
    }
    while i < rest.len() {
        let arg = &rest[i];
        if !arg.starts_with("--") {
            return usage_error("build-offline-bundle", &format!("unrecognized arguments: {arg}"));
        }
        let body = &arg[2..];
        let (name, inline) = match body.split_once('=') {
            Some((n, v)) => (n.to_string(), Some(v.to_string())),
            None => (body.to_string(), None),
        };
        if name == "require-signature" && command == "verify" {
            flags.insert(name);
            i += 1;
            continue;
        }
        if !value_options.contains(&name.as_str()) {
            return usage_error("build-offline-bundle", &format!("unrecognized arguments: {arg}"));
        }
        let value = match inline {
            Some(v) => {
                i += 1;
                v
            }
            None => {
                match rest.get(i + 1) {
                    Some(v) => {
                        i += 2;
                        v.clone()
                    }
                    None => return usage_error("build-offline-bundle", &format!("--{name} expected one argument")),
                }
            }
        };
        options.insert(name, value);
    }
    if self_test {
        return build_offline_bundle_self_test();
    }
    let result: R<i32> = (|| {
        if command == "verify" {
            let bundle = options.get("bundle").ok_or_else(|| "USAGE:the following arguments are required: --bundle".to_string())?;
            let expected = options.get("expected-revision").map(|s| s.as_str());
            let verify_command = options.get("verify-command").map(|s| s.as_str());
            let require_signature = flags.contains("require-signature");
            let manifest = bundle_verify(Path::new(bundle.as_str()), expected, verify_command, require_signature)?;
            let bundle_name = manifest.get("bundle").and_then(Value::as_str).unwrap_or("");
            let commit = manifest.get("source_commit").and_then(Value::as_str).unwrap_or("");
            println!("verified {bundle_name} at revision {commit}");
            let sig_present = manifest.get("signature_file").map(is_truthy).unwrap_or(false);
            if sig_present && verify_command.is_none() {
                eprintln!("warning: signature present but not verified; pass --verify-command or use --require-signature");
            }
            return Ok(0);
        }
        if command == "check-parity" {
            let bundle = options.get("bundle").ok_or_else(|| "USAGE:the following arguments are required: --bundle".to_string())?;
            let feed_dir = options.get("feed-dir").ok_or_else(|| "USAGE:the following arguments are required: --feed-dir".to_string())?;
            let expected = options.get("expected-revision").map(|s| s.as_str());
            let result = bundle_check_parity(Path::new(bundle.as_str()), Path::new(feed_dir.as_str()), expected)?;
            println!("{}", json_default(&result));
            return Ok(0);
        }
        let feed_dir = options.get("feed-dir").ok_or_else(|| "USAGE:the following arguments are required: --feed-dir".to_string())?;
        let out_dir = options.get("out").ok_or_else(|| "USAGE:the following arguments are required: --out".to_string())?;
        let source_commit = options.get("source-commit").ok_or_else(|| "USAGE:the following arguments are required: --source-commit".to_string())?;
        let static_default = repo_root().join("security").join("offline");
        let static_dir = match options.get("static-dir") {
            Some(v) => PathBuf::from(v.as_str()),
            None => static_default.clone(),
        };
        let template = match options.get("template") {
            Some(v) => PathBuf::from(v.as_str()),
            None => static_default.join("index.template.html"),
        };
        let publication_date = match options.get("publication-date") {
            Some(v) if !v.is_empty() => v.clone(),
            _ => today_utc(),
        };
        let public_key = options.get("public-key").map(|v| PathBuf::from(v.as_str()));
        let sign_command = options.get("sign-command").map(|s| s.as_str());
        let key_fingerprint = options.get("key-fingerprint").map(|s| s.as_str());
        let input = BundleBuildInput {
            feed_dir: Path::new(feed_dir.as_str()),
            static_dir: &static_dir,
            template: &template,
            out_dir: Path::new(out_dir.as_str()),
            source_commit: source_commit.as_str(),
            publication_date: publication_date.as_str(),
            sign_command,
            public_key: public_key.as_deref(),
            key_fingerprint,
        };
        let manifest = bundle_build(&input)?;
        println!("{}", json_default(&manifest));
        Ok(0)
    })();
    match result {
        Ok(code) => code,
        Err(error) => {
            if let Some(msg) = error.strip_prefix("USAGE:") {
                return usage_error("build-offline-bundle", msg);
            }
            eprintln!("error: {error}");
            1
        }
    }
}

// ---------------------------------------------------------------------------
// osv_records.py
// ---------------------------------------------------------------------------

const OSV_SCHEMA: &str = "1.4.0";
const OPENVEX_CONTEXT: &str = "https://openvex.dev/ns/v0.2.0";

fn is_vex_justification(value: &str) -> bool {
    matches!(
        value,
        "component_not_present"
            | "vulnerable_code_not_present"
            | "vulnerable_code_not_in_execute_path"
            | "vulnerable_code_cannot_be_controlled_by_adversary"
            | "inline_mitigations_already_exist"
    )
}

fn osv_date(value: &str, label: &str) -> R<String> {
    if value.chars().count() != 10 {
        return Err(format!("{label}: expected YYYY-MM-DD, got {}", py_repr(value)));
    }
    let parts: Vec<&str> = value.split('-').collect();
    if parts.len() != 3 {
        return Err(format!("{label}: invalid date {}", py_repr(value)));
    }
    let year: i64 = match parts[0].parse() {
        Ok(v) => v,
        Err(_) => return Err(format!("{label}: invalid date {}", py_repr(value))),
    };
    let month: i64 = match parts[1].parse() {
        Ok(v) => v,
        Err(_) => return Err(format!("{label}: invalid date {}", py_repr(value))),
    };
    let day: i64 = match parts[2].parse() {
        Ok(v) => v,
        Err(_) => return Err(format!("{label}: invalid date {}", py_repr(value))),
    };
    if !(1970..=9999).contains(&year) || !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return Err(format!("{label}: out-of-range date {}", py_repr(value)));
    }
    Ok(value.to_string())
}

fn osv_timestamp(value: &str, label: &str) -> R<String> {
    Ok(format!("{}T00:00:00Z", osv_date(value, label)?))
}

fn osv_safe_id(value: &str, label: &str) -> R<String> {
    if value.is_empty() {
        return Err(format!("{label}: empty identifier"));
    }
    if value.contains('/') || value.contains('\\') || value.contains('\0') || value.contains("..") {
        return Err(format!("{label}: unsafe identifier {}", py_repr(value)));
    }
    let valid = value
        .chars()
        .all(|c| c.is_ascii() && (c.is_ascii_alphanumeric() || c == '-' || c == '.' || c == '_'));
    if !valid {
        return Err(format!("{label}: identifier outside the OSV token alphabet: {}", py_repr(value)));
    }
    Ok(value.to_string())
}

fn osv_record_id(record: &Value) -> String {
    record.get("id").and_then(Value::as_str).unwrap_or("").to_string()
}

fn osv_severity(record: &Value) -> R<Vec<Value>> {
    let mut entries = Vec::new();
    let list = match record.get("cvss") {
        Some(Value::Array(items)) => items.clone(),
        None => Vec::new(),
        _ => return Err(format!("{}: invalid CVSS vector", osv_record_id(record))),
    };
    for item in &list {
        let obj = match item.as_object() {
            Some(o) => o,
            None => return Err(format!("{}: invalid CVSS vector", osv_record_id(record))),
        };
        let vector_val = obj.get("vector").cloned().unwrap_or_else(|| json!(""));
        let version_val = obj.get("version").cloned().unwrap_or_else(|| json!(""));
        let vector = match vector_val.as_str() {
            Some(s) if s.starts_with("CVSS:") => s,
            _ => return Err(format!("{}: invalid CVSS vector", osv_record_id(record))),
        };
        let version = version_val.as_str().unwrap_or("");
        let kind = if version == "4.0" {
            "CVSS_V4"
        } else if version == "3.0" || version == "3.1" {
            "CVSS_V3"
        } else {
            return Err(format!(
                "{}: unsupported CVSS version {}",
                osv_record_id(record),
                value_repr(&version_val)
            ));
        };
        entries.push(json!({"type": kind, "score": vector}));
    }
    Ok(entries)
}

fn is_null_or_absent(v: Option<&Value>) -> bool {
    match v {
        None | Some(Value::Null) => true,
        _ => false,
    }
}

fn osv_ranges(record: &Value) -> R<Vec<Value>> {
    let mut ranges = Vec::new();
    let items = match record.get("affected_versions") {
        Some(Value::Array(items)) => items.clone(),
        None => Vec::new(),
        _ => return Err(format!("{}: no affected version ranges", osv_record_id(record))),
    };
    for item in &items {
        let obj = match item.as_object() {
            Some(o) => o,
            None => return Err(format!("{}: affected version has no bound", osv_record_id(record))),
        };
        let introduced = obj.get("introduced");
        let fixed = obj.get("fixed");
        let range_val = obj.get("range");
        if is_null_or_absent(introduced) && is_null_or_absent(fixed) && !range_val.map(is_truthy).unwrap_or(false) {
            return Err(format!("{}: affected version has no bound", osv_record_id(record)));
        }
        let mut events = Vec::new();
        let introduced_value = match introduced {
            Some(Value::Null) | None => json!("0"),
            Some(v) => v.clone(),
        };
        events.push(json!({"introduced": introduced_value}));
        if let Some(fixed_val) = fixed {
            if *fixed_val != Value::Null {
                events.push(json!({"fixed": fixed_val}));
            }
        }
        let mut entry = Map::new();
        entry.insert("type".to_string(), json!("SEMVER"));
        entry.insert("events".to_string(), Value::Array(events));
        if let Some(range_value) = range_val {
            if is_truthy(range_value) {
                entry.insert("database_specific".to_string(), json!({"authored_range": range_value}));
            }
        }
        ranges.push(Value::Object(entry));
    }
    if ranges.is_empty() {
        return Err(format!("{}: no affected version ranges", osv_record_id(record)));
    }
    Ok(ranges)
}

fn osv_references(record: &Value, base: &str) -> R<Vec<Value>> {
    let id = record.get("id").and_then(Value::as_str).unwrap_or("");
    let canonical = format!("{base}/advisories/{id}");
    let mut urls: Vec<Value> = record
        .get("references")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    if !urls.iter().any(|u| u.as_str() == Some(canonical.as_str())) {
        urls.insert(0, json!(canonical));
    }
    let mut refs = vec![json!({"type": "ADVISORY", "url": canonical})];
    for url in urls {
        if url.as_str() == Some(canonical.as_str()) {
            continue;
        }
        refs.push(json!({"type": "WEB", "url": url}));
    }
    Ok(refs)
}

fn osv_build_osv(record: &Value, base: &str) -> R<Value> {
    let id_val = record
        .get("id")
        .and_then(Value::as_str)
        .ok_or_else(|| "advisory id: empty identifier".to_string())?;
    let advisory_id = osv_safe_id(id_val, "advisory id")?;
    let published_raw = record
        .get("published")
        .and_then(Value::as_str)
        .ok_or_else(|| format!("{advisory_id}.published: expected YYYY-MM-DD, got None"))?;
    let published = osv_timestamp(published_raw, &format!("{advisory_id}.published"))?;
    let updated_raw = record
        .get("updated")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .unwrap_or(published_raw);
    let modified = osv_timestamp(updated_raw, &format!("{advisory_id}.updated"))?;
    let title = record
        .get("title")
        .and_then(Value::as_str)
        .ok_or_else(|| format!("{advisory_id}: advisory is missing title"))?;
    let summary = record
        .get("summary")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .unwrap_or(title);
    let component = record.get("component").and_then(Value::as_str).unwrap_or("");
    let product = record.get("product").and_then(Value::as_str).unwrap_or("");
    let severity_label = record.get("severity").and_then(Value::as_str).unwrap_or("");
    let remediation = record
        .get("remediation")
        .and_then(Value::as_object)
        .and_then(|m| m.get("recommended_version"))
        .and_then(Value::as_str)
        .unwrap_or("");
    let mut database_specific = Map::new();
    database_specific.insert("source".to_string(), json!("General Bots Security Bulletin"));
    database_specific.insert("cwe".to_string(), record.get("cwe").and_then(Value::as_array).cloned().map(Value::Array).unwrap_or_else(|| json!([])));
    database_specific.insert("canonical".to_string(), json!(format!("{base}/advisories/{advisory_id}")));
    database_specific.insert("remediation".to_string(), json!(remediation));
    if record.get("updated").map(is_truthy).unwrap_or(false) {
        let revisions = record.get("revisions").and_then(Value::as_array).cloned().unwrap_or_default();
        let mut rev_out = Vec::new();
        for item in revisions {
            let date = item.get("date").cloned().unwrap_or(Value::Null);
            let summary = item.get("summary").cloned().unwrap_or(Value::Null);
            rev_out.push(json!({"date": date, "summary": summary}));
        }
        database_specific.insert("revisions".to_string(), Value::Array(rev_out));
    }
    Ok(json!({
        "schema_version": OSV_SCHEMA,
        "id": advisory_id,
        "published": published,
        "modified": modified,
        "summary": title,
        "details": summary,
        "severity": osv_severity(record)?,
        "affected": [{
            "package": {"ecosystem": "GeneralBots", "name": component},
            "ranges": osv_ranges(record)?,
            "versions": [],
            "database_specific": {"product": product, "severity": severity_label}
        }],
        "references": osv_references(record, base)?,
        "database_specific": Value::Object(database_specific)
    }))
}

fn osv_load_vex_source(path: &Path) -> R<Value> {
    let raw = fs::read_to_string(path).map_err(|e| format!("cannot read VEX source: {e}"))?;
    let source: Value = serde_json::from_str(&raw).map_err(|e| format!("VEX source is not JSON: {e}"))?;
    let obj = match source.as_object() {
        Some(o) => o,
        None => return Err("VEX source has no statements array".to_string()),
    };
    let statements = match obj.get("statements").and_then(Value::as_array) {
        Some(list) => list,
        None => return Err("VEX source has no statements array".to_string()),
    };
    if statements.is_empty() {
        return Err("VEX source has no statements".to_string());
    }
    for statement in statements {
        let stmt = match statement.as_object() {
            Some(s) => s,
            None => return Err("VEX statement is not an object".to_string()),
        };
        let id_raw = stmt.get("id").and_then(Value::as_str).unwrap_or("");
        let statement_id = osv_safe_id(id_raw, "VEX id")?;
        let cve = match stmt.get("cve").and_then(Value::as_str) {
            Some(s) if s.starts_with("CVE-") => s,
            _ => return Err(format!("{statement_id}: missing CVE identifier")),
        };
        let _ = cve;
        if stmt.get("status").and_then(Value::as_str) != Some("not_affected") {
            return Err(format!("{statement_id}: only not_affected claims are published"));
        }
        let justification = stmt.get("justification").and_then(Value::as_str).unwrap_or("");
        if !is_vex_justification(justification) {
            return Err(format!("{statement_id}: invalid justification"));
        }
        let reason = match stmt.get("reason").and_then(Value::as_str) {
            Some(r) if r.trim().chars().count() >= 20 => r,
            _ => return Err(format!("{statement_id}: reason is too short to be meaningful")),
        };
        let _ = reason;
        let published = stmt.get("published").and_then(Value::as_str).unwrap_or("");
        osv_date(published, &format!("{statement_id}.published"))?;
        let updated = stmt.get("updated").and_then(Value::as_str).unwrap_or("");
        osv_date(updated, &format!("{statement_id}.updated"))?;
        let products = match stmt.get("products").and_then(Value::as_array) {
            Some(p) if !p.is_empty() => p,
            _ => return Err(format!("{statement_id}: no products")),
        };
        for product in products {
            let pobj = match product.as_object() {
                Some(o) if o.get("name").map(is_truthy).unwrap_or(false) => o,
                _ => return Err(format!("{statement_id}: invalid product")),
            };
            let purl = pobj.get("purl").and_then(Value::as_str).unwrap_or("");
            if !purl.starts_with("pkg:") {
                return Err(format!("{statement_id}: product needs a purl"));
            }
            let version_range = pobj.get("version_range").and_then(Value::as_str).unwrap_or("");
            if version_range.trim().is_empty() {
                return Err(format!("{statement_id}: product needs a precise version range"));
            }
        }
    }
    Ok(source)
}

fn osv_int_value(v: &Value) -> R<i64> {
    if let Some(i) = v.as_i64() {
        return Ok(i);
    }
    if let Some(u) = v.as_u64() {
        return i64::try_from(u).map_err(|_| "invalid revision".to_string());
    }
    if let Some(f) = v.as_f64() {
        return Ok(f as i64);
    }
    if let Some(s) = v.as_str() {
        return s.parse::<i64>().map_err(|_| "invalid revision".to_string());
    }
    Err("invalid revision".to_string())
}

fn osv_build_openvex(statement: &Value, base: &str) -> R<Value> {
    let stmt = statement
        .as_object()
        .ok_or_else(|| "VEX statement is not an object".to_string())?;
    let id_raw = stmt.get("id").and_then(Value::as_str).unwrap_or("");
    let statement_id = osv_safe_id(id_raw, "VEX id")?;
    let published_raw = stmt.get("published").and_then(Value::as_str).unwrap_or("");
    let published = osv_timestamp(published_raw, &format!("{statement_id}.published"))?;
    let updated_raw = stmt.get("updated").and_then(Value::as_str).unwrap_or("");
    let updated = osv_timestamp(updated_raw, &format!("{statement_id}.updated"))?;
    let products = stmt
        .get("products")
        .and_then(Value::as_array)
        .cloned()
        .ok_or_else(|| format!("{statement_id}: no products"))?;
    let mut scope_parts = Vec::new();
    for item in &products {
        let name = item.get("name").and_then(Value::as_str).unwrap_or("");
        let version_range = item.get("version_range").and_then(Value::as_str).unwrap_or("");
        let purl = item.get("purl").and_then(Value::as_str).unwrap_or("");
        scope_parts.push(format!("{name} {version_range} ({purl})"));
    }
    let scopes = scope_parts.join("; ");
    let cve = stmt.get("cve").and_then(Value::as_str).unwrap_or("");
    let reason = stmt.get("reason").and_then(Value::as_str).unwrap_or("");
    let revision_val = stmt.get("revision").cloned().unwrap_or(Value::Null);
    let version = osv_int_value(&revision_val)?;
    let purls: Vec<Value> = products
        .iter()
        .map(|item| item.get("purl").cloned().unwrap_or(Value::Null))
        .collect();
    let references = stmt
        .get("references")
        .and_then(Value::as_array)
        .cloned()
        .map(Value::Array)
        .unwrap_or_else(|| json!([]));
    Ok(json!({
        "@context": OPENVEX_CONTEXT,
        "@id": format!("{base}/vex/{statement_id}"),
        "author": "General Bots Security Team <security@generalbots.org>",
        "timestamp": published,
        "last_updated": updated,
        "version": version,
        "statements": [{
            "@id": format!("{base}/vex/{statement_id}#{cve}"),
            "vulnerability": {
                "@id": format!("https://nvd.nist.gov/vuln/detail/{cve}"),
                "name": cve,
                "description": stmt.get("description").cloned().unwrap_or(Value::Null)
            },
            "products": purls,
            "status": stmt.get("status").cloned().unwrap_or(Value::Null),
            "justification": stmt.get("justification").cloned().unwrap_or(Value::Null),
            "impact_statement": format!("{reason} Precise scope: {scopes}."),
            "database_specific": {
                "title": stmt.get("title").cloned().unwrap_or(Value::Null),
                "products": products,
                "references": references
            }
        }]
    }))
}

fn osv_osv_index(bundle: &Value, base: &str) -> R<Value> {
    let mut records = advisory_records(bundle)?.clone();
    records.sort_by(|a, b| {
        let ia = a.get("id").and_then(Value::as_str).unwrap_or("");
        let ib = b.get("id").and_then(Value::as_str).unwrap_or("");
        ia.cmp(ib)
    });
    let ids: Vec<String> = records
        .iter()
        .map(|r| r.get("id").and_then(Value::as_str).unwrap_or("").to_string())
        .collect();
    let mut modified = "1970-01-01".to_string();
    for record in &records {
        let value = record
            .get("updated")
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
            .or_else(|| record.get("published").and_then(Value::as_str))
            .unwrap_or("1970-01-01");
        if value > modified.as_str() {
            modified = value.to_string();
        }
    }
    Ok(json!({
        "schema": 1,
        "source": "botlib/src/security/advisory/data/advisories.json",
        "format": "OSV",
        "schema_version": OSV_SCHEMA,
        "base_url": format!("{base}/osv/"),
        "count": records.len(),
        "ids": ids,
        "modified": modified
    }))
}

fn osv_vex_index(source: &Value, base: &str) -> R<Value> {
    let mut statements = source
        .get("statements")
        .and_then(Value::as_array)
        .cloned()
        .ok_or_else(|| "VEX source has no statements array".to_string())?;
    statements.sort_by(|a, b| {
        let ia = a.get("id").and_then(Value::as_str).unwrap_or("");
        let ib = b.get("id").and_then(Value::as_str).unwrap_or("");
        ia.cmp(ib)
    });
    let ids: Vec<String> = statements
        .iter()
        .map(|s| s.get("id").and_then(Value::as_str).unwrap_or("").to_string())
        .collect();
    let cves: Vec<String> = statements
        .iter()
        .map(|s| s.get("cve").and_then(Value::as_str).unwrap_or("").to_string())
        .collect();
    Ok(json!({
        "schema": 1,
        "format": "OpenVEX",
        "context": OPENVEX_CONTEXT,
        "base_url": format!("{base}/vex/"),
        "count": statements.len(),
        "ids": ids,
        "cves": cves
    }))
}

fn osv_write(directory: &Path, name: &str, document: &Value) -> R<()> {
    osv_safe_id(name, "output file name")?;
    fs::create_dir_all(directory).map_err(|e| e.to_string())?;
    let target = directory.join(name);
    let payload = format!("{}\n", json_pretty(document)).into_bytes();
    let temp_name = format!("{name}.tmp");
    let temp = directory.join(temp_name);
    fs::write(&temp, payload).map_err(|e| e.to_string())?;
    fs::rename(&temp, &target).map_err(|e| e.to_string())
}

fn osv_generate(
    osv_dir: &Path,
    vex_dir: &Path,
    bundle: &Value,
    source: &Value,
    base: &str,
) -> R<Vec<String>> {
    let advisories = advisory_records(bundle)?.clone();
    let mut osv_records: Vec<(String, Value)> = Vec::new();
    for record in &advisories {
        let id = record.get("id").and_then(Value::as_str).unwrap_or("").to_string();
        let document = osv_build_osv(record, base)?;
        osv_records.push((id, document));
    }
    let statements = source
        .get("statements")
        .and_then(Value::as_array)
        .cloned()
        .ok_or_else(|| "VEX source has no statements array".to_string())?;
    let mut vex_records: Vec<(String, Value)> = Vec::new();
    for item in &statements {
        let id = item.get("id").and_then(Value::as_str).unwrap_or("").to_string();
        let document = osv_build_openvex(item, base)?;
        vex_records.push((id, document));
    }
    let osv_ids: BTreeSet<String> = osv_records.iter().map(|(id, _)| id.clone()).collect();
    if osv_ids.len() != advisories.len() {
        return Err("duplicate advisory ids in canonical bundle".to_string());
    }
    let vex_ids: BTreeSet<String> = vex_records.iter().map(|(id, _)| id.clone()).collect();
    if vex_ids.len() != statements.len() {
        return Err("duplicate VEX ids in VEX source".to_string());
    }
    for (advisory_id, document) in &osv_records {
        if document.get("id").and_then(Value::as_str) != Some(advisory_id.as_str()) {
            return Err(format!("{advisory_id}: OSV id drift"));
        }
    }
    let mut files = Vec::new();
    for (advisory_id, document) in &osv_records {
        osv_write(osv_dir, &format!("{advisory_id}.json"), document)?;
        files.push(format!("osv/{advisory_id}.json"));
    }
    osv_write(osv_dir, "index.json", &osv_osv_index(bundle, base)?)?;
    files.push("osv/index.json".to_string());
    for (vex_id, document) in &vex_records {
        osv_write(vex_dir, &format!("{vex_id}.json"), document)?;
        files.push(format!("vex/{vex_id}.json"));
    }
    osv_write(vex_dir, "index.json", &osv_vex_index(source, base)?)?;
    files.push("vex/index.json".to_string());
    files.sort();
    Ok(files)
}

// ---------------------------------------------------------------------------
// osv_sync.py
// ---------------------------------------------------------------------------

fn osv_sync_read_json(path: &Path) -> R<Value> {
    let raw = fs::read_to_string(path).map_err(|e| format!("cannot read {}: {e}", path.display()))?;
    let document: Value = serde_json::from_str(&raw).map_err(|e| format!("cannot read {}: {e}", path.display()))?;
    if !document.is_object() {
        return Err(format!("{}: expected a JSON object", path.display()));
    }
    Ok(document)
}

fn osv_glob_stems(dir: &Path, prefix: &str, suffix: &str) -> Vec<String> {
    let mut stems = Vec::new();
    if let Ok(entries) = fs::read_dir(dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_file() {
                continue;
            }
            let name = match path.file_name().and_then(|s| s.to_str()) {
                Some(n) => n,
                None => continue,
            };
            if name.starts_with(prefix) && name.ends_with(suffix) {
                stems.push(name[..name.len() - suffix.len()].to_string());
            }
        }
    }
    stems.sort();
    stems
}

fn osv_check(
    osv_dir: &Path,
    vex_dir: &Path,
    bundle: &Value,
    source: &Value,
    doc: &Path,
) -> R<Vec<String>> {
    let mut errors: Vec<String> = Vec::new();
    let mut canonical_ids: Vec<String> = advisory_records(bundle)?
        .iter()
        .map(|r| r.get("id").and_then(Value::as_str).unwrap_or("").to_string())
        .collect();
    canonical_ids.sort();
    let index_path = osv_dir.join("index.json");
    if !index_path.is_file() {
        return Ok(vec!["security/osv/index.json is missing (run osv_sync.py generate)".to_string()]);
    }
    let index = osv_sync_read_json(&index_path)?;
    let expected_ids_value = json!(canonical_ids.clone());
    if index.get("ids") != Some(&expected_ids_value) {
        errors.push("OSV index ids differ from the canonical/CSAF advisory ids".to_string());
    }
    let published_ids = osv_glob_stems(osv_dir, "GBSA-", ".json");
    if published_ids != canonical_ids {
        errors.push(format!(
            "OSV files {} do not match advisory ids {}",
            py_repr_list(&published_ids),
            py_repr_list(&canonical_ids)
        ));
    }
    let mut by_id: BTreeMap<String, Value> = BTreeMap::new();
    for record in advisory_records(bundle)? {
        let id = record.get("id").and_then(Value::as_str).unwrap_or("").to_string();
        by_id.insert(id, record.clone());
    }
    let mut common_osv: Vec<String> = canonical_ids
        .iter()
        .filter(|id| published_ids.iter().any(|p| p == *id))
        .cloned()
        .collect();
    common_osv.sort();
    for advisory_id in common_osv {
        let path = osv_dir.join(format!("{advisory_id}.json"));
        let document = osv_sync_read_json(&path)?;
        let file_name = format!("{advisory_id}.json");
        let record = match by_id.get(&advisory_id) {
            Some(r) => r,
            None => continue,
        };
        if document.get("id").and_then(Value::as_str) != Some(advisory_id.as_str()) {
            errors.push(format!("{file_name}: embedded id does not match file name"));
        }
        if document.get("schema_version").and_then(Value::as_str) != Some(OSV_SCHEMA) {
            errors.push(format!("{file_name}: wrong OSV schema_version"));
        }
        if !document.get("affected").map(is_truthy).unwrap_or(false) {
            errors.push(format!("{file_name}: no affected package/ranges"));
        }
        let expected_severity = json!(osv_severity(record)?);
        if document.get("severity") != Some(&expected_severity) {
            errors.push(format!("{file_name}: severity/CVSS differs from the canonical advisory"));
        }
        let updated_raw = record
            .get("updated")
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
            .or_else(|| record.get("published").and_then(Value::as_str))
            .unwrap_or("");
        let modified = osv_timestamp(updated_raw, "modified")?;
        if document.get("modified").and_then(Value::as_str) != Some(modified.as_str()) {
            errors.push(format!("{file_name}: modified date is stale after an advisory revision"));
        }
    }

    let mut vex_ids: Vec<String> = source
        .get("statements")
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .map(|s| s.get("id").and_then(Value::as_str).unwrap_or("").to_string())
                .collect::<Vec<String>>()
        })
        .unwrap_or_default();
    vex_ids.sort();
    let vex_index_path = vex_dir.join("index.json");
    if !vex_index_path.is_file() {
        errors.push("security/vex/index.json is missing (run osv_sync.py generate)".to_string());
    } else {
        let vex_index = osv_sync_read_json(&vex_index_path)?;
        let expected_vex_ids = json!(vex_ids.clone());
        if vex_index.get("ids") != Some(&expected_vex_ids) {
            errors.push("VEX index ids differ from the VEX source".to_string());
        }
    }
    let vex_files = osv_glob_stems(vex_dir, "GBVEX-", ".json");
    if vex_files != vex_ids {
        errors.push(format!(
            "VEX files {} do not match VEX source ids {}",
            py_repr_list(&vex_files),
            py_repr_list(&vex_ids)
        ));
    }
    let mut by_vex_id: BTreeMap<String, Value> = BTreeMap::new();
    if let Some(items) = source.get("statements").and_then(Value::as_array) {
        for item in items {
            let id = item.get("id").and_then(Value::as_str).unwrap_or("").to_string();
            by_vex_id.insert(id, item.clone());
        }
    }
    let mut common_vex: Vec<String> = vex_ids
        .iter()
        .filter(|id| vex_files.iter().any(|p| p == *id))
        .cloned()
        .collect();
    common_vex.sort();
    let mut not_affected = 0usize;
    for vex_id in common_vex {
        let path = vex_dir.join(format!("{vex_id}.json"));
        let document = osv_sync_read_json(&path)?;
        let file_name = format!("{vex_id}.json");
        let statement = match by_vex_id.get(&vex_id) {
            Some(s) => s,
            None => continue,
        };
        if document.get("@context").and_then(Value::as_str) != Some(OPENVEX_CONTEXT) {
            errors.push(format!("{file_name}: wrong OpenVEX @context"));
        }
        let updated_raw = statement.get("updated").and_then(Value::as_str).unwrap_or("");
        let expected_updated = osv_timestamp(updated_raw, "updated")?;
        if document.get("last_updated").and_then(Value::as_str) != Some(expected_updated.as_str()) {
            errors.push(format!("{file_name}: last_updated is stale after a VEX revision"));
        }
        let entries = document
            .get("statements")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        if entries.len() != 1 {
            errors.push(format!("{file_name}: expected exactly one OpenVEX statement"));
            continue;
        }
        let entry = match entries.first().and_then(Value::as_object) {
            Some(e) => e,
            None => {
                errors.push(format!("{file_name}: expected exactly one OpenVEX statement"));
                continue;
            }
        };
        let status = entry.get("status").and_then(Value::as_str).unwrap_or("");
        let justification = entry.get("justification").and_then(Value::as_str).unwrap_or("");
        if status != "not_affected" || !is_vex_justification(justification) {
            errors.push(format!("{file_name}: invalid status/justification"));
            continue;
        }
        let impact_ok = entry.get("impact_statement").and_then(Value::as_str).map(|s| !s.is_empty()).unwrap_or(false);
        let products_truthy = entry.get("products").map(is_truthy).unwrap_or(false);
        if !impact_ok || !products_truthy {
            errors.push(format!("{file_name}: missing impact statement or products"));
            continue;
        }
        let products = entry
            .get("database_specific")
            .and_then(Value::as_object)
            .and_then(|m| m.get("products"))
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        let ranges_ok = !products.is_empty()
            && products.iter().all(|item| {
                item.as_object()
                    .and_then(|m| m.get("version_range"))
                    .map(is_truthy)
                    .unwrap_or(false)
            });
        if !ranges_ok {
            errors.push(format!("{file_name}: VEX must state precise product version ranges"));
            continue;
        }
        not_affected += 1;
    }
    if not_affected < 1 {
        errors.push("no not_affected VEX example covering a dependency CVE".to_string());
    }
    if !doc.is_file() || !fs::read_to_string(doc).map(|t| t.contains("OSV")).unwrap_or(false) {
        errors.push(format!("OSV/NVD sync procedure is missing at {}", doc.display()));
    }
    Ok(errors)
}

fn osv_emit_submission(osv_dir: &Path, out: &Path, base: &str) -> R<Vec<String>> {
    let index = osv_sync_read_json(&osv_dir.join("index.json"))?;
    let ids = index
        .get("ids")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let mut records = Vec::new();
    for id in ids {
        let id_str = id.as_str().ok_or_else(|| "invalid OSV index id".to_string())?;
        let document = osv_sync_read_json(&osv_dir.join(format!("{id_str}.json")))?;
        records.push(document);
    }
    let queue = json!({
        "schema": 1,
        "target": "https://osv.dev (partner/handoff channel)",
        "method": "POST",
        "note": "Payload only. Submission is performed by the security team or a scheduled CI job.",
        "base_url": base,
        "records": records
    });
    fs::create_dir_all(out).map_err(|e| e.to_string())?;
    osv_write(out, "submission.json", &queue)?;
    Ok(vec![out.join("submission.json").display().to_string()])
}

fn osv_self_test() -> i32 {
    let temp = match make_temp_dir("gb-osv-") {
        Ok(p) => p,
        Err(error) => {
            eprintln!("osv_sync self-test FAILED: {error}");
            return 1;
        }
    };
    let result: R<usize> = (|| {
        let bundle = advisory_load_bundle()?;
        let vex_source_path = repo_root().join("security/vex/statements.json");
        let source = osv_load_vex_source(&vex_source_path)?;
        let base = public_base();
        let osv_dir = temp.join("osv");
        let vex_dir = temp.join("vex");
        let doc = temp.join("sync.md");
        fs::write(&doc, "# OSV and NVD sync procedure\n").map_err(|e| e.to_string())?;
        let names = osv_generate(&osv_dir, &vex_dir, &bundle, &source, &base)?;
        if names.is_empty() {
            return Err("generate produced no artifacts".to_string());
        }
        let errors = osv_check(&osv_dir, &vex_dir, &bundle, &source, &doc)?;
        if !errors.is_empty() {
            return Err(format!("clean tree failed check: {}", errors.join("; ")));
        }
        let advisories = advisory_records(&bundle)?;
        let first_id = advisories
            .first()
            .and_then(|r| r.get("id"))
            .and_then(Value::as_str)
            .ok_or_else(|| "canonical bundle has no advisories".to_string())?
            .to_string();
        let first = osv_sync_read_json(&osv_dir.join(format!("{first_id}.json")))?;
        osv_generate(&osv_dir, &vex_dir, &bundle, &source, &base)?;
        let second = osv_sync_read_json(&osv_dir.join(format!("{first_id}.json")))?;
        if first != second {
            return Err("generation is not deterministic".to_string());
        }
        fs::remove_file(osv_dir.join(format!("{first_id}.json"))).map_err(|e| e.to_string())?;
        if osv_check(&osv_dir, &vex_dir, &bundle, &source, &doc)?.is_empty() {
            return Err("missing OSV record was not detected".to_string());
        }
        osv_generate(&osv_dir, &vex_dir, &bundle, &source, &base)?;
        let first_vex_id = source
            .get("statements")
            .and_then(Value::as_array)
            .and_then(|a| a.first())
            .and_then(|s| s.get("id"))
            .and_then(Value::as_str)
            .ok_or_else(|| "VEX source has no statements".to_string())?
            .to_string();
        let vex_file_name = format!("{first_vex_id}.json");
        let vex_file = vex_dir.join(&vex_file_name);
        let mut tampered = osv_sync_read_json(&vex_file)?;
        if let Some(statements) = tampered.get_mut("statements").and_then(Value::as_array_mut) {
            if let Some(first_stmt) = statements.first_mut() {
                if let Some(obj) = first_stmt.as_object_mut() {
                    obj.insert("justification".to_string(), json!("not_a_real_justification"));
                }
            }
        }
        osv_write(&vex_dir, &vex_file_name, &tampered)?;
        if osv_check(&osv_dir, &vex_dir, &bundle, &source, &doc)?.is_empty() {
            return Err("invalid VEX justification was not detected".to_string());
        }
        let out = osv_emit_submission(&osv_dir, &temp.join("queue"), &base)?;
        let first_out = out.first().ok_or_else(|| "submission output missing".to_string())?;
        let payload = osv_sync_read_json(Path::new(first_out.as_str()))?;
        let records_ok = payload.get("records").map(is_truthy).unwrap_or(false);
        if !records_ok {
            return Err("submission payload has no records".to_string());
        }
        Ok(names.len())
    })();
    let _ = fs::remove_dir_all(&temp);
    match result {
        Ok(count) => {
            println!("osv_sync self-test: ok ({count} artifacts, parity + fail-closed verified)");
            0
        }
        Err(error) => {
            eprintln!("osv_sync self-test FAILED: {error}");
            1
        }
    }
}

fn osv_sync_cli(args: &[String]) -> i32 {
    let mut command: Option<String> = None;
    let root = repo_root();
    let mut osv_dir = root.join("security/osv");
    let mut vex_dir = root.join("security/vex");
    let mut vex_source = vex_dir.join("statements.json");
    let mut sync_doc = root.join("botbook/src/admin/security/advisory-feeds-osv-nvd.md");
    let mut base = public_base();
    let mut out: Option<PathBuf> = None;
    let mut self_test = false;
    let mut index = 0usize;
    while index < args.len() {
        let arg = &args[index];
        if arg == "--self-test" {
            self_test = true;
            index += 1;
        } else if arg == "--osv-dir" || arg == "--vex-dir" || arg == "--vex-source" || arg == "--sync-doc" || arg == "--base" || arg == "--out" {
            index += 1;
            let value = match args.get(index) {
                Some(v) => v.clone(),
                None => return usage_error("osv-sync", &format!("{arg} expected one argument")),
            };
            match arg.as_str() {
                "--osv-dir" => osv_dir = PathBuf::from(value),
                "--vex-dir" => vex_dir = PathBuf::from(value),
                "--vex-source" => vex_source = PathBuf::from(value),
                "--sync-doc" => sync_doc = PathBuf::from(value),
                "--base" => base = value,
                "--out" => out = Some(PathBuf::from(value)),
                _ => {}
            }
            index += 1;
        } else if let Some(rest) = arg.strip_prefix("--osv-dir=") {
            osv_dir = PathBuf::from(rest);
            index += 1;
        } else if let Some(rest) = arg.strip_prefix("--vex-dir=") {
            vex_dir = PathBuf::from(rest);
            index += 1;
        } else if let Some(rest) = arg.strip_prefix("--vex-source=") {
            vex_source = PathBuf::from(rest);
            index += 1;
        } else if let Some(rest) = arg.strip_prefix("--sync-doc=") {
            sync_doc = PathBuf::from(rest);
            index += 1;
        } else if let Some(rest) = arg.strip_prefix("--base=") {
            base = rest.to_string();
            index += 1;
        } else if let Some(rest) = arg.strip_prefix("--out=") {
            out = Some(PathBuf::from(rest));
            index += 1;
        } else if arg.starts_with('-') {
            return usage_error("osv-sync", &format!("unrecognized arguments: {arg}"));
        } else if command.is_none() {
            command = Some(arg.clone());
            index += 1;
        } else {
            return usage_error("osv-sync", &format!("unrecognized arguments: {arg}"));
        }
    }
    if let Some(cmd) = &command {
        if cmd.as_str() != "generate" && cmd.as_str() != "check" && cmd.as_str() != "emit-submission" {
            return usage_error("osv-sync", &format!("argument command: invalid choice: {cmd}"));
        }
    }
    if self_test {
        return osv_self_test();
    }
    let cmd = match command {
        Some(c) => c,
        None => return usage_error("osv-sync", "a command (or --self-test) is required"),
    };
    let result: R<i32> = (|| {
        let bundle = advisory_load_bundle()?;
        let source = osv_load_vex_source(&vex_source)?;
        if cmd == "generate" {
            let names = osv_generate(&osv_dir, &vex_dir, &bundle, &source, &base)?;
            println!("generated {} OSV/VEX artifacts", names.len());
            return Ok(0);
        }
        if cmd == "check" {
            let errors = osv_check(&osv_dir, &vex_dir, &bundle, &source, &sync_doc)?;
            if !errors.is_empty() {
                for error in &errors {
                    eprintln!("FAIL: {error}");
                }
                return Ok(1);
            }
            println!("check: ok (ID parity, VEX example, sync procedure)");
            return Ok(0);
        }
        let out_dir = match &out {
            Some(p) => p,
            None => return Err("USAGE:emit-submission requires --out".to_string()),
        };
        let written = osv_emit_submission(&osv_dir, out_dir, &base)?;
        match written.first() {
            Some(path) => println!("wrote {path}"),
            None => return Err("submission output missing".to_string()),
        }
        Ok(0)
    })();
    match result {
        Ok(code) => code,
        Err(error) => {
            if let Some(msg) = error.strip_prefix("USAGE:") {
                return usage_error("osv-sync", msg);
            }
            eprintln!("error: {error}");
            1
        }
    }
}

// ---------------------------------------------------------------------------
// sub_crypto.py
// ---------------------------------------------------------------------------

const MAX_SKEW_SECONDS: i64 = 300;
const NONCE_BYTES: usize = 16;
const MIN_SECRET_BYTES: usize = 32;
const MAX_BODY_BYTES: usize = 2 * 1024 * 1024;
const SIGNATURE_PREFIX: &str = "v1=";
const TOKEN_TTL_DAYS: i64 = 30;
const UNSUBSCRIBE_TTL_DAYS: i64 = 365;

fn sub_check_secret(secret: &str) -> R<Vec<u8>> {
    if secret.chars().count() < MIN_SECRET_BYTES {
        return Err("secret is missing or too short".to_string());
    }
    Ok(secret.as_bytes().to_vec())
}

fn sub_new_nonce() -> String {
    to_hex(&random_bytes(NONCE_BYTES))
}

fn sub_canonical_body(payload: &Value) -> R<Vec<u8>> {
    let body = json_compact(payload);
    let encoded = body.into_bytes();
    if encoded.len() > MAX_BODY_BYTES {
        return Err("webhook body exceeds the size limit".to_string());
    }
    Ok(encoded)
}

fn sub_signing_input(body: &[u8], timestamp: i64, nonce: &str) -> Vec<u8> {
    let digest = sha256_hex(body);
    let mut input = Vec::new();
    input.extend_from_slice(b"GBADV1\n");
    input.extend_from_slice(timestamp.to_string().as_bytes());
    input.push(b'\n');
    input.extend_from_slice(nonce.as_bytes());
    input.push(b'\n');
    input.extend_from_slice(digest.as_bytes());
    input.push(b'\n');
    input
}

fn sub_valid_nonce(nonce: &str) -> bool {
    nonce.chars().count() == NONCE_BYTES * 2
        && nonce.chars().all(|c| matches!(c, '0'..='9' | 'a'..='f'))
}

fn sub_sign(secret: &str, body: &[u8], timestamp: i64, nonce: &str) -> R<String> {
    let key = sub_check_secret(secret)?;
    if timestamp <= 0 {
        return Err("invalid timestamp".to_string());
    }
    if !sub_valid_nonce(nonce) {
        return Err("invalid nonce".to_string());
    }
    let mac = hmac_sha256(&key, &sub_signing_input(body, timestamp, nonce));
    Ok(format!("{SIGNATURE_PREFIX}{}", to_hex(&mac)))
}

struct SubReplayGuard {
    ttl: i64,
    capacity: usize,
    seen: HashMap<(String, String), f64>,
}

impl SubReplayGuard {
    fn new(ttl_seconds: i64, capacity: usize) -> R<Self> {
        if ttl_seconds <= 0 || capacity == 0 {
            return Err("invalid replay guard configuration".to_string());
        }
        Ok(Self {
            ttl: ttl_seconds,
            capacity,
            seen: HashMap::new(),
        })
    }

    fn default_guard() -> R<Self> {
        Self::new(MAX_SKEW_SECONDS * 2, 8192)
    }

    fn namespace(secret: &str) -> R<String> {
        let key = sub_check_secret(secret)?;
        Ok(sha256_hex(&key).chars().take(16).collect())
    }

    fn consume(&mut self, secret: &str, nonce: &str, now: Option<f64>) -> R<()> {
        let instant = now.unwrap_or_else(now_secs_f64);
        let key = (Self::namespace(secret)?, nonce.to_string());
        self.seen.retain(|_, until| *until > instant);
        if self.seen.contains_key(&key) {
            return Err("replayed delivery: nonce already seen".to_string());
        }
        if self.seen.len() >= self.capacity {
            let mut oldest_key: Option<(String, String)> = None;
            let mut oldest_until = f64::MAX;
            for (k, until) in &self.seen {
                if *until < oldest_until {
                    oldest_until = *until;
                    oldest_key = Some(k.clone());
                }
            }
            if let Some(k) = oldest_key {
                self.seen.remove(&k);
            }
        }
        self.seen.insert(key, instant + self.ttl as f64);
        Ok(())
    }

    fn size(&self) -> usize {
        self.seen.len()
    }
}

fn sub_verify(
    secret: &str,
    body: &[u8],
    timestamp: i64,
    nonce: &str,
    signature: &str,
    guard: Option<&mut SubReplayGuard>,
    now: Option<i64>,
    max_skew: i64,
) -> R<()> {
    let key = sub_check_secret(secret)?;
    if timestamp <= 0 {
        return Err("invalid timestamp".to_string());
    }
    if !sub_valid_nonce(nonce) {
        return Err("invalid nonce".to_string());
    }
    let current = now.unwrap_or_else(now_secs);
    if (current - timestamp).abs() > max_skew {
        return Err("delivery timestamp outside the allowed window".to_string());
    }
    let expected = format!(
        "{SIGNATURE_PREFIX}{}",
        to_hex(&hmac_sha256(&key, &sub_signing_input(body, timestamp, nonce)))
    );
    if !constant_time_eq(expected.as_bytes(), signature.as_bytes()) {
        return Err("signature mismatch".to_string());
    }
    if let Some(g) = guard {
        g.consume(secret, nonce, Some(current as f64))?;
    }
    Ok(())
}

fn sub_make_token(
    secret: &str,
    purpose: &str,
    email: &str,
    days: i64,
    now: Option<i64>,
) -> R<String> {
    let key = sub_check_secret(secret)?;
    if purpose != "confirm" && purpose != "unsubscribe" {
        return Err("unknown token purpose".to_string());
    }
    let issued = now.unwrap_or_else(now_secs);
    let payload = json!({
        "p": purpose,
        "e": email,
        "iat": issued,
        "exp": issued + days * 86400
    });
    let body = json_compact(&payload).into_bytes();
    let mut input = b"GBTOKEN1\n".to_vec();
    input.extend_from_slice(&body);
    let mac = hmac_sha256(&key, &input);
    Ok(format!("{}.{}", b64url_encode(&body), b64url_encode(&mac)))
}

fn sub_read_token(
    secret: &str,
    token: &str,
    purpose: &str,
    now: Option<i64>,
) -> R<String> {
    let key = sub_check_secret(secret)?;
    if token.matches('.').count() != 1 {
        return Err("malformed token".to_string());
    }
    let (body_part, mac_part) = match token.split_once('.') {
        Some(pair) => pair,
        None => return Err("malformed token".to_string()),
    };
    let body = b64url_decode(body_part)?;
    let mut input = b"GBTOKEN1\n".to_vec();
    input.extend_from_slice(&body);
    let expected = hmac_sha256(&key, &input);
    let provided = b64url_decode(mac_part)?;
    if !constant_time_eq(&expected, &provided) {
        return Err("token signature mismatch".to_string());
    }
    let body_text = std::str::from_utf8(&body).map_err(|_| "invalid token payload".to_string())?;
    let payload: Value = serde_json::from_str(body_text).map_err(|_| "invalid token payload".to_string())?;
    let obj = match payload.as_object() {
        Some(o) => o,
        None => return Err("token purpose mismatch".to_string()),
    };
    if obj.get("p").and_then(Value::as_str) != Some(purpose) {
        return Err("token purpose mismatch".to_string());
    }
    let email = match obj.get("e").and_then(Value::as_str) {
        Some(s) => s.to_string(),
        None => return Err("invalid token claims".to_string()),
    };
    let issued = match obj.get("iat").and_then(Value::as_i64) {
        Some(v) => v,
        None => return Err("invalid token claims".to_string()),
    };
    let expires = match obj.get("exp").and_then(Value::as_i64) {
        Some(v) => v,
        None => return Err("invalid token claims".to_string()),
    };
    let current = now.unwrap_or_else(now_secs);
    if current > expires || current < issued - MAX_SKEW_SECONDS {
        return Err("token expired".to_string());
    }
    Ok(email)
}

fn sub_crypto_self_test() -> i32 {
    let secret = "s".repeat(MIN_SECRET_BYTES);
    let result: R<()> = (|| {
        let body = sub_canonical_body(&json!({"event": "advisory.published", "id": "GBSA-2026-0001"}))?;
        let ts = 1_800_000_000i64;
        let nonce = sub_new_nonce();
        let signature = sub_sign(&secret, &body, ts, &nonce)?;
        sub_verify(&secret, &body, ts, &nonce, &signature, None, Some(ts), MAX_SKEW_SECONDS)?;
        let mut guard = SubReplayGuard::default_guard()?;
        sub_verify(&secret, &body, ts, &nonce, &signature, Some(&mut guard), Some(ts), MAX_SKEW_SECONDS)?;
        let mut tampered_body = body.clone();
        tampered_body.push(b' ');
        if sub_verify(&secret, &tampered_body, ts, &nonce, &signature, None, Some(ts), MAX_SKEW_SECONDS).is_ok() {
            return Err("tampered body was accepted".to_string());
        }
        let bad_sig = format!("{SIGNATURE_PREFIX}{}", "0".repeat(64));
        if sub_verify(&secret, &body, ts, &nonce, &bad_sig, None, Some(ts), MAX_SKEW_SECONDS).is_ok() {
            return Err("bad signature was accepted".to_string());
        }
        if sub_verify(&secret, &body, ts, &nonce, &signature, None, Some(ts + 10_000), MAX_SKEW_SECONDS).is_ok() {
            return Err("expired timestamp was accepted".to_string());
        }
        if sub_verify(&secret, &body, ts, &nonce, &signature, Some(&mut guard), Some(ts), MAX_SKEW_SECONDS).is_ok() {
            return Err("replayed nonce was accepted".to_string());
        }
        if sub_sign("", &body, ts, &nonce).is_ok() {
            return Err("empty secret was accepted".to_string());
        }
        let _ = guard.size();
        let token = sub_make_token(&secret, "confirm", "ops@example.org", 1, Some(ts))?;
        if sub_read_token(&secret, &token, "confirm", Some(ts))? != "ops@example.org" {
            return Err("token round trip failed".to_string());
        }
        if sub_read_token(&secret, &token, "unsubscribe", Some(ts)).is_ok() {
            return Err("token purpose was not enforced".to_string());
        }
        Ok(())
    })();
    match result {
        Ok(()) => {
            println!("sub_crypto self-test: ok (HMAC, skew, replay, tokens)");
            0
        }
        Err(error) => {
            eprintln!("sub_crypto self-test FAILED: {error}");
            1
        }
    }
}

// ---------------------------------------------------------------------------
// sub_subscribers.py
// ---------------------------------------------------------------------------

const EMAIL_PAT: &str = r"^[A-Za-z0-9.!#$%&'*+/=?^_`{|}~-]+@[A-Za-z0-9](?:[A-Za-z0-9-]{0,61}[A-Za-z0-9])?(?:\.[A-Za-z0-9](?:[A-Za-z0-9-]{0,61}[A-Za-z0-9])?)+$";
const SUB_ALLOWED_FIELDS: [&str; 4] = ["email", "locale", "status", "consent_at"];
const MAX_EMAIL: usize = 254;
const SUB_FILE_MODE: u32 = 0o600;

fn sub_check_locale(value: &str) -> R<String> {
    if matches!(
        value,
        "en" | "pt-BR" | "es" | "fr" | "de" | "it" | "ru" | "ja" | "ko" | "zh-CN"
    ) {
        Ok(value.to_string())
    } else {
        Err("unsupported digest locale".to_string())
    }
}

fn sub_normalize_email(value: &str) -> R<String> {
    if value.chars().count() > MAX_EMAIL || value.contains('\n') || value.contains('\r') {
        return Err("invalid email address".to_string());
    }
    let email = value.trim().to_lowercase();
    let re = Regex::new(EMAIL_PAT).map_err(|e| e.to_string())?;
    if !re.is_match(&email) {
        return Err("invalid email address".to_string());
    }
    Ok(email)
}

fn sub_timestamp_now() -> String {
    now_iso_utc()
}

struct SubscriberStore {
    path: PathBuf,
    records: BTreeMap<String, Value>,
}

impl SubscriberStore {
    fn load(path: &Path) -> R<Self> {
        let mut records = BTreeMap::new();
        if !path.exists() {
            return Ok(Self { path: path.to_path_buf(), records });
        }
        let text = fs::read_to_string(path)
            .map_err(|e| format!("cannot read subscriber store: {e}"))?;
        let data: Value = serde_json::from_str(&text)
            .map_err(|e| format!("cannot read subscriber store: {e}"))?;
        let map = match data.as_object() {
            Some(m) => m,
            None => return Err("subscriber store is not an object".to_string()),
        };
        for (key, record) in map {
            let email = sub_normalize_email(key)?;
            let obj = match record.as_object() {
                Some(o) => o,
                None => return Err("subscriber store holds unexpected data".to_string()),
            };
            if obj.keys().any(|k| !SUB_ALLOWED_FIELDS.contains(&k.as_str())) {
                return Err("subscriber store holds unexpected data".to_string());
            }
            let record_email = obj.get("email").and_then(Value::as_str);
            let status = obj.get("status").and_then(Value::as_str).unwrap_or("");
            if record_email != Some(email.as_str()) || (status != "pending" && status != "active") {
                return Err("subscriber store is inconsistent".to_string());
            }
            let locale = obj.get("locale").and_then(Value::as_str).unwrap_or("");
            sub_check_locale(locale)?;
            records.insert(email, record.clone());
        }
        Ok(Self { path: path.to_path_buf(), records })
    }

    fn save(&self) -> R<()> {
        if let Some(parent) = self.path.parent() {
            if !parent.as_os_str().is_empty() {
                fs::create_dir_all(parent).map_err(|e| format!("cannot write subscriber store: {e}"))?;
            }
        }
        let parent = self.path.parent().unwrap_or_else(|| Path::new("."));
        let n = TEMP_COUNTER.fetch_add(1, Ordering::SeqCst);
        let temp_name = format!(".subscribers-{}-{}", std::process::id(), n);
        let temp_path = parent.join(temp_name);
        let mut options = fs::OpenOptions::new();
        options.write(true).create_new(true);
        let mut file = options
            .open(&temp_path)
            .map_err(|e| format!("cannot write subscriber store: {e}"))?;
        let mut record_map = Map::new();
        for (k, v) in &self.records {
            record_map.insert(k.clone(), v.clone());
        }
        let payload = format!("{}\n", json_pretty(&Value::Object(record_map)));
        let mut write_result: R<()> = (|| {
            std::io::Write::write_all(&mut file, payload.as_bytes()).map_err(|e| e.to_string())?;
            std::io::Write::flush(&mut file).map_err(|e| e.to_string())?;
            Ok(())
        })();
        drop(file);
        if write_result.is_ok() {
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let perms = fs::Permissions::from_mode(SUB_FILE_MODE);
                if let Err(e) = fs::set_permissions(&temp_path, perms) {
                    write_result = Err(e.to_string());
                }
            }
        }
        if write_result.is_ok() {
            if let Err(e) = fs::rename(&temp_path, &self.path) {
                write_result = Err(e.to_string());
            }
        }
        if let Err(error) = write_result {
            let _ = fs::remove_file(&temp_path);
            return Err(format!("cannot write subscriber store: {error}"));
        }
        Ok(())
    }

    fn subscribe(&mut self, email: &str, secret: &str, locale: &str) -> R<String> {
        let address = sub_normalize_email(email)?;
        let language = sub_check_locale(locale)?;
        let token = sub_make_token(secret, "confirm", &address, TOKEN_TTL_DAYS, None)?;
        if !self.records.contains_key(&address) {
            self.records.insert(
                address.clone(),
                json!({
                    "email": address,
                    "locale": language,
                    "status": "pending",
                    "consent_at": ""
                }),
            );
            self.save()?;
        } else {
            let should_update = {
                let record = self.records.get(&address);
                let status = record.and_then(|r| r.get("status")).and_then(Value::as_str);
                let current_locale = record.and_then(|r| r.get("locale")).and_then(Value::as_str);
                status == Some("pending") && current_locale != Some(language.as_str())
            };
            if should_update {
                if let Some(obj) = self.records.get_mut(&address).and_then(Value::as_object_mut) {
                    obj.insert("locale".to_string(), json!(language));
                }
                self.save()?;
            }
        }
        Ok(token)
    }

    fn confirm(&mut self, token: &str, secret: &str) -> R<bool> {
        let email = sub_read_token(secret, token, "confirm", None)?;
        match self.records.get(&email) {
            None => return Ok(false),
            Some(record) if record.get("status").and_then(Value::as_str) == Some("active") => return Ok(false),
            Some(_) => {}
        }
        if let Some(obj) = self.records.get_mut(&email).and_then(Value::as_object_mut) {
            obj.insert("status".to_string(), json!("active"));
            obj.insert("consent_at".to_string(), json!(sub_timestamp_now()));
        }
        self.save()?;
        Ok(true)
    }

    fn unsubscribe(&mut self, token: &str, secret: &str) -> R<bool> {
        let email = sub_read_token(secret, token, "unsubscribe", None)?;
        if !self.records.contains_key(&email) {
            return Ok(false);
        }
        self.records.remove(&email);
        self.save()?;
        Ok(true)
    }

    fn active_emails(&self) -> Vec<String> {
        self.records
            .iter()
            .filter(|(_, record)| record.get("status").and_then(Value::as_str) == Some("active"))
            .map(|(email, _)| email.clone())
            .collect()
    }

    fn active_records(&self) -> Vec<Value> {
        self.records
            .iter()
            .filter(|(_, record)| record.get("status").and_then(Value::as_str) == Some("active"))
            .map(|(_, record)| record.clone())
            .collect()
    }

    fn pending_emails(&self) -> Vec<String> {
        self.records
            .iter()
            .filter(|(_, record)| record.get("status").and_then(Value::as_str) == Some("pending"))
            .map(|(email, _)| email.clone())
            .collect()
    }
}

fn sub_unsubscribe_url(base: &str, secret: &str, email: &str) -> R<String> {
    let address = sub_normalize_email(email)?;
    let token = sub_make_token(secret, "unsubscribe", &address, UNSUBSCRIBE_TTL_DAYS, None)?;
    Ok(format!(
        "{}/unsubscribe?t={token}",
        base.trim_end_matches('/')
    ))
}

fn sub_list_headers(base: &str, secret: &str, email: &str) -> R<BTreeMap<String, String>> {
    let address = sub_normalize_email(email)?;
    let url = sub_unsubscribe_url(base, secret, &address)?;
    let mut headers = BTreeMap::new();
    headers.insert(
        "List-Unsubscribe".to_string(),
        format!("<mailto:security-unsubscribe@generalbots.org?subject={address}>, <{url}>"),
    );
    headers.insert(
        "List-Unsubscribe-Post".to_string(),
        "List-Unsubscribe=One-Click".to_string(),
    );
    Ok(headers)
}

fn sub_subscribers_self_test() -> i32 {
    let secret = "k".repeat(32);
    let temp = match make_temp_dir("gb-subs-") {
        Ok(p) => p,
        Err(error) => {
            eprintln!("sub_subscribers self-test FAILED: {error}");
            return 1;
        }
    };
    let result: R<()> = (|| {
        let mut store = SubscriberStore::load(&temp.join("subscribers.json"))?;
        let token = store.subscribe("Ops@Example.org ", &secret, "pt-BR")?;
        if !store.active_emails().is_empty() || store.pending_emails() != vec!["ops@example.org".to_string()] {
            return Err("double opt-in did not start as pending".to_string());
        }
        if !store.confirm(&token, &secret)? {
            return Err("confirmation did not activate the subscriber".to_string());
        }
        if store.confirm(&token, &secret)? {
            return Err("confirmation was not idempotent".to_string());
        }
        if store.active_emails() != vec!["ops@example.org".to_string()] {
            return Err("active list is wrong".to_string());
        }
        let active = store.active_records();
        let record = active.first().ok_or_else(|| "active list is wrong".to_string())?;
        let keys: BTreeSet<String> = record
            .as_object()
            .map(|o| o.keys().cloned().collect())
            .unwrap_or_default();
        let allowed: BTreeSet<String> = SUB_ALLOWED_FIELDS
            .iter()
            .map(|s| (*s).to_string())
            .collect();
        let consent_ok = record
            .get("consent_at")
            .and_then(Value::as_str)
            .map(|s| !s.is_empty())
            .unwrap_or(false);
        if keys != allowed || !consent_ok {
            return Err("store holds more than the minimum data".to_string());
        }
        let headers = sub_list_headers("https://generalbots.org/security", &secret, "ops@example.org")?;
        if headers.get("List-Unsubscribe-Post").map(|s| s.as_str()) != Some("List-Unsubscribe=One-Click") {
            return Err("one-click header missing".to_string());
        }
        let link = sub_unsubscribe_url("https://generalbots.org/security", &secret, "ops@example.org")?;
        if !link.contains("t=") {
            return Err("unsubscribe link is unsigned".to_string());
        }
        let unsub_token = match link.split_once("t=") {
            Some((_, token)) => token.to_string(),
            None => return Err("unsubscribe link is unsigned".to_string()),
        };
        if sub_read_token(&secret, &unsub_token, "unsubscribe", None)? != "ops@example.org" {
            return Err("unsubscribe token is invalid".to_string());
        }
        if !store.unsubscribe(&unsub_token, &secret)? {
            return Err("erasure did not remove the record".to_string());
        }
        if !store.active_emails().is_empty() || !store.pending_emails().is_empty() {
            return Err("erased subscriber still present".to_string());
        }
        for bad in ["a@b\nBcc: victim@example.org", "", "no-at-sign"] {
            if store.subscribe(bad, &secret, "en").is_ok() {
                return Err("invalid email was accepted".to_string());
            }
        }
        Ok(())
    })();
    let _ = fs::remove_dir_all(&temp);
    match result {
        Ok(()) => {
            println!("sub_subscribers self-test: ok (double opt-in, erasure, LGPD minimum)");
            0
        }
        Err(error) => {
            eprintln!("sub_subscribers self-test FAILED: {error}");
            1
        }
    }
}

// ---------------------------------------------------------------------------
// sub_digest.py
// ---------------------------------------------------------------------------

fn digest_text(locale: &str) -> Option<(&'static str, &'static str, &'static str, &'static str, &'static str, &'static str)> {
    match locale {
        "en" => Some(("Security advisory digest", "Advisories published", "Severity", "Published", "Upgrade", "Unsubscribe")),
        "pt-BR" => Some(("Resumo de avisos de segurança", "Avisos publicados", "Gravidade", "Publicado", "Atualização", "Cancelar assinatura")),
        "es" => Some(("Resumen de avisos de seguridad", "Avisos publicados", "Gravedad", "Publicado", "Actualización", "Cancelar suscripción")),
        "fr" => Some(("Résumé des avis de sécurité", "Avis publiés", "Gravité", "Publié", "Correction", "Se désabonner")),
        "de" => Some(("Sicherheitshinweise-Übersicht", "Veröffentlichte Hinweise", "Schweregrad", "Veröffentlicht", "Behebung", "Abmelden")),
        "ja" => Some(("セキュリティ勧告ダイジェスト", "公開された勧告", "重大度", "公開日", "修正", "購読解除")),
        "ko" => Some(("보안 권고 요약", "게시된 권고", "심각도", "게시일", "수정", "구독 취소")),
        "zh-CN" => Some(("安全公告摘要", "已发布公告", "严重性", "发布日期", "修复", "取消订阅")),
        _ => None,
    }
}

const DIGEST_LOCALES: [&str; 8] = ["en", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];
const MAX_ADVISORIES: usize = 50;

fn digest_render(bundle: &Value, locale: &str, unsubscribe_link: &str, base: &str) -> R<String> {
    sub_check_locale(locale)?;
    let (subject, heading, severity_label, published_label, upgrade_label, unsubscribe_label) =
        digest_text(locale).ok_or_else(|| "unsupported digest locale".to_string())?;
    let records = advisories_for_product(bundle, None)?;
    let mut lines: Vec<String> = vec![
        subject.to_string(),
        "=".repeat(subject.chars().count()),
        String::new(),
        heading.to_string(),
        String::new(),
    ];
    for record in records.iter().take(MAX_ADVISORIES) {
        let id = record.get("id").and_then(Value::as_str).unwrap_or("");
        let title = record.get("title").and_then(Value::as_str).unwrap_or("");
        let severity = record.get("severity").and_then(Value::as_str).unwrap_or("");
        let published = record.get("published").and_then(Value::as_str).unwrap_or("");
        lines.push(format!("- {id}: {title}"));
        lines.push(format!("  {severity_label}: {severity} · {published_label}: {published}"));
        if let Some(remediation) = record.get("remediation").and_then(Value::as_object) {
            if let Some(version) = remediation
                .get("recommended_version")
                .and_then(Value::as_str)
                .filter(|s| !s.is_empty())
            {
                lines.push(format!("  {upgrade_label}: {version}"));
            }
        }
        lines.push(format!("  {base}/advisories/{id}"));
        if let Some(summary) = record.get("summary").and_then(Value::as_str).filter(|s| !s.is_empty()) {
            lines.push(format!("  {summary}"));
        }
        lines.push(String::new());
    }
    lines.push(unsubscribe_label.to_string());
    lines.push(unsubscribe_link.to_string());
    lines.push(String::new());
    Ok(lines.join("\n"))
}

fn digest_message(
    bundle: &Value,
    email: &str,
    secret: &str,
    locale: &str,
    base: Option<&str>,
) -> R<BTreeMap<String, String>> {
    sub_check_secret(secret)?;
    let address = sub_normalize_email(email)?;
    let origin = base.map(|s| s.to_string()).unwrap_or_else(public_base);
    let token = sub_make_token(secret, "unsubscribe", &address, UNSUBSCRIBE_TTL_DAYS, None)?;
    let link = format!("{origin}/unsubscribe?t={token}");
    sub_check_locale(locale)?;
    let subject = digest_text(locale)
        .map(|t| t.0)
        .ok_or_else(|| "unsupported digest locale".to_string())?;
    let headers = sub_list_headers(&origin, secret, &address)?;
    let mut message = BTreeMap::new();
    message.insert("to".to_string(), address);
    message.insert("subject".to_string(), subject.to_string());
    message.insert("text".to_string(), digest_render(bundle, locale, &link, &origin)?);
    for (key, value) in headers {
        message.insert(key, value);
    }
    Ok(message)
}

fn sub_digest_self_test() -> i32 {
    let secret = "d".repeat(32);
    let result: R<()> = (|| {
        let bundle = advisory_load_bundle()?;
        for locale in DIGEST_LOCALES {
            let message = digest_message(&bundle, "ops@example.org", &secret, locale, None)?;
            let body = message.get("text").cloned().unwrap_or_default();
            let lower = body.to_lowercase();
            if lower.contains("<img") || lower.contains("tracking") || lower.contains("<html") {
                return Err(format!("{locale} digest contains a tracking vector"));
            }
            let expected_subject = digest_text(locale).map(|t| t.0).unwrap_or("");
            if !body.contains("unsubscribe?t=") || message.get("subject").map(|s| s.as_str()) != Some(expected_subject) {
                return Err(format!("{locale} digest is missing required content"));
            }
            for record in advisory_records(&bundle)? {
                let id = record.get("id").and_then(Value::as_str).unwrap_or("");
                if !body.contains(id) {
                    return Err(format!("{locale} digest dropped {id}"));
                }
            }
        }
        let advisories = advisory_records(&bundle)?.clone();
        let mut trimmed_list = advisories.clone();
        trimmed_list.pop();
        let trimmed = json!({"advisories": trimmed_list});
        let shorter = digest_render(&trimmed, "en", "https://example.org/u", &public_base())?;
        let full = digest_render(&bundle, "en", "https://example.org/u", &public_base())?;
        if shorter == full {
            return Err("digest is not derived from the canonical bundle".to_string());
        }
        Ok(())
    })();
    match result {
        Ok(()) => {
            println!("sub_digest self-test: ok (8 locales, no tracking)");
            0
        }
        Err(error) => {
            eprintln!("sub_digest self-test FAILED: {error}");
            1
        }
    }
}

// ---------------------------------------------------------------------------
// sub_webhook.py
// ---------------------------------------------------------------------------

const WEBHOOK_EVENT: &str = "advisory.published";
const WEBHOOK_SCHEMA: &str = "https://generalbots.org/security/schema/webhook-1.0.json";
const HEADER_SIGNATURE: &str = "X-GB-Signature";
const HEADER_TIMESTAMP: &str = "X-GB-Timestamp";
const HEADER_NONCE: &str = "X-GB-Nonce";
const TIMEOUT_SECONDS: i64 = 10;

fn webhook_build_delivery(
    bundle: &Value,
    secret: &str,
    timestamp: Option<i64>,
    nonce: Option<String>,
) -> R<(Vec<u8>, BTreeMap<String, String>)> {
    let issued = timestamp.unwrap_or_else(now_secs);
    let value = nonce.unwrap_or_else(sub_new_nonce);
    if issued <= 0 {
        return Err("invalid delivery timestamp".to_string());
    }
    let advisories = bundle.get("advisories").cloned().unwrap_or_else(|| json!([]));
    let payload = json!({
        "schema": WEBHOOK_SCHEMA,
        "event": WEBHOOK_EVENT,
        "timestamp": issued,
        "nonce": value,
        "advisories": advisories
    });
    let body = sub_canonical_body(&payload)?;
    let mut headers = BTreeMap::new();
    headers.insert("Content-Type".to_string(), "application/json; charset=utf-8".to_string());
    headers.insert("User-Agent".to_string(), "generalbots-advisory-webhook/1.0".to_string());
    headers.insert(HEADER_TIMESTAMP.to_string(), issued.to_string());
    headers.insert(HEADER_NONCE.to_string(), value.clone());
    headers.insert(HEADER_SIGNATURE.to_string(), sub_sign(secret, &body, issued, &value)?);
    Ok((body, headers))
}

fn webhook_verify_delivery(
    body: &[u8],
    headers: &BTreeMap<String, String>,
    secret: &str,
    guard: Option<&mut SubReplayGuard>,
    now: Option<i64>,
) -> R<Value> {
    if body.len() > MAX_BODY_BYTES {
        return Err("webhook body exceeds the size limit".to_string());
    }
    for name in [HEADER_SIGNATURE, HEADER_TIMESTAMP, HEADER_NONCE] {
        let present = headers.get(name).map(|v| !v.is_empty()).unwrap_or(false);
        if !present {
            return Err(format!("missing {name}"));
        }
    }
    let body_text = std::str::from_utf8(body).map_err(|_| "invalid webhook JSON".to_string())?;
    let payload: Value = serde_json::from_str(body_text).map_err(|_| "invalid webhook JSON".to_string())?;
    let obj = match payload.as_object() {
        Some(o) => o,
        None => return Err("unsupported webhook schema".to_string()),
    };
    if obj.get("schema").and_then(Value::as_str) != Some(WEBHOOK_SCHEMA) {
        return Err("unsupported webhook schema".to_string());
    }
    let event_ok = obj.get("event").and_then(Value::as_str) == Some(WEBHOOK_EVENT);
    let advisories_ok = obj.get("advisories").map(Value::is_array).unwrap_or(false);
    if !event_ok || !advisories_ok {
        return Err("unsupported webhook event".to_string());
    }
    let header_timestamp_text = headers.get(HEADER_TIMESTAMP).map(|s| s.as_str()).unwrap_or("");
    let header_timestamp: i64 = header_timestamp_text
        .trim()
        .parse()
        .map_err(|_| "invalid timestamp header".to_string())?;
    let payload_timestamp = obj.get("timestamp").and_then(Value::as_i64);
    let payload_nonce = obj.get("nonce").and_then(Value::as_str);
    let header_nonce = headers.get(HEADER_NONCE).map(|s| s.as_str()).unwrap_or("");
    if payload_timestamp != Some(header_timestamp) || payload_nonce != Some(header_nonce) {
        return Err("headers do not match the signed body".to_string());
    }
    if payload_timestamp.is_none() || payload_nonce.is_none() {
        return Err("invalid timestamp or nonce in body".to_string());
    }
    let timestamp = match payload_timestamp {
        Some(v) => v,
        None => return Err("invalid timestamp or nonce in body".to_string()),
    };
    let nonce = match payload_nonce {
        Some(v) => v.to_string(),
        None => return Err("invalid timestamp or nonce in body".to_string()),
    };
    let signature = headers.get(HEADER_SIGNATURE).map(|s| s.as_str()).unwrap_or("");
    sub_verify(secret, body, timestamp, &nonce, signature, guard, now, MAX_SKEW_SECONDS)?;
    Ok(payload)
}

fn webhook_http_post(
    url: &str,
    headers: &BTreeMap<String, String>,
    body: &[u8],
    timeout: i64,
) -> R<i32> {
    let (scheme, rest) = match url.split_once("://") {
        Some(pair) => pair,
        None => return Err("webhook target must be an HTTPS URL".to_string()),
    };
    let end = rest.find(|c| c == '/' || c == '?' || c == '#').unwrap_or(rest.len());
    if scheme.to_ascii_lowercase() != "https" || rest[..end].is_empty() {
        return Err("webhook target must be an HTTPS URL".to_string());
    }
    let mut argv: Vec<String> = vec![
        "curl".to_string(),
        "-sS".to_string(),
        "-o".to_string(),
        "/dev/null".to_string(),
        "-w".to_string(),
        "%{http_code}".to_string(),
        "--location".to_string(),
        "--proto".to_string(),
        "=https".to_string(),
        "--proto-redir".to_string(),
        "=https".to_string(),
        "--max-redirs".to_string(),
        "5".to_string(),
        "--max-time".to_string(),
        timeout.to_string(),
        "-X".to_string(),
        "POST".to_string(),
        "--data-binary".to_string(),
        "@-".to_string(),
    ];
    for (key, value) in headers {
        argv.push("-H".to_string());
        argv.push(format!("{key}: {value}"));
    }
    argv.push(url.to_string());
    let mut child = Command::new(&argv[0])
        .args(&argv[1..])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| e.to_string())?;
    if let Some(mut stdin) = child.stdin.take() {
        std::io::Write::write_all(&mut stdin, body).map_err(|e| e.to_string())?;
    }
    let output = child.wait_with_output().map_err(|e| e.to_string())?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let message = stderr.trim();
        if message.is_empty() {
            return Err(format!("curl exited with status {:?}", output.status.code()));
        }
        return Err(message.to_string());
    }
    let stdout = String::from_utf8_lossy(&output.stdout);
    stdout.trim().parse::<i32>().map_err(|_| "invalid HTTP status from curl".to_string())
}

fn webhook_post(
    url: &str,
    headers: &BTreeMap<String, String>,
    body: &[u8],
    timeout: i64,
    sender: Option<&mut dyn FnMut(&str, &BTreeMap<String, String>, &[u8], i64) -> R<i32>>,
) -> R<i32> {
    if timeout <= 0 {
        return Err("invalid webhook timeout".to_string());
    }
    let result = match sender {
        Some(deliver) => deliver(url, headers, body, timeout),
        None => webhook_http_post(url, headers, body, timeout),
    };
    match result {
        Ok(status) => Ok(status),
        Err(error) => Err(format!("webhook delivery failed: {error}")),
    }
}

fn webhook_dispatch(
    bundle: &Value,
    url: &str,
    secret: &str,
    sender: Option<&mut dyn FnMut(&str, &BTreeMap<String, String>, &[u8], i64) -> R<i32>>,
) -> R<i32> {
    let (body, headers) = webhook_build_delivery(bundle, secret, None, None)?;
    webhook_post(url, &headers, &body, TIMEOUT_SECONDS, sender)
}

fn sub_webhook_self_test() -> i32 {
    let secret = "w".repeat(32);
    let ts = 1_800_000_000i64;
    let result: R<()> = (|| {
        let bundle = advisory_load_bundle()?;
        let nonce = "ab".repeat(16);
        let (body, headers) = webhook_build_delivery(&bundle, &secret, Some(ts), Some(nonce))?;
        let payload = webhook_verify_delivery(&body, &headers, &secret, None, Some(ts))?;
        let count = payload.get("advisories").and_then(Value::as_array).map(|a| a.len()).unwrap_or(0);
        let expected = advisory_records(&bundle)?.len();
        if count != expected {
            return Err("delivery lost canonical advisories".to_string());
        }
        let mut guard = SubReplayGuard::default_guard()?;
        webhook_verify_delivery(&body, &headers, &secret, Some(&mut guard), Some(ts))?;
        let mut sent_url = String::new();
        let mut sent_headers: BTreeMap<String, String> = BTreeMap::new();
        let mut sent_body: Vec<u8> = Vec::new();
        let mut sent_timeout = 0i64;
        let status = {
            let mut fake_send = |url: &str,
                                 outgoing_headers: &BTreeMap<String, String>,
                                 outgoing_body: &[u8],
                                 timeout: i64|
             -> R<i32> {
                sent_url = url.to_string();
                sent_headers = outgoing_headers.clone();
                sent_body = outgoing_body.to_vec();
                sent_timeout = timeout;
                Ok(202)
            };
            let sender_ref: &mut dyn FnMut(
                &str,
                &BTreeMap<String, String>,
                &[u8],
                i64,
            ) -> R<i32> = &mut fake_send;
            webhook_post(
                "https://cmdb.example.org/advisories",
                &headers,
                &body,
                TIMEOUT_SECONDS,
                Some(sender_ref),
            )?
        };
        if status != 202
            || sent_body != body
            || sent_headers.get(HEADER_SIGNATURE) != headers.get(HEADER_SIGNATURE)
        {
            return Err("delivery was not sent byte-for-byte".to_string());
        }
        let _ = (sent_url, sent_timeout);
        let mut tampered_body = body.clone();
        tampered_body.push(b' ');
        if webhook_verify_delivery(&tampered_body, &headers, &secret, None, Some(ts)).is_ok() {
            return Err("tampered body was accepted".to_string());
        }
        let mut changed_headers = headers.clone();
        changed_headers.insert(HEADER_NONCE.to_string(), "cd".repeat(16));
        if webhook_verify_delivery(&body, &changed_headers, &secret, None, Some(ts)).is_ok() {
            return Err("changed nonce header was accepted".to_string());
        }
        let mut missing_headers = headers.clone();
        missing_headers.remove(HEADER_SIGNATURE);
        if webhook_verify_delivery(&body, &missing_headers, &secret, None, Some(ts)).is_ok() {
            return Err("missing signature was accepted".to_string());
        }
        if webhook_verify_delivery(&body, &headers, &secret, None, Some(ts + 10_000)).is_ok() {
            return Err("clock skew was accepted".to_string());
        }
        if webhook_verify_delivery(&body, &headers, &secret, Some(&mut guard), Some(ts)).is_ok() {
            return Err("replayed nonce was accepted".to_string());
        }
        if webhook_post(
            "http://cmdb.example.org/advisories",
            &headers,
            &body,
            TIMEOUT_SECONDS,
            None,
        )
        .is_ok()
        {
            return Err("plaintext target was accepted".to_string());
        }
        let mut captured: Option<(Vec<u8>, BTreeMap<String, String>)> = None;
        let dispatched = {
            let mut capture = |_url: &str,
                               outgoing_headers: &BTreeMap<String, String>,
                               outgoing_body: &[u8],
                               _timeout: i64|
             -> R<i32> {
                captured = Some((outgoing_body.to_vec(), outgoing_headers.clone()));
                Ok(200)
            };
            let sender_ref: &mut dyn FnMut(
                &str,
                &BTreeMap<String, String>,
                &[u8],
                i64,
            ) -> R<i32> = &mut capture;
            webhook_dispatch(
                &bundle,
                "https://cmdb.example.org/advisories",
                &secret,
                Some(sender_ref),
            )?
        };
        if dispatched != 200 {
            return Err("dispatch did not report the sender status".to_string());
        }
        match captured {
            Some((captured_body, captured_headers)) => {
                webhook_verify_delivery(&captured_body, &captured_headers, &secret, None, None)?;
            }
            None => return Err("dispatch did not send a delivery".to_string()),
        }
        Ok(())
    })();
    match result {
        Ok(()) => {
            println!("sub_webhook self-test: ok (HMAC, skew, replay, HTTPS-only dispatch)");
            0
        }
        Err(error) => {
            eprintln!("sub_webhook self-test FAILED: {error}");
            1
        }
    }
}

// ---------------------------------------------------------------------------
// subscriptions_selftest.py
// ---------------------------------------------------------------------------

fn subscriptions_selftest_cli(_args: &[String]) -> i32 {
    let checks: [(&str, fn() -> i32); 6] = [
        ("CSAF feed", csaf_self_test),
        ("canonical feeds", gen_feeds_self_test),
        ("signing and replay", sub_crypto_self_test),
        ("subscriber privacy", sub_subscribers_self_test),
        ("signed webhooks", sub_webhook_self_test),
        ("email digest", sub_digest_self_test),
    ];
    let mut failed = 0usize;
    for (label, check) in checks {
        println!("[{label}]");
        if check() != 0 {
            failed += 1;
        }
    }
    let total = 6usize;
    println!("subscriptions: {}/{} checks passed", total - failed, total);
    if failed > 0 { 1 } else { 0 }
}

// ---------------------------------------------------------------------------
// Library-only module CLIs and umbrella dispatch
// ---------------------------------------------------------------------------

fn csaf_records_cli(args: &[String]) -> i32 {
    let mut self_test = false;
    let mut out: Option<PathBuf> = None;
    let mut base = public_base();
    let mut index = 0usize;
    while index < args.len() {
        let arg = &args[index];
        if arg == "--self-test" {
            self_test = true;
            index += 1;
        } else if arg == "--out" {
            index += 1;
            match args.get(index) {
                Some(value) => out = Some(PathBuf::from(value.as_str())),
                None => return usage_error("csaf-records", "--out expected one argument"),
            }
            index += 1;
        } else if let Some(value) = arg.strip_prefix("--out=") {
            out = Some(PathBuf::from(value));
            index += 1;
        } else if arg == "--base" {
            index += 1;
            match args.get(index) {
                Some(value) => base = value.clone(),
                None => return usage_error("csaf-records", "--base expected one argument"),
            }
            index += 1;
        } else if let Some(value) = arg.strip_prefix("--base=") {
            base = value.to_string();
            index += 1;
        } else {
            return usage_error("csaf-records", &format!("unrecognized arguments: {arg}"));
        }
    }
    let result: R<usize> = (|| {
        let bundle = advisory_load_bundle()?;
        if let Some(out_dir) = out {
            let names = csaf_generate(&out_dir, &bundle, &base)?;
            println!("generated {} CSAF artifacts in {}", names.len(), out_dir.display());
            return Ok(names.len());
        }
        let files = csaf_feed_files(&bundle, &base)?;
        let errors = csaf_check_structure(&files, &bundle)?;
        if !errors.is_empty() {
            return Err(errors.join("; "));
        }
        if self_test {
            println!("csaf_records self-test: ok ({} artifacts)", files.len());
        } else {
            println!("csaf_records: OK ({} artifacts)", files.len());
        }
        Ok(files.len())
    })();
    match result {
        Ok(_) => 0,
        Err(error) => {
            eprintln!("error: {error}");
            1
        }
    }
}

fn offline_bundle_lib_cli(args: &[String]) -> i32 {
    if args.iter().any(|a| a.as_str() != "--self-test") {
        return usage_error("offline-bundle-lib", "unrecognized arguments");
    }
    let result: R<()> = (|| {
        let digest = sha256_hex(b"");
        if digest != "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855" {
            return Err("sha256 self-check failed".to_string());
        }
        if bundle_safe_relpath("../x").is_ok() || bundle_safe_relpath("a//b").is_ok() || bundle_safe_relpath("/abs").is_ok() {
            return Err("unsafe path was accepted".to_string());
        }
        let mut map = BTreeMap::new();
        map.insert("b.json".to_string(), sha256_hex(b"b"));
        map.insert("a.txt".to_string(), sha256_hex(b"a"));
        let sums = canonical_sums(&map);
        let parsed = parse_sums(&sums)?;
        if parsed != map {
            return Err("SHA256SUMS round trip failed".to_string());
        }
        let tar = tar_make(&[("a.txt".to_string(), b"a".to_vec())])?;
        let extracted = tar_parse(&tar)?;
        if extracted.len() != 1 || extracted[0].0 != "a.txt" || extracted[0].1 != vec![b'a'] {
            return Err("tar round trip failed".to_string());
        }
        let gz = gzip_compress_stored(&tar);
        let back = gzip_decompress(&gz)?;
        if back != tar {
            return Err("gzip round trip failed".to_string());
        }
        Ok(())
    })();
    match result {
        Ok(()) => {
            println!("offline_bundle_lib self-test: ok (digest, paths, sums, tar, gzip)");
            0
        }
        Err(error) => {
            eprintln!("error: {error}");
            1
        }
    }
}

fn osv_records_cli(args: &[String]) -> i32 {
    let mut self_test = false;
    let mut base = public_base();
    let mut vex_source = repo_root().join("security/vex/statements.json");
    let mut index = 0usize;
    while index < args.len() {
        let arg = &args[index];
        if arg == "--self-test" {
            self_test = true;
            index += 1;
        } else if arg == "--base" {
            index += 1;
            match args.get(index) {
                Some(value) => base = value.clone(),
                None => return usage_error("osv-records", "--base expected one argument"),
            }
            index += 1;
        } else if let Some(value) = arg.strip_prefix("--base=") {
            base = value.to_string();
            index += 1;
        } else if arg == "--vex-source" {
            index += 1;
            match args.get(index) {
                Some(value) => vex_source = PathBuf::from(value.as_str()),
                None => return usage_error("osv-records", "--vex-source expected one argument"),
            }
            index += 1;
        } else if let Some(value) = arg.strip_prefix("--vex-source=") {
            vex_source = PathBuf::from(value);
            index += 1;
        } else {
            return usage_error("osv-records", &format!("unrecognized arguments: {arg}"));
        }
    }
    let temp = match make_temp_dir("gb-osv-records-") {
        Ok(p) => p,
        Err(error) => {
            eprintln!("error: {error}");
            return 1;
        }
    };
    let result: R<usize> = (|| {
        let bundle = advisory_load_bundle()?;
        let source = osv_load_vex_source(&vex_source)?;
        let osv_dir = temp.join("osv");
        let vex_dir = temp.join("vex");
        let names = osv_generate(&osv_dir, &vex_dir, &bundle, &source, &base)?;
        if self_test {
            println!("osv_records self-test: ok ({} artifacts)", names.len());
        } else {
            println!("osv_records: OK ({} artifacts)", names.len());
        }
        Ok(names.len())
    })();
    let _ = fs::remove_dir_all(&temp);
    match result {
        Ok(_) => 0,
        Err(error) => {
            eprintln!("error: {error}");
            1
        }
    }
}

fn subscriptions_simple_cli(_name: &str, self_test: fn() -> i32, _args: &[String]) -> i32 {
    self_test()
}

fn print_usage() {
    println!("usage: security-tools <subcommand> [args...]");
    println!("subcommands:");
    println!("  advisory-source          canonical advisory source helpers");
    println!("  build-offline-bundle     build/verify/check-parity signed offline bundle");
    println!("  csaf-records             CSAF 2.0 record renderer");
    println!("  csaf-sync                CSAF feed generate/check/--self-test");
    println!("  cloud-epic-audit         offline #4223 Cloud/Suite epic source audit");
    println!("  cve-json5                CVE JSON 5.0 record from advisory front matter");
    println!("  gb-audit                 installation affected check");
    println!("  gen-feeds                Atom/RSS advisory feeds");
    println!("  offline-bundle-lib       offline bundle core self-test");
    println!("  offline-bundle-verify    offline bundle verification CLI");
    println!("  osv-records              OSV/OpenVEX record renderer");
    println!("  osv-sync                 OSV/VEX feed generate/check/emit-submission");
    println!("  scan-deps                dependency scan report driver");
    println!("  sub-crypto               subscription HMAC/replay/token self-test");
    println!("  sub-digest               advisory email digest self-test");
    println!("  sub-subscribers          subscriber store self-test");
    println!("  sub-webhook              signed webhook self-test");
    println!("  subscriptions-selftest   run all subscription channel self-tests");
    println!("  validate-csaf            validation gate for security/csaf");
    println!("  verify-mirror            compare a mirror tree with authoritative static files");
}

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    let code = match args.first().map(|s| s.as_str()) {
        None => {
            print_usage();
            2
        }
        Some("--help") | Some("-h") => {
            print_usage();
            0
        }
        Some("__mock-sign") => mock_sign_cli(&args[1..]),
        Some("__mock-verify") => mock_verify_cli(&args[1..]),
        Some(command) => {
            let normalized = command.trim_end_matches(".py").replace('_', "-");
            let rest = &args[1..];
            match normalized.as_str() {
                "advisory-source" => advisory_source_cli(rest),
                "build-offline-bundle" => build_offline_bundle_cli(rest),
                "cloud-epic-audit" => cloud_epic_audit::run(rest),
                "csaf-records" => csaf_records_cli(rest),
                "csaf-sync" => csaf_sync_cli(rest),
                "cve-json5" => cve_json5_cli(rest),
                "gb-audit" => gb_audit_cli(rest),
                "gen-feeds" => gen_feeds_cli(rest),
                "offline-bundle-lib" => offline_bundle_lib_cli(rest),
                "offline-bundle-verify" => build_offline_bundle_cli(rest),
                "osv-records" => osv_records_cli(rest),
                "osv-sync" => osv_sync_cli(rest),
                "scan-deps" => scan_deps_cli(rest),
                "sub-crypto" => subscriptions_simple_cli("sub-crypto", sub_crypto_self_test, rest),
                "sub-digest" => subscriptions_simple_cli("sub-digest", sub_digest_self_test, rest),
                "sub-subscribers" => subscriptions_simple_cli("sub-subscribers", sub_subscribers_self_test, rest),
                "sub-webhook" => subscriptions_simple_cli("sub-webhook", sub_webhook_self_test, rest),
                "subscriptions-selftest" => subscriptions_selftest_cli(rest),
                "validate-csaf" => validate_csaf_cli(rest),
                "verify-mirror" => verify_mirror_cli(rest),
                other => {
                    eprintln!("security-tools: unknown subcommand: {other}");
                    print_usage();
                    2
                }
            }
        }
    };
    ExitCode::from((code & 0xff) as u8)
}
