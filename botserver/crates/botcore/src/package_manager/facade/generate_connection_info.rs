use super::*;

impl PackageManager {
    pub(super) fn generate_connection_info(
        &self,
        component: &str,
        ip: &str,
        ports: &[u16],
    ) -> (String, HashMap<String, String>) {
        let env_vars = HashMap::new();
        let connection_info = match component {
            "vault" => {
                format!(
                    r"Vault Server:
  URL: https://{}:8200
  UI:  https://{}:8200/ui

✓ Vault initialized and unsealed automatically
✓ .env references the scoped sidecar token (VAULT_TOKEN_FILE)
✓ root token discarded; unseal keys stored in the private credential store

Files created:
  .env               - Vault address and token-file reference only
  <credential store> - scoped token and unseal keys (outside the stack)

Vault is reached over TLS with a client certificate. On restart the sidecar
re-unseals from the credential store automatically.

For other auto-unseal options (TPM, HSM, Transit), see:
  https://generalbots.github.io/botbook/chapter-08/secrets-management.html",
                    ip, ip
                )
            }
            "vector_db" => {
                format!(
                    r"Qdrant Vector Database:
  REST API: http://{}:6333
  gRPC:     {}:6334
  Dashboard: http://{}:6333/dashboard

Store credentials in Vault:
  botserver vault put gbo/vectordb host={} port=6333",
                    ip, ip, ip, ip
                )
            }
            "tables" => {
                format!(
                    r"PostgreSQL Database:
  Host: {}
  Port: 5432
  Database: botserver
  User: gbuser

Store credentials in Vault:
  botserver vault put gbo/tables host={} port=5432 database=botserver username=gbuser password=<your-password>",
                    ip, ip
                )
            }
            "drive" => {
                format!(
                    r"OtterIO Object Storage:
  API:     https://{}:9100
  Console: https://{}:9101

Store credentials in Vault:
  botserver vault put gbo/drive server={} port=9100 accesskey=otterio-admin secret=<your-secret>",
                    ip, ip, ip
                )
            }
            "cache" => {
                format!(
                    r"Redis/Valkey Cache:
  Host: {}
  Port: 6379

Store credentials in Vault:
  botserver vault put gbo/cache host={} port=6379 password=<your-password>",
                    ip, ip
                )
            }
            "email" => {
                format!(
                    r"Email Server (Stalwart):
  SMTP: {}:25
  IMAP: {}:143
  Web:  http://{}:9000

Store credentials in Vault:
  botserver vault put gbo/email server={} port=25 username=admin password=<your-password>",
                    ip, ip, ip, ip
                )
            }
            "directory" => {
                format!(
                    r"Zitadel Identity Provider:
URL: http://{}:8300
Console: http://{}:8300/ui/console

Store credentials in Vault:
botserver vault put gbo/directory url=http://{}:8300 client_id=<client-id> client_secret=<client-secret>",
                    ip, ip, ip
                )
            }
            "llm" => {
                format!(
                    r"LLM Server (llama.cpp):
  API: http://{}:8081

Test:
  curl http://{}:8081/v1/models

Store credentials in Vault:
  botserver vault put gbo/llm url=http://{}:8081 local=true",
                    ip, ip, ip
                )
            }
            "meet" => {
                format!(
                    r"LiveKit Meeting Server:
  WebSocket: ws://{}:7880
  API: http://{}:7880

Store credentials in Vault:
  botserver vault put gbo/meet url=ws://{}:7880 api_key=<api-key> api_secret=<api-secret>",
                    ip, ip, ip
                )
            }
            "proxy" => {
                format!(
                    r"Caddy Reverse Proxy:
  HTTP:  http://{}:80
  HTTPS: https://{}:443
  Admin: http://{}:2019",
                    ip, ip, ip
                )
            }
            "timeseries_db" => {
                format!(
                    r"InfluxDB Time Series Database:
  API: http://{}:8086

Store credentials in Vault:
  botserver vault put gbo/observability url=http://{}:8086 token=<influx-token> org=system bucket=metrics",
                    ip, ip
                )
            }
            "observability" => {
                format!(
                    r"Vector Log Aggregation:
  API: http://{}:8686

Store credentials in Vault:
  botserver vault put gbo/observability vector_url=http://{}:8686",
                    ip, ip
                )
            }
            "alm" => {
                format!(
                    r"Forgejo Git Server:
  Web: http://{}:3000
  SSH: {}:22

Store credentials in Vault:
  botserver vault put gbo/alm url=http://{}:3000 token=<api-token>",
                    ip, ip, ip
                )
            }
            _ => {
                let ports_str = ports
                    .iter()
                    .map(|p| format!("  - {}:{}", ip, p))
                    .collect::<Vec<_>>()
                    .join("\n");
                format!(
                    r"Component: {}
  Container: {}-{}
  IP: {}
  Ports:
{}",
                    component, self.tenant, component, ip, ports_str
                )
            }
        };

        (connection_info, env_vars)
    }

    pub fn remove(&self, component_name: &str) -> Result<()> {
        let component = self
            .components
            .get(component_name)
            .context(format!("Component '{}' not found", component_name))?;
        match self.mode {
            InstallMode::Local => self.remove_local(component)?,
            InstallMode::Container => self.remove_container(component)?,
        }
        Ok(())
    }
    pub fn remove_local(&self, component: &ComponentConfig) -> Result<()> {
        let bin_path = self.base_path.join("bin").join(&component.name);
        if let Err(e) = std::fs::remove_dir_all(&bin_path) {
            warn!("Could not remove {}: {e}", bin_path.display());
        }
        Ok(())
    }
    pub fn remove_container(&self, component: &ComponentConfig) -> Result<()> {
        let container_name = format!("{}-{}", self.tenant, component.name);
        drop(safe_incus(&["stop", &container_name]));
        let output = safe_incus(&["delete", &container_name]);
        if let Some(o) = output {
            if !o.status.success() {
                warn!(
                    "Container deletion had issues: {}",
                    String::from_utf8_lossy(&o.stderr)
                );
            }
        }
        Ok(())
    }
    pub fn list(&self) -> Vec<String> {
        self.components.keys().cloned().collect()
    }
    pub fn is_installed(&self, component_name: &str) -> bool {
        match self.mode {
            InstallMode::Local => {
                let bin_path = self.base_path.join("bin").join(component_name);
                let Some(component) = self.components.get(component_name) else {
                    return false;
                };
                if self
                    .executable_path(component_name)
                    .is_some_and(|path| path.is_file())
                {
                    return true;
                }
                let has_binary = |name: String| {
                    bin_path.join(&name).is_file() || bin_path.join("bin").join(name).is_file()
                };
                if let Some(name) = component.effective_binary_name() {
                    return has_binary(name)
                        || (cfg!(windows)
                            && component.windows_binary_name_from_exec().is_some_and(has_binary));
                }
                if component_name == "botmodels" {
                    let launcher = if cfg!(windows) { "run.ps1" } else { "run.sh" };
                    return bin_path.join(launcher).is_file();
                }
                // System-package and configuration-only components have no bundled executable.
                bin_path.is_dir()
            }
            InstallMode::Container => {
                let container_name = format!("{}-{}", self.tenant, component_name);
                let output = match safe_incus(&["list", &container_name, "--format=json"]) {
                    Some(o) => o,
                    None => {
                        log::warn!("Failed to check container status");
                        return false;
                    }
                };
                if !output.status.success() {
                    return false;
                }
                let output_str = String::from_utf8_lossy(&output.stdout);
                !output_str.contains("\"name\":\"") || output_str.contains("\"status\":\"Stopped\"")
            }
        }
    }
    pub fn create_directories(&self, component: &str) -> Result<()> {
        let dirs = ["bin", "data", "conf", "logs"];
        for dir in &dirs {
            let path = self.base_path.join(dir).join(component);
            std::fs::create_dir_all(&path)
                .context(format!("Failed to create directory: {}", path.display()))?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_install_directories_are_retried_and_nested_binaries_are_recognized() -> Result<()> {
        let stack = tempfile::tempdir()?;
        let pm = PackageManager::with_base_path(InstallMode::Local, None, stack.path().into())?;
        pm.create_directories("tables")?;
        assert!(!pm.is_installed("tables"));
        let nested = stack.path().join("bin/tables/bin");
        std::fs::create_dir_all(&nested)?;
        let postgres = nested.join(format!("postgres{}", std::env::consts::EXE_SUFFIX));
        std::fs::write(postgres, b"test executable")?;
        assert!(pm.is_installed("tables"));
        Ok(())
    }
}
