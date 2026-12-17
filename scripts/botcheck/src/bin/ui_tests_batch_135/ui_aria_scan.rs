use super::support::repo_root;
use super::ui_aria_harness::OBSERVED_KEYS;
use regex::Regex;
use std::collections::{BTreeSet, HashMap};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

#[derive(Debug, Default)]
pub struct Metrics {
    pub files_scanned: usize,
    pub html_files: usize,
    pub js_files: usize,
    pub vendor_files: usize,
    pub top_segments: usize,
    pub aria_live_mentions: usize,
    pub aria_live_files: usize,
    pub aria_live_declarations: usize,
    pub live_polite: usize,
    pub live_assertive: usize,
    pub live_off: usize,
    pub role_status: usize,
    pub role_alert: usize,
    pub role_log: usize,
    pub role_status_alert_files: usize,
    pub data_i18n_attrs: usize,
    pub html_with_i18n: usize,
    pub gbt_calls: usize,
    pub js_with_gbt: usize,
    pub dynamic_writes: usize,
    pub writes_in_region_files: usize,
    pub writes_outside_region_files: usize,
    pub files_with_writes_no_region: usize,
}

impl Metrics {
    pub fn get(&self, key: &str) -> Option<usize> {
        match key {
            "filesScanned" => Some(self.files_scanned),
            "htmlFiles" => Some(self.html_files),
            "jsFiles" => Some(self.js_files),
            "vendorFiles" => Some(self.vendor_files),
            "topSegments" => Some(self.top_segments),
            "ariaLiveMentions" => Some(self.aria_live_mentions),
            "ariaLiveFiles" => Some(self.aria_live_files),
            "ariaLiveDeclarations" => Some(self.aria_live_declarations),
            "livePolite" => Some(self.live_polite),
            "liveAssertive" => Some(self.live_assertive),
            "liveOff" => Some(self.live_off),
            "roleStatus" => Some(self.role_status),
            "roleAlert" => Some(self.role_alert),
            "roleLog" => Some(self.role_log),
            "roleStatusAlertFiles" => Some(self.role_status_alert_files),
            "dataI18nAttrs" => Some(self.data_i18n_attrs),
            "htmlWithI18n" => Some(self.html_with_i18n),
            "gbTCalls" => Some(self.gbt_calls),
            "jsWithGbt" => Some(self.js_with_gbt),
            "dynamicWrites" => Some(self.dynamic_writes),
            "writesInRegionFiles" => Some(self.writes_in_region_files),
            "writesOutsideRegionFiles" => Some(self.writes_outside_region_files),
            "filesWithWritesNoRegion" => Some(self.files_with_writes_no_region),
            _ => None,
        }
    }
}

struct Patterns {
    live_token: Regex,
    live_decl: Regex,
    role_decl: Regex,
    i18n_attr: Regex,
    gbt_call: Regex,
    write: Regex,
    write_bracket: Regex,
}

fn compiled(pattern: &str, label: &str) -> Option<Regex> {
    match Regex::new(pattern) {
        Ok(rx) => Some(rx),
        Err(error) => {
            assert!(false, "{label}: bad regex {pattern}: {error}");
            None
        }
    }
}

fn patterns() -> Option<Patterns> {
    Some(Patterns {
        live_token: compiled(r"\baria-live\b", "liveToken")?,
        live_decl: compiled(
            r#"(?i)\baria-live\s*=\s*"(polite|assertive|off)"|\baria-live\s*=\s*'(polite|assertive|off)'|["']aria-live["']\s*:\s*["'](polite|assertive|off)["']|setAttribute\(\s*["']aria-live["']\s*,\s*["'](polite|assertive|off)["']"#,
            "liveDecl",
        )?,
        role_decl: compiled(
            r#"(?i)\brole\s*=\s*"(status|alert|log)"|\brole\s*=\s*'(status|alert|log)'|["']role["']\s*:\s*["'](status|alert|log)["']|setAttribute\(\s*["']role["']\s*,\s*["'](status|alert|log)["']"#,
            "roleDecl",
        )?,
        i18n_attr: compiled(
            r#"(?i)\bdata-i18n(?:-[a-z-]+)?\s*=\s*(?:"[^"']+"|'[^"']+')"#,
            "i18nAttr",
        )?,
        gbt_call: compiled(
            r#"\bgbT\s*\(\s*(?:"[a-z0-9][a-z0-9._-]*"|'[a-z0-9][a-z0-9._-]*')"#,
            "gbtCall",
        )?,
        write: compiled(r"\.(?:textContent|innerText|innerHTML)\s*\+?=", "write")?,
        write_bracket: compiled(
            r#"\[\s*["'](?:textContent|innerText|innerHTML)["']\s*\]\s*\+?="#,
            "writeBracket",
        )?,
    })
}

struct SourcePath {
    rel: String,
    ext: &'static str,
    vendor: bool,
    path: PathBuf,
}

fn collect_sources(dir: &Path, rel_prefix: &str, out: &mut Vec<SourcePath>) {
    let entries = match fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(_) => return,
    };
    let mut children: Vec<(String, PathBuf)> = entries
        .flatten()
        .map(|entry| {
            (
                entry.file_name().to_string_lossy().into_owned(),
                entry.path(),
            )
        })
        .collect();
    children.sort_by(|a, b| a.0.cmp(&b.0));
    for (name, path) in children {
        let rel = if rel_prefix.is_empty() {
            name.clone()
        } else {
            format!("{rel_prefix}/{name}")
        };
        if path.is_dir() {
            if name != "tests" {
                collect_sources(&path, &rel, out);
            }
            continue;
        }
        if !path.is_file() {
            continue;
        }
        let ext = if name.ends_with(".html") {
            ".html"
        } else if name.ends_with(".js") {
            ".js"
        } else {
            continue;
        };
        let vendor = rel.split('/').any(|part| part == "vendor");
        out.push(SourcePath {
            rel,
            ext,
            vendor,
            path,
        });
    }
}

fn read_lossy(path: &Path) -> Option<String> {
    match fs::read(path) {
        Ok(bytes) => Some(String::from_utf8_lossy(&bytes).into_owned()),
        Err(error) => {
            assert!(false, "{}: {error}", path.display());
            None
        }
    }
}

fn map_value(values: &HashMap<String, usize>, key: &str) -> usize {
    match values.get(key) {
        Some(value) => *value,
        None => 0,
    }
}

fn count(rx: &Regex, text: &str) -> usize {
    rx.find_iter(text).count()
}

fn values(rx: &Regex, text: &str) -> HashMap<String, usize> {
    let mut out = HashMap::new();
    for caps in rx.captures_iter(text) {
        let mut chosen = "other";
        for index in 1..=4 {
            if let Some(found) = caps.get(index) {
                chosen = found.as_str();
                break;
            }
        }
        let key = chosen.to_lowercase();
        *out.entry(key).or_insert(0) += 1;
    }
    out
}

fn compute_metrics() -> Metrics {
    let mut metrics = Metrics::default();
    let patterns = match patterns() {
        Some(patterns) => patterns,
        None => return metrics,
    };
    let suite_root = repo_root().join("botui/ui/suite");
    let mut sources = Vec::new();
    collect_sources(&suite_root, "", &mut sources);
    let mut segments = BTreeSet::new();
    for source in sources {
        let text = match read_lossy(&source.path) {
            Some(text) => text,
            None => continue,
        };
        let live_vals = values(&patterns.live_decl, &text);
        let role_vals = values(&patterns.role_decl, &text);
        let live_count = map_value(&live_vals, "polite")
            + map_value(&live_vals, "assertive")
            + map_value(&live_vals, "off")
            + map_value(&live_vals, "other");
        let status_count = map_value(&role_vals, "status");
        let alert_count = map_value(&role_vals, "alert");
        let log_count = map_value(&role_vals, "log");
        let has_region = live_count > 0 || status_count > 0 || alert_count > 0;
        let writes = count(&patterns.write, &text) + count(&patterns.write_bracket, &text);
        let i18n = count(&patterns.i18n_attr, &text);
        let gbt = count(&patterns.gbt_call, &text);
        let segment = match source.rel.split('/').next() {
            Some(segment) => segment.to_string(),
            None => String::new(),
        };
        segments.insert(segment);

        metrics.files_scanned += 1;
        if source.ext == ".html" {
            metrics.html_files += 1;
        } else {
            metrics.js_files += 1;
        }
        if source.vendor {
            metrics.vendor_files += 1;
        }
        let mentions = count(&patterns.live_token, &text);
        metrics.aria_live_mentions += mentions;
        if mentions > 0 {
            metrics.aria_live_files += 1;
        }
        metrics.aria_live_declarations += live_count;
        metrics.live_polite += map_value(&live_vals, "polite");
        metrics.live_assertive += map_value(&live_vals, "assertive");
        metrics.live_off += map_value(&live_vals, "off");
        metrics.role_status += status_count;
        metrics.role_alert += alert_count;
        metrics.role_log += log_count;
        if status_count + alert_count > 0 {
            metrics.role_status_alert_files += 1;
        }
        metrics.data_i18n_attrs += i18n;
        if source.ext == ".html" && i18n > 0 {
            metrics.html_with_i18n += 1;
        }
        metrics.gbt_calls += gbt;
        if source.ext == ".js" && gbt > 0 {
            metrics.js_with_gbt += 1;
        }
        metrics.dynamic_writes += writes;
        if has_region {
            metrics.writes_in_region_files += writes;
        } else {
            metrics.writes_outside_region_files += writes;
            if writes > 0 {
                metrics.files_with_writes_no_region += 1;
            }
        }
    }
    metrics.top_segments = segments.len();
    metrics
}

pub fn metrics() -> &'static Metrics {
    static METRICS: OnceLock<Metrics> = OnceLock::new();
    METRICS.get_or_init(compute_metrics)
}

pub fn has_chat_log_region() -> bool {
    let role = match compiled(r#"\brole\s*=\s*(?:"log"|'log')"#, "chat role") {
        Some(rx) => rx,
        None => return false,
    };
    let live = match compiled(
        r#"\baria-live\s*=\s*(?:"polite"|'polite')"#,
        "chat aria-live",
    ) {
        Some(rx) => rx,
        None => return false,
    };
    let suite_root = repo_root().join("botui/ui/suite");
    let mut sources = Vec::new();
    collect_sources(&suite_root, "", &mut sources);
    for source in sources {
        let text = match read_lossy(&source.path) {
            Some(text) => text,
            None => continue,
        };
        if text.contains("id=\"messages\"") && role.is_match(&text) && live.is_match(&text) {
            return true;
        }
    }
    false
}

#[test]
fn aria_scan_finds_both_html_and_js_sources() {
    let m = metrics();
    assert!(
        m.html_files > 0 && m.js_files > 0,
        "empty or single-kind source tree"
    );
}

#[test]
fn aria_scan_file_kind_totals_reconcile() {
    let m = metrics();
    assert_eq!(
        m.html_files + m.js_files,
        m.files_scanned,
        "file count mismatch"
    );
}

#[test]
fn aria_scan_live_region_value_partition_reconciles() {
    let m = metrics();
    assert_eq!(
        m.live_polite + m.live_assertive + m.live_off,
        m.aria_live_declarations,
        "live value partition mismatch"
    );
}

#[test]
fn aria_scan_dynamic_write_partition_reconciles() {
    let m = metrics();
    assert_eq!(
        m.writes_in_region_files + m.writes_outside_region_files,
        m.dynamic_writes,
        "write partition mismatch"
    );
}

#[test]
fn aria_scan_finds_an_announced_region() {
    let m = metrics();
    assert!(
        m.aria_live_declarations + m.role_status + m.role_alert > 0,
        "no announced region found anywhere in the shipped suite"
    );
}

#[test]
fn aria_scan_exposes_every_observed_metric_key() {
    let m = metrics();
    for key in OBSERVED_KEYS {
        assert!(
            m.get(key).is_some(),
            "scanner did not publish observed key {key}"
        );
    }
}
