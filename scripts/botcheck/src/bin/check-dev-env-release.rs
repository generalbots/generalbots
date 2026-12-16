//! Static release proof for botlib's development-only environment macros.

use regex::Regex;
use std::collections::HashSet;
use std::error::Error;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

const SOURCE: &str = "botlib/src/dev_env.rs";
const DEV_ONLY: &str = "scripts/dev_only.json";
const MACROS: [&str; 3] = ["dev_env_value", "dev_env_truthy", "dev_env_present"];
const DEBUG_BRANCH: &str = "#[cfg(debug_assertions)]";
const RELEASE_BRANCH: &str = "#[cfg(not(debug_assertions))]";
const MACRO_DECL: &str = r"(?m)^[ \t]*macro_rules!\s+([A-Za-z0-9_]+)\s*";
const TEST_MODULE: &str = r"(?m)^\s*#!\[cfg\(\s*test\s*\)\]";
const RAW_READ: &str = r#"\b(?:std::env|env)::var(?:_os)?\s*\(\s*"([^"]+)""#;

fn canonical_dev_only(text: &str) -> Result<HashSet<String>, Box<dyn Error>> {
    let entries: Vec<String> = serde_json::from_str(text)?;
    if entries.is_empty() || entries.iter().any(String::is_empty) {
        return Err("DEV_ONLY must contain nonempty names".into());
    }
    let count = entries.len();
    let names: HashSet<_> = entries.into_iter().collect();
    if names.len() != count {
        return Err("DEV_ONLY contains duplicate names".into());
    }
    Ok(names)
}

// The monitored macro declarations and their cfg branches use brace-delimited
// blocks. This check follows those blocks without attempting macro expansion.
fn braced_body(text: &str) -> Option<&str> {
    let text = text.trim_start().strip_prefix('{')?;
    let mut depth = 1;
    for (index, character) in text.char_indices() {
        match character {
            '{' => depth += 1,
            '}' => depth -= 1,
            _ => {}
        }
        if depth == 0 {
            return Some(&text[..index]);
        }
    }
    None
}

fn cfg_branch<'a>(source: &'a str, attribute: &str) -> Option<&'a str> {
    source.match_indices(attribute).find_map(|(index, _)| {
        let line_start = source[..index].rfind('\n').map_or(0, |newline| newline + 1);
        if source[line_start..index].trim().is_empty() {
            braced_body(&source[index + attribute.len()..])
        } else {
            None
        }
    })
}

fn macro_problems(text: &str, pattern: &Regex) -> Vec<String> {
    let mut problems = Vec::new();
    for name in MACROS {
        let declaration = pattern.captures_iter(text).find_map(|capture| {
            capture.get(1).filter(|matched| matched.as_str() == name)?;
            capture.get(0)
        });
        let Some(declaration) = declaration else {
            problems.push(format!("missing macro_rules! {name}"));
            continue;
        };
        let Some(body) = braced_body(&text[declaration.end()..]) else {
            problems.push(format!("{name}: missing macro body"));
            continue;
        };
        let debug = cfg_branch(body, DEBUG_BRANCH);
        let release = cfg_branch(body, RELEASE_BRANCH);
        if debug.is_none() {
            problems.push(format!("{name}: missing debug-only branch"));
        }
        if !debug.is_some_and(|branch| branch.contains("std::env::var")) {
            problems.push(format!("{name}: missing environment read in debug branch"));
        }
        if release.is_none() {
            problems.push(format!("{name}: missing release branch"));
        }
        if !release.is_some_and(|branch| branch.contains("Option::None")) {
            problems.push(format!("{name}: release branch does not supply None"));
        }
        if release.is_some_and(|branch| branch.contains("env::var")) {
            problems.push(format!("{name}: release branch reads the environment"));
        }
    }
    problems
}

fn scan_files(root: &Path) -> io::Result<Vec<PathBuf>> {
    let mut pending: Vec<_> = ["botlib", "botserver", "botapp"]
        .into_iter()
        .map(|base| root.join(base))
        .collect();
    let mut files = Vec::new();
    while let Some(directory) = pending.pop() {
        for entry in fs::read_dir(directory)? {
            let entry = entry?;
            let name = entry.file_name();
            let path = entry.path();
            if name == "tests" || name == "test" {
                continue;
            }
            if entry.file_type()?.is_dir() {
                pending.push(path);
            } else if is_production_source(path.strip_prefix(root).unwrap_or(&path)) {
                files.push(path);
            }
        }
    }
    files.sort();
    Ok(files)
}

fn is_production_source(path: &Path) -> bool {
    let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
        return false;
    };
    path != Path::new(SOURCE)
        && name.ends_with(".rs")
        && !["_test.rs", "_tests.rs", "tests.rs"]
            .iter()
            .any(|suffix| name.ends_with(*suffix))
}

fn raw_reads<'a>(
    source: &'a str,
    test_module: &Regex,
    raw_read: &Regex,
    dev_only: &HashSet<String>,
) -> Vec<&'a str> {
    if test_module.is_match(source) {
        return Vec::new();
    }
    raw_read
        .captures_iter(source)
        .map(|capture| capture.extract::<1>().1[0])
        .filter(|name| dev_only.contains(*name))
        .collect()
}

fn run(root: &Path) -> Result<Vec<String>, Box<dyn Error>> {
    let names = canonical_dev_only(&fs::read_to_string(root.join(DEV_ONLY))?)?;
    let text = fs::read_to_string(root.join(SOURCE))?;
    let mut problems = macro_problems(&text, &Regex::new(MACRO_DECL)?);
    let test_module = Regex::new(TEST_MODULE)?;
    let raw_read = Regex::new(RAW_READ)?;
    for path in scan_files(root)? {
        let source = fs::read(&path)?;
        let relative = path.strip_prefix(root).unwrap_or(&path);
        for name in raw_reads(
            &String::from_utf8_lossy(&source),
            &test_module,
            &raw_read,
            &names,
        ) {
            problems.push(format!(
                "raw production read of {name} in {}",
                relative.display()
            ));
        }
    }
    Ok(problems)
}

fn main() -> ExitCode {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    match run(&root) {
        Ok(problems) if problems.is_empty() => {
            println!("dev-env release proof: 3 macros retain debug-only reads and release-disabled branches");
            ExitCode::SUCCESS
        }
        Ok(problems) => {
            for problem in problems {
                println!("dev-env release proof: {problem}");
            }
            ExitCode::FAILURE
        }
        Err(error) => {
            eprintln!("dev-env release proof: {error}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MACRO_BODY: &str = r#" {
        ($name:expr) => {{
            #[cfg(debug_assertions)]
            { std::env::var($name).ok() }
            #[cfg(not(debug_assertions))]
            { ::core::option::Option::None }
        }};
    }
    "#;

    #[test]
    fn detects_moved_or_unguarded_reads_in_the_macros() -> Result<(), Box<dyn Error>> {
        let source: String = MACROS
            .into_iter()
            .map(|name| format!("macro_rules! {name}{MACRO_BODY}"))
            .collect();
        let declaration = Regex::new(MACRO_DECL)?;
        assert!(macro_problems(&source, &declaration).is_empty());

        let missing_debug = source.replacen(DEBUG_BRANCH, "", 1);
        assert!(macro_problems(&missing_debug, &declaration)
            .contains(&"dev_env_value: missing debug-only branch".into()));

        let moved_read = source.replacen(
            "{ ::core::option::Option::None }",
            "{ let _ = std::env::var($name); ::core::option::Option::None }",
            1,
        );
        assert!(macro_problems(&moved_read, &declaration)
            .contains(&"dev_env_value: release branch reads the environment".into()));
        let replaced_none = source.replacen("::core::option::Option::None", "Some(value)", 1);
        assert!(macro_problems(&replaced_none, &declaration)
            .contains(&"dev_env_value: release branch does not supply None".into()));
        Ok(())
    }

    #[test]
    fn flags_development_names_in_production_env_reads() -> Result<(), Box<dyn Error>> {
        let names = canonical_dev_only(r#"["DEBUG_ONLY"]"#)?;
        let cfg_test = Regex::new(TEST_MODULE)?;
        let raw = Regex::new(RAW_READ)?;
        let reads = r#"
            std::env::var("DEBUG_ONLY");
            env::var_os("DEBUG_ONLY");
            env::var("PERMITTED");
            dev_env_value!("DEBUG_ONLY");
        "#;
        assert_eq!(
            raw_reads(reads, &cfg_test, &raw, &names),
            ["DEBUG_ONLY", "DEBUG_ONLY"]
        );
        assert!(raw_reads(&format!("#![cfg(test)]\n{reads}"), &cfg_test, &raw, &names).is_empty());
        assert!(!is_production_source(Path::new(SOURCE)));
        assert!(!is_production_source(Path::new(
            "botserver/src/router_tests.rs"
        )));
        assert!(canonical_dev_only(r#"["DEBUG_ONLY", "DEBUG_ONLY"]"#).is_err());
        Ok(())
    }
}
