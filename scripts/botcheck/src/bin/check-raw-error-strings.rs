//! Ratchet guard for raw `(StatusCode, String)` error bodies (issue #2414).
//!
//! Mirrors `scripts/check_raw_error_strings.py`: counts the exact tuple type in
//! `botserver/src` and `botserver/crates` against a JSON ceiling in
//! `issues/error-strings-baseline.json`.
//!
//! Exit codes: 0 = at/below baseline, 1 = growth, 2 = usage/baseline error.

use serde_json::Value;
use std::collections::BTreeMap;
use std::env;
use std::ffi::OsString;
use std::fs;
use std::io;
use std::path::{Component, Path, PathBuf};
use std::process::ExitCode;

const SCAN_DIRS: [&str; 2] = ["botserver/src", "botserver/crates"];
const PATTERN: &str = "(StatusCode, String)";
const SKIP_DIRS: [&str; 7] = [
    ".git",
    ".venv",
    "__pycache__",
    "node_modules",
    "target",
    "vendor",
    "work",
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

fn relative_path(path: &Path, root: &Path) -> String {
    let target = absolute_clean(path);
    let base = absolute_clean(root);
    let target_parts: Vec<Component<'_>> = target.components().collect();
    let base_parts: Vec<Component<'_>> = base.components().collect();
    let mut common = 0usize;
    while common < target_parts.len()
        && common < base_parts.len()
        && target_parts[common] == base_parts[common]
    {
        common += 1;
    }
    let mut pieces: Vec<String> = Vec::new();
    for part in &base_parts[common..] {
        if matches!(part, Component::Normal(_)) {
            pieces.push("..".to_string());
        }
    }
    for part in &target_parts[common..] {
        match part {
            Component::Normal(value) => pieces.push(value.to_string_lossy().into_owned()),
            Component::ParentDir => pieces.push("..".to_string()),
            Component::CurDir => {}
            _ => {}
        }
    }
    if pieces.is_empty() {
        ".".to_string()
    } else {
        pieces.join("/")
    }
}

fn is_skipped_dir(name: &OsString) -> bool {
    match name.to_str() {
        Some(name) => SKIP_DIRS.contains(&name),
        None => false,
    }
}

fn walk_rs(
    root: &Path,
    dir: &Path,
    per_file: &mut BTreeMap<String, usize>,
) -> io::Result<()> {
    let entries = match fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(_) => return Ok(()),
    };
    let mut names: Vec<OsString> = Vec::new();
    for entry in entries.flatten() {
        names.push(entry.file_name());
    }
    names.sort();

    let mut subdirs: Vec<PathBuf> = Vec::new();
    let mut files: Vec<PathBuf> = Vec::new();
    for name in names {
        let path = dir.join(&name);
        if path.is_dir() {
            if !is_skipped_dir(&name) {
                subdirs.push(path);
            }
        } else if path.is_file() && name.to_string_lossy().ends_with(".rs") {
            files.push(path);
        }
    }

    for path in files {
        let bytes = fs::read(&path)?;
        let text = String::from_utf8_lossy(&bytes);
        let count = text.matches(PATTERN).count();
        if count > 0 {
            let rel = match path.strip_prefix(root) {
                Ok(relative) => relative.to_string_lossy().into_owned(),
                Err(_) => path.to_string_lossy().into_owned(),
            };
            let entry = per_file.entry(rel).or_insert(0);
            *entry += count;
        }
    }
    for subdir in subdirs {
        walk_rs(root, &subdir, per_file)?;
    }
    Ok(())
}

fn count_sites(root: &Path) -> io::Result<(u64, BTreeMap<String, usize>)> {
    let mut per_file = BTreeMap::new();
    for scan_dir in SCAN_DIRS {
        let base = root.join(scan_dir);
        if !base.is_dir() {
            continue;
        }
        walk_rs(root, &base, &mut per_file)?;
    }
    let total: usize = per_file.values().sum();
    Ok((total as u64, per_file))
}

fn load_ceiling(path: &Path) -> Result<u64, ()> {
    let raw = match fs::read_to_string(path) {
        Ok(raw) => raw,
        Err(error) => {
            eprintln!(
                "check_raw_error_strings: cannot load baseline {}: {error}",
                path.display()
            );
            return Err(());
        }
    };
    let data: Value = match serde_json::from_str(&raw) {
        Ok(data) => data,
        Err(error) => {
            eprintln!(
                "check_raw_error_strings: cannot load baseline {}: {error}",
                path.display()
            );
            return Err(());
        }
    };
    let ceiling = data
        .as_object()
        .and_then(|object| object.get("total"))
        .and_then(|value| value.as_u64());
    match ceiling {
        Some(ceiling) => Ok(ceiling),
        None => {
            eprintln!(
                "check_raw_error_strings: baseline {} has no non-negative integer 'total'",
                path.display()
            );
            Err(())
        }
    }
}

fn sorted_per_file(per_file: &BTreeMap<String, usize>) -> Vec<(&str, usize)> {
    let mut entries: Vec<(&str, usize)> = per_file
        .iter()
        .map(|(path, count)| (path.as_str(), *count))
        .collect();
    entries.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(b.0)));
    entries
}

fn write_baseline(
    path: &Path,
    total: u64,
    per_file: &BTreeMap<String, usize>,
) -> Result<(), Box<dyn std::error::Error>> {
    let mut out = String::new();
    out.push_str("{\n");
    out.push_str("  \"issue\": 2414,\n");
    out.push_str("  \"pattern\": ");
    out.push_str(&serde_json::to_string(PATTERN)?);
    out.push_str(",\n");
    out.push_str("  \"scope\": [\n");
    out.push_str("    \"botserver/src\",\n");
    out.push_str("    \"botserver/crates\"\n");
    out.push_str("  ],\n");
    out.push_str(&format!("  \"total\": {total},\n"));
    let ordered = sorted_per_file(per_file);
    if ordered.is_empty() {
        out.push_str("  \"per_file\": {}\n");
    } else {
        out.push_str("  \"per_file\": {\n");
        for (index, (file, count)) in ordered.iter().enumerate() {
            out.push_str("    ");
            out.push_str(&serde_json::to_string(file)?);
            out.push_str(&format!(": {count}"));
            if index + 1 < ordered.len() {
                out.push(',');
            }
            out.push('\n');
        }
        out.push_str("  }\n");
    }
    out.push_str("}\n");

    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)?;
        }
    }
    fs::write(path, out)?;
    Ok(())
}

fn usage_error(message: &str) -> ExitCode {
    eprintln!(
        "usage: check-raw-error-strings [-h] [--baseline BASELINE] [--update]"
    );
    eprintln!("check-raw-error-strings: error: {message}");
    ExitCode::from(2)
}

fn print_help() {
    println!("usage: check-raw-error-strings [-h] [--baseline BASELINE] [--update]");
    println!();
    println!("Raw error-string budget guard (#2414)");
    println!();
    println!("options:");
    println!("  -h, --help           show this help message and exit");
    println!("  --baseline BASELINE  baseline JSON path");
    println!("  --update             lower the ceiling to the current count (never raises it)");
}

fn run() -> ExitCode {
    let root = match env::var_os("GB_ERROR_STRINGS_ROOT") {
        Some(value) if !value.is_empty() => PathBuf::from(value),
        _ => Path::new(env!("CARGO_MANIFEST_DIR")).join("../.."),
    };
    let root = absolute_clean(&root);
    let default_baseline = root.join("issues").join("error-strings-baseline.json");

    let mut baseline: Option<PathBuf> = None;
    let mut update = false;
    let mut args = env::args_os().skip(1);
    while let Some(arg) = args.next() {
        let lossy = arg.to_string_lossy().into_owned();
        if arg == "--update" {
            update = true;
        } else if arg == "--baseline" {
            match args.next() {
                Some(value) => {
                    let value_lossy = value.to_string_lossy();
                    if value_lossy.starts_with('-') && value_lossy.len() > 1 {
                        return usage_error("argument --baseline: expected one argument");
                    }
                    baseline = Some(PathBuf::from(value));
                }
                None => return usage_error("argument --baseline: expected one argument"),
            }
        } else if let Some(value) = lossy.strip_prefix("--baseline=") {
            baseline = Some(PathBuf::from(value));
        } else if arg == "-h" || arg == "--help" {
            print_help();
            return ExitCode::SUCCESS;
        } else {
            return usage_error(&format!("unrecognized arguments: {lossy}"));
        }
    }
    let baseline = match baseline {
        Some(path) => path,
        None => default_baseline,
    };

    let (total, per_file) = match count_sites(&root) {
        Ok(result) => result,
        Err(error) => {
            eprintln!("check_raw_error_strings: scan failed: {error}");
            return ExitCode::from(2);
        }
    };
    let ceiling = match load_ceiling(&baseline) {
        Ok(ceiling) => ceiling,
        Err(()) => return ExitCode::from(2),
    };

    if update {
        if total > ceiling {
            println!(
                "check_raw_error_strings: refusing to raise the ceiling ({total} > baseline {ceiling}); fix the growth first"
            );
            return ExitCode::from(1);
        }
        if let Err(error) = write_baseline(&baseline, total, &per_file) {
            eprintln!(
                "check_raw_error_strings: cannot write baseline {}: {error}",
                baseline.display()
            );
            return ExitCode::from(1);
        }
        println!(
            "check_raw_error_strings: baseline lowered to {total} (was {ceiling}) at {}",
            relative_path(&baseline, &root)
        );
        return ExitCode::SUCCESS;
    }

    if total > ceiling {
        println!(
            "check_raw_error_strings: FAIL — {total} raw error bodies > ceiling {ceiling} (+{}) in {}",
            total - ceiling,
            relative_path(&baseline, &root)
        );
        for (path, count) in sorted_per_file(&per_file).into_iter().take(20) {
            println!("  {count:4}  {path}");
        }
        println!("  remediation: return SafeErrorResponse via botsecurity_core::error_sanitizer");
        return ExitCode::from(1);
    }

    let note = if total < ceiling {
        format!(" ({} fewer; lower the ceiling with --update)", ceiling - total)
    } else {
        String::new()
    };
    println!(
        "check_raw_error_strings: OK — {total} raw error bodies at/below ceiling {ceiling}{note}"
    );
    ExitCode::SUCCESS
}

fn main() -> ExitCode {
    run()
}
