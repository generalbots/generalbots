//! #3735: Check that project CSV imports and exports share quoted fields and progress.

use std::fs;
use std::process::ExitCode;

const IMPORTER: &str = "botserver/crates/botproject/src/import/import_csv.rs";
const IMPORT_MOD: &str = "botserver/crates/botproject/src/import/mod.rs";
const EXPORTER: &str = "botserver/crates/botproject/src/export.rs";
const MANIFEST: &str = "botserver/crates/botproject/Cargo.toml";
const TESTS: &str = "botserver/crates/botproject/src/import/import_csv_tests.rs";

fn require_all(problems: &mut Vec<String>, file: &str, text: &str, needles: &[&str]) {
    for &needle in needles {
        if !text.contains(needle) {
            problems.push(format!("{file}: expected to find {needle:?}"));
        }
    }
}

fn check_contract(mut read: impl FnMut(&str) -> Option<String>) -> Vec<String> {
    let mut problems = Vec::new();
    let mut read_source = |file: &str, problems: &mut Vec<String>| {
        read(file).unwrap_or_else(|| {
            problems.push(format!("{file}: file is missing or unreadable"));
            String::new()
        })
    };

    let import_source = read_source(IMPORTER, &mut problems);
    let import_mod_source = read_source(IMPORT_MOD, &mut problems);
    let export_source = read_source(EXPORTER, &mut problems);
    let manifest_source = read_source(MANIFEST, &mut problems);

    require_all(
        &mut problems,
        IMPORTER,
        &import_source,
        &["csv::ReaderBuilder", "\"progress\"", "\"percent_complete\""],
    );
    if import_source.contains("split(',')") || import_source.contains(".lines()") {
        problems.push(format!(
            "{IMPORTER}: must not split rows on commas or line endings by hand"
        ));
    }

    require_all(
        &mut problems,
        IMPORT_MOD,
        &import_mod_source,
        &["mod import_csv;"],
    );
    if !manifest_source.contains("csv = { workspace = true }") {
        problems.push(format!(
            "{MANIFEST}: the botproject crate must depend on the workspace csv crate"
        ));
    }

    require_all(
        &mut problems,
        EXPORTER,
        &export_source,
        &["name,start,end,duration,progress", "task.percent_complete"],
    );
    if !export_source.contains("fn export_csv") {
        problems.push(format!("{EXPORTER}: export_csv is missing"));
    }

    let test_source = read_source(TESTS, &mut problems);
    require_all(
        &mut problems,
        TESTS,
        &test_source,
        &["quoted_newline", "percent_values", "escaped_quotes"],
    );
    problems
}

fn main() -> ExitCode {
    let problems = check_contract(|file| {
        fs::read(file)
            .ok()
            .map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
    });
    if problems.is_empty() {
        println!("Project CSV contract: ok (quoted fields + progress round-trip)");
        ExitCode::SUCCESS
    } else {
        eprintln!("Project CSV contract: FAIL");
        for problem in problems {
            eprintln!("  - {problem}");
        }
        ExitCode::FAILURE
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn source(file: &str) -> Option<String> {
        let text = match file {
            IMPORTER => r#"csv::ReaderBuilder "progress" "percent_complete""#,
            IMPORT_MOD => "mod import_csv;",
            EXPORTER => "fn export_csv name,start,end,duration,progress task.percent_complete",
            MANIFEST => "csv = { workspace = true }",
            TESTS => "quoted_newline percent_values escaped_quotes",
            _ => return None,
        };
        Some(text.to_owned())
    }

    #[test]
    fn test_contract_accepts_csv_reader_and_progress_round_trip() {
        assert!(check_contract(source).is_empty());
    }

    #[test]
    fn test_contract_rejects_manual_splitting_and_dropped_progress() {
        let problems = check_contract(|file| match file {
            IMPORTER => Some(format!("{} .lines()", source(file)?)),
            EXPORTER => Some("fn export_csv name,start,end,duration".to_owned()),
            _ => source(file),
        });
        assert_eq!(
            problems,
            [
                format!("{IMPORTER}: must not split rows on commas or line endings by hand"),
                format!("{EXPORTER}: expected to find \"name,start,end,duration,progress\""),
                format!("{EXPORTER}: expected to find \"task.percent_complete\""),
            ]
        );
    }
}
