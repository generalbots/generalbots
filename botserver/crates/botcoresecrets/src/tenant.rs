use crate::manager::SecretsManager;
use crate::paths::SecretPaths;
use anyhow::Result;
use std::collections::HashMap;
use uuid::Uuid;

pub struct TenantSecrets;

impl SecretsManager {
    pub fn get_directory_config_sync(&self) -> (String, String, String, String) {
        let self_owned = self.clone();
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let rt = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build();
            let result = if let Ok(rt) = rt {
                rt.block_on(async move { self_owned.get_secret(SecretPaths::DIRECTORY).await.ok() })
            } else {
                None
            };
            if let Err(e) = tx.send(result) {
                log::warn!("secrets sync read: could not deliver result to caller: {e}");
            }
        });
        if let Ok(Some(secrets)) = rx.recv() {
            return (
                secrets
                    .get("url")
                    .cloned()
                    .unwrap_or_else(String::new)
                    .replace("localhost", "127.0.0.1"),
                secrets
                    .get("project_id")
                    .cloned()
                    .unwrap_or_else(String::new),
                secrets
                    .get("client_id")
                    .cloned()
                    .unwrap_or_else(String::new),
                secrets
                    .get("client_secret")
                    .cloned()
                    .unwrap_or_else(String::new),
            );
        }
        ("".to_string(), String::new(), String::new(), String::new())
    }

    pub fn get_email_config(&self) -> (String, u16, String, String, String) {
        let self_owned = self.clone();
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let rt = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build();
            let result = if let Ok(rt) = rt {
                rt.block_on(async move { self_owned.get_secret(SecretPaths::EMAIL).await.ok() })
            } else {
                None
            };
            if let Err(e) = tx.send(result) {
                log::warn!("secrets sync read: could not deliver result to caller: {e}");
            }
        });
        if let Ok(Some(secrets)) = rx.recv() {
            return (
                secrets
                    .get("smtp_host")
                    .cloned()
                    .unwrap_or_else(String::new),
                secrets
                    .get("smtp_port")
                    .and_then(|p| p.parse().ok())
                    .unwrap_or(587),
                secrets
                    .get("smtp_user")
                    .cloned()
                    .unwrap_or_else(String::new),
                secrets
                    .get("smtp_password")
                    .cloned()
                    .unwrap_or_else(String::new),
                secrets
                    .get("smtp_from")
                    .cloned()
                    .unwrap_or_else(String::new),
            );
        }
        (
            String::new(),
            587,
            String::new(),
            String::new(),
            String::new(),
        )
    }

    pub fn get_llm_config(&self) -> (String, String, Option<String>, Option<String>, String) {
        let self_owned = self.clone();
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let rt = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build();
            let result = if let Ok(rt) = rt {
                rt.block_on(async move { self_owned.get_secret(SecretPaths::LLM).await.ok() })
            } else {
                None
            };
            if let Err(e) = tx.send(result) {
                log::warn!("secrets sync read: could not deliver result to caller: {e}");
            }
        });
        if let Ok(Some(secrets)) = rx.recv() {
            return (
                secrets
                    .get("url")
                    .cloned()
                    .unwrap_or_else(String::new)
                    .replace("localhost", "127.0.0.1"),
                secrets
                    .get("model")
                    .cloned()
                    .unwrap_or_else(|| "gpt-4".into()),
                secrets.get("openai_key").cloned(),
                secrets.get("anthropic_key").cloned(),
                secrets
                    .get("ollama_url")
                    .cloned()
                    .unwrap_or_else(String::new),
            );
        }
        (
            "".to_string(),
            "gpt-4".to_string(),
            None,
            None,
            "".to_string(),
        )
    }

    pub fn get_meet_config(&self) -> (String, String, String) {
        let self_owned = self.clone();
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let rt = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build();
            let result = if let Ok(rt) = rt {
                rt.block_on(async move { self_owned.get_secret(SecretPaths::MEET).await.ok() })
            } else {
                None
            };
            if let Err(e) = tx.send(result) {
                log::warn!("secrets sync read: could not deliver result to caller: {e}");
            }
        });
        if let Ok(Some(secrets)) = rx.recv() {
            return (
                secrets
                    .get("url")
                    .cloned()
                    .unwrap_or_else(String::new)
                    .replace("localhost", "127.0.0.1"),
                secrets.get("app_id").cloned().unwrap_or_else(String::new),
                secrets
                    .get("app_secret")
                    .cloned()
                    .unwrap_or_else(String::new),
            );
        }
        ("".to_string(), String::new(), String::new())
    }

    pub fn get_vectordb_config_sync(&self) -> (String, Option<String>) {
        let self_owned = self.clone();
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let rt = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build();
            let result = if let Ok(rt) = rt {
                rt.block_on(async move { self_owned.get_secret(SecretPaths::VECTORDB).await.ok() })
            } else {
                None
            };
            if let Err(e) = tx.send(result) {
                log::warn!("secrets sync read: could not deliver result to caller: {e}");
            }
        });
        if let Ok(Some(secrets)) = rx.recv() {
            return (
                secrets
                    .get("url")
                    .cloned()
                    .unwrap_or_else(String::new)
                    .replace("localhost", "127.0.0.1"),
                secrets.get("api_key").cloned(),
            );
        }
        ("".to_string(), None)
    }

    pub fn get_observability_config_sync(&self) -> (String, String, String, String) {
        let self_owned = self.clone();
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let rt = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build();
            let result = if let Ok(rt) = rt {
                rt.block_on(
                    async move { self_owned.get_secret(SecretPaths::OBSERVABILITY).await.ok() },
                )
            } else {
                None
            };
            if let Err(e) = tx.send(result) {
                log::warn!("secrets sync read: could not deliver result to caller: {e}");
            }
        });
        if let Ok(Some(secrets)) = rx.recv() {
            return (
                secrets
                    .get("url")
                    .cloned()
                    .unwrap_or_else(String::new)
                    .replace("localhost", "127.0.0.1"),
                secrets
                    .get("org")
                    .cloned()
                    .unwrap_or_else(|| "system".into()),
                secrets
                    .get("bucket")
                    .cloned()
                    .unwrap_or_else(|| "metrics".into()),
                secrets.get("token").cloned().unwrap_or_else(String::new),
            );
        }
        (
            "".to_string(),
            "system".to_string(),
            "metrics".to_string(),
            String::new(),
        )
    }

    pub fn get_alm_config(&self) -> (String, String, String) {
        let self_owned = self.clone();
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let rt = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build();
            let result = if let Ok(rt) = rt {
                rt.block_on(async move { self_owned.get_secret(SecretPaths::ALM).await.ok() })
            } else {
                None
            };
            if let Err(e) = tx.send(result) {
                log::warn!("secrets sync read: could not deliver result to caller: {e}");
            }
        });
        if let Ok(Some(secrets)) = rx.recv() {
            let url = secrets
                .get("url")
                .cloned()
                .unwrap_or_else(String::new)
                .replace("localhost", "127.0.0.1");
            let token = secrets
                .get("token")
                .cloned()
                .filter(|t| !t.is_empty())
                .or_else(|| {
                    secrets
                        .get("runner_token")
                        .cloned()
                        .filter(|t| !t.is_empty())
                })
                .or_else(|| secrets.get("password").cloned().filter(|t| !t.is_empty()))
                .unwrap_or_else(String::new);
            let default_org = secrets
                .get("default_org")
                .cloned()
                .unwrap_or_else(String::new);
            if !url.is_empty() {
                return (url, token, default_org);
            }
        }
        // No Vault secret. The token has no environment fallback any more
        // (#3242): a missing `secret/gbo/alm::token` means "not authenticated",
        // never "use the value a unit file happened to export". The URL keeps
        // its aliases because it is a setting, not a credential.
        let url = std::env::var("FORGEJO_URL")
            .ok()
            .or_else(|| std::env::var("ALM_URL").ok())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "http://localhost:4747".to_string());
        let default_org = std::env::var("FORGEJO_DEFAULT_ORG")
            .ok()
            .unwrap_or_else(String::new);
        (url, String::new(), default_org)
    }

    /// Vibe runtime endpoints (Caddy admin API + Vibe API base URL).
    /// Vault-first (`secret/gbo/system/app`), env fallback, then defaults.
    pub fn get_app_runtime(&self) -> (String, String) {
        let self_owned = self.clone();
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let rt = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build();
            let result = if let Ok(rt) = rt {
                rt.block_on(async move { self_owned.get_secret(SecretPaths::APP).await.ok() })
            } else {
                None
            };
            if let Err(e) = tx.send(result) {
                log::warn!("secrets sync read: could not deliver result to caller: {e}");
            }
        });
        if let Ok(Some(secrets)) = rx.recv() {
            let caddy_api_url = secrets
                .get("caddy_api_url")
                .cloned()
                .unwrap_or_else(String::new)
                .replace("localhost", "127.0.0.1");
            let vibe_api_url = secrets
                .get("vibe_api_url")
                .cloned()
                .unwrap_or_else(String::new)
                .replace("localhost", "127.0.0.1");
            if !caddy_api_url.is_empty() || !vibe_api_url.is_empty() {
                let caddy = if caddy_api_url.is_empty() {
                    std::env::var("CADDY_API_URL")
                        .unwrap_or_else(|_| "http://127.0.0.1:2019".to_string())
                } else {
                    caddy_api_url
                };
                let vibe = if vibe_api_url.is_empty() {
                    std::env::var("VIBE_API_URL")
                        .unwrap_or_else(|_| "http://127.0.0.1:8080".to_string())
                } else {
                    vibe_api_url
                };
                return (caddy, vibe);
            }
        }
        let caddy =
            std::env::var("CADDY_API_URL").unwrap_or_else(|_| "http://127.0.0.1:2019".to_string());
        let vibe =
            std::env::var("VIBE_API_URL").unwrap_or_else(|_| "http://127.0.0.1:8080".to_string());
        (caddy, vibe)
    }

    pub fn get_jwt_secret_sync(&self) -> String {
        let self_owned = self.clone();
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let rt = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build();
            let result = if let Ok(rt) = rt {
                rt.block_on(async move { self_owned.get_secret(SecretPaths::JWT).await.ok() })
            } else {
                None
            };
            if let Err(e) = tx.send(result) {
                log::warn!("secrets sync read: could not deliver result to caller: {e}");
            }
        });
        if let Ok(Some(secrets)) = rx.recv() {
            return secrets.get("secret").cloned().unwrap_or_else(String::new);
        }
        String::new()
    }

    pub fn get_email_config_for_bot_sync(
        &self,
        bot_id: &Uuid,
    ) -> (String, u16, String, String, String) {
        let bot_path = format!("gbo/{}/email", bot_id);
        let default_path = "gbo/email".to_string();
        let paths = vec![bot_path, default_path, SecretPaths::EMAIL.to_string()];

        let self_owned = self.clone();
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let rt = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build();
            let result = if let Ok(rt) = rt {
                rt.block_on(async move {
                    for path in paths {
                        if let Ok(secrets) = self_owned.get_secret(&path).await {
                            if !secrets.is_empty() && secrets.contains_key("smtp_from") {
                                return Some((
                                    secrets
                                        .get("smtp_host")
                                        .cloned()
                                        .unwrap_or_else(String::new),
                                    secrets
                                        .get("smtp_port")
                                        .and_then(|p| p.parse().ok())
                                        .unwrap_or(587),
                                    secrets
                                        .get("smtp_user")
                                        .cloned()
                                        .unwrap_or_else(String::new),
                                    secrets
                                        .get("smtp_password")
                                        .cloned()
                                        .unwrap_or_else(String::new),
                                    secrets
                                        .get("smtp_from")
                                        .cloned()
                                        .unwrap_or_else(String::new),
                                ));
                            }
                        }
                    }
                    None
                })
            } else {
                None
            };
            if let Err(e) = tx.send(result) {
                log::warn!("secrets sync read: could not deliver result to caller: {e}");
            }
        });

        if let Ok(Some(config)) = rx.recv() {
            return config;
        }
        (
            String::new(),
            587,
            String::new(),
            String::new(),
            String::new(),
        )
    }

    // ============ TENANT INFRASTRUCTURE ============

    pub async fn get_database_config_for_tenant(
        &self,
        tenant: &str,
    ) -> Result<(String, u16, String, String, String)> {
        let tenant_path = SecretPaths::tenant_infrastructure(tenant);
        if let Ok(s) = self.get_secret(&format!("{}/tables", tenant_path)).await {
            return Ok((
                s.get("host").cloned().unwrap_or_else(|| "localhost".into()),
                s.get("port").and_then(|p| p.parse().ok()).unwrap_or(5432),
                s.get("database")
                    .cloned()
                    .unwrap_or_else(|| "botserver".into()),
                s.get("username")
                    .cloned()
                    .unwrap_or_else(|| "gbuser".into()),
                s.get("password").cloned().unwrap_or_else(String::new),
            ));
        }
        self.get_database_config().await
    }

    pub async fn get_drive_config_for_tenant(
        &self,
        tenant: &str,
    ) -> Result<(String, String, String, String)> {
        let tenant_path = SecretPaths::tenant_infrastructure(tenant);
        if let Ok(s) = self.get_secret(&format!("{}/drive", tenant_path)).await {
            return Ok((
                s.get("host").cloned().ok_or_else(|| {
                    anyhow::anyhow!("{}/drive: 'host' not set in secrets", tenant_path)
                })?,
                s.get("port").cloned().ok_or_else(|| {
                    anyhow::anyhow!("{}/drive: 'port' not set in secrets", tenant_path)
                })?,
                s.get("accesskey").cloned().ok_or_else(|| {
                    anyhow::anyhow!("{}/drive: 'accesskey' not set in secrets", tenant_path)
                })?,
                s.get("secret").cloned().ok_or_else(|| {
                    anyhow::anyhow!("{}/drive: 'secret' not set in secrets", tenant_path)
                })?,
            ));
        }
        let s = self.get_secret(SecretPaths::DRIVE).await?;
        Ok((
            s.get("host").cloned().ok_or_else(|| {
                anyhow::anyhow!("{}: 'host' not set in secrets", SecretPaths::DRIVE)
            })?,
            s.get("port").cloned().ok_or_else(|| {
                anyhow::anyhow!("{}: 'port' not set in secrets", SecretPaths::DRIVE)
            })?,
            s.get("accesskey").cloned().ok_or_else(|| {
                anyhow::anyhow!("{}: 'accesskey' not set in secrets", SecretPaths::DRIVE)
            })?,
            s.get("secret").cloned().ok_or_else(|| {
                anyhow::anyhow!("{}: 'secret' not set in secrets", SecretPaths::DRIVE)
            })?,
        ))
    }

    pub async fn get_cache_config_for_tenant(
        &self,
        tenant: &str,
    ) -> Result<(String, u16, Option<String>)> {
        let tenant_path = SecretPaths::tenant_infrastructure(tenant);
        if let Ok(s) = self.get_secret(&format!("{}/cache", tenant_path)).await {
            return Ok((
                s.get("host").cloned().unwrap_or_else(|| "localhost".into()),
                s.get("port").and_then(|p| p.parse().ok()).unwrap_or(6379),
                s.get("password").cloned(),
            ));
        }
        let url_val = self
            .get_secret(SecretPaths::CACHE)
            .await?
            .get("url")
            .cloned();
        let host = url_val
            .as_ref()
            .map(|u| {
                u.split("://")
                    .nth(1)
                    .unwrap_or("localhost")
                    .split(':')
                    .next()
                    .unwrap_or("localhost")
            })
            .unwrap_or("localhost")
            .to_string();
        let port = url_val
            .as_ref()
            .and_then(|u| u.split(':').nth(1))
            .and_then(|p| p.parse().ok())
            .unwrap_or(6379);
        Ok((host, port, None))
    }

    pub async fn get_smtp_config_for_tenant(
        &self,
        tenant: &str,
    ) -> Result<HashMap<String, String>> {
        let tenant_path = SecretPaths::tenant_infrastructure(tenant);
        if let Ok(s) = self.get_secret(&format!("{}/email", tenant_path)).await {
            return Ok(s);
        }
        self.get_secret(SecretPaths::EMAIL).await
    }

    pub async fn get_llm_config_for_tenant(&self, tenant: &str) -> Result<HashMap<String, String>> {
        let tenant_path = SecretPaths::tenant_infrastructure(tenant);
        if let Ok(s) = self.get_secret(&format!("{}/llm", tenant_path)).await {
            return Ok(s);
        }
        self.get_secret(SecretPaths::LLM).await
    }

    pub async fn get_directory_config_for_tenant(
        &self,
        tenant: &str,
    ) -> Result<HashMap<String, String>> {
        let tenant_path = SecretPaths::tenant_infrastructure(tenant);
        if let Ok(s) = self.get_secret(&format!("{}/directory", tenant_path)).await {
            return Ok(s);
        }
        self.get_secret(SecretPaths::DIRECTORY).await
    }

    pub async fn get_models_config_for_tenant(
        &self,
        tenant: &str,
    ) -> Result<HashMap<String, String>> {
        let tenant_path = SecretPaths::tenant_infrastructure(tenant);
        if let Ok(s) = self.get_secret(&format!("{}/models", tenant_path)).await {
            return Ok(s);
        }
        self.get_secret(SecretPaths::MODELS).await
    }

    // ============ ORG BOT/USER SECRETS ============

    pub async fn get_bot_email_config(
        &self,
        org_id: &str,
        bot_id: &str,
    ) -> Result<HashMap<String, String>> {
        let path = SecretPaths::org_bot(org_id, bot_id);
        if let Ok(s) = self.get_secret(&format!("{}/email", path)).await {
            return Ok(s);
        }
        self.get_secret(SecretPaths::EMAIL).await
    }

    pub async fn get_bot_whatsapp_config(
        &self,
        org_id: &str,
        bot_id: &str,
    ) -> Result<Option<HashMap<String, String>>> {
        let path = SecretPaths::org_bot(org_id, bot_id);
        Ok(self.get_secret(&format!("{}/whatsapp", path)).await.ok())
    }

    pub async fn get_bot_llm_config(
        &self,
        org_id: &str,
        bot_id: &str,
    ) -> Result<Option<HashMap<String, String>>> {
        let path = SecretPaths::org_bot(org_id, bot_id);
        Ok(self.get_secret(&format!("{}/llm", path)).await.ok())
    }

    pub async fn get_bot_api_keys_config(
        &self,
        org_id: &str,
        bot_id: &str,
    ) -> Result<Option<HashMap<String, String>>> {
        let path = SecretPaths::org_bot(org_id, bot_id);
        Ok(self.get_secret(&format!("{}/api-keys", path)).await.ok())
    }

    pub async fn get_user_email_config(
        &self,
        org_id: &str,
        user_id: &str,
    ) -> Result<Option<HashMap<String, String>>> {
        let path = SecretPaths::org_user(org_id, user_id);
        Ok(self.get_secret(&format!("{}/email", path)).await.ok())
    }

    pub async fn get_user_oauth_config(
        &self,
        org_id: &str,
        user_id: &str,
        provider: &str,
    ) -> Result<Option<HashMap<String, String>>> {
        let path = SecretPaths::org_user(org_id, user_id);
        Ok(self
            .get_secret(&format!("{}/oauth/{}", path, provider))
            .await
            .ok())
    }

    pub fn get_tenant_id_for_org(&self, org_id: Uuid) -> Result<String> {
        let _ = org_id;
        Ok("default".to_string())
    }
}

/// Vault-first ALM (Forgejo) resolver: `secret/gbo/alm` → env → localhost.
pub fn alm_config() -> (String, String, String) {
    SecretsManager::get()
        .map(|s| s.get_alm_config())
        .unwrap_or_else(|e| {
            log::warn!("SecretsManager unavailable for ALM config ({e}); using empty config");
            (String::new(), String::new(), String::new())
        })
}

/// Vault-first runtime endpoints resolver: `secret/gbo/system/app` → env → defaults.
pub fn app_runtime() -> (String, String) {
    SecretsManager::get()
        .map(|s| s.get_app_runtime())
        .unwrap_or_else(|e| {
            log::warn!("SecretsManager unavailable for app runtime ({e}); using empty config");
            (String::new(), String::new())
        })
}

/// Vault-only internal API token resolver: `secret/gbo/system/security` field
/// `internal_token` (#3242). Every internal caller (X-Internal-Token) resolves
/// through this single function, so the token lives in Vault and nowhere else —
/// an `INTERNAL_API_TOKEN` exported in a unit file is ignored.
pub fn internal_api_token() -> String {
    match crate::resolve::resolve_blocking("INTERNAL_API_TOKEN") {
        Ok(token) => token,
        Err(e) => {
            // Sanitized: the error names the path and the key, never a value.
            log::debug!("{e}");
            String::new()
        }
    }
}
