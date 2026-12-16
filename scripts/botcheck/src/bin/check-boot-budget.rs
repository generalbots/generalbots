//! Count-only boot-graph budget guard for the suite (issue #2495).
//!
//! Port of `scripts/check_boot_budget.py`. Measures the boot graph of the
//! desktop, chat and all_pages surfaces and compares every gated debt metric
//! against a checked-in shrink-only ceiling.
//!
//! Environment:
//!     GB_BOOT_ROOT   repository root override (like sibling guards)
//!
//! Exit codes: 0 = at/below baseline, 1 = growth or self-test failure,
//!             2 = baseline/usage error.

use regex::Regex;
use serde_json::{json, Map, Value};
use std::collections::BTreeMap;
use std::env;
use std::fs;
use std::io;
use std::path::{Component, Path, PathBuf};
use std::process::ExitCode;
use std::time::{SystemTime, UNIX_EPOCH};

const SURFACES: [(&str, &[&str]); 3] = [
    ("desktop", &["botui/ui/suite/desktop.html"]),
    ("chat", &["botui/ui/suite/partials/chat.html"]),
    (
        "all_pages",
        &[
            "botui/ui/suite/designer.html",
            "botui/ui/suite/desktop.html",
            "botui/ui/suite/editor.html",
            "botui/ui/suite/login.html",
        ],
    ),
];

const DEBT_METRICS: [&str; 6] = [
    "script_src",
    "stylesheet",
    "inline_script",
    "js_bytes",
    "css_bytes",
    "blocking_script_src",
];

const REPORT_METRICS: [&str; 7] = [
    "script_src",
    "stylesheet",
    "inline_script",
    "js_bytes",
    "css_bytes",
    "blocking_script_src",
    "defer_async",
];

const METRIC_NOTES: [(&str, &str); 7] = [
    ("script_src", "parser-blocking <script src> tags"),
    ("stylesheet", "render-blocking <link rel=stylesheet> tags"),
    ("inline_script", "<script> blocks with no src"),
    ("js_bytes", "uncompressed on-disk bytes of local script srcs"),
    ("css_bytes", "uncompressed on-disk bytes of local stylesheet hrefs"),
    ("blocking_script_src", "script_src tags with no defer/async (gated budget)"),
    ("defer_async", "script tags with defer/async (adoption; higher is better)"),
];

const STATED_JS_KB: i64 = 350;
const STATED_CSS_KB: i64 = 120;
const STATED_VIEWPORT_PX: i64 = 390;

struct Rules {
    script_tag: Regex,
    link_tag: Regex,
    attr: Regex,
    bool_attr: Regex,
    remote: Regex,
}

impl Rules {
    fn new() -> Result<Self, regex::Error> {
        Ok(Self {
            script_tag: Regex::new(r"(?is)<script\b([^>]*)>")?,
            link_tag: Regex::new(r"(?is)<link\b([^>]*)>")?,
            attr: Regex::new(
                r#"([A-Za-z_:][-A-Za-z0-9_:.]*)\s*=\s*(?:"([^"]*)"|'([^']*)'|([^\s>]+))"#,
            )?,
            bool_attr: Regex::new(r"(?i)(?:^|\s)(defer|async)")?,
            remote: Regex::new(r"^(?:[A-Za-z][A-Za-z0-9+.-]*:|//)")?,
        })
    }
}

fn parse_attrs(rules: &Rules, tag_text: &str) -> BTreeMap<String, String> {
    let mut attrs: BTreeMap<String, String> = BTreeMap::new();
    for caps in rules.attr.captures_iter(tag_text) {
        let Some(key) = caps.get(1) else { continue };
        let value = caps
            .get(2)
            .or_else(|| caps.get(3))
            .or_else(|| caps.get(4))
            .map(|m| m.as_str())
            .unwrap_or("");
        attrs.insert(key.as_str().to_lowercase(), value.to_string());
    }
    for caps in rules.bool_attr.captures_iter(tag_text) {
        let Some(attr) = caps.get(1) else { continue };
        let end = attr.end();
        let followed_ok = match tag_text.get(end..).and_then(|rest| rest.chars().next()) {
            None => true,
            Some(ch) => ch == '=' || ch.is_whitespace(),
        };
        if followed_ok {
            attrs
                .entry(attr.as_str().to_lowercase())
                .or_insert_with(String::new);
        }
    }
    attrs
}

fn is_stylesheet(attrs: &BTreeMap<String, String>) -> bool {
    attrs
        .get("rel")
        .map(|rel| {
            rel.to_lowercase()
                .split_whitespace()
                .any(|token| token == "stylesheet")
        })
        .unwrap_or(false)
}

fn lexical_normalize(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for comp in path.components() {
        match comp {
            Component::CurDir => {}
            Component::ParentDir => {
                if !out.pop() {
                    // At filesystem root: nothing above it.
                }
            }
            Component::RootDir | Component::Prefix(_) => out.push(comp.as_os_str()),
            Component::Normal(part) => out.push(part),
        }
    }
    out
}

fn clean_absolute(path: &Path) -> PathBuf {
    let absolute = if path.is_absolute() {
        path.to_path_buf()
    } else {
        match env::current_dir() {
            Ok(cwd) => cwd.join(path),
            Err(_) => path.to_path_buf(),
        }
    };
    lexical_normalize(&absolute)
}

fn repo_root() -> PathBuf {
    match env::var_os("GB_BOOT_ROOT") {
        Some(value) if !value.is_empty() => clean_absolute(Path::new(&value)),
        _ => {
            let manifest = Path::new(env!("CARGO_MANIFEST_DIR"));
            clean_absolute(&manifest.join("../.."))
        }
    }
}

fn relative_path(base: &Path, target: &Path) -> String {
    let base = clean_absolute(base);
    let target = clean_absolute(target);
    let base_parts: Vec<_> = base.components().collect();
    let target_parts: Vec<_> = target.components().collect();
    let mut common = 0;
    while common < base_parts.len()
        && common < target_parts.len()
        && base_parts[common] == target_parts[common]
    {
        common += 1;
    }
    let mut pieces: Vec<String> = Vec::new();
    for _ in common..base_parts.len() {
        pieces.push("..".to_string());
    }
    for part in target_parts.iter().skip(common) {
        pieces.push(part.as_os_str().to_string_lossy().into_owned());
    }
    if pieces.is_empty() {
        ".".to_string()
    } else {
        pieces.join("/")
    }
}

fn local_file(
    rules: &Rules,
    reference: &str,
    html_path: &Path,
    root: &Path,
) -> Option<PathBuf> {
    let before_query = reference.split('?').next().unwrap_or("");
    let clean = before_query.split('#').next().unwrap_or("").trim();
    if clean.is_empty() || rules.remote.is_match(clean) {
        return None;
    }
    let candidate = if clean.starts_with('/') {
        root.join("botui")
            .join("ui")
            .join(clean.trim_start_matches('/'))
    } else {
        let parent = html_path.parent().unwrap_or_else(|| Path::new(""));
        parent.join(clean)
    };
    let real = fs::canonicalize(candidate).ok()?;
    let root_real = fs::canonicalize(root).ok()?;
    if !real.starts_with(&root_real) {
        return None;
    }
    if real.is_file() {
        Some(real)
    } else {
        None
    }
}

fn file_bytes(path: Option<&Path>) -> i64 {
    let Some(path) = path else { return 0 };
    match fs::metadata(path) {
        Ok(meta) => meta.len() as i64,
        Err(_) => 0,
    }
}

fn zero_counts(metrics: &[&str]) -> BTreeMap<String, i64> {
    let mut counts = BTreeMap::new();
    for metric in metrics {
        counts.insert((*metric).to_string(), 0);
    }
    counts
}

fn metric_value(counts: &BTreeMap<String, i64>, key: &str) -> i64 {
    counts.get(key).copied().unwrap_or(0)
}

fn measure_html(path: &Path, rules: &Rules, root: &Path) -> BTreeMap<String, i64> {
    let mut counts = zero_counts(&REPORT_METRICS);
    let bytes = match fs::read(path) {
        Ok(bytes) => bytes,
        Err(_) => return counts,
    };
    let text = String::from_utf8_lossy(&bytes);
    for caps in rules.script_tag.captures_iter(&text) {
        let Some(tag) = caps.get(1) else { continue };
        let attrs = parse_attrs(rules, tag.as_str());
        let Some(src) = attrs.get("src") else {
            if let Some(value) = counts.get_mut("inline_script") {
                *value += 1;
            }
            continue;
        };
        if let Some(value) = counts.get_mut("script_src") {
            *value += 1;
        }
        if attrs.contains_key("defer") || attrs.contains_key("async") {
            if let Some(value) = counts.get_mut("defer_async") {
                *value += 1;
            }
        } else if let Some(value) = counts.get_mut("blocking_script_src") {
            *value += 1;
        }
        let resolved = local_file(rules, src, path, root);
        let added = file_bytes(resolved.as_deref());
        if let Some(value) = counts.get_mut("js_bytes") {
            *value += added;
        }
    }
    for caps in rules.link_tag.captures_iter(&text) {
        let Some(tag) = caps.get(1) else { continue };
        let attrs = parse_attrs(rules, tag.as_str());
        if !is_stylesheet(&attrs) {
            continue;
        }
        if let Some(value) = counts.get_mut("stylesheet") {
            *value += 1;
        }
        if let Some(href) = attrs.get("href") {
            let resolved = local_file(rules, href, path, root);
            let added = file_bytes(resolved.as_deref());
            if let Some(value) = counts.get_mut("css_bytes") {
                *value += added;
            }
        }
    }
    counts
}

fn measure_surface(
    rel_paths: &[&str],
    rules: &Rules,
    root: &Path,
) -> BTreeMap<String, i64> {
    let mut totals = zero_counts(&REPORT_METRICS);
    for rel in rel_paths {
        let counts = measure_html(&root.join(rel), rules, root);
        for metric in REPORT_METRICS {
            let added = metric_value(&counts, metric);
            if let Some(value) = totals.get_mut(metric) {
                *value += added;
            }
        }
    }
    totals
}

fn measure_all(
    rules: &Rules,
    root: &Path,
) -> Result<BTreeMap<String, BTreeMap<String, i64>>, io::Error> {
    let mut surfaces = BTreeMap::new();
    for (name, paths) in SURFACES {
        surfaces.insert(name.to_string(), measure_surface(paths, rules, root));
    }
    Ok(surfaces)
}

type Ceilings = BTreeMap<String, BTreeMap<String, i64>>;

fn load_baseline(path: &Path) -> Option<Ceilings> {
    let text = match fs::read_to_string(path) {
        Ok(text) => text,
        Err(error) => {
            eprintln!(
                "check_boot_budget: cannot load baseline {}: {error}",
                path.display()
            );
            return None;
        }
    };
    let data: Value = match serde_json::from_str(&text) {
        Ok(data) => data,
        Err(error) => {
            eprintln!(
                "check_boot_budget: cannot load baseline {}: {error}",
                path.display()
            );
            return None;
        }
    };
    let Some(root_obj) = data.as_object() else {
        eprintln!(
            "check_boot_budget: baseline {} is not an object",
            path.display()
        );
        return None;
    };
    let Some(raw) = root_obj.get("surfaces").and_then(Value::as_object) else {
        eprintln!(
            "check_boot_budget: baseline {} has no 'surfaces' object",
            path.display()
        );
        return None;
    };
    let mut ceilings: Ceilings = BTreeMap::new();
    for (name, _) in SURFACES {
        let values = raw
            .get(name)
            .and_then(Value::as_object)
            .and_then(|entry| entry.get("counts"))
            .and_then(Value::as_object);
        let Some(values) = values else {
            eprintln!(
                "check_boot_budget: baseline {} lacks surfaces.{name}.counts",
                path.display()
            );
            return None;
        };
        let mut row: BTreeMap<String, i64> = BTreeMap::new();
        for metric in DEBT_METRICS {
            let value = values.get(metric).and_then(|raw| match raw {
                Value::Number(number) => number.as_i64(),
                _ => None,
            });
            let Some(value) = value.filter(|value| *value >= 0) else {
                eprintln!(
                    "check_boot_budget: baseline {} needs non-negative integer surfaces.{name}.counts.{metric}",
                    path.display()
                );
                return None;
            };
            row.insert(metric.to_string(), value);
        }
        ceilings.insert(name.to_string(), row);
    }
    Some(ceilings)
}

fn write_baseline(path: &Path, measured: &BTreeMap<String, BTreeMap<String, i64>>) -> Result<(), String> {
    let mut metric_notes = Map::new();
    for (key, note) in METRIC_NOTES {
        metric_notes.insert(key.to_string(), json!(note));
    }
    let mut surfaces = Map::new();
    for (name, paths) in SURFACES {
        let mut counts = Map::new();
        let row = measured.get(name);
        for metric in DEBT_METRICS {
            let value = row.map(|r| metric_value(r, metric)).unwrap_or(0);
            counts.insert(metric.to_string(), json!(value));
        }
        surfaces.insert(
            name.to_string(),
            json!({
                "files": paths,
                "counts": Value::Object(counts),
            }),
        );
    }
    let payload = json!({
        "issue": 2495,
        "note": "Shrink-only ceilings for the six debt metrics. Lower is always accepted; raising one fails the guard. defer_async is informational adoption, not gated.",
        "stated_budget": {
            "compressed_js_kb": STATED_JS_KB,
            "compressed_css_kb": STATED_CSS_KB,
            "viewport_px": STATED_VIEWPORT_PX,
        },
        "stated_budget_note": "Target from issue #2495 (Lighthouse, compressed, 390px). This guard counts uncompressed local bytes only and does not enforce the compressed figures.",
        "metric_notes": Value::Object(metric_notes),
        "surfaces": Value::Object(surfaces),
    });
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)
                .map_err(|error| format!("cannot create {}: {error}", parent.display()))?;
        }
    }
    let mut text = serde_json::to_string_pretty(&payload)
        .map_err(|error| format!("cannot serialize baseline: {error}"))?;
    text.push('\n');
    fs::write(path, text).map_err(|error| format!("cannot write {}: {error}", path.display()))
}

fn growths(
    measured: &BTreeMap<String, BTreeMap<String, i64>>,
    ceilings: &Ceilings,
) -> Vec<(String, String, i64, i64)> {
    let mut grown = Vec::new();
    for (name, _) in SURFACES {
        let current_row = measured.get(name);
        let ceiling_row = ceilings.get(name);
        for metric in DEBT_METRICS {
            let current = current_row.map(|r| metric_value(r, metric)).unwrap_or(0);
            let ceiling = ceiling_row.map(|r| metric_value(r, metric)).unwrap_or(0);
            if current > ceiling {
                grown.push((name.to_string(), metric.to_string(), current, ceiling));
            }
        }
    }
    grown
}

fn update_allowed(
    measured: &BTreeMap<String, BTreeMap<String, i64>>,
    ceilings: &Ceilings,
) -> bool {
    growths(measured, ceilings).is_empty()
}

fn print_table(
    measured: &BTreeMap<String, BTreeMap<String, i64>>,
    ceilings: &Ceilings,
) {
    println!(
        "{:<10} {:<21} {:>10} {:>10}  status",
        "surface", "metric", "current", "ceiling"
    );
    for (name, _) in SURFACES {
        for metric in REPORT_METRICS {
            let current = measured
                .get(name)
                .map(|row| metric_value(row, metric))
                .unwrap_or(0);
            if !DEBT_METRICS.contains(&metric) {
                println!("{name:<10} {metric:<21} {current:>10} {:>10}  INFO", "-");
                continue;
            }
            let ceiling = ceilings
                .get(name)
                .map(|row| metric_value(row, metric))
                .unwrap_or(0);
            let status = if current <= ceiling { "PASS" } else { "FAIL" };
            println!("{name:<10} {metric:<21} {current:>10} {ceiling:>10}  {status}");
        }
    }
    let budgets: Vec<String> = SURFACES
        .iter()
        .map(|(name, _)| {
            let blocking = measured
                .get(*name)
                .map(|row| metric_value(row, "blocking_script_src"))
                .unwrap_or(0);
            format!("<={blocking} {name}")
        })
        .collect();
    println!(
        "budget: {} blocking scripts before first interaction (current ceilings)",
        budgets.join("; ")
    );
    println!(
        "budget: STATED TARGET {STATED_JS_KB} KB compressed JS / {STATED_CSS_KB} KB CSS @ {STATED_VIEWPORT_PX}px — Lighthouse measurement tracked in #2421, not asserted by this count-only guard"
    );
    println!(
        "budget: six debt metrics are gated shrink-only; defer_async is adoption (higher is better) and lowers blocking_script_src"
    );
}

fn unique_temp_dir(tag: &str) -> PathBuf {
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    env::temp_dir().join(format!("{tag}-{}-{stamp}", std::process::id()))
}

fn self_test() -> u8 {
    let mut failures: Vec<String> = Vec::new();
    let mut check = |name: &str, condition: bool| {
        if condition {
            println!("  ok: {name}");
        } else {
            println!("  FAIL: {name}");
            failures.push(name.to_string());
        }
    };

    let rules = match Rules::new() {
        Ok(rules) => rules,
        Err(error) => {
            println!("check_boot_budget: self-test FAIL — rules error: {error}");
            return 1;
        }
    };
    let attrs = parse_attrs(&rules, r#"src="/a.js?v=1" defer type="module" data-x='y'"#);
    check(
        "parse_attrs handles double/single quotes and boolean attrs",
        attrs.get("src").map(String::as_str) == Some("/a.js?v=1")
            && attrs.contains_key("defer")
            && attrs.get("data-x").map(String::as_str) == Some("y"),
    );

    let html = concat!(
        "<script src=\"/suite/js/a.js?v=1\"></script>\n",
        "<script defer src=\"/suite/js/b.js\"></script>\n",
        "<script>window.x = 1;</script>\n",
        "<link rel=\"stylesheet\" href=\"/suite/css/a.css?v=2\" media=\"(min-width: 768px)\">\n",
        "<link rel=\"preload\" href=\"/suite/js/a.js\">\n",
    );
    let tmp = unique_temp_dir("boot-budget-selftest");
    let setup = (|| -> Result<(), String> {
        fs::create_dir_all(&tmp).map_err(|e| e.to_string())?;
        let page = tmp.join("page.html");
        fs::write(&page, html).map_err(|e| e.to_string())?;
        let js_dir = tmp.join("botui").join("ui").join("suite").join("js");
        let css_dir = tmp.join("botui").join("ui").join("suite").join("css");
        fs::create_dir_all(&js_dir).map_err(|e| e.to_string())?;
        fs::create_dir_all(&css_dir).map_err(|e| e.to_string())?;
        fs::write(js_dir.join("a.js"), "x".repeat(10)).map_err(|e| e.to_string())?;
        fs::write(js_dir.join("b.js"), "y".repeat(20)).map_err(|e| e.to_string())?;
        fs::write(css_dir.join("a.css"), "z".repeat(30)).map_err(|e| e.to_string())?;
        Ok(())
    })();
    if let Err(error) = setup {
        println!("check_boot_budget: self-test FAIL — setup error: {error}");
        let _ = fs::remove_dir_all(&tmp);
        return 1;
    }
    let page = tmp.join("page.html");
    let counts = measure_html(&page, &rules, &tmp);
    check(
        "script/inline/stylesheet/defer counts on synthetic HTML",
        metric_value(&counts, "script_src") == 2
            && metric_value(&counts, "inline_script") == 1
            && metric_value(&counts, "stylesheet") == 1
            && metric_value(&counts, "defer_async") == 1
            && metric_value(&counts, "blocking_script_src") == 1,
    );
    check(
        "bytes are stat sizes with query strings stripped",
        metric_value(&counts, "js_bytes") == 30
            && metric_value(&counts, "css_bytes") == 30
            && local_file(&rules, "https://example.com/x.js", &page, &tmp).is_none(),
    );
    check(
        "path traversal outside root is rejected",
        local_file(&rules, "/../../etc/passwd", &page, &tmp).is_none(),
    );

    let baseline: Ceilings = SURFACES
        .iter()
        .map(|(name, _)| {
            let row: BTreeMap<String, i64> = DEBT_METRICS
                .iter()
                .map(|metric| ((*metric).to_string(), 10))
                .collect();
            ((*name).to_string(), row)
        })
        .collect();
    let full_row = |value: i64| -> BTreeMap<String, i64> {
        REPORT_METRICS
            .iter()
            .map(|metric| ((*metric).to_string(), value))
            .collect()
    };
    let build_full = |value: i64| -> BTreeMap<String, BTreeMap<String, i64>> {
        SURFACES
            .iter()
            .map(|(name, _)| ((*name).to_string(), full_row(value)))
            .collect()
    };
    let even = build_full(10);
    check(
        "equal counts are not growth",
        growths(&even, &baseline).is_empty(),
    );
    let lower = build_full(9);
    check(
        "lower counts are not growth",
        growths(&lower, &baseline).is_empty(),
    );
    let mut raised = build_full(10);
    if let Some(row) = raised.get_mut("chat") {
        row.insert("css_bytes".to_string(), 11);
    }
    check(
        "a raised gated metric is growth",
        growths(&raised, &baseline)
            == vec![(
                "chat".to_string(),
                "css_bytes".to_string(),
                11,
                10,
            )],
    );
    check("update refuses growth", !update_allowed(&raised, &baseline));
    check("update accepts shrinkage", update_allowed(&lower, &baseline));
    let mut adoption = build_full(10);
    if let Some(row) = adoption.get_mut("desktop") {
        row.insert("defer_async".to_string(), 20);
    }
    check(
        "defer_async adoption is not gated",
        growths(&adoption, &baseline).is_empty(),
    );
    let bad_path = tmp.join("bad.json");
    let wrote_bad = fs::write(
        &bad_path,
        json!({"surfaces": {"desktop": {"counts": {}}}}).to_string(),
    )
    .is_ok();
    check(
        "incomplete baseline is rejected",
        wrote_bad && load_baseline(&bad_path).is_none(),
    );

    let _ = fs::remove_dir_all(&tmp);
    if !failures.is_empty() {
        println!(
            "check_boot_budget: self-test FAIL — {} check(s): {}",
            failures.len(),
            failures.join(", ")
        );
        return 1;
    }
    println!("check_boot_budget: self-test OK — 11 checks passed");
    0
}

struct Args {
    baseline: PathBuf,
    update: bool,
    self_test: bool,
}

fn usage(program: &str) -> String {
    format!(
        "usage: {program} [-h] [--baseline BASELINE] [--update] [--self-test]\n\nBoot-graph count budget guard (#2495)"
    )
}

fn parse_args(default_baseline: PathBuf) -> Result<Args, String> {
    let raw: Vec<String> = env::args_os()
        .skip(1)
        .map(|arg| arg.to_string_lossy().into_owned())
        .collect();
    let program = env::args_os()
        .next()
        .map(|arg| arg.to_string_lossy().into_owned())
        .unwrap_or_else(|| "check-boot-budget".to_string());
    let mut parsed = Args {
        baseline: default_baseline,
        update: false,
        self_test: false,
    };
    let mut index = 0;
    while index < raw.len() {
        let arg = &raw[index];
        if arg == "-h" || arg == "--help" {
            println!("{}", usage(&program));
            std::process::exit(0);
        } else if arg == "--update" {
            parsed.update = true;
        } else if arg == "--self-test" {
            parsed.self_test = true;
        } else if arg == "--baseline" {
            index += 1;
            match raw.get(index) {
                Some(value) => parsed.baseline = PathBuf::from(value),
                None => {
                    eprintln!("{}", usage(&program));
                    eprintln!("{program}: error: argument --baseline: expected one argument");
                    return Err(String::new());
                }
            }
        } else if let Some(value) = arg.strip_prefix("--baseline=") {
            parsed.baseline = PathBuf::from(value);
        } else {
            eprintln!("{}", usage(&program));
            eprintln!("{program}: error: unrecognized arguments: {arg}");
            return Err(String::new());
        }
        index += 1;
    }
    Ok(parsed)
}

fn run() -> u8 {
    let root = repo_root();
    let default_baseline = root.join("scripts").join("boot_budget_baseline.json");
    let args = match parse_args(default_baseline) {
        Ok(args) => args,
        Err(_) => return 2,
    };
    if args.self_test {
        return self_test();
    }
    let rules = match Rules::new() {
        Ok(rules) => rules,
        Err(error) => {
            eprintln!("check_boot_budget: scan failed: {error}");
            return 2;
        }
    };
    let measured = match measure_all(&rules, &root) {
        Ok(measured) => measured,
        Err(error) => {
            eprintln!("check_boot_budget: scan failed: {error}");
            return 2;
        }
    };
    let existing = args.baseline.is_file();
    let ceilings: Ceilings = if existing {
        match load_baseline(&args.baseline) {
            Some(ceilings) => ceilings,
            None => return 2,
        }
    } else {
        SURFACES
            .iter()
            .map(|(name, _)| {
                let row: BTreeMap<String, i64> = DEBT_METRICS
                    .iter()
                    .map(|metric| ((*metric).to_string(), 0))
                    .collect();
                ((*name).to_string(), row)
            })
            .collect()
    };
    let rel = relative_path(&root, &args.baseline);

    if args.update {
        if existing && !update_allowed(&measured, &ceilings) {
            for (name, metric, current, ceiling) in growths(&measured, &ceilings) {
                println!(
                    "check_boot_budget: refusing to raise {name}.{metric} ({current} > baseline {ceiling}); shrink the graph first"
                );
            }
            return 1;
        }
        if let Err(error) = write_baseline(&args.baseline, &measured) {
            eprintln!("check_boot_budget: {error}");
            return 2;
        }
        let summary: Vec<String> = SURFACES
            .iter()
            .map(|(name, _)| {
                let parts: Vec<String> = DEBT_METRICS
                    .iter()
                    .map(|metric| {
                        let old = ceilings
                            .get(*name)
                            .map(|row| metric_value(row, metric))
                            .unwrap_or(0);
                        let new = measured
                            .get(*name)
                            .map(|row| metric_value(row, metric))
                            .unwrap_or(0);
                        format!("{metric}:{old}->{new}")
                    })
                    .collect();
                format!("{name}[{}]", parts.join(","))
            })
            .collect();
        println!(
            "check_boot_budget: baseline written to {rel} ({})",
            summary.join(", ")
        );
        return 0;
    }

    print_table(&measured, &ceilings);
    let grown = growths(&measured, &ceilings);
    if !grown.is_empty() {
        println!(
            "check_boot_budget: FAIL — {} gated metric(s) grew against {rel}:",
            grown.len()
        );
        for (name, metric, current, ceiling) in grown {
            println!("  {name}.{metric}: {current} > {ceiling} (+{})", current - ceiling);
        }
        println!("  remediation: remove/merge references or add defer/async, then run --update");
        return 1;
    }
    let note = if existing {
        ""
    } else {
        " (no baseline file: run --update to record ceilings)"
    };
    println!("check_boot_budget: OK — all gated metrics at/below {rel}{note}");
    0
}

fn main() -> ExitCode {
    ExitCode::from(run())
}
