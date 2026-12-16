use crate::tree;
use regex::Regex;
use std::collections::HashMap;
use std::io::{self, Write};
use std::path::Path;

const HANDLER_BUDGET: usize = 1196;
const LINE_LIMIT: usize = 450;

fn pattern(regex: &str) -> io::Result<Regex> {
    Regex::new(regex).map_err(io::Error::other)
}

pub(super) fn reduced_motion(root: &Path, out: &mut impl Write) -> io::Result<u8> {
    let animated_pattern =
        pattern(r"@keyframes|animation[\s\x1c-\x1f]*:|transition[\s\x1c-\x1f]*:")?;
    let mut bad = Vec::new();
    let mut animated = 0;
    for path in tree::files(root, ".css", &["vendor"]) {
        let Ok(text) = tree::read(&path) else {
            continue;
        };
        if animated_pattern.is_match(&text) {
            animated += 1;
            if !text.contains("prefers-reduced-motion") {
                bad.push(path);
            }
        }
    }
    if bad.is_empty() {
        writeln!(
            out,
            "OK: {animated} animated suite CSS files honor prefers-reduced-motion"
        )?;
        return Ok(0);
    }

    bad.sort_by(|left, right| left.as_os_str().cmp(right.as_os_str()));
    writeln!(
        out,
        "FAIL: {} animated CSS file(s) missing prefers-reduced-motion",
        bad.len()
    )?;
    for path in &bad {
        writeln!(out, "{}", relative(path, root).display())?;
    }
    Ok(1)
}

pub(super) fn inline_handlers(root: &Path, out: &mut impl Write) -> io::Result<u8> {
    let handlers = pattern(r#"(?i)\bon[a-zİı]+[\s\x1c-\x1f]*=[\s\x1c-\x1f]*""#)?;
    let mut count = 0;
    let mut by_file = Vec::new();
    for path in tree::files(root, ".html", &["vendor"]) {
        let Ok(text) = tree::read(&path) else {
            continue;
        };
        let total = handlers.find_iter(&text).count();
        if total > 0 {
            count += total;
            by_file.push((path, total));
        }
    }

    by_file.sort_by(|left, right| right.1.cmp(&left.1));
    writeln!(
        out,
        "Inline on* handlers in suite HTML (non-vendor): {count} (budget {HANDLER_BUDGET})"
    )?;
    for (path, count) in by_file.iter().take(10) {
        writeln!(out, "  {count:4}  {}", relative(path, root).display())?;
    }
    if count > HANDLER_BUDGET {
        writeln!(
            out,
            "FAIL: inline handler count increased above budget ({count} > {HANDLER_BUDGET})"
        )?;
        return Ok(1);
    }
    writeln!(out, "OK: inline handler count within budget")?;
    Ok(0)
}

pub(super) fn duplicate_scripts(root: &Path, out: &mut impl Write) -> io::Result<u8> {
    let script = pattern(r#"(?i)<script[^>]+src=["']([^"']+)["']"#)?;
    let mut duplicates = 0;
    let mut pages = tree::files(root, ".html", &[]);
    pages.sort();
    for page in pages {
        let Ok(text) = tree::read(&page) else {
            continue;
        };
        let mut seen = HashMap::new();
        let mut order = Vec::new();
        for capture in script.captures_iter(&text) {
            let Some(raw) = capture.get(1).map(|found| found.as_str()) else {
                continue;
            };
            if raw.starts_with("http://") || raw.starts_with("https://") || raw.starts_with("//") {
                continue;
            }
            let path = raw.split_once('?').map_or(raw, |(path, _)| path);
            let count = seen.entry(path).or_insert(0);
            if *count == 0 {
                order.push(path);
            }
            *count += 1;
        }
        for path in order {
            let count = seen[path];
            if count > 1 {
                duplicates += 1;
                writeln!(out, "{}: {path} loaded {count} times", page.display())?;
            }
        }
    }
    writeln!(out, "duplicate first-party scripts: {duplicates}")?;
    Ok(u8::from(duplicates > 0))
}

pub(super) fn js_size(root: &Path, out: &mut impl Write, err: &mut impl Write) -> io::Result<u8> {
    if !root.is_dir() {
        writeln!(err, "FAIL: suite root not found: {}", root.display())?;
        return Ok(2);
    }

    let mut bad = Vec::new();
    for path in tree::files(root, ".js", &["vendor", "node_modules"]) {
        if path
            .file_name()
            .is_some_and(|name| name.to_string_lossy().contains(".bak"))
        {
            continue;
        }
        let text = match tree::read(&path) {
            Ok(text) => text,
            Err(error) => {
                writeln!(err, "ERR reading {}: {error}", path.display())?;
                return Ok(2);
            }
        };
        let lines = text.lines().count();
        if lines > LINE_LIMIT {
            bad.push((path, lines));
        }
    }
    if bad.is_empty() {
        writeln!(
            out,
            "OK: no JS module under {} exceeds {LINE_LIMIT} lines",
            root.display()
        )?;
        return Ok(0);
    }
    bad.sort_by(|left, right| {
        right
            .1
            .cmp(&left.1)
            .then_with(|| left.0.as_os_str().cmp(right.0.as_os_str()))
    });
    for (path, lines) in &bad {
        writeln!(out, "{lines}\t{}", path.display())?;
    }
    writeln!(
        err,
        "FAIL: {} JS module(s) under {} exceed {LINE_LIMIT} lines",
        bad.len(),
        root.display()
    )?;
    Ok(1)
}

fn relative<'a>(path: &'a Path, root: &Path) -> &'a Path {
    path.strip_prefix(root).unwrap_or(path)
}
