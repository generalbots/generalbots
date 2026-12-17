use super::*;

/// Launchers a registered MCP stdio server may be started with.
///
/// The stdio command comes from a bot-registered, database-backed
/// configuration, so it is untrusted input. `SafeCommand` matches on the
/// command basename against a server-wide allowlist that necessarily contains
/// shells (`sh`, `bash`, `cmd`, `powershell`) and `sudo` — which would turn
/// "register an MCP server" into arbitrary host command execution. Restricting
/// stdio transports to package and runtime launchers keeps the blast radius at
/// "run this published MCP package".
const MCP_STDIO_LAUNCHERS: &[&str] = &[
    "npx", "uvx", "uv", "node", "deno", "bun", "python", "python3", "docker",
];

/// Validates the stdio launcher of an MCP server, accepting a bare name or an
/// absolute path whose basename is a known launcher.
pub(crate) fn validate_stdio_command(
    command: &str,
) -> Result<&str, Box<dyn std::error::Error + Send + Sync>> {
    let trimmed = command.trim();
    if trimmed.is_empty() {
        return Err(anyhow::anyhow!("MCP stdio command must not be empty").into());
    }
    let basename = std::path::Path::new(trimmed)
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or(trimmed);
    if MCP_STDIO_LAUNCHERS.contains(&basename) {
        return Ok(trimmed);
    }
    Err(anyhow::anyhow!(
        "MCP stdio command '{basename}' is not an accepted launcher ({}); \
         register the server with a package runner such as npx or uvx",
        MCP_STDIO_LAUNCHERS.join(", ")
    )
    .into())
}

impl McpClient {
    pub async fn health_check(
        &mut self,
        server_name: &str,
    ) -> Result<HealthStatus, Box<dyn std::error::Error + Send + Sync>> {
        let server = self
            .servers
            .get_mut(server_name)
            .ok_or_else(|| format!("MCP server '{}' not found", server_name))?;

        let start_time = std::time::Instant::now();

        let health_url = format!("{}/health", server.connection.url);
        let result = self
            .http_client
            .get(&health_url)
            .timeout(Duration::from_secs(5))
            .send()
            .await;

        let latency_ms = start_time.elapsed().as_millis() as i64;

        match result {
            Ok(response) => {
                if response.status().is_success() {
                    server.status = McpServerStatus::Active;
                    Ok(HealthStatus {
                        healthy: true,
                        last_check: Some(Utc::now()),
                        response_time_ms: Some(latency_ms),
                        error_message: None,
                        consecutive_failures: 0,
                    })
                } else {
                    server.status = McpServerStatus::Error(format!("HTTP {}", response.status()));
                    Ok(HealthStatus {
                        healthy: false,
                        last_check: Some(Utc::now()),
                        response_time_ms: Some(latency_ms),
                        error_message: Some(format!(
                            "Server returned status {}",
                            response.status()
                        )),
                        consecutive_failures: 1,
                    })
                }
            }
            Err(e) => {
                server.status = McpServerStatus::Unknown;
                Ok(HealthStatus {
                    healthy: false,
                    last_check: Some(Utc::now()),
                    response_time_ms: Some(latency_ms),
                    error_message: Some(format!("Health check failed: {}", e)),
                    consecutive_failures: 1,
                })
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::validate_stdio_command;

    #[test]
    fn accepts_package_and_runtime_launchers() {
        for command in [
            "npx",
            "uvx",
            "uv",
            "node",
            "deno",
            "bun",
            "python3",
            "/usr/bin/npx",
            " /opt/tools/uvx ",
        ] {
            assert!(
                validate_stdio_command(command).is_ok(),
                "{command} should be an accepted MCP launcher"
            );
        }
    }

    #[test]
    fn rejects_shells_and_prives_of_the_server_allowlist() {
        for command in [
            "sh", "bash", "cmd", "powershell", "sudo", "curl", "rm", "nc", "/bin/sh",
            "/usr/bin/sudo", "",
        ] {
            assert!(
                validate_stdio_command(command).is_err(),
                "{command} must not be accepted as an MCP launcher"
            );
        }
    }
}
