//! CSS hygiene gate for the design-system sweeps (#2323, #2324).

use regex::Regex;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::env;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

const SUITE: &str = "botui/ui/suite";
const BUDGET: &str = "scripts/css_hygiene_budget.txt";
const TOKEN_PATH_PARTS: [&str; 2] = ["css/base/", "public/themes/"];
const TOKEN_FILE_PATHS: [&str; 6] = [
    "identity/tokens.css",
    "css/identity-tokens.css",
    "css/config-colors.css",
    "css/palette-tokens.css",
    "css/palette-tokens-part2.css",
    "public/themes/high-contrast.css",
];

fn hex_pattern() -> Result<Regex, regex::Error> {
    Regex::new(r"#[0-9a-fA-F]{6}\b")
}

fn bang_pattern() -> Result<Regex, regex::Error> {
    Regex::new(r"!important\b")
}

fn is_token_file(rel: &Path) -> bool {
    let text = rel.to_string_lossy().replace('\\', "/");
    let by_part = TOKEN_PATH_PARTS.iter().any(|part| text.contains(part));
    let by_path = TOKEN_FILE_PATHS.contains(&text.as_str());
    let by_theme = rel
        .components()
        .any(|c| c.as_os_str().to_string_lossy().starts_with("theme-"));
    by_part || by_path || by_theme
}

fn collect_css(dir: &Path, files: &mut Vec<PathBuf>) -> io::Result<()> {
    if !dir.is_dir() {
        return Ok(());
    }
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let path = entry.path();
        if path.is_dir() {
            collect_css(&path, files)?;
        } else if path.is_file() {
            let is_css = path.extension().map(|e| e == "css").unwrap_or(false);
            if is_css {
                files.push(path);
            }
        }
    }
    Ok(())
}

fn css_files(root: &Path) -> io::Result<Vec<PathBuf>> {
    let base = root.join(SUITE);
    let mut files = Vec::new();
    collect_css(&base, &mut files)?;
    files.retain(|path| {
        path.strip_prefix(&base)
            .map(|rel| {
                !rel.components().any(|c| {
                    let part = c.as_os_str().to_string_lossy();
                    part == "vendor" || part == "node_modules"
                })
            })
            .unwrap_or(false)
    });
    files.sort();
    Ok(files)
}

fn scan(root: &Path, hex: &Regex, bang: &Regex) -> io::Result<Vec<(String, BTreeMap<String, i64>)>> {
    let base = root.join(SUITE);
    let mut raw_hex: BTreeMap<String, i64> = BTreeMap::new();
    let mut bang_important: BTreeMap<String, i64> = BTreeMap::new();
    for path in css_files(root)? {
        let rel = path
            .strip_prefix(root)
            .unwrap_or(&path)
            .to_string_lossy()
            .replace('\\', "/");
        let Ok(text) = fs::read_to_string(&path) else {
            continue;
        };
        let suite_rel = path.strip_prefix(&base).unwrap_or(&path);
        if is_token_file(suite_rel) {
            continue;
        }
        let n_hex = hex.find_iter(&text).count() as i64;
        if n_hex > 0 {
            raw_hex.insert(rel.clone(), n_hex);
        }
        let n_bang = bang.find_iter(&text).count() as i64;
        if n_bang > 0 {
            bang_important.insert(rel, n_bang);
        }
    }
    Ok(vec![("raw-hex".to_string(), raw_hex), ("bang-important".to_string(), bang_important)])
}

fn load_budget(root: &Path) -> io::Result<HashMap<(String, String), i64>> {
    let mut budget = HashMap::new();
    let path = root.join(BUDGET);
    if !path.exists() {
        return Ok(budget);
    }
    let text = fs::read_to_string(&path)?;
    for raw in text.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let (key, value) = match line.split_once(' ') {
            Some((k, v)) => (k, v),
            None => (line, ""),
        };
        let Some((rule, file)) = key.split_once(':') else {
            continue;
        };
        if value.is_empty() || !value.bytes().all(|b| b.is_ascii_digit()) {
            continue;
        }
        let Ok(count) = value.parse::<i64>() else {
            continue;
        };
        budget.insert((rule.to_string(), file.to_string()), count);
    }
    Ok(budget)
}

fn check(root: &Path, counts: &[(String, BTreeMap<String, i64>)]) -> io::Result<ExitCode> {
    let budget = load_budget(root)?;
    let mut current: BTreeSet<(String, String)> = BTreeSet::new();
    for (rule, paths) in counts {
        for path in paths.keys() {
            current.insert((rule.clone(), path.clone()));
        }
    }
    let lookup = |rule: &str, path: &str| -> i64 {
        counts
            .iter()
            .find(|(r, _)| r == rule)
            .and_then(|(_, paths)| paths.get(path))
            .copied()
            .unwrap_or(0)
    };
    let mut failures: Vec<String> = Vec::new();
    let mut budget_items: Vec<(&(String, String), &i64)> = budget.iter().collect();
    budget_items.sort_by(|a, b| a.0.cmp(b.0));
    for ((rule, path), allowed) in budget_items {
        let actual = lookup(rule, path);
        if actual == 0 {
            failures.push(format!(
                "STALE BUDGET {rule}:{path} (budget {allowed}, now 0 — delete the line)"
            ));
        } else if actual > *allowed {
            failures.push(format!("BUDGET EXCEEDED {rule}:{path} {actual} > {allowed}"));
        }
    }
    let budget_keys: BTreeSet<(String, String)> = budget.keys().cloned().collect();
    for (rule, path) in current.difference(&budget_keys) {
        failures.push(format!(
            "NEW {rule}:{path} = {} — no budget entry; convert to a token",
            lookup(rule, path)
        ));
    }
    for failure in failures.iter().take(80) {
        println!("FAIL: {failure}");
    }
    if failures.len() > 80 {
        println!("... and {} more", failures.len() - 80);
    }
    if !failures.is_empty() {
        println!("css hygiene: {} violation(s)", failures.len());
        return Ok(ExitCode::from(1));
    }
    let total: usize = counts.iter().map(|(_, paths)| paths.len()).sum();
    println!("css hygiene: OK ({total} budgeted files)");
    Ok(ExitCode::SUCCESS)
}

fn write_budget(root: &Path, counts: &[(String, BTreeMap<String, i64>)]) -> io::Result<ExitCode> {
    let mut lines: Vec<String> = vec![
        "# CSS hygiene budget (#2323, #2324) — shrink-only.".to_string(),
        "# Format: <rule>:<relative-path> <count>. Delete a line when its count hits zero.".to_string(),
        "# raw-hex = 6-digit colour literal outside token-definition files.".to_string(),
        "# bang-important = !important in any component CSS (token files exempt).".to_string(),
        String::new(),
    ];
    for rule in ["raw-hex", "bang-important"] {
        if let Some((_, paths)) = counts.iter().find(|(r, _)| r == rule) {
            for (path, count) in paths {
                lines.push(format!("{rule}:{path} {count}"));
            }
        }
    }
    fs::write(root.join(BUDGET), format!("{}\n", lines.join("\n")))?;
    let total: usize = counts.iter().map(|(_, paths)| paths.len()).sum();
    println!("wrote {total} budget entries to {BUDGET}");
    Ok(ExitCode::SUCCESS)
}

fn self_test() -> Result<ExitCode, regex::Error> {
    let hex = hex_pattern()?;
    let bang = bang_pattern()?;
    let ok = hex.find_iter("color: #d4f505; border: #abc;").count() == 1
        && bang
            .find_iter("a{color:red!important} b{color:blue !important}")
            .count()
            == 2
        && is_token_file(Path::new("css/base/01_root.css"))
        && is_token_file(Path::new("public/themes/light.css"))
        && is_token_file(Path::new("css/theme-sentient/01_theme.css"))
        && is_token_file(Path::new("css/palette-tokens-part2.css"))
        && !is_token_file(Path::new("vibe/vibe-windows.css"))
        && !is_token_file(Path::new("vibe/palette-tokens-part2.css"))
        && !is_token_file(Path::new("chat/config-colors.css"));
    if ok {
        println!("self-test: OK");
        Ok(ExitCode::SUCCESS)
    } else {
        eprintln!("self-test: FAIL");
        Ok(ExitCode::from(1))
    }
}

fn usage() {
    eprintln!(
        "Usage: check-css-hygiene [--check] [--write-budget] [--self-test]\n\n\
         CSS hygiene gate: raw 6-digit hex literals and !important outside token files."
    );
}

fn run() -> Result<ExitCode, Box<dyn std::error::Error>> {
    let root_base = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let root = fs::canonicalize(&root_base).unwrap_or(root_base);
    let mut check_flag = false;
    let mut write_flag = false;
    let mut selftest = false;
    for arg in env::args().skip(1) {
        match arg.as_str() {
            "--check" => check_flag = true,
            "--write-budget" => write_flag = true,
            "--self-test" => selftest = true,
            "-h" | "--help" => {
                usage();
                return Ok(ExitCode::SUCCESS);
            }
            _ => {
                eprintln!("check-css-hygiene: unrecognized arguments: {arg}");
                usage();
                return Ok(ExitCode::from(2));
            }
        }
    }
    if !(check_flag || write_flag || selftest) {
        usage();
        return Ok(ExitCode::from(2));
    }
    if selftest {
        return Ok(self_test()?);
    }
    let hex = hex_pattern()?;
    let bang = bang_pattern()?;
    let counts = scan(&root, &hex, &bang)?;
    if write_flag {
        return Ok(write_budget(&root, &counts)?);
    }
    Ok(check(&root, &counts)?)
}

fn main() -> ExitCode {
    match run() {
        Ok(code) => code,
        Err(error) => {
            eprintln!("check-css-hygiene: {error}");
            ExitCode::FAILURE
        }
    }
}
