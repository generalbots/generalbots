//! Structural guard for suite HTML (#3619), port of scripts/suite_html_guard.py.

use regex::Regex;
use std::collections::{HashMap, HashSet};
use std::env;
use std::fs;
use std::path::{Path, PathBuf};

const BASELINE_HEADER: &str =
    "# #3619 ratchet: existing suite HTML findings. This file may only shrink.";
const VOID: [&str; 14] = [
    "area", "base", "br", "col", "embed", "hr", "img", "input", "link", "meta", "param", "source",
    "track", "wbr",
];
const OPTIONAL_END: [&str; 9] = [
    "li", "p", "tr", "td", "th", "option", "thead", "tbody", "tfoot",
];
const HEAD_BLOCK: [&str; 11] = [
    "div", "table", "section", "article", "main", "ul", "ol", "form", "aside", "header", "footer",
];
const SELECTOR_ATTRS: [&str; 3] = ["hx-target", "hx-include", "hx-indicator"];
const STRUCTURAL_CLOSE: [&str; 11] = [
    "h1", "h2", "h3", "h4", "h5", "h6", "label", "th", "td", "caption", "legend",
];

pub(crate) fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

pub(crate) fn scan_roots() -> Vec<PathBuf> {
    let root = repo_root();
    vec![
        root.join("botui/ui"),
        root.join("botapp/ui"),
        root.join("bottemplates/sites"),
    ]
}

pub(crate) fn baseline_file() -> PathBuf {
    repo_root().join("scripts/suite_html_baseline.txt")
}

pub(crate) fn load_baseline() -> HashSet<String> {
    let file = baseline_file();
    let Ok(text) = fs::read_to_string(file) else {
        return HashSet::new();
    };
    text.lines()
        .map(|line| line.trim().to_string())
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .collect()
}

fn is_space_char(ch: char) -> bool {
    ch.is_whitespace() || ('\x1c'..='\x1f').contains(&ch)
}

pub(crate) struct Scan {
    stack: Vec<(String, usize)>,
    in_head: bool,
    ids: HashMap<String, usize>,
    refs: Vec<(String, String, usize)>,
    pub(crate) dupes: Vec<(String, usize)>,
    pub(crate) head_blocks: Vec<(String, usize)>,
    pub(crate) unclosed: Vec<(String, usize)>,
    pub(crate) strays: Vec<(String, usize)>,
    pub(crate) discarded: Vec<(String, usize, Vec<(String, usize)>)>,
}

impl Scan {
    pub(crate) fn new() -> Self {
        Self {
            stack: Vec::new(),
            in_head: false,
            ids: HashMap::new(),
            refs: Vec::new(),
            dupes: Vec::new(),
            head_blocks: Vec::new(),
            unclosed: Vec::new(),
            strays: Vec::new(),
            discarded: Vec::new(),
        }
    }

    fn handle_start(&mut self, tag: &str, attrs: &[(String, String)], line: usize) {
        let tag = tag.to_ascii_lowercase();
        let mut values: HashMap<String, String> = HashMap::new();
        for (key, value) in attrs {
            values.insert(key.to_ascii_lowercase(), value.clone());
        }
        if let Some(id) = values.get("id").filter(|value| !value.is_empty()) {
            if self.ids.contains_key(id) {
                self.dupes.push((id.clone(), line));
            } else {
                self.ids.insert(id.clone(), line);
            }
        }
        for attr in SELECTOR_ATTRS {
            if let Some(value) = values.get(attr) {
                if let Some(rest) = value.trim().strip_prefix('#') {
                    let valid = !rest.is_empty()
                        && rest.chars().all(|ch| {
                            ch.is_ascii_alphanumeric() || matches!(ch, '_' | ':' | '.' | '-')
                        });
                    if valid {
                        self.refs
                            .push((attr.to_string(), rest.to_string(), line));
                    }
                }
            }
        }
        if tag == "head" {
            self.in_head = true;
        } else if self.in_head && HEAD_BLOCK.contains(&tag.as_str()) {
            self.head_blocks.push((tag.clone(), line));
        }
        if VOID.contains(&tag.as_str()) {
            return;
        }
        if self
            .stack
            .last()
            .map(|(open, _)| *open == tag)
            .unwrap_or(false)
            && OPTIONAL_END.contains(&tag.as_str())
        {
            self.stack.pop();
        }
        self.stack.push((tag, line));
    }

    fn handle_end(&mut self, tag: &str, line: usize) {
        let tag = tag.to_ascii_lowercase();
        if tag == "head" {
            self.in_head = false;
        }
        if VOID.contains(&tag.as_str()) {
            return;
        }
        if let Some(index) = self.stack.iter().rposition(|(open, _)| *open == tag) {
            let dropped: Vec<(String, usize)> = self.stack[index + 1..]
                .iter()
                .filter(|(name, _)| !OPTIONAL_END.contains(&name.as_str()))
                .cloned()
                .collect();
            if !dropped.is_empty() {
                self.discarded.push((tag.clone(), line, dropped));
            }
            self.stack.truncate(index);
            return;
        }
        if STRUCTURAL_CLOSE.contains(&tag.as_str()) {
            self.strays.push((tag, line));
        }
    }

    pub(crate) fn feed(&mut self, text: &str) {
        let chars: Vec<char> = text.chars().collect();
        let length = chars.len();
        let mut index = 0usize;
        let mut line = 1usize;
        let starts = |at: usize, pattern: &str| -> bool {
            let mut cursor = at;
            for expected in pattern.chars() {
                match chars.get(cursor) {
                    Some(actual)
                        if actual.to_ascii_lowercase() == expected.to_ascii_lowercase() =>
                    {
                        cursor += 1
                    }
                    _ => return false,
                }
            }
            true
        };
        while index < length {
            let ch = chars[index];
            if ch != '<' {
                if ch == '\n' {
                    line += 1;
                }
                index += 1;
                continue;
            }
            if starts(index, "<!--") {
                index += 4;
                while index < length && !starts(index, "-->") {
                    if chars[index] == '\n' {
                        line += 1;
                    }
                    index += 1;
                }
                if index < length {
                    index = (index + 3).min(length);
                }
                continue;
            }
            if starts(index, "<!") || starts(index, "<?") {
                while index < length && chars[index] != '>' {
                    if chars[index] == '\n' {
                        line += 1;
                    }
                    index += 1;
                }
                if index < length {
                    index += 1;
                }
                continue;
            }
            if starts(index, "</") {
                let tag_line = line;
                index += 2;
                while index < length && is_space_char(chars[index]) {
                    if chars[index] == '\n' {
                        line += 1;
                    }
                    index += 1;
                }
                let mut name = String::new();
                while index < length {
                    let c = chars[index];
                    if c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | ':' | '.') {
                        name.push(c.to_ascii_lowercase());
                        index += 1;
                    } else {
                        break;
                    }
                }
                while index < length && chars[index] != '>' {
                    if chars[index] == '\n' {
                        line += 1;
                    }
                    index += 1;
                }
                if index < length {
                    index += 1;
                }
                if !name.is_empty() {
                    self.handle_end(&name, tag_line);
                }
                continue;
            }
            match chars.get(index + 1) {
                Some(next) if next.is_ascii_alphabetic() => {}
                _ => {
                    index += 1;
                    continue;
                }
            }
            let tag_line = line;
            index += 1;
            let mut tag = String::new();
            while index < length {
                let c = chars[index];
                if c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | ':' | '.') {
                    tag.push(c.to_ascii_lowercase());
                    index += 1;
                } else {
                    break;
                }
            }
            let mut attrs: Vec<(String, String)> = Vec::new();
            let mut self_closing = false;
            loop {
                while index < length && is_space_char(chars[index]) {
                    if chars[index] == '\n' {
                        line += 1;
                    }
                    index += 1;
                }
                if index >= length {
                    break;
                }
                let c = chars[index];
                if c == '>' {
                    index += 1;
                    break;
                }
                if c == '/' && chars.get(index + 1) == Some(&'>') {
                    self_closing = true;
                    index += 2;
                    break;
                }
                let mut attr_name = String::new();
                while index < length {
                    let c = chars[index];
                    if is_space_char(c) || matches!(c, '=' | '/' | '>') {
                        break;
                    }
                    attr_name.push(c.to_ascii_lowercase());
                    index += 1;
                }
                if attr_name.is_empty() {
                    index += 1;
                    continue;
                }
                while index < length && is_space_char(chars[index]) {
                    if chars[index] == '\n' {
                        line += 1;
                    }
                    index += 1;
                }
                let mut value = String::new();
                if index < length && chars[index] == '=' {
                    index += 1;
                    while index < length && is_space_char(chars[index]) {
                        if chars[index] == '\n' {
                            line += 1;
                        }
                        index += 1;
                    }
                    if index < length && (chars[index] == '"' || chars[index] == '\'') {
                        let quote = chars[index];
                        index += 1;
                        while index < length && chars[index] != quote {
                            if chars[index] == '\n' {
                                line += 1;
                            }
                            value.push(chars[index]);
                            index += 1;
                        }
                        if index < length {
                            index += 1;
                        }
                    } else {
                        while index < length {
                            let c = chars[index];
                            if is_space_char(c) || c == '>' {
                                break;
                            }
                            value.push(c);
                            index += 1;
                        }
                    }
                }
                attrs.push((attr_name, value));
            }
            if self_closing {
                self.handle_start(&tag, &attrs, tag_line);
                if !VOID.contains(&tag.to_ascii_lowercase().as_str()) {
                    self.handle_end(&tag, tag_line);
                }
            } else {
                self.handle_start(&tag, &attrs, tag_line);
                let raw_end = match tag.to_ascii_lowercase().as_str() {
                    "script" => Some("</script"),
                    "style" => Some("</style"),
                    _ => None,
                };
                if let Some(end_pattern) = raw_end {
                    while index < length {
                        if chars[index] == '<' && starts(index, end_pattern) {
                            break;
                        }
                        if chars[index] == '\n' {
                            line += 1;
                        }
                        index += 1;
                    }
                }
            }
        }
    }

    pub(crate) fn finish(&mut self) {
        for (tag, line) in &self.stack {
            if !OPTIONAL_END.contains(&tag.as_str()) {
                self.unclosed.push((tag.clone(), *line));
            }
        }
    }
}

pub(crate) fn premature_script_findings(text: &str) -> Vec<usize> {
    let Ok(rx) = Regex::new(r"(?i)<script(?:\s[^>]*)?>\s*</script>\s*") else {
        return Vec::new();
    };
    let mut lines = Vec::new();
    for matched in rx.find_iter(text) {
        let rest = text.get(matched.end()..).unwrap_or("");
        let next = rest.chars().next();
        if let Some(ch) = next {
            if !is_space_char(ch) && ch != '<' {
                lines.push(text[..matched.start()].matches('\n').count() + 1);
            }
        }
    }
    lines
}

pub(crate) fn empty_then_text_findings(text: &str) -> Vec<(String, usize)> {
    let Ok(opening) = Regex::new(r"(?i)<(h[1-6]|label|th|td|caption|legend)\b[^>]*>") else {
        return Vec::new();
    };
    let mut findings = Vec::new();
    for matched in opening.find_iter(text) {
        let Some(captures) = opening.captures(matched.as_str()) else {
            continue;
        };
        let Some(tag_match) = captures.get(1) else {
            continue;
        };
        let tag = tag_match.as_str().to_ascii_lowercase();
        let rest = text.get(matched.end()..).unwrap_or("");
        let Ok(closing) = Regex::new(&format!(r"(?i)^\s*</{}>\s*", regex::escape(&tag))) else {
            continue;
        };
        let Some(close_match) = closing.find(rest) else {
            continue;
        };
        let after = rest.get(close_match.end()..).unwrap_or("");
        if let Some(ch) = after.chars().next() {
            if !is_space_char(ch) && ch != '<' {
                let line = text[..matched.start()].matches('\n').count() + 1;
                findings.push((tag, line));
            }
        }
    }
    findings
}

pub(crate) fn empty_then_text_detected(text: &str) -> bool {
    !empty_then_text_findings(text).is_empty()
}

fn collect_html_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect_html_files(&path, out);
        } else if path
            .extension()
            .and_then(|ext| ext.to_str())
            .map_or(false, |ext| ext.eq_ignore_ascii_case("html"))
        {
            out.push(path);
        }
    }
}

pub(crate) fn sibling_ids(path: &Path) -> HashSet<String> {
    let mut directories = vec![path.parent().map(Path::to_path_buf).unwrap_or_default()];
    if let Some(parent) = path.parent() {
        if let Some(name) = parent.file_name().and_then(|name| name.to_str()) {
            if name == "partials" || name == "modules" {
                if let Some(upper) = parent.parent() {
                    directories.push(upper.to_path_buf());
                }
            }
        }
    }
    let mut ids = HashSet::new();
    let Ok(rx) = Regex::new(r#"\bid\s*=\s*["']([^"']+)["']"#) else {
        return ids;
    };
    for directory in directories {
        let mut files = Vec::new();
        collect_html_files(&directory, &mut files);
        for candidate in files {
            let bytes = match fs::read(&candidate) {
                Ok(bytes) => bytes,
                Err(_) => continue,
            };
            let text = String::from_utf8_lossy(&bytes);
            for captures in rx.captures_iter(&text) {
                if let Some(value) = captures.get(1) {
                    ids.insert(value.as_str().to_string());
                }
            }
        }
    }
    ids
}

fn relative_display(path: &Path) -> String {
    path.strip_prefix(repo_root())
        .map(|rel| rel.to_string_lossy().replace('\\', "/"))
        .unwrap_or_else(|_| path.to_string_lossy().replace('\\', "/"))
}

pub(crate) fn check_file(path: &Path) -> Vec<String> {
    let bytes = fs::read(path).unwrap_or_default();
    let text = String::from_utf8_lossy(&bytes).to_string();
    let relative = relative_display(path);
    let mut errors = Vec::new();
    for line in premature_script_findings(&text) {
        errors.push(format!(
            "{relative}:{line}: script closes before its JavaScript"
        ));
    }
    for (tag, line) in empty_then_text_findings(&text) {
        errors.push(format!(
            "{relative}:{line}: empty <{tag}> immediately followed by text"
        ));
    }
    let mut scan = Scan::new();
    scan.feed(&text);
    scan.finish();
    for (tag, line) in &scan.dupes {
        errors.push(format!("{relative}:{line}: duplicate id '{tag}'"));
    }
    for (tag, line) in &scan.head_blocks {
        errors.push(format!(
            "{relative}:{line}: block element <{tag}> inside <head>"
        ));
    }
    for (tag, line) in &scan.unclosed {
        errors.push(format!("{relative}:{line}: unclosed <{tag}>"));
    }
    for (tag, line) in &scan.strays {
        errors.push(format!("{relative}:{line}: stray closing </{tag}>"));
    }
    for (tag, line, dropped) in &scan.discarded {
        let names: Vec<String> = dropped
            .iter()
            .map(|(name, at)| format!("<{name}> at line {at}"))
            .collect();
        errors.push(format!(
            "{relative}:{line}: </{tag}> closes {} without its own closing tag",
            names.join(", ")
        ));
    }
    if !scan.refs.is_empty() {
        let siblings = sibling_ids(path);
        let local: HashSet<String> = scan.ids.keys().cloned().collect();
        for (attr, ident, line) in &scan.refs {
            if !local.contains(ident) && !siblings.contains(ident) {
                errors.push(format!(
                    "{relative}:{line}: {attr}='#{ident}' is not defined in this file or a sibling partial"
                ));
            }
        }
    }
    errors
}

fn collect_scanned_files() -> Vec<PathBuf> {
    let mut files = Vec::new();
    for root in scan_roots() {
        if root.is_dir() {
            let mut root_files = Vec::new();
            collect_html_files(&root, &mut root_files);
            root_files.sort();
            files.extend(root_files);
        }
    }
    files.sort();
    files.dedup();
    files
}

pub(crate) fn run(args: &[String]) -> i32 {
    let files = collect_scanned_files();
    let mut current: Vec<String> = Vec::new();
    for path in &files {
        current.extend(check_file(path));
    }
    if args.iter().any(|arg| arg == "--update-baseline") {
        let entries = {
            let mut sorted = current.clone();
            sorted.sort();
            sorted.join("\n")
        };
        let content = if entries.is_empty() {
            format!("{BASELINE_HEADER}\n")
        } else {
            format!("{BASELINE_HEADER}\n{entries}\n")
        };
        if let Err(error) = fs::write(baseline_file(), content) {
            eprintln!("suite HTML baseline update failed: {error}");
            return 1;
        }
        println!("suite HTML baseline updated: {} finding(s)", current.len());
        return 0;
    }
    let baseline = load_baseline();
    let errors: Vec<&String> = current.iter().filter(|error| !baseline.contains(*error)).collect();
    if !errors.is_empty() {
        println!("suite HTML guard failed ({} error(s)):", errors.len());
        for error in errors.iter().take(200) {
            println!("  - {error}");
        }
        if errors.len() > 200 {
            println!("  ... {} more", errors.len() - 200);
        }
        return 1;
    }
    println!(
        "suite HTML guard: {} files clean ({} baseline finding(s) tracked)",
        files.len(),
        current.len()
    );
    0
}

pub(crate) fn run_test_mode() -> i32 {
    let base = repo_root();
    let admin = [
        "accounts.html",
        "admin-dashboard.html",
        "contacts.html",
        "onboarding.html",
        "operations-dashboard.html",
        "organization-switcher.html",
    ];
    let mut files: Vec<PathBuf> = admin
        .iter()
        .map(|name| base.join("botui/ui/suite/admin").join(name))
        .collect();
    files.push(base.join("botui/ui/suite/billing/partials/payment-form.html"));
    let checks_ok = files.iter().all(|path| check_file(path).is_empty())
        && empty_then_text_detected("<h1></h1>Title</h1>")
        && !empty_then_text_detected("<span class=\"dot\"></span>Label")
        && sibling_ids(&base.join("botui/ui/suite/billing/partials/payment-form.html"))
            .contains("payments-table-body")
        && load_baseline().is_empty();
    let mut stray = Scan::new();
    stray.feed("<th></th></th>");
    stray.finish();
    if !checks_ok || stray.strays != vec![("th".to_string(), 1)] {
        eprintln!("test_suite_html_guard: FAIL");
        return 1;
    }
    println!("test_suite_html_guard: PASS (7 tests)");
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_structural_artifact_detection() {
        assert!(empty_then_text_detected("<h1></h1>Title</h1>"));
        assert!(empty_then_text_detected("<label></label>Group Name"));
        assert!(!empty_then_text_detected("<span class=\"dot\"></span>Label"));
    }

    #[test]
    fn stray_and_discarded_closers_are_detected() {
        let mut stray = Scan::new();
        stray.feed("<th></th></th>");
        stray.finish();
        assert_eq!(stray.strays, vec![("th".to_string(), 1)]);

        let mut discarded = Scan::new();
        discarded.feed("<svg><g></svg>");
        discarded.finish();
        assert_eq!(
            discarded.discarded,
            vec![(
                "svg".to_string(),
                1,
                vec![("g".to_string(), 1)]
            )]
        );
    }
}
