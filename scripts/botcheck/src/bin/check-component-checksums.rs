//! Fail when a bundled component/model has no pinned SHA-256 (#2001, #2708),
//! when a download URL is plaintext (#2611), or when vendored JS fails its manifest (#2742).
use std::collections::{BTreeMap, HashSet};
use std::env;
use std::fs;
use std::io;
use std::path::{Component, Path, PathBuf};
use std::process::ExitCode;
use std::time::{SystemTime, UNIX_EPOCH};

const DOC: &str = "Usage:\n    check-component-checksums [--toml PATH] [--allowlist PATH]\n    check-component-checksums --js-manifest PATH [--vendor-dir PATH]\n\nExit codes: 0 clean, 1 otherwise.";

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

fn sha256_hex(data: &[u8]) -> String {
    let mut state: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19,
    ];
    let mut message = data.to_vec();
    let bit_len = (data.len() as u64).wrapping_mul(8);
    message.push(0x80);
    while message.len() % 64 != 56 { message.push(0); }
    message.extend_from_slice(&bit_len.to_be_bytes());
    for chunk in message.chunks_exact(64) {
        let mut w = [0u32; 64];
        for (index, word) in chunk.chunks_exact(4).enumerate() {
            w[index] = u32::from_be_bytes([word[0], word[1], word[2], word[3]]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16].wrapping_add(s0).wrapping_add(w[i - 7]).wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut h] = state;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let temp1 = h.wrapping_add(s1).wrapping_add(ch).wrapping_add(SHA256_K[i]).wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let temp2 = s0.wrapping_add((a & b) ^ (a & c) ^ (b & c));
            h = g; g = f; f = e; e = d.wrapping_add(temp1);
            d = c; c = b; b = a; a = temp1.wrapping_add(temp2);
        }
        for (slot, delta) in state.iter_mut().zip([a, b, c, d, e, f, g, h]) {
            *slot = slot.wrapping_add(delta);
        }
    }
    state.iter().map(|word| format!("{word:08x}")).collect()
}

fn py_splitlines(text: &str) -> Vec<&str> {
    let mut lines = Vec::new();
    let mut start = 0usize;
    let mut chars = text.char_indices().peekable();
    while let Some((index, ch)) = chars.next() {
        if !matches!(ch, '\n' | '\r' | '\x0b' | '\x0c' | '\x1c' | '\x1d' | '\x1e' | '\u{85}' | '\u{2028}' | '\u{2029}') { continue; }
        lines.push(&text[start..index]);
        start = index + 1;
        if ch == '\r' {
            if let Some(&(next_index, '\n')) = chars.peek() { chars.next(); start = next_index + 1; }
        }
    }
    if start < text.len() { lines.push(&text[start..]); }
    lines
}

fn truthy(value: Option<&toml::Value>) -> bool {
    match value {
        None => false, Some(toml::Value::String(text)) => !text.is_empty(), Some(toml::Value::Boolean(flag)) => *flag,
        Some(toml::Value::Integer(number)) => *number != 0, Some(toml::Value::Float(number)) => *number != 0.0,
        Some(toml::Value::Array(items)) => !items.is_empty(), Some(toml::Value::Table(table)) => !table.is_empty(),
        Some(toml::Value::Datetime(_)) => true,
    }
}
fn sha_missing(value: Option<&toml::Value>) -> bool {
    match value { None => true, Some(toml::Value::String(text)) => text.trim().is_empty(), Some(_) => false }
}
fn string_field(entry: &toml::Table, key: &str) -> String {
    match entry.get(key) {
        Some(toml::Value::String(text)) => text.trim().to_string(),
        Some(other) => other.to_string().trim().to_string(), None => String::new(),
    }
}

fn load_allowlist(path: &Path) -> Result<BTreeMap<String, String>, String> {
    let mut allowed = BTreeMap::new();
    if !path.is_file() { return Ok(allowed); }
    let bytes = fs::read(path).map_err(|e| format!("cannot read {}: {e}", path.display()))?;
    let text = String::from_utf8_lossy(&bytes);
    for raw in py_splitlines(&text) {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') { continue; }
        let mut parts = line.split_whitespace();
        if let Some(key) = parts.next() {
            allowed.insert(key.to_string(), parts.collect::<Vec<_>>().join(" "));
        }
    }
    Ok(allowed)
}

fn gaps(components: &toml::Table) -> Vec<(String, String)> {
    let mut names: Vec<&String> = components.keys().collect();
    names.sort();
    let mut found = Vec::new();
    for name in names {
        let Some(entry) = components.get(name.as_str()).and_then(toml::Value::as_table) else { continue };
        for (url_field, sha_field) in [("url", "sha256"), ("url_win", "sha256_win"), ("url_arm64", "sha256_arm64")] {
            if truthy(entry.get(url_field)) && sha_missing(entry.get(sha_field)) {
                found.push((name.to_string(), url_field.to_string()));
            }
        }
    }
    found
}
fn insecure_urls(components: &toml::Table) -> Vec<(String, String)> {
    let mut names: Vec<&String> = components.keys().collect();
    names.sort();
    let mut found = Vec::new();
    for name in names {
        let Some(entry) = components.get(name.as_str()).and_then(toml::Value::as_table) else { continue };
        for field in ["url", "url_win", "url_arm64"] {
            if let Some(toml::Value::String(value)) = entry.get(field) {
                if !value.is_empty() && !value.starts_with("https://") { found.push((name.to_string(), field.to_string())); }
            }
        }
    }
    found
}

fn collect_min_js(dir: &Path, files: &mut Vec<PathBuf>) -> io::Result<()> {
    for entry in fs::read_dir(dir)? {
        let path = entry?.path();
        if path.is_dir() { collect_min_js(&path, files)?; }
        else if path.is_file() && path.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.ends_with(".min.js")) { files.push(path); }
    }
    Ok(())
}

fn verify_vendored_js(manifest_path: &Path, vendor_dir: &Path) -> (Vec<String>, usize) {
    let read_error = |error: &dyn std::fmt::Display| vec![format!("error: cannot read JS manifest {}: {error}", manifest_path.display())];
    let bytes = match fs::read(manifest_path) { Ok(bytes) => bytes, Err(error) => return (read_error(&error), 0) };
    let text = String::from_utf8_lossy(&bytes);
    let document: toml::Value = match toml::from_str(&text) { Ok(value) => value, Err(error) => return (read_error(&error), 0) };
    let empty = toml::Table::new();
    let assets = document.get("assets").and_then(toml::Value::as_table).unwrap_or(&empty);
    if assets.is_empty() {
        return (vec![format!("error: {} has no [assets.*] entries", manifest_path.display())], 0);
    }
    let mut errors = Vec::new();
    let mut pinned: HashSet<String> = HashSet::new();
    let mut keys: Vec<&String> = assets.keys().collect();
    keys.sort();
    for key in keys {
        let empty_entry = toml::Table::new();
        let entry = assets.get(key.as_str()).and_then(toml::Value::as_table).unwrap_or(&empty_entry);
        let path = string_field(entry, "path");
        let version = string_field(entry, "version");
        let url = string_field(entry, "url");
        let digest = string_field(entry, "sha256").to_lowercase();
        if path.is_empty() || version.is_empty() || url.is_empty() || digest.is_empty() {
            errors.push(format!("error: JS asset '{key}' needs path, version, url and sha256"));
            continue;
        }
        let relative = Path::new(&path);
        if relative.is_absolute() || relative.components().any(|part| matches!(part, Component::ParentDir)) {
            errors.push(format!("error: JS asset '{key}' has an unsafe path '{path}'"));
            continue;
        }
        if !url.starts_with("https://") {
            errors.push(format!("error: JS asset '{key}' has a plaintext source URL; use https://"));
        }
        pinned.insert(path.clone());
        let target = vendor_dir.join(relative);
        if !target.is_file() {
            errors.push(format!("error: JS asset '{key}' file is missing: {path}"));
            continue;
        }
        let disk = match fs::read(&target) {
            Ok(bytes) => bytes,
            Err(error) => { errors.push(format!("error: JS asset '{key}' cannot read {path}: {error}")); continue; }
        };
        let actual = sha256_hex(&disk);
        if actual != digest {
            errors.push(format!("error: JS asset '{key}' SHA-256 mismatch for {path}: manifest {digest} != on-disk {actual}"));
        }
    }
    if vendor_dir.is_dir() {
        let mut files = Vec::new();
        if let Err(error) = collect_min_js(vendor_dir, &mut files) {
            errors.push(format!("error: cannot walk vendored tree {}: {error}", vendor_dir.display()));
        }
        files.sort();
        for target in files {
            let relative = target.strip_prefix(vendor_dir).unwrap_or(&target);
            let display = relative.components().map(|part| part.as_os_str().to_string_lossy()).collect::<Vec<_>>().join("/");
            if !pinned.contains(&display) {
                errors.push(format!("error: untracked vendored bundle {display}; add it to {}", manifest_path.display()));
            }
        }
    }
    (errors, assets.len())
}

struct Outcome { lines: Vec<String>, failed: bool }

fn run_checksums(toml_path: &Path, allowlist_path: &Path, list: bool) -> Result<Outcome, String> {
    if !toml_path.is_file() {
        return Ok(Outcome { lines: vec![format!("error: {} not found", toml_path.display())], failed: true });
    }
    let bytes = fs::read(toml_path).map_err(|e| format!("error: cannot read {}: {e}", toml_path.display()))?;
    let text = String::from_utf8_lossy(&bytes);
    let document: toml::Value = toml::from_str(&text)
        .map_err(|e| format!("error: cannot read {}: {e}", toml_path.display()))?;
    let empty = toml::Table::new();
    let components = document.get("components").and_then(toml::Value::as_table).unwrap_or(&empty);
    let models = document.get("models").and_then(toml::Value::as_table).unwrap_or(&empty);
    let mut insecure = insecure_urls(components);
    insecure.extend(insecure_urls(models));
    if !insecure.is_empty() {
        let mut lines = Vec::new();
        let toml_display = toml_path.display();
        for (name, field) in &insecure {
            lines.push(format!("error: asset '{name}' uses a plaintext {field} in {toml_display}; every download URL must start with https:// (#2611)"));
        }
        lines.push(String::new());
        lines.push(format!("{} insecure download URL(s)", insecure.len()));
        return Ok(Outcome { lines, failed: true });
    }
    let found = gaps(components);
    let model_gaps = gaps(models);
    if list {
        let mut lines = Vec::new();
        for (name, variant) in &found { lines.push(format!("{name}\t{variant}")); }
        for (name, variant) in &model_gaps { lines.push(format!("model:{name}\t{variant}")); }
        return Ok(Outcome { lines, failed: false });
    }
    if !model_gaps.is_empty() {
        let mut lines = Vec::new();
        for (name, variant) in &model_gaps {
            lines.push(format!("error: model '{name}' has no SHA-256 for {variant}; add the hash to botserver/3rdparty.toml — unverified GGUF files must never reach llama-server (#2708)"));
        }
        lines.push(String::new());
        lines.push(format!("{} unhashed model(s)", model_gaps.len()));
        return Ok(Outcome { lines, failed: true });
    }
    let allowed = load_allowlist(allowlist_path)?;
    let unacknowledged: Vec<&(String, String)> = found
        .iter()
        .filter(|(name, _)| {
            !allowed.contains_key(name.as_str())
                && !allowed.get(name.as_str()).is_some_and(|reason| reason.contains("all-variants"))
        })
        .collect();
    let mut stale: Vec<String> = allowed
        .keys()
        .filter(|name| !found.iter().any(|(found_name, _)| found_name == *name))
        .cloned()
        .collect();
    stale.sort();
    let mut lines = Vec::new();
    if !stale.is_empty() {
        lines.push(format!("note: allowlist entries with no gap any more (delete them): {}", stale.join(", ")));
    }
    if !unacknowledged.is_empty() {
        for (name, variant) in &unacknowledged {
            lines.push(format!(
                "error: component '{name}' has no SHA-256 for {variant}; add the hash to botserver/3rdparty.toml or acknowledge the gap in {} with a reason",
                allowlist_path.display()
            ));
        }
        lines.push(String::new());
        lines.push(format!("{} unacknowledged checksum gap(s)", unacknowledged.len()));
        return Ok(Outcome { lines, failed: true });
    }
    lines.push(format!(
        "ok: {} acknowledged checksum gap(s) across {} components and {} models",
        found.len(), components.len(), models.len()
    ));
    Ok(Outcome { lines, failed: false })
}

struct TempDir { path: PathBuf }
impl TempDir {
    fn new(prefix: &str) -> Result<Self, String> {
        let base = env::temp_dir();
        let nanos = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
        for attempt in 0..100u32 {
            let path = base.join(format!("{prefix}{}-{nanos}-{attempt}", std::process::id()));
            match fs::create_dir(&path) {
                Ok(()) => return Ok(Self { path }),
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(format!("cannot create temp dir: {e}")),
            }
        }
        Err("cannot create unique temp dir".to_string())
    }
}
impl Drop for TempDir {
    fn drop(&mut self) { let _ = fs::remove_dir_all(&self.path); }
}

fn record_case(failures: &mut Vec<String>, label: &str, result: Result<bool, String>, expected_failed: bool) {
    match result {
        Ok(failed) if failed == expected_failed => {}
        Ok(failed) => failures.push(format!("{label}: expected failed={expected_failed}, got {failed}")),
        Err(error) => failures.push(format!("{label}: {error}")),
    }
}
fn self_test() -> Result<ExitCode, String> {
    let mut failures = Vec::new();
    let dir = TempDir::new("component-checksums-selftest-")?;
    let root = &dir.path;
    let toml = root.join("3rdparty.toml");
    let empty = root.join("allow.txt");
    let acknowledged = root.join("allow-ok.txt");
    fs::write(&empty, "# no acknowledged gaps\n").map_err(|e| e.to_string())?;
    fs::write(&acknowledged, "demo  upstream publishes no digest yet\n").map_err(|e| e.to_string())?;
    let demo = |url: &str| format!("[components.demo]\nversion = \"1\"\nurl = \"{url}\"\nsha256 = \"\"\n");
    let check = |toml_text: &str, allow: &Path| -> Result<bool, String> {
        fs::write(&toml, toml_text).map_err(|e| e.to_string())?;
        run_checksums(&toml, allow, false).map(|outcome| outcome.failed)
    };
    record_case(&mut failures, "unacknowledged", check(&demo("https://example.invalid/m"), &empty), true);
    record_case(&mut failures, "acknowledged", check(&demo("https://example.invalid/m"), &acknowledged), false);
    record_case(&mut failures, "plaintext-url", check(&demo("http://example.invalid/m"), &acknowledged), true);
    let model = "[models.demo]\nurl = \"https://example.invalid/m.gguf\"\nsha256 = \"\"\n";
    record_case(&mut failures, "empty-model-hash", check(model, &acknowledged), true);
    let sha = "0123456789abcdef0123456789abcdef01234567";
    let pinned = model.replace("sha256 = \"\"", &format!("sha256 = \"{sha}\""));
    record_case(&mut failures, "pinned-model-hash", check(&pinned, &empty), false);
    let plain_model = pinned.replace("https://", "http://");
    record_case(&mut failures, "plaintext-model-url", check(&plain_model, &empty), true);
    let vendor = root.join("vendor");
    fs::create_dir(&vendor).map_err(|e| e.to_string())?;
    let asset = vendor.join("marked.min.js");
    fs::write(&asset, "v15.0.12").map_err(|e| e.to_string())?;
    let digest = sha256_hex(b"v15.0.12");
    let manifest = root.join("vendored-js.toml");
    let manifest_text = format!(
        "[assets.marked]\npath = \"marked.min.js\"\nversion = \"15.0.12\"\nurl = \"https://example.invalid/marked\"\nsha256 = \"{digest}\"\n"
    );
    fs::write(&manifest, &manifest_text).map_err(|e| e.to_string())?;
    let verify_js = || !verify_vendored_js(&manifest, &vendor).0.is_empty();
    record_case(&mut failures, "js-clean", Ok(verify_js()), false);
    fs::write(&asset, "tampered").map_err(|e| e.to_string())?;
    record_case(&mut failures, "js-tampered", Ok(verify_js()), true);
    fs::write(&asset, "v15.0.12").map_err(|e| e.to_string())?;
    fs::write(vendor.join("new.min.js"), "x").map_err(|e| e.to_string())?;
    record_case(&mut failures, "js-untracked", Ok(verify_js()), true);
    if failures.is_empty() {
        println!("component-checksums self-test: ok (fails closed on planted violation)");
        Ok(ExitCode::SUCCESS)
    } else {
        for failure in &failures { eprintln!("self-test component-checksums: {failure}"); }
        eprintln!("component-checksums self-test: FAILED ({})", failures.len());
        Ok(ExitCode::FAILURE)
    }
}

fn bad_usage() -> ExitCode {
    eprintln!("check-component-checksums: {DOC}");
    ExitCode::from(2)
}
fn run() -> Result<ExitCode, String> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let args: Vec<String> = env::args().skip(1).collect();
    let mut toml_path = root.join("botserver/3rdparty.toml");
    let mut allowlist = root.join("scripts/component_checksums_allowlist.txt");
    let mut vendor_dir = root.join("botui/ui/suite/js/vendor");
    let mut js_manifest: Option<PathBuf> = None;
    let mut list = false;
    let mut selftest = false;
    let mut index = 0;
    while let Some(arg) = args.get(index) {
        let (flag, inline) = match arg.split_once('=') {
            Some((name, value)) => (name, Some(value.to_string())),
            None => (arg.as_str(), None),
        };
        match flag {
            "--toml" | "--allowlist" | "--js-manifest" | "--vendor-dir" => {
                let value = match inline {
                    Some(value) => value,
                    None => {
                        index += 1;
                        match args.get(index) {
                            Some(value) => value.clone(),
                            None => return Ok(bad_usage()),
                        }
                    }
                };
                match flag {
                    "--toml" => toml_path = PathBuf::from(value),
                    "--allowlist" => allowlist = PathBuf::from(value),
                    "--js-manifest" => js_manifest = Some(PathBuf::from(value)),
                    _ => vendor_dir = PathBuf::from(value),
                }
            }
            "--list" | "--self-test" => {
                if inline.is_some() { return Ok(bad_usage()); }
                if flag == "--list" { list = true; } else { selftest = true; }
            }
            "-h" | "--help" if inline.is_none() => {
                println!("{DOC}");
                return Ok(ExitCode::SUCCESS);
            }
            _ => return Ok(bad_usage()),
        }
        index += 1;
    }
    if selftest { return self_test(); }
    if let Some(manifest) = js_manifest {
        let (errors, count) = verify_vendored_js(&manifest, &vendor_dir);
        for error in &errors { println!("{error}"); }
        if !errors.is_empty() {
            println!("\n{} vendored JS integrity error(s)", errors.len());
            return Ok(ExitCode::FAILURE);
        }
        println!("ok: {count} vendored JS asset(s) match {}", manifest.display());
        return Ok(ExitCode::SUCCESS);
    }
    let outcome = run_checksums(&toml_path, &allowlist, list)?;
    for line in &outcome.lines { println!("{line}"); }
    Ok(if outcome.failed { ExitCode::FAILURE } else { ExitCode::SUCCESS })
}

fn main() -> ExitCode {
    match run() {
        Ok(code) => code,
        Err(error) => { eprintln!("check-component-checksums: {error}"); ExitCode::FAILURE }
    }
}
