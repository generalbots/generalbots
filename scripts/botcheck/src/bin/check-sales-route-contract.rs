//! Offline guard for the #2540 `/api/sales/*` -> `/api/xrm/*` consolidation.
//!
//! Mirrors `scripts/check_sales_route_contract.py`. Exit codes: 0 = all
//! criteria pass, 1 = at least one violation, 2 = usage/IO error.

use regex::{Captures, Regex};
use std::collections::BTreeSet;
use std::env;
use std::ffi::OsString;
use std::fs;
use std::path::{Component, Path, PathBuf};
use std::process::ExitCode;

const SALES_PREFIX: &str = "/api/sales";
const CANONICAL_PREFIX: &str = "/api/xrm/";
const SALES_ROUTE_BASELINE: usize = 7;
const SKIP_DIRS: [&str; 7] = [
    ".git",
    ".venv",
    "__pycache__",
    "node_modules",
    "target",
    "vendor",
    "work",
];

struct Patterns {
    param: Regex,
    gone_handler: Regex,
    route_path: Regex,
    sales_route: Regex,
}

impl Patterns {
    fn new() -> Result<Self, regex::Error> {
        Ok(Self {
            param: Regex::new(
                r":([A-Za-z_][A-Za-z0-9_]*)|\{([A-Za-z_][A-Za-z0-9_]*)\}|\*([A-Za-z_][A-Za-z0-9_]*)",
            )?,
            gone_handler: Regex::new(
                r#"gone_handler!\s*\(\s*([A-Za-z_][A-Za-z0-9_]*)\s*,\s*"([^"]+)"\s*\)"#,
            )?,
            route_path: Regex::new(r#"\.route\(\s*"([^"]+)""#)?,
            sales_route: Regex::new(
                r#"\.route\(\s*"([^"]+)"\s*,\s*any\(\s*([A-Za-z_][A-Za-z0-9_]*)\s*\)"#,
            )?,
        })
    }
}

type TombstoneMap = Vec<(String, String)>;

#[derive(Clone, Debug, PartialEq, Eq)]
struct Criterion {
    label: String,
    observed: String,
    problems: Vec<String>,
}

struct Paths {
    root: PathBuf,
    botserver: PathBuf,
    botui_ui: PathBuf,
    tombstone_file: PathBuf,
}

fn normalize_lexically(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for component in path.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => match out.components().next_back() {
                Some(Component::Normal(_)) => {
                    out.pop();
                }
                Some(Component::RootDir) | Some(Component::Prefix(_)) | None => {
                    if !path.is_absolute() {
                        out.push("..");
                    }
                }
                Some(Component::ParentDir) | Some(Component::CurDir) => out.push(".."),
            },
            other => out.push(other.as_os_str()),
        }
    }
    out
}

fn absolute_clean(path: &Path) -> PathBuf {
    let joined = if path.is_absolute() {
        path.to_path_buf()
    } else {
        match env::current_dir() {
            Ok(cwd) => cwd.join(path),
            Err(_) => path.to_path_buf(),
        }
    };
    normalize_lexically(&joined)
}

fn resolve_paths() -> Paths {
    let root = match env::var_os("GB_SALES_CONTRACT_ROOT") {
        Some(value) if !value.is_empty() => absolute_clean(Path::new(&value)),
        _ => absolute_clean(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")),
    };
    let botserver = root.join("botserver");
    let botui_ui = root.join("botui").join("ui");
    let tombstone_file = botserver
        .join("crates")
        .join("botxrm")
        .join("src")
        .join("routes_sales.rs");
    Paths {
        root,
        botserver,
        botui_ui,
        tombstone_file,
    }
}

fn canonical(path: &str, patterns: &Patterns) -> String {
    patterns
        .param
        .replace_all(path, |caps: &Captures<'_>| {
            let mut name = "";
            for index in 1..caps.len() {
                if let Some(value) = caps.get(index) {
                    if !value.as_str().is_empty() {
                        name = value.as_str();
                        break;
                    }
                }
            }
            format!("{{{name}}}")
        })
        .into_owned()
}

fn read_text(path: &Path) -> Option<String> {
    match fs::read(path) {
        Ok(bytes) => Some(String::from_utf8_lossy(&bytes).into_owned()),
        Err(_) => None,
    }
}

fn walk_files(dir: &Path, found: &mut Vec<PathBuf>) {
    let entries = match fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(_) => return,
    };
    let mut names: Vec<OsString> = entries.flatten().map(|entry| entry.file_name()).collect();
    names.sort();
    let mut subdirs: Vec<PathBuf> = Vec::new();
    for name in names {
        let path = dir.join(&name);
        if path.is_dir() {
            let lossy = name.to_string_lossy();
            let skip = SKIP_DIRS.iter().any(|entry| *entry == &*lossy);
            if !skip {
                subdirs.push(path);
            }
        } else {
            found.push(path);
        }
    }
    for subdir in subdirs {
        walk_files(&subdir, found);
    }
}

fn iter_files(base: &Path) -> Vec<PathBuf> {
    if !base.is_dir() {
        return Vec::new();
    }
    let mut found = Vec::new();
    walk_files(base, &mut found);
    found
}

fn rel_path(path: &Path, root: &Path) -> String {
    match path.strip_prefix(root) {
        Ok(relative) => relative.to_string_lossy().replace('\\', "/"),
        Err(_) => path.to_string_lossy().into_owned(),
    }
}

fn scan_first_party_refs(paths: &Paths) -> Vec<(String, usize)> {
    let mut hits: Vec<(String, usize)> = Vec::new();
    for path in iter_files(&paths.botui_ui) {
        let text = match read_text(&path) {
            Some(text) => text,
            None => continue,
        };
        let count = text.matches(SALES_PREFIX).count();
        if count > 0 {
            hits.push((rel_path(&path, &paths.root), count));
        }
    }
    hits.sort_by(|left, right| left.0.cmp(&right.0).then_with(|| left.1.cmp(&right.1)));
    hits
}

fn set_mapping(mapping: &mut TombstoneMap, key: String, value: String) {
    if let Some(slot) = mapping.iter_mut().find(|(existing, _)| existing == &key) {
        slot.1 = value;
    } else {
        mapping.push((key, value));
    }
}

fn parse_tombstones(
    text: &str,
    patterns: &Patterns,
) -> (TombstoneMap, Vec<String>, usize) {
    let mut canonical_by_handler: std::collections::BTreeMap<String, String> =
        std::collections::BTreeMap::new();
    for caps in patterns.gone_handler.captures_iter(text) {
        if let (Some(name), Some(canon)) = (caps.get(1), caps.get(2)) {
            canonical_by_handler.insert(name.as_str().to_string(), canon.as_str().to_string());
        }
    }
    let mut pairs: Vec<(String, String)> = Vec::new();
    let sales_prefix_slash = format!("{SALES_PREFIX}/");
    for caps in patterns.sales_route.captures_iter(text) {
        if let (Some(path), Some(handler)) = (caps.get(1), caps.get(2)) {
            let path_text = path.as_str();
            if path_text.starts_with(&sales_prefix_slash) {
                pairs.push((
                    path_text.to_string(),
                    handler.as_str().to_string(),
                ));
            }
        }
    }
    let mut mapping: TombstoneMap = Vec::new();
    let mut used_handlers: BTreeSet<String> = BTreeSet::new();
    for (retired, handler) in &pairs {
        if let Some(canon) = canonical_by_handler.get(handler) {
            let key = canonical(retired, patterns);
            let value = canonical(canon, patterns);
            set_mapping(&mut mapping, key, value);
            used_handlers.insert(handler.clone());
        }
    }
    let orphans: Vec<String> = canonical_by_handler
        .keys()
        .filter(|name| !used_handlers.contains(*name))
        .cloned()
        .collect();
    (mapping, orphans, pairs.len())
}

fn parse_mounted_paths(paths: &Paths, patterns: &Patterns) -> BTreeSet<String> {
    let mut mounted: BTreeSet<String> = BTreeSet::new();
    for path in iter_files(&paths.botserver) {
        if path.extension().and_then(|value| value.to_str()) != Some("rs") {
            continue;
        }
        let text = match read_text(&path) {
            Some(text) => text,
            None => continue,
        };
        for caps in patterns.route_path.captures_iter(&text) {
            if let Some(route) = caps.get(1) {
                mounted.insert(canonical(route.as_str(), patterns));
            }
        }
    }
    mounted
}

fn evaluate(
    ui_hits: &[(String, usize)],
    mapping: &TombstoneMap,
    orphans: &[String],
    tombstone_count: usize,
    mounted: &BTreeSet<String>,
    tombstone_file_present: bool,
) -> Vec<Criterion> {
    let mut selected: Vec<String> = mapping
        .iter()
        .map(|(_, canon)| canon.clone())
        .filter(|canon| canon.starts_with(CANONICAL_PREFIX))
        .collect();
    selected.sort();
    let missing: Vec<String> = selected
        .iter()
        .filter(|canon| !mounted.contains(*canon))
        .cloned()
        .collect();
    let selected_set: BTreeSet<String> = selected.iter().cloned().collect();
    let non_crm: Vec<String> = mapping
        .iter()
        .map(|(_, canon)| canon.clone())
        .filter(|canon| !selected_set.contains(canon))
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();

    let ui_problems: Vec<String> = ui_hits
        .iter()
        .map(|(path, count)| format!("{path} references {SALES_PREFIX} ({count}x)"))
        .collect();
    let mut map_problems: Vec<String> = missing
        .iter()
        .map(|canon| format!("{canon} has no mounted /api/xrm/* route"))
        .collect();
    for canon in &non_crm {
        let retired = match mapping.iter().find(|(_, value)| value == canon) {
            Some((retired, _)) => retired.as_str(),
            None => "?",
        };
        map_problems.push(format!(
            "{retired} maps outside {CANONICAL_PREFIX}: {canon}"
        ));
    }
    for handler in orphans {
        map_problems.push(format!(
            "gone_handler! {handler} has no retired /api/sales/* route"
        ));
    }
    if !tombstone_file_present {
        map_problems.retain(|problem| !problem.contains("gone_handler!"));
    }

    let mut shrink_problems: Vec<String> = Vec::new();
    if tombstone_count > SALES_ROUTE_BASELINE {
        shrink_problems.push(format!(
            "{tombstone_count} retired routes exceed baseline {SALES_ROUTE_BASELINE}"
        ));
    }

    let (observed_map, observed_shrink) = if !tombstone_file_present {
        (
            "tombstone file absent (surface fully retired)".to_string(),
            "0 routes (fully retired)".to_string(),
        )
    } else {
        (
            format!(
                "{} retired paths, {} canonical /api/xrm/*, {} unmounted",
                mapping.len(),
                selected.len(),
                missing.len()
            ),
            format!(
                "{tombstone_count} routes (baseline {SALES_ROUTE_BASELINE}, max {SALES_ROUTE_BASELINE})"
            ),
        )
    };
    let total_refs: usize = ui_hits.iter().map(|(_, count)| *count).sum();
    vec![
        Criterion {
            label: "no first-party /api/sales refs in botui/ui".to_string(),
            observed: format!(
                "{total_refs} literal occurrences in {} files",
                ui_hits.len()
            ),
            problems: ui_problems,
        },
        Criterion {
            label: "retired paths -> mounted /api/xrm/* successors".to_string(),
            observed: observed_map,
            problems: map_problems,
        },
        Criterion {
            label: "tombstone surface is shrink-only".to_string(),
            observed: observed_shrink,
            problems: shrink_problems,
        },
    ]
}

fn print_table(criteria: &[Criterion]) {
    let rows: Vec<(&str, &str, &str)> = criteria
        .iter()
        .map(|criterion| {
            let result = if criterion.problems.is_empty() {
                "PASS"
            } else {
                "FAIL"
            };
            (
                criterion.label.as_str(),
                criterion.observed.as_str(),
                result,
            )
        })
        .collect();
    let mut label_width = "criterion".chars().count();
    let mut observed_width = "observed".chars().count();
    for (label, observed, _) in &rows {
        label_width = label_width.max(label.chars().count());
        observed_width = observed_width.max(observed.chars().count());
    }
    println!("check_sales_route_contract (#2540) — offline guard");
    println!(
        "{:<2} | {:<w1$} | {:<w2$} | result",
        "#",
        "criterion",
        "observed",
        w1 = label_width,
        w2 = observed_width
    );
    let separator = [
        "-".repeat(2),
        "-".repeat(label_width),
        "-".repeat(observed_width),
        "-".repeat(6),
    ]
    .join("-+-");
    println!("{separator}");
    for (index, (label, observed, result)) in rows.iter().enumerate() {
        let number = index + 1;
        println!(
            "{number:<2} | {label:<w1$} | {observed:<w2$} | {result}",
            w1 = label_width,
            w2 = observed_width
        );
    }
}

fn self_test(patterns: &Patterns) -> u8 {
    let mut checks: Vec<&'static str> = Vec::new();
    let mut failures: Vec<&'static str> = Vec::new();
    let mut verify = |condition: bool, label: &'static str| {
        checks.push(label);
        if !condition {
            failures.push(label);
        }
    };

    let clean = r#"
        gone_handler!(funnel, "/api/xrm/pipeline");
        gone_handler!(forecast_move, "/api/xrm/deals/:id");
        .route("/api/sales/funnel", any(funnel))
        .route("/api/sales/funnel/move", any(forecast_move))
    "#;
    let (mapping, orphans, count) = parse_tombstones(clean, patterns);
    let expected_mapping: TombstoneMap = vec![
        (
            "/api/sales/funnel".to_string(),
            "/api/xrm/pipeline".to_string(),
        ),
        (
            "/api/sales/funnel/move".to_string(),
            "/api/xrm/deals/{id}".to_string(),
        ),
    ];
    verify(mapping == expected_mapping, "tombstone mapping parse");
    verify(orphans.is_empty() && count == 2, "clean tombstone parse");

    let mounted: BTreeSet<String> = ["/api/xrm/pipeline", "/api/xrm/deals/{id}"]
        .iter()
        .map(|value| value.to_string())
        .collect();
    let good = evaluate(&[], &mapping, &orphans, count, &mounted, true);
    verify(
        good.iter().all(|criterion| criterion.problems.is_empty()),
        "clean contract rejected",
    );

    let ui_bad = evaluate(
        &[("botui/ui/suite/x.js".to_string(), 1)],
        &mapping,
        &orphans,
        count,
        &mounted,
        true,
    );
    verify(
        ui_bad[0]
            .problems
            .iter()
            .any(|problem| problem.contains("references /api/sales")),
        "UI reference not detected",
    );

    let unmounted = evaluate(&[], &mapping, &orphans, count, &BTreeSet::new(), true);
    verify(
        unmounted[1]
            .problems
            .iter()
            .any(|problem| problem.contains("no mounted /api/xrm/*")),
        "unmounted canonical not detected",
    );

    let outside_map: TombstoneMap =
        vec![("/api/sales/x".to_string(), "/api/nowhere".to_string())];
    let outside = evaluate(&[], &outside_map, &[], 1, &mounted, true);
    verify(
        outside[1]
            .problems
            .iter()
            .any(|problem| problem.contains("maps outside")),
        "non-XRM canonical not detected",
    );

    let orphan = evaluate(
        &[],
        &mapping,
        &["stale_handler".to_string()],
        count,
        &mounted,
        true,
    );
    verify(
        orphan[1]
            .problems
            .iter()
            .any(|problem| problem.contains("gone_handler! stale_handler")),
        "orphan not detected",
    );

    let grown = evaluate(
        &[],
        &mapping,
        &orphans,
        SALES_ROUTE_BASELINE + 1,
        &mounted,
        true,
    );
    verify(
        grown[2]
            .problems
            .iter()
            .any(|problem| problem.contains("exceed baseline")),
        "tombstone growth not detected",
    );

    verify(
        canonical("/api/xrm/deals/:id", patterns) == "/api/xrm/deals/{id}",
        "param canonicalisation",
    );

    let retired = evaluate(&[], &Vec::new(), &[], 0, &mounted, false);
    verify(
        retired
            .iter()
            .all(|criterion| criterion.problems.is_empty()),
        "fully retired surface rejected",
    );

    if !failures.is_empty() {
        for failure in &failures {
            eprintln!("FAIL: {failure}");
        }
        eprintln!("self-test FAILED ({} checks)", failures.len());
        return 1;
    }
    println!("self-test: {} checks passed", checks.len());
    0
}

fn usage_error(message: &str) -> ExitCode {
    eprintln!("usage: check-sales-route-contract [-h] [--check] [--self-test]");
    eprintln!("check_sales_route_contract: error: {message}");
    ExitCode::from(2)
}

fn print_help() {
    println!("usage: check-sales-route-contract [-h] [--check] [--self-test]");
    println!();
    println!("Offline /api/sales/* -> /api/xrm/* guard (#2540)");
    println!();
    println!("options:");
    println!("  -h, --help   show this help message and exit");
    println!("  --check      run the guard (default)");
    println!("  --self-test  test rules with synthetic strings");
}

fn run() -> ExitCode {
    let mut self_test_flag = false;
    let mut args = env::args_os().skip(1);
    while let Some(arg) = args.next() {
        let lossy = arg.to_string_lossy().into_owned();
        if arg == "--check" {
            // Default mode; accepted for CLI parity.
        } else if arg == "--self-test" {
            self_test_flag = true;
        } else if arg == "-h" || arg == "--help" {
            print_help();
            return ExitCode::SUCCESS;
        } else {
            return usage_error(&format!("unrecognized arguments: {lossy}"));
        }
    }
    let patterns = match Patterns::new() {
        Ok(patterns) => patterns,
        Err(error) => {
            eprintln!("check_sales_route_contract: regex compile failed: {error}");
            return ExitCode::from(2);
        }
    };
    if self_test_flag {
        return ExitCode::from(self_test(&patterns));
    }

    let paths = resolve_paths();
    let ui_hits = scan_first_party_refs(&paths);
    let mounted = parse_mounted_paths(&paths, &patterns);
    let present = paths.tombstone_file.is_file();
    let text = if present {
        match read_text(&paths.tombstone_file) {
            Some(text) => text,
            None => {
                eprintln!(
                    "check_sales_route_contract: cannot read {}",
                    rel_path(&paths.tombstone_file, &paths.root)
                );
                return ExitCode::from(2);
            }
        }
    } else {
        String::new()
    };
    let (mapping, orphans, count) = parse_tombstones(&text, &patterns);
    let criteria = evaluate(&ui_hits, &mapping, &orphans, count, &mounted, present);
    print_table(&criteria);
    let violations: Vec<&String> = criteria
        .iter()
        .flat_map(|criterion| criterion.problems.iter())
        .collect();
    for problem in &violations {
        eprintln!("FAIL: {problem}");
    }
    if !violations.is_empty() {
        eprintln!(
            "sales route contract FAILED ({} violations)",
            violations.len()
        );
        return ExitCode::from(1);
    }
    println!("sales route contract OK");
    ExitCode::SUCCESS
}

fn main() -> ExitCode {
    run()
}
