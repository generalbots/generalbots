use super::*;

impl CsrfManager {
    pub fn new(config: CsrfConfig, secret: &[u8]) -> Result<Self> {
        if !crate::credential_fields::valid_cookie_name(&config.cookie_name) {
            return Err(anyhow!("Invalid CSRF cookie name"));
        }
        if secret.len() < 32 {
            return Err(anyhow!("CSRF secret must be at least 32 bytes"));
        }

        Ok(Self {
            config,
            secret: secret.to_vec(),
            tokens: Arc::new(RwLock::new(HashMap::new())),
        })
    }

    pub fn from_secret(secret: &str) -> Result<Self> {
        Self::new(CsrfConfig::default(), secret.as_bytes())
    }

    pub async fn generate_token(&self) -> CsrfToken {
        let token = CsrfToken::new(self.config.token_expiry_minutes);

        let mut tokens = self.tokens.write().await;
        tokens.insert(token.token.clone(), token.clone());

        token
    }

    pub async fn generate_token_with_session(&self, session_id: &str) -> CsrfToken {
        let token =
            CsrfToken::new(self.config.token_expiry_minutes).with_session(session_id.to_string());

        let mut tokens = self.tokens.write().await;
        tokens.insert(token.token.clone(), token.clone());

        token
    }

    pub async fn validate_token(&self, token_value: &str) -> CsrfValidationResult {
        self.validate_stored_token(token_value, None).await
    }

    pub async fn validate_token_with_session(
        &self,
        token_value: &str,
        session_id: &str,
    ) -> CsrfValidationResult {
        self.validate_stored_token(token_value, Some(session_id))
            .await
    }

    async fn validate_stored_token(
        &self,
        token_value: &str,
        session_id: Option<&str>,
    ) -> CsrfValidationResult {
        if token_value.is_empty() {
            return CsrfValidationResult::Missing;
        }

        let tokens = self.tokens.read().await;
        match tokens.get(token_value) {
            Some(token) => token.validate_for(token_value, session_id),
            None => CsrfValidationResult::Invalid,
        }
    }

    pub fn validate_double_submit(
        &self,
        cookie_token: &str,
        header_token: &str,
    ) -> CsrfValidationResult {
        if cookie_token.is_empty() || header_token.is_empty() {
            return CsrfValidationResult::Missing;
        }

        if !constant_time_compare(cookie_token, header_token) {
            return CsrfValidationResult::Invalid;
        }

        if !self.verify_signed_token(cookie_token) {
            return CsrfValidationResult::Invalid;
        }

        CsrfValidationResult::Valid
    }

    pub fn generate_signed_token(&self) -> String {
        let token = generate_token();
        let timestamp = Utc::now().timestamp().to_string();
        let data = format!("{token}.{timestamp}");

        let signature = self.sign_data(&data);
        format!("{data}.{signature}")
    }

    pub fn verify_signed_token(&self, signed_token: &str) -> bool {
        let Some((data, signature)) = signed_token.rsplit_once('.') else {
            return false;
        };
        let Some((nonce, issued)) = data.split_once('.') else {
            return false;
        };
        // The existing wire format uses 32-byte base64url nonces and MACs.
        if nonce.len() != 43 || signature.len() != 43 || issued.len() > 20 {
            return false;
        }
        let Ok(signature) = BASE64.decode(signature) else {
            return false;
        };
        let Ok(mut mac) = HmacSha256::new_from_slice(&self.secret) else {
            return false;
        };
        mac.update(data.as_bytes());
        if mac.verify_slice(&signature).is_err() {
            return false;
        }
        let Some(created) = issued
            .parse::<i64>()
            .ok()
            .and_then(|timestamp| DateTime::from_timestamp(timestamp, 0))
        else {
            return false;
        };
        let now = Utc::now();
        created <= now && CsrfToken::expiry(created, self.config.token_expiry_minutes) > now
    }

    pub(super) fn sign_data(&self, data: &str) -> String {
        // #1368 — HMAC accepts a key of any length; a construction failure
        // means the crypto backend is unusable. Fail closed (an empty
        // signature never validates) instead of aborting the process.
        let mut mac = match HmacSha256::new_from_slice(&self.secret) {
            Ok(mac) => mac,
            Err(e) => {
                warn!("CSRF signing unavailable: {e}");
                return String::new();
            }
        };
        mac.update(data.as_bytes());
        let result = mac.finalize();
        BASE64.encode(result.into_bytes())
    }

    pub async fn revoke_token(&self, token_value: &str) {
        let mut tokens = self.tokens.write().await;
        tokens.remove(token_value);
    }

    pub async fn revoke_session_tokens(&self, session_id: &str) {
        let mut tokens = self.tokens.write().await;
        tokens.retain(|_, t| {
            t.session_id
                .as_ref()
                .map(|s| s != session_id)
                .unwrap_or(true)
        });
    }

    pub async fn cleanup_expired(&self) -> usize {
        let mut tokens = self.tokens.write().await;
        let initial_count = tokens.len();
        tokens.retain(|_, t| !t.is_expired());
        initial_count - tokens.len()
    }

    pub fn build_cookie(&self, token: &str) -> String {
        let now = Utc::now();
        let expiry = CsrfToken::expiry(now, self.config.token_expiry_minutes);
        let (token, max_age) = if crate::credential_fields::valid_cookie_value(token) {
            (token, (expiry - now).num_seconds().max(0))
        } else {
            ("", 0)
        };
        let secure = if self.config.cookie_secure
            || self.config.cookie_same_site == SameSite::None
            || self.config.cookie_name.starts_with("__Secure-")
            || self.config.cookie_name.starts_with("__Host-")
        {
            "; Secure"
        } else {
            ""
        };
        let same_site = format!("; SameSite={}", self.config.cookie_same_site.as_str());

        // The double-submit token is intentionally JS-readable: the page must
        // echo it in `X-CSRF-Token` for a cookie-only session. It is not the
        // session credential (that stays HttpOnly) and carries no user data;
        // any script able to read it already runs in this origin.
        format!(
            "{}={}; Path=/; Max-Age={max_age}{secure}{same_site}",
            self.config.cookie_name, token
        )
    }

    pub fn is_exempt_path(&self, path: &str) -> bool {
        self.config.exempt_paths.iter().any(|p| {
            if p.ends_with('*') {
                let prefix = p.trim_end_matches('*');
                path.starts_with(prefix)
            } else {
                p == path
            }
        })
    }

    pub fn is_exempt_method(&self, method: &str) -> bool {
        self.config
            .exempt_methods
            .iter()
            .any(|m| m.eq_ignore_ascii_case(method))
    }

    pub fn config(&self) -> &CsrfConfig {
        &self.config
    }
}
pub(super) fn generate_token() -> String {
    let mut rng = rand::rng();
    let bytes: Vec<u8> = (0..TOKEN_LENGTH).map(|_| rng.random()).collect();
    BASE64.encode(&bytes)
}
pub(super) fn constant_time_compare(a: &str, b: &str) -> bool {
    botsecurity_core::constant_time::eq_str(a, b)
}
pub fn extract_csrf_from_cookie(cookie_header: &str, cookie_name: &str) -> Option<String> {
    crate::credential_fields::cookie_value([cookie_header], cookie_name)
}

/// HTTP/2 may split the browser's cookie jar into several Cookie fields.
pub fn extract_csrf_from_headers(headers: &axum::http::HeaderMap, name: &str) -> Option<String> {
    let fields = headers.get_all(header::COOKIE);
    let values = fields
        .iter()
        .map(|value| value.to_str().ok())
        .collect::<Option<Vec<_>>>()?;
    crate::credential_fields::cookie_value(values, name)
}

pub fn extract_csrf_from_form(body: &str, field_name: &str) -> Option<String> {
    for pair in body.split('&') {
        if let Some((name, value)) = pair.split_once('=') {
            if name == field_name {
                return Some(urlencoding::decode(value).ok()?.to_string());
            }
        }
    }
    None
}
