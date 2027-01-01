use crate::env_defaults::get_from_env;
use anyhow::{anyhow, Result};
use log::{debug, info, warn};
use std::collections::HashMap;
use std::env;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::Arc as StdArc;
use std::sync::OnceLock;
use std::sync::RwLock as StdRwLock;
use vaultrs::client::{VaultClient, VaultClientSettingsBuilder};
use vaultrs::kv2;

struct CachedSecret {
    data: HashMap<String, String>,
    expires_at: std::time::Instant,
}

#[derive(Clone)]
pub struct SecretsManager {
    client: Option<StdArc<VaultClient>>,
    cache: Arc<std::sync::RwLock<HashMap<String, CachedSecret>>>,
    cache_ttl: u64,
    enabled: bool,
}

impl std::fmt::Debug for SecretsManager {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SecretsManager")
            .field("client", &self.client.is_some())
            .field("cache", &"<RwLock<HashMap>>")
            .field("cache_ttl", &self.cache_ttl)
            .field("enabled", &self.enabled)
            .finish()
    }
}

fn missing_kv_record(error: &anyhow::Error) -> bool {
    matches!(
        error.downcast_ref::<vaultrs::error::ClientError>(),
        Some(vaultrs::error::ClientError::APIError { code: 404, errors }) if errors.is_empty()
    )
}

impl SecretsManager {
    pub fn from_env() -> Result<Self> {
        let addr = match env::var("VAULT_ADDR") {
            Ok(value) if !value.trim().is_empty() => value,
            _ => {
                // #3321 — the server stack reaches Vault through the local
                // listener even when VAULT_ADDR was not copied into the
                // process environment. The CSRF/DB paths already use this
                // fallback; the manager must agree or the Vault app looks
                // disabled while the probe reports healthy.
                crate::vault_addr::local_vault_addr().to_string()
            }
        };
        let token = crate::token_source::vault_token().unwrap_or_else(|| {
            warn!("Neither VAULT_TOKEN nor VAULT_TOKEN_FILE gives a token; Vault stays disabled");
            String::new()
        });
        let skip_verify = env::var("VAULT_SKIP_VERIFY")
            .map(|v| v == "true" || v == "1")
            .unwrap_or(false);
        let cache_ttl = env::var("VAULT_CACHE_TTL")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(300);

        let stack_path = get_stack_path();
        let ca_cert = env::var("VAULT_CACERT")
            .ok()
            .filter(|value| !value.trim().is_empty())
            .unwrap_or_else(|| format!("{}/conf/system/certificates/ca/ca.crt", stack_path));
        let client_cert = env::var("VAULT_CLIENT_CERT")
            .ok()
            .filter(|value| !value.trim().is_empty())
            .unwrap_or_else(|| {
                format!(
                    "{}/conf/system/certificates/botserver/client.crt",
                    stack_path
                )
            });
        let client_key = env::var("VAULT_CLIENT_KEY")
            .ok()
            .filter(|value| !value.trim().is_empty())
            .unwrap_or_else(|| {
                format!(
                    "{}/conf/system/certificates/botserver/client.key",
                    stack_path
                )
            });

        let enabled = !token.is_empty() && !addr.is_empty();

        if !enabled {
            info!("Vault not configured yet. Using environment variables directly.");
            return Ok(Self {
                client: None,
                cache: Arc::new(StdRwLock::new(HashMap::new())),
                cache_ttl,
                enabled: false,
            });
        }

        let ca_path = PathBuf::from(&ca_cert);
        let cert_path = PathBuf::from(&client_cert);
        let key_path = PathBuf::from(&client_key);

        let mut settings_builder = VaultClientSettingsBuilder::default();
        // Do not let vaultrs re-read a blank VAULT_CACERT through its own
        // defaults. An empty path resolves to the current directory on
        // Windows and is then opened as though it were a PEM file.
        settings_builder
            .address(&addr)
            .token(&token)
            .ca_certs(Vec::<String>::new());

        let is_https = addr.starts_with("https://");
        if skip_verify {
            if is_https {
                warn!("TLS verification disabled - NOT RECOMMENDED FOR PRODUCTION");
            }
            settings_builder.verify(false);
        } else {
            settings_builder.verify(true);
            if ca_path.is_file() {
                debug!("Using CA certificate for Vault: {}", ca_cert);
                settings_builder.ca_certs(vec![ca_cert]);
            }
        }

        if cert_path.is_file() && key_path.is_file() && !skip_verify {
            debug!("Using mTLS client certificate for Vault: {}", client_cert);
        }

        let settings = settings_builder.build()?;
        let client = VaultClient::new(settings)?;

        debug!("Vault client initialized with TLS: {}", addr);

        Ok(Self {
            client: Some(StdArc::new(client)),
            cache: Arc::new(StdRwLock::new(HashMap::new())),
            cache_ttl,
            enabled: true,
        })
    }

    pub fn get() -> Result<&'static SecretsManager> {
        static ACTIVE: OnceLock<SecretsManager> = OnceLock::new();
        static UNCONFIGURED: OnceLock<SecretsManager> = OnceLock::new();
        if let Some(manager) = ACTIVE.get() {
            return Ok(manager);
        }
        if let Some(manager) = UNCONFIGURED.get() {
            if crate::token_source::vault_token().is_none() {
                return Ok(manager);
            }
        }
        // A first-boot lookup can precede issuance of the service token.
        // Let subsequent lookups promote to the authenticated client.
        let manager = Self::from_env()?;
        let slot = if manager.is_enabled() { &ACTIVE } else { &UNCONFIGURED };
        Ok(slot.get_or_init(|| manager))
    }

    pub fn get_clone() -> Result<SecretsManager> {
        Self::get().cloned()
    }

    pub fn is_enabled(&self) -> bool {
        self.enabled
    }

    pub async fn get_secret(&self, path: &str) -> Result<HashMap<String, String>> {
        if !self.enabled {
            return Self::get_from_env_static(path);
        }

        if let Some(cached) = self.get_cached(path).await {
            return Ok(cached);
        }

        let client = self
            .client
            .as_ref()
            .ok_or_else(|| anyhow!("No Vault client"))?;

        let result: Result<HashMap<String, String>, _> =
            kv2::read(client.as_ref(), "secret", path).await;

        let data = match result {
            Ok(d) => d,
            Err(e) => {
                debug!(
                    "Vault read failed for '{}': {}, falling back to env",
                    path, e
                );
                return Self::get_from_env_static(path);
            }
        };

        let data = sanitize_field_values(path, data);

        if self.cache_ttl > 0 {
            self.cache_secret(path, data.clone()).await;
        }

        Ok(data)
    }

    pub async fn get_value(&self, path: &str, key: &str) -> Result<String> {
        self.get_secret(path)
            .await?
            .get(key)
            .cloned()
            .ok_or_else(|| anyhow!("Key '{}' not found in '{}'", key, path))
    }

    /// Reads a secret straight from Vault with no cache and no environment
    /// fallback. The Vault credentials app uses this for reveals so a rotated
    /// value is served immediately and a disabled Vault fails closed.
    pub async fn get_secret_uncached(&self, path: &str) -> Result<HashMap<String, String>> {
        if !self.enabled {
            return Err(anyhow!("Vault is not enabled"));
        }

        let client = self
            .client
            .as_ref()
            .ok_or_else(|| anyhow!("No Vault client"))?;

        let data: HashMap<String, String> = kv2::read(client.as_ref(), "secret", path).await?;
        Ok(sanitize_field_values(path, data))
    }

    /// Tenant funding decisions must distinguish a missing KV record from
    /// an unavailable backend. Never substitute environment or cached values.
    pub async fn get_optional_secret_uncached(
        &self,
        path: &str,
    ) -> Result<Option<HashMap<String, String>>> {
        match self.get_secret_uncached(path).await {
            Ok(values) => Ok(Some(values)),
            Err(error) if missing_kv_record(&error) => Ok(None),
            Err(error) => Err(error),
        }
    }

    /// Reads a secret strictly from Vault - never falls back to environment
    /// variables and never serves env-derived cache entries. Callers that
    /// must fail closed (e.g. integration connection envelopes) use this.
    pub async fn get_secret_strict(&self, path: &str) -> Result<HashMap<String, String>> {
        if !self.enabled {
            return Err(anyhow!("Vault is not enabled"));
        }

        let client = self
            .client
            .as_ref()
            .ok_or_else(|| anyhow!("No Vault client"))?;

        let data: HashMap<String, String> = kv2::read(client.as_ref(), "secret", path).await?;
        let data = sanitize_field_values(path, data);

        if self.cache_ttl > 0 {
            self.cache_secret(path, data.clone()).await;
        }

        Ok(data)
    }

    pub fn get_value_blocking(&self, path: &str, key: &str, default: &str) -> String {
        if let Ok(secrets) = get_from_env(path) {
            if let Some(value) = secrets.get(key) {
                return value.clone();
            }
        }
        default.to_string()
    }

    pub async fn put_secret(&self, path: &str, data: HashMap<String, String>) -> Result<()> {
        let client = self
            .client
            .as_ref()
            .ok_or_else(|| anyhow!("Vault not enabled"))?;
        kv2::set(client.as_ref(), "secret", path, &data).await?;
        self.invalidate_cache(path).await;
        info!("Secret stored at '{}'", path);
        Ok(())
    }

    pub async fn delete_secret(&self, path: &str) -> Result<()> {
        let client = self
            .client
            .as_ref()
            .ok_or_else(|| anyhow!("Vault not enabled"))?;
        kv2::delete_latest(client.as_ref(), "secret", path).await?;
        self.invalidate_cache(path).await;
        info!("Secret deleted at '{}'", path);
        Ok(())
    }

    pub async fn health_check(&self) -> Result<bool> {
        if let Some(client) = &self.client {
            Ok(vaultrs::sys::health(client.as_ref()).await.is_ok())
        } else {
            Ok(false)
        }
    }

    pub async fn clear_cache(&self) {
        if let Ok(mut cache) = self.cache.write() {
            cache.clear();
        }
    }

    async fn get_cached(&self, path: &str) -> Option<HashMap<String, String>> {
        let cache = self.cache.read().ok()?;
        cache
            .get(path)
            .and_then(|c| (c.expires_at > std::time::Instant::now()).then(|| c.data.clone()))
    }

    async fn cache_secret(&self, path: &str, data: HashMap<String, String>) {
        if let Ok(mut cache) = self.cache.write() {
            cache.insert(
                path.to_string(),
                CachedSecret {
                    data,
                    expires_at: std::time::Instant::now()
                        + std::time::Duration::from_secs(self.cache_ttl),
                },
            );
        }
    }

    async fn invalidate_cache(&self, path: &str) {
        if let Ok(mut cache) = self.cache.write() {
            cache.remove(path);
        }
    }

    fn get_from_env_static(path: &str) -> Result<HashMap<String, String>> {
        get_from_env(path)
    }
}

/// Vault values are occasionally written as a whole `FIELD=value` assignment
/// — e.g. `vault kv put secret/gbo/llm EMBEDDING_KEY=abc EMBEDDING_URL=…` —
/// which stores the literal assignment as the value. Every consumer that
/// expects the bare value then fails, most visibly as a 401 from a provider
/// because the Authorization header carries `Bearer EMBEDDING_KEY=abc`.
/// Strip the redundant leading `FIELD=` so a mislabelled write cannot silently
/// break authentication.
fn sanitize_field_values(path: &str, data: HashMap<String, String>) -> HashMap<String, String> {
    let mut cleaned = HashMap::with_capacity(data.len());
    for (key, value) in data {
        let stripped = match value.split_once('=') {
            Some((name, rest)) if !rest.is_empty() && name.eq_ignore_ascii_case(&key) => {
                botlog::safe_warn!(
                    "Secret '{}': field '{}' was stored as a 'FIELD=value' assignment; using the bare value",
                    path, key
                );
                rest.to_string()
            }
            _ => value,
        };
        cleaned.insert(key, stripped);
    }
    cleaned
}

fn get_stack_path() -> String {
    let botserver = env::var("BOTSERVER_STACK_PATH")
        .ok()
        .filter(|p| !p.trim().is_empty());
    offer_stack_path(botserver).unwrap_or_else(|| "/opt/gbo".to_string())
}

fn offer_stack_path(configured: Option<String>) -> Option<String> {
    match configured {
        Some(path) => Some(path),
        None => env::var("GBO_STACK_PATH")
            .ok()
            .filter(|p| !p.trim().is_empty()),
    }
}

#[cfg(test)]
mod tenant_secret_tests {
    use super::missing_kv_record;
    use vaultrs::error::ClientError;

    #[test]
    fn only_an_absent_record_allows_first_use_without_byok() {
        let response = |code, errors| anyhow::Error::new(ClientError::APIError { code, errors });
        assert!(missing_kv_record(&response(404, vec![])));
        assert!(!missing_kv_record(&response(404, vec!["missing mount".into()])));
        for code in [401, 403, 429, 503] {
            assert!(!missing_kv_record(&response(code, vec![])));
        }
        assert!(!missing_kv_record(&anyhow::anyhow!("connection failed")));
    }
}
