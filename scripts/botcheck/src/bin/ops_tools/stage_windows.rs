use super::util::{
    normalize_long_equals, parse_i64, py_repr_str, repo_root, sha256_file, take_value,
};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread;
use std::time::Duration;
use url::Url;

const SUMS_NAME: &str = "SHA256SUMS-windows-installers";

struct Asset {
    key: String,
    filename: String,
    url: String,
    digest: String,
    pinned: bool,
}

fn exclude_reason(key: &str) -> Option<&'static str> {
    match key {
        "alm" => Some("Forgejo publishes no Windows asset (manifest v17: Linux only)"),
        "alm_ci" => Some("Forgejo runner publishes no Windows asset (manifest: Linux only)"),
        "libpq_win" => Some("url_win (17.4) and filename_win (18.6) disagree; the workflow stages the pinned 17.4 runtime DLLs and `tables` the 18.6 ZIP"),
        "botmodels" => Some("url_win carries an unresolved {tag} placeholder resolved at install time; optional wizard-only component"),
        "llm_win_cpu_arm64" => Some("ARM64 build; this MSI targets x86_64"),
        "llm_win_cuda12" | "llm_win_cuda13" | "llm_win_vulkan" => Some("GPU-only llama.cpp build; Lite ships CPU-only inference"),
        "cudart_win_cuda12" | "cudart_win_cuda13" => Some("CUDA runtime for an excluded GPU build (~30 MB, unused)"),
        _ => None,
    }
}

fn skip_reason(section: &str, key: &str) -> Option<&'static str> {
    if let Some(reason) = exclude_reason(key) {
        return Some(reason);
    }
    if section != "components" {
        return None;
    }
    if key.starts_with("llm_linux")
        || key.starts_with("llm_macos")
        || key == "llm"
        || key == "llm_linux_s390x"
    {
        return Some("Linux/macOS-only llama.cpp build");
    }
    if key.ends_with("_cached") {
        return Some("Linux bundled cache copy; no Windows build");
    }
    None
}

fn toml_get<'a>(value: &'a toml::Value, key: &str) -> Option<&'a toml::Value> {
    match value {
        toml::Value::Table(table) => table.get(key),
        _ => None,
    }
}

fn toml_truthy(value: Option<&toml::Value>) -> bool {
    match value {
        None => false,
        Some(toml::Value::Boolean(v)) => *v,
        Some(toml::Value::Integer(v)) => *v != 0,
        Some(toml::Value::Float(v)) => *v != 0.0,
        Some(toml::Value::String(v)) => !v.is_empty(),
        Some(toml::Value::Array(v)) => !v.is_empty(),
        Some(toml::Value::Table(v)) => !v.is_empty(),
        Some(toml::Value::Datetime(_)) => true,
    }
}

fn toml_py_str(value: Option<&toml::Value>) -> String {
    match value {
        None => String::new(),
        Some(toml::Value::String(v)) => v.clone(),
        Some(toml::Value::Integer(v)) => v.to_string(),
        Some(toml::Value::Float(v)) => format!("{}", v),
        Some(toml::Value::Boolean(v)) => {
            if *v {
                "True".to_string()
            } else {
                "False".to_string()
            }
        }
        Some(other) => format!("{:?}", other),
    }
}

fn sorted_section_keys(section: &toml::Value) -> Vec<String> {
    let mut keys: Vec<String> = match section {
        toml::Value::Table(table) => table.keys().cloned().collect(),
        _ => Vec::new(),
    };
    keys.sort();
    keys
}

fn url_path_name(url: &str) -> String {
    let path = match Url::parse(url) {
        Ok(parsed) => parsed.path().to_string(),
        Err(_) => url
            .split('?')
            .next()
            .unwrap_or(url)
            .rsplit('/')
            .next()
            .unwrap_or("")
            .to_string(),
    };
    Path::new(&path)
        .file_name()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_default()
}

fn select(manifest: &Path) -> Result<(Vec<Asset>, Vec<String>, BTreeMap<String, String>), String> {
    let text = fs::read_to_string(manifest).map_err(|e| e.to_string())?;
    let document: toml::Value = toml::from_str(&text).map_err(|e| e.to_string())?;
    let mut assets: Vec<Asset> = Vec::new();
    let mut warnings: Vec<String> = Vec::new();
    let mut skipped: BTreeMap<String, String> = BTreeMap::new();
    let mut seen: HashMap<String, String> = HashMap::new();
    for section_name in ["components", "models"] {
        let section = match toml_get(&document, section_name) {
            Some(value) => value,
            None => continue,
        };
        for key in sorted_section_keys(section) {
            let entry = match toml_get(section, &key) {
                Some(toml::Value::Table(_)) => {
                    let value = toml_get(section, &key).cloned().unwrap_or(toml::Value::Boolean(false));
                    value
                }
                _ => continue,
            };
            if let Some(reason) = skip_reason(section_name, &key) {
                skipped.insert(key, reason.to_string());
                continue;
            }
            let win = section_name == "components" && toml_truthy(toml_get(&entry, "url_win"));
            let url_value = if win {
                toml_get(&entry, "url_win")
            } else {
                toml_get(&entry, "url")
            };
            let url = match url_value {
                Some(toml::Value::String(s)) if s.starts_with("https://") => s.clone(),
                _ => {
                    return Err(format!(
                        "{}.{}: missing or non-https Windows URL",
                        section_name, key
                    ))
                }
            };
            let filename_value = if win {
                toml_get(&entry, "filename_win")
            } else {
                toml_get(&entry, "filename")
            };
            let mut filename = match filename_value {
                Some(toml::Value::String(s)) => s.clone(),
                _ => String::new(),
            };
            let simple = !filename.is_empty()
                && !filename.contains('/')
                && filename != "."
                && filename != ".."
                && !filename.contains('\0');
            if !simple {
                filename = url_path_name(&url);
            }
            if filename.is_empty() || filename.contains("..") {
                return Err(format!("{}.{}: unsafe filename", section_name, key));
            }
            let digest_value = if win {
                toml_get(&entry, "sha256_win")
            } else {
                toml_get(&entry, "sha256")
            };
            let digest = toml_py_str(digest_value).trim().to_lowercase();
            let pinned = !digest.is_empty();
            if pinned
                && (digest.chars().count() != 64
                    || !digest
                        .chars()
                        .all(|c| c.is_ascii_hexdigit() && (c.is_ascii_digit() || c.is_ascii_lowercase())))
            {
                return Err(format!(
                    "{}.{}: invalid SHA-256 pin {}",
                    section_name,
                    key,
                    py_repr_str(&digest)
                ));
            }
            if !pinned {
                warnings.push(format!(
                    "{}.{} ({}): empty upstream SHA-256; recorded unpinned",
                    section_name, key, filename
                ));
            }
            if let Some(previous) = seen.get(&filename) {
                if previous != &url {
                    return Err(format!(
                        "filename collision for {}: {} vs {}",
                        filename, previous, url
                    ));
                }
            }
            seen.insert(filename.clone(), url.clone());
            assets.push(Asset {
                key,
                filename,
                url,
                digest,
                pinned,
            });
        }
    }
    let staged_keys: HashSet<String> = assets.iter().map(|a| a.key.clone()).collect();
    let mut missing: Vec<String> = Vec::new();
    for section_name in ["components", "models"] {
        let section = match toml_get(&document, section_name) {
            Some(value) => value,
            None => continue,
        };
        for key in sorted_section_keys(section) {
            let entry = match toml_get(section, &key) {
                Some(toml::Value::Table(_)) => match toml_get(section, &key) {
                    Some(v) => v,
                    None => continue,
                },
                _ => continue,
            };
            if skip_reason(section_name, &key).is_some() {
                continue;
            }
            if (toml_truthy(toml_get(entry, "url_win")) || toml_truthy(toml_get(entry, "url")))
                && !staged_keys.contains(&key)
            {
                missing.push(format!("{}.{}", section_name, key));
            }
        }
    }
    if !missing.is_empty() {
        return Err(format!("in-scope entries not staged: {}", missing.join(", ")));
    }
    if assets.is_empty() {
        return Err(
            "no Windows assets selected; check the manifest and exclusions".to_string(),
        );
    }
    Ok((assets, warnings, skipped))
}

fn stage(asset: &Asset, cache: &Path, retries: i64, timeout: i64) -> Result<String, String> {
    let target = cache.join(&asset.filename);
    if target.is_file() {
        if !asset.pinned {
            return Ok("cached".to_string());
        }
        if sha256_file(&target)? == asset.digest {
            return Ok("cached".to_string());
        }
    }
    let part = cache.join(format!("{}.part", asset.filename));
    let mut last: Option<String> = None;
    let attempts = retries.max(0);
    for attempt in 1..=attempts {
        let mut cmd = Command::new("curl");
        cmd.arg("-fsSL")
            .arg("--max-time")
            .arg(timeout.to_string())
            .arg("-A")
            .arg("generalbots-windows-stager/1")
            .arg("-o")
            .arg(&part)
            .arg(&asset.url)
            .stdout(Stdio::null())
            .stderr(Stdio::piped());
        let download = match cmd.output() {
            Ok(output) => {
                if output.status.success() {
                    Ok(())
                } else {
                    let err = String::from_utf8_lossy(&output.stderr).trim().to_string();
                    Err(if err.is_empty() {
                        "URLError".to_string()
                    } else {
                        err
                    })
                }
            }
            Err(error) => Err(error.to_string()),
        };
        match download {
            Ok(()) => match sha256_file(&part) {
                Ok(actual) => {
                    if asset.pinned && actual != asset.digest {
                        last = Some(format!(
                            "SHA-256 mismatch; manifest {}, download {}",
                            asset.digest, actual
                        ));
                        let _ = fs::remove_file(&part);
                    } else {
                        match fs::rename(&part, &target) {
                            Ok(()) => return Ok("downloaded".to_string()),
                            Err(error) => {
                                last = Some(error.to_string());
                                let _ = fs::remove_file(&part);
                            }
                        }
                    }
                }
                Err(error) => {
                    last = Some(error);
                    let _ = fs::remove_file(&part);
                }
            },
            Err(error) => {
                last = Some(error);
                let _ = fs::remove_file(&part);
            }
        }
        if attempt < attempts {
            let exponent = attempt.min(20) as u32;
            let wait = 2u64.saturating_pow(exponent).min(10);
            thread::sleep(Duration::from_secs(wait));
        }
    }
    Err(format!(
        "failed to stage {} after {} attempts: {}",
        asset.filename,
        retries,
        last.unwrap_or_else(|| "None".to_string())
    ))
}

fn write_sums(cache: &Path) -> Result<(), String> {
    let entries = fs::read_dir(cache).map_err(|e| e.to_string())?;
    let mut names: Vec<String> = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_file() {
            let name = entry.file_name().to_string_lossy().to_string();
            if name != SUMS_NAME {
                names.push(name);
            }
        }
    }
    names.sort();
    let mut lines: Vec<String> = Vec::new();
    for name in names {
        let digest = sha256_file(&cache.join(&name))?;
        lines.push(format!("{}  {}", digest, name));
    }
    let payload = format!("{}\n", lines.join("\n"));
    fs::write(cache.join(SUMS_NAME), payload).map_err(|e| e.to_string())
}

fn check(cache: &Path, assets: &[Asset]) -> i32 {
    let mut errors: Vec<String> = Vec::new();
    let mut files: HashSet<String> = HashSet::new();
    if cache.is_dir() {
        if let Ok(entries) = fs::read_dir(cache) {
            for entry in entries.flatten() {
                let path = entry.path();
                if path.is_file() {
                    files.insert(entry.file_name().to_string_lossy().to_string());
                }
            }
        }
    }
    for asset in assets {
        if !files.contains(&asset.filename) {
            errors.push(format!(
                "missing asset: {} ({})",
                asset.filename, asset.key
            ));
        } else if asset.pinned {
            match sha256_file(&cache.join(&asset.filename)) {
                Ok(actual) => {
                    if actual != asset.digest {
                        errors.push(format!(
                            "SHA-256 mismatch: {} ({})",
                            asset.filename, asset.key
                        ));
                    }
                }
                Err(error) => errors.push(error),
            }
        }
    }
    if !files.contains(SUMS_NAME) {
        errors.push(format!("missing checksum file: {}", SUMS_NAME));
    } else if let Ok(text) = fs::read_to_string(cache.join(SUMS_NAME)) {
        let mut listed: Vec<(String, String)> = Vec::new();
        for line in text.lines() {
            match line.split_once("  ") {
                Some((digest, name)) => {
                    if let Some(existing) = listed.iter_mut().find(|(n, _)| n == name) {
                        existing.1 = digest.to_string();
                    } else {
                        listed.push((name.to_string(), digest.to_string()));
                    }
                }
                None => errors.push(format!(
                    "malformed checksum line: {}",
                    py_repr_str(line)
                )),
            }
        }
        let listed_names: HashSet<String> = listed.iter().map(|(n, _)| n.clone()).collect();
        let mut listed_missing: Vec<String> = listed_names
            .difference(&files)
            .cloned()
            .collect();
        listed_missing.sort();
        for name in listed_missing {
            errors.push(format!("sum lists a missing file: {}", name));
        }
        let mut absent: Vec<String> = files
            .difference(&listed_names)
            .filter(|name| name.as_str() != SUMS_NAME)
            .cloned()
            .collect();
        absent.sort();
        for name in absent {
            errors.push(format!("file absent from {}: {}", SUMS_NAME, name));
        }
        for (name, digest) in &listed {
            if files.contains(name) {
                match sha256_file(&cache.join(name)) {
                    Ok(actual) => {
                        if &actual != digest {
                            errors.push(format!(
                                "checksum mismatch in {}: {}",
                                SUMS_NAME, name
                            ));
                        }
                    }
                    Err(error) => errors.push(error),
                }
            }
        }
    }
    if !errors.is_empty() {
        println!(
            "CHECK FAILED: {} problem(s) in {}",
            errors.len(),
            cache.display()
        );
        for error in &errors {
            println!("  - {}", error);
        }
        return 1;
    }
    println!(
        "CHECK OK: {} assets and {} verified in {}",
        assets.len(),
        SUMS_NAME,
        cache.display()
    );
    0
}

pub fn stage_windows_installers_main(raw_args: Vec<String>) -> i32 {
    let args = normalize_long_equals(raw_args);
    let root = repo_root();
    let mut manifest = root.join("botserver/3rdparty.toml");
    let mut cache = root.join("botserver/botserver-installers");
    let mut check_only = false;
    let mut retries: i64 = 3;
    let mut timeout: i64 = 120;
    let mut i = 0usize;
    while i < args.len() {
        let arg = args[i].as_str();
        match arg {
            "--check" => check_only = true,
            "--manifest" => match take_value(&args, &mut i, arg) {
                Ok(v) => manifest = PathBuf::from(v),
                Err(msg) => { eprintln!("stage_windows_installers.py: error: {}", msg); return 2; }
            },
            "--cache" => match take_value(&args, &mut i, arg) {
                Ok(v) => cache = PathBuf::from(v),
                Err(msg) => { eprintln!("stage_windows_installers.py: error: {}", msg); return 2; }
            },
            "--retries" => match take_value(&args, &mut i, arg) {
                Ok(v) => match parse_i64(&v, "--retries") {
                    Ok(n) => retries = n,
                    Err(msg) => { eprintln!("stage_windows_installers.py: error: {}", msg); return 2; }
                },
                Err(msg) => { eprintln!("stage_windows_installers.py: error: {}", msg); return 2; }
            },
            "--timeout" => match take_value(&args, &mut i, arg) {
                Ok(v) => match parse_i64(&v, "--timeout") {
                    Ok(n) => timeout = n,
                    Err(msg) => { eprintln!("stage_windows_installers.py: error: {}", msg); return 2; }
                },
                Err(msg) => { eprintln!("stage_windows_installers.py: error: {}", msg); return 2; }
            },
            _ => {
                eprintln!("stage_windows_installers.py: error: unrecognized arguments: {}", arg);
                return 2;
            }
        }
        i += 1;
    }
    let (assets, warnings, skipped) = match select(&manifest) {
        Ok(selected) => selected,
        Err(error) => {
            println!("error: cannot select Windows assets: {}", error);
            return 1;
        }
    };
    if check_only {
        return check(&cache, &assets);
    }
    if let Err(error) = fs::create_dir_all(&cache) {
        println!("error: staging failed: {}", error);
        return 1;
    }
    let mut statuses: Vec<(String, String)> = Vec::new();
    for asset in &assets {
        match stage(asset, &cache, retries, timeout) {
            Ok(status) => statuses.push((asset.filename.clone(), status)),
            Err(error) => {
                println!("error: staging failed: {}", error);
                return 1;
            }
        }
    }
    if let Err(error) = write_sums(&cache) {
        println!("error: staging failed: {}", error);
        return 1;
    }
    let mut total: u64 = 0;
    for asset in &assets {
        total = total.saturating_add(
            fs::metadata(cache.join(&asset.filename))
                .map(|m| m.len())
                .unwrap_or(0),
        );
    }
    println!(
        "Windows offline payload: {} assets, {:.2} GB -> {}",
        assets.len(),
        total as f64 / 1e9,
        cache.display()
    );
    for asset in &assets {
        let size = fs::metadata(cache.join(&asset.filename))
            .map(|m| m.len() as f64 / 1e6)
            .unwrap_or(0.0);
        let status = statuses
            .iter()
            .find(|(name, _)| name == &asset.filename)
            .map(|(_, status)| status.as_str())
            .unwrap_or("");
        let prefix: String = asset.digest.chars().take(12).collect();
        let shown = if prefix.is_empty() {
            "UNPINNED".to_string()
        } else {
            prefix
        };
        println!(
            "  {:<10} {:>9.1} MB  {}  {}",
            status, size, asset.filename, shown
        );
    }
    for warning in &warnings {
        println!("WARN {}", warning);
    }
    println!(
        "Excluded {} manifest entries (no Windows build, non-x64 or GPU-only)\nWrote {}",
        skipped.len(),
        cache.join(SUMS_NAME).display()
    );
    0
}
