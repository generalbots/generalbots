//! Feature-stub guard (#2586): `mobile` and `thin-client` must be real features.
//!
//! Replaces the inline Python block that used to live in `.github/workflows/ci.yml`.
//! Reads only `botapp/Cargo.toml`; never runs cargo.

use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

const NAMES: [&str; 2] = ["mobile", "thin-client"];

fn repo_root() -> PathBuf {
    let joined = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    fs::canonicalize(&joined).unwrap_or(joined)
}

fn is_empty(value: Option<&toml::Value>) -> bool {
    match value {
        Some(toml::Value::Array(items)) => items.is_empty(),
        Some(toml::Value::String(text)) => text.trim().is_empty(),
        Some(toml::Value::Table(table)) => table.is_empty(),
        Some(toml::Value::Boolean(flag)) => !*flag,
        Some(_) => false,
        None => true,
    }
}

fn empty_names(document: &toml::Value) -> Vec<&'static str> {
    let features = document.get("features").and_then(toml::Value::as_table);
    let mut missing = Vec::new();
    for name in NAMES {
        let value = features.and_then(|table| table.get(name));
        if is_empty(value) {
            missing.push(name);
        }
    }
    missing
}

fn self_test() -> Result<(), String> {
    let empty_doc: toml::Value =
        toml::from_str("[features]\nmobile = []\nthin-client = []\n")
            .map_err(|error| error.to_string())?;
    if empty_names(&empty_doc) != NAMES.to_vec() {
        return Err("guard self-test did not detect empty stubs".to_string());
    }
    let implemented: toml::Value = toml::from_str(
        "[features]\nmobile = [\"tauri\"]\nthin-client = [\"mobile\"]\n",
    )
    .map_err(|error| error.to_string())?;
    if !empty_names(&implemented).is_empty() {
        return Err("guard self-test rejected implemented features".to_string());
    }
    let multiline: toml::Value =
        toml::from_str("[features]\nmobile = [\n  \"tauri\",\n]\n")
            .map_err(|error| error.to_string())?;
    if empty_names(&multiline) != vec!["thin-client"] {
        return Err("guard self-test missed an empty thin-client feature".to_string());
    }
    let missing_table: toml::Value =
        toml::from_str("[package]\nname = \"botapp\"\n")
            .map_err(|error| error.to_string())?;
    if empty_names(&missing_table) != NAMES.to_vec() {
        return Err("guard self-test accepted a manifest without features".to_string());
    }
    println!("self-test: OK");
    Ok(())
}

fn run() -> Result<ExitCode, String> {
    let args: Vec<String> = env::args().skip(1).collect();
    let mut manifest = repo_root().join("botapp").join("Cargo.toml");
    let mut self_test_flag = false;
    let mut index = 0usize;
    while index < args.len() {
        match args[index].as_str() {
            "-h" | "--help" => {
                println!(
                    "usage: check-mobile-features [-h] [--manifest PATH] [--self-test]"
                );
                return Ok(ExitCode::SUCCESS);
            }
            "--self-test" => self_test_flag = true,
            "--manifest" => {
                index += 1;
                match args.get(index) {
                    Some(value) => manifest = PathBuf::from(value),
                    None => {
                        eprintln!("check-mobile-features: error: argument --manifest: expected one argument");
                        return Ok(ExitCode::from(2));
                    }
                }
            }
            other => {
                if let Some(value) = other.strip_prefix("--manifest=") {
                    manifest = PathBuf::from(value);
                } else {
                    eprintln!("check-mobile-features: error: unrecognized arguments: {other}");
                    return Ok(ExitCode::from(2));
                }
            }
        }
        index += 1;
    }
    if self_test_flag {
        return match self_test() {
            Ok(()) => Ok(ExitCode::SUCCESS),
            Err(error) => {
                eprintln!("self-test: {error}");
                Ok(ExitCode::FAILURE)
            }
        };
    }
    let text = fs::read_to_string(&manifest)
        .map_err(|error| format!("{}: {error}", manifest.display()))?;
    let document: toml::Value =
        toml::from_str(&text).map_err(|error| format!("{}: {error}", manifest.display()))?;
    let missing = empty_names(&document);
    let display = manifest
        .strip_prefix(repo_root())
        .map(|path| path.display().to_string())
        .unwrap_or_else(|_| manifest.display().to_string());
    if missing.is_empty() {
        println!("{display}: mobile and thin-client are real features");
        Ok(ExitCode::SUCCESS)
    } else {
        eprintln!(
            "::error::{display} still declares empty mobile feature stubs: {} - implement them before Phase B",
            missing.join(", ")
        );
        Ok(ExitCode::FAILURE)
    }
}

fn main() -> ExitCode {
    match run() {
        Ok(code) => code,
        Err(error) => {
            eprintln!("check-mobile-features: {error}");
            ExitCode::from(2)
        }
    }
}
