use super::*;

impl ZitadelClient {
    pub(super) fn sanitize_api_base(raw: &str, allow_insecure_http: bool) -> Result<String> {
        let parsed = url::Url::parse(raw).map_err(|e| anyhow!("invalid Zitadel api_url: {e}"))?;
        let host = parsed.host_str().ok_or_else(|| anyhow!("Zitadel api_url requires a host"))?.to_string();
        // Bearer tokens and user data travel to this host: require https for
        // public destinations. Plain http is allowed when traffic provably
        // stays inside a trusted perimeter (loopback/private networks) or when
        // the operator explicitly opted in via `allow_insecure_http`.
        // #1531: plain HTTP is acceptable only for loopback or when the
        // operator explicitly opts in. Private LAN addresses no longer bypass
        // the HTTPS requirement because tokens travel on every request.
        let host_for_ip = host.trim_start_matches('[').trim_end_matches(']');
        let loopback = host == "localhost"
            || host_for_ip
                .parse::<std::net::IpAddr>()
                .map(|ip| ip.is_loopback())
                .unwrap_or(false);
        anyhow::ensure!(
            parsed.scheme() == "https"
                || (parsed.scheme() == "http" && (allow_insecure_http || loopback)),
            "Zitadel api_url must be https (or http on loopback; set allow_insecure_http to override)"
        );
        let mut base = format!("{}://{}", parsed.scheme(), host);
        if let Some(port) = parsed.port() {
            base.push_str(&format!(":{port}"));
        }
        Ok(base)
    }

    pub fn new(config: ZitadelConfig) -> Result<Self> {
        let api_base = Self::sanitize_api_base(&config.api_url, config.allow_insecure_http)?;
        let http_client = reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(30))
            .build()
            .map_err(|e| anyhow!("Failed to create HTTP client: {}", e))?;

        // #3154 — the shared directory client is the admin transport. The
        // installer writes the service account PAT both into the config
        // (`service_token`/`service_account_key`) and to
        // `conf/directory/admin-pat.txt`; the OAuth client-credentials pair is
        // not registered on a standard install. Prefer the PAT so the
        // lifecycle/policy/status/SCIM calls authenticate as the administrator
        // instead of failing with `invalid_client`.
        let pat_token = configured_pat(&config);

        Ok(Self {
            config,
            api_base,
            http_client,
            access_token: Arc::new(RwLock::new(None)),
            token_expires_at: Arc::new(RwLock::new(None)),
            pat_token,
            password_credentials: None,
        })
    }

    /// Create a client that uses password grant OAuth flow
    /// This is used for initial bootstrap with Zitadel's default admin user
    pub fn with_password_grant(
        config: ZitadelConfig,
        username: String,
        password: String,
    ) -> Result<Self> {
        let api_base = Self::sanitize_api_base(&config.api_url, config.allow_insecure_http)?;
        let http_client = reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(30))
            .build()
            .map_err(|e| anyhow!("Failed to create HTTP client: {}", e))?;

        Ok(Self {
            config,
            api_base,
            http_client,
            access_token: Arc::new(RwLock::new(None)),
            token_expires_at: Arc::new(RwLock::new(None)),
            pat_token: None,
            password_credentials: Some((username, password)),
        })
    }

    pub fn with_pat_token(config: ZitadelConfig, pat_token: String) -> Result<Self> {
        let api_base = Self::sanitize_api_base(&config.api_url, config.allow_insecure_http)?;
        let http_client = reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(30))
            .build()
            .map_err(|e| anyhow!("Failed to create HTTP client: {}", e))?;

        Ok(Self {
            config,
            api_base,
            http_client,
            access_token: Arc::new(RwLock::new(None)),
            token_expires_at: Arc::new(RwLock::new(None)),
            pat_token: Some(pat_token),
            password_credentials: None,
        })
    }

    pub fn set_pat_token(&mut self, token: String) {
        self.pat_token = Some(token);
    }

    pub fn api_url(&self) -> String {
        self.api_base.clone()
    }

    pub fn client_id(&self) -> String {
        self.config.client_id.clone()
    }

    pub fn client_secret(&self) -> String {
        self.config.client_secret.clone()
    }

    pub async fn http_get(&self, url: String) -> Result<reqwest::RequestBuilder> {
        let token = self.get_access_token().await
            .map_err(|e| anyhow!("Token acquisition failed for GET {}: {}", url, e))?;
        Ok(self.http_client.get(url).bearer_auth(token))
    }

    pub async fn http_post(&self, url: String) -> Result<reqwest::RequestBuilder> {
        let token = self.get_access_token().await
            .map_err(|e| anyhow!("Token acquisition failed for POST {}: {}", url, e))?;
        Ok(self.http_client.post(url).bearer_auth(token))
    }

    pub async fn http_put(&self, url: String) -> Result<reqwest::RequestBuilder> {
        let token = self.get_access_token().await
            .map_err(|e| anyhow!("Token acquisition failed for PUT {}: {}", url, e))?;
        Ok(self.http_client.put(url).bearer_auth(token))
    }

    pub async fn http_patch(&self, url: String) -> Result<reqwest::RequestBuilder> {
        let token = self.get_access_token().await
            .map_err(|e| anyhow!("Token acquisition failed for PATCH {}: {}", url, e))?;
        Ok(self.http_client.patch(url).bearer_auth(token))
    }

    pub async fn http_delete(&self, url: String) -> Result<reqwest::RequestBuilder> {
        let token = self.get_access_token().await
            .map_err(|e| anyhow!("Token acquisition failed for DELETE {}: {}", url, e))?;
        Ok(self.http_client.delete(url).bearer_auth(token))
    }

    pub async fn get_access_token(&self) -> Result<String> {
        if let Some(ref pat) = self.pat_token {
            return Ok(pat.clone());
        }

        // Check cached token with expiry
        {
            let token = self.access_token.read().await;
            let expires = self.token_expires_at.read().await;
            if let Some(t) = token.as_ref() {
                let still_valid = expires.map(|e| Instant::now() < e).unwrap_or(true);
                if still_valid {
                    return Ok(t.clone());
                }
                log::info!("Cached access token expired, refreshing...");
            }
        }

        let token_url = format!("{}/oauth/v2/token", self.api_base);
        log::info!("Requesting access token from: {}", token_url);

        // Build params dynamically based on auth method
        let mut params: Vec<(&str, String)> = vec![
            ("client_id", self.config.client_id.clone()),
            ("client_secret", self.config.client_secret.clone()),
        ];

        if let Some((username, password)) = &self.password_credentials {
            // Use password grant flow
            params.push(("grant_type", "password".to_string()));
            params.push(("username", username.clone()));
            params.push(("password", password.clone()));
            params.push(("scope", "openid profile email urn:zitadel:iam:org:project:id:zitadel:aud".to_string()));
        } else {
            // Use client credentials flow
            params.push(("grant_type", "client_credentials".to_string()));
            params.push(("scope", "openid profile email urn:zitadel:iam:org:project:id:zitadel:aud".to_string()));
        }

        let response = self
            .http_client
            .post(&token_url)
            .form(&params)
            .send()
            .await
            .map_err(|e| anyhow!("Failed to get access token: {}", e))?;

        let token_data: serde_json::Value = response
            .json()
            .await
            .map_err(|e| anyhow!("Failed to parse token response: {}", e))?;

        let access_token = token_data
            .get("access_token")
            .and_then(|t| t.as_str())
            .ok_or_else(|| anyhow!("No access token in response"))?
            .to_string();

        // Calculate expiry with 60s safety margin
        let expires_in = token_data
            .get("expires_in")
            .and_then(|t| t.as_i64())
            .unwrap_or(3600);
        let expires_at = Instant::now()
            + std::time::Duration::from_secs(expires_in.max(60) as u64 - 60);

        {
            let mut token = self.access_token.write().await;
            *token = Some(access_token.clone());
            let mut expires = self.token_expires_at.write().await;
            *expires = Some(expires_at);
        }

        Ok(access_token)
    }

    pub async fn create_user(
        &self,
        email: &str,
        first_name: &str,
        last_name: &str,
        username: Option<&str>,
    ) -> Result<String> {
        self.create_user_with_password(email, first_name, last_name, username, None).await
    }
}

/// The administrator PAT for the shared directory client (#3154).
///
/// Precedence: the config's service credential (written by the installer),
/// then `conf/directory/admin-pat.txt` (the file `bootstrap_directory_admin`
/// already reads). Whitespace and empty values are ignored; a missing file is
/// not an error, it just leaves the client on the OAuth path.
fn configured_pat(config: &ZitadelConfig) -> Option<String> {
    pat_from_config(config).or_else(read_admin_pat_file)
}

/// The pure part of [`configured_pat`], testable without the stack directory.
fn pat_from_config(config: &ZitadelConfig) -> Option<String> {
    config
        .service_credential()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string)
}

fn read_admin_pat_file() -> Option<String> {
    let path = std::path::Path::new(&botcore::shared::utils::get_stack_path())
        .join("conf/directory/admin-pat.txt");
    std::fs::read_to_string(&path)
        .ok()
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn config_with(service_account_key: Option<&str>, service_token: Option<&str>) -> ZitadelConfig {
        ZitadelConfig {
            issuer_url: String::new(),
            issuer: String::new(),
            client_id: String::new(),
            client_secret: String::new(),
            redirect_uri: "/callback".to_string(),
            project_id: "default".to_string(),
            api_url: "https://login.example.test".to_string(),
            base_url: String::new(),
            service_account_key: service_account_key.map(str::to_string),
            service_token: service_token.map(str::to_string),
            allow_insecure_http: false,
        }
    }

    #[test]
    fn the_config_service_credential_is_the_first_pat_source() {
        let config = config_with(Some("  pat-canonical  "), Some("pat-legacy"));
        assert_eq!(configured_pat(&config).as_deref(), Some("pat-canonical"));
    }

    #[test]
    fn the_legacy_service_token_is_honoured() {
        let config = config_with(None, Some(" pat-legacy "));
        assert_eq!(configured_pat(&config).as_deref(), Some("pat-legacy"));
    }

    #[test]
    fn blank_credentials_do_not_select_the_oauth_path() {
        let config = config_with(Some("   "), Some(""));
        assert_eq!(pat_from_config(&config), None);
    }
}
