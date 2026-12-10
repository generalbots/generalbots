use crate::shared::utils::get_stack_path;
use botlib::security::command_guard::SafeCommand;
use log::debug;

/// Cross-platform port-listening probe.
///
/// On Windows, does a direct TCP connect to `127.0.0.1:<port>` (avoids the
/// `::1` penalty of `localhost` and the absence of `ss`).
/// On other platforms, runs `ss -tln` and checks for `:<port>` in the output,
/// returning `None` when `ss` could not be executed (so callers can
/// distinguish "tool unavailable" from "port closed").
fn port_listening(port: u16) -> Option<bool> {
    #[cfg(windows)]
    {
        use std::net::{SocketAddr, TcpStream};
        use std::time::Duration;
        let addr = SocketAddr::from(([127, 0, 0, 1], port));
        Some(TcpStream::connect_timeout(&addr, Duration::from_secs(2)).is_ok())
    }

    #[cfg(not(windows))]
    {
        let output = SafeCommand::new("ss")
            .and_then(|c| c.args(&["-tln"]))
            .and_then(|c| c.execute());
        match output {
            Ok(o) if o.status.success() => {
                let stdout = String::from_utf8_lossy(&o.stdout);
                Some(stdout.contains(&format!(":{port}")))
            }
            _ => None,
        }
    }
}

/// Check if vault is healthy
pub fn vault_health_check() -> bool {
    let vault_addr = match std::env::var("VAULT_ADDR") {
        Ok(addr) => addr,
        Err(_) => String::new(),
    };
    if vault_addr.is_empty() {
        return false;
    }
    let health_url = format!("{}/v1/sys/health", vault_addr);

    match SafeCommand::new("curl")
        .and_then(|c| c.args(&["-f", "-s", "--connect-timeout", "2", "-k", &health_url]))
        .and_then(|c| c.execute())
    {
        Ok(output) => {
            if output.status.success() {
                let stdout = String::from_utf8_lossy(&output.stdout);
                if let Ok(json) = serde_json::from_str::<serde_json::Value>(&stdout) {
                    let sealed = json.get("sealed").and_then(|v| v.as_bool()).unwrap_or(true);
                    let initialized = json
                        .get("initialized")
                        .and_then(|v| v.as_bool())
                        .unwrap_or(false);
                    return !sealed && initialized;
                }
            }
            let stderr = String::from_utf8_lossy(&output.stderr);
            let stdout = String::from_utf8_lossy(&output.stdout);
            stdout.contains("\"initialized\":true") || stderr.contains("\"initialized\":true")
        }
        Err(_) => false,
    }
}

/// Check if Qdrant vector database is healthy
pub fn vector_db_health_check() -> bool {
    let qdrant_url = if let Ok(sm) = botcoresecrets::SecretsManager::get() {
        sm.get_vectordb_config_sync().0
    } else {
        "".to_string()
    };

    let urls = qdrant_health_urls(&qdrant_url);

    for url in urls {
        if let Ok(output) = SafeCommand::new("curl")
            .and_then(|c| c.args(&["-sfk", "--connect-timeout", "2", "-m", "3", url.as_str()]))
            .and_then(|c| c.execute())
        {
            if output.status.success() {
                return true;
            }
        }
    }

    false
}

/// Build health endpoints only from an explicit, usable Qdrant URL.
///
/// A listening port is not proof that Qdrant is healthy: another process can
/// own the port, or Qdrant can be serving an error response. HA startup must
/// therefore fail closed until the configured data store answers `/healthz`.
fn qdrant_health_urls(base: &str) -> Vec<String> {
    let base = base.trim().trim_end_matches('/');
    let Ok(parsed) = url::Url::parse(base) else {
        return Vec::new();
    };
    if !matches!(parsed.scheme(), "http" | "https")
        || parsed.host_str().is_none()
        || parsed.username() != ""
        || parsed.password().is_some()
        || parsed.query().is_some()
        || parsed.fragment().is_some()
        || !matches!(parsed.path(), "" | "/")
    {
        return Vec::new();
    }

    vec![format!("{base}/healthz")]
}

/// Check if Zitadel directory is healthy
pub fn zitadel_health_check() -> bool {
    if port_listening(8300) == Some(false) {
        return false;
    }

    let output = SafeCommand::new("curl")
        .and_then(|c| {
            c.args(&[
                "-sfk",
                "--connect-timeout",
                "2",
                "-m",
                "3",
                "http://localhost:8300/debug/healthz",
            ])
        })
        .and_then(|c| c.execute());

    match output {
        Ok(result) => {
            if result.status.success() {
                let response = String::from_utf8_lossy(&result.stdout);
                debug!("Zitadel health check response: {response}");
                return response.trim() == "ok";
            }
        }
        Err(e) => {
            debug!("Zitadel health check error: {e}");
        }
    }

    false
}

/// Check if PostgreSQL/Tables is healthy
pub fn tables_health_check() -> bool {
    if let Ok(output) = SafeCommand::new("pg_isready")
        .and_then(|c| c.args(&["-h", "127.0.0.1", "-p", "5432"]))
        .and_then(|c| c.execute())
    {
        return output.status.success();
    }

    let stack_path = get_stack_path();
    let pg_isready = format!("{}/bin/tables/bin/pg_isready", stack_path);
    if let Ok(output) = SafeCommand::new(&pg_isready)
        .and_then(|c| c.args(&["-h", "127.0.0.1", "-p", "5432"]))
        .and_then(|c| c.execute())
    {
        return output.status.success();
    }

    if port_listening(5432) == Some(true) {
        return true;
    }

    false
}

/// llama.cpp answers /health once the model is loaded (10-20 s on CPU).
pub fn llm_health_check() -> bool {
    SafeCommand::new("curl")
        .and_then(|c| c.args(&["-sf", "--connect-timeout", "2", "-m", "3", "http://127.0.0.1:8081/health"]))
        .and_then(|c| c.execute())
        .map(|output| output.status.success())
        .unwrap_or(false)
}

pub fn drive_health_check() -> bool {
    let urls = [
        "http://127.0.0.1:9100/otterio/health/live",
        "https://127.0.0.1:9100/otterio/health/live",
    ];

    for url in &urls {
        if let Ok(output) = SafeCommand::new("curl")
            .and_then(|c| c.args(&["-sfk", "--connect-timeout", "2", "-m", "3", url]))
            .and_then(|c| c.execute())
        {
            if output.status.success() {
                return true;
            }
        }
    }

    if port_listening(9100) == Some(true) {
        return true;
    }

    false
}

/// Check if ALM (Forgejo) is healthy
pub fn alm_health_check() -> bool {
    let urls = ["http://localhost:4747"];

    for url in &urls {
        if let Ok(output) = SafeCommand::new("curl")
            .and_then(|c| c.args(&["-sfk", "--connect-timeout", "2", "-m", "3", url]))
            .and_then(|c| c.execute())
        {
            if output.status.success() {
                return true;
            }
        }
    }

    if port_listening(3000) == Some(true) {
        return true;
    }

    false
}

/// Check if ALM CI (Forgejo Runner) is running
pub fn alm_ci_health_check() -> bool {
    if let Ok(output) = alm_ci_pgrep() {
        return output.status.success();
    }
    false
}

#[cfg(target_os = "windows")]
fn alm_ci_pgrep() -> Result<std::process::Output, anyhow::Error> {
    SafeCommand::new("tasklist")
        .and_then(|c| c.args(&["/FI", "IMAGENAME eq forgejo-runner.exe"]))
        .and_then(|c| c.execute())
        .map_err(|e| anyhow::anyhow!("{e}"))
}

#[cfg(test)]
mod tests {
    use super::qdrant_health_urls;

    #[test]
    fn qdrant_health_requires_explicit_http_endpoint() {
        assert_eq!(
            qdrant_health_urls("https://qdrant.example:6333/"),
            vec!["https://qdrant.example:6333/healthz"]
        );
        assert!(qdrant_health_urls("").is_empty());
        assert!(qdrant_health_urls("qdrant:6333").is_empty());
        assert!(qdrant_health_urls("file:///tmp/qdrant").is_empty());
        assert!(qdrant_health_urls("https://user:secret@qdrant.example:6333").is_empty());
        assert!(qdrant_health_urls("https://qdrant.example:6333/?tenant=prod").is_empty());
        assert!(qdrant_health_urls("https://qdrant.example:6333/collections").is_empty());
        assert!(qdrant_health_urls("https://qdrant.example:6333/#health").is_empty());
    }

    #[test]
    fn qdrant_health_normalizes_trailing_slashes_without_fallbacks() {
        assert_eq!(
            qdrant_health_urls("http://127.0.0.1:6333///"),
            vec!["http://127.0.0.1:6333/healthz"]
        );
    }
}

#[cfg(not(target_os = "windows"))]
fn alm_ci_pgrep() -> Result<std::process::Output, anyhow::Error> {
    SafeCommand::new("pgrep")
        .and_then(|c| c.args(&["-x", "forgejo-runner"]))
        .and_then(|c| c.execute())
        .map_err(|e| anyhow::anyhow!("{e}"))
}
