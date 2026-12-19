//! Guards #2322: suite typography must use the rem-based type scale.

use regex::Regex;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

const SCAN_ROOT: &str = "botui/ui/suite";
const SKIP_SEGMENTS: [&str; 2] = ["vendor", "node_modules"];
const ALLOWED_KEYWORDS: [&str; 5] = ["inherit", "initial", "unset", "revert", "revert-layer"];
const FUNCTIONAL: [&str; 5] = ["clamp(", "calc(", "min(", "max(", "var("];
const FLOOR_PX: f64 = 12.0;
const ROOT_PX: f64 = 16.0;
const USAGE: &str = "Usage: check-type-scale [--check] [--list] [--self-test] [--root ROOT]";

struct Patterns {
    declaration: Regex,
    style_attr: Regex,
    comment: Regex,
    number_unit: Regex,
    compact: Regex,
    important: Regex,
    token_decl: Regex,
}

impl Patterns {
    fn new() -> Result<Self, regex::Error> {
        Ok(Self {
            declaration: Regex::new(r"(?i)font-size\s*:\s*([^;{}]+)")?,
            style_attr: Regex::new(r#"(?is)style\s*=\s*(?:"([^"]*)"|'([^']*)')"#)?,
            comment: Regex::new(r"(?s)/\*.*?\*/")?,
            number_unit: Regex::new(r"(?i)([0-9]*\.?[0-9]+)\s*(px|rem|em)\b")?,
            compact: Regex::new(r#"(?i)data-density\s*=\s*['"]?compact"#)?,
            important: Regex::new(r"(?i)!\s*important\s*$")?,
            token_decl: Regex::new(r"font-size\s*:\s*var\(--text-")?,
        })
    }
}

fn strip_comments(text: &str, comment: &Regex) -> String {
    let mut out = String::with_capacity(text.len());
    let mut last = 0usize;
    for found in comment.find_iter(text) {
        if let Some(prefix) = text.get(last..found.start()) {
            out.push_str(prefix);
        }
        for ch in found.as_str().chars() {
            if ch == '\n' {
                out.push('\n');
            } else {
                out.push(' ');
            }
        }
        last = found.end();
    }
    if let Some(tail) = text.get(last..) {
        out.push_str(tail);
    }
    out
}

fn line_of(text: &str, index: usize) -> usize {
    let end = index.min(text.len());
    let count = text
        .get(..end)
        .map(|prefix| prefix.bytes().filter(|&b| b == b'\n').count())
        .unwrap_or(0);
    count + 1
}

fn block_spans(text: &str, compact: &Regex) -> Vec<(usize, usize, bool)> {
    let mut spans = Vec::new();
    let mut stack: Vec<(usize, bool)> = Vec::new();
    for (index, ch) in text.char_indices() {
        if ch == '{' {
            let before = text.get(..index).unwrap_or("");
            let close = before.rfind('}').map(|v| v as isize).unwrap_or(-1);
            let semi = before.rfind(';').map(|v| v as isize).unwrap_or(-1);
            let open = before.rfind('{').map(|v| v as isize).unwrap_or(-1);
            let header_start = (close.max(semi).max(open) + 1) as usize;
            let header = text.get(header_start..index).unwrap_or("");
            let parent_compact = stack.last().map(|&(_, flag)| flag).unwrap_or(false);
            stack.push((index, parent_compact || compact.is_match(header)));
        } else if ch == '}' {
            if let Some((start, flag)) = stack.pop() { spans.push((start, index, flag)); }
        }
    }
    spans
}

fn enclosing_compact(spans: &[(usize, usize, bool)], index: usize) -> bool {
    let mut best: Option<(usize, bool)> = None;
    for &(start, end, compact) in spans {
        if start < index && index < end {
            match best {
                Some((best_start, _)) if best_start >= start => {}
                _ => best = Some((start, compact)),
            }
        }
    }
    best.map(|(_, compact)| compact).unwrap_or(false)
}

fn px_of(number: f64, unit: &str) -> Option<f64> {
    match unit.to_ascii_lowercase().as_str() {
        "px" => Some(number),
        "rem" | "em" => Some(number * ROOT_PX),
        _ => None,
    }
}

fn var_inner(value: &str) -> Option<&str> {
    let open = value.find('(')?;
    let end = match value.rfind(')') {
        Some(index) => index,
        None => value.char_indices().last().map(|(index, _)| index).unwrap_or(value.len()),
    };
    if end <= open + 1 { return Some(""); }
    value.get(open + 1..end)
}

fn strip_important(raw_value: &str, important: &Regex) -> String {
    important.replace(raw_value.trim(), "").trim().to_string()
}

fn classify(raw_value: &str, compact: bool, patterns: &Patterns) -> Option<String> {
    let value = strip_important(raw_value, &patterns.important);
    if value.is_empty() { return None; }
    let lowered = value.to_lowercase();
    if ALLOWED_KEYWORDS.contains(&lowered.as_str()) { return None; }
    if lowered.starts_with("var(") {
        if let Some(inner) = var_inner(&value) {
            if let Some((_, fallback)) = inner.split_once(',') {
                return classify(fallback, compact, patterns);
            }
        }
        return None;
    }
    if FUNCTIONAL.iter().any(|prefix| lowered.starts_with(prefix)) {
        for caps in patterns.number_unit.captures_iter(&value) {
            let number = caps.get(1).and_then(|g| g.as_str().parse::<f64>().ok());
            let unit = caps.get(2).map(|g| g.as_str());
            if let (Some(number), Some(unit)) = (number, unit) {
                if let Some(px) = px_of(number, unit) {
                    if px < FLOOR_PX && !compact {
                        return Some(format!("{value} resolves below the {}px floor", FLOOR_PX));
                    }
                }
            }
        }
        return None;
    }
    if lowered.ends_with('%') { return None; }
    let single = patterns.number_unit.captures(&value).filter(|caps| match caps.get(0) {
        Some(found) => found.start() == 0 && found.end() == value.len(),
        None => false,
    });
    let Some(caps) = single else { return None; };
    let number = caps.get(1).and_then(|g| g.as_str().parse::<f64>().ok());
    let unit = caps.get(2).map(|g| g.as_str().to_ascii_lowercase());
    let (Some(number), Some(unit)) = (number, unit) else { return None; };
    if unit == "px" {
        return Some("raw px font-size — use a --text-* token".to_string());
    }
    if let Some(px) = px_of(number, &unit) {
        if px < FLOOR_PX && !compact {
            return Some(format!("{value} is below the {}px readability floor", FLOOR_PX));
        }
    }
    None
}

fn snippet(value: &str) -> String {
    let joined = format!("font-size: {value}")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    joined.chars().take(160).collect()
}

fn scan_text(text: &str, patterns: &Patterns) -> Vec<(usize, String, String)> {
    let cleaned = strip_comments(text, &patterns.comment);
    let spans = block_spans(&cleaned, &patterns.compact);
    let mut found = Vec::new();
    for caps in patterns.declaration.captures_iter(&cleaned) {
        let Some(whole) = caps.get(0) else { continue };
        let Some(value) = caps.get(1).map(|g| g.as_str()) else { continue };
        let compact = enclosing_compact(&spans, whole.start());
        if let Some(problem) = classify(value, compact, patterns) {
            found.push((line_of(&cleaned, whole.start()), snippet(value), problem));
        }
    }
    found
}

fn floor_problem(raw_value: &str, patterns: &Patterns) -> Option<String> {
    let value = strip_important(raw_value, &patterns.important);
    let lowered = value.to_lowercase();
    if value.is_empty() || ALLOWED_KEYWORDS.contains(&lowered.as_str()) || lowered.ends_with('%') {
        return None;
    }
    if lowered.starts_with("var(") {
        if let Some(inner) = var_inner(&value) {
            if let Some((_, fallback)) = inner.split_once(',') {
                return floor_problem(fallback, patterns);
            }
        }
        return None;
    }
    for caps in patterns.number_unit.captures_iter(&value) {
        let number = caps.get(1).and_then(|g| g.as_str().parse::<f64>().ok());
        let unit = caps.get(2).map(|g| g.as_str());
        if let (Some(number), Some(unit)) = (number, unit) {
            if let Some(px) = px_of(number, unit) {
                if px < FLOOR_PX {
                    return Some(format!(
                        "{value} resolves below the {}px readability floor", FLOOR_PX
                    ));
                }
            }
        }
    }
    None
}

fn scan_inline_html(text: &str, patterns: &Patterns) -> Vec<(usize, String, String)> {
    let mut found = Vec::new();
    for attr in patterns.style_attr.captures_iter(text) {
        let Some(attr_match) = attr.get(0) else { continue };
        let value = match (attr.get(1), attr.get(2)) {
            (Some(double), _) => double.as_str(),
            (_, Some(single)) => single.as_str(),
            _ => continue,
        };
        for caps in patterns.declaration.captures_iter(value) {
            let Some(raw) = caps.get(1).map(|g| g.as_str().trim()) else { continue };
            if let Some(problem) = floor_problem(raw, patterns) {
                found.push((line_of(text, attr_match.start()), snippet(raw), problem));
            }
        }
    }
    found
}

fn read_lossy(path: &Path) -> Result<String, std::io::Error> {
    let bytes = fs::read(path)?;
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

fn scan_file(path: &Path, patterns: &Patterns) -> Vec<(usize, String, String)> {
    let text = match read_lossy(path) {
        Ok(text) => text,
        Err(error) => {
            eprintln!("warning: cannot read {}: {error}", path.display());
            return Vec::new();
        }
    };
    if path.extension().and_then(|ext| ext.to_str()) == Some("html") {
        scan_inline_html(&text, patterns)
    } else {
        scan_text(&text, patterns)
    }
}

fn collect(dir: &Path, files: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect(&path, files);
        } else if path.is_file() {
            let ext = path.extension().and_then(|value| value.to_str());
            if !matches!(ext, Some("css") | Some("html")) { continue; }
            let skip_part = path.components().any(|part| {
                let name = part.as_os_str().to_string_lossy();
                SKIP_SEGMENTS.iter().any(|segment| &*name == *segment)
            });
            if skip_part { continue; }
            let name = path.file_name().and_then(|value| value.to_str()).unwrap_or("");
            if name.ends_with(".orig") || name.ends_with(".min.css") || name.ends_with(".min.html") {
                continue;
            }
            files.push(path);
        }
    }
}

fn candidates(root: &Path) -> Vec<PathBuf> {
    let base = root.join(SCAN_ROOT);
    if !base.is_dir() { return Vec::new(); }
    let mut files = Vec::new();
    collect(&base, &mut files);
    files.sort_by(|a, b| a.to_string_lossy().cmp(&b.to_string_lossy()));
    files
}

fn relative(path: &Path, root: &Path) -> String {
    path.strip_prefix(root).unwrap_or(path).to_string_lossy().into_owned()
}

fn check(root: &Path, patterns: &Patterns) -> usize {
    let mut violations = 0usize;
    for path in candidates(root) {
        for (line, snippet, problem) in scan_file(&path, patterns) {
            println!("{}:{line}: {problem}", relative(&path, root));
            println!("    {snippet}");
            violations += 1;
        }
    }
    if violations > 0 {
        println!("\n{violations} font-size declaration(s) outside the type scale");
    } else {
        println!("no font-size declarations outside the type scale (CSS + inline HTML)");
    }
    violations
}

fn list_sites(root: &Path, patterns: &Patterns) -> usize {
    let mut total = 0usize;
    let mut tokens = 0usize;
    for path in candidates(root) {
        for (line, snippet, _) in scan_file(&path, patterns) {
            println!("{}:{line}: {snippet}", relative(&path, root));
            total += 1;
        }
        let text = match read_lossy(&path) {
            Ok(text) => text,
            Err(error) => {
                eprintln!("warning: cannot read {}: {error}", path.display());
                continue;
            }
        };
        let cleaned = strip_comments(&text, &patterns.comment);
        tokens += patterns.token_decl.find_iter(&cleaned).count();
    }
    println!("\n{total} violation(s), {tokens} token-based declaration(s)");
    total
}

fn self_test(patterns: &Patterns) -> usize {
    let good = [
        ".a { font-size: var(--text-sm); }", ".a { font-size: var(--text-2xs) !important; }",
        ".a { font-size: 0.75rem; }", ".a { font-size: 1.125rem; }",
        ".a { font-size: inherit; }", ".a { font-size: revert-layer; }",
        ".a { font-size: 90%; }", ".a { font-size: clamp(0.875rem, 2vw, 1.5rem); }",
        ".a { font-size: var(--x, 1rem); }", "[data-density=\"compact\"] .grid { font-size: 0.6875rem; }",
        ".a { font-family: 12px; }", "@media (max-width: 600px) { .a { font-size: var(--text-xs); } }",
    ];
    let bad = [
        ".a { font-size: 12px; }", ".a { font-size: 11px !important; }",
        ".a { font-size:11px; }", ".a { font-size: 0.6875rem; }", ".a { font-size: 0.7em; }",
        ".a { font-size: var(--x, 10px); }", ".a { font-size: clamp(10px, 2vw, 1rem); }",
        ".dark .a { font-size: 13.5px; }",
    ];
    let inline_good = [
        "<span style=\"font-size: var(--text-2xs)\" data-i18n=\"x\">(optional)</span>",
        "<div style=\"width: 290px; font-size: 14px; color: red\">ok</div>",
        "<b style=\"font-size: 0.75rem\">ok</b>", "<i style=\"font-size: inherit\">ok</i>",
    ];
    let inline_bad = [
        "<span style=\"font-size:.65rem\" data-i18n=\"setup-optional\">(optional)</span>",
        "<div style=\"font-size: 11px\">small</div>",
        "<b style=\"font-size: 0.6875rem; color: red\">small</b>",
    ];
    let mut failures = 0usize;
    for sample in good {
        if !scan_text(sample, patterns).is_empty() {
            println!("self-test: false positive on {sample}");
            failures += 1;
        }
    }
    for sample in bad {
        if scan_text(sample, patterns).is_empty() {
            println!("self-test: missed violation in {sample}");
            failures += 1;
        }
    }
    for sample in inline_good {
        if !scan_inline_html(sample, patterns).is_empty() {
            println!("self-test: inline false positive on {sample}");
            failures += 1;
        }
    }
    for sample in inline_bad {
        if scan_inline_html(sample, patterns).is_empty() {
            println!("self-test: inline missed violation in {sample}");
            failures += 1;
        }
    }
    if failures == 0 { println!("self-test ok"); }
    failures
}

fn run() -> Result<ExitCode, Box<dyn std::error::Error>> {
    let patterns = Patterns::new()?;
    let mut root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut check_flag = false;
    let mut list_flag = false;
    let mut selftest = false;
    let args: Vec<String> = env::args().skip(1).collect();
    let mut index = 0usize;
    while index < args.len() {
        let arg = &args[index];
        match arg.as_str() {
            "--check" => check_flag = true,
            "--list" => list_flag = true,
            "--self-test" => selftest = true,
            "--root" => {
                index += 1;
                match args.get(index) {
                    Some(value) => root = PathBuf::from(value),
                    None => {
                        eprintln!("error: argument --root: expected one argument");
                        eprintln!("{USAGE}");
                        return Ok(ExitCode::from(2));
                    }
                }
            }
            "-h" | "--help" => { println!("{USAGE}"); return Ok(ExitCode::SUCCESS); }
            other => {
                if let Some(value) = other.strip_prefix("--root=") {
                    root = PathBuf::from(value);
                } else {
                    eprintln!("error: unrecognized argument: {other}");
                    eprintln!("{USAGE}");
                    return Ok(ExitCode::from(2));
                }
            }
        }
        index += 1;
    }
    if !check_flag && !list_flag && !selftest {
        println!("{USAGE}");
        return Ok(ExitCode::from(2));
    }
    let mut status = 0u8;
    if selftest && self_test(&patterns) > 0 { status |= 1; }
    if list_flag { list_sites(&root, &patterns); }
    if check_flag && check(&root, &patterns) > 0 { status |= 1; }
    Ok(if status == 0 { ExitCode::SUCCESS } else { ExitCode::from(status) })
}

fn main() -> ExitCode {
    match run() {
        Ok(code) => code,
        Err(error) => { eprintln!("check-type-scale: {error}"); ExitCode::FAILURE }
    }
}
