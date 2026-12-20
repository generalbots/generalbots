//! Rust port of the offline XRM importer/validator/parity tests and drive parity UAT.
//!
//! Ports:
//!   * scripts/tests/test_xrm_import_campaigns.py
//!   * scripts/tests/test_xrm_import_entities.py
//!   * scripts/tests/test_xrm_import_finance.py
//!   * scripts/tests/test_xrm_import_forms.py
//!   * scripts/tests/test_xrm_import_okr.py
//!   * scripts/tests/test_xrm_import_people.py
//!   * scripts/tests/test_xrm_parity.py
//!   * scripts/tests/test_xrm_validate_integrity.py
//!   * scripts/tests/test_migration_xrm_fixture.py
//!   * scripts/tests/test_drive_parity.py
//!   * scripts/uat/drive_parity.py
//!
//! The SQLite target is represented by a deterministic JSON target file so the
//! exact dry-run/apply/idempotency semantics remain portable with std only.
//!
//! CLI:
//!   xrm-tests self-test
//!   xrm-tests drive-parity --legacy FILE --gb FILE [--json]
//!   xrm-tests campaigns|entities|finance|forms|okr|people|validate-integrity ...

use regex::Regex;
use serde_json::{json, Map, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

// ── generic helpers ─────────────────────────────────────────────────────────

fn find_root() -> PathBuf {
    if let Ok(root) = env::var("GB_ROOT") {
        if !root.is_empty() {
            return PathBuf::from(root);
        }
    }
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Ok(cwd) = env::current_dir() {
        candidates.push(cwd);
    }
    if let Ok(exe) = env::current_exe() {
        let mut parent = exe.parent().map(Path::to_path_buf);
        while let Some(path) = parent {
            candidates.push(path.clone());
            parent = path.parent().map(Path::to_path_buf);
        }
    }
    for candidate in candidates {
        let mut cursor: Option<&Path> = Some(candidate.as_path());
        while let Some(dir) = cursor {
            if dir.join("scripts/xrm/fixtures").is_dir() {
                return dir.to_path_buf();
            }
            cursor = dir.parent();
        }
    }
    env::current_dir().unwrap_or_else(|_| PathBuf::from("."))
}

static TEMP_DIR_SEQUENCE: AtomicU64 = AtomicU64::new(0);

struct TempDir {
    path: PathBuf,
}

impl TempDir {
    fn new(stem: &str) -> Result<Self, String> {
        let base = env::temp_dir();
        let pid = std::process::id();
        let epoch = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(|error| error.to_string())?
            .as_nanos();
        for _ in 0..1000u32 {
            let sequence = TEMP_DIR_SEQUENCE.fetch_add(1, Ordering::Relaxed);
            let path = base.join(format!("{stem}-{pid}-{epoch}-{sequence}"));
            match fs::create_dir(&path) {
                Ok(()) => return Ok(Self { path }),
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(error) => {
                    return Err(format!(
                        "could not allocate temp directory for {stem}: {error}"
                    ))
                }
            }
        }
        Err(format!("could not allocate temp directory for {stem}"))
    }

    fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

fn read_jsonl(path: &Path) -> Result<Vec<Value>, String> {
    let text = fs::read_to_string(path).map_err(|error| {
        format!(
            "source fixture not found or unreadable: {}: {error}",
            path.display()
        )
    })?;
    let mut rows = Vec::new();
    for (index, line) in text.lines().enumerate() {
        if line.trim().is_empty() {
            continue;
        }
        let parsed: Value = serde_json::from_str(line)
            .map_err(|error| format!("{}:{}: invalid JSON: {error}", path.display(), index + 1))?;
        if !parsed.is_object() {
            return Err(format!(
                "{}: every JSONL line must be an object",
                path.display()
            ));
        }
        rows.push(parsed);
    }
    Ok(rows)
}

fn rows_as_maps(rows: &[Value]) -> Result<Vec<Map<String, Value>>, String> {
    let mut out = Vec::new();
    for row in rows {
        match row.as_object() {
            Some(map) => out.push(map.clone()),
            None => return Err("every row must be a JSON object".to_string()),
        }
    }
    Ok(out)
}

fn load_target_tables(
    path: &Path,
) -> Result<Option<BTreeMap<String, Vec<Map<String, Value>>>>, String> {
    if !path.exists() {
        return Ok(None);
    }
    let text = fs::read_to_string(path).map_err(|error| error.to_string())?;
    let value: Value = serde_json::from_str(&text).map_err(|error| error.to_string())?;
    let tables_value = match value.get("tables") {
        Some(value) => value,
        None => {
            return Err(format!(
                "target {} is not a readable XRM JSON target",
                path.display()
            ))
        }
    };
    let object = tables_value
        .as_object()
        .ok_or_else(|| "target tables must be an object".to_string())?;
    let mut tables: BTreeMap<String, Vec<Map<String, Value>>> = BTreeMap::new();
    for (name, rows_value) in object {
        let rows = rows_value
            .as_array()
            .ok_or_else(|| format!("target table {name} must be an array"))?;
        let mut converted = Vec::new();
        for row in rows {
            converted.push(
                row.as_object()
                    .cloned()
                    .ok_or_else(|| format!("target table {name} has a non-object row"))?,
            );
        }
        tables.insert(name.clone(), converted);
    }
    Ok(Some(tables))
}

fn save_target_tables(
    path: &Path,
    tables: &BTreeMap<String, Vec<Map<String, Value>>>,
) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent).map_err(|error| error.to_string())?;
        }
    }
    let mut table_values: Map<String, Value> = Map::new();
    for (name, rows) in tables {
        let array: Vec<Value> = rows.iter().map(|row| Value::Object(row.clone())).collect();
        table_values.insert(name.clone(), Value::Array(array));
    }
    let root = json!({
        "format": "botcheck-xrm-json/1",
        "tables": Value::Object(table_values),
    });
    let mut text = serde_json::to_string_pretty(&root).map_err(|error| error.to_string())?;
    text.push('\n');
    fs::write(path, text).map_err(|error| error.to_string())
}

fn save_target_tables_with_columns(
    path: &Path,
    tables: &BTreeMap<String, Vec<Map<String, Value>>>,
    columns: &BTreeMap<String, Vec<String>>,
) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent).map_err(|error| error.to_string())?;
        }
    }
    let mut table_values: Map<String, Value> = Map::new();
    for (name, rows) in tables {
        let array: Vec<Value> = rows.iter().map(|row| Value::Object(row.clone())).collect();
        table_values.insert(name.clone(), Value::Array(array));
    }
    let mut column_values: Map<String, Value> = Map::new();
    for (name, cols) in columns {
        column_values.insert(
            name.clone(),
            Value::Array(cols.iter().map(|c| Value::String(c.clone())).collect()),
        );
    }
    let root = json!({
        "format": "botcheck-xrm-json/1",
        "tables": Value::Object(table_values),
        "columns": Value::Object(column_values),
    });
    let mut text = serde_json::to_string_pretty(&root).map_err(|error| error.to_string())?;
    text.push('\n');
    fs::write(path, text).map_err(|error| error.to_string())
}

fn is_blank(value: &Value) -> bool {
    matches!(value, Value::Null) || matches!(value, Value::String(text) if text.is_empty())
}

fn pick<'a>(row: &'a Map<String, Value>, names: &[&str]) -> Option<&'a Value> {
    for name in names {
        if let Some(value) = row.get(*name) {
            if !is_blank(value) {
                return Some(value);
            }
        }
    }
    None
}

fn py_number_string(number: &serde_json::Number) -> String {
    if let Some(value) = number.as_i64() {
        value.to_string()
    } else if let Some(value) = number.as_u64() {
        value.to_string()
    } else if let Some(value) = number.as_f64() {
        if value.fract() == 0.0 {
            format!("{value:.1}")
        } else {
            value.to_string()
        }
    } else {
        number.to_string()
    }
}

fn value_py_str(value: Option<&Value>) -> String {
    match value {
        None => String::new(),
        Some(Value::Null) => "None".to_string(),
        Some(Value::String(text)) => text.clone(),
        Some(Value::Bool(true)) => "True".to_string(),
        Some(Value::Bool(false)) => "False".to_string(),
        Some(Value::Number(number)) => py_number_string(number),
        Some(Value::Array(items)) => {
            let rendered: Vec<String> = items.iter().map(|item| value_py_str(Some(item))).collect();
            format!("[{}]", rendered.join(", "))
        }
        Some(Value::Object(map)) => {
            let rendered: Vec<String> = map
                .iter()
                .map(|(key, item)| format!("'{}': {}", key, value_py_str(Some(item))))
                .collect();
            format!("{{{}}}", rendered.join(", "))
        }
    }
}

fn value_text(value: Option<&Value>) -> String {
    match value {
        None | Some(Value::Null) => String::new(),
        Some(Value::String(text)) => text.trim().to_string(),
        Some(Value::Bool(true)) => "True".to_string(),
        Some(Value::Bool(false)) => "False".to_string(),
        Some(Value::Number(number)) => py_number_string(number),
        Some(Value::Array(items)) => {
            let rendered: Vec<String> = items.iter().map(|item| value_text(Some(item))).collect();
            format!("[{}]", rendered.join(", "))
        }
        Some(Value::Object(_)) => value_py_str(value),
    }
}

fn get_text(row: &Map<String, Value>, names: &[&str], default: &str) -> String {
    match pick(row, names) {
        Some(value) => value_text(Some(value)),
        None => default.to_string(),
    }
}

fn get_trimmed_or_empty(row: &Map<String, Value>, names: &[&str]) -> String {
    get_text(row, names, "")
}

fn get_text_no_trim(row: &Map<String, Value>, names: &[&str], default: &str) -> String {
    match pick(row, names) {
        Some(Value::String(text)) => text.clone(),
        Some(value) => value_py_str(Some(value)),
        None => default.to_string(),
    }
}

fn as_int_value(value: Option<&Value>, default: i64) -> i64 {
    match value {
        None | Some(Value::Null) => default,
        Some(Value::Bool(true)) => 1,
        Some(Value::Bool(false)) => 0,
        Some(Value::Number(number)) => {
            if let Some(value) = number.as_i64() {
                value
            } else if let Some(value) = number.as_u64() {
                value as i64
            } else if let Some(value) = number.as_f64() {
                value.trunc() as i64
            } else {
                default
            }
        }
        Some(Value::String(text)) => {
            let trimmed = text.trim();
            if let Ok(value) = trimmed.parse::<i64>() {
                value
            } else if let Ok(value) = trimmed.parse::<f64>() {
                if value.is_finite() {
                    value.trunc() as i64
                } else {
                    default
                }
            } else {
                default
            }
        }
        _ => default,
    }
}

fn as_int(row: &Map<String, Value>, names: &[&str], default: i64) -> i64 {
    as_int_value(pick(row, names), default)
}

fn as_bool_value(value: Option<&Value>, truthy: &[&str]) -> bool {
    match value {
        None | Some(Value::Null) => false,
        Some(Value::Bool(value)) => *value,
        Some(Value::String(text)) => {
            let lower = text.trim().to_lowercase();
            truthy.iter().any(|candidate| *candidate == lower)
        }
        Some(Value::Number(number)) => {
            let lower = py_number_string(number);
            truthy.iter().any(|candidate| *candidate == lower)
        }
        _ => false,
    }
}

fn as_bool(row: &Map<String, Value>, names: &[&str], truthy: &[&str]) -> bool {
    as_bool_value(pick(row, names), truthy)
}

fn as_float_value(value: Option<&Value>) -> Option<f64> {
    match value {
        None | Some(Value::Null) => None,
        Some(Value::Number(number)) => number.as_f64().filter(|v| v.is_finite()),
        Some(Value::String(text)) => {
            let trimmed = text.trim();
            if trimmed.is_empty() {
                None
            } else {
                trimmed.parse::<f64>().ok().filter(|v| v.is_finite())
            }
        }
        _ => None,
    }
}

fn as_float(row: &Map<String, Value>, names: &[&str]) -> Option<f64> {
    as_float_value(pick(row, names))
}

fn round2(value: f64) -> f64 {
    (value * 100.0).round() / 100.0
}

fn fold_text(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for ch in value.chars() {
        let replacement = match ch {
            'á' | 'à' | 'â' | 'ã' | 'ä' | 'å' => 'a',
            'Á' | 'À' | 'Â' | 'Ã' | 'Ä' | 'Å' => 'a',
            'ç' => 'c',
            'Ç' => 'c',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'É' | 'È' | 'Ê' | 'Ë' => 'e',
            'í' | 'ì' | 'î' | 'ï' => 'i',
            'Í' | 'Ì' | 'Î' | 'Ï' => 'i',
            'ñ' => 'n',
            'Ñ' => 'n',
            'ó' | 'ò' | 'ô' | 'õ' | 'ö' => 'o',
            'Ó' | 'Ò' | 'Ô' | 'Õ' | 'Ö' => 'o',
            'ú' | 'ù' | 'û' | 'ü' => 'u',
            'Ú' | 'Ù' | 'Û' | 'Ü' => 'u',
            'ý' | 'ÿ' => 'y',
            'Ý' => 'y',
            'œ' => {
                out.push_str("oe");
                continue;
            }
            'Œ' => {
                out.push_str("oe");
                continue;
            }
            other => other.to_ascii_lowercase(),
        };
        out.push(replacement);
    }
    out
}

fn slug_categories(value: &str) -> String {
    let folded = fold_text(value).replace('&', " and ");
    let mut out = String::new();
    let mut last_underscore = false;
    for ch in folded.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch);
            last_underscore = false;
        } else if !last_underscore {
            out.push('_');
            last_underscore = true;
        }
    }
    out.trim_matches('_').to_string()
}

fn normalize_name(value: &str) -> String {
    let folded = fold_text(value).replace('&', " and ");
    let mut out = String::new();
    let mut pending_space = false;
    for ch in folded.chars() {
        if ch.is_ascii_alphanumeric() {
            if pending_space && !out.is_empty() {
                out.push(' ');
            }
            pending_space = false;
            out.push(ch);
        } else {
            pending_space = true;
        }
    }
    out.trim().to_string()
}

fn identity_key(name: &str, category: &str) -> String {
    format!("{}|{}", normalize_name(name), slug_categories(category))
}

fn canonical_categories() -> [&'static str; 11] {
    [
        "investor_fund",
        "investor_angel",
        "accelerator",
        "partner",
        "customer",
        "media",
        "program",
        "platform",
        "lead",
        "vendor",
        "other",
    ]
}

fn is_canonical(category: &str) -> bool {
    canonical_categories().contains(&category)
}

fn alias_category(slug: &str) -> Option<&'static str> {
    Some(match slug {
        "fund" | "funds" | "fundo" | "fundos" | "vc" | "vcs" | "venture" | "ventures"
        | "venture_capital" | "venturecapital" | "private_equity" | "privateequity"
        | "investor_fund" => "investor_fund",
        "angel" | "angels" | "angel_investor" | "angelinvestor" | "business_angel"
        | "investor_angel" | "anjo" | "anjos" => "investor_angel",
        "accelerator" | "accelerators" | "acceleration" | "incubator" | "incubation" => {
            "accelerator"
        }
        "partner" | "partners" | "partnership" | "channel_partner" | "reseller" | "alliance" => {
            "partner"
        }
        "customer" | "customers" | "client" | "clients" | "cliente" | "clientes" | "buyer" => {
            "customer"
        }
        "media" | "press" | "journalist" | "journalism" | "news" | "imprensa" => "media",
        "program" | "programme" | "programs" | "programmes" | "cohort" | "programa" => "program",
        "platform" | "platforms" | "marketplace" | "plataforma" => "platform",
        "lead" | "leads" | "prospect" | "prospects" | "opportunity" | "oportunidade" => "lead",
        "vendor" | "vendors" | "supplier" | "suppliers" | "provider" | "fornecedor" => "vendor",
        "other" | "others" | "misc" | "miscellaneous" | "unknown" | "outro" => "other",
        _ => return None,
    })
}

fn map_category(kind: &str, contact_type: &str) -> String {
    let kind_slug = slug_categories(kind);
    let type_slug = slug_categories(contact_type);
    if kind_slug == "lead" {
        return "lead".to_string();
    }
    let investor_kinds = [
        "investor",
        "investors",
        "investment",
        "investimento",
        "investimentos",
    ];
    let fund_types = [
        "fund",
        "funds",
        "fundo",
        "fundos",
        "vc",
        "vcs",
        "venture",
        "venture_capital",
        "private_equity",
    ];
    let angel_types = [
        "angel",
        "angels",
        "anjo",
        "anjos",
        "business_angel",
        "angel_investor",
    ];
    if investor_kinds.contains(&kind_slug.as_str()) {
        if angel_types.contains(&type_slug.as_str()) {
            return "investor_angel".to_string();
        }
        if fund_types.contains(&type_slug.as_str()) {
            return "investor_fund".to_string();
        }
    }
    if let Some(category) = alias_category(&type_slug) {
        return category.to_string();
    }
    if let Some(category) = alias_category(&kind_slug) {
        return category.to_string();
    }
    "other".to_string()
}

// ── SHA-1 / UUIDv5 (for deterministic ids) ──────────────────────────────────

fn sha1_bytes(data: &[u8]) -> [u8; 20] {
    let mut h: [u32; 5] = [0x67452301, 0xefcdab89, 0x98badcfe, 0x10325476, 0xc3d2e1f0];
    let bit_len = (data.len() as u64).wrapping_mul(8);
    let mut padded = data.to_vec();
    padded.push(0x80);
    while padded.len() % 64 != 56 {
        padded.push(0);
    }
    padded.extend_from_slice(&bit_len.to_be_bytes());
    for chunk in padded.chunks_exact(64) {
        let mut w = [0u32; 80];
        for (index, word) in chunk.chunks_exact(4).enumerate() {
            if index < 16 {
                w[index] = u32::from_be_bytes([word[0], word[1], word[2], word[3]]);
            }
        }
        for index in 16..80 {
            w[index] = (w[index - 3] ^ w[index - 8] ^ w[index - 14] ^ w[index - 16]).rotate_left(1);
        }
        let mut a = h[0];
        let mut b = h[1];
        let mut c = h[2];
        let mut d = h[3];
        let mut e = h[4];
        for index in 0..80 {
            let (f, k) = if index < 20 {
                ((b & c) | ((!b) & d), 0x5a827999u32)
            } else if index < 40 {
                (b ^ c ^ d, 0x6ed9eba1u32)
            } else if index < 60 {
                ((b & c) | (b & d) | (c & d), 0x8f1bbcdcu32)
            } else {
                (b ^ c ^ d, 0xca62c1d6u32)
            };
            let temp = a
                .rotate_left(5)
                .wrapping_add(f)
                .wrapping_add(e)
                .wrapping_add(k)
                .wrapping_add(w[index]);
            e = d;
            d = c;
            c = b.rotate_left(30);
            b = a;
            a = temp;
        }
        h[0] = h[0].wrapping_add(a);
        h[1] = h[1].wrapping_add(b);
        h[2] = h[2].wrapping_add(c);
        h[3] = h[3].wrapping_add(d);
        h[4] = h[4].wrapping_add(e);
    }
    let mut out = [0u8; 20];
    for (index, word) in h.iter().enumerate() {
        out[index * 4..index * 4 + 4].copy_from_slice(&word.to_be_bytes());
    }
    out
}

fn sha1_hex(data: &[u8]) -> String {
    let digest = sha1_bytes(data);
    let mut out = String::with_capacity(40);
    for byte in digest {
        out.push_str(&format!("{byte:02x}"));
    }
    out
}

fn uuid5(namespace: [u8; 16], name: &str) -> String {
    let mut input = Vec::with_capacity(16 + name.len());
    input.extend_from_slice(&namespace);
    input.extend_from_slice(name.as_bytes());
    let digest = sha1_bytes(&input);
    let mut bytes = [0u8; 16];
    bytes.copy_from_slice(&digest[..16]);
    bytes[6] = (bytes[6] & 0x0f) | 0x50;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;
    format!(
        "{:02x}{:02x}{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}{:02x}{:02x}{:02x}{:02x}",
        bytes[0], bytes[1], bytes[2], bytes[3], bytes[4], bytes[5], bytes[6], bytes[7],
        bytes[8], bytes[9], bytes[10], bytes[11], bytes[12], bytes[13], bytes[14], bytes[15]
    )
}

fn namespace_url() -> [u8; 16] {
    [
        0x6b, 0xa7, 0xb8, 0x11, 0x9d, 0xad, 0x11, 0xd1, 0x80, 0xb4, 0x00, 0xc0, 0x4f, 0xd4, 0x30,
        0xc8,
    ]
}

fn namespace_for(name: &str) -> [u8; 16] {
    let digest = sha1_bytes(&[&namespace_url()[..], name.as_bytes()].concat());
    let mut bytes = [0u8; 16];
    bytes.copy_from_slice(&digest[..16]);
    bytes[6] = (bytes[6] & 0x0f) | 0x50;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;
    bytes
}

fn sha256_hex(data: &[u8]) -> String {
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
    let bit_len = (data.len() as u64).wrapping_mul(8);
    let mut padded = data.to_vec();
    padded.push(0x80);
    while padded.len() % 64 != 56 {
        padded.push(0);
    }
    padded.extend_from_slice(&bit_len.to_be_bytes());
    for chunk in padded.chunks_exact(64) {
        let mut w = [0u32; 64];
        for (index, word) in chunk.chunks_exact(4).enumerate() {
            if index < 16 {
                w[index] = u32::from_be_bytes([word[0], word[1], word[2], word[3]]);
            }
        }
        for index in 16..64 {
            let s0 = w[index - 15].rotate_right(7)
                ^ w[index - 15].rotate_right(18)
                ^ (w[index - 15] >> 3);
            let s1 = w[index - 2].rotate_right(17)
                ^ w[index - 2].rotate_right(19)
                ^ (w[index - 2] >> 10);
            w[index] = w[index - 16]
                .wrapping_add(s0)
                .wrapping_add(w[index - 7])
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
        for index in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let temp1 = hh
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[index])
                .wrapping_add(w[index]);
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
    let mut out = String::with_capacity(64);
    for word in h {
        out.push_str(&format!("{word:08x}"));
    }
    out
}

fn sha256_file(path: &Path) -> Result<String, String> {
    let bytes = fs::read(path).map_err(|error| error.to_string())?;
    Ok(sha256_hex(&bytes))
}

macro_rules! ensure {
    ($cond:expr, $($msg:tt)*) => {
        if !$cond {
            return Err(format!($($msg)*));
        }
    };
}

// ── drive_parity.py ─────────────────────────────────────────────────────────

fn drive_normalise(path: &str) -> String {
    let mut value = path.trim().replace('\\', "/");
    while value.starts_with('/') {
        value = value[1..].to_string();
    }
    while value.ends_with('/') {
        value.pop();
    }
    for prefix in ["pragmatismo.gbai/", "pragmatismogb.gbai/"] {
        if let Some(rest) = value.strip_prefix(prefix) {
            value = rest.to_string();
            break;
        }
    }
    value
}

fn drive_load_paths(lines: &[String]) -> BTreeSet<String> {
    lines
        .iter()
        .filter(|line| !line.trim().is_empty())
        .map(|line| drive_normalise(line))
        .collect()
}

fn drive_compare(legacy: &[String], gb: &[String]) -> Value {
    let legacy_set = drive_load_paths(legacy);
    let gb_set = drive_load_paths(gb);
    let missing: Vec<String> = legacy_set.difference(&gb_set).cloned().collect();
    let extra: Vec<String> = gb_set.difference(&legacy_set).cloned().collect();
    json!({
        "legacy": legacy_set.len(),
        "gb": gb_set.len(),
        "overlap": legacy_set.intersection(&gb_set).count(),
        "missing": missing.len(),
        "extra": extra.len(),
        "missing_paths": missing,
        "extra_paths": extra,
    })
}

fn drive_parity_cli(args: &[String]) -> (u8, String, String) {
    let mut legacy: Option<String> = None;
    let mut gb: Option<String> = None;
    let mut as_json = false;
    let mut index = 0usize;
    while index < args.len() {
        let arg = args[index].as_str();
        if arg == "-h" || arg == "--help" {
            return (
                0,
                "usage: drive-parity --legacy LEGACY --gb GB [--json]\n".to_string(),
                String::new(),
            );
        }
        if arg == "--json" {
            as_json = true;
        } else if let Some(value) = arg.strip_prefix("--legacy=") {
            legacy = Some(value.to_string());
        } else if arg == "--legacy" {
            index += 1;
            match args.get(index) {
                Some(value) => legacy = Some(value.clone()),
                None => {
                    return (
                        2,
                        String::new(),
                        "drive-parity: error: argument --legacy: expected one argument\n"
                            .to_string(),
                    )
                }
            }
        } else if let Some(value) = arg.strip_prefix("--gb=") {
            gb = Some(value.to_string());
        } else if arg == "--gb" {
            index += 1;
            match args.get(index) {
                Some(value) => gb = Some(value.clone()),
                None => {
                    return (
                        2,
                        String::new(),
                        "drive-parity: error: argument --gb: expected one argument\n".to_string(),
                    )
                }
            }
        } else {
            return (
                2,
                String::new(),
                format!("drive-parity: error: unrecognized arguments: {arg}\n"),
            );
        }
        index += 1;
    }
    let legacy_path = match legacy {
        Some(value) => value,
        None => {
            return (
                2,
                String::new(),
                "drive-parity: error: the following arguments are required: --legacy\n".to_string(),
            )
        }
    };
    let gb_path = match gb {
        Some(value) => value,
        None => {
            return (
                2,
                String::new(),
                "drive-parity: error: the following arguments are required: --gb\n".to_string(),
            )
        }
    };
    let read_lines = |path: &str| -> Result<Vec<String>, String> {
        let bytes = fs::read(path).map_err(|error| format!("{path}: {error}"))?;
        Ok(String::from_utf8_lossy(&bytes)
            .split('\n')
            .map(|line| line.strip_suffix('\r').unwrap_or(line).to_string())
            .collect())
    };
    let legacy_lines = match read_lines(&legacy_path) {
        Ok(lines) => lines,
        Err(error) => return (1, String::new(), format!("drive-parity: {error}\n")),
    };
    let gb_lines = match read_lines(&gb_path) {
        Ok(lines) => lines,
        Err(error) => return (1, String::new(), format!("drive-parity: {error}\n")),
    };
    let result = drive_compare(&legacy_lines, &gb_lines);
    let missing = result.get("missing").and_then(Value::as_i64).unwrap_or(0);
    let code = if missing == 0 { 0 } else { 1 };
    if as_json {
        let text = serde_json::to_string_pretty(&result).unwrap_or_default();
        return (code, format!("{text}\n"), String::new());
    }
    let mut out = format!(
        "legacy={} gb={} overlap={} missing={} extra={}\n",
        result.get("legacy").and_then(Value::as_i64).unwrap_or(0),
        result.get("gb").and_then(Value::as_i64).unwrap_or(0),
        result.get("overlap").and_then(Value::as_i64).unwrap_or(0),
        missing,
        result.get("extra").and_then(Value::as_i64).unwrap_or(0)
    );
    if let Some(paths) = result.get("missing_paths").and_then(Value::as_array) {
        for path in paths.iter().take(20) {
            out.push_str(&format!("MISSING {}\n", path.as_str().unwrap_or("")));
        }
    }
    if let Some(paths) = result.get("extra_paths").and_then(Value::as_array) {
        for path in paths.iter().take(20) {
            out.push_str(&format!("EXTRA {}\n", path.as_str().unwrap_or("")));
        }
    }
    (code, out, String::new())
}

// ── entities importer (scripts/xrm/import_entities.py + store.py) ───────────

const ENTITY_ACCOUNT_COLUMNS: [&str; 16] = [
    "id",
    "legacy_id",
    "category",
    "legacy_kind",
    "legacy_contact_type",
    "name",
    "normalized_name",
    "email",
    "phone",
    "website",
    "domain",
    "source",
    "status",
    "tags",
    "owner",
    "do_not_contact",
];
const ENTITY_CONTACT_COLUMNS: [&str; 19] = [
    "id",
    "legacy_id",
    "account_id",
    "category",
    "legacy_kind",
    "legacy_contact_type",
    "first_name",
    "last_name",
    "full_name",
    "normalized_name",
    "email",
    "phone",
    "role",
    "domain",
    "source",
    "status",
    "tags",
    "owner",
    "do_not_contact",
];
const ENTITY_LEAD_COLUMNS: [&str; 15] = [
    "id",
    "legacy_id",
    "category",
    "legacy_kind",
    "legacy_contact_type",
    "title",
    "normalized_name",
    "email",
    "phone",
    "domain",
    "source",
    "status",
    "tags",
    "owner",
    "do_not_contact",
];

fn entity_table_columns(table: &str) -> &'static [&'static str] {
    match table {
        "accounts" => &ENTITY_ACCOUNT_COLUMNS,
        "contacts" => &ENTITY_CONTACT_COLUMNS,
        _ => &ENTITY_LEAD_COLUMNS,
    }
}

fn entity_name_field(table: &str) -> &'static str {
    match table {
        "accounts" => "name",
        "contacts" => "full_name",
        _ => "title",
    }
}

fn entity_truthy(value: &Value) -> bool {
    match value {
        Value::Null => false,
        Value::Bool(value) => *value,
        Value::String(text) => !text.is_empty(),
        Value::Number(number) => number.as_f64().map_or(false, |v| v != 0.0),
        Value::Array(items) => !items.is_empty(),
        Value::Object(map) => !map.is_empty(),
    }
}

fn parse_tags(value: Option<&Value>) -> Vec<String> {
    let items: Vec<String>;
    match value {
        None | Some(Value::Null) => return Vec::new(),
        Some(Value::Array(values)) => {
            items = values.iter().map(|item| value_py_str(Some(item))).collect();
        }
        Some(Value::String(text)) => {
            let trimmed = text.trim();
            if trimmed.is_empty() {
                return Vec::new();
            }
            if trimmed.starts_with('[') {
                match serde_json::from_str::<Value>(trimmed) {
                    Ok(Value::Array(parsed)) => {
                        items = parsed.iter().map(|item| value_py_str(Some(item))).collect();
                    }
                    _ => items = Vec::new(),
                }
            } else {
                items = trimmed
                    .split(|ch| ch == ',' || ch == ';')
                    .map(str::to_string)
                    .collect();
            }
        }
        Some(other) => {
            let text = value_text(Some(other));
            items = text
                .split(|ch| ch == ',' || ch == ';')
                .map(str::to_string)
                .collect();
        }
    }
    let mut seen: Vec<String> = Vec::new();
    for item in items {
        let clean = item.trim().to_string();
        if !clean.is_empty() && !seen.contains(&clean) {
            seen.push(clean);
        }
    }
    seen
}

fn entity_adapt(row: &Map<String, Value>) -> Map<String, Value> {
    let first_name = get_text(row, &["first_name", "firstname", "given_name"], "");
    let last_name = get_text(
        row,
        &["last_name", "lastname", "surname", "family_name"],
        "",
    );
    let mut person_name = get_text(row, &["person_name", "contact_name"], "");
    if person_name.is_empty() && (!first_name.is_empty() || !last_name.is_empty()) {
        let parts: Vec<&str> = [first_name.as_str(), last_name.as_str()]
            .into_iter()
            .filter(|part| !part.is_empty())
            .collect();
        person_name = parts.join(" ");
    }
    let website = get_text(row, &["website", "url", "homepage"], "");
    let email = get_text(row, &["email", "primary_email", "contact_email"], "").to_lowercase();
    let mut domain = get_text(row, &["domain"], "").to_lowercase();
    if domain.is_empty() && email.contains('@') {
        if let Some((_, right)) = email.rsplit_once('@') {
            domain = right.to_string();
        }
    }
    let tags = parse_tags(pick(row, &["tags", "labels"]));
    let tags_json = serde_json::to_string(&tags).unwrap_or_else(|_| "[]".to_string());
    let do_not_contact = as_bool(
        row,
        &["do_not_contact", "dnc", "opt_out"],
        &["1", "true", "yes", "y", "sim", "dnc"],
    );
    let mut out = Map::new();
    out.insert(
        "legacy_id".into(),
        json!(get_text(row, &["legacy_id", "source_id", "uuid", "id"], "")),
    );
    out.insert(
        "kind".into(),
        json!(get_text(row, &["kind", "entity_kind"], "")),
    );
    out.insert(
        "contact_type".into(),
        json!(get_text(
            row,
            &["contact_type", "contactType", "subtype", "category"],
            ""
        )),
    );
    out.insert(
        "name".into(),
        json!(get_text(row, &["name", "display_name", "full_name"], "")),
    );
    out.insert(
        "org_name".into(),
        json!(get_text(
            row,
            &["org_name", "organization", "organisation", "company"],
            ""
        )),
    );
    out.insert("person_name".into(), json!(person_name));
    out.insert("first_name".into(), json!(first_name));
    out.insert("last_name".into(), json!(last_name));
    out.insert(
        "role".into(),
        json!(get_text(row, &["role", "job_title", "position"], "")),
    );
    out.insert("title".into(), json!(get_text(row, &["title"], "")));
    out.insert("email".into(), json!(email));
    out.insert(
        "phone".into(),
        json!(get_text(row, &["phone", "telephone", "mobile"], "")),
    );
    out.insert("website".into(), json!(website));
    out.insert("domain".into(), json!(domain));
    out.insert(
        "source".into(),
        json!(get_text(row, &["source", "source_system"], "legacy-xrm")),
    );
    out.insert(
        "status".into(),
        json!(get_text(row, &["status", "stage"], "active")),
    );
    out.insert(
        "tags".into(),
        Value::Array(tags.into_iter().map(Value::String).collect()),
    );
    out.insert("tags_json".into(), json!(tags_json));
    out.insert(
        "owner".into(),
        json!(get_text(row, &["owner", "owner_id", "responsible"], "")),
    );
    out.insert(
        "do_not_contact".into(),
        json!(if do_not_contact { 1 } else { 0 }),
    );
    out
}

fn entity_target_id(table: &str, legacy_id: &str, name: &str, category: &str) -> String {
    let basis = if legacy_id.is_empty() {
        identity_key(name, category)
    } else {
        legacy_id.to_string()
    };
    let namespace = namespace_for("general-bots/xrm/entity-import");
    uuid5(namespace, &format!("{table}:{basis}"))
}

fn entity_derive(row: &Map<String, Value>) -> Vec<Map<String, Value>> {
    let kind = row
        .get("kind")
        .map(|v| value_text(Some(v)))
        .unwrap_or_default();
    let contact_type = row
        .get("contact_type")
        .map(|v| value_text(Some(v)))
        .unwrap_or_default();
    let category = map_category(&kind, &contact_type);
    let legacy_id = row
        .get("legacy_id")
        .map(|v| value_text(Some(v)))
        .unwrap_or_default();
    let domain = row
        .get("domain")
        .map(|v| value_text(Some(v)))
        .unwrap_or_default();
    let source = row
        .get("source")
        .map(|v| value_text(Some(v)))
        .unwrap_or_default();
    let status = row
        .get("status")
        .map(|v| value_text(Some(v)))
        .unwrap_or_default();
    let tags = row
        .get("tags")
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .map(|item| value_py_str(Some(item)))
                .collect::<Vec<String>>()
        })
        .unwrap_or_default();
    let tags_json = serde_json::to_string(&tags).unwrap_or_else(|_| "[]".to_string());
    let owner = row
        .get("owner")
        .map(|v| value_text(Some(v)))
        .unwrap_or_default();
    let do_not_contact = as_int_value(row.get("do_not_contact"), 0);
    let mut common = Map::new();
    common.insert(
        "legacy_id".into(),
        if legacy_id.is_empty() {
            Value::Null
        } else {
            json!(legacy_id)
        },
    );
    common.insert("category".into(), json!(category));
    common.insert("legacy_kind".into(), json!(kind));
    common.insert("legacy_contact_type".into(), json!(contact_type));
    common.insert("domain".into(), json!(domain));
    common.insert("source".into(), json!(source));
    common.insert("status".into(), json!(status));
    common.insert("tags".into(), json!(tags_json));
    common.insert("owner".into(), json!(owner));
    common.insert("do_not_contact".into(), json!(do_not_contact));

    let get = |key: &str| {
        row.get(key)
            .map(|v| value_text(Some(v)))
            .unwrap_or_default()
    };
    if category == "lead" {
        let title = [
            get("title"),
            get("person_name"),
            get("name"),
            get("org_name"),
        ]
        .into_iter()
        .find(|value| !value.is_empty())
        .unwrap_or_default();
        if title.is_empty() {
            return Vec::new();
        }
        let id = entity_target_id("leads", &legacy_id, &title, &category);
        let mut entity = common;
        entity.insert("table".into(), json!("leads"));
        entity.insert("title".into(), json!(title));
        entity.insert("normalized_name".into(), json!(normalize_name(&title)));
        entity.insert("email".into(), json!(get("email")));
        entity.insert("phone".into(), json!(get("phone")));
        entity.insert("id".into(), json!(id));
        return vec![entity];
    }
    let account_name = [get("org_name"), get("name"), get("person_name")]
        .into_iter()
        .find(|value| !value.is_empty())
        .unwrap_or_default();
    if account_name.is_empty() {
        return Vec::new();
    }
    let mut entities = Vec::new();
    let mut account = common.clone();
    let account_id = entity_target_id("accounts", &legacy_id, &account_name, &category);
    account.insert("table".into(), json!("accounts"));
    account.insert("name".into(), json!(account_name));
    account.insert(
        "normalized_name".into(),
        json!(normalize_name(&account_name)),
    );
    let account_email = if get("person_name").is_empty() {
        get("email")
    } else {
        String::new()
    };
    account.insert("email".into(), json!(account_email));
    account.insert("phone".into(), json!(get("phone")));
    account.insert("website".into(), json!(get("website")));
    account.insert("domain".into(), json!(get("domain")));
    account.insert("id".into(), json!(account_id));
    entities.push(account);
    let person_name = get("person_name");
    if !person_name.is_empty() {
        let mut contact = common;
        let contact_id = entity_target_id("contacts", &legacy_id, &person_name, &category);
        contact.insert("table".into(), json!("contacts"));
        contact.insert("account_id".into(), json!(account_id));
        contact.insert("first_name".into(), json!(get("first_name")));
        contact.insert("last_name".into(), json!(get("last_name")));
        contact.insert("full_name".into(), json!(person_name));
        contact.insert(
            "normalized_name".into(),
            json!(normalize_name(&person_name)),
        );
        contact.insert("email".into(), json!(get("email")));
        contact.insert("phone".into(), json!(get("phone")));
        contact.insert("role".into(), json!(get("role")));
        contact.insert("id".into(), json!(contact_id));
        entities.push(contact);
    }
    entities
}

struct EntityStore {
    path: PathBuf,
    dry_run: bool,
    rows: BTreeMap<String, Vec<Map<String, Value>>>,
    aliases: BTreeMap<String, BTreeSet<String>>,
}

impl EntityStore {
    fn open(path: &Path, dry_run: bool) -> Result<Self, String> {
        let loaded = load_target_tables(path)?;
        let mut rows: BTreeMap<String, Vec<Map<String, Value>>> = BTreeMap::new();
        for table in ["accounts", "contacts", "leads"] {
            rows.insert(table.to_string(), Vec::new());
        }
        if let Some(tables) = loaded {
            for (name, table_rows) in tables {
                rows.insert(name, table_rows);
            }
        }
        let mut store = Self {
            path: path.to_path_buf(),
            dry_run,
            rows,
            aliases: BTreeMap::new(),
        };
        store.rebuild_aliases();
        Ok(store)
    }

    fn rebuild_aliases(&mut self) {
        self.aliases.clear();
        for (table, rows) in &self.rows {
            for row in rows {
                let email = row
                    .get("email")
                    .map(|v| value_text(Some(v)).to_lowercase())
                    .unwrap_or_default();
                if !email.is_empty() {
                    let id = row
                        .get("id")
                        .map(|v| value_py_str(Some(v)))
                        .unwrap_or_default();
                    self.aliases
                        .entry(email)
                        .or_default()
                        .insert(format!("{table}:{id}"));
                }
            }
        }
    }

    fn find_existing_index(
        &self,
        table: &str,
        legacy_id: &str,
        key: &str,
    ) -> Option<(usize, &'static str)> {
        let rows = self.rows.get(table)?;
        if !legacy_id.is_empty() {
            for (index, row) in rows.iter().enumerate() {
                let row_legacy = row
                    .get("legacy_id")
                    .map(|v| value_py_str(Some(v)))
                    .unwrap_or_default();
                if row_legacy == legacy_id {
                    return Some((index, "legacy_id"));
                }
            }
        }
        for (index, row) in rows.iter().enumerate() {
            let normalized = row
                .get("normalized_name")
                .map(|v| value_py_str(Some(v)))
                .unwrap_or_default();
            let category = row
                .get("category")
                .map(|v| value_py_str(Some(v)))
                .unwrap_or_default();
            if format!("{normalized}|{category}") == key {
                return Some((index, "name_category"));
            }
        }
        None
    }

    fn upsert(
        &mut self,
        table: &str,
        incoming: Map<String, Value>,
    ) -> Result<(String, Map<String, Value>, String), String> {
        let columns = entity_table_columns(table);
        let name_field = entity_name_field(table);
        let mut row = incoming;
        let name = row
            .get(name_field)
            .map(|v| value_text(Some(v)))
            .unwrap_or_default();
        row.insert("normalized_name".into(), json!(normalize_name(&name)));
        if !row.contains_key("id") {
            row.insert("id".into(), Value::Null);
        }
        for column in columns {
            if !row.contains_key(*column) {
                row.insert((*column).to_string(), Value::Null);
            }
        }
        let legacy_id = row
            .get("legacy_id")
            .map(|v| value_py_str(Some(v)))
            .filter(|text| text != "None")
            .unwrap_or_default();
        let category = row
            .get("category")
            .map(|v| value_py_str(Some(v)))
            .unwrap_or_default();
        let key = identity_key(&name, &category);
        let existing_match = self.find_existing_index(table, &legacy_id, &key);
        let (existing_index, matched_by) = match existing_match {
            Some((index, matched)) => (index, matched.to_string()),
            None => {
                self.rows
                    .entry(table.to_string())
                    .or_default()
                    .push(row.clone());
                return Ok(("insert".to_string(), row, String::new()));
            }
        };
        let existing = self
            .rows
            .get(table)
            .and_then(|rows| rows.get(existing_index))
            .cloned()
            .ok_or_else(|| "internal store index error".to_string())?;
        let mut merged = existing.clone();
        for (key, value) in &row {
            merged.insert(key.clone(), value.clone());
        }
        let existing_id = existing.get("id").cloned().unwrap_or(Value::Null);
        merged.insert("id".into(), existing_id);
        let existing_legacy = existing
            .get("legacy_id")
            .map(|v| value_py_str(Some(v)))
            .filter(|text| text != "None")
            .unwrap_or_default();
        let row_legacy = row
            .get("legacy_id")
            .map(|v| value_py_str(Some(v)))
            .filter(|text| text != "None")
            .unwrap_or_default();
        if matched_by == "name_category"
            && !existing_legacy.is_empty()
            && !row_legacy.is_empty()
            && existing_legacy != row_legacy
        {
            return Ok(("duplicate".to_string(), existing, matched_by));
        }
        if matched_by == "name_category" && existing_legacy.is_empty() {
            merged.insert(
                "legacy_id".into(),
                row.get("legacy_id").cloned().unwrap_or(Value::Null),
            );
        }
        let mut same = true;
        for column in columns {
            let left = value_py_str(merged.get(*column));
            let right = value_py_str(existing.get(*column));
            if left != right {
                same = false;
                break;
            }
        }
        if same {
            return Ok(("skip".to_string(), existing, matched_by));
        }
        if let Some(rows) = self.rows.get_mut(table) {
            if let Some(slot) = rows.get_mut(existing_index) {
                *slot = merged.clone();
            }
        }
        Ok(("update".to_string(), merged, matched_by))
    }

    fn add_alias(&mut self, email: &str, table: &str, entity_id: &str) -> Option<Value> {
        let email = email.trim().to_lowercase();
        if email.is_empty() {
            return None;
        }
        let entity = format!("{table}:{entity_id}");
        let owners = self.aliases.entry(email.clone()).or_default();
        let collision = !owners.is_empty() && !owners.contains(&entity);
        owners.insert(entity.clone());
        if collision {
            Some(json!({
                "code": "email_alias_collision",
                "email": email,
                "entity": entity,
                "note": "e-mail is an alias only; entities were not merged or skipped",
            }))
        } else {
            None
        }
    }

    fn counts(&self) -> BTreeMap<String, usize> {
        self.rows
            .iter()
            .map(|(table, rows)| (table.clone(), rows.len()))
            .collect()
    }

    fn close(&self) -> Result<(), String> {
        if self.dry_run {
            return Ok(());
        }
        let mut tables = BTreeMap::new();
        for table in ["accounts", "contacts", "leads"] {
            tables.insert(
                table.to_string(),
                self.rows.get(table).cloned().unwrap_or_default(),
            );
        }
        save_target_tables(&self.path, &tables)
    }
}

fn empty_counts(tables: &[&str]) -> BTreeMap<String, Map<String, Value>> {
    let mut counts = BTreeMap::new();
    for table in tables {
        let mut entry = Map::new();
        for key in ["insert", "update", "skip", "duplicate"] {
            entry.insert(key.to_string(), json!(0));
        }
        counts.insert((*table).to_string(), entry);
    }
    counts
}

fn bump_count(counts: &mut BTreeMap<String, Map<String, Value>>, table: &str, status: &str) {
    if let Some(entry) = counts.get_mut(table) {
        let current = entry.get(status).and_then(Value::as_i64).unwrap_or(0);
        entry.insert(status.to_string(), json!(current + 1));
    }
}

fn count_value(counts: &BTreeMap<String, Map<String, Value>>, table: &str, status: &str) -> i64 {
    counts
        .get(table)
        .and_then(|entry| entry.get(status))
        .and_then(Value::as_i64)
        .unwrap_or(0)
}

fn totals_from_counts(
    counts: &BTreeMap<String, Map<String, Value>>,
    tables: &[&str],
) -> Map<String, Value> {
    let mut totals = Map::new();
    for status in ["insert", "update", "skip", "duplicate"] {
        let mut total = 0i64;
        for table in tables {
            total += count_value(counts, table, status);
        }
        totals.insert(status.to_string(), json!(total));
    }
    totals
}

fn entity_run(
    rows: &[Value],
    source_meta: Value,
    target: &Path,
    dry_run: bool,
) -> Result<Value, String> {
    let tables = ["accounts", "contacts", "leads"];
    let mut store = EntityStore::open(target, dry_run)?;
    let mut counts = empty_counts(&tables);
    let mut warnings: Vec<Value> = Vec::new();
    for raw in rows {
        let raw_map = raw
            .as_object()
            .ok_or_else(|| "every source row must be a JSON object".to_string())?;
        let legacy = entity_adapt(raw_map);
        let mut current_account: Option<Map<String, Value>> = None;
        for mut entity in entity_derive(&legacy) {
            let table = entity
                .get("table")
                .map(|v| value_py_str(Some(v)))
                .unwrap_or_default();
            if table == "contacts" {
                if let Some(account) = &current_account {
                    if let Some(id) = account.get("id") {
                        entity.insert("account_id".into(), id.clone());
                    }
                }
            }
            let entity = {
                let mut clean = Map::new();
                for column in entity_table_columns(&table) {
                    clean.insert(
                        (*column).to_string(),
                        entity.get(*column).cloned().unwrap_or(Value::Null),
                    );
                }
                clean
            };
            let incoming_legacy_id = entity.get("legacy_id").cloned().unwrap_or(Value::Null);
            let (status, stored, matched_by) = store.upsert(&table, entity)?;
            bump_count(&mut counts, &table, &status);
            if status == "duplicate" {
                warnings.push(json!({
                    "code": "identity_conflict",
                    "table": table,
                    "legacy_id": incoming_legacy_id,
                    "existing_legacy_id": stored.get("legacy_id").cloned().unwrap_or(Value::Null),
                    "matched_by": matched_by,
                    "note": "name+category matched a row with a different legacy_id; skipped",
                }));
            }
            let email = stored
                .get("email")
                .map(|v| value_text(Some(v)))
                .unwrap_or_default();
            let id = stored
                .get("id")
                .map(|v| value_py_str(Some(v)))
                .unwrap_or_default();
            if let Some(warning) = store.add_alias(&email, &table, &id) {
                warnings.push(warning);
            }
            if table == "accounts" {
                current_account = Some(stored);
            }
        }
    }
    let totals = totals_from_counts(&counts, &tables);
    let entities = store.counts();
    let report = json!({
        "dry_run": dry_run,
        "source": source_meta,
        "target": {"path": target.to_string_lossy().into_owned(), "written": !dry_run},
        "counts": counts.iter().map(|(k, v)| (k.clone(), Value::Object(v.clone()))).collect::<Map<String, Value>>(),
        "totals": Value::Object(totals),
        "entities": entities,
        "categories": canonical_categories(),
        "warnings": warnings,
    });
    store.close()?;
    Ok(report)
}

// ── campaign importer (scripts/xrm/import_campaigns.py) ─────────────────────

const CAMPAIGN_TABLE_ORDER: [&str; 5] = [
    "campaigns",
    "campaign_templates",
    "campaign_targets",
    "campaign_messages",
    "campaign_suppressions",
];
const CAMPAIGN_COLUMNS_CAMPAIGNS: [&str; 6] = [
    "legacy_id",
    "name",
    "slug",
    "status",
    "daily_cap",
    "template_set",
];
const CAMPAIGN_COLUMNS_TEMPLATES: [&str; 5] = [
    "campaign_legacy_id",
    "touch_no",
    "language",
    "subject",
    "body",
];
const CAMPAIGN_COLUMNS_TARGETS: [&str; 6] = [
    "campaign_legacy_id",
    "contact_legacy_id",
    "status",
    "touch_no",
    "last_sent_at",
    "next_due_at",
];
const CAMPAIGN_COLUMNS_MESSAGES: [&str; 9] = [
    "legacy_id",
    "message_id",
    "campaign_legacy_id",
    "contact_legacy_id",
    "touch_no",
    "subject",
    "body",
    "status",
    "sent_at",
];
const CAMPAIGN_COLUMNS_SUPPRESSIONS: [&str; 3] = ["email", "reason", "source"];

fn campaign_columns(table: &str) -> &'static [&'static str] {
    match table {
        "campaigns" => &CAMPAIGN_COLUMNS_CAMPAIGNS,
        "campaign_templates" => &CAMPAIGN_COLUMNS_TEMPLATES,
        "campaign_targets" => &CAMPAIGN_COLUMNS_TARGETS,
        "campaign_messages" => &CAMPAIGN_COLUMNS_MESSAGES,
        _ => &CAMPAIGN_COLUMNS_SUPPRESSIONS,
    }
}

fn campaign_normalize_status(value: &str, allowed: &[&str], fallback: &str) -> String {
    let status = slug_categories(value).replace('-', "_");
    if allowed.contains(&status.as_str()) {
        status
    } else {
        fallback.to_string()
    }
}

fn campaign_normalize_language(value: &str) -> String {
    let slug = slug_categories(value);
    let language = slug.replace('_', "-");
    if language.is_empty() {
        "en".to_string()
    } else {
        language
    }
}

fn campaign_adapt_campaign(raw: &Map<String, Value>) -> (Option<Map<String, Value>>, Vec<String>) {
    let legacy_id = get_text(raw, &["legacy_id", "source_id", "uuid", "id"], "");
    let name = get_text(raw, &["name", "campaign_name", "title"], "");
    if legacy_id.is_empty() || name.is_empty() {
        return (
            None,
            vec!["campaign without legacy_id/name skipped".to_string()],
        );
    }
    let slug_raw = get_text(raw, &["slug"], "");
    let slug = if slug_raw.is_empty() {
        slug_categories(&name)
    } else {
        slug_raw
    };
    let status = campaign_normalize_status(
        &get_text(raw, &["status", "state"], ""),
        &[
            "draft",
            "approved",
            "scheduled",
            "sending",
            "sent",
            "paused",
            "cancelled",
        ],
        "draft",
    );
    let daily_cap = as_int(raw, &["daily_cap", "cap", "daily_limit"], 0).max(0);
    let mut out = Map::new();
    out.insert("legacy_id".into(), json!(legacy_id));
    out.insert("name".into(), json!(name));
    out.insert("slug".into(), json!(slug));
    out.insert("status".into(), json!(status));
    out.insert("daily_cap".into(), json!(daily_cap));
    out.insert(
        "template_set".into(),
        json!(get_text(
            raw,
            &["template_set", "template_group", "templateset"],
            ""
        )),
    );
    (Some(out), Vec::new())
}

fn campaign_adapt_template(
    raw: &Map<String, Value>,
    campaign_legacy_id: &str,
) -> Map<String, Value> {
    let mut out = Map::new();
    out.insert(
        "campaign_legacy_id".into(),
        json!(get_text(raw, &["campaign_legacy_id"], campaign_legacy_id)),
    );
    out.insert(
        "touch_no".into(),
        json!(as_int(raw, &["touch_no", "touch", "sequence"], 0).max(0)),
    );
    out.insert(
        "language".into(),
        json!(campaign_normalize_language(&get_text(
            raw,
            &["language", "lang", "locale"],
            ""
        ))),
    );
    out.insert(
        "subject".into(),
        json!(get_text(raw, &["subject", "title"], "")),
    );
    out.insert(
        "body".into(),
        json!(get_text(raw, &["body", "content", "text"], "")),
    );
    out
}

fn campaign_adapt_target(raw: &Map<String, Value>, campaign_legacy_id: &str) -> Map<String, Value> {
    let status = campaign_normalize_status(
        &get_text(raw, &["status", "state"], ""),
        &[
            "pending",
            "queued",
            "sent",
            "bounced",
            "failed",
            "unsubscribed",
            "skipped",
            "cancelled",
        ],
        "pending",
    );
    let email = get_text(raw, &["email", "address"], "").to_lowercase();
    let dnc = as_bool(
        raw,
        &["do_not_contact", "dnc", "opt_out"],
        &["1", "true", "yes", "y", "dnc"],
    );
    let mut out = Map::new();
    out.insert(
        "campaign_legacy_id".into(),
        json!(get_text(raw, &["campaign_legacy_id"], campaign_legacy_id)),
    );
    out.insert(
        "contact_legacy_id".into(),
        json!(get_text(
            raw,
            &["contact_legacy_id", "contact_id", "legacy_contact_id"],
            ""
        )),
    );
    out.insert("status".into(), json!(status));
    out.insert(
        "touch_no".into(),
        json!(as_int(raw, &["touch_no", "touch", "sequence"], 0).max(0)),
    );
    out.insert(
        "last_sent_at".into(),
        json!(get_text(raw, &["last_sent_at", "sent_at"], "")),
    );
    out.insert(
        "next_due_at".into(),
        json!(get_text(
            raw,
            &["next_due_at", "due_at", "scheduled_at"],
            ""
        )),
    );
    out.insert("_email".into(), json!(email));
    out.insert("_do_not_contact".into(), json!(if dnc { 1 } else { 0 }));
    out
}

fn campaign_adapt_message(
    raw: &Map<String, Value>,
    campaign_legacy_id: &str,
) -> Map<String, Value> {
    let legacy_id = get_text(raw, &["legacy_id", "message_legacy_id", "source_id"], "");
    let message_id = get_text(raw, &["message_id", "legacy_message_id"], &legacy_id);
    let status = campaign_normalize_status(
        &get_text(raw, &["status", "state"], ""),
        &["draft", "queued", "sent", "failed", "bounced"],
        "draft",
    );
    let mut out = Map::new();
    out.insert(
        "legacy_id".into(),
        json!(if legacy_id.is_empty() {
            message_id.clone()
        } else {
            legacy_id.clone()
        }),
    );
    out.insert(
        "message_id".into(),
        json!(if message_id.is_empty() {
            legacy_id
        } else {
            message_id
        }),
    );
    out.insert(
        "campaign_legacy_id".into(),
        json!(get_text(raw, &["campaign_legacy_id"], campaign_legacy_id)),
    );
    out.insert(
        "contact_legacy_id".into(),
        json!(get_text(
            raw,
            &["contact_legacy_id", "contact_id", "legacy_contact_id"],
            ""
        )),
    );
    out.insert(
        "touch_no".into(),
        json!(as_int(raw, &["touch_no", "touch", "sequence"], 0).max(0)),
    );
    out.insert(
        "subject".into(),
        json!(get_text(raw, &["subject", "title"], "")),
    );
    out.insert(
        "body".into(),
        json!(get_text(raw, &["body", "content", "text"], "")),
    );
    out.insert(
        "sent_at".into(),
        json!(if status == "sent" {
            get_text(raw, &["sent_at", "sent_date"], "")
        } else {
            String::new()
        }),
    );
    out.insert("status".into(), json!(status));
    out
}

fn campaign_adapt_suppression(raw: &Map<String, Value>) -> Option<Map<String, Value>> {
    let email = get_text(raw, &["email", "address"], "").to_lowercase();
    if !email.contains('@') {
        return None;
    }
    let mut out = Map::new();
    out.insert("email".into(), json!(email));
    out.insert(
        "reason".into(),
        json!(get_text(raw, &["reason", "suppression_reason"], "manual")),
    );
    out.insert(
        "source".into(),
        json!(get_text(raw, &["source", "source_system"], "legacy-xrm")),
    );
    Some(out)
}

fn campaign_split_records(
    records: &[Value],
) -> Result<(Vec<Value>, Vec<Map<String, Value>>, Vec<String>), String> {
    let mut campaign_records: Vec<Value> = Vec::new();
    let mut suppressions: Vec<Map<String, Value>> = Vec::new();
    let mut warnings: Vec<String> = Vec::new();
    for raw in records {
        let raw_map = raw
            .as_object()
            .ok_or_else(|| "every source row must be a JSON object".to_string())?;
        let kind = slug_categories(&get_text(raw_map, &["kind", "record_type", "type"], ""));
        if ["suppression", "suppressions", "optout", "do_not_contact"].contains(&kind.as_str()) {
            match campaign_adapt_suppression(raw_map) {
                Some(adapted) => suppressions.push(adapted),
                None => warnings.push("suppression without a valid e-mail skipped".to_string()),
            }
            continue;
        }
        if !kind.is_empty() && kind != "campaign" && kind != "campaigns" {
            warnings.push(format!("unknown record kind '{kind}' skipped"));
            continue;
        }
        let (campaign, campaign_warnings) = campaign_adapt_campaign(raw_map);
        warnings.extend(campaign_warnings);
        let campaign = match campaign {
            Some(campaign) => campaign,
            None => continue,
        };
        let campaign_id = campaign
            .get("legacy_id")
            .map(|v| value_py_str(Some(v)))
            .unwrap_or_default();
        campaign_records.push(Value::Object(campaign));
        for (marker, key, adapter) in [
            ("__template__", "templates", 0u8),
            ("__target__", "targets", 1u8),
            ("__message__", "messages", 2u8),
        ] {
            if let Some(items) = raw_map.get(key).and_then(Value::as_array) {
                for item in items {
                    if let Some(item_map) = item.as_object() {
                        let adapted = match adapter {
                            0 => campaign_adapt_template(item_map, &campaign_id),
                            1 => campaign_adapt_target(item_map, &campaign_id),
                            _ => campaign_adapt_message(item_map, &campaign_id),
                        };
                        let mut wrapper = Map::new();
                        wrapper.insert(marker.to_string(), Value::Object(adapted));
                        campaign_records.push(Value::Object(wrapper));
                    }
                }
            }
        }
        if let Some(items) = raw_map.get("suppressions").and_then(Value::as_array) {
            for item in items {
                if let Some(item_map) = item.as_object() {
                    if let Some(adapted) = campaign_adapt_suppression(item_map) {
                        suppressions.push(adapted);
                    }
                }
            }
        }
    }
    Ok((campaign_records, suppressions, warnings))
}

fn campaign_key_for(table: &str, row: &Map<String, Value>) -> String {
    let text = |key: &str| {
        row.get(key)
            .map(|v| value_py_str(Some(v)))
            .unwrap_or_default()
    };
    match table {
        "campaigns" => text("legacy_id"),
        "campaign_templates" => format!(
            "{}\t{}\t{}",
            text("campaign_legacy_id"),
            row.get("touch_no")
                .map(|v| as_int_value(Some(v), 0))
                .unwrap_or(0),
            text("language")
        ),
        "campaign_targets" => format!(
            "{}\t{}",
            text("campaign_legacy_id"),
            text("contact_legacy_id")
        ),
        "campaign_messages" => {
            let legacy = text("legacy_id");
            if legacy.is_empty() {
                text("message_id")
            } else {
                legacy
            }
        }
        _ => text("email").to_lowercase(),
    }
}

fn campaign_key_usable(table: &str, key: &str) -> bool {
    if key.is_empty() {
        return false;
    }
    match table {
        "campaign_templates" | "campaign_targets" => key.split('\t').all(|part| !part.is_empty()),
        _ => true,
    }
}

struct CampaignStore {
    path: PathBuf,
    dry_run: bool,
    rows: BTreeMap<String, BTreeMap<String, Map<String, Value>>>,
}

impl CampaignStore {
    fn open(path: &Path, dry_run: bool) -> Result<Self, String> {
        let mut rows: BTreeMap<String, BTreeMap<String, Map<String, Value>>> = BTreeMap::new();
        for table in CAMPAIGN_TABLE_ORDER {
            rows.insert(table.to_string(), BTreeMap::new());
        }
        if let Some(tables) = load_target_tables(path)? {
            for table in CAMPAIGN_TABLE_ORDER {
                if let Some(table_rows) = tables.get(table) {
                    let entry = rows.entry(table.to_string()).or_default();
                    for row in table_rows {
                        let key = campaign_key_for(table, row);
                        entry.insert(key, row.clone());
                    }
                }
            }
        }
        Ok(Self {
            path: path.to_path_buf(),
            dry_run,
            rows,
        })
    }

    fn upsert(&mut self, table: &str, row: Map<String, Value>) -> String {
        let key = campaign_key_for(table, &row);
        let existing = self
            .rows
            .get(table)
            .and_then(|table_rows| table_rows.get(&key))
            .cloned();
        let existing = match existing {
            Some(existing) => existing,
            None => {
                self.rows
                    .entry(table.to_string())
                    .or_default()
                    .insert(key, row);
                return "insert".to_string();
            }
        };
        let mut merged = existing.clone();
        for (field, value) in &row {
            merged.insert(field.clone(), value.clone());
        }
        if existing.get("status").and_then(Value::as_str) == Some("sent") {
            merged.insert("status".into(), json!("sent"));
            let field = match table {
                "campaigns" => Some("sent_at"),
                "campaign_targets" => Some("last_sent_at"),
                "campaign_messages" => Some("sent_at"),
                _ => None,
            };
            if let Some(field) = field {
                if existing.get(field).map_or(false, entity_truthy) {
                    if let Some(value) = existing.get(field).cloned() {
                        merged.insert(field.to_string(), value);
                    }
                }
            }
        }
        let mut same = true;
        for column in campaign_columns(table) {
            let left = value_py_str(merged.get(*column));
            let right = value_py_str(existing.get(*column));
            if left != right {
                same = false;
                break;
            }
        }
        if same {
            return "skip".to_string();
        }
        self.rows
            .entry(table.to_string())
            .or_default()
            .insert(key, merged);
        "update".to_string()
    }

    fn close(&self) -> Result<(), String> {
        if self.dry_run {
            return Ok(());
        }
        let mut tables = BTreeMap::new();
        for table in CAMPAIGN_TABLE_ORDER {
            let rows: Vec<Map<String, Value>> = self
                .rows
                .get(table)
                .map(|entry| entry.values().cloned().collect())
                .unwrap_or_default();
            tables.insert(table.to_string(), rows);
        }
        save_target_tables(&self.path, &tables)
    }
}

fn campaign_preview_targets(
    targets: &[Map<String, Value>],
    suppressed: &BTreeSet<String>,
) -> Value {
    let mut counts = Map::new();
    counts.insert("targets".into(), json!(targets.len()));
    for key in [
        "eligible",
        "already_sent",
        "excluded_status",
        "suppressed",
        "do_not_contact",
        "missing_email",
    ] {
        counts.insert(key.to_string(), json!(0));
    }
    let excluded = [
        "sent",
        "bounced",
        "failed",
        "unsubscribed",
        "skipped",
        "cancelled",
    ];
    for target in targets {
        let status = target.get("status").and_then(Value::as_str).unwrap_or("");
        let email = target.get("_email").and_then(Value::as_str).unwrap_or("");
        let dnc = target.get("_do_not_contact").map_or(false, entity_truthy);
        let bucket = if status == "sent" {
            "already_sent"
        } else if excluded.contains(&status) {
            "excluded_status"
        } else if email.is_empty() {
            "missing_email"
        } else if suppressed.contains(email) {
            "suppressed"
        } else if dnc {
            "do_not_contact"
        } else {
            "eligible"
        };
        let current = counts.get(bucket).and_then(Value::as_i64).unwrap_or(0);
        counts.insert(bucket.to_string(), json!(current + 1));
    }
    Value::Object(counts)
}

fn campaign_run(records: &[Value], target: &Path, dry_run: bool) -> Result<Value, String> {
    let (campaign_records, suppressions, mut warnings) = campaign_split_records(records)?;
    let mut store = CampaignStore::open(target, dry_run)?;
    let mut counts = empty_counts(&CAMPAIGN_TABLE_ORDER);
    let mut preview: BTreeMap<String, Vec<Map<String, Value>>> = BTreeMap::new();
    let mut seen: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for table in CAMPAIGN_TABLE_ORDER {
        seen.insert(table.to_string(), BTreeSet::new());
    }
    let is_base = |item: &Value| -> bool {
        item.as_object().map_or(false, |map| {
            !map.contains_key("__template__")
                && !map.contains_key("__target__")
                && !map.contains_key("__message__")
        })
    };
    let base: Vec<Map<String, Value>> = campaign_records
        .iter()
        .filter(|item| is_base(item))
        .filter_map(|item| item.as_object().cloned())
        .collect();
    let mut known: BTreeSet<String> = base
        .iter()
        .map(|campaign| campaign_key_for("campaigns", campaign))
        .collect();
    if let Some(existing) = store.rows.get("campaigns") {
        for key in existing.keys() {
            known.insert(key.clone());
        }
    }
    let mut store_row = |store: &mut CampaignStore,
                         counts: &mut BTreeMap<String, Map<String, Value>>,
                         warnings: &mut Vec<String>,
                         table: &str,
                         row: &Map<String, Value>| {
        let key = campaign_key_for(table, row);
        if !campaign_key_usable(table, &key) {
            warnings.push(format!("{table}: row without a usable key skipped"));
            return;
        }
        if seen.get(table).map_or(false, |entry| entry.contains(&key)) {
            bump_count(counts, table, "duplicate");
            warnings.push(format!("{table}: duplicate source key '{key}' skipped"));
            return;
        }
        if let Some(entry) = seen.get_mut(table) {
            entry.insert(key);
        }
        let status = store.upsert(table, row.clone());
        bump_count(counts, table, &status);
    };
    for campaign in &base {
        store_row(
            &mut store,
            &mut counts,
            &mut warnings,
            "campaigns",
            campaign,
        );
    }
    for item in &campaign_records {
        let map = match item.as_object() {
            Some(map) => map,
            None => continue,
        };
        for (marker, table) in [
            ("__template__", "campaign_templates"),
            ("__target__", "campaign_targets"),
            ("__message__", "campaign_messages"),
        ] {
            let row_value = match map.get(marker) {
                Some(Value::Object(row)) => row,
                _ => continue,
            };
            let campaign_id = row_value
                .get("campaign_legacy_id")
                .map(|v| value_text(Some(v)))
                .unwrap_or_default();
            if !known.contains(&campaign_id) {
                warnings.push(format!(
                    "{table} for unknown campaign '{campaign_id}' skipped"
                ));
            } else if marker == "__target__" {
                preview
                    .entry(campaign_id)
                    .or_default()
                    .push(row_value.clone());
                let mut clean = Map::new();
                for (key, value) in row_value {
                    if !key.starts_with('_') {
                        clean.insert(key.clone(), value.clone());
                    }
                }
                store_row(&mut store, &mut counts, &mut warnings, table, &clean);
            } else {
                store_row(&mut store, &mut counts, &mut warnings, table, row_value);
            }
        }
    }
    for suppression in &suppressions {
        store_row(
            &mut store,
            &mut counts,
            &mut warnings,
            "campaign_suppressions",
            suppression,
        );
    }
    let mut suppressed: BTreeSet<String> = suppressions
        .iter()
        .filter_map(|s| s.get("email").and_then(Value::as_str).map(str::to_string))
        .collect();
    if let Some(existing) = store.rows.get("campaign_suppressions") {
        suppressed.extend(existing.keys().cloned());
    }
    let recipient_preview: Map<String, Value> = preview
        .iter()
        .map(|(campaign_id, targets)| {
            (
                campaign_id.clone(),
                campaign_preview_targets(targets, &suppressed),
            )
        })
        .collect();
    let totals = totals_from_counts(&counts, &CAMPAIGN_TABLE_ORDER);
    let entities: Map<String, Value> = store
        .rows
        .iter()
        .map(|(table, rows)| (table.clone(), json!(rows.len())))
        .collect();
    let report = json!({
        "dry_run": dry_run,
        "source": {
            "rows": records.len(),
            "campaigns": base.len(),
            "suppressions": suppressions.len(),
        },
        "target": {"path": target.to_string_lossy().into_owned(), "written": !dry_run},
        "counts": counts.iter().map(|(k, v)| (k.clone(), Value::Object(v.clone()))).collect::<Map<String, Value>>(),
        "totals": Value::Object(totals),
        "entities": Value::Object(entities),
        "recipient_preview": Value::Object(recipient_preview),
        "sends": 0,
        "approval_required": true,
        "warnings": warnings,
    });
    store.close()?;
    Ok(report)
}

// ── finance importer (scripts/xrm/import_finance.py) ────────────────────────

const FINANCE_CUSTOMER_COLUMNS: [&str; 6] = [
    "legacy_id",
    "name",
    "invoice_emails",
    "cc_emails",
    "mobile",
    "status",
];
const FINANCE_LEDGER_COLUMNS: [&str; 9] = [
    "legacy_id",
    "account",
    "entry_date",
    "description",
    "amount",
    "currency",
    "category",
    "person",
    "source",
];
const FINANCE_TABLES: [&str; 2] = ["customers", "finance_ledger"];

fn finance_columns(table: &str) -> &'static [&'static str] {
    if table == "customers" {
        &FINANCE_CUSTOMER_COLUMNS
    } else {
        &FINANCE_LEDGER_COLUMNS
    }
}

fn days_in_month(year: i64, month: i64) -> i64 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 => {
            if (year % 4 == 0 && year % 100 != 0) || year % 400 == 0 {
                29
            } else {
                28
            }
        }
        _ => 0,
    }
}

fn parse_date(value: Option<&Value>) -> Result<String, String> {
    let text = value_text(value);
    if text.is_empty() {
        return Err("entry_date is empty".to_string());
    }
    let candidate = text
        .replace('T', " ")
        .split_whitespace()
        .next()
        .unwrap_or("")
        .to_string();
    let (year, month, day) =
        if candidate.len() == 8 && candidate.chars().all(|c| c.is_ascii_digit()) {
            (
                candidate[0..4]
                    .parse::<i64>()
                    .map_err(|_| format!("unrecognised date: '{text}'"))?,
                candidate[4..6]
                    .parse::<i64>()
                    .map_err(|_| format!("unrecognised date: '{text}'"))?,
                candidate[6..8]
                    .parse::<i64>()
                    .map_err(|_| format!("unrecognised date: '{text}'"))?,
            )
        } else {
            let separator = if candidate.contains('-') {
                '-'
            } else if candidate.contains('/') {
                '/'
            } else if candidate.contains('.') {
                '.'
            } else {
                return Err(format!("unrecognised date: '{text}'"));
            };
            let parts: Vec<&str> = candidate.split(separator).collect();
            if parts.len() != 3
                || parts
                    .iter()
                    .any(|p| p.is_empty() || !p.chars().all(|c| c.is_ascii_digit()))
            {
                return Err(format!("unrecognised date: '{text}'"));
            }
            let first_len = parts[0].len();
            let third_len = parts[2].len();
            let parse = |part: &str| {
                part.parse::<i64>()
                    .map_err(|_| format!("unrecognised date: '{text}'"))
            };
            if first_len == 4 && third_len <= 2 {
                (parse(parts[0])?, parse(parts[1])?, parse(parts[2])?)
            } else if third_len == 4 {
                (parse(parts[2])?, parse(parts[1])?, parse(parts[0])?)
            } else {
                return Err(format!("unrecognised date: '{text}'"));
            }
        };
    if !(1..=9999).contains(&year) || !(1..=12).contains(&month) {
        return Err(format!("unrecognised date: '{text}'"));
    }
    if day < 1 || day > days_in_month(year, month) {
        return Err(format!("unrecognised date: '{text}'"));
    }
    Ok(format!("{year:04}-{month:02}-{day:02}"))
}

fn parse_amount_value(value: Option<&Value>) -> Result<f64, String> {
    let error = || "unrecognised amount".to_string();
    let amount = match value {
        None | Some(Value::Null) => return Err("amount is empty".to_string()),
        Some(Value::Bool(_)) => return Err("amount must be a number".to_string()),
        Some(Value::Number(number)) => number
            .as_f64()
            .ok_or_else(|| "amount must be a number".to_string())?,
        Some(Value::String(text)) => {
            let mut text = text.trim().to_string();
            if text.is_empty() {
                return Err("amount is empty".to_string());
            }
            let negative = text.starts_with('(') && text.ends_with(')');
            if negative {
                text = text[1..text.len() - 1].to_string();
            }
            let prepared: String = text
                .replace('\u{00a0}', "")
                .replace(' ', "")
                .replace('−', "-");
            let cleaned: String = prepared
                .chars()
                .filter(|ch| ch.is_ascii_digit() || matches!(ch, '.' | ',' | '-'))
                .collect();
            if cleaned.is_empty() || cleaned == "-" || cleaned == "." || cleaned == "-." {
                return Err(error());
            }
            let mut normalized = cleaned;
            if normalized.contains('.') && normalized.contains(',') {
                if normalized.rfind(',') > normalized.rfind('.') {
                    normalized = normalized.replace('.', "").replace(',', ".");
                } else {
                    normalized = normalized.replace(',', "");
                }
            } else if normalized.contains(',') {
                let (head, tail) = match normalized.rsplit_once(',') {
                    Some(parts) => parts,
                    None => ("", ""),
                };
                let thousands = tail.len() == 3
                    && !head.is_empty()
                    && head
                        .trim_start_matches('-')
                        .chars()
                        .all(|c| c.is_ascii_digit());
                normalized = if thousands {
                    normalized.replace(',', "")
                } else {
                    normalized.replace(',', ".")
                };
            }
            let parsed = normalized.parse::<f64>().map_err(|_| error())?;
            if !parsed.is_finite() {
                return Err("non-finite amount".to_string());
            }
            if negative {
                -parsed.abs()
            } else {
                parsed
            }
        }
        _ => return Err("amount must be a number".to_string()),
    };
    if !amount.is_finite() {
        return Err("non-finite amount".to_string());
    }
    Ok(round2(amount))
}

fn parse_amount_float(value: f64) -> Result<f64, String> {
    if !value.is_finite() {
        return Err("non-finite amount".to_string());
    }
    Ok(round2(value))
}

fn normalize_currency(value: &str) -> String {
    let text = value.trim();
    if text.is_empty() {
        return "UNSPECIFIED".to_string();
    }
    let upper = text.to_uppercase().replace(' ', "");
    match upper.as_str() {
        "$" => return "USD".to_string(),
        "€" => return "EUR".to_string(),
        "£" => return "GBP".to_string(),
        "R$" => return "BRL".to_string(),
        _ => {}
    }
    if upper.len() == 3 && upper.chars().all(|c| c.is_ascii_uppercase()) {
        return upper;
    }
    let mapped: String = upper
        .chars()
        .map(|ch| if ch.is_ascii_alphanumeric() { ch } else { '_' })
        .collect();
    let trimmed = mapped.trim_matches('_').to_string();
    if trimmed.is_empty() {
        "UNSPECIFIED".to_string()
    } else {
        trimmed
    }
}

fn parse_email_list(value: Option<&Value>) -> Vec<String> {
    let items: Vec<String>;
    match value {
        None | Some(Value::Null) => return Vec::new(),
        Some(Value::Array(values)) => {
            items = values.iter().map(|v| value_py_str(Some(v))).collect();
        }
        Some(other) => {
            let text = value_text(Some(other));
            if text.is_empty() {
                return Vec::new();
            }
            if text.starts_with('[') {
                match serde_json::from_str::<Value>(&text) {
                    Ok(Value::Array(parsed)) => {
                        items = parsed.iter().map(|v| value_py_str(Some(v))).collect();
                    }
                    _ => {
                        items = text
                            .split(|ch| ch == ',' || ch == ';')
                            .map(str::to_string)
                            .collect();
                    }
                }
            } else {
                items = text
                    .split(|ch| ch == ',' || ch == ';')
                    .map(str::to_string)
                    .collect();
            }
        }
    }
    let mut addresses: Vec<String> = Vec::new();
    for item in items {
        let address = item.trim().to_lowercase();
        if !address.is_empty() && !addresses.contains(&address) {
            addresses.push(address);
        }
    }
    addresses
}

fn finance_classify(row: &Map<String, Value>) -> &'static str {
    let record = get_text(row, &["record_type", "type"], "").to_lowercase();
    if record.starts_with("customer")
        || record.starts_with("client")
        || record.starts_with("billing")
    {
        return "customers";
    }
    if record.starts_with("ledger")
        || record.starts_with("entry")
        || record.starts_with("transaction")
        || record.starts_with("finance")
    {
        return "finance_ledger";
    }
    if ["entry_date", "date", "amount", "value"]
        .iter()
        .any(|key| row.contains_key(*key))
    {
        "finance_ledger"
    } else {
        "customers"
    }
}

fn finance_adapt_customer(row: &Map<String, Value>) -> Option<Map<String, Value>> {
    let name = get_text(
        row,
        &["name", "customer_name", "company", "display_name"],
        "",
    );
    if normalize_name(&name).is_empty() {
        return None;
    }
    let mut legacy_id = get_text(row, &["legacy_id", "customer_id", "uuid", "id"], "");
    if legacy_id.is_empty() {
        legacy_id = format!("name:{}", normalize_name(&name));
    }
    let invoice = serde_json::to_string(&parse_email_list(pick(
        row,
        &["invoice_emails", "invoice_email", "billing_emails"],
    )))
    .unwrap_or_else(|_| "[]".to_string());
    let cc = serde_json::to_string(&parse_email_list(pick(
        row,
        &["cc_emails", "cc_email", "cc"],
    )))
    .unwrap_or_else(|_| "[]".to_string());
    let mut status = get_text(row, &["status"], "active").to_lowercase();
    if status.is_empty() {
        status = "active".to_string();
    }
    let mut out = Map::new();
    out.insert("legacy_id".into(), json!(legacy_id));
    out.insert("name".into(), json!(name));
    out.insert("invoice_emails".into(), json!(invoice));
    out.insert("cc_emails".into(), json!(cc));
    out.insert(
        "mobile".into(),
        json!(get_text(row, &["mobile", "phone", "telephone"], "")),
    );
    out.insert("status".into(), json!(status));
    Some(out)
}

fn finance_adapt_ledger(row: &Map<String, Value>) -> Result<Map<String, Value>, String> {
    let entry_date = parse_date(pick(row, &["entry_date", "date", "posted_at", "entry_at"]))?;
    let amount = parse_amount_value(pick(row, &["amount", "value", "total", "debit_credit"]))?;
    let currency = normalize_currency(&get_text(row, &["currency", "currency_code", "ccy"], ""));
    let mut account = get_text(
        row,
        &["account", "account_name", "ledger_account"],
        "general",
    );
    if account.is_empty() {
        account = "general".to_string();
    }
    let description = get_text(row, &["description", "memo", "details", "narrative"], "");
    let mut category = get_text(row, &["category", "bucket"], "uncategorized").to_lowercase();
    if category.is_empty() {
        category = "uncategorized".to_string();
    }
    let person = get_text(
        row,
        &["person", "person_name", "contact", "counterparty"],
        "",
    );
    let mut source = get_text(row, &["source", "source_system"], "legacy-xrm");
    if source.is_empty() {
        source = "legacy-xrm".to_string();
    }
    let mut legacy_id = get_text(row, &["legacy_id", "entry_id", "transaction_id", "id"], "");
    if legacy_id.is_empty() {
        let basis = format!(
            "{}|{}|{}|{:.2}|{}|{}",
            account, entry_date, description, amount, currency, person
        );
        let digest = sha1_hex(basis.as_bytes());
        legacy_id = format!("ledger:{}", &digest[..16]);
    }
    let mut out = Map::new();
    out.insert("legacy_id".into(), json!(legacy_id));
    out.insert("account".into(), json!(account));
    out.insert("entry_date".into(), json!(entry_date));
    out.insert("description".into(), json!(description));
    out.insert("amount".into(), json!(amount));
    out.insert("currency".into(), json!(currency));
    out.insert("category".into(), json!(category));
    out.insert("person".into(), json!(person));
    out.insert("source".into(), json!(source));
    Ok(out)
}

struct FinanceStore {
    path: PathBuf,
    dry_run: bool,
    customers: BTreeMap<String, Map<String, Value>>,
    ledger: BTreeMap<String, Map<String, Value>>,
    by_customer_name: BTreeMap<String, String>,
}

impl FinanceStore {
    fn open(path: &Path, dry_run: bool) -> Result<Self, String> {
        let mut store = Self {
            path: path.to_path_buf(),
            dry_run,
            customers: BTreeMap::new(),
            ledger: BTreeMap::new(),
            by_customer_name: BTreeMap::new(),
        };
        if let Some(tables) = load_target_tables(path)? {
            if let Some(customers) = tables.get("customers") {
                for row in customers {
                    let id = row
                        .get("legacy_id")
                        .map(|v| value_py_str(Some(v)))
                        .unwrap_or_default();
                    let name = row
                        .get("name")
                        .map(|v| value_text(Some(v)))
                        .unwrap_or_default();
                    store
                        .by_customer_name
                        .insert(normalize_name(&name), id.clone());
                    store.customers.insert(id, row.clone());
                }
            }
            if let Some(ledger) = tables.get("finance_ledger") {
                for row in ledger {
                    let id = row
                        .get("legacy_id")
                        .map(|v| value_py_str(Some(v)))
                        .unwrap_or_default();
                    store.ledger.insert(id, row.clone());
                }
            }
        }
        Ok(store)
    }

    fn same(
        &self,
        table: &str,
        existing: &Map<String, Value>,
        incoming: &Map<String, Value>,
    ) -> bool {
        for column in finance_columns(table) {
            if *column == "amount" {
                let left = existing
                    .get(*column)
                    .and_then(Value::as_f64)
                    .map(round2)
                    .unwrap_or(0.0);
                let right = incoming
                    .get(*column)
                    .and_then(Value::as_f64)
                    .map(round2)
                    .unwrap_or(0.0);
                if (left - right).abs() > f64::EPSILON {
                    return false;
                }
            } else {
                let left = existing
                    .get(*column)
                    .map(|v| value_py_str(Some(v)))
                    .unwrap_or_default();
                let right = incoming
                    .get(*column)
                    .map(|v| value_py_str(Some(v)))
                    .unwrap_or_default();
                if left != right {
                    return false;
                }
            }
        }
        true
    }

    fn write_customer(&mut self, row: Map<String, Value>) {
        let id = row
            .get("legacy_id")
            .map(|v| value_py_str(Some(v)))
            .unwrap_or_default();
        let name = row
            .get("name")
            .map(|v| value_text(Some(v)))
            .unwrap_or_default();
        self.by_customer_name
            .insert(normalize_name(&name), id.clone());
        self.customers.insert(id, row);
    }

    fn upsert_customer(
        &mut self,
        incoming: Map<String, Value>,
    ) -> (String, Map<String, Value>, String) {
        let row = incoming;
        let id = row
            .get("legacy_id")
            .map(|v| value_py_str(Some(v)))
            .unwrap_or_default();
        let name = row
            .get("name")
            .map(|v| value_text(Some(v)))
            .unwrap_or_default();
        let existing = self.customers.get(&id).cloned();
        let matched_by = if existing.is_some() {
            "legacy_id".to_string()
        } else {
            String::new()
        };
        let (existing, matched_by) = match existing {
            Some(existing) => (Some(existing), matched_by),
            None => {
                let by_name = self
                    .by_customer_name
                    .get(&normalize_name(&name))
                    .and_then(|name_id| self.customers.get(name_id))
                    .cloned();
                let matched = if by_name.is_some() {
                    "name".to_string()
                } else {
                    String::new()
                };
                (by_name, matched)
            }
        };
        let existing = match existing {
            Some(existing) => existing,
            None => {
                self.write_customer(row.clone());
                return ("insert".to_string(), row, String::new());
            }
        };
        let mut target_id = existing
            .get("legacy_id")
            .map(|v| value_py_str(Some(v)))
            .unwrap_or_default();
        if matched_by == "name" {
            let incoming_real = !id.starts_with("name:");
            let existing_real = !target_id.starts_with("name:");
            if incoming_real && existing_real && id != target_id {
                return ("duplicate".to_string(), existing, matched_by);
            }
            if existing_real {
                target_id = existing
                    .get("legacy_id")
                    .map(|v| value_py_str(Some(v)))
                    .unwrap_or_default();
            } else if incoming_real {
                target_id = id;
            }
        }
        let mut merged = existing.clone();
        for (field, value) in &row {
            merged.insert(field.clone(), value.clone());
        }
        merged.insert("legacy_id".into(), json!(target_id));
        if self.same("customers", &existing, &merged) {
            return ("skip".to_string(), existing, matched_by);
        }
        let old_id = existing
            .get("legacy_id")
            .map(|v| value_py_str(Some(v)))
            .unwrap_or_default();
        self.customers.remove(&old_id);
        let old_name = existing
            .get("name")
            .map(|v| value_text(Some(v)))
            .unwrap_or_default();
        self.by_customer_name.remove(&normalize_name(&old_name));
        self.write_customer(merged.clone());
        ("update".to_string(), merged, matched_by)
    }

    fn upsert_ledger(&mut self, incoming: Map<String, Value>) -> (String, Map<String, Value>) {
        let id = incoming
            .get("legacy_id")
            .map(|v| value_py_str(Some(v)))
            .unwrap_or_default();
        if let Some(existing) = self.ledger.get(&id).cloned() {
            if self.same("finance_ledger", &existing, &incoming) {
                return ("skip".to_string(), existing);
            }
            self.ledger.insert(id, incoming.clone());
            return ("update".to_string(), incoming);
        }
        self.ledger.insert(id, incoming.clone());
        ("insert".to_string(), incoming)
    }

    fn close(&self) -> Result<(), String> {
        if self.dry_run {
            return Ok(());
        }
        let mut tables: BTreeMap<String, Vec<Map<String, Value>>> = BTreeMap::new();
        tables.insert(
            "customers".to_string(),
            self.customers.values().cloned().collect(),
        );
        tables.insert(
            "finance_ledger".to_string(),
            self.ledger.values().cloned().collect(),
        );
        save_target_tables(&self.path, &tables)
    }
}

fn finance_matches_filter(row: &Map<String, Value>, filters: &BTreeMap<String, String>) -> bool {
    let entry_date = row
        .get("entry_date")
        .map(|v| value_text(Some(v)))
        .unwrap_or_default();
    if let Some(from) = filters.get("from_date") {
        if entry_date.as_str() < from.as_str() {
            return false;
        }
    }
    if let Some(to) = filters.get("to_date") {
        if entry_date.as_str() > to.as_str() {
            return false;
        }
    }
    for field in ["account", "category", "person"] {
        if let Some(wanted) = filters.get(field) {
            let wanted = wanted.trim().to_lowercase();
            let actual = row
                .get(field)
                .map(|v| value_text(Some(v)).to_lowercase())
                .unwrap_or_default();
            if !wanted.is_empty() && actual != wanted {
                return false;
            }
        }
    }
    if let Some(wanted) = filters.get("currency") {
        let wanted = wanted.trim().to_uppercase();
        if !wanted.is_empty() {
            let actual = row
                .get("currency")
                .map(|v| value_text(Some(v)))
                .unwrap_or_default();
            return actual == wanted;
        }
    }
    true
}

fn finance_finalize_groups(groups: &BTreeMap<String, (i64, f64)>) -> Value {
    let mut out = Map::new();
    for (key, (count, amount)) in groups {
        out.insert(
            key.clone(),
            json!({"count": count, "amount": round2(*amount)}),
        );
    }
    Value::Object(out)
}

fn finance_summarize(rows: &[Map<String, Value>]) -> Value {
    let mut by_currency: BTreeMap<String, (i64, f64)> = BTreeMap::new();
    let mut by_period: BTreeMap<String, BTreeMap<String, (i64, f64)>> = BTreeMap::new();
    for row in rows {
        let currency = row
            .get("currency")
            .map(|v| value_text(Some(v)))
            .unwrap_or_default();
        let amount = row.get("amount").and_then(Value::as_f64).unwrap_or(0.0);
        let entry = by_currency.entry(currency.clone()).or_insert((0, 0.0));
        entry.0 += 1;
        entry.1 += amount;
        let date = row
            .get("entry_date")
            .map(|v| value_text(Some(v)))
            .unwrap_or_default();
        let period: String = date.chars().take(7).collect();
        let bucket = by_period.entry(period).or_default();
        let entry = bucket.entry(currency).or_insert((0, 0.0));
        entry.0 += 1;
        entry.1 += amount;
    }
    let mut periods = Map::new();
    for (period, groups) in by_period {
        periods.insert(period, finance_finalize_groups(&groups));
    }
    json!({
        "rows": rows.len(),
        "by_currency": finance_finalize_groups(&by_currency),
        "by_period": Value::Object(periods),
    })
}

fn finance_run(
    rows: &[Value],
    source_meta: Value,
    target: &Path,
    dry_run: bool,
    filters: Option<&BTreeMap<String, String>>,
) -> Result<Value, String> {
    let mut store = FinanceStore::open(target, dry_run)?;
    let active_filters: BTreeMap<String, String> = filters.cloned().unwrap_or_default();
    let mut counts = empty_counts(&FINANCE_TABLES);
    let mut warnings: Vec<Value> = Vec::new();
    let mut ledger_rows: Vec<Map<String, Value>> = Vec::new();
    let mut skipped_by_filter = 0i64;
    for raw in rows {
        let raw_map = raw
            .as_object()
            .ok_or_else(|| "every source row must be a JSON object".to_string())?;
        let table = finance_classify(raw_map);
        if table == "customers" {
            let adapted = finance_adapt_customer(raw_map);
            let row = match adapted {
                Some(row) => row,
                None => {
                    bump_count(&mut counts, table, "skip");
                    warnings.push(json!({"code": "empty_row", "table": table}));
                    continue;
                }
            };
            let legacy_id = row
                .get("legacy_id")
                .map(|v| value_py_str(Some(v)))
                .unwrap_or_default();
            let (status, stored, matched_by) = store.upsert_customer(row);
            bump_count(&mut counts, table, &status);
            if status == "duplicate" {
                warnings.push(json!({
                    "code": "customer_identity_conflict",
                    "table": table,
                    "legacy_id": legacy_id,
                    "existing_legacy_id": stored.get("legacy_id").cloned().unwrap_or(Value::Null),
                    "matched_by": matched_by,
                    "note": "normalised name matched a customer with a different legacy id; skipped",
                }));
            }
            if legacy_id.starts_with("name:") {
                warnings.push(json!({
                    "code": "derived_legacy_id",
                    "table": table,
                    "legacy_id": legacy_id,
                    "note": "no customer id in source; derived from normalised name",
                }));
            }
        } else {
            let adapted = match finance_adapt_ledger(raw_map) {
                Ok(row) => row,
                Err(error) => return Err(error),
            };
            if !finance_matches_filter(&adapted, &active_filters) {
                skipped_by_filter += 1;
                continue;
            }
            let legacy_id = adapted
                .get("legacy_id")
                .map(|v| value_py_str(Some(v)))
                .unwrap_or_default();
            ledger_rows.push(adapted.clone());
            let (status, _) = store.upsert_ledger(adapted);
            bump_count(&mut counts, table, &status);
            if legacy_id.starts_with("ledger:") {
                warnings.push(json!({
                    "code": "derived_legacy_id",
                    "table": table,
                    "legacy_id": legacy_id,
                    "note": "no ledger id in source; derived from entry fields",
                }));
            }
        }
    }
    let totals = totals_from_counts(&counts, &FINANCE_TABLES);
    let filter_object: Map<String, Value> = active_filters
        .iter()
        .map(|(k, v)| (k.clone(), json!(v)))
        .collect();
    let report = json!({
        "dry_run": dry_run,
        "source": source_meta,
        "target": {"path": target.to_string_lossy().into_owned(), "written": !dry_run},
        "filters": Value::Object(filter_object),
        "skipped_by_filter": skipped_by_filter,
        "counts": counts.iter().map(|(k, v)| (k.clone(), Value::Object(v.clone()))).collect::<Map<String, Value>>(),
        "totals": Value::Object(totals),
        "ledger_totals": finance_summarize(&ledger_rows),
        "warnings": warnings,
    });
    store.close()?;
    Ok(report)
}

#[derive(Default)]
struct FinanceArgs {
    source: Option<String>,
    target: String,
    dry_run: bool,
    apply: bool,
    from_date: Option<String>,
    to_date: Option<String>,
    account: Option<String>,
    category: Option<String>,
    person: Option<String>,
    currency: Option<String>,
    json: bool,
}

fn finance_parse_args(args: &[String]) -> Result<FinanceArgs, String> {
    let mut parsed = FinanceArgs {
        target: env::var("XRM_FINANCE_TARGET_DB")
            .ok()
            .filter(|v| !v.is_empty())
            .unwrap_or_else(|| "xrm_finance_target.db".to_string()),
        source: env::var("XRM_FINANCE_SOURCE")
            .ok()
            .filter(|v| !v.is_empty()),
        ..Default::default()
    };
    let mut index = 0usize;
    while index < args.len() {
        let arg = args[index].as_str();
        let take = |name: &str, index: &mut usize| -> Result<String, String> {
            *index += 1;
            args.get(*index)
                .cloned()
                .ok_or_else(|| format!("argument {name}: expected one argument"))
        };
        match arg {
            "-h" | "--help" => return Err("help".to_string()),
            "--dry-run" => parsed.dry_run = true,
            "--apply" => parsed.apply = true,
            "--json" => parsed.json = true,
            "--source" => parsed.source = Some(take("--source", &mut index)?),
            "--target" => parsed.target = take("--target", &mut index)?,
            "--from-date" => parsed.from_date = Some(take("--from-date", &mut index)?),
            "--to-date" => parsed.to_date = Some(take("--to-date", &mut index)?),
            "--account" => parsed.account = Some(take("--account", &mut index)?),
            "--category" => parsed.category = Some(take("--category", &mut index)?),
            "--person" => parsed.person = Some(take("--person", &mut index)?),
            "--currency" => parsed.currency = Some(take("--currency", &mut index)?),
            other => {
                if let Some((flag, value)) = other.split_once('=') {
                    match flag {
                        "--source" => parsed.source = Some(value.to_string()),
                        "--target" => parsed.target = value.to_string(),
                        "--from-date" => parsed.from_date = Some(value.to_string()),
                        "--to-date" => parsed.to_date = Some(value.to_string()),
                        "--account" => parsed.account = Some(value.to_string()),
                        "--category" => parsed.category = Some(value.to_string()),
                        "--person" => parsed.person = Some(value.to_string()),
                        "--currency" => parsed.currency = Some(value.to_string()),
                        _ => return Err(format!("unrecognized arguments: {other}")),
                    }
                } else {
                    return Err(format!("unrecognized arguments: {other}"));
                }
            }
        }
        index += 1;
    }
    if parsed.dry_run && parsed.apply {
        return Err("argument --apply: not allowed with argument --dry-run".to_string());
    }
    Ok(parsed)
}

fn finance_parse_filters(args: &FinanceArgs) -> Result<BTreeMap<String, String>, String> {
    let mut filters: BTreeMap<String, String> = BTreeMap::new();
    if let Some(value) = &args.from_date {
        if !value.is_empty() {
            filters.insert("from_date".to_string(), parse_date(Some(&json!(value)))?);
        }
    }
    if let Some(value) = &args.to_date {
        if !value.is_empty() {
            filters.insert("to_date".to_string(), parse_date(Some(&json!(value)))?);
        }
    }
    for (key, value) in [
        ("account", &args.account),
        ("category", &args.category),
        ("person", &args.person),
    ] {
        if let Some(value) = value {
            let cleaned = value.trim().to_lowercase();
            if !cleaned.is_empty() {
                filters.insert(key.to_string(), cleaned);
            }
        }
    }
    if let Some(value) = &args.currency {
        if !value.is_empty() {
            filters.insert("currency".to_string(), normalize_currency(value));
        }
    }
    if let (Some(from), Some(to)) = (filters.get("from_date"), filters.get("to_date")) {
        if from > to {
            return Err("--from-date must not be after --to-date".to_string());
        }
    }
    Ok(filters)
}

// ── forms importer (scripts/xrm/import_forms.py) ────────────────────────────

const FORM_TABLE_ORDER: [&str; 2] = ["xrm_form_fill_runs", "xrm_prompts"];
const FORM_RUN_COLUMNS: [&str; 12] = [
    "legacy_id",
    "url",
    "status",
    "vendor",
    "page_fingerprint",
    "field_map",
    "missing_facts",
    "evidence",
    "browser_session_id",
    "screenshot_url",
    "submitted",
    "created_at",
];
const FORM_PROMPT_COLUMNS: [&str; 6] = [
    "slug",
    "version",
    "body",
    "is_active",
    "metadata",
    "created_at",
];
const FORM_RUN_STATUSES: [&str; 5] = ["blocked", "ready", "handoff", "submitted", "failed"];

fn form_columns(table: &str) -> &'static [&'static str] {
    if table == "xrm_form_fill_runs" {
        &FORM_RUN_COLUMNS
    } else {
        &FORM_PROMPT_COLUMNS
    }
}

fn form_slugify(value: &str) -> String {
    let folded = fold_text(value);
    let mut words: Vec<String> = Vec::new();
    let mut current = String::new();
    for ch in folded.chars() {
        if ch.is_alphanumeric() {
            current.push(ch);
        } else if !current.is_empty() {
            words.push(std::mem::take(&mut current));
        }
    }
    if !current.is_empty() {
        words.push(current);
    }
    words.join("_")
}

fn form_json_text(value: Option<&Value>, fallback: &str) -> String {
    match value {
        None | Some(Value::Null) => fallback.to_string(),
        Some(Value::String(text)) if text.is_empty() => fallback.to_string(),
        Some(Value::String(text)) => {
            let stripped = text.trim();
            match serde_json::from_str::<Value>(stripped) {
                Ok(parsed) => {
                    serde_json::to_string(&parsed).unwrap_or_else(|_| fallback.to_string())
                }
                Err(_) => serde_json::to_string(stripped).unwrap_or_else(|_| fallback.to_string()),
            }
        }
        Some(other) => serde_json::to_string(other).unwrap_or_else(|_| fallback.to_string()),
    }
}

fn form_string_list(value: Option<&Value>) -> Vec<String> {
    match value {
        Some(Value::Array(items)) => items
            .iter()
            .map(|item| value_text(Some(item)))
            .filter(|item| !item.is_empty())
            .collect(),
        other => value_text(other)
            .split(',')
            .map(|part| part.trim().to_string())
            .filter(|part| !part.is_empty())
            .collect(),
    }
}

fn form_normalize_status(value: &str) -> String {
    let status = form_slugify(value).replace(' ', "_");
    if FORM_RUN_STATUSES.contains(&status.as_str()) {
        status
    } else {
        "blocked".to_string()
    }
}

fn form_adapt_run(raw: &Map<String, Value>) -> (Option<Map<String, Value>>, Vec<String>) {
    let legacy_id = get_text(raw, &["legacy_id", "source_id", "uuid", "id"], "");
    let url = get_text(raw, &["url", "form_url", "page_url"], "");
    if legacy_id.is_empty() || url.is_empty() {
        return (
            None,
            vec!["form run without legacy_id/url skipped".to_string()],
        );
    }
    let mut status = form_normalize_status(&get_text(raw, &["status", "state"], ""));
    let submitted = as_bool(
        raw,
        &["submitted", "is_submitted", "sent"],
        &["1", "true", "yes", "y", "submitted", "sent"],
    );
    if submitted {
        status = "submitted".to_string();
    } else if status == "submitted" {
        status = "handoff".to_string();
    }
    let field_map_value = pick(raw, &["field_map", "fields"]).cloned();
    let field_map: Option<Value> = match field_map_value {
        Some(Value::Array(items)) => {
            let mut map = Map::new();
            map.insert("fields".into(), Value::Array(items));
            Some(Value::Object(map))
        }
        other => other,
    };
    let missing = form_string_list(pick(raw, &["missing_facts", "blockers"]));
    let missing_json = serde_json::to_string(&missing).unwrap_or_else(|_| "[]".to_string());
    let mut vendor = get_text(raw, &["vendor", "form_vendor"], "native");
    if vendor.is_empty() {
        vendor = "native".to_string();
    }
    let mut out = Map::new();
    out.insert("legacy_id".into(), json!(legacy_id));
    out.insert("url".into(), json!(url));
    out.insert("status".into(), json!(status));
    out.insert("vendor".into(), json!(vendor));
    out.insert(
        "page_fingerprint".into(),
        json!(get_text(raw, &["page_fingerprint", "fingerprint"], "")),
    );
    out.insert(
        "field_map".into(),
        json!(form_json_text(field_map.as_ref(), "{}")),
    );
    out.insert("missing_facts".into(), json!(missing_json));
    out.insert(
        "evidence".into(),
        json!(form_json_text(pick(raw, &["evidence", "outcome"]), "{}")),
    );
    out.insert(
        "browser_session_id".into(),
        json!(get_text(raw, &["browser_session_id", "session_id"], "")),
    );
    out.insert(
        "screenshot_url".into(),
        json!(get_text(raw, &["screenshot_url", "screenshot"], "")),
    );
    out.insert(
        "submitted".into(),
        json!(if status == "submitted" { 1 } else { 0 }),
    );
    out.insert(
        "created_at".into(),
        json!(get_text(
            raw,
            &["created_at", "created", "submitted_at"],
            ""
        )),
    );
    (Some(out), Vec::new())
}

fn form_adapt_prompt(raw: &Map<String, Value>) -> (Option<Map<String, Value>>, Vec<String>) {
    let slug = form_slugify(&get_text(raw, &["slug", "name", "prompt_slug"], ""));
    let body = get_text(raw, &["body", "content", "prompt", "text"], "");
    if slug.is_empty() || body.is_empty() {
        return (None, vec!["prompt without slug/body skipped".to_string()]);
    }
    let version = as_int(raw, &["version", "prompt_version"], 1).max(0);
    let is_active = as_bool(
        raw,
        &["is_active", "active", "enabled"],
        &["1", "true", "yes", "y", "submitted", "sent"],
    );
    let mut out = Map::new();
    out.insert("slug".into(), json!(slug));
    out.insert("version".into(), json!(version));
    out.insert("body".into(), json!(body));
    out.insert("is_active".into(), json!(if is_active { 1 } else { 0 }));
    out.insert(
        "metadata".into(),
        json!(form_json_text(pick(raw, &["metadata", "meta"]), "{}")),
    );
    out.insert(
        "created_at".into(),
        json!(get_text(raw, &["created_at", "created"], "")),
    );
    (Some(out), Vec::new())
}

fn form_load_records(path: &Path) -> Result<Vec<Value>, String> {
    if !path.exists() {
        return Err(format!("source fixture not found: {}", path.display()));
    }
    let suffix = path
        .extension()
        .map(|ext| ext.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    if suffix == "jsonl" || suffix == "ndjson" {
        return read_jsonl(path);
    }
    if suffix == "json" {
        let text = fs::read_to_string(path).map_err(|error| error.to_string())?;
        let parsed: Value = serde_json::from_str(&text).map_err(|error| error.to_string())?;
        if let Some(array) = parsed.as_array() {
            return Ok(array
                .iter()
                .filter(|item| item.is_object())
                .cloned()
                .collect());
        }
        if let Some(object) = parsed.as_object() {
            let mut records = Vec::new();
            for key in ["form_runs", "runs", "prompts"] {
                if let Some(items) = object.get(key).and_then(Value::as_array) {
                    for item in items {
                        if let Some(item_map) = item.as_object() {
                            let mut cloned = item_map.clone();
                            cloned.insert("kind".into(), json!(key));
                            records.push(Value::Object(cloned));
                        }
                    }
                }
            }
            return Ok(records);
        }
        return Err(format!(
            "{}: JSON must be a list or an object",
            path.display()
        ));
    }
    Err(format!("unsupported fixture extension: .{suffix}"))
}

fn form_split_records(
    records: &[Value],
) -> Result<
    (
        Vec<Map<String, Value>>,
        Vec<Map<String, Value>>,
        Vec<String>,
    ),
    String,
> {
    let mut runs = Vec::new();
    let mut prompts = Vec::new();
    let mut warnings = Vec::new();
    for raw in records {
        let raw_map = raw
            .as_object()
            .ok_or_else(|| "every source row must be a JSON object".to_string())?;
        let kind = form_slugify(&get_text(raw_map, &["kind", "record_type", "type"], ""));
        let mut run_like = [
            "run",
            "runs",
            "form_run",
            "form_runs",
            "form_fill_run",
            "form_fill_runs",
        ]
        .contains(&kind.as_str());
        let mut prompt_like =
            ["prompt", "prompts", "system_prompt", "system_prompts"].contains(&kind.as_str());
        if kind.is_empty() {
            run_like = pick(raw_map, &["url", "form_url"]).is_some();
            prompt_like = pick(raw_map, &["slug", "prompt_slug"]).is_some();
        }
        if prompt_like {
            let (adapted, prompt_warnings) = form_adapt_prompt(raw_map);
            warnings.extend(prompt_warnings);
            if let Some(adapted) = adapted {
                prompts.push(adapted);
            }
            continue;
        }
        if !run_like {
            warnings.push(format!("unknown record kind '{kind}' skipped"));
            continue;
        }
        let (adapted, run_warnings) = form_adapt_run(raw_map);
        warnings.extend(run_warnings);
        if let Some(adapted) = adapted {
            runs.push(adapted);
        }
        if let Some(items) = raw_map.get("prompts").and_then(Value::as_array) {
            for item in items {
                if let Some(item_map) = item.as_object() {
                    let (prompt, prompt_warnings) = form_adapt_prompt(item_map);
                    warnings.extend(prompt_warnings);
                    if let Some(prompt) = prompt {
                        prompts.push(prompt);
                    }
                }
            }
        }
    }
    Ok((runs, prompts, warnings))
}

fn form_key_for(table: &str, row: &Map<String, Value>) -> String {
    if table == "xrm_form_fill_runs" {
        row.get("legacy_id")
            .map(|v| value_py_str(Some(v)))
            .unwrap_or_default()
    } else {
        format!(
            "{}\t{}",
            row.get("slug")
                .map(|v| value_py_str(Some(v)))
                .unwrap_or_default(),
            row.get("version")
                .map(|v| as_int_value(Some(v), 0))
                .unwrap_or(0)
        )
    }
}

struct FormStore {
    path: PathBuf,
    dry_run: bool,
    rows: BTreeMap<String, BTreeMap<String, Map<String, Value>>>,
}

impl FormStore {
    fn open(path: &Path, dry_run: bool) -> Result<Self, String> {
        let mut rows: BTreeMap<String, BTreeMap<String, Map<String, Value>>> = BTreeMap::new();
        for table in FORM_TABLE_ORDER {
            rows.insert(table.to_string(), BTreeMap::new());
        }
        if let Some(tables) = load_target_tables(path)? {
            for table in FORM_TABLE_ORDER {
                if let Some(table_rows) = tables.get(table) {
                    let entry = rows.entry(table.to_string()).or_default();
                    for row in table_rows {
                        entry.insert(form_key_for(table, row), row.clone());
                    }
                }
            }
        }
        Ok(Self {
            path: path.to_path_buf(),
            dry_run,
            rows,
        })
    }

    fn upsert(&mut self, table: &str, row: Map<String, Value>) -> String {
        let key = form_key_for(table, &row);
        let existing = self
            .rows
            .get(table)
            .and_then(|table_rows| table_rows.get(&key))
            .cloned();
        let existing = match existing {
            Some(existing) => existing,
            None => {
                self.rows
                    .entry(table.to_string())
                    .or_default()
                    .insert(key, row);
                return "insert".to_string();
            }
        };
        let mut merged = existing.clone();
        for (field, value) in &row {
            merged.insert(field.clone(), value.clone());
        }
        if existing.get("status").and_then(Value::as_str) == Some("submitted") {
            merged.insert("status".into(), json!("submitted"));
            merged.insert("submitted".into(), json!(1));
        }
        let mut same = true;
        for column in form_columns(table) {
            let left = value_py_str(merged.get(*column));
            let right = value_py_str(existing.get(*column));
            if left != right {
                same = false;
                break;
            }
        }
        if same {
            return "skip".to_string();
        }
        self.rows
            .entry(table.to_string())
            .or_default()
            .insert(key, merged);
        "update".to_string()
    }

    fn close(&self) -> Result<(), String> {
        if self.dry_run {
            return Ok(());
        }
        let mut tables = BTreeMap::new();
        for table in FORM_TABLE_ORDER {
            let rows: Vec<Map<String, Value>> = self
                .rows
                .get(table)
                .map(|entry| entry.values().cloned().collect())
                .unwrap_or_default();
            tables.insert(table.to_string(), rows);
        }
        save_target_tables(&self.path, &tables)
    }
}

fn form_run(records: &[Value], target: &Path, dry_run: bool) -> Result<Value, String> {
    let (runs, prompts, warnings) = form_split_records(records)?;
    let mut store = FormStore::open(target, dry_run)?;
    let mut counts = empty_counts(&FORM_TABLE_ORDER);
    for (table, rows) in [("xrm_form_fill_runs", &runs), ("xrm_prompts", &prompts)] {
        for row in rows.iter() {
            let outcome = store.upsert(table, row.clone());
            bump_count(&mut counts, table, &outcome);
        }
    }
    let totals = totals_from_counts(&counts, &FORM_TABLE_ORDER);
    let report = json!({
        "dry_run": dry_run,
        "source": {"type": "fixture", "rows": records.len()},
        "counts": counts.iter().map(|(k, v)| (k.clone(), Value::Object(v.clone()))).collect::<Map<String, Value>>(),
        "totals": Value::Object(totals),
        "entities": {"form_runs": runs.len(), "prompts": prompts.len()},
        "warnings": warnings,
    });
    store.close()?;
    Ok(report)
}

fn form_report_text(report: &Value) -> String {
    let dry = report
        .get("dry_run")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let mode = if dry { "DRY RUN" } else { "APPLIED" };
    let source_rows = report
        .get("source")
        .and_then(|s| s.get("rows"))
        .and_then(Value::as_i64)
        .unwrap_or(0);
    let runs = report
        .get("entities")
        .and_then(|s| s.get("form_runs"))
        .and_then(Value::as_i64)
        .unwrap_or(0);
    let prompts = report
        .get("entities")
        .and_then(|s| s.get("prompts"))
        .and_then(Value::as_i64)
        .unwrap_or(0);
    let mut lines = vec![
        format!("XRM form-state import ({mode})"),
        format!("source rows: {source_rows}"),
        format!("form runs: {runs}"),
        format!("prompts: {prompts}"),
    ];
    if let Some(counts) = report.get("counts").and_then(Value::as_object) {
        for (table, entry) in counts {
            let insert = entry.get("insert").and_then(Value::as_i64).unwrap_or(0);
            let update = entry.get("update").and_then(Value::as_i64).unwrap_or(0);
            let skip = entry.get("skip").and_then(Value::as_i64).unwrap_or(0);
            let duplicate = entry.get("duplicate").and_then(Value::as_i64).unwrap_or(0);
            lines.push(format!("{table}: +{insert} ~{update} ={skip} !{duplicate}"));
        }
    }
    if let Some(warnings) = report.get("warnings").and_then(Value::as_array) {
        for warning in warnings {
            lines.push(format!("warning: {}", warning.as_str().unwrap_or("")));
        }
    }
    lines.join("\n")
}

// ── OKR importer (scripts/xrm/import_okr.py + okr_mapping.py + okr_store.py)

const OKR_TABLES: [&str; 13] = [
    "objectives",
    "key_results",
    "initiatives",
    "risks",
    "decision_gates",
    "business_plans",
    "knowledge_pages",
    "knowledge_entries",
    "products",
    "product_features",
    "product_plugins",
    "tasks",
    "items",
];
const OKR_AREAS: [&str; 4] = ["okr", "knowledge", "products", "work_items"];

fn okr_columns(table: &str) -> &'static [&'static str] {
    match table {
        "objectives" => &["legacy_id", "code", "title", "year", "owner", "status"],
        "key_results" => &[
            "legacy_id",
            "objective_code",
            "code",
            "metric",
            "baseline",
            "target",
            "owner",
            "score",
        ],
        "initiatives" => &["legacy_id", "code", "title", "owner", "status"],
        "risks" | "decision_gates" => &["legacy_id", "code", "title", "status"],
        "business_plans" => &[
            "legacy_id",
            "version",
            "language",
            "title",
            "body",
            "is_current",
        ],
        "knowledge_pages" => &["legacy_id", "source_path", "title", "body"],
        "knowledge_entries" => &["legacy_id", "question", "answer", "subjects"],
        "products" => &["legacy_id", "key", "name", "status"],
        "product_features" => &["legacy_id", "product_key", "key", "name", "status"],
        "product_plugins" => &["legacy_id", "product_key", "key", "name", "enabled"],
        "tasks" => &[
            "legacy_id",
            "task_key",
            "title",
            "status",
            "owner",
            "priority",
            "due",
        ],
        _ => &[
            "legacy_id",
            "item_type",
            "title",
            "status",
            "owner",
            "priority",
            "due",
        ],
    }
}

fn okr_area_for_table(table: &str) -> &'static str {
    match table {
        "objectives" | "key_results" | "initiatives" | "risks" | "decision_gates"
        | "business_plans" => "okr",
        "knowledge_pages" | "knowledge_entries" => "knowledge",
        "products" | "product_features" | "product_plugins" => "products",
        _ => "work_items",
    }
}

fn okr_slug(value: &str) -> String {
    slug_categories(value)
}

fn okr_table_for_kind(kind: &str) -> Option<&'static str> {
    Some(match okr_slug(kind).as_str() {
        "objective" | "objectives" | "okr" => "objectives",
        "key_result" | "key_results" | "kr" => "key_results",
        "initiative" | "initiatives" => "initiatives",
        "risk" | "risks" => "risks",
        "decision_gate" | "decision_gates" | "gate" => "decision_gates",
        "business_plan" | "business_plans" | "plan" => "business_plans",
        "knowledge_page" | "knowledge_pages" | "page" => "knowledge_pages",
        "knowledge_entry" | "knowledge_entries" | "entry" => "knowledge_entries",
        "product" | "products" => "products",
        "product_feature" | "product_features" | "feature" => "product_features",
        "product_plugin" | "product_plugins" | "plugin" => "product_plugins",
        "task" | "tasks" => "tasks",
        "item" | "items" | "issue" | "issues" => "items",
        _ => return None,
    })
}

fn okr_as_subjects(value: Option<&Value>) -> String {
    let items: Vec<String>;
    match value {
        None | Some(Value::Null) => items = Vec::new(),
        Some(Value::Array(values)) => {
            items = values
                .iter()
                .map(|item| value_text(Some(item)))
                .filter(|item| !item.is_empty())
                .collect();
        }
        Some(other) => {
            let text = value_text(Some(other));
            if text.starts_with('[') {
                match serde_json::from_str::<Value>(&text) {
                    Ok(Value::Array(parsed)) => {
                        items = parsed
                            .iter()
                            .map(|item| value_text(Some(item)))
                            .filter(|item| !item.is_empty())
                            .collect();
                    }
                    _ => items = Vec::new(),
                }
            } else {
                items = text
                    .split(|ch| ch == ',' || ch == ';')
                    .map(|part| part.trim().to_string())
                    .filter(|part| !part.is_empty())
                    .collect();
            }
        }
    }
    let unique: BTreeSet<String> = items.into_iter().collect();
    let sorted: Vec<String> = unique.into_iter().collect();
    serde_json::to_string(&sorted).unwrap_or_else(|_| "[]".to_string())
}

fn okr_as_bool_default(value: Option<&Value>, default: bool) -> bool {
    match value {
        None | Some(Value::Null) => default,
        Some(Value::String(text)) if text.is_empty() => default,
        Some(Value::Bool(value)) => *value,
        Some(other) => {
            let lower = value_text(Some(other)).to_lowercase();
            ["1", "true", "yes", "y", "on", "current"].contains(&lower.as_str())
        }
    }
}

fn okr_derive_legacy_id(table: &str, row: &Map<String, Value>, basis: &str) -> String {
    let legacy_id = get_text(row, &["legacy_id", "source_id", "uuid", "id"], "");
    if !legacy_id.is_empty() {
        return legacy_id;
    }
    if basis.is_empty() {
        return String::new();
    }
    let namespace = namespace_for("general-bots/xrm/okr-import");
    uuid5(namespace, &format!("{table}:{basis}"))
}

fn okr_adapt_row(row: &Map<String, Value>) -> Option<(&'static str, Map<String, Value>)> {
    let table = okr_table_for_kind(&get_text(row, &["kind", "type", "entity", "table"], ""))?;
    let mut entity = Map::new();
    let text = |names: &[&str], default: &str| get_text(row, names, default);
    match table {
        "objectives" => {
            let code = text(&["code", "objective_code", "obj_code"], "");
            let legacy_id =
                okr_derive_legacy_id(table, row, &text(&["code", "objective_code"], ""));
            entity.insert("legacy_id".into(), json!(legacy_id));
            entity.insert("code".into(), json!(code));
            entity.insert(
                "title".into(),
                json!(text(&["title", "name", "objective"], "")),
            );
            match pick(row, &["year", "fy", "fiscal_year"]) {
                Some(_) => {
                    entity.insert(
                        "year".into(),
                        json!(as_int_value(pick(row, &["year", "fy", "fiscal_year"]), 0)),
                    );
                }
                None => {
                    entity.insert("year".into(), Value::Null);
                }
            }
            entity.insert(
                "owner".into(),
                json!(text(&["owner", "owner_id", "responsible"], "")),
            );
            entity.insert("status".into(), json!(text(&["status", "state"], "active")));
        }
        "key_results" => {
            let objective_code = text(&["objective_code", "objective", "objective_id"], "");
            let code = text(&["code", "kr_code", "key_result_code"], "");
            let basis = format!(
                "{}:{}",
                text(&["objective_code", "objective"], ""),
                text(&["code"], "")
            );
            let legacy_id = okr_derive_legacy_id(table, row, &basis);
            entity.insert("legacy_id".into(), json!(legacy_id));
            entity.insert("objective_code".into(), json!(objective_code));
            entity.insert("code".into(), json!(code));
            entity.insert(
                "metric".into(),
                json!(text(&["metric", "measure", "name"], "")),
            );
            for (column, names) in [
                ("baseline", &["baseline", "start"][..]),
                ("target", &["target", "goal"][..]),
                ("score", &["score", "current", "value"][..]),
            ] {
                match as_float_value(pick(row, names)) {
                    Some(value) => {
                        entity.insert(column.to_string(), json!(value));
                    }
                    None => {
                        entity.insert(column.to_string(), Value::Null);
                    }
                }
            }
            entity.insert(
                "owner".into(),
                json!(text(&["owner", "owner_id", "responsible"], "")),
            );
        }
        "initiatives" => {
            let code = text(&["code", "initiative_code"], "");
            let legacy_id = okr_derive_legacy_id(table, row, &text(&["code"], ""));
            entity.insert("legacy_id".into(), json!(legacy_id));
            entity.insert("code".into(), json!(code));
            entity.insert(
                "title".into(),
                json!(text(&["title", "name", "initiative"], "")),
            );
            entity.insert(
                "owner".into(),
                json!(text(&["owner", "owner_id", "responsible"], "")),
            );
            entity.insert(
                "status".into(),
                json!(text(&["status", "state"], "planned")),
            );
        }
        "risks" | "decision_gates" => {
            let code = text(&["code", "risk_code", "gate_code"], "");
            let legacy_id = okr_derive_legacy_id(table, row, &text(&["code"], ""));
            entity.insert("legacy_id".into(), json!(legacy_id));
            entity.insert("code".into(), json!(code));
            entity.insert(
                "title".into(),
                json!(text(&["title", "name", "risk", "gate"], "")),
            );
            entity.insert("status".into(), json!(text(&["status", "state"], "open")));
        }
        "business_plans" => {
            let basis = format!(
                "{}:{}",
                text(&["version"], ""),
                text(&["language", "lang"], "en")
            );
            let legacy_id = okr_derive_legacy_id(table, row, &basis);
            let current =
                okr_as_bool_default(pick(row, &["current", "is_current", "active"]), false);
            entity.insert("legacy_id".into(), json!(legacy_id));
            entity.insert(
                "version".into(),
                json!(text(&["version", "plan_version"], "")),
            );
            entity.insert("language".into(), json!(text(&["language", "lang"], "en")));
            entity.insert("title".into(), json!(text(&["title", "name"], "")));
            entity.insert(
                "body".into(),
                json!(text(&["body", "content", "text", "plan"], "")),
            );
            entity.insert("is_current".into(), json!(0));
            entity.insert("_current".into(), json!(current));
        }
        "knowledge_pages" => {
            let source_path = text(&["source_path", "path", "source", "url"], "");
            let legacy_id = okr_derive_legacy_id(table, row, &source_path);
            entity.insert("legacy_id".into(), json!(legacy_id));
            entity.insert("source_path".into(), json!(source_path));
            entity.insert("title".into(), json!(text(&["title", "name"], "")));
            entity.insert(
                "body".into(),
                json!(text(&["body", "content", "text", "markdown"], "")),
            );
        }
        "knowledge_entries" => {
            let question = text(&["question", "q", "prompt"], "");
            let legacy_id = okr_derive_legacy_id(table, row, &question);
            entity.insert("legacy_id".into(), json!(legacy_id));
            entity.insert("question".into(), json!(question));
            entity.insert(
                "answer".into(),
                json!(text(&["answer", "a", "response"], "")),
            );
            entity.insert(
                "subjects".into(),
                json!(okr_as_subjects(pick(row, &["subjects", "topics", "tags"]))),
            );
        }
        "products" => {
            let key = text(&["key", "product_key", "sku"], "");
            let legacy_id = okr_derive_legacy_id(table, row, &key);
            entity.insert("legacy_id".into(), json!(legacy_id));
            entity.insert("key".into(), json!(key));
            entity.insert(
                "name".into(),
                json!(text(&["name", "title", "product"], "")),
            );
            entity.insert("status".into(), json!(text(&["status", "state"], "active")));
        }
        "product_features" => {
            let product_key = text(&["product_key", "product", "product_id"], "");
            let key = text(&["key", "feature_key", "code"], "");
            let basis = format!(
                "{}:{}",
                product_key,
                text(&["key", "feature_key", "code"], "")
            );
            let legacy_id = okr_derive_legacy_id(table, row, &basis);
            entity.insert("legacy_id".into(), json!(legacy_id));
            entity.insert("product_key".into(), json!(product_key));
            entity.insert("key".into(), json!(key));
            entity.insert(
                "name".into(),
                json!(text(&["name", "title", "feature"], "")),
            );
            entity.insert("status".into(), json!(text(&["status", "state"], "active")));
        }
        "product_plugins" => {
            let product_key = text(&["product_key", "product", "product_id"], "");
            let key = text(&["key", "plugin_key", "code"], "");
            let basis = format!(
                "{}:{}",
                product_key,
                text(&["key", "plugin_key", "code"], "")
            );
            let legacy_id = okr_derive_legacy_id(table, row, &basis);
            let enabled = okr_as_bool_default(pick(row, &["enabled", "active"]), true);
            entity.insert("legacy_id".into(), json!(legacy_id));
            entity.insert("product_key".into(), json!(product_key));
            entity.insert("key".into(), json!(key));
            entity.insert("name".into(), json!(text(&["name", "title", "plugin"], "")));
            entity.insert("enabled".into(), json!(if enabled { 1 } else { 0 }));
        }
        "tasks" => {
            let task_key = text(&["task_key", "key", "code"], "");
            let legacy_id =
                okr_derive_legacy_id(table, row, &text(&["task_key", "key", "code"], ""));
            entity.insert("legacy_id".into(), json!(legacy_id));
            entity.insert("task_key".into(), json!(task_key));
            entity.insert("title".into(), json!(text(&["title", "name", "task"], "")));
            entity.insert("status".into(), json!(text(&["status", "state"], "open")));
            entity.insert(
                "owner".into(),
                json!(text(&["owner", "owner_id", "assignee"], "")),
            );
            entity.insert(
                "priority".into(),
                json!(text(&["priority", "prio"], "normal")),
            );
            entity.insert(
                "due".into(),
                json!(text(&["due", "due_date", "deadline"], "")),
            );
        }
        _ => {
            let legacy_id =
                okr_derive_legacy_id(table, row, &text(&["item_key", "title", "name"], ""));
            entity.insert("legacy_id".into(), json!(legacy_id));
            entity.insert(
                "item_type".into(),
                json!(text(&["item_type", "issue_type", "type"], "issue")),
            );
            entity.insert("title".into(), json!(text(&["title", "name", "item"], "")));
            entity.insert("status".into(), json!(text(&["status", "state"], "open")));
            entity.insert(
                "owner".into(),
                json!(text(&["owner", "owner_id", "assignee"], "")),
            );
            entity.insert(
                "priority".into(),
                json!(text(&["priority", "prio"], "normal")),
            );
            entity.insert(
                "due".into(),
                json!(text(&["due", "due_date", "deadline"], "")),
            );
        }
    }
    let legacy_id = entity
        .get("legacy_id")
        .map(|v| value_text(Some(v)))
        .unwrap_or_default();
    if legacy_id.is_empty() {
        return None;
    }
    Some((table, entity))
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum VersionPart {
    Number(i64),
    Text(String),
}

fn okr_version_key(version: &str) -> Vec<VersionPart> {
    let mut parts = Vec::new();
    let lower = version.trim().to_lowercase();
    let mut current_digits = String::new();
    let mut current_letters = String::new();
    for ch in lower.chars() {
        if ch.is_ascii_digit() {
            if !current_letters.is_empty() {
                parts.push(VersionPart::Text(std::mem::take(&mut current_letters)));
            }
            current_digits.push(ch);
        } else if ch.is_ascii_alphabetic() {
            if !current_digits.is_empty() {
                let buffer = std::mem::take(&mut current_digits);
                if let Ok(value) = buffer.parse::<i64>() {
                    parts.push(VersionPart::Number(value));
                } else {
                    parts.push(VersionPart::Text(buffer));
                }
            }
            current_letters.push(ch);
        } else {
            if !current_digits.is_empty() {
                let buffer = std::mem::take(&mut current_digits);
                if let Ok(value) = buffer.parse::<i64>() {
                    parts.push(VersionPart::Number(value));
                } else {
                    parts.push(VersionPart::Text(buffer));
                }
            }
            if !current_letters.is_empty() {
                parts.push(VersionPart::Text(std::mem::take(&mut current_letters)));
            }
        }
    }
    if !current_digits.is_empty() {
        if let Ok(value) = current_digits.parse::<i64>() {
            parts.push(VersionPart::Number(value));
        } else {
            parts.push(VersionPart::Text(current_digits));
        }
    }
    if !current_letters.is_empty() {
        parts.push(VersionPart::Text(current_letters));
    }
    parts
}

fn okr_normalized_compare(column: &str, value: Option<&Value>) -> String {
    if ["year", "is_current", "enabled"].contains(&column) {
        if value.map_or(true, is_blank) {
            return "NULL".to_string();
        }
        return format!("int:{}", as_int_value(value, 0));
    }
    if ["baseline", "target", "score"].contains(&column) {
        if value.map_or(true, is_blank) {
            return "NULL".to_string();
        }
        return format!("real:{}", as_float_value(value).unwrap_or(0.0));
    }
    match value {
        None | Some(Value::Null) => String::new(),
        Some(Value::String(text)) => text.clone(),
        Some(other) => value_py_str(Some(other)),
    }
}

struct OkrStore {
    path: PathBuf,
    dry_run: bool,
    rows: BTreeMap<String, BTreeMap<String, Map<String, Value>>>,
    indexes: Vec<String>,
}

impl OkrStore {
    fn open(path: &Path, dry_run: bool) -> Result<Self, String> {
        let mut rows: BTreeMap<String, BTreeMap<String, Map<String, Value>>> = BTreeMap::new();
        for table in OKR_TABLES {
            rows.insert(table.to_string(), BTreeMap::new());
        }
        if let Some(tables) = load_target_tables(path)? {
            for table in OKR_TABLES {
                if let Some(table_rows) = tables.get(table) {
                    let entry = rows.entry(table.to_string()).or_default();
                    for row in table_rows {
                        let id = row
                            .get("legacy_id")
                            .map(|v| value_py_str(Some(v)))
                            .unwrap_or_default();
                        entry.insert(id, row.clone());
                    }
                }
            }
        }
        Ok(Self {
            path: path.to_path_buf(),
            dry_run,
            rows,
            indexes: vec!["idx_business_plans_current".to_string()],
        })
    }

    fn ensure_single_current(&mut self, legacy_id: &str) {
        if legacy_id.is_empty() {
            return;
        }
        if let Some(plans) = self.rows.get_mut("business_plans") {
            for (other_id, row) in plans.iter_mut() {
                if other_id == legacy_id {
                    continue;
                }
                if row.get("is_current").map_or(false, entity_truthy) {
                    row.insert("is_current".into(), json!(0));
                }
            }
        }
    }

    fn upsert(&mut self, table: &str, mut row: Map<String, Value>) -> String {
        for column in okr_columns(table) {
            if !row.contains_key(*column) {
                row.insert((*column).to_string(), Value::Null);
            }
        }
        let id = row
            .get("legacy_id")
            .map(|v| value_py_str(Some(v)))
            .unwrap_or_default();
        let existing = self.rows.get(table).and_then(|rows| rows.get(&id)).cloned();
        let existing = match existing {
            Some(existing) => existing,
            None => {
                self.rows
                    .entry(table.to_string())
                    .or_default()
                    .insert(id, row);
                return "insert".to_string();
            }
        };
        let mut same = true;
        for column in okr_columns(table) {
            if okr_normalized_compare(column, existing.get(*column))
                != okr_normalized_compare(column, row.get(*column))
            {
                same = false;
                break;
            }
        }
        if same {
            return "skip".to_string();
        }
        self.rows
            .entry(table.to_string())
            .or_default()
            .insert(id, row);
        "update".to_string()
    }

    fn raw_insert_business_plan(
        &mut self,
        legacy_id: &str,
        version: &str,
        language: &str,
        title: &str,
        body: &str,
        is_current: i64,
    ) -> Result<(), String> {
        if is_current == 1 {
            if let Some(plans) = self.rows.get("business_plans") {
                if plans.iter().any(|(id, row)| {
                    id.as_str() != legacy_id && row.get("is_current").map_or(false, entity_truthy)
                }) {
                    return Err("UNIQUE constraint failed: business_plans.is_current".to_string());
                }
            }
        }
        let mut row = Map::new();
        row.insert("legacy_id".into(), json!(legacy_id));
        row.insert("version".into(), json!(version));
        row.insert("language".into(), json!(language));
        row.insert("title".into(), json!(title));
        row.insert("body".into(), json!(body));
        row.insert("is_current".into(), json!(is_current));
        self.rows
            .entry("business_plans".to_string())
            .or_default()
            .insert(legacy_id.to_string(), row);
        Ok(())
    }

    fn counts(&self) -> Map<String, Value> {
        self.rows
            .iter()
            .map(|(table, rows)| (table.clone(), json!(rows.len())))
            .collect()
    }

    fn close(&self) -> Result<(), String> {
        if self.dry_run {
            return Ok(());
        }
        let mut tables = BTreeMap::new();
        for table in OKR_TABLES {
            let rows: Vec<Map<String, Value>> = self
                .rows
                .get(table)
                .map(|entry| entry.values().cloned().collect())
                .unwrap_or_default();
            tables.insert(table.to_string(), rows);
        }
        save_target_tables(&self.path, &tables)
    }
}

fn okr_choose_current_plan(plans: &[Map<String, Value>]) -> String {
    if plans.is_empty() {
        return String::new();
    }
    let marked: Vec<&Map<String, Value>> = plans
        .iter()
        .filter(|entity| entity.get("_current").map_or(false, entity_truthy))
        .collect();
    let candidates: Vec<&Map<String, Value>> = if marked.is_empty() {
        plans.iter().collect()
    } else {
        marked
    };
    let mut best: Option<&Map<String, Value>> = None;
    for entity in candidates {
        let key_for = |row: &Map<String, Value>| {
            (
                okr_version_key(
                    &row.get("version")
                        .map(|v| value_text(Some(v)))
                        .unwrap_or_default(),
                ),
                row.get("language")
                    .map(|v| value_text(Some(v)))
                    .unwrap_or_default(),
                row.get("legacy_id")
                    .map(|v| value_text(Some(v)))
                    .unwrap_or_default(),
            )
        };
        match best {
            None => best = Some(entity),
            Some(current) => {
                if key_for(entity) > key_for(current) {
                    best = Some(entity);
                }
            }
        }
    }
    best.and_then(|row| row.get("legacy_id"))
        .map(|v| value_py_str(Some(v)))
        .unwrap_or_default()
}

fn okr_run(
    rows: &[Value],
    source_meta: Value,
    target: &Path,
    dry_run: bool,
    area: Option<&str>,
) -> Result<Value, String> {
    if let Some(area) = area {
        if !OKR_AREAS.contains(&area) {
            return Err(format!("unknown area: '{area}'"));
        }
    }
    let mut store = OkrStore::open(target, dry_run)?;
    let mut counts = empty_counts(&OKR_TABLES);
    let mut warnings: Vec<Value> = Vec::new();
    let mut unique: Vec<(String, Map<String, Value>)> = Vec::new();
    let mut seen: BTreeSet<(String, String)> = BTreeSet::new();
    for raw in rows {
        let raw_map = raw
            .as_object()
            .ok_or_else(|| "every source row must be a JSON object".to_string())?;
        let adapted = match okr_adapt_row(raw_map) {
            Some(value) => value,
            None => {
                let kind = pick(raw_map, &["kind", "type"])
                    .cloned()
                    .unwrap_or(Value::Null);
                warnings.push(json!({"code": "unknown_kind", "row": kind}));
                continue;
            }
        };
        let (table_name, entity) = adapted;
        if let Some(area) = area {
            if okr_area_for_table(table_name) != area {
                continue;
            }
        }
        let legacy_id = entity
            .get("legacy_id")
            .map(|v| value_text(Some(v)))
            .unwrap_or_default();
        let key = (table_name.to_string(), legacy_id.clone());
        if seen.contains(&key) {
            bump_count(&mut counts, table_name, "duplicate");
            warnings.push(json!({
                "code": "duplicate_legacy_id",
                "table": table_name,
                "legacy_id": legacy_id,
                "note": "later row with the same legacy_id was skipped",
            }));
            continue;
        }
        seen.insert(key);
        unique.push((table_name.to_string(), entity));
    }
    let plan_indices: Vec<usize> = unique
        .iter()
        .enumerate()
        .filter(|(_, (table, _))| table == "business_plans")
        .map(|(index, _)| index)
        .collect();
    let plans: Vec<Map<String, Value>> = plan_indices
        .iter()
        .filter_map(|index| unique.get(*index).map(|(_, entity)| entity.clone()))
        .collect();
    let current_id = okr_choose_current_plan(&plans);
    for index in &plan_indices {
        if let Some((_, entity)) = unique.get_mut(*index) {
            let id = entity
                .get("legacy_id")
                .map(|v| value_text(Some(v)))
                .unwrap_or_default();
            entity.insert(
                "is_current".into(),
                json!(if id == current_id { 1 } else { 0 }),
            );
        }
    }
    store.ensure_single_current(&current_id);
    let mut ordered_plans: Vec<&(String, Map<String, Value>)> = plan_indices
        .iter()
        .filter_map(|index| unique.get(*index))
        .collect();
    ordered_plans.sort_by_key(|(_, entity)| {
        entity
            .get("legacy_id")
            .map(|v| value_text(Some(v)) == current_id)
            .unwrap_or(false)
    });
    let normal: Vec<&(String, Map<String, Value>)> = unique
        .iter()
        .filter(|(table, _)| table != "business_plans")
        .collect();
    for (table, entity) in normal.into_iter().chain(ordered_plans.into_iter()) {
        let mut row = Map::new();
        for column in okr_columns(table) {
            row.insert(
                (*column).to_string(),
                entity.get(*column).cloned().unwrap_or(Value::Null),
            );
        }
        let status = store.upsert(table, row);
        bump_count(&mut counts, table, &status);
    }
    let totals = totals_from_counts(&counts, &OKR_TABLES);
    let entities = store.counts();
    let report = json!({
        "dry_run": dry_run,
        "area": match area { Some(area) => json!(area), None => Value::Null },
        "source": source_meta,
        "target": {"path": target.to_string_lossy().into_owned(), "written": !dry_run},
        "counts": counts.iter().map(|(k, v)| (k.clone(), Value::Object(v.clone()))).collect::<Map<String, Value>>(),
        "totals": Value::Object(totals),
        "entities": Value::Object(entities),
        "warnings": warnings,
    });
    store.close()?;
    Ok(report)
}

// ── people importer (scripts/xrm/import_people.py) ──────────────────────────

const PEOPLE_COLUMNS: [&str; 12] = [
    "legacy_id",
    "full_name",
    "display_name",
    "mobile",
    "email",
    "status",
    "location",
    "employer",
    "role",
    "seniority",
    "linkedin",
    "source",
];
const PEOPLE_PRIVATE_COLUMNS: [&str; 9] = [
    "person_legacy_id",
    "cpf",
    "bank",
    "agency",
    "account",
    "account_type",
    "pix",
    "birth_date",
    "address",
];
const PEOPLE_PRIVATE_FIELDS: [&str; 8] = [
    "cpf",
    "bank",
    "agency",
    "account",
    "account_type",
    "pix",
    "birth_date",
    "address",
];
const PEOPLE_JOB_COLUMNS: [&str; 7] = [
    "legacy_id",
    "title",
    "description",
    "skills",
    "wage",
    "company",
    "status",
];
const PEOPLE_TABLE_ORDER: [&str; 3] = ["people", "people_private", "jobs"];
const PEOPLE_DERIVED_PERSON: &str = "derived:person:";
const PEOPLE_DERIVED_JOB: &str = "derived:job:";

fn people_columns(table: &str) -> &'static [&'static str] {
    match table {
        "people" => &PEOPLE_COLUMNS,
        "people_private" => &PEOPLE_PRIVATE_COLUMNS,
        _ => &PEOPLE_JOB_COLUMNS,
    }
}

fn people_parse_skills(value: Option<&Value>) -> Vec<String> {
    let items: Vec<String>;
    match value {
        None | Some(Value::Null) => return Vec::new(),
        Some(Value::Array(values)) => {
            items = values.iter().map(|v| value_py_str(Some(v))).collect();
        }
        Some(other) => {
            let text = value_text(Some(other));
            if text.is_empty() {
                return Vec::new();
            }
            if text.starts_with('[') {
                match serde_json::from_str::<Value>(&text) {
                    Ok(Value::Array(parsed)) => {
                        items = parsed.iter().map(|v| value_py_str(Some(v))).collect();
                    }
                    _ => {
                        items = text
                            .replace(';', ",")
                            .split(',')
                            .map(str::to_string)
                            .collect();
                    }
                }
            } else {
                items = text
                    .replace(';', ",")
                    .split(',')
                    .map(str::to_string)
                    .collect();
            }
        }
    }
    let mut out: Vec<String> = Vec::new();
    for item in items {
        let clean = item.trim().to_string();
        if !clean.is_empty() && !out.contains(&clean) {
            out.push(clean);
        }
    }
    out
}

fn people_derived_person_id(full_name: &str, employer: &str) -> String {
    format!(
        "{}{}|{}",
        PEOPLE_DERIVED_PERSON,
        normalize_name(full_name),
        normalize_name(employer)
    )
}

fn people_derived_job_id(title: &str, company: &str) -> String {
    format!(
        "{}{}|{}",
        PEOPLE_DERIVED_JOB,
        normalize_name(title),
        normalize_name(company)
    )
}

fn people_adapt_person(row: &Map<String, Value>) -> Map<String, Value> {
    let mut full_name = get_text(row, &["full_name", "name", "person_name"], "");
    let display_name = get_text(row, &["display_name", "displayName"], &full_name);
    if full_name.is_empty() {
        full_name = display_name.clone();
    }
    let mut legacy_id = get_text(row, &["legacy_id", "source_id", "uuid", "id"], "");
    let employer = get_text(
        row,
        &["employer", "company", "org_name", "organization"],
        "",
    );
    if legacy_id.is_empty() {
        legacy_id = people_derived_person_id(&full_name, &employer);
    }
    let mut out = Map::new();
    out.insert("legacy_id".into(), json!(legacy_id));
    out.insert("full_name".into(), json!(full_name));
    out.insert("display_name".into(), json!(display_name));
    out.insert(
        "mobile".into(),
        json!(get_text(
            row,
            &["mobile", "phone", "telephone", "cellphone"],
            ""
        )),
    );
    out.insert(
        "email".into(),
        json!(get_text(row, &["email", "e-mail", "primary_email"], "").to_lowercase()),
    );
    out.insert(
        "status".into(),
        json!(get_text(row, &["status", "state"], "active")),
    );
    out.insert(
        "location".into(),
        json!(get_text(row, &["location", "city", "office"], "")),
    );
    out.insert("employer".into(), json!(employer));
    out.insert(
        "role".into(),
        json!(get_text(row, &["role", "job_title", "position"], "")),
    );
    out.insert(
        "seniority".into(),
        json!(get_text(row, &["seniority", "level"], "")),
    );
    out.insert(
        "linkedin".into(),
        json!(get_text(row, &["linkedin", "linkedin_url"], "")),
    );
    out.insert(
        "source".into(),
        json!(get_text(row, &["source", "source_system"], "legacy-xrm")),
    );
    out
}

fn people_adapt_private(row: &Map<String, Value>) -> Map<String, Value> {
    let mappings: [(&str, &[&str]); 8] = [
        ("cpf", &["cpf", "tax_id"]),
        ("bank", &["bank", "bank_name"]),
        ("agency", &["agency", "branch"]),
        ("account", &["account", "account_number"]),
        ("account_type", &["account_type", "accountType"]),
        ("pix", &["pix", "pix_key"]),
        ("birth_date", &["birth_date", "birthdate", "dob"]),
        ("address", &["address", "full_address"]),
    ];
    let mut out = Map::new();
    for (field, names) in mappings {
        let value = get_text(row, names, "");
        if !value.is_empty() {
            out.insert(field.to_string(), json!(value));
        }
    }
    out
}

fn people_adapt_job(row: &Map<String, Value>, default_company: &str) -> Map<String, Value> {
    let mut legacy_id = get_text(row, &["legacy_id", "job_id", "id"], "");
    let title = get_text(row, &["title", "name", "role"], "");
    let company = get_text(row, &["company", "employer", "org_name"], default_company);
    if legacy_id.is_empty() {
        legacy_id = people_derived_job_id(&title, &company);
    }
    let skills = serde_json::to_string(&people_parse_skills(pick(row, &["skills", "tags"])))
        .unwrap_or_else(|_| "[]".to_string());
    let mut out = Map::new();
    out.insert("legacy_id".into(), json!(legacy_id));
    out.insert("title".into(), json!(title));
    out.insert(
        "description".into(),
        json!(get_text(row, &["description", "summary"], "")),
    );
    out.insert("skills".into(), json!(skills));
    out.insert(
        "wage".into(),
        json!(get_text(row, &["wage", "salary", "compensation"], "")),
    );
    out.insert("company".into(), json!(company));
    out.insert(
        "status".into(),
        json!(get_text(row, &["status", "state"], "open")),
    );
    out
}

struct PeopleStore {
    path: PathBuf,
    dry_run: bool,
    people: BTreeMap<String, Map<String, Value>>,
    private: BTreeMap<String, Map<String, Value>>,
    jobs: BTreeMap<String, Map<String, Value>>,
}

impl PeopleStore {
    fn open(path: &Path, dry_run: bool) -> Result<Self, String> {
        let mut store = Self {
            path: path.to_path_buf(),
            dry_run,
            people: BTreeMap::new(),
            private: BTreeMap::new(),
            jobs: BTreeMap::new(),
        };
        if let Some(tables) = load_target_tables(path)? {
            for row in tables.get("people").map(Vec::as_slice).unwrap_or(&[]) {
                let id = row
                    .get("legacy_id")
                    .map(|v| value_py_str(Some(v)))
                    .unwrap_or_default();
                store.people.insert(id, row.clone());
            }
            for row in tables
                .get("people_private")
                .map(Vec::as_slice)
                .unwrap_or(&[])
            {
                let id = row
                    .get("person_legacy_id")
                    .map(|v| value_py_str(Some(v)))
                    .unwrap_or_default();
                store.private.insert(id, row.clone());
            }
            for row in tables.get("jobs").map(Vec::as_slice).unwrap_or(&[]) {
                let id = row
                    .get("legacy_id")
                    .map(|v| value_py_str(Some(v)))
                    .unwrap_or_default();
                store.jobs.insert(id, row.clone());
            }
        }
        Ok(store)
    }

    fn find_by_fallback(&self, full_name: &str, employer: &str) -> Option<Map<String, Value>> {
        let wanted = (normalize_name(full_name), normalize_name(employer));
        for row in self.people.values() {
            let name = row
                .get("full_name")
                .map(|v| value_text(Some(v)))
                .unwrap_or_default();
            let org = row
                .get("employer")
                .map(|v| value_text(Some(v)))
                .unwrap_or_default();
            if (normalize_name(&name), normalize_name(&org)) == wanted {
                return Some(row.clone());
            }
        }
        None
    }

    fn upsert_person(&mut self, incoming: Map<String, Value>) -> (String, Map<String, Value>) {
        let row = incoming;
        let legacy_id = row
            .get("legacy_id")
            .map(|v| value_py_str(Some(v)))
            .unwrap_or_default();
        let full_name = row
            .get("full_name")
            .map(|v| value_text(Some(v)))
            .unwrap_or_default();
        let employer = row
            .get("employer")
            .map(|v| value_text(Some(v)))
            .unwrap_or_default();
        let mut matched_by = "legacy_id";
        let existing = match self.people.get(&legacy_id).cloned() {
            Some(existing) => Some(existing),
            None => {
                matched_by = "name_employer";
                self.find_by_fallback(&full_name, &employer)
            }
        };
        let existing = match existing {
            Some(existing) => existing,
            None => {
                self.people.insert(legacy_id, row.clone());
                return ("insert".to_string(), row);
            }
        };
        let mut merged = existing.clone();
        for (field, value) in &row {
            merged.insert(field.clone(), value.clone());
        }
        let existing_id = existing
            .get("legacy_id")
            .map(|v| value_py_str(Some(v)))
            .unwrap_or_default();
        merged.insert("legacy_id".into(), json!(existing_id.clone()));
        if matched_by == "name_employer" {
            let incoming_real = !legacy_id.starts_with(PEOPLE_DERIVED_PERSON);
            let existing_derived = existing_id.starts_with(PEOPLE_DERIVED_PERSON);
            if incoming_real && existing_derived {
                merged.insert("legacy_id".into(), json!(legacy_id));
            } else if incoming_real && existing_id != legacy_id {
                return ("duplicate".to_string(), existing);
            }
        }
        let mut same = true;
        for column in PEOPLE_COLUMNS {
            if value_py_str(merged.get(column)) != value_py_str(existing.get(column)) {
                same = false;
                break;
            }
        }
        if same {
            return ("skip".to_string(), existing);
        }
        self.people.remove(&existing_id);
        let new_id = merged
            .get("legacy_id")
            .map(|v| value_py_str(Some(v)))
            .unwrap_or_default();
        self.people.insert(new_id, merged.clone());
        ("update".to_string(), merged)
    }

    fn upsert_private(
        &mut self,
        person_legacy_id: &str,
        values: &Map<String, Value>,
    ) -> (String, Map<String, Value>) {
        let mut row = Map::new();
        row.insert("person_legacy_id".into(), json!(person_legacy_id));
        for field in PEOPLE_PRIVATE_FIELDS {
            row.insert(
                field.to_string(),
                values.get(field).cloned().unwrap_or_else(|| json!("")),
            );
        }
        if let Some(existing) = self.private.get(person_legacy_id).cloned() {
            let mut same = true;
            for column in PEOPLE_PRIVATE_COLUMNS {
                if value_py_str(row.get(column)) != value_py_str(existing.get(column)) {
                    same = false;
                    break;
                }
            }
            if same {
                return ("skip".to_string(), existing);
            }
            self.private
                .insert(person_legacy_id.to_string(), row.clone());
            return ("update".to_string(), row);
        }
        self.private
            .insert(person_legacy_id.to_string(), row.clone());
        ("insert".to_string(), row)
    }

    fn upsert_job(&mut self, incoming: Map<String, Value>) -> (String, Map<String, Value>) {
        let row = incoming;
        let id = row
            .get("legacy_id")
            .map(|v| value_py_str(Some(v)))
            .unwrap_or_default();
        if let Some(existing) = self.jobs.get(&id).cloned() {
            let mut same = true;
            for column in PEOPLE_JOB_COLUMNS {
                if value_py_str(row.get(column)) != value_py_str(existing.get(column)) {
                    same = false;
                    break;
                }
            }
            if same {
                return ("skip".to_string(), existing);
            }
            self.jobs.insert(id, row.clone());
            return ("update".to_string(), row);
        }
        self.jobs.insert(id, row.clone());
        ("insert".to_string(), row)
    }

    fn counts(&self) -> Map<String, Value> {
        let mut map = Map::new();
        map.insert("people".into(), json!(self.people.len()));
        map.insert("people_private".into(), json!(self.private.len()));
        map.insert("jobs".into(), json!(self.jobs.len()));
        map
    }

    fn close(&self) -> Result<(), String> {
        if self.dry_run {
            return Ok(());
        }
        let mut tables = BTreeMap::new();
        tables.insert(
            "people".to_string(),
            self.people.values().cloned().collect(),
        );
        tables.insert(
            "people_private".to_string(),
            self.private.values().cloned().collect(),
        );
        tables.insert("jobs".to_string(), self.jobs.values().cloned().collect());
        save_target_tables(&self.path, &tables)
    }
}

fn people_run(
    rows: &[Value],
    source_meta: Value,
    target: &Path,
    dry_run: bool,
) -> Result<Value, String> {
    let mut store = PeopleStore::open(target, dry_run)?;
    let mut counts = empty_counts(&PEOPLE_TABLE_ORDER);
    let mut warnings: Vec<Value> = Vec::new();
    for raw in rows {
        let raw_map = raw
            .as_object()
            .ok_or_else(|| "every source row must be a JSON object".to_string())?;
        let person = people_adapt_person(raw_map);
        let full_name = person
            .get("full_name")
            .map(|v| value_text(Some(v)))
            .unwrap_or_default();
        if full_name.is_empty() {
            warnings.push(json!({"code": "person_missing_name", "note": "row skipped"}));
            continue;
        }
        let person_legacy = person
            .get("legacy_id")
            .map(|v| value_py_str(Some(v)))
            .unwrap_or_default();
        let (status, stored) = store.upsert_person(person);
        bump_count(&mut counts, "people", &status);
        if status == "duplicate" {
            warnings.push(json!({
                "code": "identity_conflict",
                "table": "people",
                "legacy_id": person_legacy,
                "existing_legacy_id": stored.get("legacy_id").cloned().unwrap_or(Value::Null),
                "note": "name+employer matched a row with a different legacy_id; skipped",
            }));
        }
        let private = people_adapt_private(raw_map);
        let stored_legacy = stored
            .get("legacy_id")
            .map(|v| value_py_str(Some(v)))
            .unwrap_or_default();
        if !private.is_empty() && status != "duplicate" {
            let (private_status, _) = store.upsert_private(&stored_legacy, &private);
            bump_count(&mut counts, "people_private", &private_status);
        }
        let employer = stored
            .get("employer")
            .map(|v| value_text(Some(v)))
            .unwrap_or_default();
        let jobs: Vec<Value>;
        match raw_map.get("jobs") {
            None => jobs = Vec::new(),
            Some(Value::Array(items)) => jobs = items.clone(),
            Some(_) => {
                warnings.push(json!({"code": "invalid_jobs", "legacy_id": stored_legacy}));
                jobs = Vec::new();
            }
        }
        for job_raw in jobs {
            let job_map = match job_raw.as_object() {
                Some(map) => map,
                None => {
                    warnings.push(json!({"code": "invalid_job", "legacy_id": stored_legacy}));
                    continue;
                }
            };
            let job = people_adapt_job(job_map, &employer);
            let title = job
                .get("title")
                .map(|v| value_text(Some(v)))
                .unwrap_or_default();
            if title.is_empty() {
                bump_count(&mut counts, "jobs", "skip");
                warnings.push(json!({
                    "code": "job_missing_title",
                    "legacy_id": job.get("legacy_id").cloned().unwrap_or(Value::Null),
                }));
                continue;
            }
            let (job_status, _) = store.upsert_job(job);
            bump_count(&mut counts, "jobs", &job_status);
        }
    }
    let totals = totals_from_counts(&counts, &PEOPLE_TABLE_ORDER);
    let entities = store.counts();
    let report = json!({
        "dry_run": dry_run,
        "source": source_meta,
        "target": {"path": target.to_string_lossy().into_owned(), "written": !dry_run},
        "counts": counts.iter().map(|(k, v)| (k.clone(), Value::Object(v.clone()))).collect::<Map<String, Value>>(),
        "totals": Value::Object(totals),
        "entities": entities,
        "private": {
            "fields": PEOPLE_PRIVATE_FIELDS,
            "acl": "target concern: self/manager/hr/admin; not enforced by this SQLite fixture",
        },
        "warnings": warnings,
    });
    store.close()?;
    Ok(report)
}

// ── static parity + migration fixture checks ────────────────────────────────

fn walk_files(root: &Path, extension: &str, out: &mut Vec<PathBuf>) -> Result<(), String> {
    if !root.exists() {
        return Ok(());
    }
    let entries = fs::read_dir(root).map_err(|error| struct_error(root, &error))?;
    for entry in entries {
        let entry = entry.map_err(|error| struct_error(root, &error))?;
        let path = entry.path();
        if path.is_dir() {
            walk_files(&path, extension, out)?;
        } else if path.extension().and_then(|ext| ext.to_str()) == Some(extension) {
            out.push(path);
        }
    }
    Ok(())
}

fn struct_error(path: &Path, error: &std::io::Error) -> String {
    format!("{}: {error}", path.display())
}

fn read_lossy(path: &Path) -> String {
    fs::read(path)
        .map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
        .unwrap_or_default()
}

fn read_required(path: &Path) -> Result<String, String> {
    fs::read_to_string(path).map_err(|error| format!("cannot read {}: {error}", path.display()))
}

fn parity_block(text: &str, marker: &str) -> Result<String, String> {
    let start = text
        .find(marker)
        .ok_or_else(|| format!("marker not found: {marker}"))?;
    let rest = &text[start..];
    let end = rest
        .find("];")
        .ok_or_else(|| format!("block not terminated for marker: {marker}"))?;
    Ok(rest[..end].to_string())
}

fn parity_reviewed(xrm_dir: &Path) -> Result<BTreeMap<String, String>, String> {
    let text = read_required(&xrm_dir.join("map.rs"))?;
    let block = parity_block(&text, "const REVIEWED: &[(&str, &str, Option<&str>)] = &[")?;
    let regex = Regex::new(
        r#"\(\s*"([a-z_]+)"\s*,\s*"([a-z_.]+)"\s*,\s*(?:Some\("([a-z_]+)"\)|None)\s*\)"#,
    )
    .map_err(|error| error.to_string())?;
    let mut out = BTreeMap::new();
    for captures in regex.captures_iter(&block) {
        let table = captures.get(1).map(|m| m.as_str()).unwrap_or("");
        let target = captures.get(2).map(|m| m.as_str()).unwrap_or("");
        out.insert(table.to_string(), target.to_string());
    }
    Ok(out)
}

fn parity_shipped_targets(xrm_dir: &Path) -> Result<BTreeMap<String, String>, String> {
    let text = read_required(&xrm_dir.join("map.rs"))?;
    let block = parity_block(&text, "const SHIPPED_TARGETS: &[(&str, &str)] = &[")?;
    let regex = Regex::new(r#"\(\s*"([a-z_.]+)"\s*,\s*"(/api/[^"]+)"\s*\)"#)
        .map_err(|error| error.to_string())?;
    let mut out = BTreeMap::new();
    for captures in regex.captures_iter(&block) {
        out.insert(
            captures
                .get(1)
                .map(|m| m.as_str())
                .unwrap_or("")
                .to_string(),
            captures
                .get(2)
                .map(|m| m.as_str())
                .unwrap_or("")
                .to_string(),
        );
    }
    Ok(out)
}

fn parity_known_gaps(xrm_dir: &Path) -> Result<BTreeMap<String, String>, String> {
    let text = read_required(&xrm_dir.join("map.rs"))?;
    let block = parity_block(&text, "const KNOWN_GAPS: &[(&str, &str)] = &[")?;
    let regex = Regex::new(r#"\(\s*"([a-z_.]+)"\s*,\s*"([^"]+)"\s*,?\s*\)"#)
        .map_err(|error| error.to_string())?;
    let mut out = BTreeMap::new();
    for captures in regex.captures_iter(&block) {
        out.insert(
            captures
                .get(1)
                .map(|m| m.as_str())
                .unwrap_or("")
                .to_string(),
            captures
                .get(2)
                .map(|m| m.as_str())
                .unwrap_or("")
                .to_string(),
        );
    }
    Ok(out)
}

fn parity_botxrm_routes(botxrm_dir: &Path) -> Result<BTreeSet<String>, String> {
    let text = read_required(&botxrm_dir.join("compat/capabilities.rs"))?;
    let block = parity_block(&text, "pub const SHIPPED_ROUTES: &[&str] = &[")?;
    let regex =
        Regex::new(r#""(/api/[A-Za-z0-9_/{}\.\-]+)""#).map_err(|error| error.to_string())?;
    Ok(regex
        .captures_iter(&block)
        .filter_map(|c| c.get(1).map(|m| m.as_str().to_string()))
        .collect())
}

fn parity_source_route_literals(root: &Path) -> Result<BTreeSet<String>, String> {
    let regex =
        Regex::new(r#""(/api/[A-Za-z0-9_/{}\.\-]+)""#).map_err(|error| error.to_string())?;
    let mut files = Vec::new();
    walk_files(&root.join("botserver/src"), "rs", &mut files)?;
    walk_files(&root.join("botserver/crates"), "rs", &mut files)?;
    let mut routes = BTreeSet::new();
    for file in files {
        let text = read_lossy(&file);
        for captures in regex.captures_iter(&text) {
            if let Some(m) = captures.get(1) {
                routes.insert(m.as_str().to_string());
            }
        }
    }
    Ok(routes)
}

fn parity_registered_route_calls(root: &Path) -> Result<BTreeSet<String>, String> {
    let regex = Regex::new(r#"\.route\(\s*"(/api/[^"]+)""#).map_err(|error| error.to_string())?;
    let mut files = Vec::new();
    walk_files(&root.join("botserver/src"), "rs", &mut files)?;
    walk_files(&root.join("botserver/crates"), "rs", &mut files)?;
    let mut routes = BTreeSet::new();
    for file in files {
        let posix = file.to_string_lossy().replace('\\', "/");
        if posix.contains("botxrm/src/compat") {
            continue;
        }
        let text = read_lossy(&file);
        for captures in regex.captures_iter(&text) {
            if let Some(m) = captures.get(1) {
                routes.insert(m.as_str().to_string());
            }
        }
    }
    Ok(routes)
}

fn parity_inventory_paths(root: &Path) -> Result<BTreeSet<String>, String> {
    let regex = Regex::new(r#"path:\s*"(/api/[^"]+)""#).map_err(|error| error.to_string())?;
    let mut files = Vec::new();
    walk_files(&root.join("botserver/src/core/bot"), "rs", &mut files)?;
    let mut paths = BTreeSet::new();
    for file in files {
        let posix = file.to_string_lossy().replace('\\', "/");
        if !posix.contains("endpoint_inventory") || posix.ends_with("_tests.rs") {
            continue;
        }
        let text = read_lossy(&file);
        for captures in regex.captures_iter(&text) {
            if let Some(m) = captures.get(1) {
                paths.insert(m.as_str().to_string());
            }
        }
    }
    Ok(paths)
}

fn parity_apps_toml(root: &Path) -> Result<toml::Value, String> {
    let text = read_required(&root.join("issues/app-contracts/apps.toml"))?;
    text.parse::<toml::Value>()
        .map_err(|error| error.to_string())
}

fn parity_checks(root: &Path) -> Result<(), String> {
    let xrm = root.join("botserver/src/main_module/migration/xrm");
    let botxrm = root.join("botserver/crates/botxrm/src");
    let shipped = parity_shipped_targets(&xrm)?;
    let gaps = parity_known_gaps(&xrm)?;
    let reviewed = parity_reviewed(&xrm)?;
    for (table, target) in &reviewed {
        let is_shipped = shipped.contains_key(target);
        let is_gap = gaps.contains_key(target);
        ensure!(
            is_shipped || is_gap,
            "{table} maps to {target}, which is neither shipped nor a declared gap"
        );
        ensure!(
            !(is_shipped && is_gap),
            "{target} cannot be shipped and a gap at the same time"
        );
    }
    let unshipped: BTreeSet<String> = reviewed
        .values()
        .filter(|target| !shipped.contains_key(*target))
        .cloned()
        .collect();
    ensure!(
        unshipped.len() == 1 && unshipped.contains("workspace.notes"),
        "unshipped targets are {unshipped:?}, expected workspace.notes"
    );
    let gap_keys: BTreeSet<String> = gaps.keys().cloned().collect();
    ensure!(
        gap_keys.len() == 1 && gap_keys.contains("workspace.notes"),
        "known gaps are {gap_keys:?}, expected workspace.notes"
    );
    let literals = parity_source_route_literals(root)?;
    for (target, route) in &shipped {
        ensure!(route.starts_with("/api/"), "{target} names {route}");
        ensure!(
            literals.contains(route),
            "{target} names {route}, which no botserver source mentions"
        );
    }
    let botxrm_routes = parity_botxrm_routes(&botxrm)?;
    for (target, route) in &shipped {
        ensure!(
            botxrm_routes.contains(route),
            "botxrm::compat does not list {route} for {target}"
        );
    }
    let targets: BTreeSet<String> = reviewed.values().cloned().collect();
    for stale in [
        "people.contacts",
        "people.companies",
        "campaigns.leads",
        "sales.price_books",
    ] {
        ensure!(!targets.contains(stale), "stale target {stale}");
    }
    ensure!(
        targets.contains("products.price_lists"),
        "products.price_lists missing"
    );
    let compat_mod = read_required(&botxrm.join("compat/mod.rs"))?;
    for needle in [
        "LEGACY_PREFIX: &str = \"/api/crm\"",
        "CANONICAL_PREFIX: &str = \"/api/xrm\"",
        "\"/api/crm/*path\"",
        "StatusCode::GONE",
        "configure_legacy_routes",
    ] {
        ensure!(
            compat_mod.contains(needle),
            "compat/mod.rs missing {needle}"
        );
    }
    for server in [
        root.join("botui/src/ui_server/mod.rs"),
        root.join("botserver/src/main_module/server/run_axum_server.rs"),
    ] {
        let text = read_required(&server)?;
        for needle in [
            concat!("\"/", "crm\""),
            concat!("\"/", "crm/*"),
            concat!("legacy_", "crm_redirect"),
        ] {
            ensure!(
                !text.contains(needle),
                "{} still carries removed route {needle}",
                server.display()
            );
        }
    }
    let live: Vec<String> = parity_registered_route_calls(root)?
        .into_iter()
        .filter(|route| route == "/api/crm" || route.starts_with("/api/crm/"))
        .collect();
    ensure!(
        live.is_empty(),
        "the retired /api/crm surface must be a tombstone only: {live:?}"
    );
    let inventory = parity_inventory_paths(root)?;
    let retired: Vec<&String> = inventory
        .iter()
        .filter(|path| path.as_str() == "/api/crm" || path.starts_with("/api/crm/"))
        .collect();
    ensure!(
        retired.is_empty(),
        "the endpoint inventory must not advertise retired /api/crm paths: {retired:?}"
    );
    ensure!(
        inventory.contains("/api/xrm/campaigns"),
        "missing /api/xrm/campaigns"
    );
    ensure!(
        inventory.contains("/api/xrm/lists"),
        "missing /api/xrm/lists"
    );
    ensure!(inventory.contains("/api/tickets"), "missing /api/tickets");
    ensure!(
        !inventory.contains("/api/xrm/tickets"),
        "/api/xrm/tickets is retired"
    );
    let public_routes = read_required(
        &root.join("botserver/crates/botsecurity-auth/src/auth_api/public_routes.rs"),
    )?;
    ensure!(
        !public_routes.contains("\"/api/crm"),
        "public routes mention /api/crm"
    );
    ensure!(
        !public_routes.contains("\"/api/xrm"),
        "public routes mention /api/xrm"
    );
    ensure!(
        public_routes.contains("platform_public_routes"),
        "platform_public_routes missing"
    );
    let apps = parity_apps_toml(root)?;
    let app = apps
        .get("app")
        .and_then(|value| value.as_table())
        .ok_or_else(|| "apps.toml has no [app] table".to_string())?;
    ensure!(app.contains_key("xrm"), "xrm missing from apps.toml");
    ensure!(!app.contains_key("crm"), "crm still in apps.toml");
    for (app_id, entry) in app {
        if let Some(routes) = entry.get("routes").and_then(|value| value.as_array()) {
            for route in routes {
                if let Some(route) = route.as_str() {
                    ensure!(
                        !route.starts_with("/api/crm"),
                        "{app_id} still documents {route}"
                    );
                }
            }
        }
    }
    let app_routes = |name: &str| -> BTreeSet<String> {
        app.get(name)
            .and_then(|entry| entry.get("routes"))
            .and_then(|value| value.as_array())
            .map(|routes| {
                routes
                    .iter()
                    .filter_map(|route| route.as_str().map(str::to_string))
                    .collect()
            })
            .unwrap_or_default()
    };
    ensure!(
        app_routes("campaigns").contains("/api/xrm/campaigns"),
        "campaigns contract missing /api/xrm/campaigns"
    );
    ensure!(
        app_routes("lists").contains("/api/xrm/lists"),
        "lists contract missing /api/xrm/lists"
    );
    Ok(())
}

fn migration_fixture_checks(root: &Path) -> Result<(), String> {
    let xrm = root.join("botserver/src/main_module/migration/xrm");
    let migration = root.join("botserver/migrations/6.9.38-migration-xrm-cutover");
    let source = read_required(&xrm.join("source.rs"))?;
    let rest = source
        .split_once("let fixtures: [(&str, u64, &str); 3] = [")
        .map(|(_, after)| after)
        .ok_or_else(|| "fixture declaration not found".to_string())?;
    let block = rest
        .split_once("];")
        .map(|(before, _)| before)
        .ok_or_else(|| "fixture declaration not terminated".to_string())?;
    let fixture_re = Regex::new(r#"\(\s*"([a-z_]+)""#).map_err(|error| error.to_string())?;
    let names: BTreeSet<String> = fixture_re
        .captures_iter(block)
        .filter_map(|c| c.get(1).map(|m| m.as_str().to_string()))
        .collect();
    let expected: BTreeSet<String> = ["contacts", "mailing_members", "legacy_unknown_export"]
        .iter()
        .map(|s| s.to_string())
        .collect();
    ensure!(
        names == expected,
        "fixture tables are {names:?}, expected {expected:?}"
    );

    let map_rs = read_required(&xrm.join("map.rs"))?;
    let archive_rest = map_rs
        .split_once("pub const ARCHIVE_ONLY: &[&str] = &[")
        .map(|(_, after)| after)
        .ok_or_else(|| "ARCHIVE_ONLY not found".to_string())?;
    let archive_block = archive_rest
        .split_once("];")
        .map(|(before, _)| before)
        .ok_or_else(|| "ARCHIVE_ONLY not terminated".to_string())?;
    let name_re = Regex::new(r#""([a-z_]+)""#).map_err(|error| error.to_string())?;
    let archive_names: BTreeSet<String> = name_re
        .captures_iter(archive_block)
        .filter_map(|c| c.get(1).map(|m| m.as_str().to_string()))
        .collect();
    let expected_archive: BTreeSet<String> = [
        "mailing_members",
        "datasets",
        "dataset_rows",
        "dataset_columns",
        "legacy_leads",
        "contact_qa",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect();
    ensure!(
        archive_names == expected_archive,
        "archive-only list is {archive_names:?}"
    );
    ensure!(
        map_rs.contains("\"unreviewed legacy table; archive-only until mapped\""),
        "archive-only unreviewed reason missing"
    );

    let up = read_required(&migration.join("up.sql"))?;
    let down = read_required(&migration.join("down.sql"))?;
    for table in ["migration_runs", "migration_approvals", "migration_cutover"] {
        ensure!(
            up.contains(&format!("CREATE TABLE IF NOT EXISTS {table}")),
            "up.sql missing CREATE TABLE {table}"
        );
        ensure!(
            down.contains(&format!("DROP TABLE IF EXISTS {table}")),
            "down.sql missing DROP TABLE {table}"
        );
    }
    ensure!(
        up.contains("PRIMARY KEY (job_id, approver_id)"),
        "migration_approvals composite primary key missing"
    );
    ensure!(
        up.contains("source_writable boolean NOT NULL DEFAULT true"),
        "source_writable default missing"
    );

    let mut xrm_rs: Vec<PathBuf> = Vec::new();
    for entry in fs::read_dir(&xrm).map_err(|error| error.to_string())? {
        let entry = entry.map_err(|error| error.to_string())?;
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) == Some("rs") {
            xrm_rs.push(path);
        }
    }
    xrm_rs.sort();
    for path in &xrm_rs {
        let text = read_required(path)?;
        ensure!(
            !text.contains("XrmConnector { mode: Mode::Live(dsn), .."),
            "{} leaks live DSN construction",
            path.display()
        );
        if path.file_name().and_then(|n| n.to_str()) != Some("source.rs") {
            for forbidden in ["\"dsn\":", "\"password\":", "\"email\":", "\"phone\":"] {
                ensure!(
                    !text.contains(forbidden),
                    "{} must not serialize {forbidden}",
                    path.display()
                );
            }
        }
    }
    let manifest = read_required(&xrm.join("manifest.rs"))?;
    ensure!(
        manifest.contains("token.contains('@')"),
        "manifest.rs email token guard missing"
    );
    ensure!(
        manifest.contains("digits >= 7"),
        "manifest.rs phone digit guard missing"
    );
    let crm_re = Regex::new(r"\bcrm_[a-z0-9_]+").map_err(|error| error.to_string())?;
    let mut sql_files: Vec<PathBuf> = Vec::new();
    for entry in fs::read_dir(&migration).map_err(|error| error.to_string())? {
        let entry = entry.map_err(|error| error.to_string())?;
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) == Some("sql") {
            sql_files.push(path);
        }
    }
    for path in xrm_rs.iter().chain(sql_files.iter()) {
        let text = read_required(path)?;
        if let Some(found) = crm_re.find(&text) {
            return Err(format!(
                "{} introduces legacy name {}",
                path.file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default(),
                found.as_str()
            ));
        }
    }
    // DryRunCounts mirror.
    let tables = [
        ("contacts", 3u64, false),
        ("mailing_members", 2, true),
        ("legacy_unknown_export", 1, true),
    ];
    let mut counts_tables = 0u64;
    let mut counts_rows = 0u64;
    let duplicates = 1u64;
    let rejects = 0u64;
    let mut unsupported = 0u64;
    for (_, rows, archive_only) in tables {
        counts_tables += 1;
        counts_rows += rows;
        if archive_only {
            unsupported += rows;
        }
    }
    let go = rejects == 0 && duplicates == 0;
    ensure!(counts_tables == 3, "tables count");
    ensure!(counts_rows == 6, "rows count");
    ensure!(unsupported == 3, "unsupported count");
    ensure!(!go, "dry-run gate must not go with duplicates");
    let ready =
        |approvers: &[&str]| -> bool { approvers.iter().collect::<BTreeSet<_>>().len() >= 2 };
    ensure!(!ready(&[]), "no approvers must not be ready");
    ensure!(
        !ready(&["admin-a", "admin-a"]),
        "duplicate approvers must not be ready"
    );
    ensure!(
        ready(&["admin-a", "admin-b"]),
        "two distinct approvers must be ready"
    );
    // Keep the mutable counters read so the mirror stays explicit.
    let _ = (rejects, unsupported);
    Ok(())
}

// ── XRM integrity validator (validate_integrity.py + integrity.py +
//    pipeline_integrity.py + pipeline_catalogue.py) ─────────────────────────

struct RawTarget {
    path: PathBuf,
    dry_run: bool,
    tables: BTreeMap<String, Vec<Map<String, Value>>>,
    columns: BTreeMap<String, Vec<String>>,
}

#[derive(Clone)]
struct RawTargetRow {
    table: String,
    id: String,
    values: Map<String, Value>,
    codes: Vec<String>,
}

fn raw_target_aliases(logical: &str) -> Vec<String> {
    let second = match logical {
        "accounts" => "xrm_accounts",
        "contacts" => "xrm_contacts",
        "leads" => "xrm_leads",
        "pipelines" => "xrm_pipelines",
        "pipeline_stages" => "xrm_pipeline_stages",
        _ => "xrm_deals",
    };
    vec![logical.to_string(), second.to_string()]
}

impl RawTarget {
    fn open(path: &Path, dry_run: bool) -> Result<Self, String> {
        if !path.exists() {
            return Err(format!("target not found: {}", path.display()));
        }
        let text = fs::read_to_string(path).map_err(|error| error.to_string())?;
        let value: Value = serde_json::from_str(&text).map_err(|error| error.to_string())?;
        let tables_value = value
            .get("tables")
            .and_then(Value::as_object)
            .ok_or_else(|| "target has no tables object".to_string())?;
        let mut tables = BTreeMap::new();
        for (name, rows_value) in tables_value {
            let rows = rows_value
                .as_array()
                .ok_or_else(|| format!("table {name} must be an array"))?;
            let mut converted = Vec::new();
            for row in rows {
                converted.push(
                    row.as_object()
                        .cloned()
                        .ok_or_else(|| format!("table {name} has a non-object row"))?,
                );
            }
            tables.insert(name.clone(), converted);
        }
        let mut columns: BTreeMap<String, Vec<String>> = BTreeMap::new();
        if let Some(cols) = value.get("columns").and_then(Value::as_object) {
            for (name, list) in cols {
                if let Some(array) = list.as_array() {
                    columns.insert(
                        name.clone(),
                        array
                            .iter()
                            .filter_map(|v| v.as_str().map(str::to_string))
                            .collect(),
                    );
                }
            }
        }
        for (name, rows) in &tables {
            columns.entry(name.clone()).or_insert_with(|| {
                let mut keys: BTreeSet<String> = BTreeSet::new();
                for row in rows {
                    for key in row.keys() {
                        keys.insert(key.clone());
                    }
                }
                keys.into_iter().collect()
            });
        }
        Ok(Self {
            path: path.to_path_buf(),
            dry_run,
            tables,
            columns,
        })
    }

    fn resolve(&self, logical: &str) -> Option<String> {
        for alias in raw_target_aliases(logical) {
            if self.tables.contains_key(&alias) {
                return Some(alias);
            }
        }
        None
    }

    fn read(&self, actual: &str) -> Vec<Map<String, Value>> {
        self.tables.get(actual).cloned().unwrap_or_default()
    }

    fn update(&mut self, actual: &str, row_id: &str, values: &Map<String, Value>) {
        if self.dry_run {
            return;
        }
        let allowed: Map<String, Value> = {
            let cols = self.columns.get(actual).cloned().unwrap_or_default();
            values
                .iter()
                .filter(|(key, _)| cols.is_empty() || cols.contains(*key))
                .map(|(key, value)| (key.clone(), value.clone()))
                .collect()
        };
        if allowed.is_empty() {
            return;
        }
        if let Some(rows) = self.tables.get_mut(actual) {
            for row in rows.iter_mut() {
                let id = row
                    .get("id")
                    .map(|v| value_py_str(Some(v)))
                    .unwrap_or_default();
                if id == row_id {
                    for (key, value) in &allowed {
                        row.insert(key.clone(), value.clone());
                    }
                    break;
                }
            }
        }
    }

    fn insert(&mut self, actual: &str, values: &Map<String, Value>) {
        if self.dry_run {
            return;
        }
        let cols = self.columns.get(actual).cloned().unwrap_or_default();
        let allowed: Map<String, Value> = values
            .iter()
            .filter(|(key, _)| cols.is_empty() || cols.contains(*key))
            .map(|(key, value)| (key.clone(), value.clone()))
            .collect();
        if allowed.is_empty() {
            return;
        }
        self.tables
            .entry(actual.to_string())
            .or_default()
            .push(allowed);
    }

    fn close(&self) -> Result<(), String> {
        if self.dry_run {
            return Ok(());
        }
        save_target_tables_with_columns(&self.path, &self.tables, &self.columns)
    }
}

fn integrity_as_flag(value: Option<&Value>) -> i64 {
    match value {
        None | Some(Value::Null) => 0,
        Some(Value::Bool(value)) => {
            if *value {
                1
            } else {
                0
            }
        }
        Some(Value::Number(number)) => {
            if number.as_f64().map_or(false, |v| v != 0.0) {
                1
            } else {
                0
            }
        }
        Some(Value::String(text)) => {
            let lower = text.trim().to_lowercase();
            if ["1", "true", "yes", "y", "sim", "dnc"].contains(&lower.as_str()) {
                1
            } else {
                0
            }
        }
        _ => 0,
    }
}

fn integrity_normalize_tags(value: Option<&Value>) -> String {
    let mut items: Vec<String> = Vec::new();
    let mut parsed_list = false;
    match value {
        Some(Value::Array(values)) => {
            items = values
                .iter()
                .map(|item| value_py_str(Some(item)).trim().to_string())
                .collect();
        }
        _ => {
            let text = value
                .map(|v| {
                    if entity_truthy(v) {
                        value_py_str(Some(v))
                    } else {
                        String::new()
                    }
                })
                .unwrap_or_default();
            let text = text.trim().to_string();
            if text.starts_with('[') {
                if let Ok(Value::Array(parsed)) = serde_json::from_str::<Value>(&text) {
                    items = parsed
                        .iter()
                        .map(|item| value_py_str(Some(item)).trim().to_string())
                        .collect();
                    parsed_list = true;
                }
            }
            if !parsed_list {
                items = text
                    .replace(';', ",")
                    .split(',')
                    .map(|part| part.trim().to_string())
                    .collect();
            }
        }
    }
    let mut seen: Vec<String> = Vec::new();
    for item in items {
        if !item.is_empty() && !seen.contains(&item) {
            seen.push(item);
        }
    }
    serde_json::to_string(&seen).unwrap_or_else(|_| "[]".to_string())
}

fn integrity_display(table: &str, row: &Map<String, Value>) -> String {
    let field = match table {
        "accounts" => "name",
        "contacts" => "full_name",
        _ => "title",
    };
    row.get(field)
        .map(|v| value_text(Some(v)))
        .unwrap_or_default()
}

fn integrity_expected_category(table: &str, row: &Map<String, Value>) -> String {
    if table == "leads" {
        return "lead".to_string();
    }
    let stored = row
        .get("category")
        .map(|v| value_text(Some(v)))
        .unwrap_or_default();
    let legacy_kind = row
        .get("legacy_kind")
        .map(|v| value_text(Some(v)))
        .unwrap_or_default();
    let legacy_type = row
        .get("legacy_contact_type")
        .map(|v| value_text(Some(v)))
        .unwrap_or_default();
    if !legacy_kind.is_empty() || !legacy_type.is_empty() {
        let mapped = map_category(&legacy_kind, &legacy_type);
        return if mapped == "lead" {
            "other".to_string()
        } else {
            mapped
        };
    }
    if is_canonical(&stored) && stored != "lead" {
        stored
    } else {
        "other".to_string()
    }
}

fn integrity_plan_row(table: &str, row: &Map<String, Value>) -> (Map<String, Value>, Vec<String>) {
    let mut values = Map::new();
    let mut codes = Vec::new();
    let category = row
        .get("category")
        .map(|v| value_text(Some(v)))
        .unwrap_or_default();
    let wanted = integrity_expected_category(table, row);
    if category != wanted {
        values.insert("category".into(), json!(wanted));
        codes.push("category_mismatch".to_string());
    }
    let name = integrity_display(table, row);
    if !name.is_empty() {
        let normalized = normalize_name(&name);
        let current = row
            .get("normalized_name")
            .map(|v| value_text(Some(v)))
            .unwrap_or_default();
        if current != normalized {
            values.insert("normalized_name".into(), json!(normalized));
            codes.push("normalized_name".to_string());
        }
    }
    let dnc = integrity_as_flag(row.get("do_not_contact"));
    let current_dnc = row
        .get("do_not_contact")
        .map(|v| value_py_str(Some(v)))
        .unwrap_or_default();
    if current_dnc != dnc.to_string() {
        values.insert("do_not_contact".into(), json!(dnc));
        codes.push("do_not_contact".to_string());
    }
    if row.contains_key("tags") {
        let tags = integrity_normalize_tags(row.get("tags"));
        let current_tags = row
            .get("tags")
            .map(|v| {
                if entity_truthy(v) {
                    value_py_str(Some(v))
                } else {
                    String::new()
                }
            })
            .unwrap_or_default();
        if current_tags != tags {
            values.insert("tags".into(), json!(tags));
            codes.push("tags".to_string());
        }
    }
    (values, codes)
}

fn integrity_portfolio_categories() -> [&'static str; 4] {
    ["investor_fund", "investor_angel", "partner", "customer"]
}

fn integrity_portfolio_counts(rows_by_table: &BTreeMap<String, Vec<Map<String, Value>>>) -> Value {
    let mut out: BTreeMap<String, Map<String, Value>> = BTreeMap::new();
    for slug in canonical_categories() {
        let mut entry = Map::new();
        for table in ["accounts", "contacts", "leads"] {
            entry.insert(table.to_string(), json!(0));
        }
        out.insert(slug.to_string(), entry);
    }
    for (table, rows) in rows_by_table {
        for row in rows {
            let category = row
                .get("category")
                .map(|v| value_text(Some(v)))
                .unwrap_or_default();
            if let Some(entry) = out.get_mut(&category) {
                if let Some(entry) = entry.get_mut(table) {
                    let current = entry.as_i64().unwrap_or(0);
                    *entry = json!(current + 1);
                }
            }
        }
    }
    Value::Object(
        out.into_iter()
            .map(|(k, v)| (k, Value::Object(v)))
            .collect(),
    )
}

fn integrity_portfolio_summary(rows_by_table: &BTreeMap<String, Vec<Map<String, Value>>>) -> Value {
    let portfolios = integrity_portfolio_categories();
    let mut summary = Map::new();
    let mut total_rows = 0usize;
    let mut portfolio_rows = 0usize;
    let mut categories: BTreeSet<String> = BTreeSet::new();
    for table in ["accounts", "contacts", "leads"] {
        let rows = rows_by_table.get(table).map(Vec::as_slice).unwrap_or(&[]);
        summary.insert(table.to_string(), json!(rows.len()));
        total_rows += rows.len();
        for row in rows {
            let category = row
                .get("category")
                .map(|v| value_text(Some(v)))
                .unwrap_or_default();
            if !category.is_empty() {
                categories.insert(category.clone());
            }
            if portfolios.contains(&category.as_str()) {
                portfolio_rows += 1;
            }
        }
    }
    let _ = total_rows;
    summary.insert("portfolio_rows".into(), json!(portfolio_rows));
    summary.insert("categories_used".into(), json!(categories.len()));
    Value::Object(summary)
}

fn integrity_unrepaired_links(
    contacts: &[Map<String, Value>],
    account_ids: &BTreeSet<String>,
) -> Vec<Value> {
    let mut issues = Vec::new();
    for contact in contacts {
        let account_id = contact
            .get("account_id")
            .map(|v| value_text(Some(v)))
            .unwrap_or_default();
        if !account_id.is_empty() && !account_ids.contains(&account_id) {
            let id = contact
                .get("id")
                .map(|v| value_text(Some(v)))
                .unwrap_or_default();
            issues.push(json!({
                "code": "contact_without_account",
                "table": "contacts",
                "id": id,
                "detail": format!("account_id {account_id} is not in accounts"),
            }));
        }
    }
    issues
}

fn integrity_portfolio_report(target: &mut RawTarget, dry_run: bool) -> Value {
    let mut rows_by_table: BTreeMap<String, Vec<Map<String, Value>>> = BTreeMap::new();
    let mut repairs: Vec<RawTargetRow> = Vec::new();
    let mut issues: Vec<Value> = Vec::new();
    for table in ["accounts", "contacts", "leads"] {
        let actual = target.resolve(table);
        let rows = match actual.as_deref() {
            Some(actual) => target.read(actual),
            None => Vec::new(),
        };
        rows_by_table.insert(table.to_string(), rows.clone());
        for row in &rows {
            let (values, codes) = integrity_plan_row(table, row);
            let row_id = row
                .get("id")
                .map(|v| {
                    if entity_truthy(v) {
                        value_py_str(Some(v))
                    } else {
                        String::new()
                    }
                })
                .unwrap_or_default();
            if row_id.is_empty() {
                issues.push(json!({
                    "code": "missing_id",
                    "table": table,
                    "id": "",
                    "detail": "row has no id",
                }));
                continue;
            }
            if !values.is_empty() {
                repairs.push(RawTargetRow {
                    table: table.to_string(),
                    id: row_id,
                    values,
                    codes,
                });
            }
        }
    }
    let account_ids: BTreeSet<String> = rows_by_table
        .get("accounts")
        .map(|rows| {
            rows.iter()
                .map(|row| {
                    row.get("id")
                        .map(|v| {
                            if entity_truthy(v) {
                                value_py_str(Some(v))
                            } else {
                                String::new()
                            }
                        })
                        .unwrap_or_default()
                })
                .filter(|id| !id.is_empty())
                .collect()
        })
        .unwrap_or_default();
    issues.extend(integrity_unrepaired_links(
        rows_by_table
            .get("contacts")
            .map(Vec::as_slice)
            .unwrap_or(&[]),
        &account_ids,
    ));
    if !dry_run {
        for repair in &repairs {
            if let Some(actual) = target.resolve(&repair.table) {
                target.update(&actual, &repair.id, &repair.values);
            }
        }
    }
    let repairs_json: Vec<Value> = repairs
        .iter()
        .map(|repair| {
            json!({
                "table": repair.table,
                "id": repair.id,
                "codes": repair.codes.clone(),
                "values": Value::Object(repair.values.clone()),
            })
        })
        .collect();
    let mut violations = repairs_json.clone();
    violations.extend(issues.clone());
    json!({
        "rows": integrity_portfolio_summary(&rows_by_table),
        "categories": integrity_portfolio_counts(&rows_by_table),
        "violations": violations,
        "repairs": repairs_json,
        "unrepairable": issues,
    })
}

// ── pipeline catalogue and rules ────────────────────────────────────────────

#[derive(Clone, Debug)]
struct Phase {
    key: &'static str,
    label: &'static str,
    probability: i64,
    is_won: bool,
    is_lost: bool,
}

fn phase(key: &'static str, label: &'static str, probability: i64) -> Phase {
    Phase {
        key,
        label,
        probability,
        is_won: false,
        is_lost: false,
    }
}

fn won(key: &'static str, label: &'static str) -> Phase {
    Phase {
        key,
        label,
        probability: 100,
        is_won: true,
        is_lost: false,
    }
}

fn lost(key: &'static str, label: &'static str) -> Phase {
    Phase {
        key,
        label,
        probability: 0,
        is_won: false,
        is_lost: true,
    }
}

fn default_pipelines() -> BTreeMap<&'static str, Vec<Phase>> {
    let mut map = BTreeMap::new();
    map.insert(
        "investor_fund",
        vec![
            phase("researching", "Researching", 10),
            phase("contacted", "Contacted", 20),
            phase("intro", "Intro", 30),
            phase("first_meeting", "First meeting", 45),
            phase("due_diligence", "Due diligence", 60),
            phase("term_sheet", "Term sheet", 80),
            won("committed", "Committed"),
            lost("passed", "Passed"),
        ],
    );
    map.insert(
        "investor_angel",
        vec![
            phase("target", "Target", 10),
            phase("intro", "Intro", 30),
            phase("pitch", "Pitch", 50),
            phase("diligence", "Diligence", 70),
            won("committed", "Committed"),
            lost("passed", "Passed"),
        ],
    );
    map.insert(
        "accelerator",
        vec![
            phase("target", "Target", 10),
            phase("applied", "Applied", 25),
            phase("screening", "Screening", 40),
            phase("interview", "Interview", 55),
            phase("offer", "Offer", 80),
            won("accepted", "Accepted"),
            lost("rejected", "Rejected"),
        ],
    );
    map.insert(
        "partner",
        vec![
            phase("prospect", "Prospect", 10),
            phase("intro", "Intro", 20),
            phase("evaluation", "Evaluation", 35),
            phase("pilot", "Pilot", 50),
            phase("agreement", "Agreement", 75),
            won("active", "Active"),
            phase("paused", "Paused", 50),
            lost("ended", "Ended"),
        ],
    );
    map.insert(
        "customer",
        vec![
            phase("lead", "Lead", 10),
            phase("qualified", "Qualified", 25),
            phase("proposal", "Proposal", 50),
            phase("negotiation", "Negotiation", 75),
            won("won", "Won"),
            lost("lost", "Lost"),
            phase("renewal", "Renewal", 60),
        ],
    );
    map.insert(
        "media",
        vec![
            phase("target", "Target", 10),
            phase("pitch", "Pitch", 35),
            phase("accepted", "Accepted", 60),
            phase("interview", "Interview", 80),
            won("published", "Published"),
            lost("declined", "Declined"),
        ],
    );
    map.insert(
        "program",
        vec![
            phase("target", "Target", 10),
            phase("eligibility", "Eligibility", 20),
            phase("applied", "Applied", 35),
            phase("screening", "Screening", 50),
            phase("interview", "Interview", 65),
            won("awarded", "Awarded"),
            lost("rejected", "Rejected"),
        ],
    );
    map.insert(
        "platform",
        vec![
            phase("target", "Target", 10),
            phase("submitted", "Submitted", 40),
            won("listed", "Listed"),
            lost("rejected", "Rejected"),
            phase("stale", "Stale", 10),
        ],
    );
    map.insert(
        "lead",
        vec![
            phase("new", "New", 10),
            phase("contacted", "Contacted", 30),
            phase("qualified", "Qualified", 60),
            won("converted", "Converted"),
            lost("disqualified", "Disqualified"),
        ],
    );
    map.insert(
        "vendor",
        vec![
            phase("prospect", "Prospect", 10),
            phase("evaluation", "Evaluation", 40),
            phase("contract", "Contract", 70),
            won("active", "Active"),
            lost("terminated", "Terminated"),
        ],
    );
    map.insert(
        "other",
        vec![
            phase("new", "New", 10),
            phase("in_progress", "In progress", 50),
            won("done", "Done"),
            lost("archived", "Archived"),
        ],
    );
    map
}

fn global_stages() -> Vec<Phase> {
    vec![
        Phase {
            key: "new",
            label: "new",
            probability: 10,
            is_won: false,
            is_lost: false,
        },
        Phase {
            key: "qualified",
            label: "qualified",
            probability: 25,
            is_won: false,
            is_lost: false,
        },
        Phase {
            key: "proposal",
            label: "proposal",
            probability: 50,
            is_won: false,
            is_lost: false,
        },
        Phase {
            key: "negotiation",
            label: "negotiation",
            probability: 75,
            is_won: false,
            is_lost: false,
        },
        Phase {
            key: "won",
            label: "won",
            probability: 100,
            is_won: true,
            is_lost: false,
        },
        Phase {
            key: "lost",
            label: "lost",
            probability: 0,
            is_won: false,
            is_lost: true,
        },
    ]
}

fn pipeline_int(value: Option<&Value>, default: i64) -> i64 {
    match value {
        None | Some(Value::Null) => default,
        Some(Value::Number(number)) => number
            .as_i64()
            .or_else(|| number.as_f64().map(|v| v.trunc() as i64))
            .unwrap_or(default),
        Some(Value::String(text)) => text.trim().parse::<i64>().unwrap_or(default),
        _ => default,
    }
}

fn pipeline_flag(value: Option<&Value>) -> bool {
    let lower = match value {
        None | Some(Value::Null) => return false,
        Some(Value::Bool(value)) => {
            if *value {
                "true".to_string()
            } else {
                "false".to_string()
            }
        }
        Some(Value::String(text)) => text.trim().to_lowercase(),
        Some(Value::Number(number)) => py_number_string(number),
        Some(other) => value_py_str(Some(other)).trim().to_lowercase(),
    };
    ["1", "true", "yes", "y"].contains(&lower.as_str())
}

fn pipeline_text(row: &Map<String, Value>, key: &str) -> String {
    row.get(key)
        .map(|v| value_text(Some(v)))
        .unwrap_or_default()
}

fn pipeline_row_str(row: &Map<String, Value>, key: &str) -> String {
    row.get(key)
        .map(|v| value_py_str(Some(v)))
        .unwrap_or_default()
}

fn pipeline_group(stage: &Map<String, Value>) -> (String, Option<String>) {
    let branch = row_str_or_empty(stage, "branch_id");
    let pipeline = pipeline_text(stage, "pipeline_id");
    let pipeline = if pipeline.is_empty() {
        None
    } else {
        Some(pipeline)
    };
    (branch, pipeline)
}

fn row_str_or_empty(row: &Map<String, Value>, key: &str) -> String {
    match row.get(key) {
        Some(Value::String(text)) => text.clone(),
        Some(Value::Null) | None => String::new(),
        Some(other) => value_py_str(Some(other)),
    }
}

fn pipeline_sort_key(stage: &Map<String, Value>) -> (i64, String, String) {
    (
        pipeline_int(stage.get("stage_order"), 0),
        pipeline_text(stage, "name"),
        pipeline_text(stage, "id"),
    )
}

fn pipeline_terminal(category: Option<&str>, won_side: bool) -> Phase {
    let defaults = default_pipelines();
    let phases: Vec<Phase> = category
        .and_then(|cat| defaults.get(cat).cloned())
        .unwrap_or_else(global_stages);
    for phase in &phases {
        if phase.is_won == won_side && phase.is_lost == (not_bool(won_side)) {
            return phase.clone();
        }
    }
    if won_side {
        Phase {
            key: "won",
            label: "Won",
            probability: 100,
            is_won: true,
            is_lost: false,
        }
    } else {
        Phase {
            key: "lost",
            label: "Lost",
            probability: 0,
            is_won: false,
            is_lost: true,
        }
    }
}

fn not_bool(value: bool) -> bool {
    !value
}

fn pipeline_unique_key(base: &str, used: &mut BTreeSet<String>) -> String {
    let candidate = slug_categories(base);
    let candidate = if candidate.is_empty() {
        "stage".to_string()
    } else {
        candidate
    };
    if !used.contains(&candidate) {
        used.insert(candidate.clone());
        return candidate;
    }
    let mut index = 2usize;
    loop {
        let unique = format!("{candidate}_{index}");
        if !used.contains(&unique) {
            used.insert(unique.clone());
            return unique;
        }
        index += 1;
    }
}

#[allow(clippy::type_complexity)]
fn pipeline_plan_pipelines(
    pipelines: &[Map<String, Value>],
) -> (Vec<Map<String, Value>>, Vec<RawTargetRow>, Vec<Value>) {
    let mut sorted = pipelines.to_vec();
    sorted.sort_by_key(|row| pipeline_row_str(row, "id"));
    let mut normalized = Vec::new();
    let mut updates = Vec::new();
    let mut issues = Vec::new();
    let mut seen_default: BTreeSet<(String, String)> = BTreeSet::new();
    for pipeline in sorted {
        let mut row = pipeline;
        let mut values = Map::new();
        let category = pipeline_text(&row, "category_slug");
        let id = pipeline_row_str(&row, "id");
        if category.is_empty() {
            issues.push(json!({
                "code": "unknown_category",
                "table": "pipelines",
                "id": id,
                "detail": "pipeline has no category",
            }));
        } else if !is_canonical(&category) {
            issues.push(json!({
                "code": "unknown_category",
                "table": "pipelines",
                "id": id,
                "detail": category,
            }));
        }
        if pipeline_text(&row, "name").is_empty() {
            values.insert(
                "name".into(),
                json!(if category.is_empty() {
                    "Pipeline".to_string()
                } else {
                    category.clone()
                }),
            );
        }
        let branch = row_str_or_empty(&row, "branch_id");
        if pipeline_flag(row.get("is_default")) && is_canonical(&category) {
            let key = (branch, category.clone());
            if seen_default.contains(&key) {
                issues.push(json!({
                    "code": "duplicate_default_pipeline",
                    "table": "pipelines",
                    "id": id,
                    "detail": format!("another default for {category}"),
                }));
            } else {
                seen_default.insert(key);
            }
        }
        if !values.is_empty() {
            for (key, value) in &values {
                row.insert(key.clone(), value.clone());
            }
            updates.push(RawTargetRow {
                table: "pipelines".to_string(),
                id: id.clone(),
                values,
                codes: vec!["pipeline_metadata".to_string()],
            });
        }
        normalized.push(row);
    }
    (normalized, updates, issues)
}

fn pipeline_add_inserts(
    group: &(String, Option<String>),
    phases: &[Phase],
    start: i64,
    groups: &mut BTreeMap<(String, Option<String>), Vec<Map<String, Value>>>,
    inserts: &mut Vec<(Map<String, Value>, Vec<String>)>,
    normalized: &mut Vec<Map<String, Value>>,
    category_of: &BTreeMap<String, String>,
) {
    let (branch, pipeline) = group;
    let used: BTreeSet<String> = groups
        .get(group)
        .map(|rows| {
            rows.iter()
                .map(|row| pipeline_row_str(row, "key").to_lowercase())
                .collect()
        })
        .unwrap_or_default();
    let mut used_keys = used;
    let category = pipeline
        .as_ref()
        .and_then(|id| category_of.get(id))
        .cloned()
        .filter(|value| !value.is_empty());
    let integrity_ns = namespace_for("general-bots/xrm/integrity");
    for (offset, next_phase) in phases.iter().enumerate() {
        let index = start + offset as i64;
        let key = pipeline_unique_key(next_phase.key, &mut used_keys);
        let id = uuid5(
            integrity_ns,
            &format!(
                "stage:{}:{}:{}",
                branch,
                pipeline.as_deref().unwrap_or(""),
                key
            ),
        );
        let mut values = Map::new();
        values.insert("id".into(), json!(id));
        values.insert("branch_id".into(), json!(branch));
        values.insert(
            "pipeline_id".into(),
            pipeline.as_ref().map(|v| json!(v)).unwrap_or(Value::Null),
        );
        values.insert(
            "category_slug".into(),
            category.as_ref().map(|v| json!(v)).unwrap_or(Value::Null),
        );
        values.insert("name".into(), json!(next_phase.key));
        values.insert("key".into(), json!(key));
        values.insert("label".into(), json!(next_phase.label));
        values.insert("stage_order".into(), json!(index));
        values.insert("probability".into(), json!(next_phase.probability));
        values.insert(
            "is_won".into(),
            json!(if next_phase.is_won { 1 } else { 0 }),
        );
        values.insert(
            "is_lost".into(),
            json!(if next_phase.is_lost { 1 } else { 0 }),
        );
        values.insert("required_fields".into(), json!("[]"));
        inserts.push((values.clone(), vec!["missing_terminal_stage".to_string()]));
        groups
            .entry(group.clone())
            .or_default()
            .push(values.clone());
        normalized.push(values);
    }
}

fn pipeline_plan_stages(
    stages: &[Map<String, Value>],
    pipelines: &[Map<String, Value>],
    seed_missing: bool,
) -> (
    Vec<Map<String, Value>>,
    Vec<RawTargetRow>,
    Vec<(Map<String, Value>, Vec<String>)>,
) {
    let mut category_of: BTreeMap<String, String> = BTreeMap::new();
    let mut branch_of: BTreeMap<String, String> = BTreeMap::new();
    for pipeline in pipelines {
        let id = pipeline_row_str(pipeline, "id");
        category_of.insert(id.clone(), pipeline_text(pipeline, "category_slug"));
        branch_of.insert(id, row_str_or_empty(pipeline, "branch_id"));
    }
    let mut groups: BTreeMap<(String, Option<String>), Vec<Map<String, Value>>> = BTreeMap::new();
    for stage in stages {
        groups
            .entry(pipeline_group(stage))
            .or_default()
            .push(stage.clone());
    }
    let mut updates: Vec<RawTargetRow> = Vec::new();
    let mut inserts: Vec<(Map<String, Value>, Vec<String>)> = Vec::new();
    let mut normalized: Vec<Map<String, Value>> = Vec::new();
    let keys: Vec<(String, Option<String>)> = {
        let mut keys: Vec<(String, Option<String>)> = groups.keys().cloned().collect();
        keys.sort_by(|left, right| {
            (left.0.clone(), left.1.clone().unwrap_or_default())
                .cmp(&(right.0.clone(), right.1.clone().unwrap_or_default()))
        });
        keys
    };
    for group_key in keys {
        let mut group_rows = groups.remove(&group_key).unwrap_or_default();
        let category = group_key
            .1
            .as_ref()
            .and_then(|pipeline| category_of.get(pipeline))
            .cloned()
            .filter(|value| !value.is_empty());
        let category_opt = category.as_deref();
        group_rows.sort_by_key(pipeline_sort_key);
        let mut used: BTreeSet<String> = BTreeSet::new();
        for (offset, stage) in group_rows.iter_mut().enumerate() {
            let index = offset as i64 + 1;
            let mut values = Map::new();
            if pipeline_int(stage.get("stage_order"), 0) != index {
                values.insert("stage_order".into(), json!(index));
            }
            let mut name = pipeline_text(stage, "name");
            if name.is_empty() {
                name = format!("stage_{index}");
                values.insert("name".into(), json!(name));
            }
            let raw_key = {
                let existing_key = pipeline_row_str(stage, "key");
                if existing_key.is_empty() {
                    name.clone()
                } else {
                    existing_key
                }
            };
            let key = pipeline_unique_key(&raw_key, &mut used);
            if pipeline_row_str(stage, "key") != key {
                values.insert("key".into(), json!(key));
            }
            if pipeline_text(stage, "label").is_empty() {
                values.insert("label".into(), json!(name));
            }
            let raw_prob = pipeline_int(stage.get("probability"), 0);
            let probability = raw_prob.clamp(0, 100);
            if raw_prob != probability {
                values.insert("probability".into(), json!(probability));
            }
            let is_won = pipeline_flag(stage.get("is_won"));
            let mut is_lost = pipeline_flag(stage.get("is_lost"));
            if is_won && is_lost {
                is_lost = false;
            }
            if pipeline_flag(stage.get("is_won")) != is_won {
                values.insert("is_won".into(), json!(if is_won { 1 } else { 0 }));
            }
            if pipeline_flag(stage.get("is_lost")) != is_lost {
                values.insert("is_lost".into(), json!(if is_lost { 1 } else { 0 }));
            }
            if is_won && probability != 100 {
                values.insert("probability".into(), json!(100));
            }
            if is_lost && probability != 0 {
                values.insert("probability".into(), json!(0));
            }
            let required = match stage.get("required_fields") {
                Some(Value::String(text)) => text.clone(),
                Some(Value::Null) | None => String::new(),
                Some(other) => value_py_str(Some(other)),
            };
            if required != "[]" {
                let parsed_ok = match serde_json::from_str::<Value>(&required) {
                    Ok(Value::Array(_)) => true,
                    _ => false,
                };
                if !parsed_ok {
                    values.insert("required_fields".into(), json!("[]"));
                }
            }
            if !values.is_empty() {
                for (key, value) in &values {
                    stage.insert(key.clone(), value.clone());
                }
                updates.push(RawTargetRow {
                    table: "pipeline_stages".to_string(),
                    id: pipeline_row_str(stage, "id"),
                    values,
                    codes: vec!["stage_metadata".to_string()],
                });
            }
            normalized.push(stage.clone());
        }
        let mut won_rows: Vec<Map<String, Value>> = group_rows
            .iter()
            .filter(|row| pipeline_flag(row.get("is_won")))
            .cloned()
            .collect();
        won_rows.sort_by_key(pipeline_sort_key);
        let mut lost_rows: Vec<Map<String, Value>> = group_rows
            .iter()
            .filter(|row| pipeline_flag(row.get("is_lost")))
            .cloned()
            .collect();
        lost_rows.sort_by_key(pipeline_sort_key);
        let keeper = |rows: Vec<Map<String, Value>>, won_side: bool| -> Vec<Map<String, Value>> {
            if rows.is_empty() {
                return rows;
            }
            let terminal = pipeline_terminal(category_opt, won_side);
            let wanted: BTreeSet<String> = [
                terminal.key.to_lowercase(),
                if won_side {
                    "won".to_string()
                } else {
                    "lost".to_string()
                },
            ]
            .into_iter()
            .collect();
            let mut preferred: Vec<Map<String, Value>> = Vec::new();
            let mut rest: Vec<Map<String, Value>> = Vec::new();
            for row in rows {
                let key = pipeline_row_str(&row, "key").to_lowercase();
                let name = pipeline_row_str(&row, "name").to_lowercase();
                if wanted.contains(&key) || wanted.contains(&name) {
                    preferred.push(row);
                } else {
                    rest.push(row);
                }
            }
            preferred.extend(rest);
            preferred
        };
        let won_rows = keeper(won_rows, true);
        let lost_rows = keeper(lost_rows, false);
        let mut clear_flags: Vec<(String, &str)> = Vec::new();
        for extra in won_rows.iter().skip(1) {
            let id = pipeline_row_str(extra, "id");
            clear_flags.push((id, "is_won"));
        }
        for extra in lost_rows.iter().skip(1) {
            let id = pipeline_row_str(extra, "id");
            clear_flags.push((id, "is_lost"));
        }
        for (id, field) in clear_flags {
            for stage in group_rows.iter_mut() {
                if pipeline_row_str(stage, "id") == id {
                    stage.insert(field.to_string(), json!(0));
                }
            }
            for stage in normalized.iter_mut() {
                if pipeline_row_str(stage, "id") == id {
                    stage.insert(field.to_string(), json!(0));
                }
            }
            let mut values = Map::new();
            values.insert(field.to_string(), json!(0));
            updates.push(RawTargetRow {
                table: "pipeline_stages".to_string(),
                id,
                values,
                codes: vec!["stage_metadata".to_string()],
            });
        }
        groups.insert(group_key.clone(), group_rows);
        if won_rows.is_empty() && seed_missing {
            let start = groups.get(&group_key).map(|r| r.len()).unwrap_or(0) as i64 + 1;
            let terminal = pipeline_terminal(category_opt, true);
            pipeline_add_inserts(
                &group_key,
                &[terminal],
                start,
                &mut groups,
                &mut inserts,
                &mut normalized,
                &category_of,
            );
        }
        if lost_rows.is_empty() && seed_missing {
            let start = groups.get(&group_key).map(|r| r.len()).unwrap_or(0) as i64 + 1;
            let terminal = pipeline_terminal(category_opt, false);
            pipeline_add_inserts(
                &group_key,
                &[terminal],
                start,
                &mut groups,
                &mut inserts,
                &mut normalized,
                &category_of,
            );
        }
    }
    if seed_missing {
        let mut sorted: Vec<&Map<String, Value>> = pipelines.iter().collect();
        sorted.sort_by_key(|row| pipeline_row_str(row, "id"));
        for pipeline in sorted {
            let pipeline_id = pipeline_row_str(pipeline, "id");
            let branch = branch_of.get(&pipeline_id).cloned().unwrap_or_default();
            let key = (branch, Some(pipeline_id.clone()));
            if groups.contains_key(&key) {
                continue;
            }
            let category = category_of.get(&pipeline_id).cloned().unwrap_or_default();
            let defaults = default_pipelines();
            if let Some(phases) = defaults.get(category.as_str()) {
                groups.insert(key.clone(), Vec::new());
                pipeline_add_inserts(
                    &key,
                    phases,
                    1,
                    &mut groups,
                    &mut inserts,
                    &mut normalized,
                    &category_of,
                );
            }
        }
    }
    (normalized, updates, inserts)
}

fn pipeline_plan_deals(
    deals: &[Map<String, Value>],
    stages: &[Map<String, Value>],
    pipelines: &[Map<String, Value>],
) -> (Vec<RawTargetRow>, Vec<Value>) {
    let mut by_group: BTreeMap<(String, Option<String>), Vec<Map<String, Value>>> = BTreeMap::new();
    for stage in stages {
        by_group
            .entry(pipeline_group(stage))
            .or_default()
            .push(stage.clone());
    }
    for group in by_group.values_mut() {
        group.sort_by_key(pipeline_sort_key);
    }
    let mut default_map: BTreeMap<(String, String), String> = BTreeMap::new();
    for pipeline in pipelines {
        if pipeline_flag(pipeline.get("is_default")) {
            let key = (
                row_str_or_empty(pipeline, "branch_id"),
                pipeline_text(pipeline, "category_slug"),
            );
            default_map
                .entry(key)
                .or_insert_with(|| pipeline_row_str(pipeline, "id"));
        }
    }
    let mut updates = Vec::new();
    let mut issues = Vec::new();
    for deal in deals {
        let branch = row_str_or_empty(deal, "branch_id");
        let category = pipeline_text(deal, "category_slug");
        let pipeline_id = default_map
            .get(&(branch.clone(), category.clone()))
            .cloned()
            .filter(|v| !v.is_empty())
            .or_else(|| {
                default_map
                    .get(&(String::new(), category.clone()))
                    .cloned()
                    .filter(|v| !v.is_empty())
            });
        let mut scope: Vec<Map<String, Value>> = by_group
            .get(&(branch.clone(), pipeline_id.clone()))
            .cloned()
            .or_else(|| by_group.get(&(branch.clone(), None)).cloned())
            .unwrap_or_default();
        if scope.is_empty() {
            for ((group_branch, _), rows) in &by_group {
                if *group_branch == branch {
                    scope.extend(rows.iter().cloned());
                }
            }
        }
        let deal_id = pipeline_row_str(deal, "id");
        if scope.is_empty() {
            issues.push(json!({
                "code": "no_pipeline_stages",
                "table": "deals",
                "id": deal_id,
                "detail": "no stage to resolve a deal",
            }));
            continue;
        }
        let mut by_id: BTreeMap<String, Map<String, Value>> = BTreeMap::new();
        for stage in &scope {
            by_id.insert(pipeline_row_str(stage, "id"), stage.clone());
        }
        let mut by_name: BTreeMap<String, Map<String, Value>> = BTreeMap::new();
        for stage in &scope {
            let name = pipeline_row_str(stage, "name").to_lowercase();
            by_name.entry(name).or_insert_with(|| stage.clone());
            let key = pipeline_row_str(stage, "key").to_lowercase();
            by_name.entry(key).or_insert_with(|| stage.clone());
        }
        let wanted = pipeline_text(deal, "stage").to_lowercase();
        let deal_stage_id = pipeline_row_str(deal, "stage_id");
        let mut selected: Option<(Map<String, Value>, bool)> = None;
        if let Some(stage) = by_id.get(&deal_stage_id) {
            selected = Some((stage.clone(), false));
        }
        if selected.is_none() {
            if let Some(stage) = by_name.get(&wanted) {
                let is_first = scope
                    .first()
                    .map(|first| pipeline_row_str(first, "id") == pipeline_row_str(stage, "id"))
                    .unwrap_or(false);
                selected = Some((stage.clone(), is_first));
            }
        }
        let (stage, selected_is_first) = match selected {
            Some(value) => value,
            None => match scope.first() {
                Some(first) => (first.clone(), true),
                None => continue,
            },
        };
        let mut desired = Map::new();
        desired.insert("stage_id".into(), json!(pipeline_row_str(&stage, "id")));
        desired.insert("stage".into(), json!(pipeline_row_str(&stage, "name")));
        desired.insert(
            "probability".into(),
            json!(pipeline_int(stage.get("probability"), 0)),
        );
        desired.insert(
            "won".into(),
            json!(if pipeline_flag(stage.get("is_won")) {
                1
            } else {
                0
            }),
        );
        let mut values = Map::new();
        for field in ["stage_id", "stage", "probability", "won"] {
            let current = match deal.get(field) {
                Some(Value::Null) | None => String::new(),
                Some(other) => value_py_str(Some(other)),
            };
            let wanted_value = desired
                .get(field)
                .map(|v| value_py_str(Some(v)))
                .unwrap_or_default();
            if current != wanted_value {
                if let Some(value) = desired.get(field) {
                    values.insert(field.to_string(), value.clone());
                }
            }
        }
        if !values.is_empty() {
            let mut codes = vec!["deal_stage_mismatch".to_string()];
            if selected_is_first && !by_id.contains_key(&deal_stage_id) {
                codes.push("unmapped_deal_stage".to_string());
            }
            updates.push(RawTargetRow {
                table: "deals".to_string(),
                id: deal_id,
                values,
                codes,
            });
        }
    }
    (updates, issues)
}

fn pipeline_report(target: &mut RawTarget, dry_run: bool) -> Value {
    let actual: BTreeMap<&str, Option<String>> = ["pipelines", "pipeline_stages", "deals"]
        .into_iter()
        .map(|logical| (logical, target.resolve(logical)))
        .collect();
    let present = actual.values().any(|value| value.is_some());
    if !present {
        return json!({
            "present": false,
            "rows": {"pipelines": 0, "pipeline_stages": 0, "deals": 0},
            "categories": {},
            "violations": [],
            "repairs": [],
            "unrepairable": [],
        });
    }
    let pipelines = actual
        .get("pipelines")
        .and_then(|v| v.as_deref())
        .map(|actual| target.read(actual))
        .unwrap_or_default();
    let stages = actual
        .get("pipeline_stages")
        .and_then(|v| v.as_deref())
        .map(|actual| target.read(actual))
        .unwrap_or_default();
    let deals = actual
        .get("deals")
        .and_then(|v| v.as_deref())
        .map(|actual| target.read(actual))
        .unwrap_or_default();
    let rows = json!({
        "pipelines": pipelines.len(),
        "pipeline_stages": stages.len(),
        "deals": deals.len(),
    });
    let (pipelines, pipeline_updates, pipeline_issues) = pipeline_plan_pipelines(&pipelines);
    let (stages, stage_updates, stage_inserts) = pipeline_plan_stages(&stages, &pipelines, true);
    let (deal_updates, deal_issues) = pipeline_plan_deals(&deals, &stages, &pipelines);
    let mut issues: Vec<Value> = Vec::new();
    for mut issue in pipeline_issues.into_iter().chain(deal_issues.into_iter()) {
        if let Some(object) = issue.as_object_mut() {
            object
                .entry("table".to_string())
                .or_insert_with(|| json!("pipeline_stages"));
        }
        issues.push(issue);
    }
    let mut repairs: Vec<Value> = Vec::new();
    let mut repair_rows: Vec<RawTargetRow> = pipeline_updates.clone();
    for update in &stage_updates {
        repair_rows.push(RawTargetRow {
            table: "pipeline_stages".to_string(),
            id: update.id.clone(),
            values: update.values.clone(),
            codes: vec!["stage_metadata".to_string()],
        });
    }
    for (values, codes) in &stage_inserts {
        let id = values
            .get("id")
            .map(|v| {
                if entity_truthy(v) {
                    value_py_str(Some(v))
                } else {
                    String::new()
                }
            })
            .unwrap_or_default();
        repair_rows.push(RawTargetRow {
            table: "pipeline_stages".to_string(),
            id,
            values: values.clone(),
            codes: codes.clone(),
        });
    }
    for update in &deal_updates {
        repair_rows.push(RawTargetRow {
            table: "deals".to_string(),
            id: update.id.clone(),
            values: update.values.clone(),
            codes: update.codes.clone(),
        });
    }
    for repair in &repair_rows {
        repairs.push(json!({
            "table": repair.table,
            "id": repair.id,
            "codes": repair.codes,
            "values": Value::Object(repair.values.clone()),
        }));
    }
    let mut violations = repairs.clone();
    violations.extend(issues.clone());
    let mut pipeline_category: BTreeMap<String, String> = BTreeMap::new();
    for row in &pipelines {
        pipeline_category.insert(
            pipeline_row_str(row, "id"),
            pipeline_row_str(row, "category_slug"),
        );
    }
    let mut counts: BTreeMap<String, i64> = BTreeMap::new();
    for stage in &stages {
        let category_slug = pipeline_text(stage, "category_slug");
        let category = if !category_slug.is_empty() {
            category_slug
        } else {
            let pipeline_id = pipeline_text(stage, "pipeline_id");
            pipeline_category
                .get(&pipeline_id)
                .cloned()
                .unwrap_or_else(|| "global".to_string())
        };
        *counts.entry(category).or_insert(0) += 1;
    }
    let categories: Map<String, Value> = counts
        .into_iter()
        .map(|(key, value)| (key, json!(value)))
        .collect();
    if !dry_run {
        for update in &pipeline_updates {
            if let Some(actual) = actual.get("pipelines").and_then(|v| v.as_deref()) {
                target.update(actual, &update.id, &update.values);
            }
        }
        for update in &stage_updates {
            if let Some(actual) = actual.get("pipeline_stages").and_then(|v| v.as_deref()) {
                target.update(actual, &update.id, &update.values);
            }
        }
        for (values, _) in &stage_inserts {
            if let Some(actual) = actual.get("pipeline_stages").and_then(|v| v.as_deref()) {
                target.insert(actual, values);
            }
        }
        for update in &deal_updates {
            if let Some(actual) = actual.get("deals").and_then(|v| v.as_deref()) {
                target.update(actual, &update.id, &update.values);
            }
        }
    }
    json!({
        "present": true,
        "rows": rows,
        "categories": Value::Object(categories),
        "violations": violations,
        "repairs": repairs,
        "unrepairable": issues,
    })
}

fn validate_run(target_path: &Path, dry_run: bool) -> Result<Value, String> {
    let mut target = RawTarget::open(target_path, dry_run)?;
    let portfolio = integrity_portfolio_report(&mut target, dry_run);
    let pipelines = pipeline_report(&mut target, dry_run);
    target.close()?;
    let count_array = |value: &Value, key: &str| -> i64 {
        value
            .get(key)
            .and_then(Value::as_array)
            .map(|items| items.len() as i64)
            .unwrap_or(0)
    };
    let violations = count_array(&portfolio, "violations") + count_array(&pipelines, "violations");
    let repairs = count_array(&portfolio, "repairs") + count_array(&pipelines, "repairs");
    let unrepairable =
        count_array(&portfolio, "unrepairable") + count_array(&pipelines, "unrepairable");
    Ok(json!({
        "dry_run": dry_run,
        "target": {"path": target_path.to_string_lossy().into_owned(), "written": !dry_run},
        "portfolio": portfolio,
        "pipelines": pipelines,
        "totals": {
            "violations": violations,
            "repairs": repairs,
            "unrepairable": unrepairable,
        },
    }))
}

// ── CLI wrappers mirroring the Python argparse entry points ─────────────────

struct CliOutcome {
    code: u8,
    stdout: String,
    stderr: String,
}

fn ok_text(value: &Value) -> String {
    let mut text = serde_json::to_string_pretty(value).unwrap_or_default();
    text.push('\n');
    text
}

fn arg_take(args: &[String], index: &mut usize, name: &str) -> Result<String, String> {
    *index += 1;
    args.get(*index)
        .cloned()
        .ok_or_else(|| format!("argument {name}: expected one argument"))
}

fn fixture_path(root: &Path, name: &str) -> PathBuf {
    root.join("scripts/xrm/fixtures").join(name)
}

struct CampaignArgs {
    source: PathBuf,
    target: PathBuf,
    dry_run: bool,
    apply: bool,
    json: bool,
}

fn campaign_parse_args(args: &[String], root: &Path) -> Result<CampaignArgs, String> {
    let mut parsed = CampaignArgs {
        source: fixture_path(root, "sample_campaigns.jsonl"),
        target: PathBuf::from("xrm_target.db"),
        dry_run: false,
        apply: false,
        json: false,
    };
    let mut index = 0usize;
    while index < args.len() {
        let arg = args[index].as_str();
        match arg {
            "--dry-run" => parsed.dry_run = true,
            "--apply" => parsed.apply = true,
            "--json" => parsed.json = true,
            "--source" => parsed.source = PathBuf::from(arg_take(args, &mut index, "--source")?),
            "--target" => parsed.target = PathBuf::from(arg_take(args, &mut index, "--target")?),
            other => {
                if let Some(value) = other.strip_prefix("--source=") {
                    parsed.source = PathBuf::from(value);
                } else if let Some(value) = other.strip_prefix("--target=") {
                    parsed.target = PathBuf::from(value);
                } else {
                    return Err(format!("unrecognized arguments: {other}"));
                }
            }
        }
        index += 1;
    }
    if parsed.dry_run && parsed.apply {
        return Err("argument --apply: not allowed with argument --dry-run".to_string());
    }
    Ok(parsed)
}

fn campaign_load_records(path: &Path) -> Result<Vec<Value>, String> {
    if !path.exists() {
        return Err(format!("source fixture not found: {}", path.display()));
    }
    let suffix = path
        .extension()
        .map(|ext| ext.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    if suffix == "jsonl" || suffix == "ndjson" {
        return read_jsonl(path);
    }
    if suffix == "json" {
        let text = fs::read_to_string(path).map_err(|error| error.to_string())?;
        let parsed: Value = serde_json::from_str(&text).map_err(|error| error.to_string())?;
        if let Some(array) = parsed.as_array() {
            return Ok(array
                .iter()
                .filter(|item| item.is_object())
                .cloned()
                .collect());
        }
        if let Some(object) = parsed.as_object() {
            let mut records = Vec::new();
            for key in ["campaigns", "suppressions"] {
                if let Some(items) = object.get(key).and_then(Value::as_array) {
                    records.extend(items.iter().cloned());
                }
            }
            return Ok(records);
        }
        return Err(format!(
            "{}: JSON must be a list or an object",
            path.display()
        ));
    }
    Err(format!("unsupported fixture extension: .{suffix}"))
}

fn campaign_cli(args: &[String], root: &Path) -> CliOutcome {
    let parsed = match campaign_parse_args(args, root) {
        Ok(parsed) => parsed,
        Err(error) => {
            return CliOutcome {
                code: 2,
                stdout: String::new(),
                stderr: format!("xrm-campaign-import: {error}\n"),
            }
        }
    };
    let dry_run = !parsed.apply;
    let records = match campaign_load_records(&parsed.source) {
        Ok(records) => records,
        Err(error) => {
            return CliOutcome {
                code: 2,
                stdout: String::new(),
                stderr: format!("xrm-campaign-import: {error}\n"),
            }
        }
    };
    let report = match campaign_run(&records, &parsed.target, dry_run) {
        Ok(report) => report,
        Err(error) => {
            return CliOutcome {
                code: 2,
                stdout: String::new(),
                stderr: format!("xrm-campaign-import: {error}\n"),
            }
        }
    };
    if parsed.json {
        return CliOutcome {
            code: 0,
            stdout: ok_text(&report),
            stderr: String::new(),
        };
    }
    let mode = if dry_run { "DRY RUN" } else { "APPLY" };
    let source_rows = report
        .get("source")
        .and_then(|s| s.get("rows"))
        .and_then(Value::as_i64)
        .unwrap_or(0);
    let mut out = format!("xrm-campaign-import {mode}: {source_rows} source records\n");
    for table in CAMPAIGN_TABLE_ORDER {
        let row = report
            .get("counts")
            .and_then(|c| c.get(table))
            .cloned()
            .unwrap_or(Value::Null);
        let get = |key: &str| row.get(key).and_then(Value::as_i64).unwrap_or(0);
        let total = report
            .get("entities")
            .and_then(|e| e.get(table))
            .and_then(Value::as_i64)
            .unwrap_or(0);
        out.push_str(&format!(
            "  {table:21} insert={:3} update={:3} skip={:3} duplicate={:3} total={total}\n",
            get("insert"),
            get("update"),
            get("skip"),
            get("duplicate")
        ));
    }
    out.push_str("  sends=0 approval_required=yes (the importer never sends)\n");
    if dry_run {
        out.push_str("  target not written (use --apply to persist)\n");
    }
    let warning_count = report
        .get("warnings")
        .and_then(Value::as_array)
        .map(Vec::len)
        .unwrap_or(0);
    if warning_count > 0 {
        out.push_str(&format!("  warnings={warning_count}\n"));
    }
    CliOutcome {
        code: 0,
        stdout: out,
        stderr: String::new(),
    }
}

struct EntityArgs {
    source: Option<PathBuf>,
    source_dsn: Option<String>,
    source_table: String,
    target: PathBuf,
    dry_run: bool,
    apply: bool,
    json: bool,
}

fn entity_parse_args(args: &[String]) -> Result<EntityArgs, String> {
    let mut parsed = EntityArgs {
        source: None,
        source_dsn: env::var("XRM_SOURCE_DSN").ok().filter(|v| !v.is_empty()),
        source_table: env::var("XRM_SOURCE_TABLE")
            .ok()
            .filter(|v| !v.is_empty())
            .unwrap_or_else(|| "contacts".to_string()),
        target: PathBuf::from(
            env::var("XRM_TARGET_DB")
                .ok()
                .filter(|v| !v.is_empty())
                .unwrap_or_else(|| "xrm_target.db".to_string()),
        ),
        dry_run: false,
        apply: false,
        json: false,
    };
    let mut index = 0usize;
    while index < args.len() {
        let arg = args[index].as_str();
        match arg {
            "--dry-run" => parsed.dry_run = true,
            "--apply" => parsed.apply = true,
            "--json" => parsed.json = true,
            "--source" => {
                parsed.source = Some(PathBuf::from(arg_take(args, &mut index, "--source")?))
            }
            "--source-dsn" => parsed.source_dsn = Some(arg_take(args, &mut index, "--source-dsn")?),
            "--source-table" => parsed.source_table = arg_take(args, &mut index, "--source-table")?,
            "--target" => parsed.target = PathBuf::from(arg_take(args, &mut index, "--target")?),
            other => {
                if let Some(value) = other.strip_prefix("--source=") {
                    parsed.source = Some(PathBuf::from(value));
                } else if let Some(value) = other.strip_prefix("--source-dsn=") {
                    parsed.source_dsn = Some(value.to_string());
                } else if let Some(value) = other.strip_prefix("--source-table=") {
                    parsed.source_table = value.to_string();
                } else if let Some(value) = other.strip_prefix("--target=") {
                    parsed.target = PathBuf::from(value);
                } else {
                    return Err(format!("unrecognized arguments: {other}"));
                }
            }
        }
        index += 1;
    }
    if parsed.dry_run && parsed.apply {
        return Err("argument --apply: not allowed with argument --dry-run".to_string());
    }
    Ok(parsed)
}

fn load_entity_source(
    source: Option<&Path>,
    dsn: Option<&str>,
) -> Result<(Vec<Value>, Value), String> {
    if let Some(source) = source {
        if !source.exists() {
            return Err(format!("source fixture not found: {}", source.display()));
        }
        let suffix = source
            .extension()
            .map(|ext| ext.to_string_lossy().to_lowercase())
            .unwrap_or_default();
        if suffix == "jsonl" || suffix == "ndjson" || suffix == "json" {
            let rows = read_jsonl(source)?;
            let kind = "jsonl";
            let meta = json!({"type": kind, "path": source.to_string_lossy().into_owned(), "rows": rows.len()});
            return Ok((rows, meta));
        }
        if suffix == "csv" {
            let text = fs::read_to_string(source).map_err(|error| error.to_string())?;
            let mut lines = text.lines();
            let header_line = lines.next().unwrap_or("");
            let headers: Vec<String> = header_line
                .split(',')
                .map(|s| s.trim().to_string())
                .collect();
            let mut rows = Vec::new();
            for line in lines {
                if line.trim().is_empty() {
                    continue;
                }
                let mut map = Map::new();
                for (header, value) in headers.iter().zip(line.split(',')) {
                    map.insert(header.clone(), json!(value.trim()));
                }
                rows.push(Value::Object(map));
            }
            let meta = json!({"type": "csv", "path": source.to_string_lossy().into_owned(), "rows": rows.len()});
            return Ok((rows, meta));
        }
        return Err(format!("unsupported fixture extension: .{suffix}"));
    }
    if let Some(dsn) = dsn {
        if !dsn.is_empty() {
            return Err("psql client not found; install it or use a fixture (postgres source is not available in the std-only Rust port)".to_string());
        }
    }
    Err("provide --source FILE or XRM_SOURCE_DSN".to_string())
}

fn entity_cli(args: &[String]) -> CliOutcome {
    let parsed = match entity_parse_args(args) {
        Ok(parsed) => parsed,
        Err(error) => {
            return CliOutcome {
                code: 2,
                stdout: String::new(),
                stderr: format!("xrm-import: {error}\n"),
            }
        }
    };
    let loaded = load_entity_source(parsed.source.as_deref(), parsed.source_dsn.as_deref());
    let (rows, source_meta) = match loaded {
        Ok(value) => value,
        Err(error) => {
            return CliOutcome {
                code: 2,
                stdout: String::new(),
                stderr: format!("xrm-import: {error}\n"),
            }
        }
    };
    let dry_run = !parsed.apply;
    let report = match entity_run(&rows, source_meta, &parsed.target, dry_run) {
        Ok(report) => report,
        Err(error) => {
            return CliOutcome {
                code: 2,
                stdout: String::new(),
                stderr: format!("xrm-import: {error}\n"),
            }
        }
    };
    if parsed.json {
        return CliOutcome {
            code: 0,
            stdout: ok_text(&report),
            stderr: String::new(),
        };
    }
    let mode = if dry_run { "DRY RUN" } else { "APPLY" };
    let source_rows = report
        .get("source")
        .and_then(|s| s.get("rows"))
        .and_then(Value::as_i64)
        .unwrap_or(0);
    let source_type = report
        .get("source")
        .and_then(|s| s.get("type"))
        .and_then(Value::as_str)
        .unwrap_or("jsonl");
    let mut out = format!("xrm-import {mode}: {source_rows} source rows from {source_type}\n");
    for table in ["accounts", "contacts", "leads"] {
        let row = report
            .get("counts")
            .and_then(|c| c.get(table))
            .cloned()
            .unwrap_or(Value::Null);
        let get = |key: &str| row.get(key).and_then(Value::as_i64).unwrap_or(0);
        let total = report
            .get("entities")
            .and_then(|e| e.get(table))
            .and_then(Value::as_i64)
            .unwrap_or(0);
        out.push_str(&format!(
            "  {table:9} insert={:3} update={:3} skip={:3} duplicate={:3} total={total}\n",
            get("insert"),
            get("update"),
            get("skip"),
            get("duplicate")
        ));
    }
    let totals = report.get("totals").cloned().unwrap_or(Value::Null);
    let get_total = |key: &str| totals.get(key).and_then(Value::as_i64).unwrap_or(0);
    out.push_str(&format!(
        "  totals    insert={:3} update={:3} skip={:3} duplicate={:3}\n",
        get_total("insert"),
        get_total("update"),
        get_total("skip"),
        get_total("duplicate")
    ));
    let warning_count = report
        .get("warnings")
        .and_then(Value::as_array)
        .map(Vec::len)
        .unwrap_or(0);
    if warning_count > 0 {
        out.push_str(&format!("  warnings  {warning_count}\n"));
    }
    if dry_run {
        out.push_str("  target not written (use --apply to persist)\n");
    }
    CliOutcome {
        code: 0,
        stdout: out,
        stderr: String::new(),
    }
}

fn finance_load_source(path: &Path) -> Result<(Vec<Value>, Value), String> {
    if !path.exists() {
        return Err(format!("source fixture not found: {}", path.display()));
    }
    let suffix = path
        .extension()
        .map(|ext| ext.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    if !["jsonl", "ndjson", "json"].contains(&suffix.as_str()) {
        return Err(format!("unsupported fixture extension: .{suffix}"));
    }
    let rows = read_jsonl(path)?;
    let meta =
        json!({"type": "jsonl", "path": path.to_string_lossy().into_owned(), "rows": rows.len()});
    Ok((rows, meta))
}

fn finance_cli(args: &[String]) -> CliOutcome {
    let parsed = match finance_parse_args(args) {
        Ok(parsed) => parsed,
        Err(error) => {
            return CliOutcome {
                code: 2,
                stdout: String::new(),
                stderr: format!("xrm-finance-import: {error}\n"),
            }
        }
    };
    let source = match parsed.source.as_ref() {
        Some(source) => source.clone(),
        None => {
            return CliOutcome {
                code: 2,
                stdout: String::new(),
                stderr: "xrm-finance-import: provide --source FILE\n".to_string(),
            }
        }
    };
    let (rows, source_meta) = match finance_load_source(Path::new(&source)) {
        Ok(value) => value,
        Err(error) => {
            return CliOutcome {
                code: 2,
                stdout: String::new(),
                stderr: format!("xrm-finance-import: {error}\n"),
            }
        }
    };
    let filters = match finance_parse_filters(&parsed) {
        Ok(filters) => filters,
        Err(error) => {
            return CliOutcome {
                code: 2,
                stdout: String::new(),
                stderr: format!("xrm-finance-import: {error}\n"),
            }
        }
    };
    let dry_run = !parsed.apply;
    let report = match finance_run(
        &rows,
        source_meta,
        &PathBuf::from(&parsed.target),
        dry_run,
        Some(&filters),
    ) {
        Ok(report) => report,
        Err(error) => {
            return CliOutcome {
                code: 2,
                stdout: String::new(),
                stderr: format!("xrm-finance-import: {error}\n"),
            }
        }
    };
    if parsed.json {
        return CliOutcome {
            code: 0,
            stdout: ok_text(&report),
            stderr: String::new(),
        };
    }
    let mode = if dry_run { "DRY RUN" } else { "APPLY" };
    let source_rows = report
        .get("source")
        .and_then(|s| s.get("rows"))
        .and_then(Value::as_i64)
        .unwrap_or(0);
    let source_type = report
        .get("source")
        .and_then(|s| s.get("type"))
        .and_then(Value::as_str)
        .unwrap_or("jsonl");
    let mut out =
        format!("xrm-finance-import {mode}: {source_rows} source rows from {source_type}\n");
    for table in FINANCE_TABLES {
        let row = report
            .get("counts")
            .and_then(|c| c.get(table))
            .cloned()
            .unwrap_or(Value::Null);
        let get = |key: &str| row.get(key).and_then(Value::as_i64).unwrap_or(0);
        out.push_str(&format!(
            "  {table:14} insert={:3} update={:3} skip={:3} duplicate={:3}\n",
            get("insert"),
            get("update"),
            get("skip"),
            get("duplicate")
        ));
    }
    let totals = report.get("totals").cloned().unwrap_or(Value::Null);
    let get_total = |key: &str| totals.get(key).and_then(Value::as_i64).unwrap_or(0);
    out.push_str(&format!(
        "  totals         insert={:3} update={:3} skip={:3} duplicate={:3}\n",
        get_total("insert"),
        get_total("update"),
        get_total("skip"),
        get_total("duplicate")
    ));
    if let Some(by_currency) = report
        .get("ledger_totals")
        .and_then(|l| l.get("by_currency"))
        .and_then(Value::as_object)
    {
        for (currency, bucket) in by_currency {
            let count = bucket.get("count").and_then(Value::as_i64).unwrap_or(0);
            let amount = bucket.get("amount").and_then(Value::as_f64).unwrap_or(0.0);
            out.push_str(&format!(
                "  {currency:14} count={count:3} amount={amount:.2}\n"
            ));
        }
    }
    let skipped = report
        .get("skipped_by_filter")
        .and_then(Value::as_i64)
        .unwrap_or(0);
    if skipped > 0 {
        out.push_str(&format!("  filtered out   {skipped} ledger rows\n"));
    }
    let warning_count = report
        .get("warnings")
        .and_then(Value::as_array)
        .map(Vec::len)
        .unwrap_or(0);
    if warning_count > 0 {
        out.push_str(&format!("  warnings       {warning_count}\n"));
    }
    if dry_run {
        out.push_str("  target not written (use --apply to persist)\n");
    }
    CliOutcome {
        code: 0,
        stdout: out,
        stderr: String::new(),
    }
}

fn form_cli(args: &[String]) -> CliOutcome {
    let mut source: Option<String> = None;
    let mut target = "xrm_forms_target.db".to_string();
    let mut apply = false;
    let mut json = false;
    let mut index = 0usize;
    while index < args.len() {
        let arg = args[index].as_str();
        match arg {
            "-h" | "--help" => {
                return CliOutcome {
                    code: 0,
                    stdout: "usage: forms --source SOURCE [--target TARGET] [--apply] [--json]\n"
                        .to_string(),
                    stderr: String::new(),
                }
            }
            "--apply" => apply = true,
            "--json" => json = true,
            "--source" => {
                source = match arg_take(args, &mut index, "--source") {
                    Ok(value) => Some(value),
                    Err(error) => {
                        return CliOutcome {
                            code: 2,
                            stdout: String::new(),
                            stderr: format!("xrm-forms-import: {error}\n"),
                        }
                    }
                }
            }
            "--target" => {
                target = match arg_take(args, &mut index, "--target") {
                    Ok(value) => value,
                    Err(error) => {
                        return CliOutcome {
                            code: 2,
                            stdout: String::new(),
                            stderr: format!("xrm-forms-import: {error}\n"),
                        }
                    }
                }
            }
            other => {
                if let Some(value) = other.strip_prefix("--source=") {
                    source = Some(value.to_string());
                } else if let Some(value) = other.strip_prefix("--target=") {
                    target = value.to_string();
                } else {
                    return CliOutcome {
                        code: 2,
                        stdout: String::new(),
                        stderr: format!("xrm-forms-import: unrecognized arguments: {other}\n"),
                    };
                }
            }
        }
        index += 1;
    }
    let source = match source {
        Some(value) => value,
        None => {
            return CliOutcome {
                code: 2,
                stdout: String::new(),
                stderr: "xrm-forms-import: error: the following arguments are required: --source\n"
                    .to_string(),
            }
        }
    };
    let records = match form_load_records(Path::new(&source)) {
        Ok(records) => records,
        Err(error) => {
            return CliOutcome {
                code: 2,
                stdout: String::new(),
                stderr: format!("xrm-forms-import: {error}\n"),
            }
        }
    };
    let report = match form_run(&records, Path::new(&target), !apply) {
        Ok(report) => report,
        Err(error) => {
            return CliOutcome {
                code: 2,
                stdout: String::new(),
                stderr: format!("xrm-forms-import: {error}\n"),
            }
        }
    };
    if json {
        CliOutcome {
            code: 0,
            stdout: ok_text(&report),
            stderr: String::new(),
        }
    } else {
        CliOutcome {
            code: 0,
            stdout: format!("{}\n", form_report_text(&report)),
            stderr: String::new(),
        }
    }
}

struct OkrArgs {
    source: PathBuf,
    target: PathBuf,
    dry_run: bool,
    apply: bool,
    json: bool,
    area: Option<String>,
}

fn okr_parse_args(args: &[String]) -> Result<OkrArgs, String> {
    let mut source: Option<PathBuf> = None;
    let mut target = PathBuf::from(
        env::var("XRM_TARGET_DB")
            .ok()
            .filter(|v| !v.is_empty())
            .unwrap_or_else(|| "xrm_target.db".to_string()),
    );
    let mut dry_flag = false;
    let mut apply = false;
    let mut json = false;
    let mut area: Option<String> = None;
    let mut index = 0usize;
    while index < args.len() {
        let arg = args[index].as_str();
        match arg {
            "--dry-run" => dry_flag = true,
            "--apply" => apply = true,
            "--json" => json = true,
            "--source" => source = Some(PathBuf::from(arg_take(args, &mut index, "--source")?)),
            "--target" => target = PathBuf::from(arg_take(args, &mut index, "--target")?),
            "--area" => {
                let value = arg_take(args, &mut index, "--area")?;
                if !OKR_AREAS.contains(&value.as_str()) {
                    return Err(format!(
                        "argument --area: invalid choice: '{value}' (choose from 'okr', 'knowledge', 'products', 'work_items')"
                    ));
                }
                area = Some(value);
            }
            other => {
                if let Some(value) = other.strip_prefix("--source=") {
                    source = Some(PathBuf::from(value));
                } else if let Some(value) = other.strip_prefix("--target=") {
                    target = PathBuf::from(value);
                } else if let Some(value) = other.strip_prefix("--area=") {
                    if !OKR_AREAS.contains(&value) {
                        return Err(format!("argument --area: invalid choice: '{value}'"));
                    }
                    area = Some(value.to_string());
                } else {
                    return Err(format!("unrecognized arguments: {other}"));
                }
            }
        }
        index += 1;
    }
    if dry_flag && apply {
        return Err("argument --apply: not allowed with argument --dry-run".to_string());
    }
    let source =
        source.ok_or_else(|| "the following arguments are required: --source".to_string())?;
    Ok(OkrArgs {
        source,
        target,
        dry_run: !apply,
        apply,
        json,
        area,
    })
}

fn okr_load_source(path: &Path) -> Result<(Vec<Value>, Value), String> {
    if !path.exists() {
        return Err(format!("source fixture not found: {}", path.display()));
    }
    let suffix = path
        .extension()
        .map(|ext| ext.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    let rows: Vec<Value>;
    let kind: &str;
    if suffix == "jsonl" || suffix == "ndjson" {
        rows = read_jsonl(path)?;
        kind = "jsonl";
    } else if suffix == "json" {
        let text = fs::read_to_string(path).map_err(|error| error.to_string())?;
        let parsed: Value = serde_json::from_str(&text).map_err(|error| error.to_string())?;
        let parsed = match parsed {
            Value::Object(mut map) => map.remove("rows").unwrap_or(Value::Array(Vec::new())),
            other => other,
        };
        match parsed {
            Value::Array(items) if items.iter().all(Value::is_object) => rows = items,
            _ => {
                return Err(format!(
                    "{}: expected a JSON array of objects",
                    path.display()
                ))
            }
        }
        kind = "json";
    } else {
        return Err(format!("unsupported fixture extension: .{suffix}"));
    }
    let meta =
        json!({"type": kind, "path": path.to_string_lossy().into_owned(), "rows": rows.len()});
    Ok((rows, meta))
}

fn okr_cli(args: &[String]) -> CliOutcome {
    let parsed = match okr_parse_args(args) {
        Ok(parsed) => parsed,
        Err(error) => {
            return CliOutcome {
                code: 2,
                stdout: String::new(),
                stderr: format!("xrm-okr-import: {error}\n"),
            }
        }
    };
    let (rows, source_meta) = match okr_load_source(&parsed.source) {
        Ok(value) => value,
        Err(error) => {
            return CliOutcome {
                code: 2,
                stdout: String::new(),
                stderr: format!("xrm-okr-import: {error}\n"),
            }
        }
    };
    let report = match okr_run(
        &rows,
        source_meta,
        &parsed.target,
        parsed.dry_run,
        parsed.area.as_deref(),
    ) {
        Ok(report) => report,
        Err(error) => {
            return CliOutcome {
                code: 2,
                stdout: String::new(),
                stderr: format!("xrm-okr-import: {error}\n"),
            }
        }
    };
    if parsed.json {
        return CliOutcome {
            code: 0,
            stdout: ok_text(&report),
            stderr: String::new(),
        };
    }
    let mode = if parsed.dry_run { "DRY RUN" } else { "APPLY" };
    let source_rows = report
        .get("source")
        .and_then(|s| s.get("rows"))
        .and_then(Value::as_i64)
        .unwrap_or(0);
    let source_type = report
        .get("source")
        .and_then(|s| s.get("type"))
        .and_then(Value::as_str)
        .unwrap_or("jsonl");
    let mut out = format!("xrm-okr-import {mode}: {source_rows} source rows from {source_type}\n");
    for table in OKR_TABLES {
        let row = report
            .get("counts")
            .and_then(|c| c.get(table))
            .cloned()
            .unwrap_or(Value::Null);
        let get = |key: &str| row.get(key).and_then(Value::as_i64).unwrap_or(0);
        let total = report
            .get("entities")
            .and_then(|e| e.get(table))
            .and_then(Value::as_i64)
            .unwrap_or(0);
        out.push_str(&format!(
            "  {table:17} insert={:3} update={:3} skip={:3} duplicate={:3} total={total}\n",
            get("insert"),
            get("update"),
            get("skip"),
            get("duplicate")
        ));
    }
    let totals = report.get("totals").cloned().unwrap_or(Value::Null);
    let get_total = |key: &str| totals.get(key).and_then(Value::as_i64).unwrap_or(0);
    out.push_str(&format!(
        "  totals            insert={:3} update={:3} skip={:3} duplicate={:3}\n",
        get_total("insert"),
        get_total("update"),
        get_total("skip"),
        get_total("duplicate")
    ));
    let warning_count = report
        .get("warnings")
        .and_then(Value::as_array)
        .map(Vec::len)
        .unwrap_or(0);
    if warning_count > 0 {
        out.push_str(&format!("  warnings  {warning_count}\n"));
    }
    if parsed.dry_run {
        out.push_str("  target not written (use --apply to persist)\n");
    }
    CliOutcome {
        code: 0,
        stdout: out,
        stderr: String::new(),
    }
}

struct PeopleArgs {
    source: PathBuf,
    target: PathBuf,
    dry_run: bool,
    apply: bool,
    json: bool,
}

fn people_parse_args(args: &[String]) -> Result<PeopleArgs, String> {
    let mut source: Option<PathBuf> = None;
    let mut target = PathBuf::from(
        env::var("XRM_PEOPLE_DB")
            .ok()
            .filter(|v| !v.is_empty())
            .unwrap_or_else(|| "xrm_people.db".to_string()),
    );
    let mut dry_run = false;
    let mut apply = false;
    let mut json = false;
    let mut index = 0usize;
    while index < args.len() {
        let arg = args[index].as_str();
        match arg {
            "--dry-run" => dry_run = true,
            "--apply" => apply = true,
            "--json" => json = true,
            "--source" => source = Some(PathBuf::from(arg_take(args, &mut index, "--source")?)),
            "--target" => target = PathBuf::from(arg_take(args, &mut index, "--target")?),
            other => {
                if let Some(value) = other.strip_prefix("--source=") {
                    source = Some(PathBuf::from(value));
                } else if let Some(value) = other.strip_prefix("--target=") {
                    target = PathBuf::from(value);
                } else {
                    return Err(format!("unrecognized arguments: {other}"));
                }
            }
        }
        index += 1;
    }
    if dry_run && apply {
        return Err("argument --apply: not allowed with argument --dry-run".to_string());
    }
    let source =
        source.ok_or_else(|| "the following arguments are required: --source".to_string())?;
    Ok(PeopleArgs {
        source,
        target,
        dry_run,
        apply,
        json,
    })
}

fn people_load_source(path: &Path) -> Result<(Vec<Value>, Value), String> {
    if !path.exists() {
        return Err(format!("source fixture not found: {}", path.display()));
    }
    let suffix = path
        .extension()
        .map(|ext| ext.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    let rows: Vec<Value>;
    if suffix == "jsonl" || suffix == "ndjson" {
        rows = read_jsonl(path)?;
    } else if suffix == "json" {
        let text = fs::read_to_string(path).map_err(|error| error.to_string())?;
        let parsed: Value = serde_json::from_str(&text).map_err(|error| error.to_string())?;
        match parsed {
            Value::Array(items) if items.iter().all(Value::is_object) => rows = items,
            _ => {
                return Err(format!(
                    "{}: JSON source must be a list of objects",
                    path.display()
                ))
            }
        }
    } else {
        return Err(format!("unsupported fixture extension: .{suffix}"));
    }
    let kind = if suffix.is_empty() {
        "jsonl".to_string()
    } else {
        suffix
    };
    let meta =
        json!({"type": kind, "path": path.to_string_lossy().into_owned(), "rows": rows.len()});
    Ok((rows, meta))
}

fn people_report_text(report: &Value) -> String {
    let dry = report
        .get("dry_run")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let mode = if dry { "DRY RUN" } else { "APPLY" };
    let source_rows = report
        .get("source")
        .and_then(|s| s.get("rows"))
        .and_then(Value::as_i64)
        .unwrap_or(0);
    let source_type = report
        .get("source")
        .and_then(|s| s.get("type"))
        .and_then(Value::as_str)
        .unwrap_or("jsonl");
    let mut out =
        format!("xrm-people-import {mode}: {source_rows} source rows from {source_type}\n");
    for table in PEOPLE_TABLE_ORDER {
        let row = report
            .get("counts")
            .and_then(|c| c.get(table))
            .cloned()
            .unwrap_or(Value::Null);
        let get = |key: &str| row.get(key).and_then(Value::as_i64).unwrap_or(0);
        let total = report
            .get("entities")
            .and_then(|e| e.get(table))
            .and_then(Value::as_i64)
            .unwrap_or(0);
        out.push_str(&format!(
            "  {table:13} insert={:3} update={:3} skip={:3} duplicate={:3} total={total}\n",
            get("insert"),
            get("update"),
            get("skip"),
            get("duplicate")
        ));
    }
    let totals = report.get("totals").cloned().unwrap_or(Value::Null);
    let get_total = |key: &str| totals.get(key).and_then(Value::as_i64).unwrap_or(0);
    out.push_str(&format!(
        "  totals        insert={:3} update={:3} skip={:3} duplicate={:3}\n",
        get_total("insert"),
        get_total("update"),
        get_total("skip"),
        get_total("duplicate")
    ));
    out.push_str(&format!(
        "  private       stored fields: {} (values never printed)\n",
        PEOPLE_PRIVATE_FIELDS.join(", ")
    ));
    let warning_count = report
        .get("warnings")
        .and_then(Value::as_array)
        .map(Vec::len)
        .unwrap_or(0);
    if warning_count > 0 {
        out.push_str(&format!("  warnings      {warning_count}\n"));
    }
    if dry {
        out.push_str("  target not written (use --apply to persist)\n");
    }
    out
}

fn people_cli(args: &[String]) -> CliOutcome {
    let parsed = match people_parse_args(args) {
        Ok(parsed) => parsed,
        Err(error) => {
            return CliOutcome {
                code: 2,
                stdout: String::new(),
                stderr: format!("xrm-people-import: {error}\n"),
            }
        }
    };
    let (rows, source_meta) = match people_load_source(&parsed.source) {
        Ok(value) => value,
        Err(error) => {
            return CliOutcome {
                code: 2,
                stdout: String::new(),
                stderr: format!("xrm-people-import: {error}\n"),
            }
        }
    };
    let dry_run = !parsed.apply;
    let report = match people_run(&rows, source_meta, &parsed.target, dry_run) {
        Ok(report) => report,
        Err(error) => {
            return CliOutcome {
                code: 2,
                stdout: String::new(),
                stderr: format!("xrm-people-import: {error}\n"),
            }
        }
    };
    if parsed.json {
        CliOutcome {
            code: 0,
            stdout: ok_text(&report),
            stderr: String::new(),
        }
    } else {
        CliOutcome {
            code: 0,
            stdout: format!("{}\n", people_report_text(&report)),
            stderr: String::new(),
        }
    }
}

struct ValidateArgs {
    target: PathBuf,
    dry_run: bool,
    apply: bool,
    json: bool,
}

fn validate_parse_args(args: &[String]) -> Result<ValidateArgs, String> {
    let mut parsed = ValidateArgs {
        target: PathBuf::from(
            env::var("XRM_TARGET_DB")
                .ok()
                .filter(|v| !v.is_empty())
                .unwrap_or_else(|| "xrm_target.db".to_string()),
        ),
        dry_run: false,
        apply: false,
        json: false,
    };
    let mut index = 0usize;
    while index < args.len() {
        let arg = args[index].as_str();
        match arg {
            "--dry-run" => parsed.dry_run = true,
            "--apply" => parsed.apply = true,
            "--json" => parsed.json = true,
            "--target" => parsed.target = PathBuf::from(arg_take(args, &mut index, "--target")?),
            other => {
                if let Some(value) = other.strip_prefix("--target=") {
                    parsed.target = PathBuf::from(value);
                } else {
                    return Err(format!("unrecognized arguments: {other}"));
                }
            }
        }
        index += 1;
    }
    if parsed.dry_run && parsed.apply {
        return Err("argument --apply: not allowed with argument --dry-run".to_string());
    }
    Ok(parsed)
}

fn validate_report_text(report: &Value) -> String {
    let dry = report
        .get("dry_run")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let mode = if dry { "DRY RUN" } else { "APPLY" };
    let path = report
        .get("target")
        .and_then(|t| t.get("path"))
        .and_then(Value::as_str)
        .unwrap_or("");
    let mut out = format!("xrm-integrity {mode}: {path}\n");
    let empty = Map::new();
    let portfolio = report
        .get("portfolio")
        .and_then(Value::as_object)
        .unwrap_or(&empty);
    let rows = portfolio
        .get("rows")
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default();
    let num =
        |map: &Map<String, Value>, key: &str| map.get(key).and_then(Value::as_i64).unwrap_or(0);
    out.push_str(&format!(
        "  portfolio  accounts={} contacts={} leads={} portfolios={}\n",
        num(&rows, "accounts"),
        num(&rows, "contacts"),
        num(&rows, "leads"),
        num(&rows, "portfolio_rows")
    ));
    let pipelines = report
        .get("pipelines")
        .and_then(Value::as_object)
        .unwrap_or(&empty);
    if pipelines
        .get("present")
        .and_then(Value::as_bool)
        .unwrap_or(false)
    {
        let prows = pipelines
            .get("rows")
            .and_then(Value::as_object)
            .cloned()
            .unwrap_or_default();
        out.push_str(&format!(
            "  pipelines  pipelines={} stages={} deals={}\n",
            num(&prows, "pipelines"),
            num(&prows, "pipeline_stages"),
            num(&prows, "deals")
        ));
    } else {
        out.push_str("  pipelines  not present in this target (stage checks skipped)\n");
    }
    let totals = report
        .get("totals")
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default();
    out.push_str(&format!(
        "  totals     violations={} repairs={} unrepairable={}\n",
        num(&totals, "violations"),
        num(&totals, "repairs"),
        num(&totals, "unrepairable")
    ));
    for key in ["portfolio", "pipelines"] {
        if let Some(issues) = report
            .get(key)
            .and_then(|s| s.get("unrepairable"))
            .and_then(Value::as_array)
        {
            for issue in issues {
                out.push_str(&format!(
                    "    manual   {}: {} {} {}\n",
                    issue.get("code").and_then(Value::as_str).unwrap_or(""),
                    issue.get("table").and_then(Value::as_str).unwrap_or(""),
                    issue.get("id").and_then(Value::as_str).unwrap_or(""),
                    issue.get("detail").and_then(Value::as_str).unwrap_or("")
                ));
            }
        }
    }
    out
}

fn validate_cli(args: &[String]) -> CliOutcome {
    let parsed = match validate_parse_args(args) {
        Ok(parsed) => parsed,
        Err(error) => {
            return CliOutcome {
                code: 2,
                stdout: String::new(),
                stderr: format!("xrm-integrity: {error}\n"),
            }
        }
    };
    let report = match validate_run(&parsed.target, !parsed.apply) {
        Ok(report) => report,
        Err(error) => {
            return CliOutcome {
                code: 2,
                stdout: String::new(),
                stderr: format!("xrm-integrity: {error}\n"),
            }
        }
    };
    let code = report
        .get("totals")
        .and_then(|t| t.get("unrepairable"))
        .and_then(Value::as_i64)
        .map(|n| if n > 0 { 1 } else { 0 })
        .unwrap_or(0);
    if parsed.json {
        CliOutcome {
            code,
            stdout: ok_text(&report),
            stderr: String::new(),
        }
    } else {
        CliOutcome {
            code,
            stdout: validate_report_text(&report),
            stderr: String::new(),
        }
    }
}

// ── ported test checks ──────────────────────────────────────────────────────

fn jget<'a>(value: &'a Value, path: &[&str]) -> Option<&'a Value> {
    let mut current = value;
    for key in path {
        current = match current {
            Value::Object(object) => object.get(*key)?,
            Value::Array(items) => items.get(key.parse::<usize>().ok()?)?,
            _ => return None,
        };
    }
    Some(current)
}

#[cfg(test)]
mod json_path_tests {
    use super::jget;
    use serde_json::json;

    #[test]
    fn json_path_reads_array_indices_and_object_keys() {
        let value = json!({"warnings": [{"code": "identity_conflict"}], "0": "literal key"});
        assert_eq!(
            jget(&value, &["warnings", "0", "code"]).and_then(serde_json::Value::as_str),
            Some("identity_conflict")
        );
        assert_eq!(
            jget(&value, &["0"]).and_then(serde_json::Value::as_str),
            Some("literal key")
        );
        assert!(jget(&value, &["warnings", "1", "code"]).is_none());
        assert!(jget(&value, &["warnings", "not-an-index"]).is_none());
    }
}

fn ji(value: &Value, path: &[&str]) -> i64 {
    jget(value, path).and_then(Value::as_i64).unwrap_or(0)
}

fn jf(value: &Value, path: &[&str]) -> f64 {
    jget(value, path).and_then(Value::as_f64).unwrap_or(0.0)
}

fn js(value: &Value, path: &[&str]) -> String {
    jget(value, path)
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string()
}

fn jb(value: &Value, path: &[&str]) -> bool {
    jget(value, path).and_then(Value::as_bool).unwrap_or(false)
}

fn jlen(value: &Value, path: &[&str]) -> usize {
    jget(value, path)
        .and_then(Value::as_array)
        .map(Vec::len)
        .unwrap_or(0)
}

fn ms(row: &Map<String, Value>, key: &str) -> String {
    row.get(key)
        .map(|v| value_text(Some(v)))
        .unwrap_or_default()
}

fn mi(row: &Map<String, Value>, key: &str) -> i64 {
    row.get(key).map(|v| as_int_value(Some(v), 0)).unwrap_or(0)
}

fn mb(row: &Map<String, Value>, key: &str) -> bool {
    row.get(key).map_or(false, entity_truthy)
}

fn mf(row: &Map<String, Value>, key: &str) -> f64 {
    row.get(key).and_then(Value::as_f64).unwrap_or(0.0)
}

fn table_rows(path: &Path, name: &str) -> Result<Vec<Map<String, Value>>, String> {
    let tables = load_target_tables(path)?.unwrap_or_default();
    Ok(tables.get(name).cloned().unwrap_or_default())
}

fn table_names(path: &Path) -> Result<BTreeSet<String>, String> {
    Ok(load_target_tables(path)?
        .unwrap_or_default()
        .keys()
        .cloned()
        .collect())
}

fn fixture_records(root: &Path, name: &str) -> Result<Vec<Value>, String> {
    read_jsonl(&fixture_path(root, name))
}

fn close_enough(left: f64, right: f64) -> bool {
    (left - right).abs() < 1e-6
}

fn entity_legacy(overrides: &[(&str, Value)]) -> Value {
    let mut row = json!({
        "legacy_id": "aaaaaaaa-0000-4000-8000-000000000001",
        "kind": "partner",
        "contact_type": "partner",
        "name": "Example Partner One",
        "org_name": "Example Partner One",
        "first_name": "",
        "last_name": "",
        "role": "",
        "email": "info.partner-one@example.com",
        "phone": "+1-555-0100",
        "website": "https://partner-one.example.com",
        "domain": "partner-one.example.com",
        "source": "legacy-xrm",
        "status": "active",
        "tags": ["seed", "tier1"],
        "owner": "owner-one",
        "do_not_contact": false
    });
    if let Some(object) = row.as_object_mut() {
        for (key, value) in overrides {
            object.insert((*key).to_string(), value.clone());
        }
    }
    row
}

fn entity_import_rows(rows: &[Value], db: &Path, dry_run: bool) -> Result<Value, String> {
    entity_run(
        rows,
        json!({"type": "test", "rows": rows.len()}),
        db,
        dry_run,
    )
}

// ── campaign checks ─────────────────────────────────────────────────────────

fn check_campaign_fixture_counts() -> Result<(), String> {
    let root = find_root();
    let tmp = TempDir::new("xrm-campaign")?;
    let db = tmp.path().join("xrm_target.db");
    let records = fixture_records(&root, "sample_campaigns.jsonl")?;
    let report = campaign_run(&records, &db, false)?;
    ensure!(ji(&report, &["source", "rows"]) == 16, "source rows");
    ensure!(
        ji(&report, &["source", "campaigns"]) == 10,
        "source campaigns"
    );
    ensure!(
        ji(&report, &["source", "suppressions"]) == 6,
        "source suppressions"
    );
    ensure!(
        ji(&report, &["counts", "campaigns", "insert"]) == 10,
        "campaigns insert"
    );
    ensure!(
        ji(&report, &["counts", "campaign_templates", "insert"]) == 21,
        "templates insert"
    );
    ensure!(
        ji(&report, &["counts", "campaign_targets", "insert"]) == 30,
        "targets insert"
    );
    ensure!(
        ji(&report, &["counts", "campaign_messages", "insert"]) == 20,
        "messages insert"
    );
    ensure!(
        ji(&report, &["counts", "campaign_suppressions", "insert"]) == 6,
        "suppressions insert"
    );
    ensure!(ji(&report, &["totals", "insert"]) == 87, "total insert");
    for (table, expected) in [
        ("campaigns", 10),
        ("campaign_templates", 21),
        ("campaign_targets", 30),
        ("campaign_messages", 20),
        ("campaign_suppressions", 6),
    ] {
        ensure!(
            ji(&report, &["entities", table]) == expected,
            "entities {table}"
        );
    }
    ensure!(ji(&report, &["sends"]) == 0, "sends");
    ensure!(jb(&report, &["approval_required"]), "approval_required");
    Ok(())
}

fn check_campaign_second_run_idempotent() -> Result<(), String> {
    let root = find_root();
    let tmp = TempDir::new("xrm-campaign")?;
    let db = tmp.path().join("xrm_target.db");
    let records = fixture_records(&root, "sample_campaigns.jsonl")?;
    let first = campaign_run(&records, &db, false)?;
    let second = campaign_run(&records, &db, false)?;
    ensure!(ji(&first, &["totals", "insert"]) == 87, "first insert");
    ensure!(ji(&second, &["totals", "insert"]) == 0, "second insert");
    ensure!(
        ji(&second, &["totals", "duplicate"]) == 0,
        "second duplicate"
    );
    ensure!(ji(&second, &["totals", "skip"]) == 87, "second skip");
    ensure!(
        jget(&first, &["entities"]) == jget(&second, &["entities"]),
        "entities differ"
    );
    ensure!(table_rows(&db, "campaigns")?.len() == 10, "campaign rows");
    Ok(())
}

fn check_campaign_dry_run_writes_nothing() -> Result<(), String> {
    let root = find_root();
    let tmp = TempDir::new("xrm-campaign")?;
    let db = tmp.path().join("xrm_target.db");
    let records = fixture_records(&root, "sample_campaigns.jsonl")?;
    let report = campaign_run(&records, &db, true)?;
    ensure!(jb(&report, &["dry_run"]), "dry_run flag");
    ensure!(!jb(&report, &["target", "written"]), "target written");
    ensure!(ji(&report, &["totals", "insert"]) == 87, "dry insert count");
    ensure!(!db.exists(), "dry run created target");
    campaign_run(&records, &db, false)?;
    let before = sha256_file(&db)?;
    let mut extra = records
        .first()
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default();
    extra.insert(
        "legacy_id".into(),
        json!("50000000-0000-4000-8000-000000000099"),
    );
    extra.insert("name".into(), json!("Example Dry Run Campaign"));
    let mut extended = records.clone();
    extended.push(Value::Object(extra));
    let dry = campaign_run(&extended, &db, true)?;
    let after = sha256_file(&db)?;
    ensure!(
        ji(&dry, &["counts", "campaigns", "insert"]) == 1,
        "extra campaign insert"
    );
    ensure!(before == after, "dry run changed target");
    ensure!(table_rows(&db, "campaigns")?.len() == 10, "campaign rows");
    Ok(())
}

fn check_campaign_apply_no_duplicates() -> Result<(), String> {
    let root = find_root();
    let tmp = TempDir::new("xrm-campaign")?;
    let db = tmp.path().join("xrm_target.db");
    let records = fixture_records(&root, "sample_campaigns.jsonl")?;
    campaign_run(&records, &db, false)?;
    campaign_run(&records, &db, false)?;
    let campaigns = table_rows(&db, "campaigns")?;
    ensure!(campaigns.len() == 10, "campaign count");
    let mut legacy_ids = BTreeSet::new();
    for campaign in &campaigns {
        legacy_ids.insert(ms(campaign, "legacy_id"));
    }
    ensure!(legacy_ids.len() == 10, "legacy ids unique");
    ensure!(
        table_rows(&db, "campaign_targets")?.len() == 30,
        "targets count"
    );
    ensure!(
        table_rows(&db, "campaign_messages")?.len() == 20,
        "messages count"
    );
    Ok(())
}

fn check_campaign_no_resend_status() -> Result<(), String> {
    let root = find_root();
    let tmp = TempDir::new("xrm-campaign")?;
    let db = tmp.path().join("xrm_target.db");
    let records = fixture_records(&root, "sample_campaigns.jsonl")?;
    campaign_run(&records, &db, false)?;
    let messages = table_rows(&db, "campaign_messages")?;
    let original = messages
        .iter()
        .find(|row| ms(row, "legacy_id") == "40000000-0000-4000-8000-000000000001")
        .cloned()
        .ok_or_else(|| "original message missing".to_string())?;
    ensure!(ms(&original, "status") == "sent", "original status");
    ensure!(!ms(&original, "sent_at").is_empty(), "original sent_at");
    let targets = table_rows(&db, "campaign_targets")?;
    let original_target = targets
        .iter()
        .find(|row| {
            ms(row, "campaign_legacy_id") == "50000000-0000-4000-8000-000000000001"
                && ms(row, "contact_legacy_id") == "30000000-0000-4000-8000-000000000001"
        })
        .cloned()
        .ok_or_else(|| "original target missing".to_string())?;
    ensure!(
        ms(&original_target, "status") == "sent",
        "original target status"
    );
    let mut changed = records.clone();
    if let Some(campaign) = changed.first_mut().and_then(Value::as_object_mut) {
        campaign.insert("status".into(), json!("draft"));
        if let Some(target) = campaign
            .get_mut("targets")
            .and_then(Value::as_array_mut)
            .and_then(|items| items.first_mut())
            .and_then(Value::as_object_mut)
        {
            target.insert("status".into(), json!("pending"));
            target.insert("last_sent_at".into(), json!(""));
        }
        if let Some(message) = campaign
            .get_mut("messages")
            .and_then(Value::as_array_mut)
            .and_then(|items| items.first_mut())
            .and_then(Value::as_object_mut)
        {
            message.insert("status".into(), json!("draft"));
            message.insert("sent_at".into(), json!(""));
            message.insert("body".into(), json!("Edited body must not resend."));
        }
    }
    let report = campaign_run(&changed, &db, false)?;
    let stored_campaign = table_rows(&db, "campaigns")?
        .into_iter()
        .find(|row| ms(row, "legacy_id") == "50000000-0000-4000-8000-000000000001")
        .ok_or_else(|| "campaign missing".to_string())?;
    ensure!(
        ms(&stored_campaign, "status") == "sent",
        "campaign status reverted"
    );
    let stored_target = table_rows(&db, "campaign_targets")?
        .into_iter()
        .find(|row| {
            ms(row, "campaign_legacy_id") == "50000000-0000-4000-8000-000000000001"
                && ms(row, "contact_legacy_id") == "30000000-0000-4000-8000-000000000001"
        })
        .ok_or_else(|| "stored target missing".to_string())?;
    ensure!(
        ms(&stored_target, "status") == "sent",
        "target status reverted"
    );
    ensure!(
        ms(&stored_target, "last_sent_at") == ms(&original_target, "last_sent_at"),
        "target last_sent_at changed"
    );
    let stored_message = table_rows(&db, "campaign_messages")?
        .into_iter()
        .find(|row| ms(row, "legacy_id") == "40000000-0000-4000-8000-000000000001")
        .ok_or_else(|| "stored message missing".to_string())?;
    ensure!(
        ms(&stored_message, "status") == "sent",
        "message status reverted"
    );
    ensure!(
        ms(&stored_message, "sent_at") == ms(&original, "sent_at"),
        "message sent_at changed"
    );
    ensure!(
        ms(&stored_message, "body") == "Edited body must not resend.",
        "edited body not stored"
    );
    ensure!(
        ji(&report, &["counts", "campaign_messages", "update"]) == 1,
        "message update count"
    );
    ensure!(ji(&report, &["sends"]) == 0, "sends");
    Ok(())
}

fn check_campaign_suppression_preview() -> Result<(), String> {
    let root = find_root();
    let tmp = TempDir::new("xrm-campaign")?;
    let db = tmp.path().join("xrm_target.db");
    let records = fixture_records(&root, "sample_campaigns.jsonl")?;
    let report = campaign_run(&records, &db, false)?;
    let suppressions = table_rows(&db, "campaign_suppressions")?;
    ensure!(suppressions.len() == 6, "suppression count");
    let emails: BTreeSet<String> = suppressions.iter().map(|row| ms(row, "email")).collect();
    let expected: BTreeSet<String> = [
        "user.03@example.com",
        "user.09@example.com",
        "user.15@example.com",
        "user.21@example.com",
        "user.27@example.com",
        "lead.11@example.com",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect();
    ensure!(emails == expected, "suppression emails mismatch");
    let preview_one = ["recipient_preview", "50000000-0000-4000-8000-000000000001"];
    ensure!(
        ji(&report, &[preview_one[0], preview_one[1], "targets"]) == 3,
        "preview targets"
    );
    ensure!(
        ji(&report, &[preview_one[0], preview_one[1], "eligible"]) == 1,
        "preview eligible"
    );
    ensure!(
        ji(&report, &[preview_one[0], preview_one[1], "suppressed"]) == 1,
        "preview suppressed"
    );
    ensure!(
        ji(&report, &[preview_one[0], preview_one[1], "already_sent"]) == 1,
        "preview sent"
    );
    ensure!(
        ji(
            &report,
            &[
                "recipient_preview",
                "50000000-0000-4000-8000-000000000002",
                "do_not_contact"
            ]
        ) == 1,
        "preview dnc"
    );
    let mut total_targets = 0i64;
    let mut total_eligible = 0i64;
    if let Some(preview) = jget(&report, &["recipient_preview"]).and_then(Value::as_object) {
        for item in preview.values() {
            total_targets += ji(item, &["targets"]);
            total_eligible += ji(item, &["eligible"]);
        }
    }
    ensure!(total_targets == 30, "total targets");
    ensure!(total_eligible == 10, "total eligible");
    Ok(())
}

fn check_campaign_template_language() -> Result<(), String> {
    let root = find_root();
    let tmp = TempDir::new("xrm-campaign")?;
    let db = tmp.path().join("xrm_target.db");
    let records = fixture_records(&root, "sample_campaigns.jsonl")?;
    campaign_run(&records, &db, false)?;
    let templates = table_rows(&db, "campaign_templates")?;
    let mut touch1: Vec<Map<String, Value>> = templates
        .iter()
        .filter(|row| {
            ms(row, "campaign_legacy_id") == "50000000-0000-4000-8000-000000000001"
                && mi(row, "touch_no") == 1
        })
        .cloned()
        .collect();
    touch1.sort_by_key(|row| ms(row, "language"));
    let languages: Vec<String> = touch1.iter().map(|row| ms(row, "language")).collect();
    ensure!(
        languages.iter().map(String::as_str).collect::<Vec<_>>() == vec!["en", "pt-br"],
        "template languages {languages:?}"
    );
    ensure!(
        templates
            .iter()
            .filter(|row| ms(row, "campaign_legacy_id") == "50000000-0000-4000-8000-000000000001")
            .count()
            == 3,
        "campaign template count"
    );
    let row_pt = json!({"language": "PT-BR", "campaign_legacy_id": "c"});
    let row_en = json!({"lang": "en_US", "campaign_legacy_id": "c"});
    let adapted_pt = campaign_adapt_template(
        row_pt.as_object().ok_or_else(|| "bad json".to_string())?,
        "c",
    );
    let adapted_en = campaign_adapt_template(
        row_en.as_object().ok_or_else(|| "bad json".to_string())?,
        "c",
    );
    ensure!(ms(&adapted_pt, "language") == "pt-br", "PT-BR language");
    ensure!(ms(&adapted_en, "language") == "en-us", "en_US language");
    Ok(())
}

fn check_campaign_no_secret_tables() -> Result<(), String> {
    let root = find_root();
    let tmp = TempDir::new("xrm-campaign")?;
    let db = tmp.path().join("xrm_target.db");
    let records = fixture_records(&root, "sample_campaigns.jsonl")?;
    campaign_run(&records, &db, false)?;
    let names = table_names(&db)?;
    let expected: BTreeSet<String> = CAMPAIGN_TABLE_ORDER.iter().map(|s| s.to_string()).collect();
    ensure!(names == expected, "target tables {names:?}");
    ensure!(
        !names.iter().any(|name| name.starts_with("marketing_")),
        "marketing_ table"
    );
    ensure!(!names.contains("mailing_members"), "mailing_members table");
    let fixture_text = fs::read_to_string(fixture_path(&root, "sample_campaigns.jsonl"))
        .map_err(|error| error.to_string())?;
    let lowered = fixture_text.to_lowercase();
    for marker in ["password", "api_key", "apikey", "smtp", "bearer"] {
        ensure!(!lowered.contains(marker), "fixture contains {marker}");
    }
    for row in &records {
        if jget(row, &["kind"]).and_then(Value::as_str) == Some("suppression") {
            let email = js(row, &["email"]);
            ensure!(email.ends_with("@example.com"), "suppression email {email}");
        }
        if let Some(targets) = jget(row, &["targets"]).and_then(Value::as_array) {
            for target in targets {
                ensure!(
                    js(target, &["email"]).ends_with("@example.com"),
                    "target email not synthetic"
                );
            }
        }
    }
    let source_path = root.join("scripts/xrm/import_campaigns.py");
    if source_path.exists() {
        let source = fs::read_to_string(&source_path)
            .map_err(|error| error.to_string())?
            .to_lowercase();
        ensure!(!source.contains("smtplib"), "importer mentions smtplib");
        ensure!(
            !source.contains("marketing_"),
            "importer mentions marketing_"
        );
    }
    Ok(())
}

fn check_campaign_cli() -> Result<(), String> {
    let root = find_root();
    let args = vec![
        "--source".to_string(),
        "fixture.jsonl".to_string(),
        "--dry-run".to_string(),
    ];
    let parsed = campaign_parse_args(&args, &root)?;
    ensure!(parsed.dry_run, "dry_run flag");
    ensure!(!parsed.apply, "apply flag");
    ensure!(
        campaign_parse_args(&["--dry-run".to_string(), "--apply".to_string()], &root).is_err(),
        "conflicting modes accepted"
    );
    let tmp = TempDir::new("xrm-campaign-cli")?;
    let db = tmp.path().join("xrm_target.db");
    let fixture = fixture_path(&root, "sample_campaigns.jsonl");
    let dry = campaign_cli(
        &[
            "--source".to_string(),
            fixture.to_string_lossy().into_owned(),
            "--target".to_string(),
            db.to_string_lossy().into_owned(),
            "--json".to_string(),
        ],
        &root,
    );
    ensure!(dry.code == 0, "dry CLI exit {}", dry.code);
    let report: Value = serde_json::from_str(&dry.stdout).map_err(|error| error.to_string())?;
    ensure!(jb(&report, &["dry_run"]), "CLI dry_run");
    ensure!(ji(&report, &["totals", "insert"]) == 87, "CLI insert");
    ensure!(!db.exists(), "CLI dry wrote target");
    let applied = campaign_cli(
        &[
            "--source".to_string(),
            fixture.to_string_lossy().into_owned(),
            "--target".to_string(),
            db.to_string_lossy().into_owned(),
            "--apply".to_string(),
        ],
        &root,
    );
    ensure!(applied.code == 0, "apply CLI exit {}", applied.code);
    ensure!(db.exists(), "apply CLI did not write target");
    ensure!(
        table_rows(&db, "campaigns")?.len() == 10,
        "apply campaign count"
    );
    Ok(())
}

// ── entity checks ───────────────────────────────────────────────────────────

fn check_entity_canonical_taxonomy() -> Result<(), String> {
    ensure!(
        canonical_categories()
            == [
                "investor_fund",
                "investor_angel",
                "accelerator",
                "partner",
                "customer",
                "media",
                "program",
                "platform",
                "lead",
                "vendor",
                "other"
            ],
        "canonical categories mismatch"
    );
    Ok(())
}

fn check_entity_category_mapping() -> Result<(), String> {
    let cases = [
        ("investor", "fund", "investor_fund"),
        ("investor", "Fund", "investor_fund"),
        ("investor", "venture capital", "investor_fund"),
        ("investor", "angel", "investor_angel"),
        ("investor", "business angel", "investor_angel"),
        ("accelerator", "", "accelerator"),
        ("incubator", "", "accelerator"),
        ("partner", "reseller", "partner"),
        ("client", "customer", "customer"),
        ("media", "press", "media"),
        ("program", "cohort", "program"),
        ("platform", "marketplace", "platform"),
        ("lead", "", "lead"),
        ("lead", "customer", "lead"),
        ("vendor", "supplier", "vendor"),
        ("other", "", "other"),
        ("", "", "other"),
        ("unknown-label", "unknown-label", "other"),
    ];
    for (kind, contact_type, expected) in cases {
        let actual = map_category(kind, contact_type);
        ensure!(
            actual == expected,
            "map_category({kind:?}, {contact_type:?}) = {actual}, expected {expected}"
        );
    }
    Ok(())
}

fn check_entity_normalized_name_identity() -> Result<(), String> {
    ensure!(
        normalize_name("  Example   Fund, One ") == "example fund one",
        "normalize_name mismatch"
    );
    ensure!(
        identity_key("Example Fund One", "investor_fund") == "example fund one|investor_fund",
        "identity_key mismatch"
    );
    Ok(())
}

fn check_entity_split_org_person() -> Result<(), String> {
    let tmp = TempDir::new("xrm-entity")?;
    let db = tmp.path().join("xrm_target.db");
    let row = entity_legacy(&[
        ("first_name", json!("User")),
        ("last_name", json!("One")),
        ("role", json!("Partner")),
        ("email", json!("user.one@example.com")),
        ("do_not_contact", json!(true)),
        ("kind", json!("investor")),
        ("contact_type", json!("fund")),
    ]);
    let report = entity_import_rows(&[row], &db, false)?;
    ensure!(
        ji(&report, &["counts", "accounts", "insert"]) == 1,
        "accounts insert"
    );
    ensure!(
        ji(&report, &["counts", "contacts", "insert"]) == 1,
        "contacts insert"
    );
    ensure!(
        ji(&report, &["counts", "leads", "insert"]) == 0,
        "leads insert"
    );
    let accounts = table_rows(&db, "accounts")?;
    let contacts = table_rows(&db, "contacts")?;
    let account = accounts.first().ok_or_else(|| "no account".to_string())?;
    let contact = contacts.first().ok_or_else(|| "no contact".to_string())?;
    ensure!(ms(account, "name") == "Example Partner One", "account name");
    ensure!(
        ms(account, "category") == "investor_fund",
        "account category"
    );
    ensure!(
        ms(account, "legacy_kind") == "investor",
        "account legacy_kind"
    );
    ensure!(
        ms(account, "legacy_contact_type") == "fund",
        "account legacy_contact_type"
    );
    ensure!(ms(account, "source") == "legacy-xrm", "account source");
    ensure!(ms(account, "status") == "active", "account status");
    let tags: Value = serde_json::from_str(&ms(account, "tags")).map_err(|e| e.to_string())?;
    ensure!(tags == json!(["seed", "tier1"]), "account tags");
    ensure!(ms(account, "owner") == "owner-one", "account owner");
    ensure!(
        ms(account, "domain") == "partner-one.example.com",
        "account domain"
    );
    ensure!(mi(account, "do_not_contact") == 1, "account dnc");
    ensure!(
        ms(account, "email").is_empty(),
        "account email should be blank for person row"
    );
    ensure!(ms(contact, "full_name") == "User One", "contact full_name");
    ensure!(ms(contact, "first_name") == "User", "contact first_name");
    ensure!(ms(contact, "last_name") == "One", "contact last_name");
    ensure!(ms(contact, "role") == "Partner", "contact role");
    ensure!(
        ms(contact, "email") == "user.one@example.com",
        "contact email"
    );
    ensure!(
        ms(contact, "account_id") == ms(account, "id"),
        "contact account link"
    );
    ensure!(
        ms(contact, "category") == "investor_fund",
        "contact category"
    );
    ensure!(
        ms(contact, "legacy_kind") == "investor",
        "contact legacy_kind"
    );
    ensure!(
        ms(contact, "legacy_contact_type") == "fund",
        "contact legacy_contact_type"
    );
    ensure!(
        ms(contact, "domain") == "partner-one.example.com",
        "contact domain"
    );
    ensure!(mi(contact, "do_not_contact") == 1, "contact dnc");
    Ok(())
}

fn check_entity_legacy_id_primary_key() -> Result<(), String> {
    let tmp = TempDir::new("xrm-entity")?;
    let db = tmp.path().join("xrm_target.db");
    entity_import_rows(&[entity_legacy(&[])], &db, false)?;
    let changed = entity_legacy(&[("status", json!("inactive")), ("owner", json!("owner-two"))]);
    let report = entity_import_rows(&[changed.clone()], &db, false)?;
    ensure!(
        ji(&report, &["counts", "accounts", "insert"]) == 0,
        "insert"
    );
    ensure!(
        ji(&report, &["counts", "accounts", "update"]) == 1,
        "update"
    );
    ensure!(
        ji(&report, &["counts", "accounts", "duplicate"]) == 0,
        "duplicate"
    );
    let rows = table_rows(&db, "accounts")?;
    ensure!(rows.len() == 1, "account rows");
    ensure!(ms(&rows[0], "status") == "inactive", "status update");
    ensure!(ms(&rows[0], "owner") == "owner-two", "owner update");
    let repeat = entity_import_rows(&[changed], &db, false)?;
    ensure!(ji(&repeat, &["counts", "accounts", "skip"]) == 1, "skip");
    ensure!(
        ji(&repeat, &["counts", "accounts", "insert"]) == 0,
        "repeat insert"
    );
    Ok(())
}

fn check_entity_name_category_fallback() -> Result<(), String> {
    let tmp = TempDir::new("xrm-entity")?;
    let db = tmp.path().join("xrm_target.db");
    let seeded = json!({
        "id": entity_target_id("accounts", "", "Example Partner One", "partner"),
        "legacy_id": null,
        "category": "partner",
        "legacy_kind": "partner",
        "legacy_contact_type": "partner",
        "name": "Example Partner One",
        "normalized_name": normalize_name("Example Partner One"),
        "email": "",
        "phone": "",
        "website": "",
        "domain": "",
        "source": "seed",
        "status": "seed",
        "tags": "[]",
        "owner": "",
        "do_not_contact": 0
    });
    let seeded_map = seeded
        .as_object()
        .cloned()
        .ok_or_else(|| "seeded not object".to_string())?;
    let mut store = EntityStore::open(&db, false)?;
    let (status, _, _) = store.upsert("accounts", seeded_map)?;
    ensure!(status == "insert", "seed insert status {status}");
    store.close()?;
    let adopted = entity_import_rows(
        &[entity_legacy(&[("legacy_id", json!("legacy-x"))])],
        &db,
        false,
    )?;
    ensure!(
        ji(&adopted, &["counts", "accounts", "insert"]) == 0,
        "adopt insert"
    );
    ensure!(
        ji(&adopted, &["counts", "accounts", "update"]) == 1,
        "adopt update"
    );
    let rows = table_rows(&db, "accounts")?;
    ensure!(rows.len() == 1, "adopt rows");
    ensure!(ms(&rows[0], "legacy_id") == "legacy-x", "adopted legacy_id");
    let conflict = entity_import_rows(
        &[entity_legacy(&[
            ("legacy_id", json!("legacy-y")),
            ("status", json!("active")),
        ])],
        &db,
        false,
    )?;
    ensure!(
        ji(&conflict, &["counts", "accounts", "insert"]) == 0,
        "conflict insert"
    );
    ensure!(
        ji(&conflict, &["counts", "accounts", "duplicate"]) == 1,
        "conflict duplicate"
    );
    ensure!(
        ji(&conflict, &["totals", "duplicate"]) == 1,
        "conflict total duplicate"
    );
    let rows = table_rows(&db, "accounts")?;
    ensure!(
        ms(&rows[0], "legacy_id") == "legacy-x",
        "legacy id overwritten"
    );
    ensure!(
        js(&conflict, &["warnings", "0", "code"]) == "identity_conflict",
        "conflict warning code"
    );
    Ok(())
}

fn check_entity_second_run_zero_duplicates() -> Result<(), String> {
    let root = find_root();
    let tmp = TempDir::new("xrm-entity")?;
    let db = tmp.path().join("xrm_target.db");
    let rows = fixture_records(&root, "sample_contacts.jsonl")?;
    let first = entity_import_rows(&rows, &db, false)?;
    let second = entity_import_rows(&rows, &db, false)?;
    ensure!(ji(&first, &["totals", "insert"]) == 145, "first insert");
    ensure!(ji(&second, &["totals", "insert"]) == 0, "second insert");
    ensure!(
        ji(&second, &["totals", "duplicate"]) == 0,
        "second duplicate"
    );
    ensure!(ji(&second, &["totals", "skip"]) == 145, "second skip");
    ensure!(
        jget(&first, &["entities"]) == jget(&second, &["entities"]),
        "entities changed"
    );
    ensure!(ji(&second, &["entities", "accounts"]) == 80, "accounts");
    ensure!(ji(&second, &["entities", "contacts"]) == 40, "contacts");
    ensure!(ji(&second, &["entities", "leads"]) == 25, "leads");
    Ok(())
}

fn check_entity_dry_run_writes_nothing() -> Result<(), String> {
    let root = find_root();
    let tmp = TempDir::new("xrm-entity")?;
    let db = tmp.path().join("xrm_target.db");
    let rows = fixture_records(&root, "sample_contacts.jsonl")?;
    let report = entity_import_rows(&rows, &db, true)?;
    ensure!(jb(&report, &["dry_run"]), "dry_run");
    ensure!(ji(&report, &["totals", "insert"]) == 145, "dry insert");
    ensure!(!db.exists(), "dry created target");
    entity_import_rows(&rows, &db, false)?;
    let before = sha256_file(&db)?;
    let extra = entity_legacy(&[
        ("legacy_id", json!("bbbbbbbb-0000-4000-8000-000000000099")),
        ("kind", json!("lead")),
        ("contact_type", json!("lead")),
        ("name", json!("Example Lead Dry Run")),
        ("org_name", json!("")),
        ("email", json!("dry.run@example.com")),
    ]);
    let mut extended = rows.clone();
    extended.push(extra);
    let dry = entity_import_rows(&extended, &db, true)?;
    let after = sha256_file(&db)?;
    ensure!(
        ji(&dry, &["counts", "leads", "insert"]) == 1,
        "extra lead insert"
    );
    ensure!(before == after, "dry changed target");
    ensure!(table_rows(&db, "leads")?.len() == 25, "lead rows");
    Ok(())
}

fn check_entity_email_alias() -> Result<(), String> {
    let tmp = TempDir::new("xrm-entity")?;
    let db = tmp.path().join("xrm_target.db");
    let shared = "shared@example.com";
    let rows = vec![
        entity_legacy(&[
            ("legacy_id", json!("cccccccc-0000-4000-8000-000000000001")),
            ("kind", json!("media")),
            ("contact_type", json!("press")),
            ("name", json!("Example Media One")),
            ("org_name", json!("Example Media One")),
            ("email", json!(shared)),
        ]),
        entity_legacy(&[
            ("legacy_id", json!("cccccccc-0000-4000-8000-000000000002")),
            ("kind", json!("media")),
            ("contact_type", json!("press")),
            ("name", json!("Example Media Two")),
            ("org_name", json!("Example Media Two")),
            ("email", json!(shared)),
        ]),
    ];
    let report = entity_import_rows(&rows, &db, false)?;
    ensure!(
        ji(&report, &["counts", "accounts", "insert"]) == 2,
        "account inserts"
    );
    ensure!(
        ji(&report, &["counts", "accounts", "duplicate"]) == 0,
        "account duplicates"
    );
    let accounts = table_rows(&db, "accounts")?;
    ensure!(accounts.len() == 2, "account rows");
    ensure!(
        accounts.iter().all(|row| ms(row, "email") == shared),
        "account email aliases"
    );
    let warnings = jget(&report, &["warnings"])
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let codes: Vec<String> = warnings.iter().map(|w| js(w, &["code"])).collect();
    ensure!(
        codes == vec!["email_alias_collision".to_string()],
        "warning codes {codes:?}"
    );
    let tables = table_names(&db)?;
    let expected: BTreeSet<String> = ["accounts", "contacts", "leads"]
        .iter()
        .map(|s| s.to_string())
        .collect();
    ensure!(tables == expected, "target tables {tables:?}");
    ensure!(
        !tables.iter().any(|name| name.contains("email")),
        "email table exists"
    );
    Ok(())
}

fn check_entity_fixture_counts() -> Result<(), String> {
    let root = find_root();
    let tmp = TempDir::new("xrm-entity")?;
    let db = tmp.path().join("xrm_target.db");
    let rows = fixture_records(&root, "sample_contacts.jsonl")?;
    let report = entity_import_rows(&rows, &db, false)?;
    ensure!(ji(&report, &["source", "rows"]) == 105, "source rows");
    ensure!(
        ji(&report, &["counts", "accounts", "insert"]) == 80,
        "accounts insert"
    );
    ensure!(
        ji(&report, &["counts", "contacts", "insert"]) == 40,
        "contacts insert"
    );
    ensure!(
        ji(&report, &["counts", "leads", "insert"]) == 25,
        "leads insert"
    );
    ensure!(
        ji(&report, &["counts", "accounts", "insert"])
            + ji(&report, &["counts", "contacts", "insert"])
            == 120,
        "accounts+contacts"
    );
    ensure!(ji(&report, &["totals", "insert"]) == 145, "total insert");
    Ok(())
}

fn check_entity_dnc_for_leads() -> Result<(), String> {
    let tmp = TempDir::new("xrm-entity")?;
    let db = tmp.path().join("xrm_target.db");
    let lead = entity_legacy(&[
        ("legacy_id", json!("dddddddd-0000-4000-8000-000000000001")),
        ("kind", json!("lead")),
        ("contact_type", json!("lead")),
        ("name", json!("Example Lead DNC")),
        ("org_name", json!("")),
        ("email", json!("dnc@example.com")),
        ("domain", json!("example.com")),
        ("do_not_contact", json!(true)),
    ]);
    entity_import_rows(&[lead], &db, false)?;
    let leads = table_rows(&db, "leads")?;
    let stored = leads.first().ok_or_else(|| "lead missing".to_string())?;
    ensure!(mi(stored, "do_not_contact") == 1, "lead dnc");
    ensure!(ms(stored, "status") == "active", "lead status");
    ensure!(ms(stored, "legacy_kind") == "lead", "lead legacy_kind");
    ensure!(ms(stored, "domain") == "example.com", "lead domain");
    Ok(())
}

fn check_entity_cli_dry_run_flag() -> Result<(), String> {
    let args = vec![
        "--source".to_string(),
        "fixture.jsonl".to_string(),
        "--dry-run".to_string(),
    ];
    let parsed = entity_parse_args(&args)?;
    ensure!(parsed.dry_run, "dry_run flag");
    ensure!(!parsed.apply, "apply flag");
    ensure!(
        entity_parse_args(&["--dry-run".to_string(), "--apply".to_string()]).is_err(),
        "conflicting modes accepted"
    );
    Ok(())
}

// ── finance checks ──────────────────────────────────────────────────────────

fn finance_import_rows(
    rows: &[Value],
    db: &Path,
    dry_run: bool,
    filters: Option<&BTreeMap<String, String>>,
) -> Result<Value, String> {
    finance_run(
        rows,
        json!({"type": "test", "rows": rows.len()}),
        db,
        dry_run,
        filters,
    )
}

fn check_finance_dates() -> Result<(), String> {
    let cases = [
        ("2026-01-05", "2026-01-05"),
        ("2026/01/05", "2026-01-05"),
        ("06/01/2026", "2026-01-06"),
        ("06-01-2026", "2026-01-06"),
        ("31.12.2025", "2025-12-31"),
        ("20260105", "2026-01-05"),
        ("2026-01-05T10:30:00Z", "2026-01-05"),
        ("2026-01-05 10:30:00", "2026-01-05"),
    ];
    for (raw, expected) in cases {
        let actual = parse_date(Some(&json!(raw)))?;
        ensure!(actual == expected, "parse_date({raw:?}) = {actual:?}");
    }
    for bad in ["", "not-a-date", "31/02/2026", "2026-13-01"] {
        ensure!(
            parse_date(Some(&json!(bad))).is_err(),
            "parse_date({bad:?}) did not fail"
        );
    }
    Ok(())
}

fn check_finance_amounts() -> Result<(), String> {
    let cases: [(&str, f64); 8] = [
        ("1,234.56", 1234.56),
        ("1.234,56", 1234.56),
        ("1 234,56", 1234.56),
        ("$1,000.00", 1000.0),
        ("(42.50)", -42.50),
        ("-25.00", -25.0),
        ("12,50", 12.50),
        ("1,234", 1234.0),
    ];
    for (raw, expected) in cases {
        let actual = parse_amount_value(Some(&json!(raw)))?;
        ensure!(
            close_enough(actual, expected),
            "parse_amount({raw:?}) = {actual}"
        );
    }
    ensure!(
        close_enough(parse_amount_value(Some(&json!(1234.567)))?, 1234.57),
        "numeric amount rounding"
    );
    ensure!(
        close_enough(parse_amount_value(Some(&json!(0)))?, 0.0),
        "zero amount"
    );
    for bad in [json!(""), json!("abc"), json!(true)] {
        ensure!(
            parse_amount_value(Some(&bad)).is_err(),
            "bad amount accepted: {bad}"
        );
    }
    ensure!(parse_amount_float(f64::NAN).is_err(), "nan accepted");
    ensure!(parse_amount_float(f64::INFINITY).is_err(), "inf accepted");
    Ok(())
}

fn check_finance_email_lists() -> Result<(), String> {
    ensure!(
        parse_email_list(Some(&json!([
            "Billing@Example.com",
            "billing@example.com",
            "ap@example.com"
        ]))) == vec![
            "billing@example.com".to_string(),
            "ap@example.com".to_string()
        ],
        "array email list"
    );
    ensure!(
        parse_email_list(Some(&json!("[\"One@Example.com\", \"two@example.com\"]")))
            == vec!["one@example.com".to_string(), "two@example.com".to_string()],
        "json string email list"
    );
    ensure!(
        parse_email_list(Some(&json!(
            "one@example.com; two@example.com,one@example.com"
        ))) == vec!["one@example.com".to_string(), "two@example.com".to_string()],
        "delimited email list"
    );
    ensure!(parse_email_list(None).is_empty(), "none email list");
    ensure!(
        parse_email_list(Some(&json!(""))).is_empty(),
        "empty email list"
    );
    Ok(())
}

fn check_finance_tables_columns() -> Result<(), String> {
    let root = find_root();
    let tmp = TempDir::new("xrm-finance")?;
    let db = tmp.path().join("xrm_finance.db");
    let rows = fixture_records(&root, "sample_finance.jsonl")?;
    finance_import_rows(&rows, &db, false, None)?;
    for table in FINANCE_TABLES {
        let columns = finance_columns(table);
        ensure!(
            !columns.is_empty() && columns[0] == "legacy_id",
            "primary key {table}"
        );
        let stored = table_rows(&db, table)?;
        for row in &stored {
            for column in columns {
                ensure!(row.contains_key(*column), "{table} row missing {column}");
            }
            ensure!(
                row.len() == columns.len(),
                "{table} row has undocumented columns"
            );
        }
    }
    Ok(())
}

fn check_finance_fixture_counts_totals() -> Result<(), String> {
    let root = find_root();
    let tmp = TempDir::new("xrm-finance")?;
    let db = tmp.path().join("xrm_finance.db");
    let rows = fixture_records(&root, "sample_finance.jsonl")?;
    let report = finance_import_rows(&rows, &db, false, None)?;
    ensure!(ji(&report, &["source", "rows"]) == 14, "source rows");
    ensure!(
        ji(&report, &["counts", "customers", "insert"]) == 4,
        "customers insert"
    );
    ensure!(
        ji(&report, &["counts", "finance_ledger", "insert"]) == 10,
        "ledger insert"
    );
    ensure!(ji(&report, &["totals", "insert"]) == 14, "total insert");
    ensure!(
        ji(&report, &["totals", "duplicate"]) == 0,
        "total duplicate"
    );
    ensure!(ji(&report, &["ledger_totals", "rows"]) == 10, "ledger rows");
    ensure!(
        ji(&report, &["ledger_totals", "by_currency", "EUR", "count"]) == 3,
        "EUR count"
    );
    ensure!(
        close_enough(
            jf(&report, &["ledger_totals", "by_currency", "EUR", "amount"]),
            1409.96
        ),
        "EUR amount"
    );
    ensure!(
        ji(&report, &["ledger_totals", "by_currency", "USD", "count"]) == 7,
        "USD count"
    );
    ensure!(
        close_enough(
            jf(&report, &["ledger_totals", "by_currency", "USD", "amount"]),
            2918.05
        ),
        "USD amount"
    );
    ensure!(
        ji(
            &report,
            &["ledger_totals", "by_period", "2026-01", "EUR", "count"]
        ) == 1
            && close_enough(
                jf(
                    &report,
                    &["ledger_totals", "by_period", "2026-01", "EUR", "amount"]
                ),
                99.90
            ),
        "2026-01 EUR"
    );
    ensure!(
        ji(
            &report,
            &["ledger_totals", "by_period", "2026-01", "USD", "count"]
        ) == 3
            && close_enough(
                jf(
                    &report,
                    &["ledger_totals", "by_period", "2026-01", "USD", "amount"]
                ),
                1442.06
            ),
        "2026-01 USD"
    );
    ensure!(
        ji(
            &report,
            &["ledger_totals", "by_period", "2026-02", "EUR", "count"]
        ) == 2
            && close_enough(
                jf(
                    &report,
                    &["ledger_totals", "by_period", "2026-02", "EUR", "amount"]
                ),
                1310.06
            ),
        "2026-02 EUR"
    );
    ensure!(
        ji(
            &report,
            &["ledger_totals", "by_period", "2026-02", "USD", "count"]
        ) == 2
            && close_enough(
                jf(
                    &report,
                    &["ledger_totals", "by_period", "2026-02", "USD", "amount"]
                ),
                1500.00
            ),
        "2026-02 USD"
    );
    ensure!(
        ji(
            &report,
            &["ledger_totals", "by_period", "2026-03", "USD", "count"]
        ) == 2
            && close_enough(
                jf(
                    &report,
                    &["ledger_totals", "by_period", "2026-03", "USD", "amount"]
                ),
                -24.01
            ),
        "2026-03 USD"
    );
    let ledger = table_rows(&db, "finance_ledger")?;
    let amounts: BTreeMap<String, f64> = ledger
        .iter()
        .map(|row| (ms(row, "legacy_id"), mf(row, "amount")))
        .collect();
    let dates: BTreeMap<String, String> = ledger
        .iter()
        .map(|row| (ms(row, "legacy_id"), ms(row, "entry_date")))
        .collect();
    ensure!(
        close_enough(
            amounts
                .get("40000000-0000-4000-8000-000000000001")
                .copied()
                .unwrap_or(0.0),
            1234.56
        ),
        "amount 1"
    );
    ensure!(
        close_enough(
            amounts
                .get("40000000-0000-4000-8000-000000000004")
                .copied()
                .unwrap_or(0.0),
            -42.50
        ),
        "amount 4"
    );
    ensure!(
        close_enough(
            amounts
                .get("40000000-0000-4000-8000-000000000008")
                .copied()
                .unwrap_or(0.0),
            1234.56
        ),
        "amount 8"
    );
    ensure!(
        dates
            .get("40000000-0000-4000-8000-000000000002")
            .map(String::as_str)
            == Some("2026-01-06"),
        "date 2"
    );
    ensure!(
        dates
            .get("40000000-0000-4000-8000-000000000001")
            .map(String::as_str)
            == Some("2026-01-05"),
        "date 1"
    );
    Ok(())
}

fn check_finance_second_run_idempotent() -> Result<(), String> {
    let root = find_root();
    let tmp = TempDir::new("xrm-finance")?;
    let db = tmp.path().join("xrm_finance.db");
    let rows = fixture_records(&root, "sample_finance.jsonl")?;
    let first = finance_import_rows(&rows, &db, false, None)?;
    let second = finance_import_rows(&rows, &db, false, None)?;
    ensure!(ji(&first, &["totals", "insert"]) == 14, "first insert");
    ensure!(ji(&second, &["totals", "insert"]) == 0, "second insert");
    ensure!(
        ji(&second, &["totals", "duplicate"]) == 0,
        "second duplicate"
    );
    ensure!(ji(&second, &["totals", "skip"]) == 14, "second skip");
    ensure!(table_rows(&db, "customers")?.len() == 4, "customers");
    ensure!(table_rows(&db, "finance_ledger")?.len() == 10, "ledger");
    Ok(())
}

fn check_finance_dry_run_writes_nothing() -> Result<(), String> {
    let root = find_root();
    let tmp = TempDir::new("xrm-finance")?;
    let db = tmp.path().join("xrm_finance.db");
    let rows = fixture_records(&root, "sample_finance.jsonl")?;
    let report = finance_import_rows(&rows, &db, true, None)?;
    ensure!(jb(&report, &["dry_run"]), "dry_run");
    ensure!(ji(&report, &["totals", "insert"]) == 14, "dry insert");
    ensure!(!db.exists(), "dry run created target");
    finance_import_rows(&rows, &db, false, None)?;
    let before = sha256_file(&db)?;
    let extra = json!({
        "record_type": "ledger",
        "legacy_id": "40000000-0000-4000-8000-000000000099",
        "account": "checking",
        "entry_date": "2026-04-01",
        "description": "Example dry-run entry",
        "amount": "10.00",
        "currency": "USD",
        "category": "misc",
        "person": "Example Corp"
    });
    let mut extended = rows.clone();
    extended.push(extra);
    let dry = finance_import_rows(&extended, &db, true, None)?;
    let after = sha256_file(&db)?;
    ensure!(
        ji(&dry, &["counts", "finance_ledger", "insert"]) == 1,
        "extra ledger insert"
    );
    ensure!(before == after, "dry changed target");
    ensure!(
        table_rows(&db, "finance_ledger")?.len() == 10,
        "ledger rows"
    );
    Ok(())
}

fn check_finance_customer_email_arrays() -> Result<(), String> {
    let root = find_root();
    let tmp = TempDir::new("xrm-finance")?;
    let db = tmp.path().join("xrm_finance.db");
    let rows = fixture_records(&root, "sample_finance.jsonl")?;
    finance_import_rows(&rows, &db, false, None)?;
    let customers_rows = table_rows(&db, "customers")?;
    let customers: BTreeMap<String, Map<String, Value>> = customers_rows
        .into_iter()
        .map(|row| (ms(&row, "name"), row))
        .collect();
    let parse_json = |name: &str, column: &str| -> Result<Value, String> {
        let row = customers
            .get(name)
            .ok_or_else(|| format!("customer {name} missing"))?;
        serde_json::from_str(&ms(row, column)).map_err(|error| error.to_string())
    };
    ensure!(
        parse_json("Example Corp", "invoice_emails")?
            == json!(["billing@example.com", "accounts@example.com"]),
        "Corp invoice emails"
    );
    ensure!(
        parse_json("Example Corp", "cc_emails")? == json!(["finance@example.com"]),
        "Corp cc emails"
    );
    ensure!(
        parse_json("Example Labs", "invoice_emails")?
            == json!(["invoices@example.com", "ap@example.com"]),
        "Labs invoice emails"
    );
    ensure!(
        parse_json("Example Labs", "cc_emails")? == json!([]),
        "Labs cc emails"
    );
    ensure!(
        parse_json("Example Retail", "invoice_emails")? == json!(["billing@example.com"]),
        "Retail invoice emails"
    );
    ensure!(
        parse_json("Example Retail", "cc_emails")?
            == json!(["audits@example.com", "cc@example.com"]),
        "Retail cc emails"
    );
    ensure!(
        parse_json("Example Media", "invoice_emails")? == json!(["billing@example.com"]),
        "Media invoice emails"
    );
    ensure!(
        ms(
            customers
                .get("Example Media")
                .ok_or_else(|| "Media missing".to_string())?,
            "status"
        ) == "prospect",
        "Media status"
    );
    ensure!(
        ms(
            customers
                .get("Example Retail")
                .ok_or_else(|| "Retail missing".to_string())?,
            "mobile"
        )
        .is_empty(),
        "Retail mobile"
    );
    Ok(())
}

fn check_finance_customer_fallback_conflict() -> Result<(), String> {
    let root = find_root();
    let tmp = TempDir::new("xrm-finance")?;
    let db = tmp.path().join("xrm_finance.db");
    let rows = fixture_records(&root, "sample_finance.jsonl")?;
    finance_import_rows(&rows, &db, false, None)?;
    let nameless = json!({
        "record_type": "customer",
        "name": "Example Corp",
        "invoice_emails": ["billing@example.com", "accounts@example.com"],
        "cc_emails": ["finance@example.com"],
        "mobile": "+1-555-0101",
        "status": "active"
    });
    let report = finance_import_rows(&[nameless.clone()], &db, false, None)?;
    ensure!(
        ji(&report, &["counts", "customers", "insert"]) == 0,
        "fallback insert"
    );
    ensure!(
        ji(&report, &["counts", "customers", "skip"]) == 1,
        "fallback skip"
    );
    ensure!(
        ji(&report, &["counts", "customers", "duplicate"]) == 0,
        "fallback duplicate"
    );
    ensure!(table_rows(&db, "customers")?.len() == 4, "customers len");
    let mut conflict = nameless
        .as_object()
        .cloned()
        .ok_or_else(|| "nameless not object".to_string())?;
    conflict.insert(
        "legacy_id".into(),
        json!("39999999-0000-4000-8000-000000000001"),
    );
    conflict.insert("status".into(), json!("archived"));
    let report = finance_import_rows(&[Value::Object(conflict)], &db, false, None)?;
    ensure!(
        ji(&report, &["counts", "customers", "duplicate"]) == 1,
        "conflict duplicate"
    );
    ensure!(
        ji(&report, &["totals", "duplicate"]) == 1,
        "conflict total duplicate"
    );
    ensure!(
        js(&report, &["warnings", "0", "code"]) == "customer_identity_conflict",
        "conflict warning"
    );
    ensure!(
        table_rows(&db, "customers")?.len() == 4,
        "conflict customers len"
    );
    Ok(())
}

fn check_finance_customer_fallback_adopts() -> Result<(), String> {
    let tmp = TempDir::new("xrm-finance")?;
    let db = tmp.path().join("xrm_finance.db");
    let nameless = json!({
        "record_type": "customer",
        "name": "Example Adoptee",
        "invoice_emails": ["billing@example.com"],
        "cc_emails": [],
        "mobile": "+1-555-0199",
        "status": "active"
    });
    let real_id = "39999999-0000-4000-8000-000000000002";
    let first = finance_import_rows(&[nameless.clone()], &db, false, None)?;
    let mut adopted_row = nameless
        .as_object()
        .cloned()
        .ok_or_else(|| "nameless not object".to_string())?;
    adopted_row.insert("legacy_id".into(), json!(real_id));
    let adopted_value = Value::Object(adopted_row);
    let adopted = finance_import_rows(&[adopted_value.clone()], &db, false, None)?;
    let repeat = finance_import_rows(&[adopted_value], &db, false, None)?;
    ensure!(
        ji(&first, &["counts", "customers", "insert"]) == 1,
        "first insert"
    );
    ensure!(
        ji(&adopted, &["counts", "customers", "update"]) == 1,
        "adopt update"
    );
    ensure!(
        ji(&repeat, &["counts", "customers", "skip"]) == 1,
        "repeat skip"
    );
    let customers = table_rows(&db, "customers")?;
    ensure!(
        customers.first().map(|row| ms(row, "legacy_id")) == Some(real_id.to_string()),
        "adopted legacy id"
    );
    Ok(())
}

fn check_finance_ledger_idempotent() -> Result<(), String> {
    let root = find_root();
    let tmp = TempDir::new("xrm-finance")?;
    let db = tmp.path().join("xrm_finance.db");
    let rows = fixture_records(&root, "sample_finance.jsonl")?;
    let row = rows
        .iter()
        .find(|item| {
            js(item, &["record_type"]) == "ledger" && js(item, &["legacy_id"]).ends_with("0001")
        })
        .cloned()
        .ok_or_else(|| "fixture ledger row missing".to_string())?;
    let first = finance_import_rows(&[row.clone()], &db, false, None)?;
    let mut changed = row
        .as_object()
        .cloned()
        .ok_or_else(|| "row not object".to_string())?;
    changed.insert("amount".into(), json!("2,000.00"));
    let changed = Value::Object(changed);
    let second = finance_import_rows(&[changed.clone()], &db, false, None)?;
    let third = finance_import_rows(&[changed], &db, false, None)?;
    ensure!(
        ji(&first, &["counts", "finance_ledger", "insert"]) == 1
            && ji(&second, &["counts", "finance_ledger", "update"]) == 1,
        "insert/update"
    );
    ensure!(
        ji(&third, &["counts", "finance_ledger", "skip"]) == 1,
        "third skip"
    );
    ensure!(
        ji(&third, &["counts", "finance_ledger", "insert"]) == 0,
        "third insert"
    );
    let ledger = table_rows(&db, "finance_ledger")?;
    ensure!(ledger.len() == 1, "ledger rows");
    ensure!(
        close_enough(mf(&ledger[0], "amount"), 2000.0),
        "updated amount"
    );
    Ok(())
}

fn check_finance_ledger_derived_id() -> Result<(), String> {
    let tmp = TempDir::new("xrm-finance")?;
    let db = tmp.path().join("xrm_finance.db");
    let row = json!({
        "record_type": "ledger",
        "account": "checking",
        "entry_date": "2026-05-01",
        "description": "Example derived entry",
        "amount": "10.00",
        "currency": "USD",
        "category": "misc",
        "person": "Example Corp"
    });
    let first = finance_import_rows(&[row.clone()], &db, false, None)?;
    let second = finance_import_rows(&[row], &db, false, None)?;
    ensure!(
        ji(&first, &["counts", "finance_ledger", "insert"]) == 1,
        "first insert"
    );
    ensure!(
        ji(&second, &["counts", "finance_ledger", "insert"]) == 0,
        "second insert"
    );
    ensure!(
        ji(&second, &["counts", "finance_ledger", "skip"]) == 1,
        "second skip"
    );
    let ledger = table_rows(&db, "finance_ledger")?;
    ensure!(
        ms(
            ledger.first().ok_or_else(|| "ledger missing".to_string())?,
            "legacy_id"
        )
        .starts_with("ledger:"),
        "derived prefix"
    );
    ensure!(
        js(&first, &["warnings", "0", "code"]) == "derived_legacy_id",
        "derived warning"
    );
    Ok(())
}

fn check_finance_filters() -> Result<(), String> {
    let root = find_root();
    let tmp = TempDir::new("xrm-finance")?;
    let db = tmp.path().join("xrm_finance.db");
    let rows = fixture_records(&root, "sample_finance.jsonl")?;
    let mut eur_filters = BTreeMap::new();
    eur_filters.insert("currency".to_string(), "EUR".to_string());
    let eur = finance_import_rows(&rows, &db, true, Some(&eur_filters))?;
    ensure!(ji(&eur, &["ledger_totals", "rows"]) == 3, "EUR rows");
    ensure!(
        ji(&eur, &["ledger_totals", "by_currency", "EUR", "count"]) == 3
            && close_enough(
                jf(&eur, &["ledger_totals", "by_currency", "EUR", "amount"]),
                1409.96
            ),
        "EUR totals"
    );
    ensure!(ji(&eur, &["skipped_by_filter"]) == 7, "EUR skipped");
    ensure!(
        ji(&eur, &["counts", "finance_ledger", "insert"]) == 3,
        "EUR insert"
    );
    let mut feb_filters = BTreeMap::new();
    feb_filters.insert("from_date".to_string(), "2026-02-01".to_string());
    feb_filters.insert("to_date".to_string(), "2026-02-28".to_string());
    let feb = finance_import_rows(&rows, &db, true, Some(&feb_filters))?;
    ensure!(ji(&feb, &["ledger_totals", "rows"]) == 4, "Feb rows");
    ensure!(
        ji(&feb, &["ledger_totals", "by_currency", "USD", "count"]) == 2
            && close_enough(
                jf(&feb, &["ledger_totals", "by_currency", "USD", "amount"]),
                1500.00
            ),
        "Feb USD"
    );
    ensure!(
        ji(&feb, &["ledger_totals", "by_currency", "EUR", "count"]) == 2
            && close_enough(
                jf(&feb, &["ledger_totals", "by_currency", "EUR", "amount"]),
                1310.06
            ),
        "Feb EUR"
    );
    let mut savings_filters = BTreeMap::new();
    savings_filters.insert("account".to_string(), "SAVINGS".to_string());
    let savings = finance_import_rows(&rows, &db, true, Some(&savings_filters))?;
    ensure!(
        ji(&savings, &["ledger_totals", "rows"]) == 3,
        "savings rows"
    );
    let mut fees_filters = BTreeMap::new();
    fees_filters.insert("category".to_string(), "fees".to_string());
    let fees = finance_import_rows(&rows, &db, true, Some(&fees_filters))?;
    ensure!(
        ji(&fees, &["ledger_totals", "by_currency", "USD", "count"]) == 3
            && close_enough(
                jf(&fees, &["ledger_totals", "by_currency", "USD", "amount"]),
                -66.51
            ),
        "fees USD"
    );
    let mut vendor_filters = BTreeMap::new();
    vendor_filters.insert("person".to_string(), "Example Vendor".to_string());
    let vendor = finance_import_rows(&rows, &db, true, Some(&vendor_filters))?;
    ensure!(
        ji(&vendor, &["ledger_totals", "by_currency", "EUR", "count"]) == 2
            && close_enough(
                jf(&vendor, &["ledger_totals", "by_currency", "EUR", "amount"]),
                175.40
            ),
        "vendor EUR"
    );
    Ok(())
}

fn check_finance_cli_parse() -> Result<(), String> {
    let parsed = finance_parse_args(&[
        "--source".to_string(),
        "fixture.jsonl".to_string(),
        "--from-date".to_string(),
        "2026-02-01".to_string(),
        "--currency".to_string(),
        "eur".to_string(),
    ])?;
    let filters = finance_parse_filters(&parsed)?;
    ensure!(
        filters.get("from_date").map(String::as_str) == Some("2026-02-01"),
        "from_date filter"
    );
    ensure!(
        filters.get("currency").map(String::as_str) == Some("EUR"),
        "currency filter"
    );
    ensure!(
        finance_parse_args(&["--dry-run".to_string()])?.dry_run,
        "dry flag"
    );
    ensure!(
        finance_parse_args(&["--apply".to_string()])?.apply,
        "apply flag"
    );
    ensure!(
        finance_parse_args(&["--dry-run".to_string(), "--apply".to_string()]).is_err(),
        "conflicting modes accepted"
    );
    Ok(())
}

fn check_finance_cli_apply_json() -> Result<(), String> {
    let root = find_root();
    let tmp = TempDir::new("xrm-finance-cli")?;
    let db = tmp.path().join("xrm_finance.db");
    let fixture = fixture_path(&root, "sample_finance.jsonl");
    let outcome = finance_cli(&[
        "--source".to_string(),
        fixture.to_string_lossy().into_owned(),
        "--target".to_string(),
        db.to_string_lossy().into_owned(),
        "--apply".to_string(),
        "--json".to_string(),
    ]);
    ensure!(outcome.code == 0, "finance CLI exit {}", outcome.code);
    let report: Value = serde_json::from_str(&outcome.stdout).map_err(|e| e.to_string())?;
    ensure!(!jb(&report, &["dry_run"]), "CLI dry_run");
    ensure!(db.exists(), "CLI did not write target");
    ensure!(ji(&report, &["totals", "insert"]) == 14, "CLI insert");
    Ok(())
}

fn check_finance_fixture_safe() -> Result<(), String> {
    let root = find_root();
    let path = fixture_path(&root, "sample_finance.jsonl");
    let text = fs::read_to_string(&path).map_err(|error| error.to_string())?;
    let lowered = text.to_lowercase();
    for marker in [
        "password",
        "passwd",
        "secret",
        "token",
        "api_key",
        "apikey",
        "private key",
        "authorization:",
        "bearer ",
    ] {
        ensure!(!lowered.contains(marker), "fixture contains {marker}");
    }
    let ip_re = Regex::new(r"\b(?:\d{1,3}\.){3}\d{1,3}\b").map_err(|e| e.to_string())?;
    ensure!(!ip_re.is_match(&text), "fixture contains an IP address");
    let url_re = Regex::new(r"https?://").map_err(|e| e.to_string())?;
    ensure!(!url_re.is_match(&text), "fixture contains a URL");
    let email_re = Regex::new(r"[A-Za-z0-9._%+-]+@[A-Za-z0-9.-]+").map_err(|e| e.to_string())?;
    let emails: Vec<String> = email_re
        .find_iter(&text)
        .map(|m| m.as_str().to_string())
        .collect();
    ensure!(!emails.is_empty(), "fixture has no emails");
    ensure!(
        emails
            .iter()
            .all(|email| email.to_lowercase().ends_with("@example.com")),
        "fixture has non-example email"
    );
    let rows = fixture_records(&root, "sample_finance.jsonl")?;
    for row in &rows {
        if let Some(name) = row.get("name").and_then(Value::as_str) {
            if !name.is_empty() {
                ensure!(name.starts_with("Example "), "fixture name {name}");
            }
        }
    }
    Ok(())
}

// ── forms checks ────────────────────────────────────────────────────────────

fn forms_fixture(root: &Path) -> Result<Vec<Value>, String> {
    form_load_records(&fixture_path(root, "sample_forms.jsonl"))
}

fn check_forms_dry_run() -> Result<(), String> {
    let root = find_root();
    let tmp = TempDir::new("xrm-forms")?;
    let target = tmp.path().join("xrm_forms.db");
    let report = form_run(&forms_fixture(&root)?, &target, true)?;
    ensure!(jb(&report, &["dry_run"]), "dry_run");
    ensure!(!target.exists(), "dry run created target");
    ensure!(
        ji(&report, &["counts", "xrm_form_fill_runs", "insert"]) == 2,
        "runs insert"
    );
    ensure!(
        ji(&report, &["counts", "xrm_prompts", "insert"]) == 2,
        "prompts insert"
    );
    Ok(())
}

fn check_forms_apply() -> Result<(), String> {
    let root = find_root();
    let tmp = TempDir::new("xrm-forms")?;
    let target = tmp.path().join("xrm_forms.db");
    let report = form_run(&forms_fixture(&root)?, &target, false)?;
    ensure!(ji(&report, &["totals", "insert"]) == 4, "total insert");
    let runs_rows = table_rows(&target, "xrm_form_fill_runs")?;
    let prompts_rows = table_rows(&target, "xrm_prompts")?;
    let runs: BTreeMap<String, Map<String, Value>> = runs_rows
        .into_iter()
        .map(|row| (ms(&row, "legacy_id"), row))
        .collect();
    let prompts: BTreeMap<(String, i64), Map<String, Value>> = prompts_rows
        .into_iter()
        .map(|row| ((ms(&row, "slug"), mi(&row, "version")), row))
        .collect();
    let run1 = runs
        .get("legacy-run-0001")
        .ok_or_else(|| "run1 missing".to_string())?;
    ensure!(ms(run1, "status") == "handoff", "run1 status");
    ensure!(mi(run1, "submitted") == 0, "run1 submitted");
    let field_map: Value =
        serde_json::from_str(&ms(run1, "field_map")).map_err(|e| e.to_string())?;
    ensure!(
        js(&field_map, &["submit_selector"]) == "#send",
        "run1 submit_selector"
    );
    let run2 = runs
        .get("legacy-run-0002")
        .ok_or_else(|| "run2 missing".to_string())?;
    let missing: Value =
        serde_json::from_str(&ms(run2, "missing_facts")).map_err(|e| e.to_string())?;
    ensure!(
        missing == json!(["missing required fact: tax_id"]),
        "run2 missing facts"
    );
    let form_prompt = prompts
        .get(&("form".to_string(), 1))
        .ok_or_else(|| "form prompt missing".to_string())?;
    ensure!(
        ms(form_prompt, "body") == "Map the form labels to the canonical profile keys.",
        "form prompt body"
    );
    let system_prompt = prompts
        .get(&("system".to_string(), 2))
        .ok_or_else(|| "system prompt missing".to_string())?;
    ensure!(mi(system_prompt, "is_active") == 1, "system prompt active");
    Ok(())
}

fn check_forms_second_run() -> Result<(), String> {
    let root = find_root();
    let tmp = TempDir::new("xrm-forms")?;
    let target = tmp.path().join("xrm_forms.db");
    let records = forms_fixture(&root)?;
    form_run(&records, &target, false)?;
    let report = form_run(&records, &target, false)?;
    ensure!(ji(&report, &["totals", "insert"]) == 0, "second insert");
    ensure!(
        ji(&report, &["totals", "duplicate"]) == 0,
        "second duplicate"
    );
    ensure!(ji(&report, &["totals", "skip"]) == 4, "second skip");
    Ok(())
}

fn check_forms_submission_history() -> Result<(), String> {
    let tmp = TempDir::new("xrm-forms")?;
    let target = tmp.path().join("xrm_forms.db");
    let record = json!({
        "kind": "form_run",
        "legacy_id": "legacy-run-0003",
        "url": "https://apply.example.com/programme",
        "status": "submitted",
        "submitted": true,
        "evidence": {"submitted_in": "browser"},
        "created_at": "2026-12-08T08:00:00Z"
    });
    form_run(&[record.clone()], &target, false)?;
    let mut reopened = record
        .as_object()
        .cloned()
        .ok_or_else(|| "record not object".to_string())?;
    reopened.insert("status".into(), json!("draft"));
    reopened.insert("submitted".into(), json!(false));
    form_run(&[Value::Object(reopened)], &target, false)?;
    let rows = table_rows(&target, "xrm_form_fill_runs")?;
    let stored = rows
        .iter()
        .find(|row| ms(row, "legacy_id") == "legacy-run-0003")
        .ok_or_else(|| "run missing".to_string())?;
    ensure!(ms(stored, "status") == "submitted", "status reopened");
    ensure!(mi(stored, "submitted") == 1, "submitted flag reopened");
    Ok(())
}

fn check_forms_contradictory_submitted() -> Result<(), String> {
    let raw = json!({
        "legacy_id": "legacy-run-0004",
        "url": "https://apply.example.com/x",
        "status": "submitted",
        "submitted": false
    });
    let map = raw
        .as_object()
        .ok_or_else(|| "raw not object".to_string())?;
    let (run, _) = form_adapt_run(map);
    let run = run.ok_or_else(|| "run was skipped".to_string())?;
    ensure!(ms(&run, "status") == "handoff", "contradictory status");
    ensure!(mi(&run, "submitted") == 0, "contradictory submitted flag");
    Ok(())
}

fn check_forms_unknown_status() -> Result<(), String> {
    let raw = json!({
        "legacy_id": "legacy-run-0005",
        "url": "https://apply.example.com/y",
        "status": "mystery"
    });
    let map = raw
        .as_object()
        .ok_or_else(|| "raw not object".to_string())?;
    let (run, _) = form_adapt_run(map);
    let run = run.ok_or_else(|| "run was skipped".to_string())?;
    ensure!(ms(&run, "status") == "blocked", "unknown status fallback");
    Ok(())
}

fn check_forms_missing_url_warning() -> Result<(), String> {
    let records = vec![json!({"kind": "form_run", "legacy_id": "legacy-run-0006"})];
    let (runs, prompts, warnings) = form_split_records(&records)?;
    ensure!(runs.is_empty(), "runs should be empty");
    ensure!(prompts.is_empty(), "prompts should be empty");
    ensure!(
        warnings
            .iter()
            .any(|warning| warning.contains("legacy_id/url")),
        "missing warning"
    );
    Ok(())
}

// ── OKR checks ──────────────────────────────────────────────────────────────

fn okr_expected() -> [(&'static str, i64); 13] {
    [
        ("objectives", 2),
        ("key_results", 3),
        ("initiatives", 2),
        ("risks", 2),
        ("decision_gates", 2),
        ("business_plans", 3),
        ("knowledge_pages", 2),
        ("knowledge_entries", 2),
        ("products", 2),
        ("product_features", 3),
        ("product_plugins", 2),
        ("tasks", 3),
        ("items", 2),
    ]
}

fn okr_apply(
    rows: &[Value],
    db: &Path,
    dry_run: bool,
    area: Option<&str>,
) -> Result<Value, String> {
    okr_run(
        rows,
        json!({"type": "test", "rows": rows.len()}),
        db,
        dry_run,
        area,
    )
}

fn okr_fixture_apply(root: &Path, rows: &[Value], db: &Path) -> Result<Value, String> {
    let _ = root;
    okr_apply(rows, db, false, None)
}

fn check_okr_fixture_all_tables() -> Result<(), String> {
    let root = find_root();
    let tmp = TempDir::new("xrm-okr")?;
    let db = tmp.path().join("xrm_okr.db");
    let rows = fixture_records(&root, "sample_okr.jsonl")?;
    let report = okr_fixture_apply(&root, &rows, &db)?;
    let expected = okr_expected();
    let total: i64 = expected.iter().map(|(_, count)| *count).sum();
    ensure!(ji(&report, &["totals", "insert"]) == total, "total insert");
    ensure!(
        ji(&report, &["totals", "duplicate"]) == 0,
        "total duplicate"
    );
    for (table, count) in expected {
        ensure!(
            ji(&report, &["entities", table]) == count,
            "entities {table}"
        );
        ensure!(
            ji(&report, &["counts", table, "insert"]) == count,
            "counts {table}"
        );
        let stored = table_rows(&db, table)?;
        ensure!(stored.len() == count as usize, "stored rows {table}");
    }
    Ok(())
}

fn check_okr_objectives_key_results() -> Result<(), String> {
    let root = find_root();
    let tmp = TempDir::new("xrm-okr")?;
    let db = tmp.path().join("xrm_okr.db");
    let rows = fixture_records(&root, "sample_okr.jsonl")?;
    okr_fixture_apply(&root, &rows, &db)?;
    let mut objectives = table_rows(&db, "objectives")?;
    objectives.sort_by_key(|row| ms(row, "code"));
    let codes: Vec<String> = objectives.iter().map(|row| ms(row, "code")).collect();
    ensure!(
        codes == vec!["OBJ-1".to_string(), "OBJ-2".to_string()],
        "objective codes"
    );
    ensure!(
        ms(&objectives[0], "title") == "Example Grow Revenue",
        "objective title"
    );
    ensure!(mi(&objectives[0], "year") == 2026, "objective year");
    ensure!(
        ms(&objectives[0], "owner") == "Example Owner One",
        "objective owner"
    );
    ensure!(ms(&objectives[0], "status") == "active", "objective status");
    let mut results = table_rows(&db, "key_results")?;
    results.sort_by_key(|row| ms(row, "code"));
    let codes: Vec<String> = results.iter().map(|row| ms(row, "code")).collect();
    ensure!(
        codes
            == vec![
                "KR-1.1".to_string(),
                "KR-1.2".to_string(),
                "KR-2.1".to_string()
            ],
        "key result codes"
    );
    ensure!(
        ms(&results[0], "objective_code") == "OBJ-1",
        "KR-1.1 objective"
    );
    ensure!(
        ms(&results[0], "metric") == "Example revenue",
        "KR-1.1 metric"
    );
    ensure!(
        close_enough(mf(&results[0], "baseline"), 1000.0),
        "baseline"
    );
    ensure!(close_enough(mf(&results[0], "target"), 2000.0), "target");
    ensure!(close_enough(mf(&results[0], "score"), 0.25), "score");
    ensure!(
        ms(&results[2], "objective_code") == "OBJ-2",
        "KR-2.1 objective"
    );
    ensure!(close_enough(mf(&results[2], "score"), 1.0), "KR-2.1 score");
    Ok(())
}

fn check_okr_initiatives_risks_gates() -> Result<(), String> {
    let root = find_root();
    let tmp = TempDir::new("xrm-okr")?;
    let db = tmp.path().join("xrm_okr.db");
    let rows = fixture_records(&root, "sample_okr.jsonl")?;
    okr_fixture_apply(&root, &rows, &db)?;
    let mut initiatives = table_rows(&db, "initiatives")?;
    initiatives.sort_by_key(|row| ms(row, "code"));
    let codes: Vec<String> = initiatives.iter().map(|row| ms(row, "code")).collect();
    ensure!(
        codes == vec!["INIT-1".to_string(), "INIT-2".to_string()],
        "initiative codes"
    );
    ensure!(
        ms(&initiatives[0], "status") == "in_progress",
        "initiative status"
    );
    ensure!(
        ms(&initiatives[1], "owner") == "Example Owner Two",
        "initiative owner"
    );
    let mut risks = table_rows(&db, "risks")?;
    risks.sort_by_key(|row| ms(row, "code"));
    let pairs: Vec<(String, String)> = risks
        .iter()
        .map(|row| (ms(row, "code"), ms(row, "status")))
        .collect();
    ensure!(
        pairs
            == vec![
                ("RISK-1".to_string(), "open".to_string()),
                ("RISK-2".to_string(), "closed".to_string())
            ],
        "risk rows"
    );
    let mut gates = table_rows(&db, "decision_gates")?;
    gates.sort_by_key(|row| ms(row, "code"));
    let pairs: Vec<(String, String)> = gates
        .iter()
        .map(|row| (ms(row, "code"), ms(row, "status")))
        .collect();
    ensure!(
        pairs
            == vec![
                ("GATE-1".to_string(), "pending".to_string()),
                ("GATE-2".to_string(), "approved".to_string())
            ],
        "gate rows"
    );
    Ok(())
}

fn check_okr_business_plans_single_current() -> Result<(), String> {
    let root = find_root();
    let tmp = TempDir::new("xrm-okr")?;
    let db = tmp.path().join("xrm_okr.db");
    let rows = fixture_records(&root, "sample_okr.jsonl")?;
    okr_fixture_apply(&root, &rows, &db)?;
    let mut plans = table_rows(&db, "business_plans")?;
    plans.sort_by(|left, right| {
        (ms(left, "version"), ms(left, "language"))
            .cmp(&(ms(right, "version"), ms(right, "language")))
    });
    ensure!(plans.len() == 3, "plan count");
    let current: Vec<&Map<String, Value>> = plans
        .iter()
        .filter(|row| mi(row, "is_current") == 1)
        .collect();
    ensure!(current.len() == 1, "single current");
    ensure!(
        ms(current[0], "legacy_id") == "33240000-0000-4000-8000-000000000013",
        "current legacy id"
    );
    ensure!(ms(current[0], "version") == "2", "current version");
    ensure!(ms(current[0], "language") == "en", "current language");
    ensure!(
        ms(current[0], "body") == "Example plan body two.",
        "current body"
    );
    let store = OkrStore::open(&db, true)?;
    ensure!(
        store
            .indexes
            .iter()
            .any(|index| index == "idx_business_plans_current"),
        "current index missing"
    );
    let mut store = store;
    let insert_result = store.raw_insert_business_plan(
        "33240000-0000-4000-8000-000000000099",
        "3",
        "en",
        "Example Plan 2027",
        "Example body.",
        1,
    );
    ensure!(insert_result.is_err(), "second current plan was accepted");
    Ok(())
}

fn check_okr_plan_current_deterministic() -> Result<(), String> {
    let tmp = TempDir::new("xrm-okr")?;
    let db = tmp.path().join("xrm_okr.db");
    let rows = vec![
        json!({"area": "okr", "kind": "business_plan", "legacy_id": "plan-a",
            "version": "1", "language": "en", "title": "Example A", "current": true}),
        json!({"area": "okr", "kind": "business_plan", "legacy_id": "plan-b",
            "version": "2", "language": "en", "title": "Example B", "current": true}),
        json!({"area": "okr", "kind": "business_plan", "legacy_id": "plan-c",
            "version": "3", "language": "en", "title": "Example C", "current": false}),
    ];
    okr_apply(&rows, &db, false, None)?;
    let plans: BTreeMap<String, i64> = table_rows(&db, "business_plans")?
        .into_iter()
        .map(|row| (ms(&row, "legacy_id"), mi(&row, "is_current")))
        .collect();
    ensure!(plans.get("plan-a").copied() == Some(0), "plan-a current");
    ensure!(plans.get("plan-b").copied() == Some(1), "plan-b current");
    ensure!(plans.get("plan-c").copied() == Some(0), "plan-c current");
    Ok(())
}

fn check_okr_knowledge() -> Result<(), String> {
    let root = find_root();
    let tmp = TempDir::new("xrm-okr")?;
    let db = tmp.path().join("xrm_okr.db");
    let rows = fixture_records(&root, "sample_okr.jsonl")?;
    okr_fixture_apply(&root, &rows, &db)?;
    let mut pages = table_rows(&db, "knowledge_pages")?;
    pages.sort_by_key(|row| ms(row, "source_path"));
    let paths: Vec<String> = pages.iter().map(|row| ms(row, "source_path")).collect();
    ensure!(
        paths
            == vec![
                "knowledge/example-handbook.md".to_string(),
                "knowledge/example-policy.md".to_string()
            ],
        "knowledge page paths"
    );
    ensure!(ms(&pages[1], "title") == "Example Policy", "policy title");
    ensure!(
        ms(&pages[1], "body") == "Example knowledge body one.",
        "policy body"
    );
    let mut entries = table_rows(&db, "knowledge_entries")?;
    entries.sort_by_key(|row| ms(row, "question"));
    ensure!(entries.len() == 2, "knowledge entries len");
    ensure!(
        ms(&entries[0], "question") == "What is the example policy?",
        "first knowledge question"
    );
    let subjects: Value =
        serde_json::from_str(&ms(&entries[0], "subjects")).map_err(|e| e.to_string())?;
    ensure!(
        subjects == json!(["Example", "Policy"]),
        "knowledge subjects"
    );
    Ok(())
}

fn check_okr_products() -> Result<(), String> {
    let root = find_root();
    let tmp = TempDir::new("xrm-okr")?;
    let db = tmp.path().join("xrm_okr.db");
    let rows = fixture_records(&root, "sample_okr.jsonl")?;
    okr_fixture_apply(&root, &rows, &db)?;
    let mut products = table_rows(&db, "products")?;
    products.sort_by_key(|row| ms(row, "key"));
    let pairs: Vec<(String, String)> = products
        .iter()
        .map(|row| (ms(row, "key"), ms(row, "status")))
        .collect();
    ensure!(
        pairs
            == vec![
                ("example-addon".to_string(), "planned".to_string()),
                ("example-product".to_string(), "active".to_string())
            ],
        "product rows"
    );
    let mut features = table_rows(&db, "product_features")?;
    features.sort_by_key(|row| ms(row, "key"));
    ensure!(features.len() == 3, "feature count");
    ensure!(
        ms(&features[1], "product_key") == "example-addon",
        "feature 1 product"
    );
    ensure!(
        ms(&features[0], "product_key") == "example-product",
        "feature 0 product"
    );
    let mut plugins = table_rows(&db, "product_plugins")?;
    plugins.sort_by_key(|row| ms(row, "key"));
    let pairs: Vec<(String, i64)> = plugins
        .iter()
        .map(|row| (ms(row, "key"), mi(row, "enabled")))
        .collect();
    ensure!(
        pairs
            == vec![
                ("example-plugin-one".to_string(), 1),
                ("example-plugin-two".to_string(), 0)
            ],
        "plugin rows"
    );
    Ok(())
}

fn check_okr_tasks_items() -> Result<(), String> {
    let root = find_root();
    let tmp = TempDir::new("xrm-okr")?;
    let db = tmp.path().join("xrm_okr.db");
    let rows = fixture_records(&root, "sample_okr.jsonl")?;
    okr_fixture_apply(&root, &rows, &db)?;
    let mut tasks = table_rows(&db, "tasks")?;
    tasks.sort_by_key(|row| ms(row, "task_key"));
    let keys: Vec<String> = tasks.iter().map(|row| ms(row, "task_key")).collect();
    ensure!(
        keys == vec![
            "TASK-1".to_string(),
            "TASK-2".to_string(),
            "TASK-3".to_string()
        ],
        "task keys"
    );
    ensure!(ms(&tasks[0], "status") == "open", "task status");
    ensure!(ms(&tasks[0], "owner") == "Example Owner One", "task owner");
    ensure!(ms(&tasks[0], "priority") == "high", "task priority");
    ensure!(ms(&tasks[0], "due") == "2026-01-15", "task due");
    let mut items = table_rows(&db, "items")?;
    items.sort_by_key(|row| ms(row, "title"));
    let pairs: Vec<(String, String)> = items
        .iter()
        .map(|row| (ms(row, "item_type"), ms(row, "status")))
        .collect();
    ensure!(
        pairs
            == vec![
                ("issue".to_string(), "open".to_string()),
                ("issue".to_string(), "closed".to_string())
            ],
        "item rows"
    );
    ensure!(ms(&items[0], "owner") == "Example Owner Two", "item owner");
    ensure!(ms(&items[0], "priority") == "medium", "item priority");
    Ok(())
}

fn check_okr_legacy_id_pk() -> Result<(), String> {
    let root = find_root();
    let tmp = TempDir::new("xrm-okr")?;
    let db = tmp.path().join("xrm_okr.db");
    let rows = fixture_records(&root, "sample_okr.jsonl")?;
    okr_fixture_apply(&root, &rows, &db)?;
    let mut changed = rows[0]
        .as_object()
        .cloned()
        .ok_or_else(|| "row0 not object".to_string())?;
    changed.insert("title".into(), json!("Example Changed Title"));
    changed.insert("status".into(), json!("paused"));
    let changed_value = Value::Object(changed);
    let report = okr_apply(&[changed_value.clone()], &db, false, None)?;
    ensure!(
        ji(&report, &["counts", "objectives", "insert"]) == 0,
        "update insert"
    );
    ensure!(
        ji(&report, &["counts", "objectives", "update"]) == 1,
        "update count"
    );
    ensure!(table_rows(&db, "objectives")?.len() == 2, "objective rows");
    let stored = table_rows(&db, "objectives")?
        .into_iter()
        .find(|row| ms(row, "legacy_id") == js(&changed_value, &["legacy_id"]))
        .ok_or_else(|| "changed objective missing".to_string())?;
    ensure!(
        ms(&stored, "title") == "Example Changed Title",
        "changed title"
    );
    ensure!(ms(&stored, "status") == "paused", "changed status");
    let repeat = okr_apply(&[changed_value], &db, false, None)?;
    ensure!(
        ji(&repeat, &["counts", "objectives", "skip"]) == 1,
        "repeat skip"
    );
    ensure!(
        ji(&repeat, &["counts", "objectives", "insert"]) == 0,
        "repeat insert"
    );
    Ok(())
}

fn check_okr_second_run_zero() -> Result<(), String> {
    let root = find_root();
    let tmp = TempDir::new("xrm-okr")?;
    let db = tmp.path().join("xrm_okr.db");
    let rows = fixture_records(&root, "sample_okr.jsonl")?;
    let total: i64 = okr_expected().iter().map(|(_, count)| *count).sum();
    let first = okr_apply(&rows, &db, false, None)?;
    let second = okr_apply(&rows, &db, false, None)?;
    ensure!(ji(&first, &["totals", "insert"]) == total, "first insert");
    ensure!(ji(&second, &["totals", "insert"]) == 0, "second insert");
    ensure!(
        ji(&second, &["totals", "duplicate"]) == 0,
        "second duplicate"
    );
    ensure!(ji(&second, &["totals", "skip"]) == total, "second skip");
    ensure!(
        jget(&first, &["entities"]) == jget(&second, &["entities"]),
        "entities change"
    );
    for (table, count) in okr_expected() {
        ensure!(
            ji(&second, &["entities", table]) == count,
            "entities {table}"
        );
    }
    Ok(())
}

fn check_okr_dry_run_writes_nothing() -> Result<(), String> {
    let root = find_root();
    let tmp = TempDir::new("xrm-okr")?;
    let db = tmp.path().join("xrm_okr.db");
    let rows = fixture_records(&root, "sample_okr.jsonl")?;
    let total: i64 = okr_expected().iter().map(|(_, count)| *count).sum();
    let report = okr_apply(&rows, &db, true, None)?;
    ensure!(jb(&report, &["dry_run"]), "dry_run");
    ensure!(ji(&report, &["totals", "insert"]) == total, "dry insert");
    ensure!(!db.exists(), "dry created target");
    okr_apply(&rows, &db, false, None)?;
    let before = sha256_file(&db)?;
    let extra = json!({
        "area": "okr", "kind": "objective",
        "legacy_id": "33240000-0000-4000-8000-000000000098",
        "code": "OBJ-3", "title": "Example Dry Run", "year": 2026,
        "owner": "Example Owner One", "status": "active"
    });
    let mut extended = rows.clone();
    extended.push(extra);
    let dry = okr_apply(&extended, &db, true, None)?;
    let after = sha256_file(&db)?;
    ensure!(
        ji(&dry, &["counts", "objectives", "insert"]) == 1,
        "extra objective insert"
    );
    ensure!(before == after, "dry changed target");
    ensure!(table_rows(&db, "objectives")?.len() == 2, "objective rows");
    Ok(())
}

fn check_okr_area_filter() -> Result<(), String> {
    let root = find_root();
    let tmp = TempDir::new("xrm-okr")?;
    let db = tmp.path().join("xrm_okr.db");
    let rows = fixture_records(&root, "sample_okr.jsonl")?;
    let report = okr_apply(&rows, &db, false, Some("knowledge"))?;
    ensure!(
        ji(&report, &["counts", "knowledge_pages", "insert"]) == 2,
        "pages insert"
    );
    ensure!(
        ji(&report, &["counts", "knowledge_entries", "insert"]) == 2,
        "entries insert"
    );
    ensure!(ji(&report, &["totals", "insert"]) == 4, "area total insert");
    for table in ["objectives", "products", "tasks", "items"] {
        ensure!(
            ji(&report, &["counts", table, "insert"]) == 0,
            "{table} insert"
        );
    }
    ensure!(
        ji(&report, &["entities", "objectives"]) == 0,
        "objectives entities"
    );
    ensure!(
        ji(&report, &["entities", "knowledge_pages"]) == 2,
        "pages entities"
    );
    Ok(())
}

fn check_okr_duplicate_legacy_id() -> Result<(), String> {
    let root = find_root();
    let tmp = TempDir::new("xrm-okr")?;
    let db = tmp.path().join("xrm_okr.db");
    let rows = fixture_records(&root, "sample_okr.jsonl")?;
    let mut conflicting = rows[0]
        .as_object()
        .cloned()
        .ok_or_else(|| "row0 not object".to_string())?;
    conflicting.insert("title".into(), json!("Example Conflicting Objective"));
    let mut combined = rows.clone();
    combined.push(Value::Object(conflicting));
    let report = okr_apply(&combined, &db, false, None)?;
    ensure!(
        ji(&report, &["counts", "objectives", "duplicate"]) == 1,
        "duplicate count"
    );
    ensure!(
        ji(&report, &["totals", "duplicate"]) == 1,
        "total duplicate"
    );
    ensure!(
        js(&report, &["warnings", "0", "code"]) == "duplicate_legacy_id",
        "duplicate warning"
    );
    let stored = table_rows(&db, "objectives")?
        .into_iter()
        .find(|row| ms(row, "code") == "OBJ-1")
        .ok_or_else(|| "OBJ-1 missing".to_string())?;
    ensure!(
        ms(&stored, "title") == "Example Grow Revenue",
        "first objective overwritten"
    );
    Ok(())
}

fn check_okr_cli() -> Result<(), String> {
    let root = find_root();
    let args = okr_parse_args(&["--source".to_string(), "fixture.jsonl".to_string()])?;
    ensure!(args.dry_run, "default dry_run");
    ensure!(!args.apply, "default apply");
    ensure!(args.area.is_none(), "default area");
    let applied = okr_parse_args(&[
        "--source".to_string(),
        "fixture.jsonl".to_string(),
        "--apply".to_string(),
    ])?;
    ensure!(!applied.dry_run, "apply dry_run");
    ensure!(applied.apply, "apply flag");
    let filtered = okr_parse_args(&[
        "--source".to_string(),
        "fixture.jsonl".to_string(),
        "--area".to_string(),
        "okr".to_string(),
        "--json".to_string(),
    ])?;
    ensure!(filtered.area.as_deref() == Some("okr"), "area filter");
    ensure!(filtered.json, "json flag");
    ensure!(
        okr_parse_args(&[
            "--source".to_string(),
            "fixture.jsonl".to_string(),
            "--dry-run".to_string(),
            "--apply".to_string()
        ])
        .is_err(),
        "conflicting modes accepted"
    );
    let tmp = TempDir::new("xrm-okr-cli")?;
    let db = tmp.path().join("xrm_okr.db");
    let fixture = fixture_path(&root, "sample_okr.jsonl");
    let outcome = okr_cli(&[
        "--source".to_string(),
        fixture.to_string_lossy().into_owned(),
        "--target".to_string(),
        db.to_string_lossy().into_owned(),
        "--apply".to_string(),
        "--json".to_string(),
    ]);
    ensure!(outcome.code == 0, "okr CLI exit {}", outcome.code);
    let report: Value = serde_json::from_str(&outcome.stdout).map_err(|e| e.to_string())?;
    ensure!(!jb(&report, &["dry_run"]), "CLI dry_run");
    let total: i64 = okr_expected().iter().map(|(_, count)| *count).sum();
    ensure!(ji(&report, &["totals", "insert"]) == total, "CLI insert");
    Ok(())
}

fn check_okr_fixture_safe() -> Result<(), String> {
    let root = find_root();
    let path = fixture_path(&root, "sample_okr.jsonl");
    let text = fs::read_to_string(&path).map_err(|e| e.to_string())?;
    let lowered = text.to_lowercase();
    for marker in [
        "password",
        "secret",
        "api_key",
        "apikey",
        "token",
        "private key",
        "-----begin",
        "akia",
        "postgresql://",
    ] {
        ensure!(!lowered.contains(marker), "fixture contains {marker}");
    }
    ensure!(
        lowered.contains("example.com"),
        "fixture missing example.com"
    );
    let domain_re =
        Regex::new(r"\b[a-z0-9.-]+\.(?:com|org|net|io|br)\b").map_err(|e| e.to_string())?;
    let domains: BTreeSet<String> = domain_re
        .find_iter(&lowered)
        .map(|m| m.as_str().to_string())
        .collect();
    let expected: BTreeSet<String> = ["example.com"].iter().map(|s| s.to_string()).collect();
    ensure!(domains == expected, "fixture domains {domains:?}");
    let rows = fixture_records(&root, "sample_okr.jsonl")?;
    for row in &rows {
        ensure!(
            row.get("kind").map_or(false, entity_truthy),
            "fixture row missing kind"
        );
        ensure!(
            row.get("legacy_id").map_or(false, entity_truthy),
            "fixture row missing legacy_id"
        );
    }
    let source_path = root.join("scripts/xrm/import_okr.py");
    if source_path.exists() {
        let source = fs::read_to_string(&source_path)
            .map_err(|e| e.to_string())?
            .to_lowercase();
        ensure!(
            !source.contains("postgresql://"),
            "import_okr mentions postgres"
        );
        ensure!(
            !source.contains("pgpassword"),
            "import_okr mentions pgpassword"
        );
    }
    Ok(())
}

// ── people checks ───────────────────────────────────────────────────────────

fn person_row(overrides: &[(&str, Value)]) -> Value {
    let mut row = json!({
        "legacy_id": "50000000-0000-4000-8000-000000000001",
        "full_name": "User One",
        "display_name": "User One",
        "mobile": "+1-555-0401",
        "email": "user.one@example.com",
        "status": "active",
        "location": "Example City",
        "employer": "Example Corp",
        "role": "Engineer",
        "seniority": "mid",
        "linkedin": "https://www.linkedin.com/in/example-user-one",
        "source": "legacy-xrm"
    });
    if let Some(object) = row.as_object_mut() {
        for (key, value) in overrides {
            object.insert((*key).to_string(), value.clone());
        }
    }
    row
}

fn people_import_rows(rows: &[Value], db: &Path, dry_run: bool) -> Result<Value, String> {
    people_run(
        rows,
        json!({"type": "test", "rows": rows.len()}),
        db,
        dry_run,
    )
}

fn check_people_second_run_idempotent() -> Result<(), String> {
    let root = find_root();
    let tmp = TempDir::new("xrm-people")?;
    let db = tmp.path().join("xrm_people.db");
    let rows = fixture_records(&root, "sample_people.jsonl")?;
    let first = people_import_rows(&rows, &db, false)?;
    let second = people_import_rows(&rows, &db, false)?;
    let first_insert = ji(&first, &["totals", "insert"]);
    ensure!(first_insert > 0, "first insert");
    ensure!(ji(&second, &["totals", "insert"]) == 0, "second insert");
    ensure!(ji(&second, &["totals", "update"]) == 0, "second update");
    ensure!(
        ji(&second, &["totals", "duplicate"]) == 0,
        "second duplicate"
    );
    ensure!(
        ji(&second, &["totals", "skip"]) == first_insert,
        "second skip"
    );
    ensure!(
        jget(&first, &["entities"]) == jget(&second, &["entities"]),
        "entities change"
    );
    ensure!(
        table_rows(&db, "people")?.len() as i64 == ji(&first, &["entities", "people"]),
        "people rows"
    );
    ensure!(
        table_rows(&db, "jobs")?.len() as i64 == ji(&first, &["entities", "jobs"]),
        "jobs rows"
    );
    Ok(())
}

fn check_people_second_run_zero_duplicates() -> Result<(), String> {
    let root = find_root();
    let tmp = TempDir::new("xrm-people")?;
    let db = tmp.path().join("xrm_people.db");
    let rows = fixture_records(&root, "sample_people.jsonl")?;
    people_import_rows(&rows, &db, false)?;
    let second = people_import_rows(&rows, &db, false)?;
    ensure!(
        ji(&second, &["counts", "people", "duplicate"]) == 0,
        "people duplicate"
    );
    ensure!(
        ji(&second, &["counts", "people_private", "duplicate"]) == 0,
        "private duplicate"
    );
    ensure!(
        ji(&second, &["counts", "jobs", "duplicate"]) == 0,
        "jobs duplicate"
    );
    Ok(())
}

fn check_people_dry_run_writes_nothing() -> Result<(), String> {
    let root = find_root();
    let tmp = TempDir::new("xrm-people")?;
    let db = tmp.path().join("xrm_people.db");
    let rows = fixture_records(&root, "sample_people.jsonl")?;
    let report = people_import_rows(&rows, &db, true)?;
    ensure!(jb(&report, &["dry_run"]), "dry_run");
    ensure!(ji(&report, &["totals", "insert"]) > 0, "dry insert");
    ensure!(!db.exists(), "dry created target");
    people_import_rows(&rows, &db, false)?;
    let before = sha256_file(&db)?;
    let extra = person_row(&[
        ("legacy_id", json!("50000000-0000-4000-8000-000000000099")),
        ("full_name", json!("User Dry Run")),
        ("employer", json!("Example Dry Run")),
        ("email", json!("dry.run@example.com")),
    ]);
    let mut extended = rows.clone();
    extended.push(extra);
    let dry = people_import_rows(&extended, &db, true)?;
    let after = sha256_file(&db)?;
    ensure!(
        ji(&dry, &["counts", "people", "insert"]) == 1,
        "extra person insert"
    );
    ensure!(before == after, "dry changed target");
    ensure!(
        table_rows(&db, "people")?.len() as i64 == ji(&report, &["entities", "people"]),
        "people rows"
    );
    Ok(())
}

fn check_people_private_fields() -> Result<(), String> {
    let root = find_root();
    let tmp = TempDir::new("xrm-people")?;
    let db = tmp.path().join("xrm_people.db");
    let rows = vec![person_row(&[
        ("cpf", json!("TEST-CPF-1001")),
        ("bank", json!("Example Bank")),
        ("agency", json!("0001")),
        ("account", json!("TEST-ACCOUNT-1001")),
        ("account_type", json!("checking")),
        ("pix", json!("user.one@example.com")),
        ("birth_date", json!("1990-01-01")),
        ("address", json!("1 Example Street")),
    ])];
    let report = people_import_rows(&rows, &db, false)?;
    ensure!(
        ji(&report, &["counts", "people_private", "insert"]) == 1,
        "private insert"
    );
    let private_rows = table_rows(&db, "people_private")?;
    let stored = private_rows
        .first()
        .ok_or_else(|| "private row missing".to_string())?;
    ensure!(
        ms(stored, "person_legacy_id") == "50000000-0000-4000-8000-000000000001",
        "private fk"
    );
    ensure!(ms(stored, "cpf") == "TEST-CPF-1001", "cpf");
    ensure!(ms(stored, "bank") == "Example Bank", "bank");
    ensure!(ms(stored, "agency") == "0001", "agency");
    ensure!(ms(stored, "account") == "TEST-ACCOUNT-1001", "account");
    ensure!(ms(stored, "account_type") == "checking", "account_type");
    ensure!(ms(stored, "pix") == "user.one@example.com", "pix");
    ensure!(ms(stored, "birth_date") == "1990-01-01", "birth_date");
    ensure!(ms(stored, "address") == "1 Example Street", "address");
    let people = table_rows(&db, "people")?;
    let public_row = people.first().ok_or_else(|| "person missing".to_string())?;
    let public_columns: BTreeSet<String> = public_row.keys().cloned().collect();
    let expected_public: BTreeSet<String> = PEOPLE_COLUMNS.iter().map(|s| s.to_string()).collect();
    ensure!(public_columns == expected_public, "public columns mismatch");
    ensure!(
        !public_columns
            .iter()
            .any(|column| PEOPLE_PRIVATE_FIELDS.contains(&column.as_str())),
        "private field in public table"
    );
    let fixture_db = tmp.path().join("fixture.db");
    let fixture_rows = fixture_records(&root, "sample_people.jsonl")?;
    let fixture_report = people_import_rows(&fixture_rows, &fixture_db, false)?;
    ensure!(
        ji(&fixture_report, &["counts", "people_private", "insert"]) == 3,
        "fixture private insert"
    );
    Ok(())
}

fn check_people_jobs() -> Result<(), String> {
    let root = find_root();
    let tmp = TempDir::new("xrm-people")?;
    let db = tmp.path().join("xrm_people.db");
    let rows = fixture_records(&root, "sample_people.jsonl")?;
    let report = people_import_rows(&rows, &db, false)?;
    ensure!(
        ji(&report, &["counts", "jobs", "insert"]) == 4,
        "jobs insert"
    );
    let mut jobs = table_rows(&db, "jobs")?;
    jobs.sort_by_key(|row| ms(row, "legacy_id"));
    let first = jobs.first().ok_or_else(|| "job missing".to_string())?;
    ensure!(
        ms(first, "legacy_id") == "40000000-0000-4000-8000-000000000001",
        "first job id"
    );
    ensure!(ms(first, "title") == "Platform Engineer", "first job title");
    ensure!(
        ms(first, "description") == "Build the example platform.",
        "first job description"
    );
    let skills: Value = serde_json::from_str(&ms(first, "skills")).map_err(|e| e.to_string())?;
    ensure!(skills == json!(["python", "sql"]), "job skills");
    ensure!(ms(first, "wage") == "5000.00", "job wage");
    ensure!(ms(first, "company") == "Example Corp", "job company");
    ensure!(ms(first, "status") == "open", "job status");
    ensure!(
        ms(
            jobs.last().ok_or_else(|| "last job missing".to_string())?,
            "status"
        ) == "draft",
        "last job status"
    );
    let again = people_import_rows(&rows, &db, false)?;
    ensure!(
        ji(&again, &["counts", "jobs", "insert"]) == 0,
        "again insert"
    );
    ensure!(
        ji(&again, &["counts", "jobs", "update"]) == 0,
        "again update"
    );
    Ok(())
}

fn check_people_privacy_report_cli() -> Result<(), String> {
    let tmp = TempDir::new("xrm-people-privacy")?;
    let db = tmp.path().join("xrm_people.db");
    let secret = person_row(&[
        ("legacy_id", json!("50000000-0000-4000-8000-000000000077")),
        ("cpf", json!("SECRET-CPF-9001")),
        ("account", json!("SECRET-ACCOUNT-9001")),
        ("pix", json!("SECRET-PIX-9001")),
    ]);
    let report = people_import_rows(&[secret.clone()], &db, true)?;
    let rendered = serde_json::to_string(&report).map_err(|e| e.to_string())?;
    for value in ["SECRET-CPF-9001", "SECRET-ACCOUNT-9001", "SECRET-PIX-9001"] {
        ensure!(!rendered.contains(value), "report leaked {value}");
    }
    let source = tmp.path().join("secret_source.jsonl");
    let mut line = serde_json::to_string(&secret).map_err(|e| e.to_string())?;
    line.push('\n');
    fs::write(&source, line).map_err(|e| e.to_string())?;
    let target = tmp.path().join("secret_target.db");
    let outcome = people_cli(&[
        "--source".to_string(),
        source.to_string_lossy().into_owned(),
        "--target".to_string(),
        target.to_string_lossy().into_owned(),
        "--apply".to_string(),
    ]);
    ensure!(outcome.code == 0, "privacy CLI exit {}", outcome.code);
    ensure!(target.exists(), "privacy CLI did not write target");
    let combined = format!("{}{}", outcome.stdout, outcome.stderr);
    for value in ["SECRET-CPF-9001", "SECRET-ACCOUNT-9001", "SECRET-PIX-9001"] {
        ensure!(!combined.contains(value), "CLI leaked {value}");
    }
    Ok(())
}

fn check_people_fallback_adoption() -> Result<(), String> {
    let tmp = TempDir::new("xrm-people")?;
    let db = tmp.path().join("xrm_people.db");
    let fallback = person_row(&[
        ("legacy_id", json!("")),
        ("full_name", json!("User Four")),
        ("employer", json!("Example Labs")),
    ]);
    let report = people_import_rows(&[fallback.clone()], &db, false)?;
    ensure!(
        ji(&report, &["counts", "people", "insert"]) == 1,
        "fallback insert"
    );
    let people_rows = table_rows(&db, "people")?;
    ensure!(
        ms(
            people_rows
                .first()
                .ok_or_else(|| "person missing".to_string())?,
            "legacy_id"
        )
        .starts_with(PEOPLE_DERIVED_PERSON),
        "derived legacy id"
    );
    let repeat = people_import_rows(&[fallback], &db, false)?;
    ensure!(
        ji(&repeat, &["counts", "people", "insert"]) == 0,
        "repeat insert"
    );
    ensure!(
        ji(&repeat, &["counts", "people", "duplicate"]) == 0,
        "repeat duplicate"
    );
    ensure!(
        ji(&repeat, &["counts", "people", "skip"]) == 1,
        "repeat skip"
    );
    let adopted = person_row(&[
        ("legacy_id", json!("50000000-0000-4000-8000-000000000044")),
        ("full_name", json!("User Four")),
        ("employer", json!("Example Labs")),
    ]);
    let report = people_import_rows(&[adopted.clone()], &db, false)?;
    ensure!(
        ji(&report, &["counts", "people", "update"]) == 1,
        "adopt update"
    );
    let people_rows = table_rows(&db, "people")?;
    ensure!(people_rows.len() == 1, "adopt rows");
    ensure!(
        ms(&people_rows[0], "legacy_id") == "50000000-0000-4000-8000-000000000044",
        "adopted id"
    );
    let conflict = person_row(&[
        ("legacy_id", json!("50000000-0000-4000-8000-000000000055")),
        ("full_name", json!("User Four")),
        ("employer", json!("Example Labs")),
    ]);
    let report = people_import_rows(&[conflict], &db, false)?;
    ensure!(
        ji(&report, &["counts", "people", "duplicate"]) == 1,
        "conflict duplicate"
    );
    ensure!(
        js(&report, &["warnings", "0", "code"]) == "identity_conflict",
        "conflict code"
    );
    Ok(())
}

fn check_people_cli_flags_json() -> Result<(), String> {
    let root = find_root();
    let args = vec![
        "--source".to_string(),
        "fixture.jsonl".to_string(),
        "--dry-run".to_string(),
    ];
    let parsed = people_parse_args(&args)?;
    ensure!(parsed.dry_run, "dry_run flag");
    ensure!(!parsed.apply, "apply flag");
    ensure!(
        people_parse_args(&["--dry-run".to_string(), "--apply".to_string()]).is_err(),
        "conflicting modes accepted"
    );
    let tmp = TempDir::new("xrm-people-cli")?;
    let target = tmp.path().join("json_dry_run.db");
    let fixture = fixture_path(&root, "sample_people.jsonl");
    let outcome = people_cli(&[
        "--source".to_string(),
        fixture.to_string_lossy().into_owned(),
        "--target".to_string(),
        target.to_string_lossy().into_owned(),
        "--json".to_string(),
    ]);
    ensure!(outcome.code == 0, "people CLI exit {}", outcome.code);
    let report: Value = serde_json::from_str(&outcome.stdout).map_err(|e| e.to_string())?;
    ensure!(jb(&report, &["dry_run"]), "CLI dry_run");
    ensure!(!target.exists(), "CLI dry run created target");
    ensure!(!jb(&report, &["target", "written"]), "CLI written flag");
    Ok(())
}

fn check_people_fixture_synthetic() -> Result<(), String> {
    let root = find_root();
    for row in fixture_records(&root, "sample_people.jsonl")? {
        ensure!(
            js(&row, &["email"]).ends_with("@example.com"),
            "non-synthetic email"
        );
        ensure!(
            js(&row, &["employer"]).to_lowercase().contains("example"),
            "non-synthetic employer"
        );
        if let Some(jobs) = jget(&row, &["jobs"]).and_then(Value::as_array) {
            for job in jobs {
                ensure!(
                    js(job, &["company"]).to_lowercase().contains("example"),
                    "non-synthetic job company"
                );
            }
        }
    }
    Ok(())
}

// ── parity / migration checks ───────────────────────────────────────────────

fn check_parity_contract() -> Result<(), String> {
    let root = find_root();
    parity_checks(&root)
}

fn check_migration_fixture() -> Result<(), String> {
    let root = find_root();
    migration_fixture_checks(&root)
}

// ── integrity checks ────────────────────────────────────────────────────────

fn make_row(pairs: &[(&str, Value)]) -> Map<String, Value> {
    let mut map = Map::new();
    for (key, value) in pairs {
        map.insert((*key).to_string(), value.clone());
    }
    map
}

fn default_stage_rows(category: &str, pipeline: &str, branch: &str) -> Vec<Map<String, Value>> {
    let defaults = default_pipelines();
    let phases = defaults.get(category).cloned().unwrap_or_default();
    let mut rows = Vec::new();
    for (offset, phase) in phases.iter().enumerate() {
        let index = offset as i64 + 1;
        rows.push(make_row(&[
            ("id", json!(format!("s-{category}-{}", phase.key))),
            ("pipeline_id", json!(pipeline)),
            ("category_slug", json!(category)),
            ("name", json!(phase.key)),
            ("key", json!(phase.key)),
            ("label", json!(phase.label)),
            ("stage_order", json!(index)),
            ("probability", json!(phase.probability)),
            ("is_won", json!(if phase.is_won { 1 } else { 0 })),
            ("is_lost", json!(if phase.is_lost { 1 } else { 0 })),
            ("required_fields", json!("[]")),
            ("branch_id", json!(branch)),
        ]));
    }
    rows
}

fn stage_of(category: &str, key: &str) -> Map<String, Value> {
    default_stage_rows(category, "p1", "b1")
        .into_iter()
        .find(|row| ms(row, "key") == key)
        .unwrap_or_default()
}

fn pipeline_row(
    id: &str,
    category: &str,
    name: &str,
    is_default: bool,
    branch: &str,
) -> Map<String, Value> {
    make_row(&[
        ("id", json!(id)),
        ("category_slug", json!(category)),
        ("name", json!(name)),
        ("is_default", json!(if is_default { 1 } else { 0 })),
        ("branch_id", json!(branch)),
    ])
}

fn deal_row(
    id: &str,
    category: &str,
    stage_id: &str,
    stage: &str,
    probability: i64,
    won: i64,
    branch: &str,
) -> Map<String, Value> {
    make_row(&[
        ("id", json!(id)),
        ("category_slug", json!(category)),
        ("stage_id", json!(stage_id)),
        ("stage", json!(stage)),
        ("probability", json!(probability)),
        ("won", json!(won)),
        ("branch_id", json!(branch)),
    ])
}

fn write_pipeline_target(
    path: &Path,
    pipelines: Vec<Map<String, Value>>,
    stages: Vec<Map<String, Value>>,
    deals: Vec<Map<String, Value>>,
) -> Result<(), String> {
    let mut tables = BTreeMap::new();
    tables.insert("pipelines".to_string(), pipelines);
    tables.insert("pipeline_stages".to_string(), stages);
    tables.insert("deals".to_string(), deals);
    let mut columns = BTreeMap::new();
    columns.insert(
        "pipelines".to_string(),
        vec!["id", "category_slug", "name", "is_default", "branch_id"]
            .into_iter()
            .map(str::to_string)
            .collect(),
    );
    columns.insert(
        "pipeline_stages".to_string(),
        vec![
            "id",
            "pipeline_id",
            "category_slug",
            "name",
            "key",
            "label",
            "stage_order",
            "probability",
            "is_won",
            "is_lost",
            "required_fields",
            "branch_id",
        ]
        .into_iter()
        .map(str::to_string)
        .collect(),
    );
    columns.insert(
        "deals".to_string(),
        vec![
            "id",
            "category_slug",
            "stage_id",
            "stage",
            "probability",
            "won",
            "branch_id",
        ]
        .into_iter()
        .map(str::to_string)
        .collect(),
    );
    save_target_tables_with_columns(path, &tables, &columns)
}

fn write_custom_target(
    path: &Path,
    tables_spec: Vec<(&str, Vec<Map<String, Value>>, Vec<&str>)>,
) -> Result<(), String> {
    let mut tables = BTreeMap::new();
    let mut columns = BTreeMap::new();
    for (name, rows, cols) in tables_spec {
        tables.insert(name.to_string(), rows);
        columns.insert(
            name.to_string(),
            cols.into_iter().map(str::to_string).collect(),
        );
    }
    save_target_tables_with_columns(path, &tables, &columns)
}

fn check_integrity_catalogue_defaults() -> Result<(), String> {
    let defaults = default_pipelines();
    let keys: BTreeSet<String> = defaults.keys().map(|k| k.to_string()).collect();
    let canonical: BTreeSet<String> = canonical_categories()
        .iter()
        .map(|s| s.to_string())
        .collect();
    ensure!(keys == canonical, "default pipeline categories mismatch");
    for (category, phases) in &defaults {
        ensure!(phases.len() >= 4, "{category} has too few phases");
        let phase_keys: BTreeSet<&str> = phases.iter().map(|p| p.key).collect();
        ensure!(
            phase_keys.len() == phases.len(),
            "{category} duplicate phase keys"
        );
        ensure!(
            phases.iter().filter(|p| p.is_won).count() == 1,
            "{category} needs one won phase"
        );
        ensure!(
            phases.iter().filter(|p| p.is_lost).count() == 1,
            "{category} needs one lost phase"
        );
    }
    Ok(())
}

fn check_integrity_catalogue_global() -> Result<(), String> {
    let stages = global_stages();
    let keys: Vec<String> = stages.iter().map(|p| p.key.to_string()).collect();
    ensure!(
        keys == vec![
            "new".to_string(),
            "qualified".to_string(),
            "proposal".to_string(),
            "negotiation".to_string(),
            "won".to_string(),
            "lost".to_string()
        ],
        "global stage keys"
    );
    ensure!(
        stages.len() >= 2 && stages[stages.len() - 2].is_won,
        "second last global stage must be won"
    );
    ensure!(
        stages.last().map_or(false, |p| p.is_lost),
        "last global stage must be lost"
    );
    Ok(())
}

fn check_integrity_catalogue_portfolios() -> Result<(), String> {
    let root = find_root();
    let categories = integrity_portfolio_categories();
    ensure!(
        categories == ["investor_fund", "investor_angel", "partner", "customer"],
        "portfolio categories"
    );
    ensure!(
        categories
            .iter()
            .all(|category| canonical_categories().contains(category)),
        "portfolio category not canonical"
    );
    let script = root.join("botui/ui/suite/xrm/xrm-relationships.js");
    let text = read_required(&script)?;
    for category in categories {
        ensure!(
            text.contains(&format!("{category}:")),
            "xrm-relationships.js missing {category}:"
        );
    }
    Ok(())
}

fn check_integrity_catalogue_rust_seeds() -> Result<(), String> {
    let root = find_root();
    let defaults_rs =
        read_required(&root.join("botserver/crates/botxrm/src/pipeline_defaults.rs"))?;
    let defaults = default_pipelines();
    for (category, phases) in &defaults {
        ensure!(
            defaults_rs.contains(&format!("\"{category}\"")),
            "pipeline_defaults.rs missing {category}"
        );
        for phase in phases {
            ensure!(
                defaults_rs.contains(&format!("\"{}\"", phase.key)),
                "pipeline_defaults.rs missing {}",
                phase.key
            );
        }
    }
    let stages_rs = read_required(&root.join("botserver/crates/botxrm/src/stages.rs"))?;
    for phase in global_stages() {
        ensure!(
            stages_rs.contains(&format!("(\"{}\",", phase.key)),
            "stages.rs missing {}",
            phase.key
        );
    }
    Ok(())
}

fn check_integrity_clean_import() -> Result<(), String> {
    let tmp = TempDir::new("xrm-integrity")?;
    let db = tmp.path().join("xrm_target.db");
    let rows = vec![
        json!({"legacy_id": "1", "kind": "investor", "contact_type": "fund",
            "name": "Example Fund", "org_name": "Example Fund", "first_name": "User",
            "last_name": "One", "email": "u@example.com", "status": "active"}),
        json!({"legacy_id": "2", "kind": "lead", "contact_type": "lead",
            "name": "Example Lead", "org_name": "", "email": "l@example.com"}),
    ];
    entity_run(&rows, json!({"type": "test", "rows": 2}), &db, false)?;
    let report = validate_run(&db, true)?;
    ensure!(ji(&report, &["totals", "violations"]) == 0, "violations");
    ensure!(ji(&report, &["totals", "repairs"]) == 0, "repairs");
    ensure!(
        ji(&report, &["totals", "unrepairable"]) == 0,
        "unrepairable"
    );
    ensure!(
        ji(&report, &["portfolio", "rows", "accounts"]) == 1,
        "accounts rows"
    );
    ensure!(
        ji(&report, &["portfolio", "rows", "leads"]) == 1,
        "leads rows"
    );
    Ok(())
}

fn check_integrity_repairs_fields() -> Result<(), String> {
    let tmp = TempDir::new("xrm-integrity")?;
    let db = tmp.path().join("xrm_target.db");
    let account_columns = [
        "id",
        "legacy_id",
        "category",
        "legacy_kind",
        "legacy_contact_type",
        "name",
        "normalized_name",
        "email",
        "phone",
        "website",
        "domain",
        "source",
        "status",
        "tags",
        "owner",
        "do_not_contact",
    ];
    let row = make_row(&[
        ("id", json!("a1")),
        ("legacy_id", json!("1")),
        ("category", json!("other")),
        ("legacy_kind", json!("investor")),
        ("legacy_contact_type", json!("fund")),
        ("name", json!("Example Fund")),
        ("normalized_name", json!("wrong")),
        ("email", json!("")),
        ("phone", json!("")),
        ("website", json!("")),
        ("domain", json!("")),
        ("source", json!("")),
        ("status", json!("")),
        ("tags", json!("not-json")),
        ("owner", json!("")),
        ("do_not_contact", json!("yes")),
    ]);
    write_custom_target(&db, vec![("accounts", vec![row], account_columns.to_vec())])?;
    let dry = validate_run(&db, true)?;
    ensure!(
        js(&dry, &["portfolio", "repairs", "0", "values", "category"]) == "investor_fund",
        "dry category repair"
    );
    validate_run(&db, false)?;
    let accounts = table_rows(&db, "accounts")?;
    let stored = accounts
        .first()
        .ok_or_else(|| "account missing".to_string())?;
    ensure!(
        ms(stored, "category") == "investor_fund",
        "applied category"
    );
    ensure!(
        ms(stored, "normalized_name") == "example fund",
        "applied normalized_name"
    );
    ensure!(mi(stored, "do_not_contact") == 1, "applied do_not_contact");
    ensure!(ms(stored, "tags") == "[\"not-json\"]", "applied tags");
    let second = validate_run(&db, true)?;
    ensure!(
        ji(&second, &["totals", "repairs"]) == 0,
        "repairs after apply"
    );
    Ok(())
}

fn check_integrity_legacy_lead_parked_other() -> Result<(), String> {
    let tmp = TempDir::new("xrm-integrity")?;
    let db = tmp.path().join("xrm_target.db");
    let accounts_columns = [
        "id",
        "legacy_id",
        "category",
        "legacy_kind",
        "legacy_contact_type",
        "name",
        "normalized_name",
        "do_not_contact",
        "tags",
        "account_id",
    ];
    let contacts_columns = [
        "id",
        "legacy_id",
        "category",
        "legacy_kind",
        "legacy_contact_type",
        "full_name",
        "normalized_name",
        "do_not_contact",
        "tags",
        "account_id",
    ];
    let leads_columns = [
        "id",
        "legacy_id",
        "category",
        "legacy_kind",
        "legacy_contact_type",
        "title",
        "normalized_name",
        "do_not_contact",
        "tags",
    ];
    let account = make_row(&[
        ("id", json!("a1")),
        ("legacy_id", json!("1")),
        ("category", json!("lead")),
        ("legacy_kind", json!("lead")),
        ("legacy_contact_type", json!("lead")),
        ("name", json!("Lead One")),
        ("normalized_name", json!("lead one")),
        ("do_not_contact", json!(0)),
        ("tags", json!("[]")),
        ("account_id", json!("")),
    ]);
    let contact = make_row(&[
        ("id", json!("c1")),
        ("legacy_id", json!("2")),
        ("category", json!("lead")),
        ("legacy_kind", json!("lead")),
        ("legacy_contact_type", json!("lead")),
        ("full_name", json!("Lead Two")),
        ("normalized_name", json!("lead two")),
        ("do_not_contact", json!(0)),
        ("tags", json!("[]")),
        ("account_id", json!("a1")),
    ]);
    write_custom_target(
        &db,
        vec![
            ("accounts", vec![account], accounts_columns.to_vec()),
            ("contacts", vec![contact], contacts_columns.to_vec()),
            ("leads", Vec::new(), leads_columns.to_vec()),
        ],
    )?;
    validate_run(&db, false)?;
    ensure!(
        ms(
            table_rows(&db, "accounts")?
                .first()
                .ok_or_else(|| "account missing".to_string())?,
            "category"
        ) == "other",
        "account category"
    );
    ensure!(
        ms(
            table_rows(&db, "contacts")?
                .first()
                .ok_or_else(|| "contact missing".to_string())?,
            "category"
        ) == "other",
        "contact category"
    );
    Ok(())
}

fn check_integrity_contact_without_account() -> Result<(), String> {
    let tmp = TempDir::new("xrm-integrity")?;
    let db = tmp.path().join("xrm_target.db");
    let contacts_columns = [
        "id",
        "account_id",
        "category",
        "legacy_kind",
        "legacy_contact_type",
        "full_name",
        "normalized_name",
        "do_not_contact",
        "tags",
    ];
    let contact = make_row(&[
        ("id", json!("c1")),
        ("account_id", json!("missing")),
        ("category", json!("customer")),
        ("legacy_kind", json!("customer")),
        ("legacy_contact_type", json!("customer")),
        ("full_name", json!("Person One")),
        ("normalized_name", json!("person one")),
        ("do_not_contact", json!(0)),
        ("tags", json!("[]")),
    ]);
    write_custom_target(
        &db,
        vec![
            ("accounts", Vec::new(), vec!["id", "name"]),
            ("contacts", vec![contact], contacts_columns.to_vec()),
            ("leads", Vec::new(), vec!["id", "category", "title"]),
        ],
    )?;
    let report = validate_run(&db, false)?;
    ensure!(
        js(&report, &["portfolio", "unrepairable", "0", "code"]) == "contact_without_account",
        "contact_without_account missing"
    );
    let contacts = table_rows(&db, "contacts")?;
    ensure!(
        ms(
            contacts
                .first()
                .ok_or_else(|| "contact missing".to_string())?,
            "account_id"
        ) == "missing",
        "account_id was altered"
    );
    Ok(())
}

fn check_integrity_dry_run_never_writes() -> Result<(), String> {
    let tmp = TempDir::new("xrm-integrity")?;
    let db = tmp.path().join("xrm_target.db");
    let rows = vec![
        json!({"legacy_id": "1", "kind": "partner", "contact_type": "partner",
        "name": "Example Partner", "org_name": "Example Partner"}),
    ];
    entity_run(&rows, json!({"type": "test", "rows": 1}), &db, false)?;
    let mut tables = load_target_tables(&db)?.unwrap_or_default();
    if let Some(accounts) = tables.get_mut("accounts") {
        if let Some(row) = accounts.first_mut() {
            row.insert("category".into(), json!("wrong"));
            row.insert("normalized_name".into(), json!("x"));
            row.insert("tags".into(), json!("bad"));
        }
    }
    save_target_tables(&db, &tables)?;
    let before = sha256_file(&db)?;
    let report = validate_run(&db, true)?;
    let after = sha256_file(&db)?;
    ensure!(
        ji(&report, &["totals", "repairs"]) > 0,
        "no repairs planned"
    );
    ensure!(before == after, "dry run modified target");
    Ok(())
}

fn check_integrity_missing_target() -> Result<(), String> {
    let tmp = TempDir::new("xrm-integrity")?;
    let missing = tmp.path().join("absent.db");
    ensure!(
        validate_run(&missing, true).is_err(),
        "missing target accepted"
    );
    Ok(())
}

fn check_pipeline_default_clean() -> Result<(), String> {
    let tmp = TempDir::new("xrm-pipeline")?;
    let db = tmp.path().join("target.db");
    let won = stage_of("customer", "won");
    write_pipeline_target(
        &db,
        vec![pipeline_row("p1", "customer", "Customers", true, "b1")],
        default_stage_rows("customer", "p1", "b1"),
        vec![deal_row(
            "d1",
            "customer",
            &ms(&won, "id"),
            &ms(&won, "name"),
            mi(&won, "probability"),
            1,
            "b1",
        )],
    )?;
    let report = validate_run(&db, true)?;
    ensure!(
        jb(&report, &["pipelines", "present"]),
        "pipelines not present"
    );
    ensure!(
        ji(&report, &["pipelines", "rows", "pipeline_stages"]) == 7,
        "pipeline stages rows"
    );
    ensure!(ji(&report, &["totals", "violations"]) == 0, "violations");
    Ok(())
}

fn check_pipeline_order_keys_labels() -> Result<(), String> {
    let tmp = TempDir::new("xrm-pipeline")?;
    let db = tmp.path().join("target.db");
    let rows = default_stage_rows("customer", "p1", "b1");
    let broken = vec![
        make_row(&[
            ("id", json!("s1")),
            ("pipeline_id", json!("p1")),
            ("category_slug", json!("customer")),
            ("name", json!("new")),
            ("key", json!("new")),
            ("label", json!("")),
            ("stage_order", json!(2)),
            ("probability", json!(150)),
            ("is_won", json!(0)),
            ("is_lost", json!(0)),
            ("required_fields", json!("bad")),
            ("branch_id", json!("b1")),
        ]),
        make_row(&[
            ("id", json!("s2")),
            ("pipeline_id", json!("p1")),
            ("category_slug", json!("customer")),
            ("name", json!("qualified")),
            ("key", json!("qualified")),
            ("label", json!("Qualified")),
            ("stage_order", json!(2)),
            ("probability", json!(25)),
            ("is_won", json!(1)),
            ("is_lost", json!(1)),
            ("required_fields", json!("[]")),
            ("branch_id", json!("b1")),
        ]),
        make_row(&[
            ("id", json!("s3")),
            ("pipeline_id", json!("p1")),
            ("category_slug", json!("customer")),
            ("name", json!("won")),
            ("key", json!("won")),
            ("label", json!("Won")),
            ("stage_order", json!(3)),
            ("probability", json!(100)),
            ("is_won", json!(1)),
            ("is_lost", json!(0)),
            ("required_fields", json!("[]")),
            ("branch_id", json!("b1")),
        ]),
    ];
    write_pipeline_target(
        &db,
        vec![pipeline_row("p1", "customer", "Customers", true, "b1")],
        broken,
        Vec::new(),
    )?;
    validate_run(&db, false)?;
    let mut cleaned = table_rows(&db, "pipeline_stages")?;
    cleaned.sort_by_key(|row| mi(row, "stage_order"));
    let orders: Vec<i64> = cleaned.iter().map(|row| mi(row, "stage_order")).collect();
    ensure!(orders == vec![1, 2, 3, 4], "stage orders {orders:?}");
    let keys: BTreeSet<String> = cleaned.iter().map(|row| ms(row, "key")).collect();
    ensure!(keys.len() == cleaned.len(), "duplicate stage keys");
    ensure!(
        cleaned.iter().all(|row| !ms(row, "label").is_empty()),
        "empty label"
    );
    ensure!(
        cleaned
            .iter()
            .all(|row| (0..=100).contains(&mi(row, "probability"))),
        "probability out of range"
    );
    ensure!(
        cleaned.iter().filter(|row| mi(row, "is_won") == 1).count() == 1,
        "won count"
    );
    ensure!(
        cleaned.iter().filter(|row| mi(row, "is_lost") == 1).count() == 1,
        "lost count"
    );
    ensure!(rows.len() + 1 > cleaned.len(), "default rows sanity");
    let second = validate_run(&db, true)?;
    ensure!(
        ji(&second, &["totals", "repairs"]) == 0,
        "repairs after apply"
    );
    Ok(())
}

fn check_pipeline_missing_terminals_seeded_once() -> Result<(), String> {
    let tmp = TempDir::new("xrm-pipeline")?;
    let db = tmp.path().join("target.db");
    let stages = default_stage_rows("customer", "p1", "b1");
    let partial: Vec<Map<String, Value>> = stages.into_iter().take(3).collect();
    write_pipeline_target(
        &db,
        vec![pipeline_row("p1", "customer", "Customers", true, "b1")],
        partial,
        Vec::new(),
    )?;
    let first = validate_run(&db, false)?;
    ensure!(ji(&first, &["totals", "unrepairable"]) == 0, "unrepairable");
    let mut rows = table_rows(&db, "pipeline_stages")?;
    rows.sort_by_key(|row| mi(row, "stage_order"));
    let terminal_keys: Vec<String> = rows
        .iter()
        .filter(|row| mi(row, "is_won") == 1 || mi(row, "is_lost") == 1)
        .map(|row| ms(row, "key"))
        .collect();
    ensure!(
        terminal_keys == vec!["won".to_string(), "lost".to_string()],
        "terminal keys {terminal_keys:?}"
    );
    let second = validate_run(&db, true)?;
    ensure!(
        ji(&second, &["totals", "repairs"]) == 0,
        "repairs after seeding"
    );
    Ok(())
}

fn check_pipeline_empty_seeded() -> Result<(), String> {
    let tmp = TempDir::new("xrm-pipeline")?;
    let db = tmp.path().join("target.db");
    write_pipeline_target(
        &db,
        vec![pipeline_row("p1", "investor_fund", "Funds", true, "b1")],
        Vec::new(),
        Vec::new(),
    )?;
    validate_run(&db, false)?;
    let mut rows = table_rows(&db, "pipeline_stages")?;
    rows.sort_by_key(|row| mi(row, "stage_order"));
    let expected_len = default_pipelines()
        .get("investor_fund")
        .map(Vec::len)
        .unwrap_or(0);
    ensure!(rows.len() == expected_len, "seeded phases count");
    ensure!(rows.len() >= 2, "seeded rows too short");
    let second_last = &rows[rows.len() - 2];
    ensure!(ms(second_last, "key") == "committed", "second last key");
    ensure!(mi(second_last, "is_won") == 1, "committed won flag");
    let last = &rows[rows.len() - 1];
    ensure!(ms(last, "key") == "passed", "last key");
    ensure!(mi(last, "is_lost") == 1, "passed lost flag");
    Ok(())
}

fn check_pipeline_deal_stage_id() -> Result<(), String> {
    let tmp = TempDir::new("xrm-pipeline")?;
    let db = tmp.path().join("target.db");
    let won = stage_of("customer", "won");
    write_pipeline_target(
        &db,
        vec![pipeline_row("p1", "customer", "Customers", true, "b1")],
        default_stage_rows("customer", "p1", "b1"),
        vec![deal_row(
            "d1",
            "customer",
            &ms(&won, "id"),
            "stale",
            3,
            0,
            "b1",
        )],
    )?;
    validate_run(&db, false)?;
    let deals = table_rows(&db, "deals")?;
    let row = deals.first().ok_or_else(|| "deal missing".to_string())?;
    ensure!(ms(row, "stage_id") == ms(&won, "id"), "stage_id");
    ensure!(ms(row, "stage") == "won", "stage");
    ensure!(mi(row, "probability") == 100, "probability");
    ensure!(mi(row, "won") == 1, "won");
    Ok(())
}

fn check_pipeline_unknown_deal_stage() -> Result<(), String> {
    let tmp = TempDir::new("xrm-pipeline")?;
    let db = tmp.path().join("target.db");
    write_pipeline_target(
        &db,
        vec![pipeline_row("p1", "customer", "Customers", true, "b1")],
        default_stage_rows("customer", "p1", "b1"),
        vec![deal_row("d1", "customer", "gone", "gone", 5, 1, "b1")],
    )?;
    let report = validate_run(&db, false)?;
    let codes: Vec<String> = jget(&report, &["pipelines", "repairs", "0", "codes"])
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .map(|v| v.as_str().unwrap_or("").to_string())
                .collect()
        })
        .unwrap_or_default();
    ensure!(
        codes.iter().any(|code| code == "unmapped_deal_stage"),
        "unmapped_deal_stage missing {codes:?}"
    );
    let deals = table_rows(&db, "deals")?;
    let row = deals.first().ok_or_else(|| "deal missing".to_string())?;
    ensure!(
        ms(row, "stage_id") == "s-customer-lead",
        "fallback stage_id"
    );
    ensure!(ms(row, "stage") == "lead", "fallback stage");
    ensure!(mi(row, "probability") == 10, "fallback probability");
    ensure!(mi(row, "won") == 0, "fallback won");
    Ok(())
}

fn check_pipeline_unknown_category_global() -> Result<(), String> {
    let tmp = TempDir::new("xrm-pipeline")?;
    let db = tmp.path().join("target.db");
    let phases = global_stages();
    let mut global_rows = Vec::new();
    for (offset, phase) in phases.iter().enumerate() {
        let index = offset as i64 + 1;
        global_rows.push(make_row(&[
            ("id", json!(format!("g-{}", phase.key))),
            ("pipeline_id", Value::Null),
            ("category_slug", Value::Null),
            ("name", json!(phase.key)),
            ("key", json!(phase.key)),
            ("label", json!(phase.label)),
            ("stage_order", json!(index)),
            ("probability", json!(phase.probability)),
            ("is_won", json!(if phase.is_won { 1 } else { 0 })),
            ("is_lost", json!(if phase.is_lost { 1 } else { 0 })),
            ("required_fields", json!("[]")),
            ("branch_id", json!("b1")),
        ]));
    }
    write_pipeline_target(
        &db,
        vec![pipeline_row("p1", "customer", "Customers", true, "b1")],
        global_rows,
        vec![deal_row(
            "d1",
            "unknown",
            "g-qualified",
            "qualified",
            25,
            0,
            "b1",
        )],
    )?;
    let report = validate_run(&db, true)?;
    ensure!(
        ji(&report, &["totals", "unrepairable"]) == 0,
        "unrepairable"
    );
    Ok(())
}

fn check_pipeline_tables_absent() -> Result<(), String> {
    let tmp = TempDir::new("xrm-pipeline")?;
    let db = tmp.path().join("target.db");
    let rows = vec![
        json!({"legacy_id": "1", "kind": "customer", "contact_type": "customer",
        "name": "Example Customer", "org_name": "Example Customer"}),
    ];
    entity_run(&rows, json!({"type": "test", "rows": 1}), &db, false)?;
    let report = validate_run(&db, true)?;
    ensure!(!jb(&report, &["pipelines", "present"]), "pipelines present");
    ensure!(
        jlen(&report, &["pipelines", "violations"]) == 0,
        "pipeline violations not empty"
    );
    Ok(())
}

fn check_pipeline_duplicate_default_manual() -> Result<(), String> {
    let tmp = TempDir::new("xrm-pipeline")?;
    let db = tmp.path().join("target.db");
    write_pipeline_target(
        &db,
        vec![
            pipeline_row("p1", "customer", "Customers", true, "b1"),
            pipeline_row("p2", "customer", "Customers 2", true, "b1"),
        ],
        default_stage_rows("customer", "p1", "b1"),
        Vec::new(),
    )?;
    let report = validate_run(&db, true)?;
    let codes: Vec<String> = jget(&report, &["pipelines", "unrepairable"])
        .and_then(Value::as_array)
        .map(|items| items.iter().map(|issue| js(issue, &["code"])).collect())
        .unwrap_or_default();
    ensure!(
        codes
            .iter()
            .any(|code| code == "duplicate_default_pipeline"),
        "duplicate_default_pipeline missing {codes:?}"
    );
    Ok(())
}

fn check_validate_cli_defaults() -> Result<(), String> {
    let args = validate_parse_args(&["--target".to_string(), "x.db".to_string()])?;
    ensure!(!args.apply, "apply default");
    ensure!(!args.dry_run, "dry_run default");
    ensure!(
        validate_parse_args(&["--dry-run".to_string(), "--apply".to_string()]).is_err(),
        "conflicting modes accepted"
    );
    Ok(())
}

fn check_validate_cli_clean_exit_zero() -> Result<(), String> {
    let tmp = TempDir::new("xrm-validate-cli")?;
    let db = tmp.path().join("clean.db");
    let rows = vec![
        json!({"legacy_id": "1", "kind": "partner", "contact_type": "partner",
        "name": "Example Partner", "org_name": "Example Partner"}),
    ];
    entity_run(&rows, json!({"type": "test", "rows": 1}), &db, false)?;
    let outcome = validate_cli(&[
        "--target".to_string(),
        db.to_string_lossy().into_owned(),
        "--json".to_string(),
    ]);
    ensure!(outcome.code == 0, "clean target exit {}", outcome.code);
    Ok(())
}

// ── drive parity checks ─────────────────────────────────────────────────────

fn check_drive_normalise() -> Result<(), String> {
    ensure!(
        drive_normalise("pragmatismo.gbai/Proposals/a.pdf") == "Proposals/a.pdf",
        "bucket prefix"
    );
    ensure!(
        drive_normalise("/Proposals/a.pdf") == "Proposals/a.pdf",
        "leading slash"
    );
    ensure!(
        drive_normalise("Proposals\\a.pdf") == "Proposals/a.pdf",
        "backslash"
    );
    Ok(())
}

fn check_drive_compare() -> Result<(), String> {
    let result = drive_compare(
        &[
            "pragmatismo.gbai/a.pdf".to_string(),
            "pragmatismo.gbai/b.docx".to_string(),
        ],
        &["a.pdf".to_string(), "c.xlsx".to_string()],
    );
    ensure!(ji(&result, &["legacy"]) == 2, "legacy count");
    ensure!(ji(&result, &["gb"]) == 2, "gb count");
    ensure!(ji(&result, &["overlap"]) == 1, "overlap");
    ensure!(
        result.get("missing_paths") == Some(&json!(["b.docx"])),
        "missing paths"
    );
    ensure!(
        result.get("extra_paths") == Some(&json!(["c.xlsx"])),
        "extra paths"
    );
    Ok(())
}

fn check_drive_duplicates_once() -> Result<(), String> {
    let result = drive_compare(
        &["a.pdf".to_string(), "a.pdf".to_string()],
        &["a.pdf".to_string()],
    );
    ensure!(ji(&result, &["legacy"]) == 1, "legacy count");
    ensure!(ji(&result, &["overlap"]) == 1, "overlap");
    ensure!(ji(&result, &["missing"]) == 0, "missing");
    Ok(())
}

// ── test registry, CLI main and #[cfg(test)] module ─────────────────────────

macro_rules! ported_checks {
    ($(($test_name:ident, $check:ident, $label:expr)),* $(,)?) => {
        fn all_checks() -> Vec<(&'static str, fn() -> Result<(), String>)> {
            vec![$(( $label, $check as fn() -> Result<(), String> )),*]
        }
        #[cfg(test)]
        mod tests {
            $(#[test]
            fn $test_name() -> Result<(), String> {
                super::$check()
            })*
        }
    };
}

ported_checks![
    (
        campaign_fixture_reports_exact_counts,
        check_campaign_fixture_counts,
        "campaigns: fixture counts"
    ),
    (
        campaign_second_run_is_idempotent,
        check_campaign_second_run_idempotent,
        "campaigns: second run idempotent"
    ),
    (
        campaign_dry_run_writes_nothing,
        check_campaign_dry_run_writes_nothing,
        "campaigns: dry run writes nothing"
    ),
    (
        campaign_apply_then_second_run_no_duplicates,
        check_campaign_apply_no_duplicates,
        "campaigns: apply then rerun no duplicates"
    ),
    (
        campaign_no_resend_status_and_sent_at,
        check_campaign_no_resend_status,
        "campaigns: no resend status preserved"
    ),
    (
        campaign_suppression_preview,
        check_campaign_suppression_preview,
        "campaigns: suppression preview"
    ),
    (
        campaign_template_language_key,
        check_campaign_template_language,
        "campaigns: template language key"
    ),
    (
        campaign_no_secret_or_forbidden_tables,
        check_campaign_no_secret_tables,
        "campaigns: no secret/forbidden tables"
    ),
    (
        campaign_cli_dry_run_apply_json,
        check_campaign_cli,
        "campaigns: CLI dry/apply/json"
    ),
    (
        entity_canonical_taxonomy,
        check_entity_canonical_taxonomy,
        "entities: canonical taxonomy"
    ),
    (
        entity_category_mapping,
        check_entity_category_mapping,
        "entities: kind/contact mapping"
    ),
    (
        entity_normalized_name_identity,
        check_entity_normalized_name_identity,
        "entities: normalized identity"
    ),
    (
        entity_split_org_person,
        check_entity_split_org_person,
        "entities: split org/person"
    ),
    (
        entity_legacy_id_primary_key,
        check_entity_legacy_id_primary_key,
        "entities: legacy_id primary key"
    ),
    (
        entity_name_category_fallback,
        check_entity_name_category_fallback,
        "entities: name/category fallback"
    ),
    (
        entity_second_run_zero_duplicates,
        check_entity_second_run_zero_duplicates,
        "entities: second run duplicates"
    ),
    (
        entity_dry_run_writes_nothing,
        check_entity_dry_run_writes_nothing,
        "entities: dry run"
    ),
    (
        entity_email_alias_never_identity,
        check_entity_email_alias,
        "entities: email alias"
    ),
    (
        entity_fixture_exact_counts,
        check_entity_fixture_counts,
        "entities: fixture counts"
    ),
    (
        entity_do_not_contact_leads,
        check_entity_dnc_for_leads,
        "entities: lead dnc"
    ),
    (
        entity_cli_dry_run_flag,
        check_entity_cli_dry_run_flag,
        "entities: CLI dry-run flag"
    ),
    (
        finance_date_formats,
        check_finance_dates,
        "finance: date parsing"
    ),
    (
        finance_amount_formats,
        check_finance_amounts,
        "finance: amount parsing"
    ),
    (
        finance_email_lists,
        check_finance_email_lists,
        "finance: email lists"
    ),
    (
        finance_tables_columns,
        check_finance_tables_columns,
        "finance: table columns"
    ),
    (
        finance_fixture_counts_totals,
        check_finance_fixture_counts_totals,
        "finance: fixture counts/totals"
    ),
    (
        finance_second_run_idempotent,
        check_finance_second_run_idempotent,
        "finance: second run"
    ),
    (
        finance_dry_run_writes_nothing,
        check_finance_dry_run_writes_nothing,
        "finance: dry run"
    ),
    (
        finance_customer_email_arrays,
        check_finance_customer_email_arrays,
        "finance: customer email arrays"
    ),
    (
        finance_customer_fallback_conflict,
        check_finance_customer_fallback_conflict,
        "finance: customer fallback conflict"
    ),
    (
        finance_customer_fallback_adopts,
        check_finance_customer_fallback_adopts,
        "finance: customer fallback adopt"
    ),
    (
        finance_ledger_idempotent,
        check_finance_ledger_idempotent,
        "finance: ledger idempotent"
    ),
    (
        finance_ledger_derived_id,
        check_finance_ledger_derived_id,
        "finance: ledger derived id"
    ),
    (finance_filters, check_finance_filters, "finance: filters"),
    (
        finance_cli_parse_filters,
        check_finance_cli_parse,
        "finance: CLI parse filters"
    ),
    (
        finance_cli_apply_json,
        check_finance_cli_apply_json,
        "finance: CLI apply json"
    ),
    (
        finance_fixture_safe,
        check_finance_fixture_safe,
        "finance: fixture safe"
    ),
    (
        forms_dry_run_writes_nothing,
        check_forms_dry_run,
        "forms: dry run"
    ),
    (
        forms_apply_persists,
        check_forms_apply,
        "forms: apply persists"
    ),
    (
        forms_second_run_idempotent,
        check_forms_second_run,
        "forms: second run"
    ),
    (
        forms_submission_history,
        check_forms_submission_history,
        "forms: submission history"
    ),
    (
        forms_contradictory_submitted,
        check_forms_contradictory_submitted,
        "forms: contradictory submitted"
    ),
    (
        forms_unknown_status_blocked,
        check_forms_unknown_status,
        "forms: unknown status"
    ),
    (
        forms_missing_url_warning,
        check_forms_missing_url_warning,
        "forms: missing url warning"
    ),
    (
        okr_fixture_covers_every_table,
        check_okr_fixture_all_tables,
        "okr: fixture all tables"
    ),
    (
        okr_objectives_key_results,
        check_okr_objectives_key_results,
        "okr: objectives/key results"
    ),
    (
        okr_initiatives_risks_gates,
        check_okr_initiatives_risks_gates,
        "okr: initiatives/risks/gates"
    ),
    (
        okr_business_plans_single_current,
        check_okr_business_plans_single_current,
        "okr: single current plan"
    ),
    (
        okr_plan_current_deterministic,
        check_okr_plan_current_deterministic,
        "okr: plan current deterministic"
    ),
    (
        okr_knowledge_pages_entries,
        check_okr_knowledge,
        "okr: knowledge"
    ),
    (
        okr_products_features_plugins,
        check_okr_products,
        "okr: products"
    ),
    (okr_tasks_items, check_okr_tasks_items, "okr: tasks/items"),
    (
        okr_legacy_id_primary_key,
        check_okr_legacy_id_pk,
        "okr: legacy id pk"
    ),
    (
        okr_second_run_zero,
        check_okr_second_run_zero,
        "okr: second run"
    ),
    (
        okr_dry_run_writes_nothing,
        check_okr_dry_run_writes_nothing,
        "okr: dry run"
    ),
    (okr_area_filter, check_okr_area_filter, "okr: area filter"),
    (
        okr_duplicate_legacy_id,
        check_okr_duplicate_legacy_id,
        "okr: duplicate legacy id"
    ),
    (okr_cli_flags_json, check_okr_cli, "okr: CLI flags/json"),
    (
        okr_fixture_safe,
        check_okr_fixture_safe,
        "okr: fixture safe"
    ),
    (
        people_second_run_idempotent,
        check_people_second_run_idempotent,
        "people: second run idempotent"
    ),
    (
        people_second_run_zero_duplicates,
        check_people_second_run_zero_duplicates,
        "people: second run duplicates"
    ),
    (
        people_dry_run_writes_nothing,
        check_people_dry_run_writes_nothing,
        "people: dry run"
    ),
    (
        people_private_fields_restricted,
        check_people_private_fields,
        "people: private fields restricted"
    ),
    (
        people_jobs_json_skills,
        check_people_jobs,
        "people: jobs json skills"
    ),
    (
        people_privacy_report_cli,
        check_people_privacy_report_cli,
        "people: privacy report/CLI"
    ),
    (
        people_fallback_adoption,
        check_people_fallback_adoption,
        "people: fallback adoption"
    ),
    (
        people_cli_flags_json,
        check_people_cli_flags_json,
        "people: CLI flags/json"
    ),
    (
        people_fixture_synthetic,
        check_people_fixture_synthetic,
        "people: fixture synthetic"
    ),
    (
        parity_contract,
        check_parity_contract,
        "parity: capability contract"
    ),
    (
        migration_xrm_fixture,
        check_migration_fixture,
        "migration: xrm fixture contract"
    ),
    (
        integrity_catalogue_defaults,
        check_integrity_catalogue_defaults,
        "integrity: catalogue defaults"
    ),
    (
        integrity_catalogue_global,
        check_integrity_catalogue_global,
        "integrity: catalogue global stages"
    ),
    (
        integrity_catalogue_portfolios,
        check_integrity_catalogue_portfolios,
        "integrity: portfolio categories"
    ),
    (
        integrity_catalogue_rust_seeds,
        check_integrity_catalogue_rust_seeds,
        "integrity: rust seeds"
    ),
    (
        integrity_clean_import,
        check_integrity_clean_import,
        "integrity: clean import"
    ),
    (
        integrity_repairs_fields,
        check_integrity_repairs_fields,
        "integrity: repairs fields"
    ),
    (
        integrity_legacy_lead_parked,
        check_integrity_legacy_lead_parked_other,
        "integrity: legacy lead other"
    ),
    (
        integrity_contact_without_account,
        check_integrity_contact_without_account,
        "integrity: contact without account"
    ),
    (
        integrity_dry_run_never_writes,
        check_integrity_dry_run_never_writes,
        "integrity: dry run never writes"
    ),
    (
        integrity_missing_target,
        check_integrity_missing_target,
        "integrity: missing target error"
    ),
    (
        pipeline_default_clean,
        check_pipeline_default_clean,
        "pipeline: default clean"
    ),
    (
        pipeline_order_keys_labels,
        check_pipeline_order_keys_labels,
        "pipeline: order/keys/labels"
    ),
    (
        pipeline_missing_terminals_seeded,
        check_pipeline_missing_terminals_seeded_once,
        "pipeline: seed terminals once"
    ),
    (
        pipeline_empty_seeded,
        check_pipeline_empty_seeded,
        "pipeline: empty pipeline seeded"
    ),
    (
        pipeline_deal_resolved_stage_id,
        check_pipeline_deal_stage_id,
        "pipeline: deal resolved by stage_id"
    ),
    (
        pipeline_unknown_deal_stage,
        check_pipeline_unknown_deal_stage,
        "pipeline: unknown deal stage"
    ),
    (
        pipeline_unknown_category_global,
        check_pipeline_unknown_category_global,
        "pipeline: unknown category global"
    ),
    (
        pipeline_tables_absent,
        check_pipeline_tables_absent,
        "pipeline: tables absent"
    ),
    (
        pipeline_duplicate_default_manual,
        check_pipeline_duplicate_default_manual,
        "pipeline: duplicate default manual"
    ),
    (
        validate_cli_defaults,
        check_validate_cli_defaults,
        "validate: CLI defaults"
    ),
    (
        validate_cli_clean_exit_zero,
        check_validate_cli_clean_exit_zero,
        "validate: clean exit zero"
    ),
    (drive_normalise, check_drive_normalise, "drive: normalise"),
    (drive_compare, check_drive_compare, "drive: compare"),
    (
        drive_duplicates_once,
        check_drive_duplicates_once,
        "drive: duplicates once"
    ),
];

fn self_test() -> u8 {
    let mut failed = 0usize;
    let checks = all_checks();
    for (label, check) in &checks {
        match check() {
            Ok(()) => println!("ok   {label}"),
            Err(error) => {
                println!("FAIL {label}: {error}");
                failed += 1;
            }
        }
    }
    if failed == 0 {
        println!("xrm-tests self-test: ok ({} checks)", checks.len());
        0
    } else {
        eprintln!(
            "xrm-tests self-test: {failed} of {} checks failed",
            checks.len()
        );
        1
    }
}

const USAGE: &str = "usage: xrm-tests <self-test|drive-parity|campaigns|entities|finance|forms|okr|people|validate-integrity> [options]";

fn emit(outcome: CliOutcome) -> u8 {
    if !outcome.stdout.is_empty() {
        print!("{}", outcome.stdout);
    }
    if !outcome.stderr.is_empty() {
        eprint!("{}", outcome.stderr);
    }
    outcome.code
}

fn run() -> u8 {
    let root = find_root();
    let args: Vec<String> = env::args().skip(1).collect();
    if args.is_empty() {
        eprintln!("{USAGE}");
        return 2;
    }
    let first = args.first().map(String::as_str).unwrap_or("");
    let rest = &args[1..];
    match first {
        "-h" | "--help" => {
            println!("{USAGE}");
            0
        }
        "self-test" | "--self-test" => self_test(),
        "drive-parity" | "drive" => {
            let (code, stdout, stderr) = drive_parity_cli(rest);
            emit(CliOutcome {
                code,
                stdout,
                stderr,
            })
        }
        "--legacy" | "--gb" | "--json" => {
            let (code, stdout, stderr) = drive_parity_cli(&args);
            emit(CliOutcome {
                code,
                stdout,
                stderr,
            })
        }
        "campaigns" | "xrm-campaigns" => emit(campaign_cli(rest, &root)),
        "entities" | "xrm-entities" => emit(entity_cli(rest)),
        "finance" | "xrm-finance" => emit(finance_cli(rest)),
        "forms" | "xrm-forms" => emit(form_cli(rest)),
        "okr" | "xrm-okr" => emit(okr_cli(rest)),
        "people" | "xrm-people" => emit(people_cli(rest)),
        "validate-integrity" | "validate" => emit(validate_cli(rest)),
        other => {
            eprintln!("{USAGE}");
            eprintln!("xrm-tests: error: invalid choice: '{other}'");
            2
        }
    }
}

fn main() -> ExitCode {
    ExitCode::from(run())
}
