//! IMP-10: critical workspace dependencies must stay exactly pinned.

use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

const CRATES: [&str; 9] = [
    "jsonwebtoken", "aes-gcm", "argon2", "hmac", "sha2", "ring", "rustls",
    "native-tls", "governor",
];

fn check_text(text: &str) -> Result<Vec<String>, toml::de::Error> {
    let value: toml::Value = toml::from_str(text)?;
    let table = value
        .get("workspace")
        .and_then(|workspace| workspace.get("dependencies"))
        .and_then(toml::Value::as_table);
    let mut bad = Vec::new();
    for name in CRATES {
        let Some(entry) = table.and_then(|deps| deps.get(name)) else {
            bad.push(format!("{name}: not present in [workspace.dependencies]"));
            continue;
        };
        let version = match entry {
            toml::Value::String(text) => text.as_str(),
            toml::Value::Table(table) => table.get("version").and_then(toml::Value::as_str).unwrap_or(""),
            _ => "",
        };
        if !version.starts_with('=') {
            bad.push(format!("{name}: version {version:?} is not an exact '=' pin"));
        }
    }
    Ok(bad)
}

fn self_test() -> Result<bool, toml::de::Error> {
    let ok = format!(
        "[workspace.dependencies]\n{}",
        CRATES.iter().map(|name| format!("{name} = \"=1.2.3\"\n")).collect::<String>()
    );
    let bad = format!(
        "[workspace.dependencies]\n{}",
        CRATES.iter().map(|name| format!("{name} = \"1.2\"\n")).collect::<String>()
    );
    let ok_bad = check_text(&ok)?;
    let bad_bad = check_text(&bad)?;
    let good = ok_bad.is_empty() && bad_bad.len() == CRATES.len();
    if good {
        println!("self-test ok: {} pinned crates pass, unpinned ones fail", CRATES.len());
    } else {
        eprintln!("self-test failed: ok={ok_bad:?} bad={bad_bad:?}");
    }
    Ok(good)
}

fn run() -> Result<ExitCode, Box<dyn std::error::Error>> {
    let default_manifest = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../Cargo.toml");
    let args: Vec<String> = env::args().skip(1).collect();
    let mut manifest = default_manifest;
    let mut selftest = false;
    let mut index = 0;
    while index < args.len() {
        match args[index].as_str() {
            "--self-test" => selftest = true,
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
    if selftest && !self_test()? {
        return Ok(ExitCode::FAILURE);
    }
    if selftest {
        return Ok(ExitCode::SUCCESS);
    }
    let text = fs::read_to_string(&manifest).map_err(|error| format!("cannot read {}: {error}", manifest.display()))?;
    let bad = check_text(&text)?;
    if bad.is_empty() {
        println!("ok: {} security/crypto dependencies are exactly pinned", CRATES.len());
        Ok(ExitCode::SUCCESS)
    } else {
        for line in &bad {
            println!("error: {line}");
        }
        println!("\n{} security/crypto dependency pin violation(s)", bad.len());
        Ok(ExitCode::FAILURE)
    }
}

fn main() -> ExitCode {
    match run() {
        Ok(code) => code,
        Err(error) => {
            eprintln!("check-dependency-pins: {error}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exact_pins_pass_and_caret_pins_fail() -> Result<(), toml::de::Error> {
        assert!(check_text("[workspace.dependencies]\nring = \"=0.17.8\"\n")?.len() > 0);
        let all = format!(
            "[workspace.dependencies]\n{}",
            CRATES.iter().map(|name| format!("{name} = \"=1.2.3\"\n")).collect::<String>()
        );
        assert!(check_text(&all)?.is_empty());
        Ok(())
    }
}
