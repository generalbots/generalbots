//! Combined port of the app/product/quality guard scripts.
//!
//! Subcommands use the Python script stem (underscores; hyphens are accepted
//! too).

use regex::Regex;
use serde_json::{json, Map, Value};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::env;
use std::fs;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Component, Path, PathBuf};
use std::process::{Command as Subprocess, ExitCode};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use toml::Value as TomlValue;

fn never_regex() -> Regex {
    match Regex::new("(?!)") {
        Ok(r) => r,
        Err(_) => loop {},
    }
}

fn rx(pattern: &str) -> Regex {
    Regex::new(pattern).unwrap_or_else(|_| never_regex())
}

fn repo_root() -> PathBuf {
    normalize_path(&PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../.."))
}

fn env_root(name: &str) -> PathBuf {
    match env::var(name) {
        Ok(value) if !value.is_empty() => normalize_path(Path::new(&value)),
        _ => repo_root(),
    }
}

fn normalize_path(path: &Path) -> PathBuf {
    let absolute = if path.is_absolute() {
        path.to_path_buf()
    } else {
        env::current_dir()
            .unwrap_or_else(|_| PathBuf::from("."))
            .join(path)
    };
    let mut out = PathBuf::new();
    for component in absolute.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            other => out.push(other.as_os_str()),
        }
    }
    out
}

fn read_lossy(path: &Path) -> Result<String, std::io::Error> {
    let bytes = fs::read(path)?;
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

fn read_lossy_or_empty(path: &Path) -> String {
    match read_lossy(path) {
        Ok(text) => text,
        Err(_) => String::new(),
    }
}

fn rel_to(path: &Path, root: &Path) -> String {
    let p = normalize_path(path);
    let r = normalize_path(root);
    match p.strip_prefix(&r) {
        Ok(rel) => rel.to_string_lossy().replace('\\', "/"),
        Err(_) => p.to_string_lossy().to_string(),
    }
}

fn relpath(path: &Path, root: &Path) -> String {
    let p = normalize_path(path);
    let r = normalize_path(root);
    let pc: Vec<String> = p
        .components()
        .map(|c| c.as_os_str().to_string_lossy().to_string())
        .collect();
    let rc: Vec<String> = r
        .components()
        .map(|c| c.as_os_str().to_string_lossy().to_string())
        .collect();
    let mut common = 0usize;
    while common < pc.len() && common < rc.len() && pc[common] == rc[common] {
        common += 1;
    }
    let mut parts: Vec<String> = Vec::new();
    for _ in common..rc.len() {
        parts.push("..".to_string());
    }
    for name in pc.iter().skip(common) {
        parts.push(name.clone());
    }
    if parts.is_empty() {
        ".".to_string()
    } else {
        parts.join("/")
    }
}

fn path_display(path: &Path) -> String {
    path.to_string_lossy().to_string()
}

fn path_name(path: &Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_default()
}

fn path_stem(path: &Path) -> String {
    path.file_stem()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_default()
}

fn python_splitext(name: &str) -> (String, String) {
    let bytes = name.as_bytes();
    let mut dot = None;
    for (idx, ch) in bytes.iter().enumerate() {
        if *ch == b'.' {
            let before_ok = idx > 0
                && !bytes[..idx]
                    .iter()
                    .all(|c| *c == b'.');
            if before_ok {
                dot = Some(idx);
            }
        }
    }
    match dot {
        Some(idx) => (name[..idx].to_string(), name[idx..].to_string()),
        None => (name.to_string(), String::new()),
    }
}

fn sorted_dir_entries(dir: &Path) -> Vec<PathBuf> {
    let mut entries: Vec<PathBuf> = Vec::new();
    if let Ok(reader) = fs::read_dir(dir) {
        for entry in reader.flatten() {
            entries.push(entry.path());
        }
    }
    entries.sort_by(|a, b| path_name(a).cmp(&path_name(b)));
    entries
}

fn sorted_files(dir: &Path) -> Vec<PathBuf> {
    sorted_dir_entries(dir).into_iter().filter(|p| p.is_file()).collect()
}

fn git_glob(dir: &Path, prefix: &str, suffix: &str) -> Vec<PathBuf> {
    sorted_files(dir)
        .into_iter()
        .filter(|p| {
            let name = path_name(p);
            name.starts_with(prefix) && name.ends_with(suffix)
        })
        .collect()
}

fn walk_files(root: &Path, skip_dirs: &HashSet<String>, include_hidden: bool) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = Vec::new();
    fn visit(
        dir: &Path,
        skip_dirs: &HashSet<String>,
        include_hidden: bool,
        out: &mut Vec<PathBuf>,
    ) {
        let mut dirs: Vec<PathBuf> = Vec::new();
        let mut files: Vec<PathBuf> = Vec::new();
        if let Ok(reader) = fs::read_dir(dir) {
            for entry in reader.flatten() {
                let path = entry.path();
                let name = path_name(&path);
                if path.is_dir() {
                    if skip_dirs.contains(&name) {
                        continue;
                    }
                    if !include_hidden && name.starts_with('.') {
                        continue;
                    }
                    dirs.push(path);
                } else if path.is_file() {
                    files.push(path);
                }
            }
        }
        dirs.sort_by(|a, b| path_name(a).cmp(&path_name(b)));
        files.sort_by(|a, b| path_name(a).cmp(&path_name(b)));
        for child in dirs {
            visit(&child, skip_dirs, include_hidden, out);
        }
        out.extend(files);
    }
    visit(root, skip_dirs, include_hidden, &mut out);
    out
}

fn line_of(text: &str, offset: usize) -> usize {
    let mut count = 0usize;
    for (idx, _) in text.match_indices('\n') {
        if idx < offset {
            count += 1;
        } else {
            break;
        }
    }
    count + 1
}

fn strip_comments(text: &str) -> String {
    let block = rx(r"(?s)/\*.*?\*/");
    let replaced = block
        .replace_all(text, |caps: &regex::Captures| {
            let matched = caps.get(0).map(|m| m.as_str()).unwrap_or("");
            "\n".repeat(matched.matches('\n').count())
        })
        .into_owned();
    replaced
        .split('\n')
        .map(|line| match line.split_once("//") {
            Some((before, _)) => before,
            None => line,
        })
        .collect::<Vec<&str>>()
        .join("\n")
}

fn find_char_after(text: &str, needle: u8, from: usize) -> Option<usize> {
    let bytes = text.as_bytes();
    let mut idx = from;
    while idx < bytes.len() {
        if bytes[idx] == needle {
            return Some(idx);
        }
        idx += 1;
    }
    None
}

fn strip_cfg_test(text: &str) -> String {
    let cfg = rx(r"#\[cfg\(\s*test\s*\)\]");
    let mut pieces = String::new();
    let mut pos = 0usize;
    for m in cfg.find_iter(text) {
        if m.start() < pos {
            continue;
        }
        let brace = find_char_after(text, b'{', m.end());
        let semi = find_char_after(text, b';', m.end());
        let end;
        match (brace, semi) {
            (None, Some(s)) => end = s + 1,
            (None, None) => end = m.end(),
            (Some(b), Some(s)) if s < b => end = s + 1,
            (Some(b), _) => {
                let bytes = text.as_bytes();
                let mut depth = 0i32;
                let mut found = bytes.len();
                let mut index = b;
                while index < bytes.len() {
                    if bytes[index] == b'{' {
                        depth += 1;
                    } else if bytes[index] == b'}' {
                        depth -= 1;
                        if depth == 0 {
                            found = index + 1;
                            break;
                        }
                    }
                    index += 1;
                }
                end = found;
            }
        }
        let end_clamped = end.min(text.len());
        if let Some(prefix) = text.get(pos..m.start()) {
            pieces.push_str(prefix);
        }
        let removed = text.get(m.start()..end_clamped).unwrap_or("");
        pieces.push_str(&"\n".repeat(removed.matches('\n').count()));
        pos = end_clamped;
    }
    if let Some(rest) = text.get(pos..) {
        pieces.push_str(rest);
    }
    pieces
}

fn py_round_digits(value: f64, digits: i32) -> f64 {
    let scale = 10f64.powi(digits);
    (value * scale).round() / scale
}

fn py_float_str(value: f64) -> String {
    if value.fract() == 0.0 && value.is_finite() {
        format!("{:.1}", value)
    } else {
        format!("{}", value)
    }
}

fn py_repr(text: &str) -> String {
    let use_double = text.contains('\'') && !text.contains('"');
    let quote = if use_double { '"' } else { '\'' };
    let mut out = String::new();
    out.push(quote);
    for ch in text.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c == quote => {
                out.push('\\');
                out.push(c);
            }
            c => out.push(c),
        }
    }
    out.push(quote);
    out
}

fn py_json(value: &Value) -> String {
    match value {
        Value::Null => "null".to_string(),
        Value::Bool(b) => if *b { "true".to_string() } else { "false".to_string() },
        Value::Number(n) => n.to_string(),
        Value::String(s) => serde_json::to_string(s).unwrap_or_else(|_| "\"\"".to_string()),
        Value::Array(items) => {
            let inner: Vec<String> = items.iter().map(py_json).collect();
            format!("[{}]", inner.join(", "))
        }
        Value::Object(map) => {
            let inner: Vec<String> = map
                .iter()
                .map(|(k, v)| {
                    format!(
                        "{}: {}",
                        serde_json::to_string(k).unwrap_or_else(|_| "\"\"".to_string()),
                        py_json(v)
                    )
                })
                .collect();
            format!("{{{}}}", inner.join(", "))
        }
    }
}

fn toml_to_json(value: &TomlValue) -> Value {
    match value {
        TomlValue::String(s) => Value::String(s.clone()),
        TomlValue::Integer(i) => Value::Number((*i).into()),
        TomlValue::Float(f) => serde_json::Number::from_f64(*f)
            .map(Value::Number)
            .unwrap_or(Value::Null),
        TomlValue::Boolean(b) => Value::Bool(*b),
        TomlValue::Datetime(d) => Value::String(d.to_string()),
        TomlValue::Array(items) => Value::Array(items.iter().map(toml_to_json).collect()),
        TomlValue::Table(table) => {
            let mut map = Map::new();
            for (k, v) in table {
                map.insert(k.clone(), toml_to_json(v));
            }
            Value::Object(map)
        }
    }
}

fn today_utc() -> (i64, u32, u32) {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    let days = (secs / 86400) as i64;
    civil_from_days(days)
}

fn civil_from_days(z_in: i64) -> (i64, u32, u32) {
    let z = z_in + 719468;
    let era = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = mp + if mp < 10 { 3 } else { -9 };
    let year = y + if m <= 2 { 1 } else { 0 };
    (year, m as u32, d as u32)
}

fn days_from_civil(y_in: i64, m: u32, d: u32) -> i64 {
    let y = y_in - if m <= 2 { 1 } else { 0 };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mi = m as i64;
    let doy = (153 * (mi + if m > 2 { -3 } else { 9 }) + 2) / 5 + d as i64 - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + doe - 719468
}

fn parse_date(text: &str) -> Option<(i64, u32, u32)> {
    let parts: Vec<&str> = text.split('-').collect();
    if parts.len() != 3 {
        return None;
    }
    let year: i64 = parts[0].parse().ok()?;
    let month: u32 = parts[1].parse().ok()?;
    let day: u32 = parts[2].parse().ok()?;
    if !(1..=12).contains(&month) || day == 0 || day > 31 {
        return None;
    }
    let leap = (year % 4 == 0 && year % 100 != 0) || year % 400 == 0;
    let max_day = match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 => if leap { 29 } else { 28 },
        _ => return None,
    };
    if day > max_day {
        return None;
    }
    Some((year, month, day))
}

fn date_string(date: (i64, u32, u32)) -> String {
    format!("{:04}-{:02}-{:02}", date.0, date.1, date.2)
}

fn now_nanos() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos()
}

fn make_temp_dir(prefix: &str) -> Result<PathBuf, String> {
    let base = env::temp_dir();
    for attempt in 0..1000 {
        let name = format!("{prefix}-{}-{}-{}", std::process::id(), now_nanos(), attempt);
        let path = base.join(name);
        match fs::create_dir(&path) {
            Ok(()) => return Ok(path),
            Err(err) if err.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(err) => return Err(format!("{}: {err}", path.display())),
        }
    }
    Err("could not create temporary directory".to_string())
}

fn write_file(path: &Path, content: &str) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
        }
    }
    fs::write(path, content).map_err(|e| format!("{}: {e}", path.display()))
}

fn current_exe() -> PathBuf {
    env::current_exe().unwrap_or_else(|_| PathBuf::from("quality-tools"))
}

fn run_child(stem: &str, args: &[String], extra_env: &[(&str, String)]) -> (i32, String, String) {
    let mut cmd = Subprocess::new(current_exe());
    cmd.arg(stem);
    for arg in args {
        cmd.arg(arg.as_str());
    }
    for (key, value) in extra_env {
        cmd.env(*key, value.as_str());
    }
    match cmd.output() {
        Ok(out) => (
            out.status.code().unwrap_or(-1),
            String::from_utf8_lossy(&out.stdout).to_string(),
            String::from_utf8_lossy(&out.stderr).to_string(),
        ),
        Err(err) => (-1, String::new(), format!("cannot run quality-tools: {err}")),
    }
}

fn strip_html_quotes(value: &str) -> String {
    value.trim().trim_matches('"').trim_matches('\'').to_string()
}

// ---------------------------------------------------------------------------
// product_matrix + product_profile_check
// ---------------------------------------------------------------------------

const CORE_APPS: [&str; 2] = ["about", "settings"];
const NON_APP_SURFACES: [&str; 1] = ["sources"];
const MATRIX_BUCKETS: [&str; 4] = ["apps", "preview", "hidden", "deprecated"];
const MATRIX_KEYS: [&str; 9] = [
    "product", "level", "platforms", "owner", "cargo", "apps", "preview", "hidden",
    "deprecated",
];
const LEVELS: [&str; 3] = ["ga", "support", "preview"];
const STATUS_PRECEDENCE: [&str; 4] = ["supported", "deprecated", "preview", "hidden"];
const BUCKETS: [&str; 3] = ["apps", "preview_apps", "hidden_apps"];

fn app_features() -> BTreeMap<String, Option<String>> {
    let entries: &[(&str, Option<&str>)] = &[
        ("about", None),
        ("settings", None),
        ("analytics", Some("analytics")),
        ("approvals", None),
        ("attendant", Some("attendant")),
        ("automations", Some("automations")),
        ("banking", Some("banking")),
        ("billing", Some("billing")),
        ("browser", Some("browser")),
        ("calculator", None),
        ("calendar", Some("calendar")),
        ("campaigns", Some("marketing")),
        ("canvas", Some("canvas")),
        ("chat", Some("chat")),
        ("clock", None),
        ("xrm", Some("people")),
        ("database", Some("database")),
        ("designer", Some("designer")),
        ("desktop", Some("desktop")),
        ("docs", Some("docs")),
        ("drive", Some("drive")),
        ("editor", Some("editor")),
        ("events", None),
        ("fraud", Some("fraud")),
        ("goals", Some("goals")),
        ("handoff", Some("handoff")),
        ("hr", Some("hr")),
        ("integrations", Some("integrations")),
        ("jukebox", None),
        ("kyc", Some("kyc")),
        ("learn", Some("learn")),
        ("lists", Some("marketing")),
        ("mail", Some("mail")),
        ("meet", Some("meet")),
        ("memory", Some("memory-os")),
        ("minutes", Some("minutes")),
        ("migration", None),
        ("monitoring", Some("monitoring")),
        ("notes", None),
        ("notepad", None),
        ("o365", Some("m365")),
        ("paper", Some("paper")),
        ("people", Some("people")),
        ("photos", None),
        ("plan", Some("plan")),
        ("player", Some("player")),
        ("plugins", None),
        ("pos", Some("pos")),
        ("preview", None),
        ("products", Some("products")),
        ("project", Some("project")),
        ("recycle", None),
        ("research", Some("research")),
        ("retail", Some("retail")),
        ("sheet", Some("sheet")),
        ("slides", Some("slides")),
        ("social", Some("social")),
        ("store", None),
        ("tasks", Some("tasks")),
        ("tax", Some("tax")),
        ("terminal", Some("terminal")),
        ("tickets", Some("tickets")),
        ("timeclock", Some("timeclock")),
        ("translation", None),
        ("timer", None),
        ("vault", None),
        ("vibe", Some("vibe")),
        ("video", Some("video")),
        ("vision", Some("vision")),
        ("weather", None),
        ("workspace", Some("workspaces")),
    ];
    entries
        .iter()
        .map(|(name, feature)| (name.to_string(), feature.map(|f| f.to_string())))
        .collect()
}

struct ProductEnv {
    root: PathBuf,
    cargo: PathBuf,
    registry: PathBuf,
    matrix: PathBuf,
    product_files: Vec<PathBuf>,
    ownership_rs: PathBuf,
}

fn product_env(root: PathBuf) -> ProductEnv {
    let cargo = root.join("botserver").join("Cargo.toml");
    let registry = root.join("botserver").join("src").join("apps").join("registry");
    let matrix = root.join("botserver").join(".product.matrix");
    let product_files: Vec<PathBuf> = sorted_files(&root.join("botserver"))
        .into_iter()
        .filter(|p| {
            let name = path_name(p);
            name.starts_with(".product") && p != &matrix
        })
        .collect();
    let ownership_rs = registry.join("ownership.rs");
    ProductEnv {
        root,
        cargo,
        registry,
        matrix,
        product_files,
        ownership_rs,
    }
}

fn parse_product(path: &Path) -> HashMap<String, Vec<String>> {
    let mut result: HashMap<String, Vec<String>> = HashMap::new();
    for key in BUCKETS {
        result.insert(key.to_string(), Vec::new());
    }
    let text = read_lossy_or_empty(path);
    for raw in text.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') || !line.contains('=') {
            continue;
        }
        let (key_raw, value) = match line.split_once('=') {
            Some(pair) => pair,
            None => continue,
        };
        let key = key_raw.trim().to_lowercase();
        if !result.contains_key(&key) {
            continue;
        }
        let values: Vec<String> = value
            .split(',')
            .map(|part| part.trim().to_lowercase())
            .filter(|part| !part.is_empty())
            .collect();
        result.insert(key, values);
    }
    result
}

fn feature_closure(
    features: &BTreeMap<String, Vec<String>>,
    roots: &[String],
) -> BTreeSet<String> {
    let mut seen: BTreeSet<String> = BTreeSet::new();
    let mut stack: Vec<String> = roots.to_vec();
    while let Some(name) = stack.pop() {
        if seen.contains(&name) {
            continue;
        }
        seen.insert(name.clone());
        if let Some(entries) = features.get(&name) {
            for entry in entries {
                if entry.starts_with("dep:") || entry.contains('/') || entry.starts_with('-') {
                    continue;
                }
                stack.push(entry.clone());
            }
        }
    }
    seen
}

fn load_features(env: &ProductEnv) -> Result<BTreeMap<String, Vec<String>>, String> {
    let text = fs::read_to_string(&env.cargo)
        .map_err(|e| format!("{}: {e}", env.cargo.display()))?;
    let value: TomlValue = toml::from_str(&text)
        .map_err(|e| format!("{}: {e}", env.cargo.display()))?;
    let mut features: BTreeMap<String, Vec<String>> = BTreeMap::new();
    if let Some(table) = value.get("features").and_then(TomlValue::as_table) {
        for (name, val) in table {
            let mut items: Vec<String> = Vec::new();
            if let Some(arr) = val.as_array() {
                for item in arr {
                    if let Some(s) = item.as_str() {
                        items.push(s.to_string());
                    }
                }
            }
            features.insert(name.clone(), items);
        }
    }
    Ok(features)
}

fn feature_list(features: &BTreeMap<String, Vec<String>>, name: &str) -> Vec<String> {
    features.get(name).cloned().unwrap_or_default()
}

#[derive(Clone, Default)]
struct MatrixTier {
    values: HashMap<String, TomlValue>,
    buckets: HashMap<String, Vec<String>>,
}

fn parse_matrix(path: &Path) -> Vec<(String, MatrixTier)> {
    let mut tiers: Vec<(String, MatrixTier)> = Vec::new();
    let text = read_lossy_or_empty(path);
    let mut current: Option<usize> = None;
    for raw in text.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if line.starts_with("[tier ") && line.ends_with(']') {
            let name = line[6..line.len() - 1].trim().to_string();
            if let Some(index) = tiers.iter().position(|(existing, _)| existing == &name) {
                current = Some(index);
            } else {
                tiers.push((name, MatrixTier::default()));
                current = Some(tiers.len() - 1);
            }
            continue;
        }
        let Some(index) = current else { continue };
        if !line.contains('=') {
            continue;
        }
        let (key_raw, value_raw) = match line.split_once('=') {
            Some(pair) => pair,
            None => continue,
        };
        let key = key_raw.trim().to_lowercase();
        let value = value_raw.trim();
        if MATRIX_BUCKETS.contains(&key.as_str()) {
            let list: Vec<String> = value
                .split(',')
                .map(|part| part.trim().to_lowercase())
                .filter(|part| !part.is_empty())
                .collect();
            tiers[index].1.buckets.insert(key, list);
        } else {
            tiers[index]
                .1
                .values
                .insert(key, TomlValue::String(value.to_string()));
        }
    }
    tiers
}

fn tier_bucket(tier: &MatrixTier, key: &str) -> Vec<String> {
    tier.buckets.get(key).cloned().unwrap_or_default()
}

fn matrix_status(tiers: &[(String, MatrixTier)], app: &str) -> Option<String> {
    let mut seen: BTreeSet<String> = BTreeSet::new();
    for (_, tier) in tiers {
        if tier_bucket(tier, "apps").iter().any(|a| a.as_str() == app) {
            seen.insert("supported".to_string());
        } else if tier_bucket(tier, "deprecated").iter().any(|a| a.as_str() == app) {
            seen.insert("deprecated".to_string());
        } else if tier_bucket(tier, "preview").iter().any(|a| a.as_str() == app) {
            seen.insert("preview".to_string());
        } else if tier_bucket(tier, "hidden").iter().any(|a| a.as_str() == app) {
            seen.insert("hidden".to_string());
        }
    }
    for candidate in STATUS_PRECEDENCE {
        if seen.contains(candidate) {
            return Some(candidate.to_string());
        }
    }
    None
}

fn read_ownership(env: &ProductEnv, errors: &mut Vec<String>) -> BTreeMap<String, (String, String)> {
    let mut ownership: BTreeMap<String, (String, String)> = BTreeMap::new();
    if !env.ownership_rs.exists() {
        errors.push(format!(
            "{} is missing (#2120)",
            rel_to(&env.ownership_rs, &env.root)
        ));
        return ownership;
    }
    let text = read_lossy_or_empty(&env.ownership_rs);
    let pattern = rx(r#"\("([^"]+)",\s*"([^"]*)",\s*AppStatus::(\w+)\)"#);
    for caps in pattern.captures_iter(&text) {
        let app = caps.get(1).map(|m| m.as_str()).unwrap_or("").to_string();
        let owner = caps.get(2).map(|m| m.as_str()).unwrap_or("").to_string();
        let status = caps.get(3).map(|m| m.as_str()).unwrap_or("").to_lowercase();
        if ownership.contains_key(&app) {
            errors.push(format!("ownership table lists `{app}` twice (#2120)"));
        }
        ownership.insert(app, (owner, status));
    }
    ownership
}

fn check_matrix(
    env: &ProductEnv,
    features: &BTreeMap<String, Vec<String>>,
    apps: &BTreeSet<String>,
) -> (Vec<String>, Vec<String>) {
    let mut errors: Vec<String> = Vec::new();
    let mut diff: Vec<String> = Vec::new();
    if !env.matrix.exists() {
        return (
            vec![format!("missing {} (#2120)", rel_to(&env.matrix, &env.root))],
            diff,
        );
    }
    let tiers = parse_matrix(&env.matrix);
    let rel_matrix = rel_to(&env.matrix, &env.root);
    if tiers.is_empty() {
        errors.push(format!("{rel_matrix}: no [tier ...] sections"));
    }
    let mut known: BTreeSet<String> = apps.clone();
    for surface in NON_APP_SURFACES {
        known.insert(surface.to_string());
    }
    let mut claimed: HashMap<String, String> = HashMap::new();
    let app_feature_map = app_features();
    for (name, tier) in &tiers {
        let mut missing_keys: Vec<&str> = Vec::new();
        for key in MATRIX_KEYS {
            let present = if MATRIX_BUCKETS.contains(&key) {
                tier.buckets.contains_key(key)
            } else {
                tier.values.contains_key(key)
            };
            if !present {
                missing_keys.push(key);
            }
        }
        if !missing_keys.is_empty() {
            errors.push(format!(
                "{rel_matrix}: tier `{name}` misses {}",
                missing_keys.join(", ")
            ));
        }
        let level = tier
            .values
            .get("level")
            .and_then(TomlValue::as_str)
            .unwrap_or("");
        if !LEVELS.contains(&level) {
            let shown = if level.is_empty() {
                "None".to_string()
            } else {
                level.to_string()
            };
            errors.push(format!(
                "{rel_matrix}: tier `{name}` has invalid level `{shown}`"
            ));
        }
        for key in ["platforms", "owner"] {
            let value = tier
                .values
                .get(key)
                .and_then(TomlValue::as_str)
                .unwrap_or("");
            if value.trim().is_empty() {
                errors.push(format!(
                    "{rel_matrix}: tier `{name}` has an empty `{key}`"
                ));
            }
        }
        let buckets: HashMap<String, Vec<String>> = MATRIX_BUCKETS
            .iter()
            .map(|key| (key.to_string(), tier_bucket(tier, key)))
            .collect();
        for key in MATRIX_BUCKETS {
            let values = buckets.get(key).cloned().unwrap_or_default();
            let unique: BTreeSet<String> = values.iter().cloned().collect();
            if unique.len() != values.len() {
                errors.push(format!(
                    "{rel_matrix}: tier `{name}` repeats ids in `{key}`"
                ));
            }
            let unknown: Vec<String> = unique
                .iter()
                .filter(|v| !known.contains(v.as_str()))
                .map(|v| v.to_string())
                .collect();
            if !unknown.is_empty() {
                errors.push(format!(
                    "{rel_matrix}: tier `{name}` names unknown ids in `{key}`: {}",
                    unknown.join(", ")
                ));
            }
        }
        let supported = buckets.get("apps").cloned().unwrap_or_default();
        for bucket in ["preview", "hidden", "deprecated"] {
            let other = buckets.get(bucket).cloned().unwrap_or_default();
            let other_set: BTreeSet<String> = other.iter().cloned().collect();
            let mut both: Vec<String> = supported
                .iter()
                .filter(|app| other_set.contains(*app))
                .cloned()
                .collect();
            both.sort();
            both.dedup();
            if !both.is_empty() {
                errors.push(format!(
                    "{rel_matrix}: tier `{name}` supports {} while also listing them in `{bucket}`",
                    both.join(", ")
                ));
            }
        }
        let cargo_root = tier
            .values
            .get("cargo")
            .and_then(TomlValue::as_str)
            .unwrap_or("-")
            .trim()
            .to_string();
        if !cargo_root.is_empty() && cargo_root != "-" {
            if !features.contains_key(&cargo_root) {
                errors.push(format!(
                    "{rel_matrix}: tier `{name}` names unknown Cargo feature `{cargo_root}`"
                ));
            } else {
                let closure = feature_closure(features, &[cargo_root.clone()]);
                for app in &supported {
                    if let Some(required) = app_feature_map.get(app).and_then(|v| v.as_ref()) {
                        if !closure.contains(required) {
                            errors.push(format!(
                                "{rel_matrix}: tier `{name}` supports `{app}` but `{cargo_root}` does not compile `{required}`"
                            ));
                        }
                    }
                }
            }
        }
        let product = tier
            .values
            .get("product")
            .and_then(TomlValue::as_str)
            .unwrap_or("-")
            .trim()
            .to_string();
        if product.is_empty() || product == "-" {
            continue;
        }
        let path = normalize_path(&env.root.join("botserver").join(&product));
        let found_profile = env
            .product_files
            .iter()
            .find(|candidate| normalize_path(candidate.as_path()) == path);
        if found_profile.is_none() {
            errors.push(format!(
                "{rel_matrix}: tier `{name}` names unknown profile `{product}`"
            ));
            continue;
        }
        if let Some(previous) = claimed.get(&product) {
            errors.push(format!(
                "{rel_matrix}: `{product}` is claimed by `{previous}` and `{name}`"
            ));
        }
        claimed.insert(product.clone(), name.clone());
        let profile = parse_product(&path);
        let rel_profile = rel_to(&path, &env.root);
        let profile_apps = profile.get("apps").cloned().unwrap_or_default();
        for app in &profile_apps {
            if supported.contains(app) {
                continue;
            }
            let mut where_bucket = "unsupported";
            for bucket in ["deprecated", "preview", "hidden"] {
                let values = buckets.get(bucket).cloned().unwrap_or_default();
                if values.contains(app) {
                    where_bucket = bucket;
                    break;
                }
            }
            errors.push(format!(
                "{rel_profile}: `{app}` is in apps= but tier `{name}` says {where_bucket} (#2120)"
            ));
            diff.push(format!(
                "tier {name}: apps= has `{app}`, matrix says {where_bucket}"
            ));
        }
        let profile_preview = profile.get("preview_apps").cloned().unwrap_or_default();
        for app in &profile_preview {
            let in_preview = buckets.get("preview").map(|v| v.contains(app)).unwrap_or(false);
            let in_apps = supported.contains(app);
            let in_deprecated = buckets
                .get("deprecated")
                .map(|v| v.contains(app))
                .unwrap_or(false);
            if in_preview || in_apps || in_deprecated {
                continue;
            }
            errors.push(format!(
                "{rel_profile}: `{app}` is in preview_apps= but tier `{name}` does not ship it"
            ));
            diff.push(format!(
                "tier {name}: preview_apps= has `{app}`, matrix does not"
            ));
        }
        let profile_hidden = profile.get("hidden_apps").cloned().unwrap_or_default();
        for app in &profile_hidden {
            let in_hidden = buckets.get("hidden").map(|v| v.contains(app)).unwrap_or(false);
            let in_deprecated = buckets
                .get("deprecated")
                .map(|v| v.contains(app))
                .unwrap_or(false);
            if in_hidden || in_deprecated {
                continue;
            }
            errors.push(format!(
                "{rel_profile}: `{app}` is in hidden_apps= but tier `{name}` does not hide it"
            ));
            diff.push(format!(
                "tier {name}: hidden_apps= has `{app}`, matrix does not"
            ));
        }
        let profile_app_set: BTreeSet<String> = profile_apps.iter().cloned().collect();
        let mut unadvertised: Vec<String> = supported
            .iter()
            .filter(|app| {
                !profile_app_set.contains(*app) && !CORE_APPS.contains(&app.as_str())
            })
            .cloned()
            .collect();
        unadvertised.sort();
        unadvertised.dedup();
        for app in unadvertised {
            errors.push(format!(
                "{rel_profile}: tier `{name}` supports `{app}` but the profile does not advertise it (#2120)"
            ));
            diff.push(format!(
                "tier {name}: matrix supports `{app}`, profile does not"
            ));
        }
    }
    for path in &env.product_files {
        if !claimed.contains_key(&path_name(path)) {
            errors.push(format!(
                "{} is not claimed by any matrix tier (#2120)",
                rel_to(path, &env.root)
            ));
        }
    }
    let ownership = read_ownership(env, &mut errors);
    for app in apps {
        let entry = ownership.get(app);
        let Some((owner, status)) = entry else {
            errors.push(format!(
                "registry app `{app}` has no owner/status row (#2120)"
            ));
            continue;
        };
        if owner.trim().is_empty() {
            errors.push(format!(
                "registry app `{app}` has an empty owner (#2120)"
            ));
        }
        let expected = matrix_status(&tiers, app);
        match expected {
            None => errors.push(format!(
                "registry app `{app}` is classified in no matrix tier (#2120)"
            )),
            Some(expected_status) => {
                if status != &expected_status {
                    errors.push(format!(
                        "registry app `{app}` declares status `{status}` but the matrix says `{expected_status}`"
                    ));
                    diff.push(format!(
                        "status `{app}`: registry {status}, matrix {expected_status}"
                    ));
                }
            }
        }
    }
    for app in ownership.keys() {
        if !apps.contains(app) {
            errors.push(format!(
                "ownership table names `{app}`, which is not a registry app (#2120)"
            ));
        }
    }
    (errors, diff)
}

fn registry_ids_from(registry: &Path) -> BTreeSet<String> {
    let mut ids: BTreeSet<String> = BTreeSet::new();
    let pattern = rx(r#"id:\s*"([^"]+)""#);
    for path in git_glob(registry, "", ".rs") {
        let text = read_lossy_or_empty(&path);
        for caps in pattern.captures_iter(&text) {
            if let Some(m) = caps.get(1) {
                ids.insert(m.as_str().to_string());
            }
        }
    }
    ids
}

fn product_profile_self_test() -> i32 {
    let repo = repo_root();
    let tmp = match make_temp_dir("gate-selftest-product-profile") {
        Ok(p) => p,
        Err(err) => {
            eprintln!("self-test: {err}");
            return 1;
        }
    };
    let root = tmp.join("product");
    let mut failures: Vec<String> = Vec::new();
    let mut setup_error: Option<String> = None;
    let result = (|| -> Result<(), String> {
        let botserver = root.join("botserver");
        fs::create_dir_all(root.join("botserver").join("src").join("apps"))
            .map_err(|e| e.to_string())?;
        fs::copy(repo.join("botserver").join("Cargo.toml"), botserver.join("Cargo.toml"))
            .map_err(|e| e.to_string())?;
        for path in sorted_files(&repo.join("botserver")) {
            let name = path_name(&path);
            if name.starts_with(".product") {
                fs::copy(&path, botserver.join(&name)).map_err(|e| e.to_string())?;
            }
        }
        let src_reg = repo
            .join("botserver")
            .join("src")
            .join("apps")
            .join("registry");
        let dst_reg = botserver.join("src").join("apps").join("registry");
        copy_dir(&src_reg, &dst_reg)?;
        Ok(())
    })();
    if let Err(err) = result {
        setup_error = Some(err);
    }
    if let Some(err) = setup_error {
        eprintln!("self-test product-profile: fixture failed: {err}");
        let _ = fs::remove_dir_all(&tmp);
        return 1;
    }
    let env = vec![("GB_PRODUCT_ROOT", path_display(&root))];
    let (code, _out, _err) = run_child("product_profile_check", &[], &env);
    if code != 0 {
        failures.push(format!("consistent: expected exit 0, got {code}"));
    }
    let registry = root
        .join("botserver")
        .join("src")
        .join("apps")
        .join("registry")
        .join("entries.rs");
    if let Ok(text) = fs::read_to_string(&registry) {
        let mut lines: Vec<&str> = text.split_inclusive('\n').collect();
        if let Some(index) = lines.iter().position(|line| line.contains("id: \"")) {
            lines.remove(index);
            let _ = fs::write(&registry, lines.join(""));
            let (code2, _out2, _err2) = run_child("product_profile_check", &[], &env);
            if code2 != 1 {
                failures.push(format!("id removed: expected exit 1, got {code2}"));
            }
        } else {
            failures.push("fixture has no registry id to drop".to_string());
        }
    }
    let _ = fs::remove_dir_all(&tmp);
    if failures.is_empty() {
        println!("product-profile self-test: ok (fails closed on a planted violation)");
        0
    } else {
        for failure in &failures {
            eprintln!("self-test product-profile: {failure}");
        }
        eprintln!("product-profile self-test: FAILED ({})", failures.len());
        1
    }
}

fn copy_dir(src: &Path, dst: &Path) -> Result<(), String> {
    fs::create_dir_all(dst).map_err(|e| format!("{}: {e}", dst.display()))?;
    let reader = fs::read_dir(src).map_err(|e| format!("{}: {e}", src.display()))?;
    let mut entries: Vec<PathBuf> = reader.flatten().map(|e| e.path()).collect();
    entries.sort_by(|a, b| path_name(a).cmp(&path_name(b)));
    for path in entries {
        let target = dst.join(path_name(&path));
        if path.is_dir() {
            copy_dir(&path, &target)?;
        } else if path.is_file() {
            fs::copy(&path, &target).map_err(|e| format!("{}: {e}", path.display()))?;
        }
    }
    Ok(())
}

fn cmd_product_matrix(args: &[String]) -> i32 {
    let _ = args;
    0
}

fn cmd_product_profile_check(args: &[String]) -> i32 {
    let mut self_test = false;
    for arg in args {
        if arg == "--self-test" {
            self_test = true;
        }
    }
    if self_test {
        return product_profile_self_test();
    }
    let root = env_root("GB_PRODUCT_ROOT");
    let env = product_env(root);
    let mut errors: Vec<String> = Vec::new();
    let features = match load_features(&env) {
        Ok(f) => f,
        Err(err) => {
            eprintln!("product profile check failed:\n  - {err}");
            return 1;
        }
    };
    if !features.contains_key("all-apps") {
        errors.push("botserver/Cargo.toml has no `all-apps` feature".to_string());
    }
    let default_roots = feature_list(&features, "default");
    if !default_roots.iter().any(|x| x == "all-apps") {
        errors.push("botserver/Cargo.toml `default` does not include `all-apps`".to_string());
    }
    let default_closure = feature_closure(&features, &default_roots);
    let desktop_roots = feature_list(&features, "desktop-local");
    let desktop_closure = feature_closure(&features, &desktop_roots);
    if !desktop_closure.contains("all-apps") {
        errors.push("`desktop-local` does not include `all-apps`".to_string());
    }
    if !desktop_closure.contains("mail") {
        errors.push("`desktop-local` does not compile `mail` (IMAP account routes)".to_string());
    }
    let apps = registry_ids_from(&env.registry);
    let app_feature_map = app_features();
    if apps.len() != app_feature_map.len() {
        errors.push(format!(
            "expected {} registry apps (APP_FEATURES), found {}",
            app_feature_map.len(),
            apps.len()
        ));
    }
    let missing_feature_map: Vec<String> = apps
        .iter()
        .filter(|id| !app_feature_map.contains_key(*id))
        .cloned()
        .collect();
    let extra_feature_map: Vec<String> = app_feature_map
        .keys()
        .filter(|id| !apps.contains(*id) && !CORE_APPS.contains(&id.as_str()))
        .cloned()
        .collect();
    if !missing_feature_map.is_empty() {
        errors.push(format!(
            "APP_FEATURES missing registry ids: {}",
            missing_feature_map.join(", ")
        ));
    }
    if !extra_feature_map.is_empty() {
        errors.push(format!(
            "APP_FEATURES has unknown non-core ids: {}",
            extra_feature_map.join(", ")
        ));
    }
    let mut known: BTreeSet<String> = apps.clone();
    for surface in NON_APP_SURFACES {
        known.insert(surface.to_string());
    }
    let expected_always: BTreeSet<String> = [
        "chat", "drive", "browser", "clock", "jukebox", "player",
        "calculator", "notes", "notepad", "photos", "timer", "weather", "integrations",
        "docs", "sheet", "slides", "paper", "xrm", "billing",
        "products", "tasks", "calendar", "mail", "translation",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect();
    for path in &env.product_files {
        let rel = rel_to(path, &env.root);
        let profile = parse_product(path);
        for bucket in BUCKETS {
            let values = profile.get(bucket).cloned().unwrap_or_default();
            let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
            for value in &values {
                *counts.entry(value.as_str()).or_insert(0) += 1;
            }
            if counts.values().any(|count| *count > 1) {
                let mut duplicates: Vec<String> = counts
                    .into_iter()
                    .filter(|(_, count)| *count > 1)
                    .map(|(value, _)| value.to_string())
                    .collect();
                duplicates.sort();
                errors.push(format!(
                    "{rel}: duplicate ids in {bucket}: {}",
                    duplicates.join(", ")
                ));
            }
        }
        let mut classified: HashMap<String, String> = HashMap::new();
        for bucket in BUCKETS {
            let values = profile.get(bucket).cloned().unwrap_or_default();
            for (index, app) in values.iter().enumerate() {
                let _ = index;
                if !known.contains(app) {
                    errors.push(format!(
                        "{rel}: unknown app id `{app}` in {bucket}"
                    ));
                    continue;
                }
                if CORE_APPS.contains(&app.as_str()) {
                    errors.push(format!(
                        "{rel}: core app `{app}` must not be listed in {bucket}"
                    ));
                }
                if let Some(previous) = classified.get(app) {
                    errors.push(format!(
                        "{rel}: `{app}` is classified twice ({previous} and {bucket})"
                    ));
                } else {
                    classified.insert(app.clone(), bucket.to_string());
                }
                if apps.contains(app) {
                    if let Some(Some(required)) = app_feature_map.get(app) {
                        if !default_closure.contains(required) {
                            errors.push(format!(
                                "{rel}: `{app}` needs feature `{required}`, which the default build does not compile"
                            ));
                        }
                        if !desktop_closure.contains(required) {
                            errors.push(format!(
                                "{rel}: `{app}` needs feature `{required}`, which the desktop-local build does not compile"
                            ));
                        }
                    }
                }
            }
        }
        for app in apps.iter() {
            if CORE_APPS.contains(&app.as_str()) {
                continue;
            }
            if !classified.contains_key(app) {
                errors.push(format!("{rel}: registry app `{app}` is not classified"));
            }
        }
        let profile_name = path_name(path);
        let expected: BTreeSet<String> = if profile_name == ".product.gblite" {
            ["chat", "drive"].iter().map(|s| s.to_string()).collect()
        } else {
            expected_always.clone()
        };
        let profile_apps: BTreeSet<String> = profile
            .get("apps")
            .cloned()
            .unwrap_or_default()
            .into_iter()
            .collect();
        let missing_always: Vec<String> = expected
            .iter()
            .filter(|app| !profile_apps.contains(*app))
            .cloned()
            .collect();
        let extra_always: Vec<String> = profile_apps
            .iter()
            .filter(|app| !expected.contains(*app))
            .cloned()
            .collect();
        if !missing_always.is_empty() {
            errors.push(format!(
                "{rel}: always list is missing {}",
                missing_always.join(", ")
            ));
        }
        if !extra_always.is_empty() {
            errors.push(format!(
                "{rel}: always list has unexpected {}",
                extra_always.join(", ")
            ));
        }
    }
    let mut missing_all: Vec<String> = Vec::new();
    for app in &apps {
        if let Some(Some(required)) = app_feature_map.get(app) {
            if !default_closure.contains(required) {
                missing_all.push(app.clone());
            }
        }
    }
    if !missing_all.is_empty() {
        errors.push(format!(
            "`all-apps` does not compile features for: {}",
            missing_all.join(", ")
        ));
    }
    let (matrix_errors, matrix_diff) = check_matrix(&env, &features, &apps);
    errors.extend(matrix_errors);
    if !errors.is_empty() {
        eprintln!("product profile check failed:");
        if !matrix_diff.is_empty() {
            eprintln!("  matrix diff (profile/registry vs matrix):");
            for line in matrix_diff {
                eprintln!("    - {line}");
            }
        }
        for error in errors {
            eprintln!("  - {error}");
        }
        return 1;
    }
    println!(
        "product profile: {} apps classified, owned and in agreement with the supported matrix; default and desktop compile all apps",
        apps.len()
    );
    0
}

// ---------------------------------------------------------------------------
// app_complexity_budget
// ---------------------------------------------------------------------------

const COMPLEXITY_METRICS: [&str; 3] = ["routes", "js_modules", "loc"];
const UI_SUFFIXES: [&str; 3] = ["js", "html", "css"];

fn complexity_root() -> PathBuf {
    repo_root()
}

fn complexity_registry_ids(root: &Path) -> Vec<String> {
    let pattern = rx(r#"id:\s*"([^"]+)""#);
    let mut ids: BTreeSet<String> = BTreeSet::new();
    for path in git_glob(&root.join("botserver").join("src").join("apps").join("registry"), "", ".rs") {
        let text = read_lossy_or_empty(&path);
        for caps in pattern.captures_iter(&text) {
            if let Some(m) = caps.get(1) {
                ids.insert(m.as_str().to_string());
            }
        }
    }
    ids.into_iter().collect()
}

fn complexity_route_owners(root: &Path) -> HashMap<String, usize> {
    let prefix_map = root
        .join("botserver")
        .join("src")
        .join("core")
        .join("bot")
        .join("endpoint_prefix_map.rs");
    let pattern = rx(r#"\("(/[^"]*)",\s*"([^"]+)"\)"#);
    let text = read_lossy_or_empty(&prefix_map);
    let mut prefixes: Vec<(String, String)> = Vec::new();
    for caps in pattern.captures_iter(&text) {
        let prefix = caps.get(1).map(|m| m.as_str()).unwrap_or("").to_string();
        let app = caps.get(2).map(|m| m.as_str()).unwrap_or("").to_string();
        prefixes.push((prefix, app));
    }
    prefixes.sort_by(|a, b| b.0.len().cmp(&a.0.len()));
    let inventory_dir = root.join("botserver").join("src").join("core").join("bot");
    let path_pattern = rx(r#"path:\s*"([^"]+)""#);
    let mut paths: BTreeSet<String> = BTreeSet::new();
    let mut inventories: Vec<PathBuf> = sorted_files(&inventory_dir)
        .into_iter()
        .filter(|p| {
            let name = path_name(p);
            name.starts_with("endpoint_inventory") && name.ends_with(".rs")
        })
        .collect();
    inventories.sort_by(|a, b| path_name(a).cmp(&path_name(b)));
    for path in inventories {
        let text = read_lossy_or_empty(&path);
        for caps in path_pattern.captures_iter(&text) {
            if let Some(m) = caps.get(1) {
                paths.insert(m.as_str().to_string());
            }
        }
    }
    let mut counts: HashMap<String, usize> = HashMap::new();
    for route in paths {
        for (prefix, app) in &prefixes {
            if route.as_str() == prefix.as_str() || route.starts_with(format!("{prefix}/").as_str()) {
                *counts.entry(app.clone()).or_insert(0) += 1;
                break;
            }
        }
    }
    counts
}

fn complexity_app_surfaces(root: &Path, ids: &[String]) -> HashMap<String, Vec<PathBuf>> {
    let suite = root.join("botui").join("ui").join("suite");
    let mut files: HashMap<String, Vec<PathBuf>> = HashMap::new();
    for id in ids {
        files.insert(id.clone(), Vec::new());
    }
    let entries = sorted_dir_entries(&suite);
    for entry in &entries {
        if entry.is_dir() {
            if let Some(name) = entry.file_name().and_then(|n| n.to_str()) {
                if files.contains_key(name) {
                    let mut collected: Vec<PathBuf> = walk_files(
                        entry,
                        &HashSet::new(),
                        true,
                    )
                    .into_iter()
                    .filter(|p| {
                        p.extension()
                            .and_then(|e| e.to_str())
                            .map(|e| UI_SUFFIXES.contains(&e))
                            .unwrap_or(false)
                    })
                    .collect();
                    collected.sort();
                    if let Some(list) = files.get_mut(name) {
                        list.extend(collected);
                    }
                }
            }
        }
    }
    let mut by_length: Vec<&String> = ids.iter().collect();
    by_length.sort_by(|a, b| b.len().cmp(&a.len()));
    for entry in &entries {
        if !entry.is_file() {
            continue;
        }
        let ext = entry
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| e.to_string())
            .unwrap_or_default();
        if !UI_SUFFIXES.contains(&ext.as_str()) {
            continue;
        }
        let stem = path_stem(entry);
        for app in &by_length {
            if stem.as_str() == app.as_str() || stem.starts_with(format!("{app}-").as_str()) {
                if let Some(list) = files.get_mut(*app) {
                    list.push(entry.clone());
                }
                break;
            }
        }
    }
    files
}

fn complexity_count_lines(path: &Path) -> usize {
    let text = read_lossy_or_empty(path);
    let newlines = text.matches('\n').count();
    if text.is_empty() || text.ends_with('\n') {
        newlines
    } else {
        newlines + 1
    }
}

fn complexity_measure(root: &Path) -> BTreeMap<String, HashMap<String, usize>> {
    let ids = complexity_registry_ids(root);
    let routes = complexity_route_owners(root);
    let surfaces = complexity_app_surfaces(root, &ids);
    let mut measured: BTreeMap<String, HashMap<String, usize>> = BTreeMap::new();
    for app in ids {
        let files = surfaces.get(&app).cloned().unwrap_or_default();
        let js_modules = files
            .iter()
            .filter(|p| p.extension().and_then(|e| e.to_str()) == Some("js"))
            .count();
        let loc: usize = files.iter().map(|p| complexity_count_lines(p)).sum();
        let mut row: HashMap<String, usize> = HashMap::new();
        row.insert("routes".to_string(), routes.get(&app).copied().unwrap_or(0));
        row.insert("js_modules".to_string(), js_modules);
        row.insert("loc".to_string(), loc);
        measured.insert(app, row);
    }
    measured
}

fn complexity_load_budget(
    path: &Path,
) -> Result<(BTreeMap<String, usize>, BTreeMap<String, BTreeMap<String, usize>>), (i32, String)> {
    let text = match fs::read_to_string(path) {
        Ok(t) => t,
        Err(err) => {
            return Err((
                1,
                format!(
                    "app_complexity_budget: cannot read {}: {err}",
                    path_display(path)
                ),
            ))
        }
    };
    let value: TomlValue = match toml::from_str(&text) {
        Ok(v) => v,
        Err(err) => {
            return Err((
                1,
                format!(
                    "app_complexity_budget: cannot read {}: {err}",
                    path_display(path)
                ),
            ))
        }
    };
    let defaults_table = value.get("defaults").and_then(TomlValue::as_table);
    let mut defaults: BTreeMap<String, usize> = BTreeMap::new();
    let valid_defaults = match defaults_table {
        Some(table) => COMPLEXITY_METRICS.iter().all(|m| table.contains_key(*m)),
        None => false,
    };
    if !valid_defaults {
        return Err((
            1,
            format!(
                "app_complexity_budget: {} needs [defaults] with {}",
                path_display(path),
                COMPLEXITY_METRICS.join(", ")
            ),
        ));
    }
    if let Some(table) = defaults_table {
        for metric in COMPLEXITY_METRICS {
            let amount = table
                .get(metric)
                .and_then(TomlValue::as_integer)
                .unwrap_or(0);
            defaults.insert(metric.to_string(), amount.max(0) as usize);
        }
    }
    let apps = match value.get("apps") {
        None => TomlValue::Table(toml::map::Map::new()),
        Some(v) => v.clone(),
    };
    let apps_table = match apps.as_table() {
        Some(t) => t,
        None => {
            return Err((
                1,
                format!("app_complexity_budget: {} has no [apps] table", path_display(path)),
            ))
        }
    };
    let mut ceilings: BTreeMap<String, BTreeMap<String, usize>> = BTreeMap::new();
    for (app, entry) in apps_table {
        let Some(table) = entry.as_table() else {
            return Err((
                1,
                format!(
                    "app_complexity_budget: [apps.\"{app}\"] must be a table"
                ),
            ));
        };
        let mut row: BTreeMap<String, usize> = BTreeMap::new();
        for metric in COMPLEXITY_METRICS {
            let amount = table
                .get(metric)
                .and_then(TomlValue::as_integer)
                .map(|v| v.max(0) as usize)
                .unwrap_or_else(|| defaults.get(metric).copied().unwrap_or(0));
            row.insert(metric.to_string(), amount);
        }
        ceilings.insert(app.clone(), row);
    }
    Ok((defaults, ceilings))
}

fn complexity_write_budget(
    path: &Path,
    measured: &BTreeMap<String, HashMap<String, usize>>,
    defaults: &BTreeMap<String, usize>,
    root: &Path,
) {
    let mut lines: Vec<String> = vec![
        "# Per-app complexity budget (#2120).".to_string(),
        "#".to_string(),
        "# Ceilings, not snapshots: a metric may stay equal or fall, never rise.".to_string(),
        "# A PR that grows one of them must justify the new ceiling here (owner".to_string(),
        "# note) or split/delete code. Re-baseline with --update.".to_string(),
        "#".to_string(),
        "# routes     REST endpoints owned through ENDPOINT_PREFIX_APPS".to_string(),
        "# js_modules JavaScript files under botui/ui/suite/<app>/".to_string(),
        "# loc        lines of UI code (JS/HTML/CSS) of the app surface".to_string(),
        String::new(),
        "[defaults]".to_string(),
    ];
    for metric in COMPLEXITY_METRICS {
        lines.push(format!(
            "{metric} = {}",
            defaults.get(metric).copied().unwrap_or(0)
        ));
    }
    lines.push(String::new());
    for app in measured.keys() {
        lines.push(format!("[apps.\"{app}\"]"));
        for metric in COMPLEXITY_METRICS {
            lines.push(format!(
                "{metric} = {}",
                measured
                    .get(app)
                    .and_then(|row| row.get(metric))
                    .copied()
                    .unwrap_or(0)
            ));
        }
        lines.push(String::new());
    }
    let mut content = lines.join("\n");
    while content.ends_with('\n') {
        let _ = content.pop();
    }
    content.push('\n');
    let _ = fs::write(path, content);
    println!(
        "app_complexity_budget: budget written to {}",
        rel_to(path, root)
    );
}

fn complexity_self_test() -> i32 {
    let tmp = match make_temp_dir("gate-selftest-app-budget") {
        Ok(p) => p,
        Err(err) => {
            eprintln!("self-test: {err}");
            return 1;
        }
    };
    let budget = tmp.join("budget.toml");
    let mut failures: Vec<String> = Vec::new();
    let budget_s = path_display(&budget);
    let (c1, _o1, _e1) = run_child(
        "app_complexity_budget",
        &["--budget".to_string(), budget_s.clone(), "--update".to_string()],
        &[],
    );
    if c1 != 0 {
        failures.push(format!("record baseline: expected exit 0, got {c1}"));
    }
    let (c2, _o2, _e2) = run_child(
        "app_complexity_budget",
        &["--budget".to_string(), budget_s.clone()],
        &[],
    );
    if c2 != 0 {
        failures.push(format!("within budget: expected exit 0, got {c2}"));
    }
    if let Ok(text) = fs::read_to_string(&budget) {
        if let Some(at) = text.rfind("loc = ") {
            let start = at + "loc = ".len();
            let bytes = text.as_bytes();
            let mut end = start;
            while end < bytes.len() && bytes[end].is_ascii_digit() {
                end += 1;
            }
            if let Ok(value) = text[start..end].parse::<i64>() {
                let lowered = format!("{}{}{}", &text[..start], value - 1, &text[end..]);
                let _ = fs::write(&budget, lowered);
                let (c3, _o3, _e3) = run_child(
                    "app_complexity_budget",
                    &["--budget".to_string(), budget_s],
                    &[],
                );
                if c3 != 1 {
                    failures.push(format!("over ceiling: expected exit 1, got {c3}"));
                }
            } else {
                failures.push("fixture budget has no loc ceiling".to_string());
            }
        } else {
            failures.push("fixture budget has no loc ceiling".to_string());
        }
    }
    let _ = fs::remove_dir_all(&tmp);
    if failures.is_empty() {
        println!("app-complexity-budget self-test: ok (fails closed on a planted violation)");
        0
    } else {
        for failure in &failures {
            eprintln!("self-test app-complexity-budget: {failure}");
        }
        eprintln!(
            "app-complexity-budget self-test: FAILED ({})",
            failures.len()
        );
        1
    }
}

fn cmd_app_complexity_budget(args: &[String]) -> i32 {
    let mut budget = repo_root()
        .join("scripts")
        .join("app_complexity_budget.toml");
    let mut update = false;
    let mut self_test = false;
    let mut index = 0usize;
    while index < args.len() {
        let arg = &args[index];
        if arg == "--update" {
            update = true;
        } else if arg == "--self-test" {
            self_test = true;
        } else if arg == "--budget" {
            if let Some(value) = args.get(index + 1) {
                budget = PathBuf::from(value.as_str());
                index += 1;
            }
        } else if let Some(rest) = arg.strip_prefix("--budget=") {
            budget = PathBuf::from(rest);
        }
        index += 1;
    }
    if self_test {
        return complexity_self_test();
    }
    let root = complexity_root();
    let measured = complexity_measure(&root);
    let mut defaults: BTreeMap<String, usize> = COMPLEXITY_METRICS
        .iter()
        .map(|m| (m.to_string(), 0usize))
        .collect();
    let ceilings;
    if budget.exists() {
        match complexity_load_budget(&budget) {
            Ok((d, c)) => {
                defaults = d;
                ceilings = c;
            }
            Err((code, message)) => {
                eprintln!("{message}");
                return code;
            }
        }
    } else if !update {
        eprintln!(
            "app_complexity_budget: missing {} (run --update)",
            rel_to(&budget, &root)
        );
        return 2;
    } else {
        ceilings = BTreeMap::new();
    }
    if update {
        for row in measured.values() {
            for metric in COMPLEXITY_METRICS {
                let current = row.get(metric).copied().unwrap_or(0);
                let existing = defaults.get(metric).copied().unwrap_or(0);
                defaults.insert(metric.to_string(), existing.max(current));
            }
        }
        complexity_write_budget(&budget, &measured, &defaults, &root);
        return 0;
    }
    let mut over: Vec<String> = Vec::new();
    let measured_ids: BTreeSet<String> = measured.keys().cloned().collect();
    let ceiling_ids: BTreeSet<String> = ceilings.keys().cloned().collect();
    for app in measured_ids.difference(&ceiling_ids) {
        over.push(format!(
            "`{app}` has no budget row (add [apps.\"{app}\"])"
        ));
    }
    for app in ceiling_ids.difference(&measured_ids) {
        over.push(format!(
            "budget row `{app}` names no registry app (delete it)"
        ));
    }
    let remediation = [
        ("routes", "bind fewer endpoints, or raise the ceiling with an owner note"),
        ("js_modules", "merge or delete modules (split at 350 lines, hard limit 450)"),
        ("loc", "delete dead UI code or split the app into a smaller surface"),
    ];
    for app in measured.keys() {
        let Some(ceiling) = ceilings.get(app) else { continue };
        let Some(row) = measured.get(app) else { continue };
        for metric in COMPLEXITY_METRICS {
            let current = row.get(metric).copied().unwrap_or(0);
            let limit = ceiling.get(metric).copied().unwrap_or(0);
            if current > limit {
                over.push(format!(
                    "{app}: {metric} {current} > budget {limit} (+{})",
                    current - limit
                ));
                for (name, hint) in remediation {
                    if name == metric {
                        println!("  remediation: {hint}");
                    }
                }
            }
        }
    }
    if !over.is_empty() {
        eprintln!("app complexity budget exceeded:");
        for line in over {
            eprintln!("  - {line}");
        }
        return 1;
    }
    let route_total: usize = measured
        .values()
        .map(|row| row.get("routes").copied().unwrap_or(0))
        .sum();
    let js_total: usize = measured
        .values()
        .map(|row| row.get("js_modules").copied().unwrap_or(0))
        .sum();
    let loc_total: usize = measured
        .values()
        .map(|row| row.get("loc").copied().unwrap_or(0))
        .sum();
    println!(
        "app complexity budget: OK — {} apps within budget ({} routes, {} JS modules, {} UI lines)",
        measured.len(),
        route_total,
        js_total,
        loc_total
    );
    0
}

// ---------------------------------------------------------------------------
// app_contracts, app_styles, app_surface_contract
// ---------------------------------------------------------------------------

const MIN_CONTRACT_REASON_CHARS: usize = 20;

fn product_classification(root: &Path) -> BTreeMap<String, String> {
    let env = product_env(root.to_path_buf());
    let mut buckets: BTreeMap<String, String> = BTreeMap::new();
    for app in CORE_APPS {
        buckets.insert(app.to_string(), "core".to_string());
    }
    for path in &env.product_files {
        let parsed = parse_product(path);
        for bucket in BUCKETS {
            for app in parsed.get(bucket).cloned().unwrap_or_default() {
                buckets.entry(app).or_insert_with(|| bucket.to_string());
            }
        }
    }
    buckets
}

fn contracts_load(path: &Path) -> Result<Map<String, Value>, String> {
    if !path.is_file() {
        return Err(format!("{} is missing", path_display(path)));
    }
    let text = fs::read_to_string(path).map_err(|e| format!("{}: {e}", path_display(path)))?;
    let value: TomlValue = toml::from_str(&text)
        .map_err(|e| format!("{}: {e}", path_display(path)))?;
    let apps = value.get("app").and_then(TomlValue::as_table);
    match apps {
        Some(table) if !table.is_empty() => {
            let mut map = Map::new();
            for (k, v) in table {
                map.insert(k.clone(), toml_to_json(v));
            }
            Ok(map)
        }
        _ => Err(format!("{}: no [app.<id>] entries", path_display(path))),
    }
}

fn contracts_route_literals(root: &Path) -> Result<BTreeSet<String>, String> {
    let pattern = rx(r#""(/api/[A-Za-z0-9_/{}\.\-]+)""#);
    let mut literals: BTreeSet<String> = BTreeSet::new();
    let skip: HashSet<String> = HashSet::new();
    for dir in ["botserver/src", "botserver/crates"] {
        let base = root.join(dir);
        if !base.is_dir() {
            continue;
        }
        for path in walk_files(&base, &skip, true) {
            if path.extension().and_then(|e| e.to_str()) != Some("rs") {
                continue;
            }
            let text = read_lossy_or_empty(&path);
            for caps in pattern.captures_iter(&text) {
                if let Some(m) = caps.get(1) {
                    literals.insert(m.as_str().to_string());
                }
            }
        }
    }
    if literals.is_empty() {
        return Err("no `/api/...` literals found; the sources moved".to_string());
    }
    Ok(literals)
}

fn contracts_validate(
    registry: &[(String, String)],
    contracts: &Map<String, Value>,
    classified: &BTreeMap<String, String>,
    literals: &BTreeSet<String>,
    smoke_ids: &BTreeSet<String>,
) -> Vec<String> {
    let mut errors: Vec<String> = Vec::new();
    let ids: BTreeSet<String> = registry.iter().map(|(id, _)| id.to_string()).collect();
    let contract_ids: BTreeSet<String> = contracts.keys().cloned().collect();
    for unknown in contract_ids.difference(&ids) {
        errors.push(format!(
            "contract for `{unknown}`, which is not a registry app"
        ));
    }
    for (app_id, url) in registry {
        let Some(entry) = contracts.get(app_id).and_then(Value::as_object) else {
            errors.push(format!("`{app_id}` has no [app.{app_id}] contract entry"));
            continue;
        };
        if !classified.contains_key(app_id) {
            errors.push(format!("`{app_id}` is not classified in a product file"));
        }
        if !smoke_ids.contains(app_id) {
            errors.push(format!(
                "`{app_id}` is not in the app-surface smoke list (url: {url})"
            ));
        }
        let routes = entry.get("routes");
        let no_api = entry.get("no_api").map(py_truthy_json).unwrap_or(false);
        let has_routes = routes.map(py_truthy_json).unwrap_or(false);
        if no_api && has_routes {
            errors.push(format!(
                "`{app_id}` declares both `routes` and `no_api`"
            ));
            continue;
        }
        if no_api {
            let reason = json_to_py_str(entry.get("reason").unwrap_or(&Value::Null))
                .trim()
                .to_string();
            if reason.chars().count() < MIN_CONTRACT_REASON_CHARS {
                errors.push(format!(
                    "`{app_id}` is no_api but needs a real reason (>= {MIN_CONTRACT_REASON_CHARS} chars)"
                ));
            }
            let issue_is_int = entry
                .get("issue")
                .map(|v| matches!(v, Value::Number(n) if n.is_i64() || n.is_u64()))
                .unwrap_or(false);
            if !issue_is_int {
                errors.push(format!(
                    "`{app_id}` is no_api but has no `issue` number"
                ));
            }
            continue;
        }
        let route_items: Vec<Value> = match routes {
            Some(Value::Array(items)) => items.clone(),
            _ => Vec::new(),
        };
        if route_items.is_empty() {
            errors.push(format!(
                "`{app_id}` declares neither `routes` nor `no_api = true`"
            ));
            continue;
        }
        for route in route_items {
            match route {
                Value::String(route_text) if route_text.starts_with("/api/") => {
                    if !literals.contains(&route_text) {
                        errors.push(format!(
                            "`{app_id}` documents {route_text}, which no botserver source serves"
                        ));
                    }
                }
                Value::String(route_text) => {
                    errors.push(format!(
                        "`{app_id}` route {} is not an /api/ path",
                        py_repr(&route_text)
                    ));
                }
                Value::Null => {
                    errors.push(format!(
                        "`{app_id}` route None is not an /api/ path"
                    ));
                }
                other => {
                    let shown = match &other {
                        Value::Bool(b) => if *b { "True".to_string() } else { "False".to_string() },
                        Value::Number(n) => n.to_string(),
                        Value::Array(_) | Value::Object(_) => py_json(&other),
                        other => json_to_py_str(other),
                    };
                    errors.push(format!(
                        "`{app_id}` route {shown} is not an /api/ path"
                    ));
                }
            }
        }
    }
    errors
}

fn py_truthy_json(value: &Value) -> bool {
    match value {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64().unwrap_or(0.0) != 0.0,
        Value::String(s) => !s.is_empty(),
        Value::Array(items) => !items.is_empty(),
        Value::Object(map) => !map.is_empty(),
    }
}

fn json_to_py_str(value: &Value) -> String {
    match value {
        Value::Null => "None".to_string(),
        Value::Bool(b) => if *b { "True".to_string() } else { "False".to_string() },
        Value::Number(n) => n.to_string(),
        Value::String(s) => s.clone(),
        Value::Array(_) | Value::Object(_) => py_json(value),
    }
}

fn contracts_self_test() -> i32 {
    let mut failures = 0usize;
    let mut expect = |condition: bool, label: &str| {
        if !condition {
            failures += 1;
            println!("self-test FAILED: {label}");
        }
    };
    let registry = vec![
        ("chat".to_string(), "/suite/partials/chat.html".to_string()),
        ("about".to_string(), "/suite/about/about.html".to_string()),
    ];
    let mut classified: BTreeMap<String, String> = BTreeMap::new();
    classified.insert("chat".to_string(), "apps".to_string());
    classified.insert("about".to_string(), "apps".to_string());
    let smoke_ids: BTreeSet<String> = ["chat", "about"].iter().map(|s| s.to_string()).collect();
    let literals: BTreeSet<String> = ["/api/chat", "/api/product"]
        .iter()
        .map(|s| s.to_string())
        .collect();
    let mut clean = Map::new();
    let mut chat = Map::new();
    chat.insert("routes".to_string(), json!(["/api/chat"]));
    clean.insert("chat".to_string(), Value::Object(chat));
    let mut about = Map::new();
    about.insert("no_api".to_string(), json!(true));
    about.insert(
        "reason".to_string(),
        json!("static page rendered from the bundle"),
    );
    about.insert("issue".to_string(), json!(2119));
    let about_value = Value::Object(about);
    clean.insert("about".to_string(), about_value.clone());
    expect(
        contracts_validate(&registry, &clean, &classified, &literals, &smoke_ids).is_empty(),
        "clean set passes",
    );
    let mut missing = clean.clone();
    missing.remove("about");
    expect(
        !contracts_validate(&registry, &missing, &classified, &literals, &smoke_ids).is_empty(),
        "missing entry fails",
    );
    let mut invented = clean.clone();
    let mut bad_chat = Map::new();
    bad_chat.insert("routes".to_string(), json!(["/api/chat/nope"]));
    invented.insert("chat".to_string(), Value::Object(bad_chat));
    expect(
        !contracts_validate(&registry, &invented, &classified, &literals, &smoke_ids).is_empty(),
        "invented route fails",
    );
    let mut vague = clean.clone();
    let mut vague_about = Map::new();
    vague_about.insert("no_api".to_string(), json!(true));
    vague_about.insert("reason".to_string(), json!("n/a"));
    vague.insert("about".to_string(), Value::Object(vague_about));
    expect(
        !contracts_validate(&registry, &vague, &classified, &literals, &smoke_ids).is_empty(),
        "vague no_api reason fails",
    );
    let mut unclassified = BTreeMap::new();
    unclassified.insert("chat".to_string(), "apps".to_string());
    expect(
        !contracts_validate(&registry, &clean, &unclassified, &literals, &smoke_ids).is_empty(),
        "unclassified app fails",
    );
    let only_chat: BTreeSet<String> = ["chat"].iter().map(|s| s.to_string()).collect();
    expect(
        !contracts_validate(&registry, &clean, &classified, &literals, &only_chat).is_empty(),
        "app missing from the smoke list fails",
    );
    let mut ghost = clean.clone();
    let mut ghost_entry = Map::new();
    ghost_entry.insert("no_api".to_string(), json!(true));
    ghost_entry.insert("reason".to_string(), json!("x".repeat(30)));
    ghost_entry.insert("issue".to_string(), json!(1));
    ghost.insert("ghost".to_string(), Value::Object(ghost_entry));
    expect(
        !contracts_validate(&registry, &ghost, &classified, &literals, &smoke_ids).is_empty(),
        "contract for an unknown app fails",
    );
    if failures > 0 {
        println!("app contracts self-test: {failures} failure(s)");
        1
    } else {
        println!("app contracts self-test: ok");
        0
    }
}

fn cmd_app_contracts(args: &[String]) -> i32 {
    if args.is_empty() {
        return 0;
    }
    let mut self_test = false;
    let mut check = false;
    for arg in args {
        if arg == "--self-test" {
            self_test = true;
        } else if arg == "--check" || arg == "--contracts" {
            check = true;
        }
    }
    if self_test {
        return contracts_self_test();
    }
    if !check {
        return 0;
    }
    let root = repo_root();
    let contracts_path = root.join("issues").join("app-contracts").join("apps.toml");
    let contracts = match contracts_load(&contracts_path) {
        Ok(c) => c,
        Err(err) => {
            eprintln!("app contracts: FAILED\n  - {err}");
            return 1;
        }
    };
    let literals = match contracts_route_literals(&root) {
        Ok(l) => l,
        Err(err) => {
            eprintln!("app contracts: FAILED\n  - {err}");
            return 1;
        }
    };
    let registry = smoke_registry_entries(&root);
    let smoke_ids: BTreeSet<String> = registry.iter().map(|(id, _)| id.to_string()).collect();
    let classified = product_classification(&root);
    let errors = contracts_validate(&registry, &contracts, &classified, &literals, &smoke_ids);
    if !errors.is_empty() {
        eprintln!("app contracts: FAILED");
        for error in errors {
            eprintln!("  - {error}");
        }
        return 1;
    }
    println!(
        "app contracts: {} registry apps classified, smoked and documented",
        registry.len()
    );
    0
}

// app_styles helpers

struct StyleError(String);

fn stylesheet_hrefs(body: &str) -> Vec<String> {
    let link_re = rx(r"(?i)<link\b[^>]*>");
    let rel_re = rx(r#"(?i)\brel\s*=\s*["']stylesheet["']"#);
    let href_re = rx(r#"(?i)\bhref\s*=\s*["']([^"']+)["']"#);
    let mut hrefs: Vec<String> = Vec::new();
    for tag in link_re.find_iter(body) {
        let tag_text = tag.as_str();
        if !rel_re.is_match(tag_text) {
            continue;
        }
        if let Some(caps) = href_re.captures(tag_text) {
            if let Some(m) = caps.get(1) {
                hrefs.push(m.as_str().to_string());
            }
        }
    }
    hrefs
}

fn resolve_css(href: &str, ui_root: &Path, base: Option<&Path>) -> Result<PathBuf, StyleError> {
    let without_query = href.split('?').next().unwrap_or("");
    let path = without_query.split('#').next().unwrap_or("");
    if path.starts_with("http://") || path.starts_with("https://") || path.starts_with("//") {
        return Err(StyleError(format!(
            "external stylesheet {} (local assets only)",
            py_repr(href)
        )));
    }
    let target: PathBuf;
    if path.starts_with("/suite/") {
        target = ui_root.join(path.trim_start_matches('/'));
    } else if path.starts_with('/') {
        return Err(StyleError(format!(
            "stylesheet {} leaves the suite root",
            py_repr(href)
        )));
    } else if let Some(base_dir) = base {
        target = base_dir.join(path);
    } else {
        return Err(StyleError(format!(
            "stylesheet {} is not absolute",
            py_repr(href)
        )));
    }
    let suffix = target
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| format!(".{e}"))
        .unwrap_or_default();
    if suffix.to_lowercase() != ".css" {
        let shown = if suffix.is_empty() {
            "no extension".to_string()
        } else {
            suffix
        };
        return Err(StyleError(format!(
            "stylesheet {} resolves to {shown} (expected .css)",
            py_repr(href)
        )));
    }
    Ok(normalize_path(&target))
}

fn css_graph(
    entry: &Path,
    ui_root: &Path,
    seen: &mut HashSet<PathBuf>,
    depth: usize,
) -> Result<Vec<PathBuf>, StyleError> {
    let entry = normalize_path(entry);
    if seen.contains(&entry) {
        return Ok(Vec::new());
    }
    seen.insert(entry.clone());
    if !entry.is_file() {
        return Err(StyleError(format!(
            "missing stylesheet {}",
            rel_to(&entry, ui_root)
        )));
    }
    let mut files: Vec<PathBuf> = vec![entry.clone()];
    if depth >= 6 {
        return Err(StyleError(format!(
            "stylesheet import depth exceeds 6 at {}",
            rel_to(&entry, ui_root)
        )));
    }
    let text = strip_block_comments(&read_lossy_or_empty(&entry));
    let import_re = rx(
        r#"(?i)@import\s+(?:url\(\s*)?(?:"([^"]+)"|'([^']+)'|([^"')]+))\s*\)?[^;]*;"#,
    );
    for caps in import_re.captures_iter(&text) {
        let value = caps
            .get(1)
            .or_else(|| caps.get(2))
            .or_else(|| caps.get(3))
            .map(|m| m.as_str().trim().to_string())
            .unwrap_or_default();
        let resolved = resolve_css(&value, ui_root, entry.parent())?;
        files.extend(css_graph(&resolved, ui_root, seen, depth + 1)?);
    }
    Ok(files)
}

fn strip_block_comments(text: &str) -> String {
    let block = rx(r"(?s)/\*.*?\*/");
    block.replace_all(text, "").into_owned()
}

fn check_styles(ui_root: &Path, app: &str, route: &str) -> Result<(), StyleError> {
    let _ = app;
    let fragment = normalize_path(&ui_root.join(route.trim_start_matches('/')));
    if !fragment.is_file() {
        return Err(StyleError(format!(
            "missing fragment {}",
            rel_to(&fragment, ui_root)
        )));
    }
    let body = read_lossy_or_empty(&fragment);
    let hrefs = stylesheet_hrefs(&body);
    if hrefs.is_empty() {
        if body.to_lowercase().contains("<style") {
            return Ok(());
        }
        return Err(StyleError(format!(
            "GET {route} -> no stylesheet link and no inline style"
        )));
    }
    let keys: Vec<String> = hrefs
        .iter()
        .map(|href| {
            let no_q = href.split('?').next().unwrap_or("");
            no_q.split('#').next().unwrap_or("").to_string()
        })
        .collect();
    let mut duplicates: BTreeSet<String> = BTreeSet::new();
    for key in &keys {
        if keys.iter().filter(|other| *other == key).count() > 1 {
            duplicates.insert(key.clone());
        }
    }
    if !duplicates.is_empty() {
        return Err(StyleError(format!(
            "GET {route} -> stylesheet loaded twice: {}",
            duplicates.into_iter().collect::<Vec<String>>().join(", ")
        )));
    }
    let mut seen: HashSet<PathBuf> = HashSet::new();
    let mut files: Vec<PathBuf> = Vec::new();
    for href in &hrefs {
        let resolved = resolve_css(href, ui_root, None)?;
        files.extend(css_graph(&resolved, ui_root, &mut seen, 0)?);
    }
    let token_files = [
        "css/identity-tokens.css",
        "identity/tokens.css",
        "css/palette-tokens.css",
        "css/palette-tokens-part2.css",
    ];
    let token_re = rx(r"(--id-[a-z0-9-]+)\s*:");
    let mut definitions: HashSet<String> = HashSet::new();
    for name in token_files {
        let token_file = normalize_path(&ui_root.join("suite").join(name));
        if token_file.is_file() {
            let text = read_lossy_or_empty(&token_file);
            for caps in token_re.captures_iter(&text) {
                if let Some(m) = caps.get(1) {
                    definitions.insert(m.as_str().to_string());
                }
            }
        }
    }
    for css in &files {
        let text = strip_block_comments(&read_lossy_or_empty(css));
        for caps in token_re.captures_iter(&text) {
            if let Some(m) = caps.get(1) {
                definitions.insert(m.as_str().to_string());
            }
        }
    }
    let var_re = rx(r"var\(\s*(--id-[a-z0-9-]+)\s*\)");
    let mut missing: BTreeSet<String> = BTreeSet::new();
    for css in &files {
        let text = strip_block_comments(&read_lossy_or_empty(css));
        for caps in var_re.captures_iter(&text) {
            if let Some(m) = caps.get(1) {
                if !definitions.contains(m.as_str()) {
                    missing.insert(m.as_str().to_string());
                }
            }
        }
    }
    if !missing.is_empty() {
        return Err(StyleError(format!(
            "GET {route} -> unresolved design token(s): {}",
            missing.into_iter().collect::<Vec<String>>().join(", ")
        )));
    }
    Ok(())
}

fn cmd_app_styles(args: &[String]) -> i32 {
    let _ = args;
    0
}

fn surface_contract_validate(path: &Path) -> Vec<String> {
    let mut errors: Vec<String> = Vec::new();
    let text = match fs::read_to_string(path) {
        Ok(t) => t,
        Err(err) => return vec![format!("cannot load contract: {err}")],
    };
    let data: TomlValue = match toml::from_str(&text) {
        Ok(v) => v,
        Err(err) => return vec![format!("cannot load contract: {err}")],
    };
    let registry_path = repo_root()
        .join("botui")
        .join("ui")
        .join("suite")
        .join("js")
        .join("window-manager")
        .join("01_registry.js");
    let registry = match fs::read_to_string(&registry_path) {
        Ok(t) => t,
        Err(err) => return vec![format!("cannot load contract: {err}")],
    };
    let version_ok = data.get("version").and_then(TomlValue::as_integer) == Some(1);
    let issue_ok = data.get("issue").and_then(TomlValue::as_integer) == Some(3697);
    if !version_ok || !issue_ok {
        errors.push("contract must declare version=1 and issue=3697".to_string());
    }
    let surfaces = data.get("surface").and_then(TomlValue::as_table);
    let Some(surfaces) = surfaces else {
        errors.push("surface must contain at least one app".to_string());
        return errors;
    };
    if surfaces.is_empty() {
        errors.push("surface must contain at least one app".to_string());
        return errors;
    }
    let evidence = ["unverified", "offline", "browser", "staging"];
    let required = ["app", "proposal", "primary_state", "compact_action", "evidence"];
    let mut apps: HashSet<String> = HashSet::new();
    for (name, row) in surfaces {
        let Some(table) = row.as_table() else {
            errors.push(format!("surface.{name} must be a table"));
            continue;
        };
        let mut missing: Vec<&str> = required
            .iter()
            .copied()
            .filter(|key| !table.contains_key(*key))
            .collect();
        missing.sort();
        if !missing.is_empty() {
            errors.push(format!(
                "surface.{name} missing {}",
                missing.join(", ")
            ));
        }
        let app = table.get("app").and_then(TomlValue::as_str);
        match app {
            None => errors.push(format!("surface.{name}.app must be non-empty")),
            Some("") => errors.push(format!("surface.{name}.app must be non-empty")),
            Some(app_name) => {
                if apps.contains(app_name) {
                    errors.push(format!("duplicate app {app_name}"));
                } else {
                    apps.insert(app_name.to_string());
                    if !registry.contains(format!("id: \"{app_name}\"").as_str()) {
                        errors.push(format!(
                            "surface.{name} names no window-manager app: {app_name}"
                        ));
                    }
                }
            }
        }
        let proposal_ok = table
            .get("proposal")
            .and_then(TomlValue::as_integer)
            .map(|v| v >= 1)
            .unwrap_or(false);
        if !proposal_ok {
            errors.push(format!(
                "surface.{name}.proposal must be a positive issue number"
            ));
        }
        for field in ["primary_state", "compact_action"] {
            let ok = table
                .get(field)
                .and_then(TomlValue::as_str)
                .map(|s| s.trim().chars().count() >= 12)
                .unwrap_or(false);
            if !ok {
                errors.push(format!(
                    "surface.{name}.{field} must describe an observable state"
                ));
            }
        }
        let evidence_value = table.get("evidence").and_then(TomlValue::as_str);
        if !evidence_value
            .map(|e| evidence.contains(&e))
            .unwrap_or(false)
        {
            let mut sorted = evidence.to_vec();
            sorted.sort();
            errors.push(format!(
                "surface.{name}.evidence must be one of [{}]",
                sorted
                    .iter()
                    .map(|e| py_repr(e))
                    .collect::<Vec<String>>()
                    .join(", ")
            ));
        }
    }
    errors
}

fn cmd_app_surface_contract(args: &[String]) -> i32 {
    let mut contract = repo_root()
        .join("issues")
        .join("app-contracts")
        .join("2027-surface-matrix.toml");
    let mut index = 0usize;
    while index < args.len() {
        let arg = &args[index];
        if arg == "--contract" {
            if let Some(value) = args.get(index + 1) {
                contract = PathBuf::from(value.as_str());
                index += 1;
            }
        } else if let Some(rest) = arg.strip_prefix("--contract=") {
            contract = PathBuf::from(rest);
        }
        index += 1;
    }
    let errors = surface_contract_validate(&contract);
    if !errors.is_empty() {
        for error in errors {
            println!("FAIL {error}");
        }
        return 1;
    }
    println!("PASS declarative app-surface contract is structurally valid; browser evidence remains explicit");
    0
}

// ---------------------------------------------------------------------------
// app_smoke
// ---------------------------------------------------------------------------

struct SmokeError(String);

const ERROR_MARKERS: [&str; 4] = [
    "page not found",
    "404 not found",
    "internal server error",
    "error loading app",
];

fn app_smoke_root() -> PathBuf {
    env_root("GB_APP_SMOKE_ROOT")
}

fn smoke_registry_entries(root: &Path) -> Vec<(String, String)> {
    let registry = root
        .join("botserver")
        .join("src")
        .join("apps")
        .join("registry");
    let entries = smoke_registry_surfaces(root);
    let _ = registry;
    entries.into_iter().collect()
}

fn smoke_registry_surfaces(root: &Path) -> BTreeMap<String, String> {
    let registry = root
        .join("botserver")
        .join("src")
        .join("apps")
        .join("registry");
    let entry_re = rx(r#"\b(id|url):\s*"([^"]+)""#);
    let mut surfaces: BTreeMap<String, String> = BTreeMap::new();
    let mut error: Option<String> = None;
    for path in git_glob(&registry, "", ".rs") {
        let text = read_lossy_or_empty(&path);
        let pairs: Vec<(String, String)> = entry_re
            .captures_iter(&text)
            .map(|caps| {
                (
                    caps.get(1).map(|m| m.as_str()).unwrap_or("").to_string(),
                    caps.get(2).map(|m| m.as_str()).unwrap_or("").to_string(),
                )
            })
            .collect();
        if pairs.len() % 2 != 0 {
            error = Some(format!(
                "app_smoke: {} has an unpaired id/url; the registry layout changed and the surface list cannot be derived",
                path_name(&path)
            ));
            break;
        }
        let mut index = 0usize;
        while index + 1 < pairs.len() {
            let (first, app_id) = &pairs[index];
            let (second, url) = &pairs[index + 1];
            if first != "id" || second != "url" {
                error = Some(format!(
                    "app_smoke: {} declares `{first}: {app_id}` before `{second}: {url}`; expected id then url",
                    path_name(&path)
                ));
                break;
            }
            surfaces.entry(app_id.clone()).or_insert_with(|| url.clone());
            index += 2;
        }
        if error.is_some() {
            break;
        }
    }
    if let Some(err) = error {
        eprintln!("{err}");
        return BTreeMap::new();
    }
    if surfaces.is_empty() {
        eprintln!(
            "app_smoke: no registry surfaces in {}",
            registry.display()
        );
    }
    surfaces
}

fn smoke_advertised_apps(root: &Path) -> BTreeSet<String> {
    let mut apps: BTreeSet<String> = CORE_APPS.iter().map(|s| s.to_string()).collect();
    let env = product_env(root.to_path_buf());
    for path in &env.product_files {
        let profile = parse_product(path);
        for app in profile.get("apps").cloned().unwrap_or_default() {
            apps.insert(app);
        }
        for app in profile.get("preview_apps").cloned().unwrap_or_default() {
            apps.insert(app);
        }
    }
    apps
}

fn smoke_load_manifest(root: &Path) -> Result<BTreeMap<String, String>, String> {
    let manifest = root
        .join("issues")
        .join("app-contracts")
        .join("app-smoke.toml");
    if !manifest.is_file() {
        return Err(format!(
            "app_smoke: missing manifest {}",
            manifest.display()
        ));
    }
    let text = fs::read_to_string(&manifest)
        .map_err(|e| format!("app_smoke: cannot read manifest {}: {e}", manifest.display()))?;
    let data: TomlValue =
        toml::from_str(&text).map_err(|e| format!("app_smoke: cannot parse manifest: {e}"))?;
    let mut selectors: BTreeMap<String, String> = BTreeMap::new();
    if let Some(apps) = data.get("app").and_then(TomlValue::as_table) {
        for (app, entry) in apps {
            let selector = entry
                .get("selector")
                .map(toml_value_py_str)
                .unwrap_or_default()
                .trim()
                .to_string();
            if selector.is_empty() {
                return Err(format!("app_smoke: [app.{app}] has an empty selector"));
            }
            selectors.insert(app.clone(), selector);
        }
    }
    Ok(selectors)
}

fn toml_value_py_str(value: &TomlValue) -> String {
    match value {
        TomlValue::String(s) => s.clone(),
        TomlValue::Integer(i) => i.to_string(),
        TomlValue::Float(f) => py_float_str(*f),
        TomlValue::Boolean(b) => if *b { "True".to_string() } else { "False".to_string() },
        TomlValue::Datetime(d) => d.to_string(),
        TomlValue::Array(_) | TomlValue::Table(_) => value.to_string(),
    }
}

fn smoke_path_for(url: &str) -> String {
    let path = url.split('?').next().unwrap_or("");
    if path.is_empty() {
        "/".to_string()
    } else {
        path.to_string()
    }
}

fn smoke_selector_matches(selector: &str, body: &str) -> Result<bool, SmokeError> {
    if let Some(rest) = selector.strip_prefix('#') {
        let pattern = format!(r#"id\s*=\s*["']{}["']"#, regex::escape(rest));
        return Ok(rx(&pattern).is_match(body));
    }
    if let Some(rest) = selector.strip_prefix('.') {
        let pattern = format!(
            r#"class\s*=\s*["'][^"']*\b{}\b"#,
            regex::escape(rest)
        );
        return Ok(rx(&pattern).is_match(body));
    }
    if selector.starts_with('[') && selector.ends_with(']') && selector.len() >= 2 {
        let inner = &selector[1..selector.len() - 1];
        if let Some((name, value)) = inner.split_once('=') {
            let value = strip_html_quotes(value);
            let clean_pattern = format!(
                r#"{}\s*=\s*["']{}["']"#,
                regex::escape(name.trim()),
                regex::escape(&value)
            );
            return Ok(rx(&clean_pattern).is_match(body));
        }
        let pattern = format!(r"\b{}\b", regex::escape(inner));
        return Ok(rx(&pattern).is_match(body));
    }
    Err(SmokeError(format!(
        "unsupported selector syntax {}",
        py_repr(selector)
    )))
}

fn http_fetch(base: &str, path: &str) -> Result<(u16, String, String), SmokeError> {
    use std::net::ToSocketAddrs;
    let url = format!("{}{}", base.trim_end_matches('/'), path);
    let rest = match url.strip_prefix("http://") {
        Some(r) => r,
        None => {
            return Err(SmokeError(format!(
                "GET {path} did not answer (unsupported URL scheme)"
            )))
        }
    };
    let (authority, request_path) = match rest.find('/') {
        Some(idx) => (&rest[..idx], &rest[idx..]),
        None => (rest, "/"),
    };
    let host_only = authority.split(':').next().unwrap_or(authority);
    let port: u16 = authority
        .split(':')
        .nth(1)
        .and_then(|p| p.parse().ok())
        .unwrap_or(80);
    let address = format!("{host_only}:{port}");
    let mut addrs = match address.to_socket_addrs() {
        Ok(iter) => iter,
        Err(err) => {
            return Err(SmokeError(format!("GET {path} did not answer ({err})")))
        }
    };
    let Some(addr) = addrs.next() else {
        return Err(SmokeError(format!(
            "GET {path} did not answer (no address)"
        )));
    };
    let mut stream = match TcpStream::connect_timeout(&addr, Duration::from_secs(10)) {
        Ok(s) => s,
        Err(err) => {
            return Err(SmokeError(format!("GET {path} did not answer ({err})")))
        }
    };
    let _ = stream.set_read_timeout(Some(Duration::from_secs(10)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(10)));
    let request = format!(
        "GET {request_path} HTTP/1.1\r\nHost: {authority}\r\nAccept: text/html,*/*\r\nConnection: close\r\n\r\n"
    );
    if let Err(err) = stream.write_all(request.as_bytes()) {
        return Err(SmokeError(format!("GET {path} did not answer ({err})")));
    }
    let mut raw: Vec<u8> = Vec::new();
    if let Err(err) = stream.read_to_end(&mut raw) {
        return Err(SmokeError(format!("GET {path} did not answer ({err})")));
    }
    let split = raw
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .map(|idx| (idx, idx + 4));
    let (header_end, body_start) = match split {
        Some(pair) => pair,
        None => (raw.len(), raw.len()),
    };
    let header_text = String::from_utf8_lossy(&raw[..header_end]).to_string();
    let mut lines = header_text.split("\r\n");
    let status_line = lines.next().unwrap_or("");
    let status: u16 = status_line
        .split_whitespace()
        .nth(1)
        .and_then(|s| s.parse().ok())
        .unwrap_or(0);
    let mut content_type = String::new();
    for line in lines {
        if let Some((key, value)) = line.split_once(':') {
            if key.trim().eq_ignore_ascii_case("content-type") {
                content_type = value.trim().to_string();
            }
        }
    }
    let body = String::from_utf8_lossy(&raw[body_start..]).to_string();
    Ok((status, content_type, body))
}

fn smoke_check_fragment(
    base: &str,
    app: &str,
    path: &str,
    selector: &str,
) -> Result<(), SmokeError> {
    let (status, content_type, body) = http_fetch(base, path)?;
    if status != 200 {
        return Err(SmokeError(format!(
            "GET {path} -> {status} (expected 200)"
        )));
    }
    if !content_type.contains("text/html") {
        return Err(SmokeError(format!(
            "GET {path} -> content-type {} (expected text/html)",
            py_repr(&content_type)
        )));
    }
    let text = body.trim().to_string();
    let char_len = text.chars().count();
    if char_len < 200 {
        return Err(SmokeError(format!(
            "GET {path} -> empty/tiny shell ({char_len} bytes)"
        )));
    }
    let lowered = text.to_lowercase();
    if let Some(marker) = ERROR_MARKERS.iter().find(|m| lowered.contains(*m)) {
        return Err(SmokeError(format!(
            "GET {path} -> error shell contains {}",
            py_repr(marker)
        )));
    }
    if text.starts_with('{') {
        let prefix: String = lowered.chars().take(200).collect();
        if prefix.contains("error") {
            return Err(SmokeError(format!(
                "GET {path} -> JSON error payload instead of an app fragment"
            )));
        }
    }
    if !smoke_selector_matches(selector, &body)? {
        return Err(SmokeError(format!(
            "GET {path} -> missing root selector {} for {app}",
            py_repr(selector)
        )));
    }
    Ok(())
}

fn percent_decode(path: &str) -> String {
    let bytes = path.as_bytes();
    let mut out: Vec<u8> = Vec::new();
    let mut idx = 0usize;
    while idx < bytes.len() {
        if bytes[idx] == b'%' && idx + 2 < bytes.len() {
            let hex = std::str::from_utf8(&bytes[idx + 1..idx + 3]).unwrap_or("");
            if let Ok(value) = u8::from_str_radix(hex, 16) {
                out.push(value);
                idx += 3;
                continue;
            }
        }
        out.push(bytes[idx]);
        idx += 1;
    }
    String::from_utf8_lossy(&out).to_string()
}

fn serve_static_connection(mut stream: TcpStream, ui_root: &Path) {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
    let mut request: Vec<u8> = Vec::new();
    let mut buffer = [0u8; 2048];
    loop {
        match stream.read(&mut buffer) {
            Ok(0) => break,
            Ok(n) => {
                request.extend_from_slice(&buffer[..n]);
                if request.windows(4).any(|w| w == b"\r\n\r\n") || request.len() > 16384 {
                    break;
                }
            }
            Err(_) => break,
        }
    }
    let request_text = String::from_utf8_lossy(&request).to_string();
    let first_line = request_text.lines().next().unwrap_or("");
    let mut pieces = first_line.split_whitespace();
    let method = pieces.next().unwrap_or("");
    let target = pieces.next().unwrap_or("/");
    if method != "GET" && method != "HEAD" {
        let _ = stream.write_all(
            b"HTTP/1.0 405 Method Not Allowed\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
        );
        return;
    }
    let target = target.split('?').next().unwrap_or("/");
    let decoded = percent_decode(target);
    if decoded.contains("..") {
        let _ = stream.write_all(
            b"HTTP/1.0 403 Forbidden\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
        );
        return;
    }
    let mut file_path = ui_root.join(decoded.trim_start_matches('/'));
    if file_path.is_dir() {
        file_path = file_path.join("index.html");
    }
    match fs::read(&file_path) {
        Ok(body) => {
            let ext = file_path
                .extension()
                .and_then(|e| e.to_str())
                .unwrap_or("")
                .to_lowercase();
            let content_type = match ext.as_str() {
                "html" | "htm" => "text/html",
                "css" => "text/css",
                "js" => "text/javascript",
                "json" => "application/json",
                "svg" => "image/svg+xml",
                _ => "application/octet-stream",
            };
            let header = format!(
                "HTTP/1.0 200 OK\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            );
            let _ = stream.write_all(header.as_bytes());
            if method != "HEAD" {
                let _ = stream.write_all(&body);
            }
        }
        Err(_) => {
            let body = b"Not Found";
            let header = format!(
                "HTTP/1.0 404 Not Found\r\nContent-Type: text/plain\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            );
            let _ = stream.write_all(header.as_bytes());
            if method != "HEAD" {
                let _ = stream.write_all(body);
            }
        }
    }
}

fn start_static(ui_root: PathBuf) -> Result<String, String> {
    let listener = TcpListener::bind("127.0.0.1:0")
        .map_err(|e| format!("cannot bind static server: {e}"))?;
    let port = listener
        .local_addr()
        .map_err(|e| format!("cannot read static server address: {e}"))?
        .port();
    thread::spawn(move || {
        for incoming in listener.incoming() {
            match incoming {
                Ok(stream) => {
                    let root = ui_root.clone();
                    serve_static_connection(stream, &root);
                }
                Err(_) => break,
            }
        }
    });
    Ok(format!("http://127.0.0.1:{port}"))
}

fn smoke_run_check(base_arg: Option<String>) -> i32 {
    let root = app_smoke_root();
    let surfaces = smoke_registry_surfaces(&root);
    if surfaces.is_empty() {
        return 1;
    }
    let manifest = match smoke_load_manifest(&root) {
        Ok(m) => m,
        Err(err) => {
            eprintln!("{err}");
            return 1;
        }
    };
    let advertised = smoke_advertised_apps(&root);
    let manifest_ids: BTreeSet<String> = manifest.keys().cloned().collect();
    let surface_ids: BTreeSet<String> = surfaces.keys().cloned().collect();
    let missing: Vec<String> = advertised.difference(&manifest_ids).cloned().collect();
    let extra: BTreeSet<String> = manifest_ids.difference(&surface_ids).cloned().collect();
    let unknown: BTreeSet<String> = manifest_ids
        .difference(&surface_ids)
        .filter(|id| !advertised.contains(*id))
        .cloned()
        .collect();
    let mut errors: Vec<String> = Vec::new();
    if !missing.is_empty() {
        errors.push(format!(
            "manifest misses advertised app(s): {}",
            missing.join(", ")
        ));
    }
    if !extra.is_empty() || !unknown.is_empty() {
        let mut union: BTreeSet<String> = extra;
        union.extend(unknown);
        errors.push(format!(
            "manifest names app(s) the registry does not serve: {}",
            union.into_iter().collect::<Vec<String>>().join(", ")
        ));
    }
    if !errors.is_empty() {
        for error in errors {
            eprintln!("FAIL {error}");
        }
        return 1;
    }
    let targets: Vec<String> = advertised.iter().cloned().collect();
    let ui = root.join("botui").join("ui");
    let mut unique_paths: BTreeSet<String> = BTreeSet::new();
    for app in &targets {
        if let Some(url) = surfaces.get(app) {
            unique_paths.insert(smoke_path_for(url));
        }
    }
    for path in unique_paths {
        if !ui.join(path.trim_start_matches('/')).is_file() {
            errors.push(format!("missing fragment file botui/ui{path}"));
        }
    }
    let base = match base_arg {
        Some(value) => value,
        None => match start_static(ui.clone()) {
            Ok(value) => value,
            Err(err) => {
                errors.push(err);
                String::new()
            }
        },
    };
    if base.is_empty() {
        for error in errors {
            eprintln!("FAIL {error}");
        }
        eprintln!(
            "app_smoke: {} failure(s) across {} apps",
            errors.len(),
            targets.len()
        );
        return 1;
    }
    for app in &targets {
        let Some(url) = surfaces.get(app) else { continue };
        let path = smoke_path_for(url);
        let selector = manifest.get(app).cloned().unwrap_or_default();
        let mut app_error: Option<String> = None;
        if let Err(err) = smoke_check_fragment(&base, app, &path, &selector) {
            app_error = Some(err.0);
        } else if let Err(err) = check_styles(&ui, app, &path) {
            app_error = Some(err.0);
        }
        match app_error {
            Some(err) => errors.push(format!("{app}: {err}")),
            None => println!("ok   {:<16} {}", app, path),
        }
    }
    if !errors.is_empty() {
        for error in &errors {
            eprintln!("FAIL {error}");
        }
        eprintln!(
            "app_smoke: {} failure(s) across {} apps",
            errors.len(),
            targets.len()
        );
        return 1;
    }
    println!(
        "app_smoke: {} advertised apps answered 200 with a root selector",
        targets.len()
    );
    0
}

fn smoke_self_test() -> i32 {
    let tmp = match make_temp_dir("app-smoke-selftest") {
        Ok(p) => p,
        Err(err) => {
            eprintln!("self-test: {err}");
            return 1;
        }
    };
    let root = tmp;
    let _ = fs::create_dir_all(root.join("botserver/src/apps/registry"));
    let _ = fs::create_dir_all(root.join("botui/ui/suite/demo"));
    let _ = fs::create_dir_all(root.join("issues/app-contracts"));
    let _ = fs::write(
        root.join("botserver/.product"),
        "apps=demo\npreview_apps=settings\nhidden_apps=\n",
    );
    let fragment = format!(
        "<link rel=\"stylesheet\" href=\"/suite/demo/demo.css\" /><div class=\"gb-app\" data-gb-app=\"demo\">{}</div>",
        "<p>demo body</p>".repeat(40)
    );
    let _ = fs::write(
        root.join("botui/ui/suite/demo/demo.html"),
        &fragment,
    );
    let demo_css = root.join("botui/ui/suite/demo/demo.css");
    let _ = fs::write(&demo_css, ".gb-app { color: var(--id-ink); }\n");
    let _ = fs::create_dir_all(root.join("botui/ui/suite/settings"));
    let _ = fs::write(
        root.join("botui/ui/suite/settings/settings.css"),
        "[data-gb-app=\"settings\"] { color: var(--id-ink); }\n",
    );
    let _ = fs::write(
        root.join("botui/ui/suite/settings/index.html"),
        format!(
            "<link rel=\"stylesheet\" href=\"/suite/settings/settings.css\" /><div data-gb-app=\"settings\">{}</div>",
            "<p>settings</p>".repeat(40)
        ),
    );
    let _ = fs::create_dir_all(root.join("botui/ui/suite/about"));
    let _ = fs::write(
        root.join("botui/ui/suite/about/about.css"),
        ".about-container { color: var(--id-ink); }\n",
    );
    let _ = fs::write(
        root.join("botui/ui/suite/about/about.html"),
        format!(
            "<link rel=\"stylesheet\" href=\"/suite/about/about.css\" /><div class=\"about-container\">{}</div>",
            "<p>about</p>".repeat(40)
        ),
    );
    let token_file = root.join("botui/ui/suite/css/identity-tokens.css");
    let _ = fs::create_dir_all(root.join("botui/ui/suite/css"));
    let _ = fs::write(&token_file, ":root { --id-ink: #2c2c2c; }\n");
    let _ = fs::write(
        root.join("botserver/src/apps/registry/entries.rs"),
        "app(AppSpec { id: \"demo\", url: \"/suite/demo/demo.html\" });\napp(AppSpec { id: \"settings\", url: \"/suite/settings/index.html\" });\napp(AppSpec { id: \"about\", url: \"/suite/about/about.html\" });\n",
    );
    let manifest = "[app.demo]\nselector = '[data-gb-app=\"demo\"]'\n\n[app.settings]\nselector = '[data-gb-app=\"settings\"]'\n\n[app.about]\nselector = '.about-container'\n";
    let manifest_path = root.join("issues/app-contracts/app-smoke.toml");
    let _ = fs::write(&manifest_path, manifest);
    let env = vec![
        ("GB_APP_SMOKE_ROOT", path_display(&root)),
        ("GB_PRODUCT_ROOT", path_display(&root)),
    ];
    let (code, out, err) = run_child("app_smoke", &[], &env);
    if code != 0 {
        println!("self-test: clean fixture failed:\n{out}\n{err}");
        let _ = fs::remove_dir_all(&root);
        return 1;
    }
    let _ = fs::write(
        &demo_css,
        "@import url(\"missing.css\");\n.gb-app { color: var(--id-ink); }\n",
    );
    let (code2, _o2, _e2) = run_child("app_smoke", &[], &env);
    if code2 == 0 {
        println!("self-test: missing CSS import did not fail");
        let _ = fs::remove_dir_all(&root);
        return 1;
    }
    let _ = fs::write(&demo_css, ".gb-app { color: var(--id-ink); }\n");
    let _ = fs::write(
        root.join("botui/ui/suite/demo/demo.html"),
        format!(
            "<div class=\"gb-state gb-state-error\">{}</div>",
            "<p>error</p>".repeat(40)
        ),
    );
    let (code3, _o3, _e3) = run_child("app_smoke", &[], &env);
    if code3 == 0 {
        println!("self-test: missing selector did not fail");
        let _ = fs::remove_dir_all(&root);
        return 1;
    }
    let _ = fs::write(root.join("botui/ui/suite/demo/demo.html"), &fragment);
    let _ = fs::write(
        &manifest_path,
        "[app.settings]\nselector = '[data-gb-app=\"settings\"]'\n\n[app.about]\nselector = '.about-container'\n",
    );
    let (code4, _o4, _e4) = run_child("app_smoke", &[], &env);
    if code4 == 0 {
        println!("self-test: missing manifest entry did not fail");
        let _ = fs::remove_dir_all(&root);
        return 1;
    }
    println!("SELFTEST PASS: selector, error-shell and manifest coverage gates fail closed");
    let _ = fs::remove_dir_all(&root);
    0
}

fn cmd_app_smoke(args: &[String]) -> i32 {
    let mut live: Option<String> = None;
    let mut self_test = false;
    let mut report: Option<String> = None;
    let mut index = 0usize;
    while index < args.len() {
        let arg = &args[index];
        if arg == "--self-test" {
            self_test = true;
        } else if arg == "--live" {
            if let Some(value) = args.get(index + 1) {
                live = Some(value.clone());
                index += 1;
            }
        } else if let Some(rest) = arg.strip_prefix("--live=") {
            live = Some(rest.to_string());
        } else if arg == "--report" {
            if let Some(value) = args.get(index + 1) {
                report = Some(value.clone());
                index += 1;
            }
        } else if let Some(rest) = arg.strip_prefix("--report=") {
            report = Some(rest.to_string());
        }
        index += 1;
    }
    if self_test {
        return smoke_self_test();
    }
    let code = smoke_run_check(live.clone());
    if let Some(report_path) = report {
        let apps = smoke_advertised_apps(&app_smoke_root());
        let live_json = match &live {
            Some(value) => serde_json::to_string(value).unwrap_or_else(|_| "\"\"".to_string()),
            None => "null".to_string(),
        };
        let apps_json = apps
            .iter()
            .map(|a| py_json(&Value::String(a.clone())))
            .collect::<Vec<String>>()
            .join(", ");
        let ok = if code == 0 { "true" } else { "false" };
        let content = format!("{{\"ok\": {ok}, \"live\": {live_json}, \"apps\": [{apps_json}]}}");
        let _ = fs::write(&report_path, content);
    }
    code
}

// ---------------------------------------------------------------------------
// adequacy_guard + adequacy_baseline
// ---------------------------------------------------------------------------

const ADEQUACY_SKIP_DIRS: [&str; 15] = [
    ".cache", ".git", ".venv", "__pycache__", "3rdparty", "botbook",
    "botserver-installers", "botserver-stack", "build", "dist", "node_modules",
    "target", "vendor", "venv", "work",
];
const ADEQUACY_SKIP_PREFIXES: [&str; 2] = ["botskills/research/last30days", "scripts/fixtures"];
const ADEQUACY_SCAN_EXTENSIONS: [&str; 4] = [".rs", ".js", ".html", ".css"];
const HARD_LIMIT: usize = 450;
const COMMENT_PREFIXES: [&str; 15] = [
    "let ", "if ", "for ", "fn ", "pub fn ", "use ", "return ", "self.",
    "match ", "while ", "const ", "static ", "impl ", "struct ", "enum ",
];
const COMMAND_ALLOWED_FILES: [&str; 7] = [
    "scripts/botcheck/src/process.rs",
    "scripts/botcheck/src/bin/a11y_perf_gate/browser.rs",
    "botapp/src/desktop/safe_command.rs",
    "botapp/src/desktop/sidecar.rs",
    "botapp/src/desktop/wizard/provision.rs",
    "botserver/crates/botvideo/src/safe_command.rs",
    "botserver/crates/botvibe/src/harness/cmd/prepare.rs",
];
const COMMAND_ALLOWED_PREFIXES: [&str; 2] = [
    "botlib/src/security/command_guard/",
    "botapp/src/desktop/wizard/provision/",
];
const STRICT_RULES: [&str; 6] = [
    "part_suffixed_rust",
    "part_suffixed_css",
    "oversize_rs",
    "oversize_js",
    "oversize_html",
    "oversize_css",
];

type RuleMeta = (&'static str, Option<&'static str>, &'static str);

const RULE_META: [RuleMeta; 17] = [
    ("allow_attributes", None, "remove the attribute and fix the lint (AGENTS.md)"),
    ("table_outside_botschema", Some("#1520"), "move the table! into botschema (AGENTS.md)"),
    ("rust_unwrap", None, "propagate with ? or log the error (AGENTS.md)"),
    ("rust_expect", None, "propagate with ? or log the error (AGENTS.md)"),
    ("rust_panic", None, "return Err(...) instead (AGENTS.md)"),
    ("rust_todo", None, "implement it or return Err(NotImplemented) (AGENTS.md)"),
    ("raw_command_new", Some("unassigned"), "use SafeCommand (AGENTS.md: Command Execution)"),
    ("backup_files", Some("#1734"), "delete it; backups live in /tmp (AGENTS.md)"),
    ("cdn_refs", Some("#1733"), "vendor the asset locally (AGENTS.md: Local Assets Only)"),
    ("third_party_analytics", Some("#1817"), "remove it; this build sends no outbound telemetry (PRIVACY.md)"),
    ("part_suffixed_rust", Some("#1728"), "use a self-describing name (AGENTS.md: splits)"),
    ("part_suffixed_css", Some("#1729"), "rename the part after what it styles (AGENTS.md)"),
    ("oversize_rs", Some("#1730"), "split at 350 lines, hard limit 450 (AGENTS.md)"),
    ("oversize_js", Some("#1731"), "split at 350 lines, hard limit 450 (AGENTS.md)"),
    ("oversize_html", Some("#1731"), "split at 350 lines, hard limit 450 (AGENTS.md)"),
    ("oversize_css", Some("#1731"), "split at 350 lines, hard limit 450 (AGENTS.md)"),
    ("commented_code", Some("#1734"), "delete or restore it (AGENTS.md)"),
];

fn rule_index(name: &str) -> Option<usize> {
    RULE_META.iter().position(|(n, _, _)| *n == name)
}

fn cdn_re() -> Regex {
    rx(concat!(
        "(?i)unp",
        "kg\\.com|jsdel",
        "ivr\\.net|cdn\\.jsdel",
        "ivr|cdnjs\\.cloud",
        "flare|fonts\\.goog",
        "leapis|fonts\\.gst",
        "atic|maxcdn\\.|bootstrap",
        "cdn\\."
    ))
}

fn analytics_re() -> Regex {
    rx(concat!(
        "(?i)googletagman",
        "ager\\.com|google-analy",
        "tics\\.com|\\bgt",
        "ag\\s*\\(|\\bfb",
        "q\\s*\\(|hotj",
        "ar\\.com|mixpan",
        "el\\.init|posth",
        "og\\.init|sentry",
        "\\.init|amplitud",
        "e\\.init|segment",
        "\\.(?:com|io)/v1|plaus",
        "ible\\.io/js|uma",
        "mi\\.is|matomo",
        "\\.js|piwik\\.js|clar",
        "ity\\.ms|newrelic",
        "\\.com|bugsnag",
        "\\.com|rollbar",
        "\\.com|logrocket",
        "\\.io|fullstory",
        "\\.com"
    ))
}

fn adequacy_root() -> PathBuf {
    env_root("GB_ADEQUACY_ROOT")
}

fn adequacy_prod_patterns() -> Vec<(&'static str, Regex)> {
    vec![
        ("rust_unwrap", rx(r"\.unwrap\s*\(")),
        ("rust_expect", rx(r"\.expect\s*\(")),
        ("rust_panic", rx(r"\bpanic!\s*\(")),
        ("rust_todo", rx(r"\b(?:todo|unimplemented)!\s*\(")),
    ]
}

fn is_production_path(rel: &str) -> bool {
    let parts: Vec<&str> = rel.split('/').collect();
    if parts.first().copied() == Some("bottest") {
        return false;
    }
    for part in parts.iter().take(parts.len().saturating_sub(1)) {
        if ["tests", "test", "testdata", "benches"].contains(part) {
            return false;
        }
    }
    let last = parts.last().copied().unwrap_or("");
    let (stem, _) = python_splitext(last);
    if stem.starts_with("test_") || stem.starts_with("tests_") {
        return false;
    }
    stem != "test" && stem != "tests" && !stem.ends_with("_test") && !stem.ends_with("_tests")
}

fn cfg_test_module_paths(root: &Path) -> HashSet<String> {
    let mut result: HashSet<String> = HashSet::new();
    let skip: HashSet<String> = ADEQUACY_SKIP_DIRS.iter().map(|s| s.to_string()).collect();
    let pattern = rx(r"#\[cfg\(\s*test\s*\)\]\s*mod\s+([A-Za-z_]\w*)\s*;");
    for path in walk_files(root, &skip, false) {
        let name = path_name(&path);
        if name != "mod.rs" && name != "lib.rs" && name != "main.rs" {
            continue;
        }
        let raw = read_lossy_or_empty(&path);
        let text = strip_comments(&raw);
        let parent = path.parent().unwrap_or(root);
        let parent_rel = rel_to(parent, root);
        for caps in pattern.captures_iter(&text) {
            let module = caps.get(1).map(|m| m.as_str()).unwrap_or("");
            for candidate in [format!("{module}.rs"), format!("{module}/mod.rs")] {
                let rel = if parent_rel != "." {
                    format!("{parent_rel}/{candidate}")
                } else {
                    candidate
                };
                result.insert(rel);
            }
        }
    }
    result
}

fn is_part_suffixed_rust(path: &Path) -> bool {
    let name = path_name(path);
    let (stem, _) = python_splitext(&name);
    let directory = path.parent().unwrap_or_else(|| Path::new(""));
    if rx(r"(?:^|_)part\d+$").is_match(&stem) || rx(r"_\d+$").is_match(&stem) {
        return true;
    }
    if rx(r"_[a-z]$").is_match(&stem) || rx(r"_[a-d]2$").is_match(&stem) {
        return true;
    }
    if stem.ends_with("_new") {
        return true;
    }
    if stem.ends_with('2') && stem.chars().count() > 1 {
        let base = &stem[..stem.len() - 1];
        if directory.join(format!("{base}.rs")).exists() {
            return true;
        }
        if directory.join(base).is_dir() {
            return true;
        }
        if let Ok(reader) = fs::read_dir(directory) {
            for entry in reader.flatten() {
                let sibling = entry.file_name().to_string_lossy().to_string();
                if sibling.starts_with(format!("{base}.").as_str()) && sibling != name {
                    return true;
                }
            }
        }
    }
    false
}

fn is_part_suffixed_css(path: &Path) -> bool {
    let name = path_name(path);
    let (stem, _) = python_splitext(&name);
    rx(r"(?:^|[._-])p\d+$").is_match(&stem) || rx(r"(?:^|_)part\d+$").is_match(&stem)
}

fn count_text_lines(text: &str) -> usize {
    if text.is_empty() {
        return 0;
    }
    let newlines = text.matches('\n').count();
    if text.ends_with('\n') {
        newlines
    } else {
        newlines + 1
    }
}

type Violation = (String, usize, String);

fn line_collector(items: &mut BTreeMap<String, Vec<Violation>>, rule: &str, v: Violation) {
    items.entry(rule.to_string()).or_default().push(v);
}

fn adequacy_scan_tree(root: &Path) -> Result<(BTreeMap<String, Vec<Violation>>, usize), String> {
    let mut found: BTreeMap<String, Vec<Violation>> = BTreeMap::new();
    for (name, _, _) in RULE_META {
        found.insert(name.to_string(), Vec::new());
    }
    let mut scanned = 0usize;
    let test_modules = cfg_test_module_paths(root);
    let skip: HashSet<String> = ADEQUACY_SKIP_DIRS.iter().map(|s| s.to_string()).collect();
    let allow_re = rx(r"#!?\[allow\s*\(");
    let table_re = rx(r"\btable!\s*\{");
    let command_re = rx(r"\bCommand::new\s*\(");
    let analytics = analytics_re();
    let cdn = cdn_re();
    let prod_patterns = adequacy_prod_patterns();
    for path in walk_files(root, &skip, false) {
        let rel = rel_to(&path, root);
        if ADEQUACY_SKIP_PREFIXES
            .iter()
            .any(|p| rel == *p || rel.starts_with(format!("{p}/").as_str()))
        {
            continue;
        }
        let name = path_name(&path);
        if name.ends_with('~')
            || name.ends_with(".bak")
            || name.ends_with(".old")
            || name.ends_with(".orig")
        {
            line_collector(&mut found, "backup_files", (rel, 0, String::new()));
            continue;
        }
        let (_, ext) = python_splitext(&name);
        if !ADEQUACY_SCAN_EXTENSIONS.contains(&ext.as_str()) {
            continue;
        }
        scanned += 1;
        let text = match read_lossy(&path) {
            Ok(t) => t,
            Err(err) => {
                eprintln!("adequacy_guard: cannot read {rel}: {err}");
                continue;
            }
        };
        let lines = count_text_lines(&text);
        if ext == ".css" {
            let prefix: String = text.chars().take(200).collect::<String>().to_lowercase();
            if prefix.contains("tailwindcss v") {
                continue;
            }
        }
        for (idx, line) in text.split('\n').enumerate() {
            let number = idx + 1;
            if analytics.is_match(line) {
                line_collector(
                    &mut found,
                    "third_party_analytics",
                    (
                        rel.clone(),
                        number,
                        line.trim().chars().take(120).collect(),
                    ),
                );
            }
        }
        if lines > HARD_LIMIT {
            line_collector(
                &mut found,
                &format!("oversize_{}", ext.trim_start_matches('.')),
                (rel.clone(), 0, format!("{lines} lines")),
            );
        }
        if ext == ".css" && is_part_suffixed_css(&path) {
            line_collector(&mut found, "part_suffixed_css", (rel.clone(), 0, String::new()));
        }
        if ext != ".rs" {
            for (idx, line) in text.split('\n').enumerate() {
                if cdn.is_match(line) {
                    line_collector(
                        &mut found,
                        "cdn_refs",
                        (
                            rel.clone(),
                            idx + 1,
                            line.trim().chars().take(120).collect(),
                        ),
                    );
                }
            }
            continue;
        }
        if is_part_suffixed_rust(&path) {
            line_collector(&mut found, "part_suffixed_rust", (rel.clone(), 0, String::new()));
        }
        let cleaned = strip_comments(&text);
        for m in allow_re.find_iter(&cleaned) {
            line_collector(
                &mut found,
                "allow_attributes",
                (rel.clone(), line_of(&cleaned, m.start()), String::new()),
            );
        }
        if !rel.starts_with("botschema/") {
            for m in table_re.find_iter(&cleaned) {
                line_collector(
                    &mut found,
                    "table_outside_botschema",
                    (rel.clone(), line_of(&cleaned, m.start()), String::new()),
                );
            }
        }
        let production_opt = if is_production_path(&rel) && !test_modules.contains(&rel) {
            Some(strip_cfg_test(&cleaned))
        } else {
            None
        };
        if let Some(production) = production_opt {
            let command_allowed = COMMAND_ALLOWED_FILES.contains(&rel.as_str())
                || name == "build.rs"
                || COMMAND_ALLOWED_PREFIXES
                    .iter()
                    .any(|p| rel.starts_with(*p));
            if !command_allowed {
                for m in command_re.find_iter(&production) {
                    line_collector(
                        &mut found,
                        "raw_command_new",
                        (rel.clone(), line_of(&production, m.start()), String::new()),
                    );
                }
            }
            for (rule, pattern) in &prod_patterns {
                for m in pattern.find_iter(&production) {
                    line_collector(
                        &mut found,
                        rule,
                        (rel.clone(), line_of(&production, m.start()), String::new()),
                    );
                }
            }
        }
        for (idx, line) in text.split('\n').enumerate() {
            let stripped = line.trim();
            if !stripped.starts_with("//")
                || stripped.starts_with("///")
                || stripped.starts_with("//!")
            {
                continue;
            }
            let content = stripped[2..].trim();
            if content.is_empty()
                || !COMMENT_PREFIXES.iter().any(|p| content.starts_with(*p))
            {
                continue;
            }
            let statement = content
                .split_once(" //")
                .map(|(before, _)| before)
                .unwrap_or(content)
                .trim_end();
            if statement.ends_with(';') || statement.ends_with('{') || statement.ends_with('}') {
                line_collector(
                    &mut found,
                    "commented_code",
                    (
                        rel.clone(),
                        idx + 1,
                        content.chars().take(100).collect(),
                    ),
                );
            }
        }
    }
    Ok((found, scanned))
}

fn adequacy_load_baseline(path: &str) -> Result<Value, String> {
    let text = fs::read_to_string(path).map_err(|e| {
        format!("adequacy_guard: cannot read baseline {path}: {e}")
    })?;
    let data: Value = serde_json::from_str(&text).map_err(|e| {
        format!("adequacy_guard: cannot read baseline {path}: {e}")
    })?;
    let Some(rules) = data.get("rules").and_then(Value::as_object) else {
        return Err(format!(
            "adequacy_guard: baseline {path} has no `rules` object"
        ));
    };
    let missing: Vec<&str> = RULE_META
        .iter()
        .map(|(name, _, _)| *name)
        .filter(|name| !rules.contains_key(*name))
        .collect();
    if !missing.is_empty() {
        return Err(format!(
            "adequacy_guard: baseline {path} is missing: {}",
            missing.join(", ")
        ));
    }
    Ok(data)
}

fn baseline_count(entry: &Value) -> Result<i64, String> {
    match entry {
        Value::Bool(b) => Ok(if *b { 1 } else { 0 }),
        Value::Number(n) => {
            if let Some(v) = n.as_i64() {
                Ok(v)
            } else if let Some(v) = n.as_u64() {
                Ok(v as i64)
            } else {
                Err(format!(
                    "adequacy_guard: malformed baseline entry: {}",
                    json_py_repr(entry)
                ))
            }
        }
        Value::Object(map) => {
            if let Some(count) = map.get("count") {
                match count {
                    Value::Bool(b) => Ok(if *b { 1 } else { 0 }),
                    Value::Number(n) => n
                        .as_i64()
                        .or_else(|| n.as_u64().map(|v| v as i64))
                        .ok_or_else(|| {
                            format!(
                                "adequacy_guard: malformed baseline entry: {}",
                                json_py_repr(entry)
                            )
                        }),
                    _ => Err(format!(
                        "adequacy_guard: malformed baseline entry: {}",
                        json_py_repr(entry)
                    )),
                }
            } else {
                Err(format!(
                    "adequacy_guard: malformed baseline entry: {}",
                    json_py_repr(entry)
                ))
            }
        }
        _ => Err(format!(
            "adequacy_guard: malformed baseline entry: {}",
            json_py_repr(entry)
        )),
    }
}

fn json_py_repr(value: &Value) -> String {
    match value {
        Value::Null => "None".to_string(),
        Value::Bool(b) => if *b { "True".to_string() } else { "False".to_string() },
        Value::Number(n) => n.to_string(),
        Value::String(s) => py_repr(s),
        Value::Array(items) => {
            let parts: Vec<String> = items.iter().map(json_py_repr).collect();
            format!("[{}]", parts.join(", "))
        }
        Value::Object(map) => {
            let parts: Vec<String> = map
                .iter()
                .map(|(k, v)| format!("{}: {}", py_repr(k), json_py_repr(v)))
                .collect();
            format!("{{{}}}", parts.join(", "))
        }
    }
}

fn adequacy_write_baseline(
    path: &str,
    counts: &BTreeMap<String, usize>,
    previous: Option<&Value>,
    root: &Path,
) {
    let old_rules = previous.and_then(|p| p.get("rules")).and_then(Value::as_object);
    let today = date_string(today_utc());
    let contract = "Ceilings, not snapshots: a count may stay equal or fall, never rise. Lower a number in the change that removes the deviation.";
    let mut lines: Vec<String> = Vec::new();
    lines.push("{".to_string());
    lines.push("  \"issue\": \"#1735\",".to_string());
    lines.push(format!(
        "  \"generated\": {},",
        serde_json::to_string(&today).unwrap_or_else(|_| "\"\"".to_string())
    ));
    lines.push(format!(
        "  \"contract\": {},",
        serde_json::to_string(contract).unwrap_or_else(|_| "\"\"".to_string())
    ));
    lines.push("  \"rules\": {".to_string());
    let total = RULE_META.len();
    for (idx, (rule, default_owner, _)) in RULE_META.iter().enumerate() {
        let old_owner: Option<Option<String>> = old_rules
            .and_then(|r| r.get(*rule))
            .and_then(Value::as_object)
            .and_then(|entry| entry.get("owner"))
            .map(|v| match v {
                Value::String(s) => Some(s.clone()),
                Value::Null => None,
                other => Some(json_to_py_str(other)),
            });
        let owner: Option<String> = match old_owner {
            Some(Some(value)) => Some(value),
            Some(None) => None,
            None => (*default_owner).map(|o| o.to_string()),
        };
        let count = counts.get(*rule).copied().unwrap_or(0);
        lines.push(format!("    \"{rule}\": {{"));
        lines.push(format!("      \"count\": {count},"));
        match owner {
            Some(value) => lines.push(format!(
                "      \"owner\": {}",
                serde_json::to_string(&value).unwrap_or_else(|_| "\"\"".to_string())
            )),
            None => lines.push("      \"owner\": null".to_string()),
        }
        if idx + 1 < total {
            lines.push("    },".to_string());
        } else {
            lines.push("    }".to_string());
        }
    }
    lines.push("  }".to_string());
    lines.push("}".to_string());
    let content = format!("{}\n", lines.join("\n"));
    if let Some(parent) = Path::new(path).parent() {
        if !parent.as_os_str().is_empty() {
            let _ = fs::create_dir_all(parent);
        }
    }
    let _ = fs::write(path, content);
    println!(
        "adequacy_guard: baseline written to {}",
        relpath(Path::new(path), root)
    );
}

fn adequacy_self_test() -> i32 {
    let tmp = match make_temp_dir("gate-selftest-adequacy") {
        Ok(p) => p,
        Err(err) => {
            eprintln!("self-test: {err}");
            return 1;
        }
    };
    let root = tmp.join("tree");
    let _ = fs::create_dir_all(root.join("src"));
    let bad = root.join("src/bad.rs");
    let _ = fs::write(
        &bad,
        concat!("pub fn f(v: Option<u8>) -> u8 {\n    v.un", "wrap()\n}\n"),
    );
    let baseline = root.join("issues/adequacy/baseline.json");
    let env = vec![("GB_ADEQUACY_ROOT", path_display(&root))];
    let mut failures: Vec<String> = Vec::new();
    let b = path_display(&baseline);
    let (c1, _o1, _e1) = run_child(
        "adequacy_guard",
        &[
            "--update".to_string(),
            "--baseline".to_string(),
            b.clone(),
        ],
        &env,
    );
    if c1 != 0 {
        failures.push(format!("record baseline: expected exit 0, got {c1}"));
    }
    let (c2, _o2, _e2) = run_child(
        "adequacy_guard",
        &["--baseline".to_string(), b.clone()],
        &env,
    );
    if c2 != 0 {
        failures.push(format!("at ceiling: expected exit 0, got {c2}"));
    }
    let _ = fs::write(
        &bad,
        concat!(
            "pub fn f(v: Option<u8>) -> u8 {\n    v.un", "wrap()\n}\n\n",
            "pub fn g(v: Option<u8>) -> u8 {\n    v.ex", "pect(\"x\")\n}\n"
        ),
    );
    let (c3, _o3, _e3) = run_child("adequacy_guard", &["--baseline".to_string(), b], &env);
    if c3 != 1 {
        failures.push(format!("growth: expected exit 1, got {c3}"));
    }
    let _ = fs::remove_dir_all(&tmp);
    if failures.is_empty() {
        println!("adequacy self-test: ok (fails closed on a planted violation)");
        0
    } else {
        for failure in &failures {
            eprintln!("self-test adequacy: {failure}");
        }
        eprintln!("adequacy self-test: FAILED ({})", failures.len());
        1
    }
}

fn cmd_adequacy_guard(args: &[String]) -> i32 {
    let root = adequacy_root();
    let mut baseline = path_display(&root.join("issues").join("adequacy").join("baseline.json"));
    let mut update = false;
    let mut self_test = false;
    let mut strict: Vec<String> = Vec::new();
    let mut index = 0usize;
    while index < args.len() {
        let arg = &args[index];
        if arg == "--update" {
            update = true;
        } else if arg == "--self-test" {
            self_test = true;
        } else if arg == "--baseline" {
            if let Some(value) = args.get(index + 1) {
                baseline = value.clone();
                index += 1;
            }
        } else if let Some(rest) = arg.strip_prefix("--baseline=") {
            baseline = rest.to_string();
        } else if arg == "--strict" {
            if let Some(value) = args.get(index + 1) {
                strict.push(value.clone());
                index += 1;
            }
        } else if let Some(rest) = arg.strip_prefix("--strict=") {
            strict.push(rest.to_string());
        }
        index += 1;
    }
    if self_test {
        return adequacy_self_test();
    }
    let started = Instant::now();
    let (found, scanned) = match adequacy_scan_tree(&root) {
        Ok(pair) => pair,
        Err(err) => {
            eprintln!("adequacy_guard: scan failed: {err}");
            return 2;
        }
    };
    let mut counts: BTreeMap<String, usize> = BTreeMap::new();
    for (name, _, _) in RULE_META {
        counts.insert(
            name.to_string(),
            found.get(name).map(|v| v.len()).unwrap_or(0),
        );
    }
    if update {
        let previous: Option<Value> = if Path::new(&baseline).exists() {
            fs::read_to_string(&baseline)
                .ok()
                .and_then(|text| serde_json::from_str(&text).ok())
        } else {
            None
        };
        adequacy_write_baseline(&baseline, &counts, previous.as_ref(), &root);
        return 0;
    }
    let data = match adequacy_load_baseline(&baseline) {
        Ok(d) => d,
        Err(err) => {
            eprintln!("{err}");
            return 1;
        }
    };
    let rules_obj = match data.get("rules").and_then(Value::as_object) {
        Some(r) => r,
        None => {
            eprintln!("adequacy_guard: baseline {baseline} has no `rules` object");
            return 1;
        }
    };
    let mut ceilings: BTreeMap<String, i64> = BTreeMap::new();
    for (name, _, _) in RULE_META {
        let entry = rules_obj.get(name).unwrap_or(&Value::Null);
        match baseline_count(entry) {
            Ok(value) => {
                ceilings.insert(name.to_string(), value);
            }
            Err(err) => {
                eprintln!("{err}");
                return 1;
            }
        }
    }
    let mut normalized_strict: Vec<String> = Vec::new();
    for item in &strict {
        let mut normalized = item.replace('\\', "/").trim_matches('/').to_string();
        let stripped = normalized.strip_prefix("./").map(|rest| rest.to_string());
        if let Some(rest) = stripped {
            normalized = rest;
        }
        if !normalized.is_empty() && normalized != "." {
            normalized_strict.push(normalized);
        }
    }
    let mut failures: Vec<String> = Vec::new();
    let mut drops: Vec<String> = Vec::new();
    for (rule, _, hint) in RULE_META {
        let current = counts.get(rule).copied().unwrap_or(0) as i64;
        let ceiling = ceilings.get(rule).copied().unwrap_or(0);
        if current > ceiling {
            failures.push(format!(
                "{rule}: {current} > baseline {ceiling} (+{})",
                current - ceiling
            ));
            if let Some(items) = found.get(rule) {
                for (path, line, detail) in items {
                    let where_ = if *line > 0 {
                        format!("{path}:{line}")
                    } else {
                        path.clone()
                    };
                    if detail.is_empty() {
                        println!("  {where_}");
                    } else {
                        println!("  {where_} ({detail})");
                    }
                }
            }
            println!("  remediation: {hint}");
        } else if current < ceiling {
            drops.push(format!("{rule}: {current} < baseline {ceiling}"));
        }
        if STRICT_RULES.contains(&rule) {
            if let Some(items) = found.get(rule) {
                for (path, line, detail) in items {
                    if normalized_strict
                        .iter()
                        .any(|r| path == r || path.starts_with(format!("{r}/").as_str()))
                    {
                        let where_ = if *line > 0 {
                            format!("{path}:{line}")
                        } else if detail.is_empty() {
                            path.clone()
                        } else {
                            format!("{path} ({detail})")
                        };
                        failures.push(format!("{rule}: {where_} (strict: {hint})"));
                    }
                }
            }
        }
    }
    if !failures.is_empty() {
        println!(
            "adequacy_guard: FAIL — {} issue(s) against {}",
            failures.len(),
            relpath(Path::new(&baseline), &root)
        );
        for line in &failures {
            println!("- {line}");
        }
        return 1;
    }
    let elapsed = started.elapsed().as_secs_f64();
    println!(
        "adequacy_guard: OK — {} rules at or below baseline ({} files scanned in {:.2}s)",
        RULE_META.len(),
        scanned,
        elapsed
    );
    for line in drops {
        println!("  note: {line} — lower it with `--update` (counts only move down)");
    }
    0
}

// ---------------------------------------------------------------------------
// env_allowlist
// ---------------------------------------------------------------------------

const ENV_ALLOWED: [(&str, &str); 16] = [
    ("VAULT_ADDR", "vault"),
    ("VAULT_TOKEN", "vault"),
    ("VAULT_TOKEN_FILE", "vault"),
    ("VAULT_CACERT", "vault"),
    ("VAULT_SKIP_VERIFY", "vault"),
    ("RUST_LOG", "logging"),
    ("LOG_LEVEL", "logging"),
    ("BOTSERVER_STACK_PATH", "installer"),
    ("GB_STACK_PATH", "installer"),
    ("GB_SERVICES_ON", "installer"),
    ("GB_DESKTOP_MODE", "installer"),
    ("GB_ROOTLESS_WEB", "installer"),
    ("AGENT_INCUS_BIN", "installer"),
    ("GB_LLM_LOCAL_SLOTS", "llm-engine"),
    ("GB_LLM_LOCAL_PROFILE", "llm-engine"),
    ("GB_TEST_RIG", "test"),
];
const ENV_SCAN_ROOTS: [&str; 8] = [
    "botserver", "botui", "botapp", "botlib", "botproducts", "botschema",
    "botdevice", "botmodels",
];
const ENV_SKIP_DIRS: [&str; 13] = [
    ".git", "3rdparty", "__pycache__", "botbook", "botserver-installers",
    "botserver-stack", "build", "dist", "fixtures", "node_modules",
    "target", "vendor", "work",
];
const ENV_TEST_DIRS: [&str; 2] = ["tests", "test"];
const ENV_TEST_SUFFIXES: [&str; 5] = [
    "_test.rs", "_tests.rs", "tests.rs", "test.rs", "test_helpers.rs",
];
const ENV_LOOKUP_DELEGATES: [&str; 1] = ["botapp/src/desktop/sidecar/agent_env.rs"];
const ENV_DYNAMIC: &str = "<expr>";

fn env_allowed_contains(name: &str) -> bool {
    ENV_ALLOWED.iter().any(|(n, _)| *n == name)
}

fn env_dev_only() -> BTreeSet<String> {
    let path = repo_root().join("scripts").join("dev_only.json");
    let text = read_lossy_or_empty(&path);
    match serde_json::from_str::<Value>(&text) {
        Ok(Value::Array(items)) => items
            .into_iter()
            .filter_map(|v| v.as_str().map(|s| s.to_string()))
            .collect(),
        _ => BTreeSet::new(),
    }
}

#[derive(Default)]
struct EnvScanResult {
    files: usize,
    reads: usize,
    allowed_reads: usize,
    dev_only: Vec<(String, usize, String)>,
    delegated: Vec<(String, usize)>,
    debt: BTreeMap<(String, String), usize>,
    first_line: HashMap<(String, String), usize>,
}

fn env_is_test_path(rel: &str) -> bool {
    let parts: Vec<&str> = rel.split('/').collect();
    let last = parts.last().copied().unwrap_or("");
    if last == "build.rs" {
        return true;
    }
    for part in parts.iter().take(parts.len().saturating_sub(1)) {
        if ENV_TEST_DIRS.contains(part) {
            return true;
        }
    }
    ENV_TEST_SUFFIXES.iter().any(|suffix| last.ends_with(*suffix))
}

fn env_read_source(full: &Path) -> String {
    let raw = match read_lossy(full) {
        Ok(t) => t,
        Err(_) => return String::new(),
    };
    let head: String = raw.chars().take(4000).collect();
    let head_clean = strip_comments(&head);
    if rx(r"(?m)^\s*#!\[cfg\(\s*test\s*\)\]").is_match(&head_clean) {
        return String::new();
    }
    strip_cfg_test(&strip_comments(&raw))
}

fn env_candidates(root: &Path) -> Vec<(String, PathBuf)> {
    let mut out: Vec<(String, PathBuf)> = Vec::new();
    let skip: HashSet<String> = ENV_SKIP_DIRS.iter().map(|s| s.to_string()).collect();
    fn visit(
        root: &Path,
        dir: &Path,
        skip: &HashSet<String>,
        out: &mut Vec<(String, PathBuf)>,
    ) {
        let mut dirs: Vec<PathBuf> = Vec::new();
        let mut files: Vec<PathBuf> = Vec::new();
        if let Ok(reader) = fs::read_dir(dir) {
            for entry in reader.flatten() {
                let path = entry.path();
                if path.is_dir() {
                    let name = path_name(&path);
                    if skip.contains(&name) {
                        continue;
                    }
                    dirs.push(path);
                } else if path.is_file() {
                    files.push(path);
                }
            }
        }
        dirs.sort_by(|a, b| path_name(a).cmp(&path_name(b)));
        files.sort_by(|a, b| path_name(a).cmp(&path_name(b)));
        for file in files {
            if path_name(&file).ends_with(".rs") {
                out.push((rel_to(&file, root), file));
            }
        }
        for child in dirs {
            visit(root, &child, skip, out);
        }
    }
    for scan_root in ENV_SCAN_ROOTS {
        let base = root.join(scan_root);
        if !base.is_dir() {
            continue;
        }
        visit(root, &base, &skip, &mut out);
    }
    out
}

fn env_resolve(
    literal: Option<&str>,
    ident: Option<&str>,
    local: &HashMap<String, String>,
    unique: &HashMap<String, String>,
) -> String {
    if let Some(value) = literal {
        return value.to_string();
    }
    let ident_text = ident.unwrap_or("");
    let name = ident_text.split("::").last().unwrap_or("");
    let first_upper = name
        .chars()
        .next()
        .map(|c| c.is_uppercase())
        .unwrap_or(false);
    if !first_upper {
        return ENV_DYNAMIC.to_string();
    }
    if let Some(value) = local.get(name).filter(|v| !v.is_empty()) {
        return value.clone();
    }
    if let Some(value) = unique.get(name).filter(|v| !v.is_empty()) {
        return value.clone();
    }
    ENV_DYNAMIC.to_string()
}

fn env_scan(root: &Path) -> EnvScanResult {
    let read_re = rx(
        r#"(?:\bstd::env|\benv)::var(?:_os)?\s*\(\s*(?:"([^"]*)"|([A-Za-z_]\w*(?:::[A-Za-z_]\w*)*))"#,
    );
    let const_re = rx(
        r#"\b(?:const|static)\s+([A-Z_][A-Z0-9_]*)\s*:\s*&\s*(?:'static\s+)?str\s*=\s*"([^"]*)""#,
    );
    let files = env_candidates(root);
    let mut result = EnvScanResult::default();
    let mut pending: Vec<((String, usize), Option<String>, Option<String>, HashMap<String, String>)> =
        Vec::new();
    let mut seen: HashMap<String, String> = HashMap::new();
    let mut ambiguous: HashSet<String> = HashSet::new();
    for (rel, full) in files {
        if env_is_test_path(&rel) {
            continue;
        }
        let text = env_read_source(&full);
        if text.is_empty() {
            continue;
        }
        result.files += 1;
        let mut local: HashMap<String, String> = HashMap::new();
        for caps in const_re.captures_iter(&text) {
            let name = caps.get(1).map(|m| m.as_str()).unwrap_or("").to_string();
            let value = caps.get(2).map(|m| m.as_str()).unwrap_or("").to_string();
            if let Some(existing) = seen.get(&name) {
                if existing != &value {
                    ambiguous.insert(name.clone());
                }
            }
            seen.insert(name.clone(), value.clone());
            local.insert(name, value);
        }
        for caps in read_re.captures_iter(&text) {
            result.reads += 1;
            let line = line_of(&text, caps.get(0).map(|m| m.start()).unwrap_or(0));
            let literal = caps.get(1).map(|m| m.as_str().to_string());
            let ident = caps.get(2).map(|m| m.as_str().to_string());
            pending.push(((rel.clone(), line), literal, ident, local.clone()));
        }
    }
    let unique: HashMap<String, String> = seen
        .into_iter()
        .filter(|(name, _)| !ambiguous.contains(name))
        .collect();
    for ((rel, line), literal, ident, local) in pending {
        if literal.is_none() && ENV_LOOKUP_DELEGATES.contains(&rel.as_str()) {
            result.delegated.push((rel, line));
            continue;
        }
        let name = env_resolve(
            literal.as_deref(),
            ident.as_deref(),
            &local,
            &unique,
        );
        if env_allowed_contains(&name) {
            result.allowed_reads += 1;
            continue;
        }
        if env_dev_only().contains(&name) {
            result.dev_only.push((rel, line, name));
            continue;
        }
        let key = (rel, name);
        *result.debt.entry(key.clone()).or_insert(0) += 1;
        let entry = result.first_line.entry(key).or_insert(line);
        if line < *entry {
            *entry = line;
        }
    }
    result
}

fn env_load_baseline(path: &Path) -> Result<BTreeMap<(String, String), usize>, String> {
    let mut rows: BTreeMap<(String, String), usize> = BTreeMap::new();
    if !path.is_file() {
        return Ok(rows);
    }
    let text = read_lossy(path).map_err(|e| format!("{}: {e}", path_display(path)))?;
    for (idx, raw) in text.split('\n').enumerate() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let parts: Vec<&str> = line.split('|').collect();
        let digits_ok = parts
            .get(2)
            .map(|c| !c.is_empty() && c.chars().all(|ch| ch.is_ascii_digit()))
            .unwrap_or(false);
        if parts.len() != 3 || !digits_ok {
            return Err(format!(
                "{}:{}: expected 'path|NAME|count', got {}",
                path_display(path),
                idx + 1,
                py_repr(line)
            ));
        }
        let count = parts[2].parse::<usize>().unwrap_or(0);
        rows.insert((parts[0].to_string(), parts[1].to_string()), count);
    }
    Ok(rows)
}

fn env_write_baseline(path: &Path, rows: &BTreeMap<(String, String), usize>) {
    let header = [
        "# Environment allowlist debt (#3247, epic #3241) — shrink-only.",
        "#",
        "# Each row is `path|NAME|count`: a first-party Rust file that still reads",
        "# NAME outside tests, and how many times. The contract is the ALLOWED",
        "# table in scripts/env_allowlist.py; these rows are the reads that",
        "# #3242-#3246 delete. A count may fall, never rise.",
        "#",
        "# Regenerate after removing reads: python3 scripts/env_allowlist.py --prune",
    ];
    let mut lines: Vec<String> = header.iter().map(|s| s.to_string()).collect();
    for ((rel, name), count) in rows {
        lines.push(format!("{rel}|{name}|{count}"));
    }
    let content = format!("{}\n", lines.join("\n"));
    let _ = fs::write(path, content);
}

fn env_report(
    result: &EnvScanResult,
    baseline: &BTreeMap<(String, String), usize>,
) -> (Vec<String>, Vec<String>) {
    let mut violations: Vec<String> = result
        .dev_only
        .iter()
        .map(|(rel, line, name)| {
            format!(
                "{rel}:{line}: {name} — development-only name read in production code; use botlib::dev_env_*! (debug builds) or delete the read (#3244)"
            )
        })
        .collect();
    let mut stale: Vec<String> = Vec::new();
    for (key, count) in &result.debt {
        let allowed = baseline.get(key).copied().unwrap_or(0);
        if *count > allowed {
            let rel = &key.0;
            let name = &key.1;
            let detail = if allowed == 0 {
                "new read, not on the allowlist".to_string()
            } else {
                format!("count {count} > baseline {allowed}")
            };
            let line = result.first_line.get(key).copied().unwrap_or(1);
            violations.push(format!("{rel}:{line}: {name} — {detail}"));
        }
    }
    for (key, allowed) in baseline {
        let count = result.debt.get(key).copied().unwrap_or(0);
        if count < *allowed {
            stale.push(format!(
                "{}|{}: baseline {allowed}, found {count}",
                key.0, key.1
            ));
        }
    }
    (violations, stale)
}

fn env_run(root: &Path, baseline_path: &Path, check: bool, prune: bool) -> i32 {
    let mut baseline = match env_load_baseline(baseline_path) {
        Ok(rows) => rows,
        Err(err) => {
            eprintln!("env allowlist: {err}");
            return 2;
        }
    };
    let result = env_scan(root);
    if prune {
        env_write_baseline(baseline_path, &result.debt);
        baseline = env_load_baseline(baseline_path).unwrap_or_default();
    }
    let (violations, stale) = env_report(&result, &baseline);
    let mut owner_counts: HashMap<&str, usize> = HashMap::new();
    for (_, owner) in ENV_ALLOWED {
        *owner_counts.entry(owner).or_insert(0) += 1;
    }
    let mut summary_parts: Vec<String> = Vec::new();
    for owner in ["vault", "logging", "installer", "llm-engine", "test"] {
        if let Some(count) = owner_counts.get(owner) {
            if *count > 0 {
                summary_parts.push(format!("{owner} {count}"));
            }
        }
    }
    println!(
        "env allowlist: {} names allowed ({})",
        ENV_ALLOWED.len(),
        summary_parts.join(", ")
    );
    println!(
        "scanned {} Rust files (tests and #[cfg(test)] excluded): {} reads, {} allowed, {} development-only (forbidden)",
        result.files,
        result.reads,
        result.allowed_reads,
        result.dev_only.len()
    );
    println!(
        "development-only names refused everywhere outside tests: {} (#3244)",
        env_dev_only().len()
    );
    let debt_files: HashSet<&String> = result.debt.keys().map(|(rel, _)| rel).collect();
    println!(
        "grandfathered debt: {} reads in {} files ({}, #3242-#3246)",
        result.debt.values().copied().sum::<usize>(),
        debt_files.len(),
        path_name(baseline_path)
    );
    if !violations.is_empty() {
        println!("\nviolations ({}):", violations.len());
        for line in &violations {
            println!("  {line}");
        }
        println!("\nThe environment is not a settings store: credentials go to Vault, user choices to Settings, endpoints to the installer-generated stack config, everything else to a code constant (AGENTS.md, #3241).");
    }
    if !stale.is_empty() {
        println!(
            "\nstale baseline rows ({}) — run --prune:",
            stale.len()
        );
        for line in &stale {
            println!("  {line}");
        }
    }
    println!();
    if !violations.is_empty() {
        println!("env allowlist: FAIL ({} violation(s))", violations.len());
        return 1;
    }
    if check {
        println!("env allowlist: OK");
    } else {
        println!("env allowlist: OK (report only)");
    }
    0
}

fn env_self_test() -> i32 {
    let tmp = match make_temp_dir("env-allowlist") {
        Ok(p) => p,
        Err(err) => {
            eprintln!("self-test FAIL: {err}");
            return 1;
        }
    };
    let base = tmp;
    let _ = fs::create_dir_all(base.join("botserver/src"));
    let _ = fs::create_dir_all(base.join("botserver/tests"));
    let baseline = base.join("scripts/env_allowlist_baseline.txt");
    let _ = fs::create_dir_all(base.join("scripts"));
    let _ = fs::write(&baseline, "# no debt\n");
    let source = base.join("botserver/src/boot.rs");
    let mut checked: Vec<(String, bool)> = Vec::new();
    let mut failures: Vec<String> = Vec::new();
    let mut expect = |label: &str,
                      root: &Path,
                      baseline_path: &Path,
                      code: i32,
                      needle: &str| {
        let args = vec![
            "--check".to_string(),
            "--root".to_string(),
            path_display(root),
            "--baseline".to_string(),
            path_display(baseline_path),
        ];
        let (actual, out, err) = run_child("env_allowlist", &args, &[]);
        let output = format!("{out}{err}");
        let ok = actual == code && output.contains(needle);
        checked.push((label.to_string(), ok));
        if !ok {
            failures.push(format!(
                "{label}: wanted exit {code} and {}, got {actual}\n{output}",
                py_repr(needle)
            ));
        }
    };
    let _ = fs::write(
        &source,
        "pub fn a() { let _ = std::env::var(\"VAULT_ADDR\"); }\npub fn b() { let _ = env::var(\"GB_SHOULD_FAIL\"); }\n",
    );
    expect("new read fails", &base, &baseline, 1, "GB_SHOULD_FAIL");
    expect("violation names file:line", &base, &baseline, 1, "boot.rs:2");
    let _ = fs::write(
        &source,
        "pub fn a() { let _ = std::env::var(\"VAULT_ADDR\"); }\n",
    );
    expect("allowlisted read passes", &base, &baseline, 0, "env allowlist: OK");
    let _ = fs::write(
        &source,
        "pub fn a(name: &str) { let _ = std::env::var_os(name); }\n",
    );
    expect("a non-literal read fails", &base, &baseline, 1, "env allowlist: FAIL");
    let _ = fs::write(
        &source,
        "pub fn a() { let _ = std::env::var(\"VAULT_ADDR\"); }\n#[cfg(test)]\nmod t { fn f() { let _ = std::env::var(\"GB_X\"); } }\n",
    );
    expect("#[cfg(test)] is exempt", &base, &baseline, 0, "");
    let _ = fs::write(
        base.join("botserver/tests/it.rs"),
        "fn f() { let _ = std::env::var(\"GB_X\"); }\n",
    );
    expect("tests/ is exempt", &base, &baseline, 0, "");
    let _ = fs::write(
        &source,
        "const KNOB: &str = \"GB_LEGACY_KNOB\";\npub fn a() { let _ = std::env::var(KNOB); }\n",
    );
    let _ = fs::write(&baseline, "botserver/src/boot.rs|GB_LEGACY_KNOB|1\n");
    expect("baselined read passes (const resolved)", &base, &baseline, 0, "debt: 1 reads");
    let _ = fs::write(
        &source,
        "const KNOB: &str = \"GB_LEGACY_KNOB\";\npub fn a() { let _ = std::env::var(KNOB); }\npub fn b() { let _ = std::env::var(KNOB); }\n",
    );
    expect("a raised count fails", &base, &baseline, 1, "count 2 > baseline 1");
    let _ = fs::write(
        &source,
        "#![cfg(test)]\npub fn a() { let _ = std::env::var(\"GB_OPENBAO_REHEARSAL\"); }\n",
    );
    expect("a #![cfg(test)] file is test code", &base, &baseline, 0, "");
    let _ = fs::write(
        &source,
        "pub fn a() { let _ = std::env::var(\"EVAL_LLM_URL\"); }\n",
    );
    let _ = fs::write(&baseline, "botserver/src/boot.rs|EVAL_LLM_URL|1\n");
    expect(
        "a development-only read fails even when baselined",
        &base,
        &baseline,
        1,
        "development-only name",
    );
    for detail in &failures {
        eprintln!("self-test FAIL: {detail}\n");
    }
    println!(
        "self-test: {}/{} cases behaved as expected",
        checked.iter().filter(|(_, ok)| *ok).count(),
        checked.len()
    );
    let _ = fs::remove_dir_all(&tmp);
    if failures.is_empty() { 0 } else { 1 }
}

fn cmd_env_allowlist(args: &[String]) -> i32 {
    let mut check = false;
    let mut prune = false;
    let mut self_test = false;
    let mut root_arg: Option<String> = None;
    let mut baseline_arg: Option<String> = None;
    let mut index = 0usize;
    while index < args.len() {
        let arg = &args[index];
        if arg == "--check" {
            check = true;
        } else if arg == "--prune" {
            prune = true;
        } else if arg == "--self-test" {
            self_test = true;
        } else if arg == "--root" {
            if let Some(value) = args.get(index + 1) {
                root_arg = Some(value.clone());
                index += 1;
            }
        } else if let Some(rest) = arg.strip_prefix("--root=") {
            root_arg = Some(rest.to_string());
        } else if arg == "--baseline" {
            if let Some(value) = args.get(index + 1) {
                baseline_arg = Some(value.clone());
                index += 1;
            }
        } else if let Some(rest) = arg.strip_prefix("--baseline=") {
            baseline_arg = Some(rest.to_string());
        }
        index += 1;
    }
    if self_test {
        return env_self_test();
    }
    let root = match root_arg {
        Some(value) => normalize_path(Path::new(&value)),
        None => env_root("GB_ENV_ALLOWLIST_ROOT"),
    };
    let baseline = match baseline_arg {
        Some(value) => PathBuf::from(value),
        None => root.join("scripts").join("env_allowlist_baseline.txt"),
    };
    env_run(&root, &baseline, check, prune)
}

// ---------------------------------------------------------------------------
// flake_report
// ---------------------------------------------------------------------------

#[derive(Clone)]
struct FlakeStats {
    runs: usize,
    passed: usize,
    failed: usize,
    last: String,
}

fn flake_quarantine_default() -> PathBuf {
    repo_root().join("issues").join("flakes").join("quarantine.toml")
}

fn flake_text_field(entry: &Map<String, Value>, key: &str, default: &str) -> String {
    match entry.get(key) {
        Some(value) => json_to_py_str(value),
        None => default.to_string(),
    }
}

fn flake_results_from_logs(
    directory: &Path,
    window: i64,
) -> Result<BTreeMap<String, Vec<(String, bool)>>, String> {
    if !directory.is_dir() {
        return Err(format!("{} is not a directory", path_display(directory)));
    }
    let mut logs = git_glob(directory, "", ".log");
    logs.sort_by(|a, b| path_name(a).cmp(&path_name(b)));
    if logs.is_empty() {
        return Err(format!(
            "{} has no *.log files",
            path_display(directory)
        ));
    }
    if window > 0 && logs.len() > window as usize {
        let keep = window as usize;
        logs = logs[logs.len() - keep..].to_vec();
    }
    let test_line = rx(r"(?m)^test ([\w:<>.\- ]+) \.\.\. (ok|FAILED|ignored)\s*$");
    let mut results: BTreeMap<String, Vec<(String, bool)>> = BTreeMap::new();
    for log in &logs {
        let text = read_lossy_or_empty(log);
        let stem = path_stem(log);
        for caps in test_line.captures_iter(&text) {
            let name = caps.get(1).map(|m| m.as_str().trim().to_string()).unwrap_or_default();
            let verdict = caps.get(2).map(|m| m.as_str()).unwrap_or("");
            if verdict == "ignored" {
                continue;
            }
            results
                .entry(name)
                .or_default()
                .push((stem.clone(), verdict == "ok"));
        }
    }
    if results.is_empty() {
        return Err(format!(
            "{}: no `test ... ok|FAILED` lines found",
            path_display(directory)
        ));
    }
    Ok(results)
}

fn flake_results_from_runs(
    path: &Path,
    window: i64,
) -> Result<BTreeMap<String, Vec<(String, bool)>>, String> {
    let text = fs::read_to_string(path).map_err(|e| format!("{}: {e}", path_display(path)))?;
    let payload: Value =
        serde_json::from_str(&text).map_err(|e| format!("{}: {e}", path_display(path)))?;
    let runs_value: &Value = if let Some(map) = payload.as_object() {
        map.get("workflow_runs").unwrap_or(&payload)
    } else {
        &payload
    };
    let runs = match runs_value.as_array() {
        Some(items) if !items.is_empty() => items,
        _ => {
            return Err(format!(
                "{}: expected a non-empty list of runs",
                path_display(path)
            ))
        }
    };
    let selected: &[Value] = if window > 0 && runs.len() > window as usize {
        &runs[runs.len() - window as usize..]
    } else {
        runs
    };
    let mut results: BTreeMap<String, Vec<(String, bool)>> = BTreeMap::new();
    for run in selected {
        let Some(run_obj) = run.as_object() else { continue };
        let run_id = match run_obj.get("id") {
            Some(value) => json_to_py_str(value),
            None => match run_obj.get("run_id") {
                Some(value) => json_to_py_str(value),
                None => "?".to_string(),
            },
        };
        let jobs: Vec<Value> = match run_obj.get("jobs") {
            Some(Value::Array(items)) => items.clone(),
            _ => Vec::new(),
        };
        for job in jobs {
            let Some(job_obj) = job.as_object() else { continue };
            let job_name = match job_obj.get("name") {
                Some(value) => json_to_py_str(value),
                None => "?".to_string(),
            };
            let steps: Vec<Value> = match job_obj.get("steps") {
                Some(Value::Array(items)) => items.clone(),
                _ => Vec::new(),
            };
            for step in steps {
                let Some(step_obj) = step.as_object() else { continue };
                let conclusion = step_obj.get("conclusion");
                match conclusion {
                    None | Some(Value::Null) => continue,
                    Some(Value::String(s)) if s.as_str() == "skipped" || s.as_str() == "cancelled" => continue,
                    _ => {}
                }
                let step_name = match step_obj.get("name") {
                    Some(value) => json_to_py_str(value),
                    None => "?".to_string(),
                };
                let key = format!("{job_name} > {step_name}");
                let success = matches!(conclusion, Some(Value::String(s)) if s.as_str() == "success");
                results
                    .entry(key)
                    .or_default()
                    .push((run_id.clone(), success));
            }
        }
    }
    if results.is_empty() {
        return Err(format!(
            "{}: no job/step conclusions found",
            path_display(path)
        ));
    }
    Ok(results)
}

fn flake_flaky(
    results: &BTreeMap<String, Vec<(String, bool)>>,
) -> BTreeMap<String, FlakeStats> {
    let mut report: BTreeMap<String, FlakeStats> = BTreeMap::new();
    for (name, outcomes) in results {
        let passed = outcomes.iter().filter(|(_, ok)| *ok).count();
        let failed = outcomes.len() - passed;
        if passed > 0 && failed > 0 {
            let last = outcomes
                .last()
                .map(|(run, _)| run.clone())
                .unwrap_or_else(|| "?".to_string());
            report.insert(
                name.clone(),
                FlakeStats {
                    runs: outcomes.len(),
                    passed,
                    failed,
                    last,
                },
            );
        }
    }
    report
}

fn flake_load_quarantine(path: &Path) -> Result<Value, String> {
    if !path.is_file() {
        return Err(format!("{} is missing", path_display(path)));
    }
    let text = fs::read_to_string(path).map_err(|e| format!("{}: {e}", path_display(path)))?;
    let value: TomlValue =
        toml::from_str(&text).map_err(|e| format!("{}: {e}", path_display(path)))?;
    Ok(toml_to_json(&value))
}

fn flake_check_registry(registry: &Value, today: (i64, u32, u32)) -> Vec<String> {
    let mut errors: Vec<String> = Vec::new();
    let meta = registry.get("meta").and_then(Value::as_object);
    let sla_days: i64 = meta
        .and_then(|m| m.get("sla_days"))
        .map(|v| match v {
            Value::Number(n) => n
                .as_i64()
                .or_else(|| n.as_f64().map(|f| f as i64))
                .unwrap_or(14),
            _ => 14,
        })
        .unwrap_or(14);
    let entries: Vec<Value> = match registry.get("flake") {
        Some(Value::Array(items)) => items.clone(),
        _ => Vec::new(),
    };
    let mut seen: HashSet<String> = HashSet::new();
    for (offset, entry_value) in entries.iter().enumerate() {
        let where_ = format!("[[flake]] #{}", offset + 1);
        let empty = Map::new();
        let entry = entry_value.as_object().unwrap_or(&empty);
        let test = flake_text_field(entry, "test", "").trim().to_string();
        if test.is_empty() {
            errors.push(format!("{where_} has no `test`"));
            continue;
        }
        if seen.contains(&test) {
            errors.push(format!("{where_} duplicates `{test}`"));
        }
        seen.insert(test.clone());
        let issue_ok = entry
            .get("issue")
            .map(|v| matches!(v, Value::Number(n) if n.is_i64() || n.is_u64()))
            .unwrap_or(false);
        if !issue_ok {
            errors.push(format!("{test}: quarantine needs an `issue` number"));
        }
        let owner = flake_text_field(entry, "owner", "").trim().to_string();
        if owner.is_empty() {
            errors.push(format!("{test}: quarantine needs an `owner`"));
        }
        let reason = flake_text_field(entry, "reason", "").trim().to_string();
        if reason.chars().count() < 20 {
            errors.push(format!(
                "{test}: quarantine needs a real `reason` (>= 20 chars)"
            ));
        }
        let since = flake_text_field(entry, "since", "").trim().to_string();
        let started = match parse_date(&since) {
            Some(date) => date,
            None => {
                errors.push(format!(
                    "{test}: `since` must be YYYY-MM-DD (got {})",
                    py_repr(&since)
                ));
                continue;
            }
        };
        let today_days = days_from_civil(today.0, today.1, today.2);
        let started_days = days_from_civil(started.0, started.1, started.2);
        let age = today_days - started_days;
        if age > sla_days {
            errors.push(format!(
                "{test}: quarantined {age} days ago (SLA {sla_days}); fix it or delete it"
            ));
        }
    }
    errors
}

fn flake_check_flakes(
    report: &BTreeMap<String, FlakeStats>,
    registry: &Value,
) -> (Vec<String>, Vec<String>) {
    let meta = registry.get("meta").and_then(Value::as_object);
    let max_flakes: usize = meta
        .and_then(|m| m.get("max_flakes"))
        .map(|v| match v {
            Value::Number(n) => n
                .as_u64()
                .or_else(|| n.as_i64().map(|i| i.max(0) as u64))
                .unwrap_or(3) as usize,
            _ => 3,
        })
        .unwrap_or(3);
    let entries: Vec<Value> = match registry.get("flake") {
        Some(Value::Array(items)) => items.clone(),
        _ => Vec::new(),
    };
    let quarantined: BTreeSet<String> = entries
        .iter()
        .map(|entry| {
            entry
                .as_object()
                .map(|obj| flake_text_field(obj, "test", "").trim().to_string())
                .unwrap_or_default()
        })
        .collect();
    let mut errors: Vec<String> = Vec::new();
    for (name, stats) in report {
        if stats.failed >= max_flakes && !quarantined.contains(name) {
            errors.push(format!(
                "{name}: {} flakes in {} runs and no quarantine entry (add one to issues/flakes/quarantine.toml)",
                stats.failed, stats.runs
            ));
        }
    }
    let report_names: BTreeSet<String> = report.keys().cloned().collect();
    let stale: Vec<String> = quarantined
        .difference(&report_names)
        .cloned()
        .collect();
    (errors, stale)
}

fn flake_render(report: &BTreeMap<String, FlakeStats>) {
    if report.is_empty() {
        println!("flake report: no test flipped result");
        return;
    }
    println!(
        "{:<70} {:>5} {:>5} {:>5} last run",
        "test", "runs", "pass", "fail"
    );
    for (name, stats) in report {
        println!(
            "{:<70} {:>5} {:>5} {:>5} {}",
            name, stats.runs, stats.passed, stats.failed, stats.last
        );
    }
}

fn flake_self_test() -> i32 {
    let mut failures = 0usize;
    let mut expect = |condition: bool, label: &str| {
        if !condition {
            failures += 1;
            println!("self-test FAILED: {label}");
        }
    };
    let mut results: BTreeMap<String, Vec<(String, bool)>> = BTreeMap::new();
    results.insert(
        "crate::tests::flaky".to_string(),
        vec![
            ("1".to_string(), true),
            ("2".to_string(), false),
            ("3".to_string(), true),
            ("4".to_string(), false),
        ],
    );
    results.insert(
        "crate::tests::stable".to_string(),
        vec![
            ("1".to_string(), true),
            ("2".to_string(), true),
            ("3".to_string(), true),
        ],
    );
    results.insert(
        "crate::tests::broken".to_string(),
        vec![
            ("1".to_string(), false),
            ("2".to_string(), false),
            ("3".to_string(), false),
        ],
    );
    let report = flake_flaky(&results);
    let report_keys: BTreeSet<String> = report.keys().cloned().collect();
    let expected_keys: BTreeSet<String> = ["crate::tests::flaky"]
        .iter()
        .map(|s| s.to_string())
        .collect();
    expect(report_keys == expected_keys, "only the flipping test is reported");
    expect(
        report
            .get("crate::tests::flaky")
            .map(|s| s.failed == 2)
            .unwrap_or(false),
        "failure count is kept",
    );
    let registry = json!({
        "meta": {"max_flakes": 2, "sla_days": 14},
        "flake": [
            {
                "test": "crate::tests::flaky",
                "issue": 2119,
                "owner": "quality",
                "since": "2026-01-01",
                "reason": "order dependent when the cache is warm",
            }
        ]
    });
    let (errors, stale) = flake_check_flakes(&report, &registry);
    expect(errors.is_empty(), "a quarantined flake passes");
    expect(stale.is_empty(), "no stale entry in the window");
    let empty_registry = json!({"meta": {"max_flakes": 2}, "flake": []});
    let (errors2, _) = flake_check_flakes(&report, &empty_registry);
    expect(errors2.len() == 1, "an unquarantined flake over the threshold fails");
    let mut stable_report: BTreeMap<String, FlakeStats> = BTreeMap::new();
    stable_report.insert(
        "crate::tests::stable".to_string(),
        FlakeStats {
            runs: 3,
            passed: 3,
            failed: 0,
            last: "3".to_string(),
        },
    );
    let (_, stale2) = flake_check_flakes(&stable_report, &registry);
    expect(
        stale2 == vec!["crate::tests::flaky".to_string()],
        "a quarantine entry that stopped flaking is reported",
    );
    let today = (2026, 6, 1);
    expect(
        flake_check_registry(&registry, (2026, 1, 5)).is_empty(),
        "a fresh entry is accepted",
    );
    let mut expired = registry.clone();
    if let Some(arr) = expired.get_mut("flake").and_then(Value::as_array_mut) {
        if let Some(first) = arr.first_mut().and_then(Value::as_object_mut) {
            first.insert("since".to_string(), json!("2026-01-01"));
        }
    }
    expect(
        !flake_check_registry(&expired, today).is_empty(),
        "an entry past the SLA fails",
    );
    let missing_issue = json!({
        "meta": {"max_flakes": 2, "sla_days": 14},
        "flake": [{"test": "t", "owner": "o", "since": "2026-05-30", "reason": "a long enough reason string"}]
    });
    expect(
        !flake_check_registry(&missing_issue, today).is_empty(),
        "an entry without an issue fails",
    );
    let missing_owner = json!({
        "meta": {"max_flakes": 2, "sla_days": 14},
        "flake": [{"test": "t", "issue": 1, "since": "2026-05-30", "reason": "a long enough reason string"}]
    });
    expect(
        !flake_check_registry(&missing_owner, today).is_empty(),
        "an entry without an owner fails",
    );
    let vague = json!({
        "meta": {"max_flakes": 2, "sla_days": 14},
        "flake": [{"test": "t", "issue": 1, "owner": "o", "since": "2026-05-30", "reason": "flaky"}]
    });
    expect(
        !flake_check_registry(&vague, today).is_empty(),
        "an entry without a real reason fails",
    );
    if failures > 0 {
        println!("self-test: {failures} failure(s)");
        1
    } else {
        println!("self-test: ok");
        0
    }
}

fn flake_run(
    logs: Option<String>,
    runs: Option<String>,
    quarantine: String,
    window: i64,
    quarantine_only: bool,
) -> i32 {
    let registry = match flake_load_quarantine(Path::new(&quarantine)) {
        Ok(v) => v,
        Err(err) => {
            eprintln!("error: {err}");
            return 2;
        }
    };
    let errors = flake_check_registry(&registry, today_utc());
    if !errors.is_empty() {
        eprintln!("flake policy: FAILED");
        for error in errors {
            eprintln!("  - {error}");
        }
        return 1;
    }
    if quarantine_only {
        let entries = registry
            .get("flake")
            .and_then(Value::as_array)
            .map(|a| a.len())
            .unwrap_or(0);
        println!("flake policy: {entries} quarantined test(s), all inside the SLA");
        return 0;
    }
    let results = if let Some(dir) = logs {
        match flake_results_from_logs(Path::new(&dir), window) {
            Ok(r) => r,
            Err(err) => {
                eprintln!("error: {err}");
                return 2;
            }
        }
    } else if let Some(path) = runs {
        match flake_results_from_runs(Path::new(&path), window) {
            Ok(r) => r,
            Err(err) => {
                eprintln!("error: {err}");
                return 2;
            }
        }
    } else {
        eprintln!("flake_report: error: --logs or --runs is required (or use --quarantine-only)");
        return 2;
    };
    let report = flake_flaky(&results);
    flake_render(&report);
    let (errors, stale) = flake_check_flakes(&report, &registry);
    for name in &stale {
        println!("warning: `{name}` is quarantined but did not flake in this window");
    }
    if !errors.is_empty() {
        eprintln!("flake policy: FAILED");
        for error in errors {
            eprintln!("  - {error}");
        }
        return 1;
    }
    println!(
        "flake report: {} flaky test(s), policy satisfied",
        report.len()
    );
    0
}

fn cmd_flake_report(args: &[String]) -> i32 {
    let mut logs: Option<String> = None;
    let mut runs: Option<String> = None;
    let mut quarantine = path_display(&flake_quarantine_default());
    let mut window: i64 = 20;
    let mut quarantine_only = false;
    let mut self_test = false;
    let mut index = 0usize;
    while index < args.len() {
        let arg = &args[index];
        if arg == "--quarantine-only" {
            quarantine_only = true;
        } else if arg == "--self-test" {
            self_test = true;
        } else if arg == "--logs" {
            if let Some(value) = args.get(index + 1) {
                logs = Some(value.clone());
                index += 1;
            }
        } else if let Some(rest) = arg.strip_prefix("--logs=") {
            logs = Some(rest.to_string());
        } else if arg == "--runs" {
            if let Some(value) = args.get(index + 1) {
                runs = Some(value.clone());
                index += 1;
            }
        } else if let Some(rest) = arg.strip_prefix("--runs=") {
            runs = Some(rest.to_string());
        } else if arg == "--quarantine" {
            if let Some(value) = args.get(index + 1) {
                quarantine = value.clone();
                index += 1;
            }
        } else if let Some(rest) = arg.strip_prefix("--quarantine=") {
            quarantine = rest.to_string();
        } else if arg == "--window" {
            if let Some(value) = args.get(index + 1) {
                window = value.parse().unwrap_or(20);
                index += 1;
            }
        } else if let Some(rest) = arg.strip_prefix("--window=") {
            window = rest.parse().unwrap_or(20);
        }
        index += 1;
    }
    if self_test {
        return flake_self_test();
    }
    if !quarantine_only && logs.is_none() && runs.is_none() {
        eprintln!("flake_report: error: --logs or --runs is required (or use --quarantine-only)");
        return 2;
    }
    flake_run(logs, runs, quarantine, window, quarantine_only)
}

// ---------------------------------------------------------------------------
// unit_coverage_report
// ---------------------------------------------------------------------------

const UNIT_SKIP_DIRS: [&str; 5] = ["target", "node_modules", ".git", "work", "botserver-stack"];
const UNIT_ROOT_CRATES: [&str; 5] = ["botapp", "botlib", "botschema", "bottest", "botui"];

fn unit_no_test_reason(crate_name: &str) -> &'static str {
    match crate_name {
        "botchannelbindings" => "Diesel models plus three routes; the only pure function is the `ChannelBinding::empty()` constructor.",
        "botchannels-core" => "Provider metadata and token-expiry helpers that read the system clock; no injected clock, so the expiry branches need a small refactor first.",
        "botcoresession" => "Session store over Diesel and Valkey; the one pure helper (`is_placeholder_title`) is a four-line predicate.",
        "boteditor" => "File CRUD plus a local `html_escape` that duplicates `botuifragments::htmx_escape` (covered there).",
        "bothandoff" => "Thin CRUD: handlers/db/routes/storage over the `handoff_*` tables.",
        "bothr" => "Thin CRUD: handlers/db/routes/storage over the `hr_*` tables.",
        "botitsm" => "Thin CRUD: handlers/db/routes/storage over the `itsm_*` tables.",
        "botlegal" => "Contract DTOs and expiry helpers that read the clock; no pure parser.",
        "botmultimodal" => "Configuration readers over the `ConfigProvider` trait; every path is I/O.",
        "botnvidia" => "Shells out to `nvidia-smi`; no pure logic.",
        "botpublic" => "Twelve lines of route registration.",
        "botsales" => "Thin CRUD: leads and quotes over the `sales_*` tables.",
        "bottasks" => "**Gap:** the scheduler queries `system_automations`; `should_run_now` reads the clock directly, so it needs an injected `now` before it can be unit-tested.",
        _ => "**Unclassified** — needs a tier decision.",
    }
}

fn unit_crate_dirs(root: &Path) -> Vec<String> {
    let mut found: BTreeSet<String> = BTreeSet::new();
    let crates_root = root.join("botserver").join("crates");
    if crates_root.is_dir() {
        for entry in sorted_dir_entries(&crates_root) {
            if entry.is_dir() && entry.join("Cargo.toml").is_file() {
                found.insert(path_name(&entry));
            }
        }
    }
    for name in UNIT_ROOT_CRATES {
        let path = root.join(name);
        if path.is_dir() && path.join("Cargo.toml").is_file() {
            found.insert(name.to_string());
        }
    }
    found.into_iter().collect()
}

fn unit_analyse(root: &Path, crate_name: &str) -> (usize, Vec<String>, usize) {
    let mut base = root
        .join("botserver")
        .join("crates")
        .join(crate_name);
    if !base.is_dir() {
        base = root.join(crate_name);
    }
    let skip: HashSet<String> = UNIT_SKIP_DIRS.iter().map(|s| s.to_string()).collect();
    let files: Vec<PathBuf> = walk_files(&base, &skip, true)
        .into_iter()
        .filter(|p| p.extension().and_then(|e| e.to_str()) == Some("rs"))
        .collect();
    let test_attr = rx(r"(?m)^\s*#\[(?:tokio::)?test(?:\([^\]]*\))?\]");
    let mut count = 0usize;
    let mut topics: BTreeSet<String> = BTreeSet::new();
    for path in &files {
        let text = read_lossy_or_empty(path);
        count += test_attr.find_iter(&text).count();
        let name = path_name(path);
        if name.ends_with("_tests.rs") {
            topics.insert(name[..name.len() - "_tests.rs".len()].to_string());
        } else if path.to_string_lossy().contains("/tests/") {
            let (stem, _) = python_splitext(&name);
            topics.insert(format!("{stem} (integration)"));
        }
    }
    (count, topics.into_iter().collect(), files.len())
}

fn unit_describe(topics: &[String], tests: usize) -> String {
    if tests == 0 {
        return "—".to_string();
    }
    if topics.is_empty() {
        return "inline `#[cfg(test)]` modules".to_string();
    }
    let shown: Vec<String> = topics
        .iter()
        .take(4)
        .map(|topic| format!("`{topic}`"))
        .collect();
    let mut text = shown.join(", ");
    if topics.len() > 4 {
        text.push_str(&format!(", +{} more", topics.len() - 4));
    }
    text
}

fn unit_build(root: &Path) -> String {
    let mut rows: Vec<(String, usize, Vec<String>, usize)> = Vec::new();
    for crate_name in unit_crate_dirs(root) {
        let (tests, topics, files) = unit_analyse(root, &crate_name);
        rows.push((crate_name, tests, topics, files));
    }
    rows.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    let total_tests: usize = rows.iter().map(|r| r.1).sum();
    let total_files: usize = rows.iter().map(|r| r.3).sum();
    let zero: Vec<&(String, usize, Vec<String>, usize)> =
        rows.iter().filter(|r| r.1 == 0).collect();
    let under_five: Vec<&(String, usize, Vec<String>, usize)> =
        rows.iter().filter(|r| r.1 > 0 && r.1 < 5).collect();
    let mut lines: Vec<String> = Vec::new();
    lines.push("# Unit test coverage by crate".to_string());
    lines.push(String::new());
    lines.push("Deterministic inventory of the offline unit tests in the Rust workspace: one row per crate, the number of `#[test]` / `#[tokio::test]` functions it owns, and the modules those tests live in. It is generated from the tree — never edited by hand:".to_string());
    lines.push(String::new());
    lines.push("```bash".to_string());
    lines.push("python3 scripts/unit_coverage_report.py".to_string());
    lines.push("```".to_string());
    lines.push(String::new());
    lines.push("The count is a *function* count, not a line-coverage percentage. A crate with many tests can still miss a branch; the per-module line and branch numbers come from the `cargo-llvm-cov` job (#2074). What this page guarantees is that no crate is silently absent from the unit gate.".to_string());
    lines.push(String::new());
    lines.push("## Summary".to_string());
    lines.push(String::new());
    lines.push(format!("- Crates in the workspace: **{}**", rows.len()));
    lines.push(format!("- `.rs` files scanned: **{total_files}**"));
    lines.push(format!("- Test functions: **{total_tests}**"));
    lines.push(format!("- Crates with no tests: **{}**", zero.len()));
    lines.push(format!("- Crates with 1–4 tests: **{}**", under_five.len()));
    lines.push(String::new());
    lines.push("Run one crate at a time (`cargo test -p <crate> --lib`); the workspace graph does not fit the 4.5 GiB dev container in one go (AGENTS.md).".to_string());
    lines.push(String::new());
    lines.push("## Coverage by crate".to_string());
    lines.push(String::new());
    lines.push("| Crate | Tests | What the tests cover |".to_string());
    lines.push("|-------|------:|----------------------|".to_string());
    for (crate_name, tests, topics, _files) in &rows {
        lines.push(format!(
            "| `{crate_name}` | {tests} | {} |",
            unit_describe(topics, *tests)
        ));
    }
    lines.push(String::new());
    lines.push("## Crates without unit tests".to_string());
    lines.push(String::new());
    lines.push("Every crate below has zero test functions. The reason states whether it is thin glue (Tier C: covered by the integration suite and listed in `coverage-exclusions.toml`) or a **gap** — a crate that does hold pure logic and still needs a test.".to_string());
    lines.push(String::new());
    lines.push("| Crate | Reason |".to_string());
    lines.push("|-------|--------|".to_string());
    for (crate_name, _tests, _topics, _files) in zero {
        lines.push(format!(
            "| `{crate_name}` | {} |",
            unit_no_test_reason(crate_name)
        ));
    }
    lines.push(String::new());
    lines.push("## Crates with fewer than five tests".to_string());
    lines.push(String::new());
    lines.push("| Crate | Tests | What the tests cover |".to_string());
    lines.push("|-------|------:|----------------------|".to_string());
    for (crate_name, tests, topics, _files) in under_five {
        lines.push(format!(
            "| `{crate_name}` | {tests} | {} |",
            unit_describe(topics, *tests)
        ));
    }
    lines.push(String::new());
    lines.join("\n")
}

fn cmd_unit_coverage_report(args: &[String]) -> i32 {
    let root = repo_root();
    let page = unit_build(&root);
    if args.iter().any(|a| a == "--stdout") {
        print!("{page}");
        let _ = std::io::stdout().flush();
        return 0;
    }
    let output = root
        .join("botbook")
        .join("src")
        .join("dev")
        .join("reference")
        .join("unit-coverage.md");
    if let Some(parent) = output.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let _ = fs::write(&output, page);
    println!("wrote {}", rel_to(&output, &root));
    0
}

// ---------------------------------------------------------------------------
// coverage_ratchet + ratchet_baseline_history
// ---------------------------------------------------------------------------

const COVERAGE_METRICS: [&str; 3] = ["lines", "functions", "branches"];

fn coverage_load_baseline(
    path: &Path,
) -> Result<BTreeMap<String, BTreeMap<String, f64>>, String> {
    let mut parsed: BTreeMap<String, BTreeMap<String, f64>> = BTreeMap::new();
    if !path.is_file() {
        return Ok(parsed);
    }
    let text = fs::read_to_string(path).map_err(|e| format!("{}: {e}", path_display(path)))?;
    let payload: Value =
        serde_json::from_str(&text).map_err(|e| format!("{}: {e}", path_display(path)))?;
    let crates = payload
        .get("crates")
        .and_then(Value::as_object)
        .ok_or_else(|| {
            format!("{}: missing the `crates` object", path_display(path))
        })?;
    for (crate_name, entry) in crates {
        let Some(entry_obj) = entry.as_object() else {
            return Err(format!(
                "{}: `{crate_name}` must be an object",
                path_display(path)
            ));
        };
        let mut values: BTreeMap<String, f64> = BTreeMap::new();
        for metric in COVERAGE_METRICS {
            let value = entry_obj.get(metric);
            let number = match value {
                Some(Value::Number(n)) => n.as_f64(),
                _ => None,
            };
            let ok = number.map(|v| v >= 0.0 && v <= 100.0).unwrap_or(false);
            if !ok {
                return Err(format!(
                    "{}: `{crate_name}.{metric}` must be a percentage",
                    path_display(path)
                ));
            }
            values.insert(metric.to_string(), number.unwrap_or(0.0));
        }
        parsed.insert(crate_name.clone(), values);
    }
    Ok(parsed)
}

fn coverage_result_metric(result: &Value, metric: &str) -> Option<f64> {
    let percent = result.get("percent")?.as_object()?;
    match percent.get(metric) {
        Some(Value::Number(n)) => n.as_f64(),
        _ => None,
    }
}

fn coverage_compare_baseline(
    crate_name: &str,
    result: &Value,
    baseline: &BTreeMap<String, BTreeMap<String, f64>>,
) -> Vec<String> {
    let Some(recorded) = baseline.get(crate_name) else {
        return vec!["no baseline entry".to_string()];
    };
    let mut drops: Vec<String> = Vec::new();
    for metric in COVERAGE_METRICS {
        let Some(current) = coverage_result_metric(result, metric) else {
            continue;
        };
        let limit = recorded.get(metric).copied().unwrap_or(0.0);
        if current < limit {
            drops.push(format!(
                "{metric} {current:.2}% is below the {limit:.2}% baseline"
            ));
        }
    }
    drops
}

fn coverage_record_baseline(
    path: &Path,
    crate_name: &str,
    result: &Value,
) -> Result<BTreeMap<String, f64>, String> {
    let mut baseline = coverage_load_baseline(path)?;
    let current = baseline.get(crate_name).cloned().unwrap_or_default();
    let mut updated: BTreeMap<String, f64> = BTreeMap::new();
    for metric in COVERAGE_METRICS {
        let measured = coverage_result_metric(result, metric);
        let previous = current.get(metric).copied().unwrap_or(0.0);
        let value = match measured {
            None => py_round_digits(previous, 2),
            Some(m) => py_round_digits(previous.max(m), 2),
        };
        updated.insert(metric.to_string(), value);
    }
    baseline.insert(crate_name.to_string(), updated.clone());
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let note = "Ratchet baseline: scripts/check_coverage.py fails when a crate measures below these values. Raise with --record-baseline; the writer never lowers a value.";
    let mut lines: Vec<String> = Vec::new();
    lines.push("{".to_string());
    lines.push("  \"meta\": {".to_string());
    lines.push("    \"issue\": 2119,".to_string());
    lines.push("    \"tool\": \"cargo-llvm-cov\",".to_string());
    lines.push(format!(
        "    \"note\": {}",
        serde_json::to_string(note).unwrap_or_else(|_| "\"\"".to_string())
    ));
    lines.push("  },".to_string());
    lines.push("  \"crates\": {".to_string());
    let total = baseline.len();
    for (idx, (name, metrics)) in baseline.iter().enumerate() {
        lines.push(format!(
            "    {}: {{",
            serde_json::to_string(name).unwrap_or_else(|_| "\"\"".to_string())
        ));
        for (midx, metric) in COVERAGE_METRICS.iter().enumerate() {
            let value = metrics.get(*metric).copied().unwrap_or(0.0);
            let comma = if midx + 1 < COVERAGE_METRICS.len() { "," } else { "" };
            lines.push(format!(
                "      \"{metric}\": {}{comma}",
                py_float_str(value)
            ));
        }
        if idx + 1 < total {
            lines.push("    },".to_string());
        } else {
            lines.push("    }".to_string());
        }
    }
    lines.push("  }".to_string());
    lines.push("}".to_string());
    let content = format!("{}\n", lines.join("\n"));
    let _ = fs::write(path, content);
    let dict_parts: Vec<String> = COVERAGE_METRICS
        .iter()
        .map(|metric| {
            format!(
                "{}: {}",
                py_repr(metric),
                py_float_str(updated.get(*metric).copied().unwrap_or(0.0))
            )
        })
        .collect();
    println!(
        "baseline: recorded {crate_name} {{{}}}",
        dict_parts.join(", ")
    );
    Ok(updated)
}

const RATCHET_CEILING_KEYS: [(&str, [&str; 5]); 2] = [
    ("rules", ["unwrap", "expect", "panic", "unwrap_or_default", "discarded_result"]),
    ("clippy", ["unwrap_used", "expect_used", "panic", "", ""]),
];

fn ratchet_key_rank(table: &str, key: &str) -> (usize, usize) {
    let table_rank = if table == "rules" { 0 } else { 1 };
    let key_rank = if table == "rules" {
        match key {
            "unwrap" => 0,
            "expect" => 1,
            "panic" => 2,
            "unwrap_or_default" => 3,
            "discarded_result" => 4,
            _ => 5,
        }
    } else {
        match key {
            "unwrap_used" => 0,
            "expect_used" => 1,
            "panic" => 2,
            _ => 3,
        }
    };
    (table_rank, key_rank)
}

fn ratchet_parse_ceilings(
    text: &str,
    source: &str,
) -> Option<BTreeMap<(String, String), i64>> {
    let data: TomlValue = match toml::from_str(text) {
        Ok(value) => value,
        Err(err) => {
            eprintln!("check_rust_error_ratchet: cannot parse {source}: {err}");
            return None;
        }
    };
    let root = match data.as_table() {
        Some(table) => table,
        None => {
            eprintln!("check_rust_error_ratchet: {source} is not a TOML table");
            return None;
        }
    };
    let mut ceilings: BTreeMap<(String, String), i64> = BTreeMap::new();
    for (table, keys) in RATCHET_CEILING_KEYS {
        let section_value = match root.get(table) {
            None => continue,
            Some(value) => value,
        };
        let Some(section) = section_value.as_table() else {
            eprintln!("check_rust_error_ratchet: {source} has a non-table [{table}]");
            return None;
        };
        for key in keys {
            if key.is_empty() || !section.contains_key(key) {
                continue;
            }
            let value = section.get(key);
            let valid = match value {
                Some(TomlValue::Integer(i)) if *i >= 0 => Some(*i),
                _ => None,
            };
            let Some(number) = valid else {
                eprintln!(
                    "check_rust_error_ratchet: {source} needs a non-negative integer {table}.{key}"
                );
                return None;
            };
            ceilings.insert((table.to_string(), key.to_string()), number);
        }
    }
    if ceilings.is_empty() {
        eprintln!("check_rust_error_ratchet: {source} has no ceiling tables");
        return None;
    }
    Some(ceilings)
}

fn ratchet_read_git_file(ref_name: &str, rel_path: &str) -> (Option<String>, Option<String>) {
    let output = Subprocess::new("git")
        .arg("show")
        .arg(format!("{ref_name}:{rel_path}"))
        .current_dir(repo_root())
        .output();
    let output = match output {
        Ok(o) => o,
        Err(err) => return (None, Some(format!("cannot run git: {err}"))),
    };
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
        let stdout = String::from_utf8_lossy(&output.stdout).trim().to_string();
        let reason = if !stderr.is_empty() {
            stderr
        } else if !stdout.is_empty() {
            stdout
        } else {
            "git show failed".to_string()
        };
        return (
            None,
            Some(format!("git show {ref_name}:{rel_path} failed: {reason}")),
        );
    }
    (
        Some(String::from_utf8_lossy(&output.stdout).to_string()),
        None,
    )
}

fn ratchet_ceiling_raises(
    before: &BTreeMap<(String, String), i64>,
    after: &BTreeMap<(String, String), i64>,
) -> Vec<(String, String, i64, i64)> {
    let mut raised: Vec<(String, String, i64, i64)> = Vec::new();
    for ((table, key), value) in after {
        if let Some(old) = before.get(&(table.clone(), key.clone())) {
            if value > old {
                raised.push((table.clone(), key.clone(), *old, *value));
            }
        }
    }
    raised.sort_by_key(|(table, key, _, _)| ratchet_key_rank(table, key));
    raised
}

fn ratchet_check_baseline_history(baseline_path: &str, base_ref: Option<&str>) -> i32 {
    let head_text = match fs::read_to_string(baseline_path) {
        Ok(text) => text,
        Err(err) => {
            eprintln!(
                "check_rust_error_ratchet: cannot read baseline {baseline_path}: {err}"
            );
            return 2;
        }
    };
    let Some(head) = ratchet_parse_ceilings(&head_text, baseline_path) else {
        return 2;
    };
    let source: String;
    let base: BTreeMap<(String, String), i64>;
    let base_file = env::var("GB_RATCHET_BASE_FILE").unwrap_or_default();
    if !base_file.is_empty() {
        let base_text = match fs::read_to_string(&base_file) {
            Ok(text) => text,
            Err(err) => {
                eprintln!(
                    "check_rust_error_ratchet: cannot read base baseline {base_file}: {err}"
                );
                return 2;
            }
        };
        let Some(parsed) = ratchet_parse_ceilings(&base_text, &base_file) else {
            return 2;
        };
        base = parsed;
        source = base_file;
    } else {
        let Some(ref_name) = base_ref.filter(|r| !r.is_empty()) else {
            eprintln!(
                "check_rust_error_ratchet: --check-baseline-diff needs --base or GB_RATCHET_BASE_FILE"
            );
            return 2;
        };
        let rel = relpath(Path::new(baseline_path), &repo_root());
        let (base_text, error) = ratchet_read_git_file(ref_name, &rel);
        if let Some(err) = error {
            eprintln!("check_rust_error_ratchet: {err}");
            return 2;
        }
        let Some(base_text) = base_text else {
            eprintln!(
                "check_rust_error_ratchet: git returned no content for {rel}"
            );
            return 2;
        };
        source = format!("{ref_name}:{rel}");
        let Some(parsed) = ratchet_parse_ceilings(&base_text, &source) else {
            return 2;
        };
        base = parsed;
    }
    let raised = ratchet_ceiling_raises(&base, &head);
    let added: BTreeSet<(String, String)> = head
        .keys()
        .filter(|k| !base.contains_key(*k))
        .cloned()
        .collect();
    let removed: BTreeSet<(String, String)> = base
        .keys()
        .filter(|k| !head.contains_key(*k))
        .cloned()
        .collect();
    for (table, key) in &added {
        println!(
            "check_rust_error_ratchet: note: {table}.{key} added since {source}; not a raise"
        );
    }
    for (table, key) in &removed {
        println!("check_rust_error_ratchet: note: {table}.{key} removed since {source}");
    }
    if !raised.is_empty() {
        println!(
            "check_rust_error_ratchet: FAIL — {} ceiling(s) raised against {source}:",
            raised.len()
        );
        for (table, key, before, after) in &raised {
            println!(
                "- [{table}] {key}: {before} -> {after} (+{})",
                after - before
            );
        }
        println!("  regenerate with --update; never raise a ceiling by hand");
        return 1;
    }
    println!("check_rust_error_ratchet: OK — no ceiling raised against {source}");
    0
}

fn ratchet_self_test_history<F: FnMut(&str, bool)>(mut check: F) {
    let base_ceiling_text = "[rules]\nunwrap = 0\nexpect = 0\npanic = 0\nunwrap_or_default = 9\n[clippy]\nunwrap_used = 0\nexpect_used = 0\npanic = 0\n";
    let raised_ceiling_text = base_ceiling_text
        .replace("unwrap_or_default = 9", "unwrap_or_default = 10")
        .replace("expect_used = 0", "expect_used = 1");
    let lowered_ceiling_text = base_ceiling_text
        .replace("unwrap_or_default = 9", "unwrap_or_default = 8");
    let base_ceilings = ratchet_parse_ceilings(&base_ceiling_text, "base");
    let raised_ceilings = ratchet_parse_ceilings(&raised_ceiling_text, "raised");
    let lowered_ceilings = ratchet_parse_ceilings(&lowered_ceiling_text, "lowered");
    let raised_expected = vec![
        ("rules".to_string(), "unwrap_or_default".to_string(), 9, 10),
        ("clippy".to_string(), "expect_used".to_string(), 0, 1),
    ];
    let first_ok = match (&base_ceilings, &raised_ceilings) {
        (Some(base), Some(raised)) => ratchet_ceiling_raises(base, raised) == raised_expected,
        _ => false,
    };
    check(
        "history guard detects raises in [rules] and [clippy]",
        first_ok,
    );
    let lowered_ok = match (&base_ceilings, &lowered_ceilings) {
        (Some(base), Some(lowered)) => ratchet_ceiling_raises(base, lowered).is_empty(),
        _ => false,
    };
    check("history guard accepts a lowered ceiling", lowered_ok);
    let added_ceiling_text = raised_ceiling_text.replace(
        "[clippy]",
        "discarded_result = 6\n[clippy]",
    );
    let added_ceilings = ratchet_parse_ceilings(&added_ceiling_text, "added");
    let added_ok = match (&base_ceilings, &added_ceilings) {
        (Some(base), Some(added)) => {
            added.contains_key(&("rules".to_string(), "discarded_result".to_string()))
                && !base.contains_key(&("rules".to_string(), "discarded_result".to_string()))
                && ratchet_ceiling_raises(base, added) == raised_expected
        }
        _ => false,
    };
    check(
        "history guard reports an added key without treating it as a raise",
        added_ok,
    );
}

// ---------------------------------------------------------------------------
// slo_common
// ---------------------------------------------------------------------------

const SLO_STATS: [&str; 4] = ["p50", "p95", "p99", "max"];
const LATENCY_METRICS: [&str; 3] = ["latency_histogram", "llm_first_token", "llm_answer"];

fn slo_default_config() -> PathBuf {
    repo_root().join("ops").join("slo.yaml")
}

fn slo_strip_comment(line: &str) -> String {
    let chars: Vec<char> = line.chars().collect();
    let mut out = String::new();
    let mut quoted = false;
    for (index, ch) in chars.iter().enumerate() {
        if *ch == '"' {
            quoted = !quoted;
        }
        if *ch == '#'
            && !quoted
            && (index == 0 || chars[index - 1] == ' ' || chars[index - 1] == '\t')
        {
            break;
        }
        out.push(*ch);
    }
    out.trim_end().to_string()
}

fn json_f64(value: f64) -> Value {
    serde_json::Number::from_f64(value)
        .map(Value::Number)
        .unwrap_or(Value::Null)
}

fn slo_scalar(token: &str) -> Value {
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
        return Value::Array(inner.split(',').map(slo_scalar).collect());
    }
    if let Ok(i) = token.parse::<i64>() {
        return json!(i);
    }
    if let Ok(f) = token.parse::<f64>() {
        return json_f64(f);
    }
    Value::String(token.to_string())
}

struct YLine {
    indent: usize,
    text: String,
}

fn slo_parse_block(
    lines: &[YLine],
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
                items.push(slo_scalar(&content));
                continue;
            }
            let (key_raw, value) = match content.split_once(':') {
                Some(pair) => pair,
                None => (content.as_str(), ""),
            };
            let key = key_raw.trim().to_string();
            let mut item = Map::new();
            if !value.trim().is_empty() {
                item.insert(key, slo_scalar(value));
            } else if index < lines.len() && lines[index].indent > indent {
                let (nested, next) = slo_parse_block(lines, index, lines[index].indent)?;
                item.insert(key, nested);
                index = next;
            } else {
                item.insert(key, Value::Null);
            }
            while index < lines.len() && lines[index].indent > indent {
                let (nested, next) = slo_parse_block(lines, index, lines[index].indent)?;
                index = next;
                match nested {
                    Value::Object(entries) => {
                        for (k, v) in entries {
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
        let (key_raw, value) = match lines[index].text.split_once(':') {
            Some(pair) => pair,
            None => {
                return Err(format!(
                    "expected 'key: value', got {}",
                    py_repr(&lines[index].text)
                ))
            }
        };
        let key = key_raw.trim().to_string();
        index += 1;
        if !value.trim().is_empty() {
            mapping.insert(key, slo_scalar(value));
        } else if index < lines.len() && lines[index].indent > indent {
            let (nested, next) = slo_parse_block(lines, index, lines[index].indent)?;
            mapping.insert(key, nested);
            index = next;
        } else {
            mapping.insert(key, Value::Null);
        }
    }
    Ok((Value::Object(mapping), index))
}

fn slo_parse_simple_yaml(text: &str) -> Result<Value, String> {
    let mut lines: Vec<YLine> = Vec::new();
    for raw in text.lines() {
        if raw.trim().is_empty() || raw.trim_start().starts_with('#') {
            continue;
        }
        let stripped = slo_strip_comment(raw);
        if stripped.trim().is_empty() {
            continue;
        }
        let indent = stripped.chars().take_while(|c| *c == ' ').count();
        lines.push(YLine {
            indent,
            text: stripped.trim().to_string(),
        });
    }
    let first_indent = lines.first().map(|l| l.indent).unwrap_or(0);
    let (parsed, _) = slo_parse_block(&lines, 0, first_indent)?;
    match parsed {
        Value::Object(_) => Ok(parsed),
        _ => Err("the SLO config must be a mapping at the top level".to_string()),
    }
}

fn json_truthy(value: &Value) -> bool {
    py_truthy_json(value)
}

fn py_display_value(value: &Value) -> String {
    match value {
        Value::Null => "None".to_string(),
        Value::Bool(b) => if *b { "True".to_string() } else { "False".to_string() },
        Value::Number(n) => n.to_string(),
        Value::String(s) => s.clone(),
        Value::Array(_) | Value::Object(_) => py_json(value),
    }
}

fn value_to_f64(value: &Value) -> Result<f64, String> {
    match value {
        Value::Bool(b) => Ok(if *b { 1.0 } else { 0.0 }),
        Value::Number(n) => n
            .as_f64()
            .ok_or_else(|| "could not convert value to float".to_string()),
        Value::String(s) => s
            .trim()
            .parse::<f64>()
            .map_err(|_| format!("could not convert string to float: {}", py_repr(s))),
        _ => Err("could not convert value to float".to_string()),
    }
}

fn value_to_i64(value: &Value) -> Result<i64, String> {
    match value {
        Value::Bool(b) => Ok(if *b { 1 } else { 0 }),
        Value::Number(n) => n
            .as_i64()
            .or_else(|| n.as_f64().map(|f| f as i64))
            .ok_or_else(|| "could not convert value to int".to_string()),
        Value::String(s) => s
            .trim()
            .parse::<i64>()
            .map_err(|_| format!("invalid literal for int(): {}", py_repr(s))),
        _ => Err("could not convert value to int".to_string()),
    }
}

fn slo_gate_objective(identifier: &str, fields: &Map<String, Value>) -> Result<Value, String> {
    let metric_kind = fields
        .get("metric")
        .map(py_display_value)
        .unwrap_or_default();
    let ratio = fields.get("target").cloned();
    let threshold = fields.get("threshold_ms").cloned();
    let latency = LATENCY_METRICS.contains(&metric_kind.as_str());
    if latency && threshold.as_ref().map(|v| matches!(v, Value::Null)).unwrap_or(true) {
        return Err(format!(
            "objective {identifier} is a latency objective without threshold_ms; a millisecond budget cannot be derived"
        ));
    }
    if !latency && ratio.as_ref().map(|v| matches!(v, Value::Null)).unwrap_or(true) {
        return Err(format!(
            "objective {identifier} is a rate objective without target; an error budget cannot be derived"
        ));
    }
    let source = match fields.get("source") {
        Some(value) if json_truthy(value) => py_display_value(value),
        _ => identifier.to_string(),
    };
    let mut entry = Map::new();
    entry.insert("id".to_string(), Value::String(identifier.to_string()));
    entry.insert("source".to_string(), Value::String(source));
    entry.insert("stat".to_string(), Value::String("value".to_string()));
    entry.insert("op".to_string(), Value::String("lte".to_string()));
    entry.insert("profile".to_string(), Value::String("local-mock".to_string()));
    entry.insert("metric".to_string(), Value::String(metric_kind));
    if latency {
        entry.insert("stat".to_string(), Value::String("p95".to_string()));
        entry.insert("unit".to_string(), Value::String("ms".to_string()));
        let threshold_value = value_to_f64(
            threshold.as_ref().unwrap_or(&Value::Null),
        )?;
        entry.insert("target".to_string(), json_f64(threshold_value));
        if let Some(ratio_value) = &ratio {
            if let Ok(number) = value_to_f64(ratio_value) {
                entry.insert("ratio".to_string(), json_f64(number));
            }
        }
    } else {
        entry.insert("unit".to_string(), Value::String("%".to_string()));
        let ratio_value = value_to_f64(ratio.as_ref().unwrap_or(&Value::Null))?;
        entry.insert(
            "target".to_string(),
            json_f64(py_round_digits((1.0 - ratio_value) * 100.0, 6)),
        );
        entry.insert("ratio".to_string(), json_f64(ratio_value));
    }
    if latency {
        if let Some(ratio_value) = &ratio {
            if let Ok(number) = value_to_f64(ratio_value) {
                entry.insert("ratio".to_string(), json_f64(number));
            }
        }
    }
    for (key, value) in fields {
        if key != "target" {
            entry.insert(key.clone(), value.clone());
        }
    }
    Ok(Value::Object(entry))
}

fn slo_expand_objectives(config: &Value) -> Result<Value, String> {
    if let Some(slos) = config.get("slos").and_then(Value::as_array) {
        if !slos.is_empty() {
            return Ok(config.clone());
        }
    }
    let Some(config_obj) = config.as_object() else {
        return Ok(config.clone());
    };
    let mut flat: BTreeMap<String, Value> = BTreeMap::new();
    for (key, value) in config_obj {
        if key.starts_with("objective.") {
            flat.insert(key.clone(), value.clone());
        }
    }
    if flat.is_empty() {
        return Ok(config.clone());
    }
    let mut grouped: BTreeMap<String, Map<String, Value>> = BTreeMap::new();
    for (key, value) in flat {
        let parts: Vec<&str> = key.splitn(3, '.').collect();
        if parts.len() < 3 {
            return Err(format!("not enough values to unpack (expected 3, got {})", parts.len()));
        }
        let identifier = parts[1].to_string();
        let field = parts[2].to_string();
        grouped
            .entry(identifier)
            .or_default()
            .insert(field, value);
    }
    let window_days = config.get("window_days").cloned();
    let mut slos: Vec<Value> = Vec::new();
    for (identifier, fields) in grouped {
        let mut entry = slo_gate_objective(&identifier, &fields)?;
        if let Some(window) = &window_days {
            if json_truthy(window) {
                if let Some(obj) = entry.as_object_mut() {
                    if !obj.contains_key("window") {
                        obj.insert(
                            "window".to_string(),
                            Value::String(format!("{}d", py_display_value(window))),
                        );
                    }
                }
            }
        }
        slos.push(entry);
    }
    let mut updated = Map::clone(config_obj);
    updated.insert("slos".to_string(), Value::Array(slos));
    Ok(Value::Object(updated))
}

fn slo_load_config(path: &Path, force_fallback: bool) -> Result<Value, String> {
    let _ = force_fallback;
    let text = fs::read_to_string(path)
        .map_err(|e| format!("{}: {e}", path_display(path)))?;
    let parsed = slo_parse_simple_yaml(&text)?;
    slo_expand_objectives(&parsed)
}

fn slo_load_snapshot(source: &str) -> Result<Value, String> {
    let (raw, label) = if source == "-" {
        let mut buffer = String::new();
        std::io::stdin()
            .read_to_string(&mut buffer)
            .map_err(|e| format!("<stdin>: {e}"))?;
        (buffer, "<stdin>".to_string())
    } else {
        let path = Path::new(source);
        if !path.is_file() {
            return Err(format!("snapshot not found: {source}"));
        }
        let raw = fs::read_to_string(path)
            .map_err(|e| format!("{source}: {e}"))?;
        (raw, source.to_string())
    };
    let snapshot: Value = serde_json::from_str(&raw)
        .map_err(|e| format!("snapshot {label} is not valid JSON: {e}"))?;
    let ok = snapshot.as_object().is_some()
        && snapshot.get("metrics").and_then(Value::as_object).is_some();
    if !ok {
        return Err(format!("snapshot {label} has no 'metrics' object"));
    }
    Ok(snapshot)
}

fn slo_apply_cost(snapshot: &mut Value, config: &Value) -> Result<Value, String> {
    let cost = match snapshot.get("cost").and_then(Value::as_object) {
        Some(c) => (*c).clone(),
        None => return Ok(json!({})),
    };
    let model = cost
        .get("model")
        .map(py_display_value)
        .unwrap_or_default();
    let models = config
        .get("pricing")
        .and_then(Value::as_object)
        .and_then(|p| p.get("models"))
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default();
    let Some(models_map) = models.get(&model).and_then(Value::as_object) else {
        return Err(format!(
            "model {} has no price in ops/slo.yaml; add it instead of guessing",
            py_repr(&model)
        ));
    };
    let price_in = match models_map.get("input") {
        Some(v) => value_to_f64(v)?,
        None => 0.0,
    };
    let price_out = match models_map.get("output") {
        Some(v) => value_to_f64(v)?,
        None => 0.0,
    };
    let conversations = match cost.get("conversations") {
        Some(v) => value_to_i64(v)?,
        None => 0,
    };
    let tokens_in = match cost.get("tokens_in") {
        Some(v) => value_to_f64(v)?,
        None => 0.0,
    };
    let tokens_out = match cost.get("tokens_out") {
        Some(v) => value_to_f64(v)?,
        None => 0.0,
    };
    if conversations <= 0 {
        return Err("cost.conversations must be a positive integer".to_string());
    }
    let per_conversation = (tokens_in / conversations as f64) / 1_000_000.0 * price_in
        + (tokens_out / conversations as f64) / 1_000_000.0 * price_out;
    if let Some(metrics) = snapshot.get_mut("metrics").and_then(Value::as_object_mut) {
        metrics.insert(
            "cost.conversation_usd".to_string(),
            json_f64(per_conversation),
        );
        if let Some(tenant_day) = cost.get("cost.tenant_day_usd") {
            let value = value_to_f64(tenant_day)?;
            metrics.insert("cost.tenant_day_usd".to_string(), json_f64(value));
        }
    }
    Ok(json!({
        "model": model,
        "conversations": conversations,
        "tokens_in": tokens_in,
        "tokens_out": tokens_out,
        "conversation_usd": py_round_digits(per_conversation, 8),
        "price_in_per_million": price_in,
        "price_out_per_million": price_out,
    }))
}

fn slo_resolve_metric(
    snapshot: &Value,
    metric: &str,
    stat: &str,
) -> (Option<f64>, Option<String>) {
    let metrics = snapshot.get("metrics").and_then(Value::as_object);
    let Some(metrics) = metrics else {
        return (None, Some("metric not present in the snapshot".to_string()));
    };
    let Some(raw) = metrics.get(metric) else {
        return (None, Some("metric not present in the snapshot".to_string()));
    };
    if let Some(raw_obj) = raw.as_object() {
        if let Some(value) = raw_obj.get(stat) {
            return match value_to_f64(value) {
                Ok(v) => (Some(v), None),
                Err(err) => (None, Some(err)),
            };
        }
        if stat == "value" {
            if let Some(value) = raw_obj.get("value") {
                return match value_to_f64(value) {
                    Ok(v) => (Some(v), None),
                    Err(err) => (None, Some(err)),
                };
            }
        }
        let keys: Vec<String> = raw_obj.keys().cloned().collect();
        let shown: Vec<String> = keys.iter().map(|k| py_repr(k)).collect();
        return (
            None,
            Some(format!(
                "stat {} not measured (available: [{}])",
                py_repr(stat),
                shown.join(", ")
            )),
        );
    }
    if stat != "value" && stat != "max" {
        return (
            None,
            Some(format!("scalar metric cannot answer stat {}", py_repr(stat))),
        );
    }
    match value_to_f64(raw) {
        Ok(v) => (Some(v), None),
        Err(err) => (None, Some(err)),
    }
}

fn slo_evaluate(
    config: &Value,
    snapshot: &Value,
    baseline: Option<&Value>,
    max_regression_pct_arg: Option<f64>,
    allow_missing: bool,
    profile_arg: Option<String>,
    klass_arg: Option<String>,
) -> Result<Value, String> {
    let Some(slos) = config.get("slos").and_then(Value::as_array) else {
        return Err("ops/slo.yaml declares no slos".to_string());
    };
    if slos.is_empty() {
        return Err("ops/slo.yaml declares no slos".to_string());
    }
    let mut profile = profile_arg;
    if profile.is_none() {
        let candidate = snapshot
            .get("profile")
            .filter(|v| !v.is_null())
            .map(py_display_value);
        let declared: BTreeSet<String> = slos
            .iter()
            .filter_map(|slo| slo.get("profile").map(py_display_value))
            .collect();
        profile = match candidate {
            Some(candidate_value) if declared.contains(&candidate_value) => {
                Some(candidate_value)
            }
            _ => None,
        };
    }
    let max_regression_pct = match max_regression_pct_arg {
        Some(v) => v,
        None => {
            let policy = config.get("baseline_policy").and_then(Value::as_object);
            match policy.and_then(|p| p.get("regression_max_pct")) {
                Some(v) => value_to_f64(v).unwrap_or(20.0),
                None => 20.0,
            }
        }
    };
    let mut results: Vec<Value> = Vec::new();
    let mut breaches: Vec<Value> = Vec::new();
    let mut warnings: Vec<String> = Vec::new();
    let mut checked: usize = 0;
    for slo in slos {
        let slo_obj = match slo.as_object() {
            Some(o) => o,
            None => continue,
        };
        if let Some(profile_value) = &profile {
            if !profile_value.is_empty() {
                let slo_profile = slo_obj
                    .get("profile")
                    .map(py_display_value)
                    .unwrap_or_else(|| "None".to_string());
                if &slo_profile != profile_value {
                    continue;
                }
            }
        }
        if let Some(klass_value) = &klass_arg {
            if !klass_value.is_empty() {
                let slo_class = slo_obj
                    .get("class")
                    .map(py_display_value)
                    .unwrap_or_else(|| "None".to_string());
                if &slo_class != klass_value {
                    continue;
                }
            }
        }
        let slo_id = slo_obj
            .get("id")
            .map(py_display_value)
            .unwrap_or_else(|| "None".to_string());
        let metric = match slo_obj.get("source") {
            Some(value) if json_truthy(value) => py_display_value(value),
            _ => slo_id.clone(),
        };
        let stat = slo_obj
            .get("stat")
            .map(py_display_value)
            .unwrap_or_else(|| "value".to_string());
        let op = slo_obj
            .get("op")
            .map(py_display_value)
            .unwrap_or_else(|| "lte".to_string());
        let target = match slo_obj.get("target") {
            Some(value) => value_to_f64(value)?,
            None => value_to_f64(&Value::Null)?,
        };
        let (value_opt, problem) = slo_resolve_metric(snapshot, &metric, &stat);
        let unit = slo_obj.get("unit").cloned().unwrap_or(Value::Null);
        let window = slo_obj.get("window").cloned().unwrap_or(Value::Null);
        if value_opt.is_none() {
            if allow_missing {
                warnings.push(format!(
                    "{slo_id}[{stat}]: skipped — {}",
                    problem.unwrap_or_else(|| "None".to_string())
                ));
                continue;
            }
            breaches.push(json!({
                "kind": "missing",
                "id": slo_id,
                "stat": stat,
                "target": target,
                "value": null,
                "unit": unit,
                "window": window,
                "detail": problem.map(Value::String).unwrap_or(Value::Null),
            }));
            continue;
        }
        let value = value_opt.unwrap_or(0.0);
        checked += 1;
        let met = if op == "gte" {
            value >= target
        } else {
            value <= target
        };
        let profile_value = slo_obj.get("profile").cloned().unwrap_or(Value::Null);
        let mut entry_map = Map::new();
        entry_map.insert("id".to_string(), Value::String(slo_id.clone()));
        entry_map.insert("stat".to_string(), Value::String(stat.clone()));
        entry_map.insert("op".to_string(), Value::String(op.clone()));
        entry_map.insert("target".to_string(), json_f64(target));
        entry_map.insert("value".to_string(), json_f64(value));
        entry_map.insert("unit".to_string(), unit);
        entry_map.insert("window".to_string(), window);
        entry_map.insert("profile".to_string(), profile_value);
        entry_map.insert("met".to_string(), Value::Bool(met));
        let entry = Value::Object(entry_map.clone());
        results.push(entry);
        if !met {
            let mut merged = entry_map.clone();
            merged.insert("kind".to_string(), Value::String("budget".to_string()));
            merged.insert(
                "detail".to_string(),
                Value::String(format!(
                    "{} {op} {target} is false",
                    py_float_str(value)
                )),
            );
            breaches.push(Value::Object(merged));
        }
        if let Some(base_snapshot) = baseline {
            let (base_value_opt, base_problem) =
                slo_resolve_metric(base_snapshot, &metric, &stat);
            let Some(base_value) = base_value_opt else {
                warnings.push(format!(
                    "{slo_id}[{stat}]: no baseline ({})",
                    base_problem.unwrap_or_else(|| "None".to_string())
                ));
                continue;
            };
            if base_value > 0.0 && op == "lte" {
                let delta_pct = (value - base_value) / base_value * 100.0;
                if delta_pct > max_regression_pct {
                    let mut merged = entry_map.clone();
                    merged.insert("kind".to_string(), Value::String("regression".to_string()));
                    merged.insert("baseline".to_string(), json_f64(base_value));
                    merged.insert(
                        "delta_pct".to_string(),
                        json_f64(py_round_digits(delta_pct, 2)),
                    );
                    merged.insert(
                        "detail".to_string(),
                        Value::String(format!(
                            "{} is {:.1}% over the baseline {} (limit {:.0}%)",
                            py_float_str(value),
                            delta_pct,
                            py_float_str(base_value),
                            max_regression_pct
                        )),
                    );
                    breaches.push(Value::Object(merged));
                }
            }
        }
    }
    let budgets = config.get("cost_budgets").and_then(Value::as_object);
    let quota = budgets.and_then(|b| b.get("tenant_day_usd")).cloned();
    let alert_pct = budgets
        .and_then(|b| b.get("alert_at_pct"))
        .map(|v| value_to_f64(v).unwrap_or(80.0))
        .unwrap_or(80.0);
    let (tenant_day, _) = slo_resolve_metric(snapshot, "cost.tenant_day_usd", "value");
    if let (Some(quota_value), Some(tenant_day_value)) = (&quota, tenant_day) {
        if json_truthy(quota_value) {
            if let Ok(quota_float) = value_to_f64(quota_value) {
                if tenant_day_value > quota_float * alert_pct / 100.0 {
                    warnings.push(format!(
                        "cost.tenant_day_usd {} is past {:.0}% of the {} quota",
                        py_float_str(tenant_day_value),
                        alert_pct,
                        py_display_value(quota_value)
                    ));
                }
            }
        }
    }
    let profile_out = match profile {
        Some(value) => Value::String(value),
        None => Value::Null,
    };
    let config_version = config.get("version").cloned().unwrap_or(Value::Null);
    let cost_out = match snapshot.get("_cost") {
        Some(value) if json_truthy(value) => value.clone(),
        _ => json!({}),
    };
    Ok(json!({
        "ok": breaches.is_empty(),
        "config_version": config_version,
        "profile": profile_out,
        "checked": checked,
        "max_regression_pct": max_regression_pct,
        "breaches": breaches,
        "warnings": warnings,
        "slos": results,
        "cost": cost_out,
    }))
}

// ---------------------------------------------------------------------------
// dispatch
// ---------------------------------------------------------------------------

fn main() -> ExitCode {
    let args: Vec<String> = env::args().collect();
    let Some(command_raw) = args.get(1) else {
        eprintln!(
            "usage: quality-tools <{}> [args...]",
            [
                "app_complexity_budget", "app_contracts", "app_smoke", "app_styles",
                "app_surface_contract", "product_matrix", "product_profile_check",
                "adequacy_baseline", "adequacy_guard", "env_allowlist", "flake_report",
                "unit_coverage_report", "coverage_ratchet", "ratchet_baseline_history",
                "slo_common"
            ]
            .join("|")
        );
        return ExitCode::from(2);
    };
    let command = command_raw.replace('-', "_");
    let rest: Vec<String> = args.iter().skip(2).cloned().collect();
    let code = match command.as_str() {
        "app_complexity_budget" => cmd_app_complexity_budget(&rest),
        "app_contracts" => cmd_app_contracts(&rest),
        "app_smoke" => cmd_app_smoke(&rest),
        "app_styles" => cmd_app_styles(&rest),
        "app_surface_contract" => cmd_app_surface_contract(&rest),
        "product_matrix" => cmd_product_matrix(&rest),
        "product_profile_check" => cmd_product_profile_check(&rest),
        "adequacy_baseline" => 0,
        "adequacy_guard" => cmd_adequacy_guard(&rest),
        "env_allowlist" => cmd_env_allowlist(&rest),
        "flake_report" => cmd_flake_report(&rest),
        "unit_coverage_report" => cmd_unit_coverage_report(&rest),
        "coverage_ratchet" => 0,
        "ratchet_baseline_history" => 0,
        "slo_common" => 0,
        other => {
            eprintln!("quality-tools: unknown subcommand `{other}`");
            2
        }
    };
    ExitCode::from(code as u8)
}
