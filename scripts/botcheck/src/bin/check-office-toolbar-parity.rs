//! CI guard for #2448 criterion 6: an office toolbar action needs a catalog verb.
//!
//! Two static sources, no browser, no build:
//!
//! * toolbar actions -- `data-verb="..."` / `data-action="..."` attributes in
//!   `botui/ui/suite/{docs,sheet,slides}/**/*.{html,js}`;
//! * verb manifest -- `cmd(app, name, ...)` entries under
//!   `botserver/src/apps/commands/**/*.rs`.
//!
//! An action is catalog-facing when it explicitly declares a verb: every
//! `data-verb` value, and a `data-action` value shaped like a catalog verb
//! (`<app>.<name>`). Short UI actions are reported as a GAP.

use regex::Regex;
use std::collections::HashMap;
use std::env;
use std::fs;
use std::path::{Component, Path, PathBuf};
use std::process::ExitCode;
use std::time::{SystemTime, UNIX_EPOCH};

const REL_TOOLBARS: [&str; 3] = [
    "botui/ui/suite/docs",
    "botui/ui/suite/sheet",
    "botui/ui/suite/slides",
];

#[cfg(test)]
#[path = "slides_canvas_scene_tests.rs"]
mod slides_canvas_scene_tests;
#[cfg(test)]
#[path = "../../tests/regressions/office/office_toolbar_usability/office_toolbar_usability.rs"]
mod office_toolbar_usability;
const REL_CATALOG: &str = "botserver/src/apps/commands";

#[derive(Debug)]
struct Action {
    kind: String,
    value: String,
    source: String,
    line: usize,
}

#[derive(Debug, Default)]
struct Stats {
    verbs_attr: usize,
    action_attr: usize,
    catalog_verbs: usize,
    catalog_facing: usize,
    matched: usize,
    unmatched: usize,
    unqualified: usize,
}

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn py_repr(value: &str) -> String {
    let use_double = value.contains('\'') && !value.contains('"');
    let quote = if use_double { '"' } else { '\'' };
    let mut out = String::new();
    out.push(quote);
    for ch in value.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c == quote => {
                out.push('\\');
                out.push(c);
            }
            c if (c as u32) < 0x20 || (c as u32) == 0x7f => {
                out.push_str(&format!("\\x{:02x}", c as u32));
            }
            c => out.push(c),
        }
    }
    out.push(quote);
    out
}

fn is_catalog_verb(value: &str, verb_re: &Regex) -> bool {
    verb_re.is_match(value)
}

fn collect_files(dir: &Path, files: &mut Vec<PathBuf>) -> Result<(), String> {
    let entries = fs::read_dir(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    for entry in entries {
        let entry = entry.map_err(|e| e.to_string())?;
        let path = entry.path();
        if path.is_dir() {
            collect_files(&path, files)?;
        } else if path.is_file() {
            files.push(path);
        }
    }
    Ok(())
}

fn scan_toolbar(toolbar_dirs: &[PathBuf]) -> Result<Vec<Action>, String> {
    let attr_re = Regex::new(r#"\bdata-(verb|action)\s*=\s*(?:"([^"']*)"|'([^"']*)')"#)
        .map_err(|e| e.to_string())?;
    let mut actions = Vec::new();
    for root in toolbar_dirs {
        if !root.is_dir() {
            return Err(format!("toolbar directory not found: {}", root.display()));
        }
        let mut files = Vec::new();
        collect_files(root, &mut files)?;
        files.sort();
        let root_name = root
            .file_name()
            .and_then(|name| name.to_str())
            .map_or_else(String::new, |name| name.to_string());
        for path in files {
            let suffix = path.extension().and_then(|ext| ext.to_str());
            if suffix != Some("html") && suffix != Some("js") {
                continue;
            }
            if !path.is_file() {
                continue;
            }
            let bytes = fs::read(&path).map_err(|e| e.to_string())?;
            let text = String::from_utf8_lossy(&bytes).into_owned();
            let rel = path
                .strip_prefix(root)
                .map_err(|e| e.to_string())?
                .to_string_lossy()
                .replace('\\', "/");
            let source = format!("{root_name}/{rel}");
            for caps in attr_re.captures_iter(&text) {
                let Some(full) = caps.get(0) else { continue };
                let Some(kind) = caps.get(1) else { continue };
                let Some(content) = caps.get(2).or_else(|| caps.get(3)) else {
                    continue;
                };
                let line = text.as_bytes()[..full.start()]
                    .iter()
                    .filter(|&&b| b == b'\n')
                    .count()
                    + 1;
                actions.push(Action {
                    kind: kind.as_str().to_string(),
                    value: content.as_str().trim().to_string(),
                    source: source.clone(),
                    line,
                });
            }
        }
    }
    Ok(actions)
}

fn has_skipped_ancestor(path: &Path) -> bool {
    let mut parts: Vec<String> = path
        .components()
        .filter_map(|comp| match comp {
            Component::Normal(name) => Some(name.to_string_lossy().into_owned()),
            _ => None,
        })
        .collect();
    parts.pop();
    parts.iter().any(|part| part == "test" || part == "tests")
}

fn parse_catalog(catalog_root: &Path) -> Result<HashMap<String, String>, String> {
    let cmd_re = Regex::new(r#"\bcmd\s*\(\s*"[^"]*"\s*,\s*"([^"]+)""#)
        .map_err(|e| e.to_string())?;
    let files: Vec<PathBuf> = if catalog_root.is_file() {
        vec![catalog_root.to_path_buf()]
    } else if catalog_root.is_dir() {
        let mut found = Vec::new();
        collect_files(catalog_root, &mut found)?;
        found.retain(|path| path.extension().and_then(|ext| ext.to_str()) == Some("rs"));
        found.sort();
        found
    } else {
        return Err(format!("verb manifest not found: {}", catalog_root.display()));
    };
    let mut verbs: HashMap<String, String> = HashMap::new();
    for path in files {
        let name = path
            .file_name()
            .and_then(|name| name.to_str())
            .map_or("", |name| name);
        if name.contains("tests") || has_skipped_ancestor(&path) {
            continue;
        }
        let bytes = fs::read(&path).map_err(|e| e.to_string())?;
        let text = String::from_utf8_lossy(&bytes).into_owned();
        let display = path.to_string_lossy().replace('\\', "/");
        for caps in cmd_re.captures_iter(&text) {
            if let Some(verb) = caps.get(1) {
                verbs
                    .entry(verb.as_str().to_string())
                    .or_insert_with(|| display.clone());
            }
        }
    }
    Ok(verbs)
}

fn audit(
    toolbar_dirs: &[PathBuf],
    catalog_root: &Path,
    quiet: bool,
) -> (i32, Option<Stats>) {
    let loaded = (|| -> Result<(Vec<Action>, HashMap<String, String>), String> {
        let actions = scan_toolbar(toolbar_dirs)?;
        let catalog = parse_catalog(catalog_root)?;
        Ok((actions, catalog))
    })();
    let (actions, catalog) = match loaded {
        Ok(value) => value,
        Err(error) => {
            println!("FAIL input error: {error}");
            return (1, None);
        }
    };
    let verb_re = match Regex::new(r"^[a-z][a-z0-9_-]*\.[a-z][a-z0-9_.]*\z") {
        Ok(re) => re,
        Err(error) => {
            println!("FAIL input error: {error}");
            return (1, None);
        }
    };

    let mut catalog_facing: Vec<&Action> = Vec::new();
    let mut unqualified: Vec<&Action> = Vec::new();
    for action in &actions {
        if action.kind == "verb" || is_catalog_verb(&action.value, &verb_re) {
            catalog_facing.push(action);
        } else {
            unqualified.push(action);
        }
    }
    let unmatched: Vec<&Action> = catalog_facing
        .iter()
        .copied()
        .filter(|action| !catalog.contains_key(&action.value))
        .collect();

    let mut violations: Vec<String> = Vec::new();
    if catalog_facing.is_empty() {
        violations.push(
            "FAIL no catalog-facing toolbar action found - parity check would be vacuous"
                .to_string(),
        );
    }
    if catalog.is_empty() {
        violations.push("FAIL no cmd() verbs found in the verb manifest".to_string());
    }
    for action in &unmatched {
        violations.push(format!(
            "FAIL toolbar {}={} has no catalog verb ({}:{})",
            action.kind,
            py_repr(&action.value),
            action.source,
            action.line
        ));
    }

    let stats = Stats {
        verbs_attr: actions.iter().filter(|a| a.kind == "verb").count(),
        action_attr: actions.iter().filter(|a| a.kind == "action").count(),
        catalog_verbs: catalog.len(),
        catalog_facing: catalog_facing.len(),
        matched: catalog_facing.len() - unmatched.len(),
        unmatched: unmatched.len(),
        unqualified: unqualified.len(),
    };

    if !quiet {
        println!("=== Office toolbar verb parity guard (#2448 criterion 6) ===");
        println!(
            "  toolbar roots         : {}",
            toolbar_dirs
                .iter()
                .map(|path| path.display().to_string())
                .collect::<Vec<_>>()
                .join(", ")
        );
        println!("  verb manifest         : {}", catalog_root.display());
        println!("  data-verb attributes  : {}", stats.verbs_attr);
        println!("  data-action attributes: {}", stats.action_attr);
        println!("  catalog cmd() verbs   : {}", stats.catalog_verbs);
        println!("  catalog-facing actions: {}", stats.catalog_facing);
        println!(
            "  matched / unmatched   : {} / {}",
            stats.matched, stats.unmatched
        );
        if !unqualified.is_empty() {
            println!(
                "[GAP] {} unqualified data-action value(s) with no catalog verb (explicit toolbar mapping absent):",
                unqualified.len()
            );
            for action in &unqualified {
                println!(
                    "  {} ({}:{})",
                    py_repr(&action.value),
                    action.source,
                    action.line
                );
            }
        }
        for violation in &violations {
            println!("{violation}");
        }
        println!("RESULT: {}", if violations.is_empty() { "PASS" } else { "FAIL" });
    }
    (if violations.is_empty() { 0 } else { 1 }, Some(stats))
}

fn make_fixture(
    base: &Path,
    catalog_verb: &str,
    drop_action: bool,
) -> Result<(Vec<PathBuf>, PathBuf), String> {
    let toolbar = base.join("toolbar");
    let catalog = base.join("catalog");
    fs::create_dir_all(&toolbar).map_err(|e| e.to_string())?;
    fs::create_dir_all(&catalog).map_err(|e| e.to_string())?;
    let mut markup = String::new();
    if !drop_action {
        markup.push_str("<button type=\"button\" data-verb=\"docs.save\">Save</button>\n");
    }
    markup.push_str("<button type=\"button\" data-action=\"docs.save\">Save</button>\n");
    markup.push_str("<button type=\"button\" data-action=\"refresh\">Refresh</button>\n");
    fs::write(toolbar.join("docs.html"), markup).map_err(|e| e.to_string())?;
    fs::write(
        catalog.join("verbs.rs"),
        format!(
            "cmd(\"docs\", \"{catalog_verb}\", \"Save\", \"Save a document\",\n    &[], None, false),\n"
        ),
    )
    .map_err(|e| e.to_string())?;
    Ok((vec![toolbar], catalog))
}

struct TempDir(PathBuf);

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn make_temp_root() -> Result<TempDir, String> {
    let base = env::temp_dir();
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |duration| duration.as_nanos());
    for attempt in 0..1000u32 {
        let candidate = base.join(format!(
            "gbtoolbar_{}_{}_{}",
            std::process::id(),
            nanos,
            attempt
        ));
        if !candidate.exists() {
            fs::create_dir_all(&candidate).map_err(|e| e.to_string())?;
            return Ok(TempDir(candidate));
        }
    }
    Err("cannot create temporary directory".to_string())
}

fn self_test_inner() -> Result<i32, String> {
    let tmp = make_temp_root()?;
    let root = &tmp.0;
    let mut failures = 0usize;
    let cases: [(&str, &str, bool, i32); 3] = [
        ("catalog entry present -> PASS", "docs.save", false, 0),
        ("renamed catalog verb -> FAIL", "docs.save_v2", false, 1),
        ("one toolbar action removed -> no crash", "docs.save", true, 0),
    ];
    for (index, (label, verb, drop, expected)) in cases.iter().enumerate() {
        let (toolbar_dirs, catalog) =
            make_fixture(&root.join(format!("case{index}")), *verb, *drop)?;
        let (rc, stats) = audit(&toolbar_dirs, &catalog, true);
        if rc != *expected {
            failures += 1;
            println!(
                "self-test FAIL: {label} (rc={rc}, expected {expected})"
            );
        } else {
            let matched = stats.map_or(0, |stats| stats.matched);
            println!("self-test PASS: {label} (rc={rc}, matched={matched})");
        }
    }
    let empty = root.join("empty");
    fs::create_dir_all(&empty).map_err(|e| e.to_string())?;
    fs::write(
        empty.join("docs.html"),
        "<button data-action=\"refresh\">Refresh</button>\n",
    )
    .map_err(|e| e.to_string())?;
    let (_, catalog) = make_fixture(&root.join("empty_catalog"), "docs.save", false)?;
    let (rc, _) = audit(&[empty], &catalog, true);
    if rc != 1 {
        failures += 1;
        println!("self-test FAIL: vacuous scan accepted (rc={rc})");
    } else {
        println!("self-test PASS: vacuous scan rejected (rc=1)");
    }
    if failures > 0 {
        println!("office-toolbar-parity self-test: {failures} failure(s)");
        return Ok(1);
    }
    println!("office-toolbar-parity self-test: ok (4 cases)");
    Ok(0)
}

fn self_test() -> i32 {
    match self_test_inner() {
        Ok(code) => code,
        Err(error) => {
            println!("office-toolbar-parity self-test: {error}");
            1
        }
    }
}

struct Cli {
    root: PathBuf,
    toolbar: Option<Vec<PathBuf>>,
    catalog: Option<PathBuf>,
    self_test: bool,
}

enum ParseOutcome {
    Run(Cli),
    Help,
    Error,
}

fn parse_args(args: &[String]) -> ParseOutcome {
    let mut root = repo_root();
    let mut toolbar: Option<Vec<PathBuf>> = None;
    let mut catalog: Option<PathBuf> = None;
    let mut self_test = false;
    let mut i = 0usize;
    while i < args.len() {
        let arg = &args[i];
        if arg == "-h" || arg == "--help" {
            return ParseOutcome::Help;
        }
        let (name, inline) = match arg.split_once('=') {
            Some((name, value)) if name.starts_with("--") => (name, Some(value)),
            _ => (arg.as_str(), None),
        };
        match name {
            "--root" => {
                let value = match inline {
                    Some(value) => {
                        i += 1;
                        value.to_string()
                    }
                    None => match args.get(i + 1) {
                        Some(value) if !value.starts_with('-') => {
                            i += 2;
                            value.clone()
                        }
                        _ => {
                            eprintln!("error: argument --root: expected one argument");
                            return ParseOutcome::Error;
                        }
                    },
                };
                root = PathBuf::from(value);
            }
            "--catalog" => {
                let value = match inline {
                    Some(value) => {
                        i += 1;
                        value.to_string()
                    }
                    None => match args.get(i + 1) {
                        Some(value) if !value.starts_with('-') => {
                            i += 2;
                            value.clone()
                        }
                        _ => {
                            eprintln!("error: argument --catalog: expected one argument");
                            return ParseOutcome::Error;
                        }
                    },
                };
                catalog = Some(PathBuf::from(value));
            }
            "--toolbar" => {
                let mut values = Vec::new();
                if let Some(value) = inline {
                    values.push(PathBuf::from(value));
                    i += 1;
                } else {
                    let mut j = i + 1;
                    while j < args.len() && !args[j].starts_with('-') {
                        values.push(PathBuf::from(&args[j]));
                        j += 1;
                    }
                    if values.is_empty() {
                        eprintln!("error: argument --toolbar: expected at least one argument");
                        return ParseOutcome::Error;
                    }
                    i = j;
                }
                toolbar = Some(values);
            }
            "--self-test" => {
                if inline.is_some() {
                    eprintln!("error: argument --self-test: ignored explicit argument");
                    return ParseOutcome::Error;
                }
                self_test = true;
                i += 1;
            }
            other => {
                eprintln!("error: unrecognized arguments: {other}");
                return ParseOutcome::Error;
            }
        }
    }
    ParseOutcome::Run(Cli {
        root,
        toolbar,
        catalog,
        self_test,
    })
}

fn run() -> i32 {
    let args: Vec<String> = env::args().skip(1).collect();
    match parse_args(&args) {
        ParseOutcome::Help => {
            println!("usage: check-office-toolbar-parity [-h] [--root ROOT] [--toolbar TOOLBAR [TOOLBAR ...]] [--catalog CATALOG] [--self-test]");
            println!();
            println!("CI guard for #2448 criterion 6: an office toolbar action needs a catalog verb.");
            0
        }
        ParseOutcome::Error => 2,
        ParseOutcome::Run(cli) => {
            if cli.self_test {
                return self_test();
            }
            let toolbars = match cli.toolbar {
                Some(toolbars) => toolbars,
                None => REL_TOOLBARS
                    .iter()
                    .map(|rel| cli.root.join(rel))
                    .collect(),
            };
            let catalog = match cli.catalog {
                Some(catalog) => catalog,
                None => cli.root.join(REL_CATALOG),
            };
            audit(&toolbars, &catalog, false).0
        }
    }
}

fn main() -> ExitCode {
    let code = run();
    match u8::try_from(code) {
        Ok(value) => ExitCode::from(value),
        Err(_) => ExitCode::FAILURE,
    }
}
