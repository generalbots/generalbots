//! Guard #2672 / IMP-10: security and crypto dependencies must use exact pins.

use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

const SECURITY_CRATES: [&str; 15] = [
    "aes-gcm", "argon2", "base64", "governor", "hex", "hmac", "jsonwebtoken",
    "native-tls", "rand", "rcgen", "ring", "rustls", "sha1", "sha2", "x509-parser",
];

fn versions(text: &str) -> Result<Vec<(String, String)>, toml::de::Error> {
    let value: toml::Value = toml::from_str(text)?;
    let table = value
        .get("workspace")
        .and_then(|workspace| workspace.get("dependencies"))
        .and_then(toml::Value::as_table);
    let mut result = Vec::new();
    for name in SECURITY_CRATES {
        let Some(entry) = table.and_then(|deps| deps.get(name)) else { continue };
        let version = match entry {
            toml::Value::String(text) => text.clone(),
            toml::Value::Table(table) => table.get("version").and_then(toml::Value::as_str).unwrap_or("").to_string(),
            _ => String::new(),
        };
        result.push((name.to_string(), version));
    }
    Ok(result)
}

fn problems(entries: &[(String, String)]) -> Vec<String> {
    let mut found = Vec::new();
    for name in SECURITY_CRATES {
        let value = entries
            .iter()
            .find(|(entry_name, _)| entry_name == name)
            .map(|(_, value)| value.as_str());
        match value {
            None => found.push(format!("{name}: missing from workspace dependencies")),
            Some(value) if !value.starts_with('=') => {
                found.push(format!("{name}: must be an exact pin, got '{value}'"));
            }
            Some(_) => {}
        }
    }
    found
}

fn run() -> Result<ExitCode, Box<dyn std::error::Error>> {
    let default_manifest = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../Cargo.toml");
    let args: Vec<String> = env::args().skip(1).collect();
    let mut manifest = default_manifest;
    let mut index = 0;
    while index < args.len() {
        match args[index].as_str() {
            "--manifest" => {
                index += 1;
                if let Some(value) = args.get(index) {
                    manifest = PathBuf::from(value);
                } else {
                    return Ok(ExitCode::from(2));
                }
            }
            _ => return Ok(ExitCode::from(2)),
        }
        index += 1;
    }
    let text = fs::read_to_string(&manifest)?;
    let issues = problems(&versions(&text)?);
    if issues.is_empty() {
        println!("All {} security/crypto dependencies are exactly pinned", SECURITY_CRATES.len());
        Ok(ExitCode::SUCCESS)
    } else {
        println!("Security/crypto dependencies must be pinned exactly (IMP-10):");
        for issue in issues {
            println!("  - {issue}");
        }
        Ok(ExitCode::FAILURE)
    }
}

fn main() -> ExitCode {
    match run() {
        Ok(code) => code,
        Err(error) => {
            eprintln!("check-security-dependency-pins: {error}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flags_missing_and_caret_pins() -> Result<(), toml::de::Error> {
        let entries = versions("[workspace.dependencies]\naes-gcm = \"=0.10.3\"\nring = \"0.17\"\n")?;
        let found = problems(&entries);
        assert!(found.iter().any(|issue| issue.contains("must be an exact pin")));
        assert!(found.iter().any(|issue| issue.contains("missing from workspace dependencies")));
        Ok(())
    }
}
