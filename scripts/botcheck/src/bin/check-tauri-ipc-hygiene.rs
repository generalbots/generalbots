//! Static guard for the Tauri IPC surface (#2497).

use serde_json::Value;
use std::fs;
use std::io;
use std::path::Path;
use std::process::ExitCode;

const CSP_FAILURE: &str = "CSP must be a real policy with no unsafe-inline";

fn read(path: &Path) -> io::Result<String> {
    fs::read_to_string(path)
        .map_err(|error| io::Error::new(error.kind(), format!("{}: {error}", path.display())))
}

fn read_json(path: &Path) -> io::Result<Value> {
    serde_json::from_str(&read(path)?).map_err(|error| {
        io::Error::new(
            io::ErrorKind::InvalidData,
            format!("{}: {error}", path.display()),
        )
    })
}

fn check_csp(conf: &Value, failures: &mut Vec<String>) {
    let csp = &conf["app"]["security"]["csp"];
    let valid = match csp {
        Value::String(policy) => {
            !policy.is_empty() && policy != "null" && !policy.contains("unsafe-inline")
        }
        // Tauri also permits a JSON object for its CSP directives.
        Value::Object(directives) => {
            !directives.is_empty() && !directives.contains_key("unsafe-inline")
        }
        Value::Array(items) => {
            !items.is_empty() && !items.iter().any(|item| item == "unsafe-inline")
        }
        _ => false,
    };
    if !valid {
        failures.push(CSP_FAILURE.to_owned());
    }
}

fn check_remote_urls(cap: &Value, name: &str, failures: &mut Vec<String>) -> io::Result<()> {
    let cap = cap.as_object().ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::InvalidData,
            format!("{name}: capability must be an object"),
        )
    })?;
    let Some(remote) = cap.get("remote") else {
        return Ok(());
    };
    let remote = remote.as_object().ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::InvalidData,
            format!("{name}: remote must be an object"),
        )
    })?;
    let Some(urls) = remote.get("urls") else {
        return Ok(());
    };
    let urls = urls.as_array().ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::InvalidData,
            format!("{name}: remote.urls must be an array"),
        )
    })?;
    for url in urls {
        let url = url.as_str().ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::InvalidData,
                format!("{name}: remote URLs must be strings"),
            )
        })?;
        if url.contains('*') {
            failures.push(format!("wildcard remote URL in {name}: {url}"));
        }
    }
    Ok(())
}

fn check_drive(drive: &str, failures: &mut Vec<String>) {
    for marker in ["confirmation", "resolve_in_scopes", "consume"] {
        if !drive.contains(marker) {
            failures.push(format!("drive.rs missing {marker}"));
        }
    }
}

fn check(root: &Path) -> io::Result<Vec<String>> {
    let mut failures = Vec::new();
    check_csp(
        &read_json(&root.join("botapp/tauri.conf.json"))?,
        &mut failures,
    );

    // pathlib.glob returns no entries when the capabilities directory is absent.
    match fs::read_dir(root.join("botapp/capabilities")) {
        Ok(entries) => {
            for entry in entries {
                let entry = entry?;
                let name = entry.file_name();
                let name = name.to_string_lossy();
                if name.ends_with(".json")
                    || (cfg!(windows) && name.to_ascii_lowercase().ends_with(".json"))
                {
                    check_remote_urls(&read_json(&entry.path())?, &name, &mut failures)?;
                }
            }
        }
        Err(error)
            if matches!(
                error.kind(),
                io::ErrorKind::NotFound | io::ErrorKind::PermissionDenied
            ) => {}
        Err(error) => return Err(error),
    }

    check_drive(
        &read(&root.join("botapp/src/desktop/drive.rs"))?,
        &mut failures,
    );
    Ok(failures)
}

fn main() -> ExitCode {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    match check(&root) {
        Ok(failures) if failures.is_empty() => {
            println!("tauri IPC hygiene: OK");
            ExitCode::SUCCESS
        }
        Ok(failures) => {
            println!("tauri IPC hygiene: FAIL");
            for failure in failures {
                println!(" - {failure}");
            }
            ExitCode::FAILURE
        }
        Err(error) => {
            eprintln!("check-tauri-ipc-hygiene: {error}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn test_rejects_inline_scripts_wildcard_capability_and_missing_drive_markers() -> io::Result<()>
    {
        let mut failures = Vec::new();
        check_csp(
            &json!({"app": {"security": {"csp": "script-src 'unsafe-inline'"}}}),
            &mut failures,
        );
        check_remote_urls(
            &json!({"remote": {"urls": ["https://*.example.org", "https://example.org"]}}),
            "remote.json",
            &mut failures,
        )?;
        check_drive("confirmation", &mut failures);
        assert_eq!(
            failures,
            [
                CSP_FAILURE,
                "wildcard remote URL in remote.json: https://*.example.org",
                "drive.rs missing resolve_in_scopes",
                "drive.rs missing consume",
            ]
        );
        Ok(())
    }

    #[test]
    fn test_accepts_exact_urls_and_rejects_null_policies() -> io::Result<()> {
        let mut failures = Vec::new();
        check_csp(
            &json!({"app": {"security": {"csp": "default-src 'self'"}}}),
            &mut failures,
        );
        check_remote_urls(
            &json!({"remote": {"urls": ["http://127.0.0.1:8080"]}}),
            "local.json",
            &mut failures,
        )?;
        check_drive("confirmation resolve_in_scopes consume", &mut failures);
        assert!(failures.is_empty());
        for policy in [Value::Null, json!("null"), json!("")] {
            check_csp(
                &json!({"app": {"security": {"csp": policy}}}),
                &mut failures,
            );
        }
        assert_eq!(failures, [CSP_FAILURE; 3]);
        Ok(())
    }
}
