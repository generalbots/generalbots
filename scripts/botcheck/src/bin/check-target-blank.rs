//! Guard #2327: check suite sources for links that expose their opener.

use regex::{Match, Regex};
use std::error::Error;
use std::fs;
use std::io;
use std::path::Path;
use std::process::ExitCode;

struct Checks {
    anchor: Regex,
    target: Regex,
    window_open: Regex,
}

impl Checks {
    fn new() -> Result<Self, regex::Error> {
        // Python's source expressions also treat the four information separators as whitespace.
        const SPACE: &str = r"[\s\x1c-\x1f]";
        Ok(Self {
            anchor: Regex::new(&format!(
                r#"(?i)<a[^\p{{L}}\p{{N}}_>][^>]*target{SPACE}*={SPACE}*["']?_blank["']?[^>]*>"#
            ))?,
            target: Regex::new(&format!(r#"\.target{SPACE}*={SPACE}*["']_blank["']"#))?,
            window_open: Regex::new(&format!(
                r#"window\.open{SPACE}*\([^)]*["']_blank["']?[^)]*\)"#
            ))?,
        })
    }

    fn scan(&self, path: &Path, source: &str, issues: &mut Vec<String>) {
        let mut issue = |matched: Match<'_>, kind, detail: &str| {
            let line = source[..matched.start()]
                .bytes()
                .filter(|&byte| byte == b'\n')
                .count()
                + 1;
            issues.push(format!("{}:{line}: {kind}: {detail}", path.display()));
        };

        for matched in self.anchor.find_iter(source) {
            let tag = matched.as_str();
            if !tag.to_lowercase().contains("noopener") {
                issue(matched, "anchor-missing-noopener", prefix(tag, 160));
            }
        }

        for matched in self.target.find_iter(source) {
            let ahead = prefix(&source[matched.start()..], 300);
            if !ahead.contains(".rel") && !ahead.contains("noopener") {
                let (before, after) = surrounding(source, matched, 20, 60);
                let detail = format!("{before}{}{after}", matched.as_str()).replace('\n', " ");
                issue(matched, "js-target-no-rel", &detail);
            }
        }

        for matched in self.window_open.find_iter(source) {
            let call = matched.as_str();
            let (before, after) = surrounding(source, matched, 40, 140);
            let context = format!("{before}{call}{after}");
            if !call.contains("noopener")
                && !call.contains("noreferrer")
                && !context.contains("opener = null")
                && !context.contains("opener=null")
            {
                issue(matched, "window-open-noopener", prefix(call, 180));
            }
        }
    }
}

fn prefix(text: &str, chars: usize) -> &str {
    text.char_indices()
        .nth(chars)
        .map_or(text, |(end, _)| &text[..end])
}

fn surrounding<'a>(
    source: &'a str,
    matched: Match<'_>,
    before_chars: usize,
    after_chars: usize,
) -> (&'a str, &'a str) {
    let before = &source[..matched.start()];
    let start = before
        .char_indices()
        .rev()
        .nth(before_chars - 1)
        .map_or(0, |(start, _)| start);
    (
        &before[start..],
        prefix(&source[matched.end()..], after_chars),
    )
}

fn python_text(mut bytes: &[u8]) -> String {
    let mut source = String::new();
    loop {
        match std::str::from_utf8(bytes) {
            Ok(text) => {
                source.push_str(text);
                break;
            }
            Err(error) => {
                let (valid, invalid) = bytes.split_at(error.valid_up_to());
                if let Ok(text) = std::str::from_utf8(valid) {
                    source.push_str(text);
                }
                let Some(length) = error.error_len() else {
                    break;
                };
                bytes = &invalid[length..];
            }
        }
    }
    if source.contains('\r') {
        source = source.replace("\r\n", "\n").replace('\r', "\n");
    }
    source
}

fn scan_suite(
    root: &Path,
    dir: &Path,
    checks: &Checks,
    issues: &mut Vec<String>,
) -> io::Result<()> {
    let entries = match fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(error)
            if matches!(
                error.kind(),
                io::ErrorKind::NotFound | io::ErrorKind::PermissionDenied
            ) =>
        {
            return Ok(())
        }
        Err(error) => return Err(error),
    };
    let mut subdirs = Vec::new();
    for entry in entries {
        let entry = entry?;
        if matches!(entry.file_name().to_str(), Some("vendor" | "vs")) {
            continue;
        }
        let path = entry.path();
        if entry.file_type()?.is_dir() {
            subdirs.push(path);
        } else if matches!(
            path.extension().and_then(|suffix| suffix.to_str()),
            Some("html" | "js")
        ) && path.is_file()
        {
            let bytes = fs::read(&path).map_err(|error| {
                io::Error::new(error.kind(), format!("{}: {error}", path.display()))
            })?;
            checks.scan(
                path.strip_prefix(root).unwrap_or(&path),
                &python_text(&bytes),
                issues,
            );
        }
    }
    for subdir in subdirs {
        scan_suite(root, &subdir, checks, issues)?;
    }
    Ok(())
}

fn run() -> Result<ExitCode, Box<dyn Error>> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../botui/ui/suite");
    let mut issues = Vec::new();
    scan_suite(&root, &root, &Checks::new()?, &mut issues)?;
    if issues.is_empty() {
        println!("OK: no unsafe target=_blank usages in suite (non-vendor)");
        Ok(ExitCode::SUCCESS)
    } else {
        println!("FAIL: {} unsafe target=_blank usage(s)", issues.len());
        for issue in issues {
            println!("{issue}");
        }
        Ok(ExitCode::FAILURE)
    }
}

fn main() -> ExitCode {
    match run() {
        Ok(status) => status,
        Err(error) => {
            eprintln!("check-target-blank: {error}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_flags_unsafe_anchors_and_includes_matching_line_numbers() -> Result<(), regex::Error> {
        let source = python_text(b"safe\r\n<A target='_blank'>\r\n\xffel.target = '_blank';\rwindow.open('/url', '_blank');");
        let mut issues = Vec::new();
        Checks::new()?.scan(Path::new("fixture.js"), &source, &mut issues);
        assert_eq!(issues.len(), 3);
        assert_eq!(
            issues[0],
            "fixture.js:2: anchor-missing-noopener: <A target='_blank'>"
        );
        assert!(issues[1].starts_with("fixture.js:3: js-target-no-rel: "));
        assert_eq!(
            issues[2],
            "fixture.js:4: window-open-noopener: window.open('/url', '_blank')"
        );
        Ok(())
    }

    #[test]
    fn test_allows_protected_openers_and_counts_multibyte_context() -> Result<(), regex::Error> {
        let source = format!(
            "<a target=_blank rel='noopener'>\nwindow.open('/url', '_blank', 'noreferrer');\nwindow.open('/other', '_blank'); popup.opener=null;\nel.target = '_blank'; /* {} */ el.rel = 'noopener';",
            "ä".repeat(200),
        );
        let mut issues = Vec::new();
        Checks::new()?.scan(Path::new("fixture.js"), &source, &mut issues);
        assert!(issues.is_empty());
        Ok(())
    }
}
