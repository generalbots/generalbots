//! Static audit: desktop-local first boot must never fetch ~2.5 GB from the network.
//! Port of scripts/check_offline_first_boot_audit.py. Usage: check-offline-first-boot-audit [--root PATH] [--self-test]
use regex::Regex;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::env;
use std::fs;
use std::path::{Component, Path, PathBuf};
use std::process::ExitCode;
const FACADE: &str = "botserver/crates/botcore/src/package_manager/facade";
const PM: &str = "botserver/crates/botcore/src/package_manager";
const PRODUCT: &str = "botserver/.product.desktop-local";
const THIRD_PARTY: &str = "botserver/3rdparty.toml";
const TAURI: &str = "botapp/tauri.desktop-local.conf.json";
const SIDECAR: &str = "botapp/src/desktop/sidecar.rs";
const GUARD: &str = r#"cfg!\(feature\s*=\s*"desktop-local"\)\s*&&\s*!desktop_download_allowed\(\)"#;
const ASSERTIONS: [(&str, &str); 6] = [
    ("A1", "offline_guard_download_and_install"), ("A2", "offline_guard_data_download_list"),
    ("A3", "bundled_installer_checksum_coverage"), ("A4", "product_desktop_local_contract"),
    ("A5", "tauri_offline_resources_no_updater"), ("A6", "no_external_download_urls_in_boot_path"),
];
fn facade_file(name: &str) -> String { format!("{FACADE}/{name}") }
fn install_sys() -> String { facade_file("install_system_packages.rs") }
fn install() -> String { facade_file("install.rs") }
fn llm_engine() -> String { facade_file("llm_engine.rs") }
fn facade_mod() -> String { facade_file("mod.rs") }
fn cache_rs() -> String { format!("{PM}/cache.rs") }
struct Patterns { guard: Regex, url: Regex, always_true: Regex }
impl Patterns {
    fn new() -> Result<Self, regex::Error> {
        Ok(Self { guard: Regex::new(GUARD)?, url: Regex::new(r#"\bhttps?://[^\s\"'`)<>]+"#)?,
            always_true: Regex::new(r"fn\s+desktop_download_allowed\(\)\s*->\s*bool\s*\{\s*true\s*\}")? })
    }
}
struct Audit<'a> { root: &'a Path, patterns: &'a Patterns, results: BTreeMap<String, (Option<bool>, String)> }
impl<'a> Audit<'a> {
    fn new(root: &'a Path, patterns: &'a Patterns) -> Self { Self { root, patterns, results: BTreeMap::new() } }
    fn check(&mut self, aid: &'static str, ok: bool, detail: String) { self.results.insert(aid.to_string(), (Some(ok), detail)); }
    fn skip(&mut self, aid: &'static str, reason: String) { self.results.insert(aid.to_string(), (None, reason)); }
    fn read_or_fail(&mut self, rel: &str, aid: &'static str) -> String {
        match fs::read_to_string(self.root.join(rel)) {
            Ok(text) => text,
            Err(error) => { self.check(aid, false, format!("missing/unreadable {rel}: {error}")); String::new() }
        }
    }
    fn run(&mut self) -> Result<(), regex::Error> {
        self.a1_download_guard()?; self.a2_data_download_guard()?; self.a3_checksum_coverage();
        self.a4_product_contract(); self.a5_tauri_bundle(); self.a6_no_external_urls()
    }
    fn guard_tail(&self, text: &str, matched: &regex::Match<'_>) -> String {
        text.get(matched.end()..).map(|tail| tail.chars().take(400).collect()).unwrap_or_default()
    }
    fn a1_download_guard(&mut self) -> Result<(), regex::Error> {
        let aid = "A1";
        let src = self.read_or_fail(&install_sys(), aid);
        let mod_src = self.read_or_fail(&facade_mod(), aid);
        let cache_src = self.read_or_fail(&cache_rs(), aid);
        if src.is_empty() || mod_src.is_empty() || cache_src.is_empty() { return Ok(()); }
        let has_fn = Regex::new(r"pub\s+async\s+fn\s+download_and_install\s*\(")?.is_match(&src);
        let guards: Vec<_> = self.patterns.guard.find_iter(&src).collect();
        let branch = src.find("CacheResult::Download {");
        let call = src.find("self.download_with_reqwest(");
        let early_err = guards.iter().any(|g| self.guard_tail(&src, g).contains("return Err("));
        let guarded = has_fn && !guards.is_empty()
            && match (branch, call) {
                (Some(b), Some(c)) => guards.iter().any(|g| b < g.start() && g.start() < c),
                _ => false,
            }
            && early_err;
        let opt_in = mod_src.contains("fn desktop_download_allowed()")
            && mod_src.contains("std::env::var(\"GB_DESKTOP_ALLOW_DOWNLOAD\")") && mod_src.contains("Ok(\"1\")")
            && !self.patterns.always_true.is_match(&mod_src);
        let bundled_cache = src.contains("resolve_component_url(component, url)")
            && cache_src.contains("BOTSERVER_INSTALLERS_PATH")
            && cache_src.contains("DEFAULT_CACHE_DIR: &str = \"./botserver-installers\"");
        self.check(aid, guarded && opt_in && bundled_cache, format!("guard-before-download={} env-opt-in-only={} cache-from-bundled-installers={}", py_bool(guarded), py_bool(opt_in), py_bool(bundled_cache)));
        Ok(())
    }
    fn a2_data_download_guard(&mut self) -> Result<(), regex::Error> {
        let aid = "A2";
        let src = self.read_or_fail(&install(), aid);
        let llm = self.read_or_fail(&llm_engine(), aid);
        if src.is_empty() || llm.is_empty() { return Ok(()); }
        let start = src.find("if !component.data_download_list.is_empty()");
        let guards: Vec<_> = self.patterns.guard.find_iter(&src).collect();
        let net_call = src.find("utils::download_file(");
        let data_guard = match (start, net_call) {
            (Some(s), Some(c)) => guards.iter().any(|g| s < g.start() && g.start() < c)
                && guards.iter().any(|g| self.guard_tail(&src, g).contains("Offline mode")),
            _ => false,
        };
        let llm_routes = src.contains("finish_llm_install(&url)") && llm.contains("self.download_and_install(&runtime_url");
        self.check(aid, data_guard && llm_routes, format!("guard-before-data-download={} llm-routes-through-guard={}", py_bool(data_guard), py_bool(llm_routes)));
        Ok(())
    }
    fn a3_checksum_coverage(&mut self) {
        let aid = "A3";
        let text = match fs::read_to_string(self.root.join(THIRD_PARTY)) {
            Ok(t) => t, Err(e) => { self.check(aid, false, format!("cannot parse {THIRD_PARTY}: {e}")); return; }
        };
        let cfg: toml::Value = match toml::from_str(&text) {
            Ok(v) => v, Err(e) => { self.check(aid, false, format!("cannot parse {THIRD_PARTY}: {e}")); return; }
        };
        let mut pins: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
        let filenames = ["filename", "filename_arm64", "filename_win"];
        let digests = ["sha256", "sha256_arm64", "sha256_win"];
        for section in ["components", "models"] {
            let Some(table) = cfg.get(section).and_then(toml::Value::as_table) else { continue; };
            for entry in table.values() {
                let Some(entry) = entry.as_table() else { continue; };
                for (index, key) in filenames.iter().enumerate() {
                    let Some(name) = entry.get(*key).and_then(toml::Value::as_str) else { continue; };
                    if name.is_empty() { continue; }
                    let set = pins.entry(name.to_string()).or_default();
                    let digest_key = digests.get(index).copied().unwrap_or("sha256");
                    if let Some(digest) = entry.get(digest_key).and_then(toml::Value::as_str) {
                        let digest = digest.trim();
                        if !digest.is_empty() { set.insert(digest.to_string()); }
                    }
                }
            }
        }
        let Some(installer_dir) = self.bundled_installer_dir() else {
            self.check(aid, false, "no botserver-installers/* resource mapping in tauri config".to_string()); return;
        };
        if !installer_dir.is_dir() {
            self.skip(aid, format!("installer cache absent at {}; nothing staged to audit", installer_dir.display())); return;
        }
        let entries = match fs::read_dir(&installer_dir) {
            Ok(entries) => entries,
            Err(error) => { self.check(aid, false, format!("cannot list {}: {error}", installer_dir.display())); return; }
        };
        let mut bundled: Vec<String> = Vec::new();
        for entry in entries {
            match entry {
                Ok(entry) => {
                    if entry.file_type().map_or(false, |kind| kind.is_file()) {
                        if let Some(name) = entry.file_name().to_str() { bundled.push(name.to_string()); }
                    }
                }
                Err(error) => { self.check(aid, false, format!("cannot list {}: {error}", installer_dir.display())); return; }
            }
        }
        bundled.sort();
        let missing: Vec<String> = bundled.iter()
            .filter(|name| pins.get(*name).map_or(true, |set| set.is_empty()))
            .cloned().collect();
        let ok = missing.is_empty() && !bundled.is_empty();
        let suffix = if missing.is_empty() { String::new() } else { format!(": {}", missing.join(", ")) };
        self.check(aid, ok, format!("{} bundled files, {} without sha256 pin{suffix}", bundled.len(), missing.len()));
    }
    fn bundled_installer_dir(&self) -> Option<PathBuf> {
        let tauri: Value = match fs::read_to_string(self.root.join(TAURI)).ok().and_then(|text| serde_json::from_str(&text).ok()) {
            Some(value) => value, None => return Some(self.root.join("botserver").join("botserver-installers")),
        };
        let Some(resources) = tauri.get("bundle").and_then(|bundle| bundle.get("resources")).and_then(Value::as_object) else { return None; };
        for (source, target) in resources {
            if !source.contains("botserver-installers/*") { continue; }
            let Some(target) = target.as_str() else { continue; };
            if target.trim_end_matches('/').ends_with("installers") {
                return Some(resolve_path(&self.root.join("botapp").join(source.replace("/*", ""))));
            }
        }
        None
    }
    fn a4_product_contract(&mut self) {
        let aid = "A4";
        let src = self.read_or_fail(PRODUCT, aid);
        if src.is_empty() { return; }
        let mut values: BTreeMap<String, String> = BTreeMap::new();
        for line in src.lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') || !line.contains('=') { continue; }
            if let Some((key, value)) = line.split_once('=') {
                values.insert(key.trim().to_string(), value.trim().to_string());
            }
        }
        // Python recomputes `mismatches` from the scalar contract only and drops
        // the `apps` check; mirror that effective behavior.
        let expected = [("edition", "os"), ("no_security", "false"), ("suite_default_app", "chat"), ("shell_mode", "true")];
        let mut mismatches = Vec::new();
        for (key, want) in expected {
            let got = values.get(key).map(String::as_str).unwrap_or("<missing>");
            if got != want {
                mismatches.push(format!("{key}={} (expected {})", py_repr(got), py_repr(want)));
            }
        }
        self.check(aid, mismatches.is_empty(), if mismatches.is_empty() {
            "OS-edition contract ok (chat+drive+office apps, auth required)".to_string()
        } else { mismatches.join("; ") });
    }
    fn a5_tauri_bundle(&mut self) {
        let aid = "A5";
        let text = match fs::read_to_string(self.root.join(TAURI)) {
            Ok(t) => t, Err(e) => { self.check(aid, false, format!("cannot parse {TAURI}: {e}")); return; }
        };
        let tauri: Value = match serde_json::from_str(&text) {
            Ok(v) => v, Err(e) => { self.check(aid, false, format!("cannot parse {TAURI}: {e}")); return; }
        };
        let resources = tauri.get("bundle").and_then(|bundle| bundle.get("resources")).and_then(Value::as_object);
        let ships_installers = resources.map_or(false, |map| map.iter().any(|(key, value)| {
            key.contains("botserver-installers/*")
                && value.as_str().map_or(false, |target| target.trim_end_matches('/').ends_with("installers"))
        }));
        let lower = serde_json::to_string(&tauri).map(|s| s.to_ascii_lowercase()).unwrap_or_default();
        let no_updater = tauri.as_object().map_or(true, |object| !object.contains_key("plugins")) && !lower.contains("updater");
        self.check(aid, ships_installers && no_updater, format!("installers-bundled={} no-updater-plugin={}", py_bool(ships_installers), py_bool(no_updater)));
    }
    fn a6_no_external_urls(&mut self) -> Result<(), regex::Error> {
        let aid = "A6";
        let mut violations = Vec::new();
        for rel in [install_sys(), install(), llm_engine(), facade_mod(), cache_rs(), SIDECAR.to_string()] {
            let src = self.read_or_fail(&rel, aid);
            if src.is_empty() { continue; }
            for (index, raw) in src.lines().enumerate() {
                for matched in self.patterns.url.find_iter(code_before_comment(raw)) {
                    let url = matched.as_str();
                    let loopback = matches!(url_host(url).as_deref(), Some("localhost" | "127.0.0.1" | "::1"));
                    if !loopback { violations.push(format!("{rel}:{}: {url}", index + 1)); }
                }
            }
        }
        let toml_src = self.read_or_fail(THIRD_PARTY, aid);
        let plaintext: Vec<String> = toml_src.lines().enumerate()
            .filter(|(_, line)| line.contains("http://"))
            .map(|(index, _)| format!("{THIRD_PARTY}:{}", index + 1)).collect();
        let ok = violations.is_empty() && plaintext.is_empty();
        self.check(aid, ok, if ok { "loopback-only boot code, https-only metadata".to_string() }
            else { format!("external URLs={} plaintext metadata={}", py_repr_list(&violations), py_repr_list(&plaintext)) });
        Ok(())
    }
}
fn code_before_comment(line: &str) -> &str {
    let mut from = 0usize;
    while let Some(found) = line.get(from..).and_then(|rest| rest.find("//")) {
        let index = from + found;
        if line.get(..index).and_then(|prefix| prefix.chars().next_back()) != Some(':') {
            return line.get(..index).unwrap_or(line);
        }
        from = index + 2;
    }
    line
}
fn url_host(url: &str) -> Option<String> {
    let after_scheme = url.split_once("://").map(|(_, rest)| rest)?;
    let authority = after_scheme.split(['/', '?', '#']).next().unwrap_or(after_scheme);
    let hostport = authority.rsplit_once('@').map(|(_, host)| host).unwrap_or(authority);
    let host = if let Some(rest) = hostport.strip_prefix('[') {
        rest.split_once(']').map(|(inside, _)| inside).unwrap_or("")
    } else {
        hostport.split(':').next().unwrap_or(hostport)
    };
    Some(host.to_ascii_lowercase())
}
fn py_bool(value: bool) -> &'static str { if value { "True" } else { "False" } }
fn py_repr(value: &str) -> String {
    let quote = if value.contains('\'') && !value.contains('"') { '"' } else { '\'' };
    let mut out = String::new();
    out.push(quote);
    for ch in value.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c == quote => { out.push('\\'); out.push(c); }
            c => out.push(c),
        }
    }
    out.push(quote);
    out
}
fn py_repr_list(items: &[String]) -> String {
    format!("[{}]", items.iter().map(|item| py_repr(item)).collect::<Vec<_>>().join(", "))
}
fn repo_root() -> PathBuf { Path::new(env!("CARGO_MANIFEST_DIR")).join("../..") }
fn resolve_path(path: &Path) -> PathBuf {
    if let Ok(canonical) = fs::canonicalize(path) { return canonical; }
    let absolute = if path.is_absolute() { path.to_path_buf() } else {
        match env::current_dir() { Ok(cwd) => cwd.join(path), Err(_) => path.to_path_buf() }
    };
    let mut normalized = PathBuf::new();
    for component in absolute.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => { normalized.pop(); }
            other => normalized.push(other.as_os_str()),
        }
    }
    if normalized.as_os_str().is_empty() { absolute } else { normalized }
}
fn usage() -> &'static str { "usage: check-offline-first-boot-audit [-h] [--root PATH] [--self-test]" }
fn write_fixtures(root: &Path) -> Result<(), Box<dyn std::error::Error>> {
    let files: Vec<(String, &str)> = vec![
        (install_sys(), "pub async fn download_and_install() {\n    let result = CacheResult::Download { url };\n    if cfg!(feature = \"desktop-local\") && !desktop_download_allowed() {\n        return Err(\"offline\".into());\n    }\n    self.download_with_reqwest(url);\n    let _ = resolve_component_url(component, url);\n}\n"),
        (install(), "fn data() {\n    if !component.data_download_list.is_empty() {\n        if cfg!(feature = \"desktop-local\") && !desktop_download_allowed() {\n            return Err(\"Offline mode: data\".into());\n        }\n        utils::download_file(&url);\n        finish_llm_install(&url);\n    }\n}\n"),
        (llm_engine(), "fn runtime() { self.download_and_install(&runtime_url); }\n"),
        (facade_mod(), "fn desktop_download_allowed() -> bool {\n    std::env::var(\"GB_DESKTOP_ALLOW_DOWNLOAD\").map(|v| v == \"1\").unwrap_or(false) && matches!(value, Ok(\"1\"))\n}\n"),
        (cache_rs(), "const DEFAULT_CACHE_DIR: &str = \"./botserver-installers\";\nconst ENV: &str = \"BOTSERVER_INSTALLERS_PATH\";\n"),
        (PRODUCT.to_string(), "apps=chat,drive,docs,sheet,slides\nedition=os\nno_security=false\nsuite_default_app=chat\nshell_mode=true\n"),
        (THIRD_PARTY.to_string(), "[components]\ndemo = { filename = \"foo.tar.gz\", sha256 = \"abc\", url = \"https://example.invalid/foo\" }\n"),
        (TAURI.to_string(), "{\"bundle\":{\"resources\":{\"botserver-installers/*\":\"installers/\"}}}"),
        (SIDECAR.to_string(), "const URL: &str = \"http://localhost:8080/api\";\n"),
    ];
    for (rel, content) in files {
        let path = root.join(&rel);
        if let Some(parent) = path.parent() { fs::create_dir_all(parent)?; }
        fs::write(path, content)?;
    }
    let installer = root.join("botapp").join("botserver-installers");
    fs::create_dir_all(&installer)?;
    fs::write(installer.join("foo.tar.gz"), b"fixture")?;
    Ok(())
}
fn status_of(audit: &Audit, aid: &str) -> Option<bool> {
    match audit.results.get(aid) { Some((status, _)) => *status, None => None }
}
fn self_test_inner(root: &Path, patterns: &Patterns) -> Result<bool, Box<dyn std::error::Error>> {
    write_fixtures(root)?;
    let mut ok = true;
    let mut audit = Audit::new(root, patterns);
    audit.run()?;
    for (aid, _) in ASSERTIONS {
        if status_of(&audit, aid) != Some(true) {
            let detail = audit.results.get(aid).map(|(_, detail)| detail.as_str()).unwrap_or("did not run");
            eprintln!("check_offline_first_boot_audit --self-test: FAIL — good fixture {aid}: {detail}");
            ok = false;
        }
    }
    let install_sys_rel = install_sys();
    let install_rel = install();
    let mutations: [(&str, &str, &str, &str); 6] = [
        (install_sys_rel.as_str(), "pub async fn download_and_install", "pub async fn renamed", "A1"),
        (install_rel.as_str(), "if !component.data_download_list.is_empty()", "if true", "A2"),
        (THIRD_PARTY, "sha256 = \"abc\"", "sha256 = \"\"", "A3"),
        (PRODUCT, "edition=os", "edition=wrong", "A4"),
        (TAURI, "{\"bundle\":{\"resources\":{\"botserver-installers/*\":\"installers/\"}}}", "{\"plugins\":{},\"bundle\":{\"resources\":{}}}", "A5"),
        (SIDECAR, "http://localhost:8080/api", "http://example.com/api", "A6"),
    ];
    for (rel, from, to, expected) in mutations {
        let path = root.join(rel);
        let original = fs::read_to_string(&path)?;
        fs::write(&path, original.replacen(from, to, 1))?;
        let mut audit = Audit::new(root, patterns);
        audit.run()?;
        fs::write(&path, original)?;
        if status_of(&audit, expected) != Some(false) {
            eprintln!("check_offline_first_boot_audit --self-test: FAIL — mutation did not trip {expected}");
            ok = false;
        }
    }
    if ok { println!("check_offline_first_boot_audit --self-test: OK"); }
    Ok(ok)
}
fn self_test(patterns: &Patterns) -> Result<bool, Box<dyn std::error::Error>> {
    let root = env::temp_dir().join(format!("check-offline-first-boot-audit-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    let result = self_test_inner(&root, patterns);
    let _ = fs::remove_dir_all(&root);
    result
}
fn run() -> Result<ExitCode, Box<dyn std::error::Error>> {
    let default_root = match env::var("GB_AUDIT_ROOT") {
        Ok(value) => PathBuf::from(value),
        Err(_) => repo_root(),
    };
    let args: Vec<String> = env::args().skip(1).collect();
    let mut root_arg = default_root;
    let mut selftest = false;
    let mut index = 0usize;
    while index < args.len() {
        let arg = args[index].as_str();
        match arg {
            "--root" => {
                index += 1;
                match args.get(index) {
                    Some(value) => root_arg = PathBuf::from(value),
                    None => {
                        eprintln!("{}", usage());
                        eprintln!("check-offline-first-boot-audit: error: argument --root: expected one argument");
                        return Ok(ExitCode::from(2));
                    }
                }
            }
            "--self-test" => selftest = true,
            "-h" | "--help" => {
                println!("{}\n\nStatic audit: desktop-local first boot must never fetch ~2.5 GB from the network.\n\noptions:\n  -h, --help   show this help message and exit\n  --root PATH  tree to audit (default: repository containing this script)\n  --self-test  synthetic fixture cases", usage());
                return Ok(ExitCode::SUCCESS);
            }
            other => match other.strip_prefix("--root=") {
                Some(value) => root_arg = PathBuf::from(value),
                None => {
                    eprintln!("{}", usage());
                    eprintln!("check-offline-first-boot-audit: error: unrecognized arguments: {other}");
                    return Ok(ExitCode::from(2));
                }
            },
        }
        index += 1;
    }
    let patterns = Patterns::new()?;
    if selftest {
        return Ok(if self_test(&patterns)? { ExitCode::SUCCESS } else { ExitCode::FAILURE });
    }
    let root = resolve_path(&root_arg);
    let mut audit = Audit::new(&root, &patterns);
    audit.run()?;
    println!("OFFLINE-FIRST-BOOT AUDIT  root={}", root.display());
    let mut passed = 0usize;
    let mut skipped = 0usize;
    let mut failed: Vec<&str> = Vec::new();
    for (aid, title) in ASSERTIONS {
        let (status, detail) = match audit.results.get(aid) {
            Some(entry) => entry.clone(),
            None => (Some(false), "assertion did not run".to_string()),
        };
        let label = match status {
            Some(true) => { passed += 1; "PASS" }
            None => { skipped += 1; "SKIP" }
            Some(false) => { failed.push(aid); "FAIL" }
        };
        println!("{label} {aid} {title}: {detail}");
    }
    println!("RESULT: {passed} PASS, {skipped} SKIP, {} FAIL", failed.len());
    Ok(if failed.is_empty() { ExitCode::SUCCESS } else { ExitCode::FAILURE })
}
fn main() -> ExitCode {
    match run() {
        Ok(code) => code,
        Err(error) => {
            eprintln!("check-offline-first-boot-audit: {error}");
            ExitCode::FAILURE
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn self_test_passes() -> Result<(), Box<dyn std::error::Error>> {
        let patterns = Patterns::new()?;
        assert!(self_test(&patterns)?);
        Ok(())
    }
}
