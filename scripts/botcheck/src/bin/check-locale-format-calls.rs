//! Locale/date/time/number raw-formatting guard (issue #2329).
//!
//! Mirrors `scripts/check_locale_format_calls.py`: flags raw `.toLocaleString(`
//! `.toLocaleDateString(` and `.toLocaleTimeString(` calls in suite UI files.
//!
//! Exit codes: 0 clean, 1 violations found.

use regex::{Regex, RegexBuilder};
use std::env;
use std::ffi::OsString;
use std::fs;
use std::path::{Component, Path, PathBuf};
use std::process::ExitCode;

const SCAN_ROOT: &str = "botui/ui";
const SKIP_SEGMENTS: [&str; 3] = ["vendor", "node_modules", "tests"];
const ALLOWED_FILES: [&str; 3] = [
    "botui/ui/suite/js/gb-shared.js",
    "botui/ui/suite/js/gb-datetime.js",
    "botui/ui/suite/js/i18n-format.js",
];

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
                Some(Component::ParentDir) => out.push(".."),
                Some(Component::CurDir) => out.push(".."),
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

fn resolve_path(path: &Path) -> PathBuf {
    match fs::canonicalize(path) {
        Ok(resolved) => resolved,
        Err(_) => absolute_clean(path),
    }
}

fn build_raw_call() -> Result<Regex, regex::Error> {
    let pattern = r"\.toLocale(?:Date|Time)?String[\p{White_Space}\x1c-\x1f]*\(";
    RegexBuilder::new(pattern).build()
}

fn has_skip_segment(path: &Path) -> bool {
    path.components().any(|component| match component {
        Component::Normal(part) => match part.to_str() {
            Some(part) => SKIP_SEGMENTS.contains(&part),
            None => false,
        },
        _ => false,
    })
}

fn has_suffix(path: &Path) -> bool {
    match path.extension().and_then(|ext| ext.to_str()) {
        Some(ext) => {
            let lowered = ext.to_ascii_lowercase();
            lowered == "html" || lowered == "js"
        }
        None => false,
    }
}

fn collect_files(dir: &Path, files: &mut Vec<PathBuf>) {
    let entries = match fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(_) => return,
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if has_skip_segment(&path) {
            continue;
        }
        match entry.file_type() {
            Ok(kind) if kind.is_dir() => collect_files(&path, files),
            _ => {
                if path.is_file() && has_suffix(&path) {
                    files.push(path);
                }
            }
        }
    }
}

fn candidates(root: &Path) -> Vec<PathBuf> {
    let base = root.join(SCAN_ROOT);
    if !base.is_dir() {
        return Vec::new();
    }
    let mut files = Vec::new();
    collect_files(&base, &mut files);
    files.sort_by(|a, b| {
        a.to_string_lossy()
            .cmp(&b.to_string_lossy())
    });
    files
}

fn is_allowed(root: &Path, path: &Path) -> bool {
    let relative = match path.strip_prefix(root) {
        Ok(relative) => relative,
        Err(_) => path,
    };
    ALLOWED_FILES
        .iter()
        .any(|allowed| relative == Path::new(allowed))
}

fn normalize_newlines(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '\r' {
            if chars.peek() == Some(&'\n') {
                chars.next();
            }
            out.push('\n');
        } else {
            out.push(ch);
        }
    }
    out
}

fn read_text(path: &Path) -> std::io::Result<String> {
    let bytes = fs::read(path)?;
    let decoded = String::from_utf8_lossy(&bytes);
    Ok(normalize_newlines(&decoded))
}

fn scan_text(text: &str, pattern: &Regex) -> Vec<usize> {
    let mut lines = Vec::new();
    let mut cursor = 0usize;
    let mut line = 1usize;
    for found in pattern.find_iter(text) {
        let start = found.start().max(cursor);
        if start > cursor {
            line += text[cursor..start]
                .bytes()
                .filter(|&byte| byte == b'\n')
                .count();
        }
        lines.push(line);
        cursor = start;
    }
    lines
}

fn display_relative(root: &Path, path: &Path) -> String {
    match path.strip_prefix(root) {
        Ok(relative) => relative.to_string_lossy().into_owned(),
        Err(_) => path.to_string_lossy().into_owned(),
    }
}

fn check(root: &Path, pattern: &Regex) -> ExitCode {
    let mut violations = 0usize;
    for path in candidates(root) {
        if is_allowed(root, &path) {
            continue;
        }
        let text = match read_text(&path) {
            Ok(text) => text,
            Err(error) => {
                eprintln!("warning: cannot read {}: {error}", path.display());
                continue;
            }
        };
        let relative = display_relative(root, &path);
        for line in scan_text(&text, pattern) {
            println!(
                "{relative}:{line}: raw locale-format call; use gbFormatDate/Time/DateTime/Number/Currency"
            );
            violations += 1;
        }
    }
    if violations > 0 {
        println!(
            "\n{violations} raw locale-format call(s); centralize in formatter helpers/modules."
        );
        ExitCode::from(1)
    } else {
        println!("no raw locale-format calls outside formatter modules/tests/vendor");
        ExitCode::SUCCESS
    }
}

fn list_sites(root: &Path, pattern: &Regex) -> ExitCode {
    let mut total = 0usize;
    for path in candidates(root) {
        if is_allowed(root, &path) {
            continue;
        }
        let text = match read_text(&path) {
            Ok(text) => text,
            Err(_) => continue,
        };
        let relative = display_relative(root, &path);
        for line in scan_text(&text, pattern) {
            println!("{relative}:{line}");
            total += 1;
        }
    }
    println!("\n{total} site(s)");
    ExitCode::SUCCESS
}

fn self_test(pattern: &Regex) -> ExitCode {
    let bad = [
        "d.toLocaleDateString()",
        "d.toLocaleString(\"pt-BR\")",
        "now.toLocaleTimeString([], { hour: \"2-digit\" })",
        "n.toLocaleString(undefined, { style: \"currency\" })",
    ];
    let good = [
        "gbFormatDate(d)",
        "gbFormatDateTime(d, { locale: \"pt-BR\" })",
        "Intl.DateTimeFormat(\"en\", opts).format(d)",
    ];
    let mut failures = 0usize;
    for line in bad {
        if scan_text(line, pattern).is_empty() {
            println!("self-test: missed {line}");
            failures += 1;
        }
    }
    for line in good {
        if !scan_text(line, pattern).is_empty() {
            println!("self-test: false positive on {line}");
            failures += 1;
        }
    }
    if failures > 0 {
        return ExitCode::from(1);
    }
    println!("self-test ok");
    ExitCode::SUCCESS
}

fn print_help() {
    println!("usage: check-locale-format-calls [-h] [--root ROOT] [--check | --list | --self-test]");
    println!();
    println!("options:");
    println!("  -h, --help            show this help message and exit");
    println!("  --root ROOT");
    println!("  --check");
    println!("  --list");
    println!("  --self-test");
}

fn usage_error(message: &str) -> ExitCode {
    eprintln!("usage: check-locale-format-calls [-h] [--root ROOT] [--check | --list | --self-test]");
    eprintln!("check-locale-format-calls: error: {message}");
    ExitCode::from(2)
}

fn run() -> ExitCode {
    let default_root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut root_arg: Option<OsString> = None;
    let mut check_seen = false;
    let mut list_seen = false;
    let mut self_test_seen = false;

    let mut args = env::args_os().skip(1);
    while let Some(arg) = args.next() {
        let lossy = arg.to_string_lossy().into_owned();
        if arg == "--root" {
            match args.next() {
                Some(value) => {
                    let value_lossy = value.to_string_lossy();
                    if value_lossy.starts_with('-') && value_lossy.len() > 1 {
                        return usage_error("argument --root: expected one argument");
                    }
                    root_arg = Some(value);
                }
                None => return usage_error("argument --root: expected one argument"),
            }
        } else if let Some(value) = lossy.strip_prefix("--root=") {
            root_arg = Some(OsString::from(value));
        } else if arg == "--check" {
            check_seen = true;
        } else if arg == "--list" {
            list_seen = true;
        } else if arg == "--self-test" {
            self_test_seen = true;
        } else if arg == "-h" || arg == "--help" {
            print_help();
            return ExitCode::SUCCESS;
        } else {
            return usage_error(&format!("unrecognized arguments: {lossy}"));
        }
    }

    let distinct_modes =
        usize::from(check_seen) + usize::from(list_seen) + usize::from(self_test_seen);
    if distinct_modes > 1 {
        return usage_error("argument --check/--list/--self-test: not allowed with argument of same group");
    }

    let root_path = match root_arg {
        Some(value) => PathBuf::from(value),
        None => default_root,
    };
    let root = resolve_path(&root_path);

    let pattern = match build_raw_call() {
        Ok(pattern) => pattern,
        Err(error) => {
            eprintln!("check-locale-format-calls: {error}");
            return ExitCode::from(1);
        }
    };

    if self_test_seen {
        return self_test(&pattern);
    }
    if list_seen {
        return list_sites(&root, &pattern);
    }
    check(&root, &pattern)
}

fn main() -> ExitCode {
    run()
}
