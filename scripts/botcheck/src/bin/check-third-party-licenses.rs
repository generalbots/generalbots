//! Guard #2480: third-party components have a complete license record.

use std::collections::{BTreeMap, BTreeSet};
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

const DEFAULT_TOML: &str = "botserver/3rdparty.toml";
const DEFAULT_LICENSES: &str = "LICENSES-desktop.md";
const DEFAULT_SERVED: &str = "botui/ui/suite/about/licenses";
const DEFAULT_NOTICE: &str = "desktop/os/licenses/NOTICE";

fn component_keys(path: &Path) -> Result<Vec<String>, Box<dyn std::error::Error>> {
    let text = fs::read_to_string(path)?;
    let value: toml::Value = toml::from_str(&text)?;
    let mut keys: Vec<String> = value
        .get("components")
        .and_then(toml::Value::as_table)
        .map(|table| table.keys().cloned().collect())
        .unwrap_or_default();
    keys.sort();
    Ok(keys)
}

fn license_rows(path: &Path) -> Result<BTreeMap<String, Vec<String>>, Box<dyn std::error::Error>> {
    let text = fs::read_to_string(path)?;
    let mut rows = BTreeMap::new();
    for raw in text.lines() {
        let line = raw.trim();
        if !line.starts_with('|') || line.starts_with("|---") {
            continue;
        }
        let prefix: String = line.chars().take(4).collect();
        if prefix.contains("---") {
            continue;
        }
        let trimmed = line.trim_matches('|');
        let cells: Vec<String> = trimmed.split('|').map(|cell| cell.trim().to_string()).collect();
        if cells.len() != 6 {
            continue;
        }
        if cells[0].to_lowercase() == "component" {
            continue;
        }
        let key = cells[0].trim_matches('`').to_string();
        rows.insert(key, cells);
    }
    Ok(rows)
}

fn problems(keys: &[String], rows: &BTreeMap<String, Vec<String>>) -> Vec<String> {
    let mut found = Vec::new();
    for key in keys {
        let Some(cells) = rows.get(key) else {
            found.push(format!("{key}: missing from LICENSES-desktop.md"));
            continue;
        };
        if cells[3].is_empty() || cells[3] == "-" {
            found.push(format!("{key}: no SPDX license identifier"));
        }
        if cells[4].is_empty() || !cells[4].starts_with("http") {
            found.push(format!("{key}: no upstream source URL"));
        }
        if cells[5].is_empty() {
            found.push(format!("{key}: no license text location"));
        }
    }
    let known: BTreeSet<&String> = keys.iter().collect();
    for key in rows.keys() {
        if !known.contains(key) {
            found.push(format!("{key}: listed in LICENSES-desktop.md but not in 3rdparty.toml"));
        }
    }
    found
}

fn served_copy_problems(served: &Path, licenses: &Path, notice: &Path) -> Result<Vec<String>, Box<dyn std::error::Error>> {
    let mut found = Vec::new();
    for (name, source) in [("LICENSES-desktop.md", licenses), ("NOTICE", notice)] {
        let copy = served.join(name);
        if !copy.is_file() {
            found.push(format!("{}: missing served copy of {name}", copy.display()));
        } else if fs::read(&copy)? != fs::read(source)? {
            found.push(format!("{}: differs from {}; refresh the served copy", copy.display(), source.display()));
        }
    }
    Ok(found)
}

fn run() -> Result<ExitCode, Box<dyn std::error::Error>> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let args: Vec<String> = env::args().skip(1).collect();
    let mut toml_path = root.join(DEFAULT_TOML);
    let mut licenses = root.join(DEFAULT_LICENSES);
    let mut served = root.join(DEFAULT_SERVED);
    let notice = root.join(DEFAULT_NOTICE);
    let mut index = 0;
    while index < args.len() {
        let target = match args[index].as_str() {
            "--toml" => &mut toml_path,
            "--licenses" => &mut licenses,
            "--served" => &mut served,
            _ => return Ok(ExitCode::from(2)),
        };
        index += 1;
        if let Some(value) = args.get(index) {
            *target = PathBuf::from(value);
        } else {
            return Ok(ExitCode::from(2));
        }
        index += 1;
    }
    for path in [&toml_path, &licenses] {
        if !path.is_file() {
            eprintln!("missing {}", path.display());
            return Ok(ExitCode::FAILURE);
        }
    }
    if !root.join("LICENSE").is_file() {
        eprintln!("missing LICENSE (the MIT text for General Bots itself)");
        return Ok(ExitCode::FAILURE);
    }
    let keys = component_keys(&toml_path)?;
    let rows = license_rows(&licenses)?;
    let mut found = problems(&keys, &rows);
    found.extend(served_copy_problems(&served, &licenses, &notice)?);
    if found.is_empty() {
        println!("{} components have a license entry", keys.len());
        Ok(ExitCode::SUCCESS)
    } else {
        eprintln!("Third-party license record is incomplete (#2480):");
        for item in found {
            eprintln!("  {item}");
        }
        eprintln!("Add or fix the row in LICENSES-desktop.md; every component in botserver/3rdparty.toml must name its license and source.");
        Ok(ExitCode::FAILURE)
    }
}

fn main() -> ExitCode {
    match run() {
        Ok(code) => code,
        Err(error) => { eprintln!("check-third-party-licenses: {error}"); ExitCode::FAILURE }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_and_stale_rows_are_reported() {
        let mut rows = BTreeMap::new();
        rows.insert("a".to_string(), vec!["a".to_string(), "A".to_string(), "1".to_string(), "MIT".to_string(), "https://example.test".to_string(), "LICENSE".to_string()]);
        let found = problems(&["a".to_string(), "b".to_string()], &rows);
        assert!(found.iter().any(|item| item.contains("b: missing")));
        assert!(!found.iter().any(|item| item.contains("a:")));
    }
}
