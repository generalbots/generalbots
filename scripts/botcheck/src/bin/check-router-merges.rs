//! Refuse multiple merges of one router, which panic during Axum startup.

use regex::Regex;
use std::collections::BTreeMap;
use std::env;
use std::error::Error;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

const MERGE: &str = r"\.merge\(\s*(?:crate::)?(?:main_module::)?([A-Za-z0-9_:]+?)::router\(\)\s*\)";

type Occurrences = BTreeMap<String, Vec<PathBuf>>;

fn record(found: &mut Occurrences, pattern: &Regex, path: &Path, source: &str) {
    for capture in pattern.captures_iter(source) {
        let (_, [router]) = capture.extract();
        found.entry(router.into()).or_default().push(path.into());
    }
}

fn scan(root: &Path, pattern: &Regex) -> Result<(Occurrences, usize), io::Error> {
    let mut pending = vec![root.join("botserver/src")];
    let mut found = Occurrences::new();
    let mut files = 0;
    while let Some(directory) = pending.pop() {
        for entry in fs::read_dir(directory)? {
            let entry = entry?;
            let path = entry.path();
            if entry.file_type()?.is_dir() {
                pending.push(path);
            } else if path.extension().is_some_and(|ext| ext == "rs") {
                let source = fs::read(&path)?;
                let relative = path.strip_prefix(root).unwrap_or(&path);
                record(
                    &mut found,
                    pattern,
                    relative,
                    &String::from_utf8_lossy(&source),
                );
                files += 1;
            }
        }
    }
    Ok((found, files))
}

fn violations(found: &Occurrences) -> Vec<String> {
    found
        .iter()
        .filter(|(_, paths)| paths.len() > 1)
        .map(|(router, paths)| {
            let mut places: Vec<String> = paths
                .iter()
                .map(|path| path.display().to_string())
                .collect();
            places.sort();
            format!(
                "{router}::router() is merged {} times: {}",
                places.len(),
                places.join(", "),
            )
        })
        .collect()
}

fn self_test(pattern: &Regex) -> Result<(), &'static str> {
    let mut single = Occurrences::new();
    let translation = "let a = a.merge(crate::main_module::translation::router());";
    record(&mut single, pattern, Path::new("x"), translation);
    if !violations(&single).is_empty() {
        return Err("a single merge must pass");
    }
    record(
        &mut single,
        pattern,
        Path::new("y"),
        "let b = b.merge(translation::router());",
    );
    if violations(&single) != ["translation::router() is merged 2 times: x, y"] {
        return Err("two merges of one router must be refused");
    }

    let mut wrapped = Occurrences::new();
    record(
        &mut wrapped,
        pattern,
        Path::new("x"),
        "api_router = api_router\n    .merge(crate::main_module::routes::migration::router());\n",
    );
    if wrapped.keys().map(String::as_str).collect::<Vec<_>>() != ["routes::migration"] {
        return Err("wrapped merge not recognised");
    }
    Ok(())
}

fn run() -> Result<ExitCode, Box<dyn Error>> {
    let pattern = Regex::new(MERGE)?;
    if env::args_os().skip(1).any(|arg| arg == "--self-test") {
        self_test(&pattern)?;
        println!("self-test: 3/3 cases behaved as expected");
        return Ok(ExitCode::SUCCESS);
    }
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let (found, files) = scan(&root, &pattern)?;
    let problems = violations(&found);
    if problems.is_empty() {
        println!(
            "router merges: OK — {} router(s), each merged once in {files} file(s)",
            found.len(),
        );
        return Ok(ExitCode::SUCCESS);
    }
    println!("router merges: FAIL");
    for problem in problems {
        println!("  {problem}");
    }
    println!(
        "\nA router may be merged exactly once; a second merge panics at boot\n\
         with 'Overlapping method route' (axum routing/path_router.rs)."
    );
    Ok(ExitCode::FAILURE)
}

fn main() -> ExitCode {
    match run() {
        Ok(status) => status,
        Err(error) => {
            eprintln!("router merges: {error}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cli_self_test_examples() -> Result<(), Box<dyn Error>> {
        self_test(&Regex::new(MERGE)?)?;
        Ok(())
    }

    #[test]
    fn counts_duplicate_merges_within_one_file_and_keeps_namespaced_routers_distinct(
    ) -> Result<(), regex::Error> {
        let mut found = Occurrences::new();
        record(
            &mut found,
            &Regex::new(MERGE)?,
            Path::new("router.rs"),
            ".merge(routes::goal_runs::router()).merge(routes::goal_runs::router())\n\
             .merge(goal_runs::router()).merge(other::router_with_options())",
        );
        assert_eq!(found.len(), 2);
        assert_eq!(
            violations(&found),
            ["routes::goal_runs::router() is merged 2 times: router.rs, router.rs"],
        );
        Ok(())
    }
}
