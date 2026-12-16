//! Native dialog guard (issues #2297/#2295, hardened for #3553).
//!
//! Suite UI must use the themed in-app dialogs (GBModal / GBToasts / GBAlerts)
//! instead of blocking browser dialogs: alert/confirm/prompt are blocked inside
//! the desktop-shell webview and cannot be themed or cancelled safely. The GB
//! dialog systems themselves are exempt because they own the isolated fallback.
//!
//! The scan covers direct calls, `.call`/`.apply` wrappers, host aliases
//! (`window`, `globalThis`, `self`, `top`, `parent`) and computed member calls,
//! while ignoring comments, quoted sanitizer vectors and shadowed locals.
//!
//! Popups follow the same rule: only the shared GBOpen helper calls
//! `window.open`. `GBOpen.app()` opens a suite app in the window manager and
//! `GBOpen.external()` creates one safe tab for an external URL.
//!
//! Usage:
//!     check-native-dialogs --check
//!     check-native-dialogs --list
//!     check-native-dialogs --self-test
//!     check-native-dialogs --root <repo>
//!
//! Exit codes: 0 clean, 1 violations found.

use regex::Regex;
use std::collections::BTreeSet;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::{SystemTime, UNIX_EPOCH};

const SCAN_ROOT: &str = "botui/ui";
const SKIP_SEGMENTS: &[&str] = &["vendor", "node_modules", "tests"];
const ALLOWED_FILES: &[&str] = &[
    "botui/ui/suite/js/gb-modal.js",
    "botui/ui/suite/js/gb-shared.js",
    "botui/ui/suite/js/gb-alerts.js",
    "botui/ui/suite/js/gb-toasts.js",
];
const ALLOWED_OPEN_FILES: &[&str] = &["botui/ui/suite/js/gb-open.js"];

struct Scanner {
    native_dialog: Regex,
    computed_dialog: Regex,
    raw_open: Regex,
    computed_open: Regex,
    block_comment: Regex,
    html_comment: Regex,
    inline_handler: Regex,
    function_decl: Regex,
    function_tail: Regex,
    assign_tail: Regex,
}

impl Scanner {
    fn new() -> Result<Self, regex::Error> {
        Ok(Self {
            native_dialog: Regex::new(
                r#"(?:(?:window|globalThis|self|top|parent)\s*\.\s*)?(alert|confirm|prompt)\s*(?:\.\s*(?:call|apply)\s*)?\("#,
            )?,
            computed_dialog: Regex::new(
                r#"(?:window|globalThis|self|top|parent)\s*\[\s*(?:'(alert|confirm|prompt)'|"(alert|confirm|prompt)")\s*\]\s*\("#,
            )?,
            raw_open: Regex::new(
                r#"(?:window|globalThis|self|top|parent)\s*\.\s*open\s*(?:\.\s*(?:call|apply)\s*)?\("#,
            )?,
            computed_open: Regex::new(
                r#"(?:window|globalThis|self|top|parent)\s*\[\s*(?:'open'|"open")\s*\]\s*\("#,
            )?,
            block_comment: Regex::new(r"(?s)/\*.*?\*/")?,
            html_comment: Regex::new(r"(?s)<!--.*?-->")?,
            inline_handler: Regex::new(
                r#"(?i)\bon[a-z]+\s*=\s*(?:"([^"]*)"|'([^']*)')"#,
            )?,
            function_decl: Regex::new(r"\bfunction\s+(?:alert|confirm|prompt)\b")?,
            function_tail: Regex::new(r"\bfunction\s+$")?,
            assign_tail: Regex::new(r"(?:=|:)\s*$")?,
        })
    }

    fn strip_strings(&self, text: &str) -> String {
        let mut out = String::with_capacity(text.len());
        let mut quote: Option<char> = None;
        let mut escaped = false;
        for ch in text.chars() {
            if let Some(q) = quote {
                if escaped {
                    escaped = false;
                    continue;
                }
                if ch == '\\' {
                    escaped = true;
                    continue;
                }
                if ch == '\n' && q != '`' {
                    quote = None;
                    out.push(ch);
                    continue;
                }
                if ch == q {
                    quote = None;
                    out.push(ch);
                }
                continue;
            }
            if ch == '\'' || ch == '"' || ch == '`' {
                quote = Some(ch);
                out.push(ch);
                continue;
            }
            out.push(ch);
        }
        out
    }

    fn strip_line_comments(&self, text: &str) -> String {
        let bytes = text.as_bytes();
        let mut out = String::with_capacity(text.len());
        let mut last = 0usize;
        let mut i = 0usize;
        while i + 1 < bytes.len() {
            if bytes[i] == b'/'
                && bytes[i + 1] == b'/'
                && (i == 0 || (bytes[i - 1] != b':' && bytes[i - 1] != b'\\'))
            {
                if let Some(slice) = text.get(last..i) {
                    out.push_str(slice);
                }
                let mut j = i + 2;
                while j < bytes.len() && bytes[j] != b'\n' {
                    j += 1;
                }
                i = j;
                last = j;
            } else {
                i += 1;
            }
        }
        if let Some(slice) = text.get(last..) {
            out.push_str(slice);
        }
        out
    }

    fn strip_comments(&self, text: &str) -> String {
        let block = self.block_comment.replace_all(text, "");
        let html = self.html_comment.replace_all(&block, "");
        self.strip_line_comments(&html)
    }

    fn strip_non_executable(&self, text: &str) -> String {
        let commentless = self.strip_comments(text);
        self.strip_strings(&commentless)
    }

    fn computed_matches(&self, text: &str) -> Vec<usize> {
        let mut starts = Vec::new();
        for matched in self.computed_dialog.find_iter(text) {
            let start = matched.start();
            if !lookbehind_ok(text, start) {
                continue;
            }
            if in_quoted(text, start) {
                continue;
            }
            starts.push(start);
        }
        starts
    }

    fn executable_matches(&self, text: &str) -> Vec<usize> {
        let mut starts = Vec::new();
        for matched in self.native_dialog.find_iter(text) {
            let start = matched.start();
            if !lookbehind_ok(text, start) {
                continue;
            }
            let prefix = last_chars_before(text, start, 12);
            if self.function_decl.is_match(&prefix) {
                continue;
            }
            if self.function_tail.is_match(&prefix) {
                continue;
            }
            if self.assign_tail.is_match(&prefix) {
                continue;
            }
            starts.push(start);
        }
        starts
    }

    fn open_matches(&self, text: &str) -> Vec<usize> {
        let mut starts = Vec::new();
        for matched in self.raw_open.find_iter(text) {
            let start = matched.start();
            if !lookbehind_ok(text, start) {
                continue;
            }
            starts.push(start);
        }
        starts
    }

    fn computed_open_matches(&self, text: &str, skip_quoted: bool) -> Vec<usize> {
        let mut starts = Vec::new();
        for matched in self.computed_open.find_iter(text) {
            let start = matched.start();
            if !lookbehind_ok(text, start) {
                continue;
            }
            if skip_quoted && in_quoted(text, start) {
                continue;
            }
            starts.push(start);
        }
        starts
    }

    fn scan_text(&self, text: &str) -> Vec<usize> {
        let mut lines: BTreeSet<usize> = BTreeSet::new();
        let stripped = self.strip_non_executable(text);
        for start in self.executable_matches(&stripped) {
            lines.insert(line_of(&stripped, start));
        }
        let commentless = self.strip_comments(text);
        for start in self.computed_matches(&commentless) {
            lines.insert(line_of(&commentless, start));
        }
        for caps in self.inline_handler.captures_iter(text) {
            let whole = match caps.get(0) {
                Some(m) => m,
                None => continue,
            };
            if in_quoted(text, whole.start()) {
                continue;
            }
            let value = caps
                .get(1)
                .or_else(|| caps.get(2))
                .map(|m| m.as_str())
                .unwrap_or("");
            let stripped_value = self.strip_non_executable(value);
            let has_dialog = !self.executable_matches(&stripped_value).is_empty()
                || !self
                    .computed_matches(&self.strip_comments(value))
                    .is_empty();
            if has_dialog {
                lines.insert(line_of(text, whole.start()));
            }
        }
        lines.into_iter().collect()
    }

    fn scan_open_text(&self, text: &str) -> Vec<usize> {
        let mut lines: BTreeSet<usize> = BTreeSet::new();
        let stripped = self.strip_non_executable(text);
        for start in self.open_matches(&stripped) {
            lines.insert(line_of(&stripped, start));
        }
        let commentless = self.strip_comments(text);
        for start in self.computed_open_matches(&commentless, true) {
            lines.insert(line_of(&commentless, start));
        }
        for caps in self.inline_handler.captures_iter(text) {
            let whole = match caps.get(0) {
                Some(m) => m,
                None => continue,
            };
            if in_quoted(text, whole.start()) {
                continue;
            }
            let value = caps
                .get(1)
                .or_else(|| caps.get(2))
                .map(|m| m.as_str())
                .unwrap_or("");
            let stripped_value = self.strip_non_executable(value);
            let has_open = !self.open_matches(&stripped_value).is_empty()
                || !self
                    .computed_open_matches(&self.strip_comments(value), false)
                    .is_empty();
            if has_open {
                lines.insert(line_of(text, whole.start()));
            }
        }
        lines.into_iter().collect()
    }
}

fn lookbehind_ok(text: &str, start: usize) -> bool {
    match text.get(..start).and_then(|prefix| prefix.chars().next_back()) {
        None => true,
        Some(ch) => {
            !(ch == '$'
                || ch == '.'
                || ch == '\''
                || ch == '"'
                || ch == '`'
                || ch == '_'
                || ch.is_alphanumeric())
        }
    }
}

fn last_chars_before(text: &str, index: usize, count: usize) -> String {
    let prefix = text.get(..index).unwrap_or("");
    let mut chars: Vec<char> = prefix.chars().rev().take(count).collect();
    chars.reverse();
    chars.into_iter().collect()
}

fn in_quoted(text: &str, position: usize) -> bool {
    let prefix = text.get(..position).unwrap_or(text);
    let mut quote: Option<char> = None;
    let mut escaped = false;
    for ch in prefix.chars() {
        if let Some(q) = quote {
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == '\n' && q != '`' {
                quote = None;
            } else if ch == q {
                quote = None;
            }
        } else if ch == '\'' || ch == '"' || ch == '`' {
            quote = Some(ch);
        }
    }
    quote.is_some()
}

fn line_of(text: &str, start: usize) -> usize {
    text.as_bytes()
        .get(..start)
        .map(|prefix| prefix.iter().filter(|&&b| b == b'\n').count() + 1)
        .unwrap_or(1)
}

fn suffix_of(name: &str) -> String {
    match name.rfind('.') {
        Some(0) | None => String::new(),
        Some(index) => name
            .get(index..)
            .map(|s| s.to_ascii_lowercase())
            .unwrap_or_default(),
    }
}

fn collect_files(root: &Path, dir: &Path, files: &mut Vec<PathBuf>) {
    if !dir.is_dir() {
        return;
    }
    let entries = match fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(_) => return,
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect_files(root, &path, files);
        } else if path.is_file() {
            let skip_segment = path.components().any(|component| {
                matches!(
                    component.as_os_str().to_str(),
                    Some("vendor") | Some("node_modules") | Some("tests")
                )
            });
            if skip_segment {
                continue;
            }
            let name = path
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            let suffix = suffix_of(&name);
            if suffix != ".js" && suffix != ".html" {
                continue;
            }
            let full = path.to_string_lossy();
            if full.ends_with(".orig") {
                continue;
            }
            let relative = rel_string(root, &path);
            if ALLOWED_FILES.contains(&relative.as_str()) {
                continue;
            }
            files.push(path);
        }
    }
}

fn rel_string(root: &Path, path: &Path) -> String {
    path.strip_prefix(root)
        .unwrap_or(path)
        .to_string_lossy()
        .replace('\\', "/")
}

fn candidates(root: &Path) -> Vec<PathBuf> {
    let base = root.join(SCAN_ROOT);
    if !base.is_dir() {
        return Vec::new();
    }
    let mut files = Vec::new();
    collect_files(root, &base, &mut files);
    files.sort();
    files
}

fn read_text(path: &Path) -> Result<String, std::io::Error> {
    let bytes = fs::read(path)?;
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

fn check(scanner: &Scanner, root: &Path, out: &mut String) -> i32 {
    let mut violations = 0i32;
    for path in candidates(root) {
        let text = match read_text(&path) {
            Ok(text) => text,
            Err(error) => {
                eprintln!("warning: cannot read {}: {error}", path.display());
                continue;
            }
        };
        let relative = rel_string(root, &path);
        for line in scanner.scan_text(&text) {
            out.push_str(&format!(
                "{relative}:{line}: native dialog call; use GBModal / GBToasts / GBAlerts\n"
            ));
            violations += 1;
        }
        if !ALLOWED_OPEN_FILES.contains(&relative.as_str()) {
            for line in scanner.scan_open_text(&text) {
                out.push_str(&format!(
                    "{relative}:{line}: raw window.open call; use GBOpen.app / GBOpen.external / GBOpen.popup\n"
                ));
                violations += 1;
            }
        }
    }
    if violations > 0 {
        out.push_str(&format!(
            "\n{violations} native dialog or popup call(s) in first-party UI.\n"
        ));
    } else {
        out.push_str(
            "no native alert/confirm/prompt or raw window.open calls in first-party UI (GB dialog and GBOpen systems exempt)\n",
        );
    }
    violations
}

fn list_sites(scanner: &Scanner, root: &Path, out: &mut String) {
    let mut total = 0usize;
    for path in candidates(root) {
        let text = match read_text(&path) {
            Ok(text) => text,
            Err(_) => continue,
        };
        let relative = rel_string(root, &path);
        for line in scanner.scan_text(&text) {
            out.push_str(&format!("{relative}:{line} native-dialog\n"));
            total += 1;
        }
        if !ALLOWED_OPEN_FILES.contains(&relative.as_str()) {
            for line in scanner.scan_open_text(&text) {
                out.push_str(&format!("{relative}:{line} window-open\n"));
                total += 1;
            }
        }
    }
    out.push_str(&format!("\n{total} site(s)\n"));
}

fn unique_temp_dir() -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    env::temp_dir().join(format!(
        "native-dialog-guard-{}-{}",
        std::process::id(),
        nanos
    ))
}

fn self_test(scanner: &Scanner) -> i32 {
    let bad = [
        "window.alert(\"x\")",
        "window.confirm(\"x\")",
        "window.prompt(\"x\", \"y\")",
        "globalThis.alert(\"x\")",
        "if (ok) window . confirm (msg);",
        "alert(\"bare\")",
        "if (confirm(\"bare?\")) go();",
        "onclick=\"prompt('name')\"",
        "window.alert(1)",
        "self.confirm(\"x\")",
        "top.prompt(\"x\")",
        "parent.alert(\"x\")",
        "window[\"alert\"](\"x\")",
        "globalThis['confirm']('x')",
        "window.confirm.call(window, \"x\")",
        "onclick=\"self.alert('x')\"",
        "window.open(\"https://example.test\")",
        "self.open(\"https://example.test\")",
        "window[\"open\"](\"https://example.test\")",
        "onclick=\"window.open('/suite/desktop.html')\"",
    ];
    let good = [
        "GBModal.confirm(message, onYes)",
        "GBModal.prompt(message, fallback, title, onOk)",
        "GBToasts.show(title, message, \"info\")",
        "// native dialogs are forbidden in the suite",
        "var fn = alert;",
        "var fixture = \"<script>alert(1)</script>\";",
        "function prompt() { return null; }",
        "var local = prompt();",
        "<!-- #2307 replaces native confirm() -->",
        "var fixture = 'window[\"alert\"](\"x\")';",
        "dialog.prompt(\"themed\")",
        "var copy = { alert: \"text\" };",
        "GBOpen.external(\"https://example.test\")",
        "GBOpen.app(\"terminal\", {})",
        "var fixture = \"window.open('/suite/desktop.html')\";",
        "dialog.open(\"file\")",
        "function open() { return null; }",
    ];
    let mut failures = 0i32;
    for line in bad {
        if scanner.scan_text(line).is_empty() && scanner.scan_open_text(line).is_empty() {
            println!("self-test: missed {line}");
            failures += 1;
        }
    }
    for line in good {
        if !scanner.scan_text(line).is_empty() || !scanner.scan_open_text(line).is_empty() {
            println!("self-test: false positive on {line}");
            failures += 1;
        }
    }

    let sandbox = unique_temp_dir();
    let scan_dir = sandbox.join(SCAN_ROOT).join("suite");
    if fs::create_dir_all(&scan_dir).is_ok() {
        let synthetic = scan_dir.join("synthetic.js");
        let _ = fs::write(&synthetic, "window.alert(\"synthetic\");\n");
        let mut output = String::new();
        let status = check(scanner, &sandbox, &mut output);
        if status != 1 || !output.contains("synthetic.js:1") {
            println!("self-test: --check did not catch the synthetic violation");
            failures += 1;
        }
        let _ = fs::write(&synthetic, "window.open(\"/suite/desktop.html\");\n");
        let mut open_output = String::new();
        let status = check(scanner, &sandbox, &mut open_output);
        if status != 1 || !open_output.contains("raw window.open") {
            println!("self-test: --check did not catch the synthetic window.open");
            failures += 1;
        }
        let _ = fs::write(
            &synthetic,
            "GBModal.alert(\"themed\");\nGBOpen.external(\"https://example.test\");\n",
        );
        let mut clean_output = String::new();
        let status = check(scanner, &sandbox, &mut clean_output);
        if status != 0 {
            println!("self-test: --check reported a false positive on a themed dialog");
            failures += 1;
        }
        let _ = fs::remove_dir_all(&sandbox);
    } else {
        println!("self-test: --check did not catch the synthetic violation");
        failures += 1;
    }

    if failures > 0 {
        return 1;
    }
    println!("self-test ok (synthetic window.alert and window.open caught by --check)");
    0
}

fn resolve_root(root: PathBuf) -> PathBuf {
    let absolute = if root.is_absolute() {
        root
    } else {
        match env::current_dir() {
            Ok(cwd) => cwd.join(&root),
            Err(_) => root,
        }
    };
    match fs::canonicalize(&absolute) {
        Ok(resolved) => resolved,
        Err(_) => absolute,
    }
}

fn print_help() {
    println!(
        "usage: check-native-dialogs [--root ROOT] [--check | --list | --self-test]"
    );
}

fn run() -> Result<ExitCode, Box<dyn std::error::Error>> {
    let scanner = Scanner::new()?;
    let default_root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let args: Vec<String> = env::args().skip(1).collect();
    let mut root = default_root;
    let mut check_flag = false;
    let mut list_flag = false;
    let mut selftest = false;
    let mut index = 0usize;
    while index < args.len() {
        let arg = match args.get(index) {
            Some(arg) => arg.as_str(),
            None => break,
        };
        match arg {
            "-h" | "--help" => {
                print_help();
                return Ok(ExitCode::SUCCESS);
            }
            "--root" => {
                index += 1;
                match args.get(index) {
                    Some(value) => root = PathBuf::from(value),
                    None => {
                        eprintln!("error: argument --root: expected one argument");
                        return Ok(ExitCode::from(2));
                    }
                }
            }
            "--check" => check_flag = true,
            "--list" => list_flag = true,
            "--self-test" => selftest = true,
            other => {
                if let Some(value) = other.strip_prefix("--root=") {
                    root = PathBuf::from(value);
                } else {
                    eprintln!("error: unrecognized argument: {other}");
                    return Ok(ExitCode::from(2));
                }
            }
        }
        index += 1;
    }
    let modes = usize::from(check_flag) + usize::from(list_flag) + usize::from(selftest);
    if modes > 1 {
        eprintln!("error: --check, --list and --self-test are mutually exclusive");
        return Ok(ExitCode::from(2));
    }
    if selftest {
        return Ok(if self_test(&scanner) == 0 {
            ExitCode::SUCCESS
        } else {
            ExitCode::FAILURE
        });
    }
    let root = resolve_root(root);
    if list_flag {
        let mut output = String::new();
        list_sites(&scanner, &root, &mut output);
        print!("{output}");
        return Ok(ExitCode::SUCCESS);
    }
    let mut output = String::new();
    let violations = check(&scanner, &root, &mut output);
    print!("{output}");
    Ok(if violations > 0 {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    })
}

fn main() -> ExitCode {
    match run() {
        Ok(code) => code,
        Err(error) => {
            eprintln!("check-native-dialogs: {error}");
            ExitCode::FAILURE
        }
    }
}
