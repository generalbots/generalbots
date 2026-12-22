use super::*;

impl ApiKeyManager {
    pub fn new(config: ApiKeyConfig) -> Self {
        Self {
            config,
            keys: Arc::new(RwLock::new(HashMap::new())),
            key_hashes: Arc::new(RwLock::new(HashMap::new())),
            usage: Arc::new(RwLock::new(HashMap::new())),
        }
    }

    pub fn with_defaults() -> Self {
        Self::new(ApiKeyConfig::default())
    }

    fn check_quota(&self, keys: &HashMap<Uuid, ApiKey>, user_id: Uuid) -> Result<()> {
        let limit = self.config.max_keys_per_user;
        if keys
            .values()
            .filter(|key| key.user_id == user_id)
            .take(limit)
            .count()
            >= limit
        {
            return Err(anyhow!("Maximum number of API keys ({}) reached", limit));
        }
        Ok(())
    }

    pub async fn create_key(
        &self,
        user_id: Uuid,
        request: CreateApiKeyRequest,
    ) -> Result<CreateApiKeyResponse> {
        // Fast rejection without cloning the user's keys or generating a secret.
        {
            let keys = self.keys.read().await;
            self.check_quota(&keys, user_id)?;
        }

        let created_at = Utc::now();
        let expires_at = request
            .expires_in_days
            .or(self.config.key_expiry_days)
            .map(|days| {
                Duration::try_days(i64::from(days))
                    .and_then(|ttl| created_at.checked_add_signed(ttl))
                    .ok_or_else(|| anyhow!("Invalid API key expiration period"))
            })
            .transpose()?;

        let (secret, key_hash) = generate_api_key();
        let key_prefix = extract_prefix(&secret);

        let rate_limits = request.rate_limits.unwrap_or(RateLimitConfig {
            requests_per_minute: self.config.default_rate_limit_per_minute,
            requests_per_hour: self.config.default_rate_limit_per_hour,
            requests_per_day: self.config.default_rate_limit_per_day,
        });

        let key = ApiKey {
            id: Uuid::new_v4(),
            user_id,
            name: request.name,
            description: request.description,
            key_hash: key_hash.clone(),
            key_prefix,
            scopes: request.scopes.into_iter().collect(),
            status: ApiKeyStatus::Active,
            rate_limits,
            allowed_ips: request.allowed_ips,
            allowed_origins: request.allowed_origins,
            created_at,
            expires_at,
            last_used_at: None,
            rotated_from: None,
            rotation_deadline: None,
            metadata: request.metadata.unwrap_or_else(HashMap::new),
        };

        let key_id = key.id;

        {
            // Match cleanup's lock order. Check the quota again under the
            // write lock and publish both indexes without a suspension point.
            let mut keys = self.keys.write().await;
            self.check_quota(&keys, user_id)?;
            let mut hashes = self.key_hashes.write().await;
            keys.insert(key_id, key.clone());
            hashes.insert(key_hash, key_id);
        }

        info!("Created API key {} for user {}", key_id, user_id);

        Ok(CreateApiKeyResponse { key, secret })
    }

    async fn key_id_for_secret(&self, secret: &str) -> Option<Uuid> {
        let hash = hash_api_key(secret);
        // Release the lookup index before taking the keys lock. Writers take
        // keys first, then the index, then usage.
        self.key_hashes.read().await.get(&hash).copied()
    }

    fn validated_key(keys: &mut HashMap<Uuid, ApiKey>, id: Uuid) -> Option<&mut ApiKey> {
        let key = keys.get_mut(&id)?;
        let now = Utc::now();
        if !key.is_valid_at(now) {
            return None;
        }
        key.last_used_at = Some(now);
        Some(key)
    }

    pub async fn validate_key(&self, secret: &str) -> Result<Option<ApiKey>> {
        let Some(id) = self.key_id_for_secret(secret).await else {
            return Ok(None);
        };
        let mut keys = self.keys.write().await;
        Ok(Self::validated_key(&mut keys, id).map(|key| key.clone()))
    }

    pub async fn validate_and_check_rate_limit(&self, secret: &str) -> Result<(ApiKey, bool)> {
        let id = self
            .key_id_for_secret(secret)
            .await
            .ok_or_else(|| anyhow!("Invalid API key"))?;
        let mut keys = self.keys.write().await;
        let mut usage = self.usage.write().await;
        // Check the live status and limits after the last await. Cancellation
        // cannot record a use without also making the quota decision.
        let key = Self::validated_key(&mut keys, id).ok_or_else(|| anyhow!("Invalid API key"))?;
        let key_usage = usage.entry(id).or_insert_with(|| ApiKeyUsage::new(id));
        let limited = key_usage.is_rate_limited(&key.rate_limits);
        if !limited {
            key_usage.record_request();
        }
        Ok((key.clone(), limited))
    }

    pub async fn get_key(&self, key_id: Uuid) -> Option<ApiKey> {
        let keys = self.keys.read().await;
        keys.get(&key_id).cloned()
    }

    pub async fn get_user_keys(&self, user_id: Uuid) -> Vec<ApiKey> {
        let keys = self.keys.read().await;
        keys.values()
            .filter(|k| k.user_id == user_id)
            .cloned()
            .collect()
    }

    pub async fn revoke_key(&self, key_id: Uuid) -> Result<bool> {
        let mut keys = self.keys.write().await;

        if let Some(key) = keys.get_mut(&key_id) {
            key.status = ApiKeyStatus::Revoked;
            info!("Revoked API key {}", key_id);
            Ok(true)
        } else {
            Ok(false)
        }
    }

    pub async fn revoke_all_user_keys(&self, user_id: Uuid) -> Result<usize> {
        let mut keys = self.keys.write().await;
        let mut revoked = 0;

        for key in keys.values_mut() {
            if key.user_id == user_id
                && matches!(key.status, ApiKeyStatus::Active | ApiKeyStatus::Rotating)
            {
                key.status = ApiKeyStatus::Revoked;
                revoked += 1;
            }
        }

        info!("Revoked {} API keys for user {}", revoked, user_id);
        Ok(revoked)
    }

    pub async fn rotate_key(&self, key_id: Uuid) -> Result<CreateApiKeyResponse> {
        if !self.config.allow_key_rotation {
            return Err(anyhow!("API key rotation is not enabled"));
        }

        // Reject invalid requests before the expensive key generation step.
        {
            let keys = self.keys.read().await;
            let key = keys
                .get(&key_id)
                .ok_or_else(|| anyhow!("API key not found"))?;
            if key.status != ApiKeyStatus::Active || !key.is_valid() {
                return Err(anyhow!("Can only rotate active keys"));
            }
        }

        let (secret, key_hash) = generate_api_key();
        let key_prefix = extract_prefix(&secret);
        let grace_period = Duration::try_hours(i64::from(self.config.rotation_grace_period_hours))
            .ok_or_else(|| anyhow!("Invalid API key rotation grace period"))?;

        // A revoke, expiry, scope change or another rotation can win while we
        // generate the replacement. Read the live record under both locks.
        let mut keys = self.keys.write().await;
        let mut hashes = self.key_hashes.write().await;
        let old_key = keys
            .get_mut(&key_id)
            .ok_or_else(|| anyhow!("API key not found"))?;
        let now = Utc::now();
        if old_key.status != ApiKeyStatus::Active || !old_key.is_valid_at(now) {
            return Err(anyhow!("Can only rotate active keys"));
        }
        let deadline = now
            .checked_add_signed(grace_period)
            .ok_or_else(|| anyhow!("Invalid API key rotation grace period"))?;

        let new_key = ApiKey {
            id: Uuid::new_v4(),
            user_id: old_key.user_id,
            name: old_key.name.clone(),
            description: old_key.description.clone(),
            key_hash: key_hash.clone(),
            key_prefix,
            scopes: old_key.scopes.clone(),
            status: ApiKeyStatus::Active,
            rate_limits: old_key.rate_limits.clone(),
            allowed_ips: old_key.allowed_ips.clone(),
            allowed_origins: old_key.allowed_origins.clone(),
            created_at: now,
            expires_at: old_key.expires_at,
            last_used_at: None,
            rotated_from: Some(key_id),
            rotation_deadline: None,
            metadata: old_key.metadata.clone(),
        };

        let new_key_id = new_key.id;

        old_key.status = ApiKeyStatus::Rotating;
        old_key.rotation_deadline = Some(deadline);
        keys.insert(new_key_id, new_key.clone());
        hashes.insert(key_hash, new_key_id);
        drop(hashes);
        drop(keys);

        info!(
            "Rotated API key {} to {} (grace period: {} hours)",
            key_id, new_key_id, self.config.rotation_grace_period_hours
        );

        Ok(CreateApiKeyResponse {
            key: new_key,
            secret,
        })
    }

    pub async fn update_key_scopes(&self, key_id: Uuid, scopes: Vec<ApiKeyScope>) -> Result<bool> {
        let mut keys = self.keys.write().await;

        if let Some(key) = keys.get_mut(&key_id) {
            key.scopes = scopes.into_iter().collect();
            info!("Updated scopes for API key {}", key_id);
            Ok(true)
        } else {
            Ok(false)
        }
    }

    pub async fn update_key_rate_limits(
        &self,
        key_id: Uuid,
        rate_limits: RateLimitConfig,
    ) -> Result<bool> {
        let mut keys = self.keys.write().await;

        if let Some(key) = keys.get_mut(&key_id) {
            key.rate_limits = rate_limits;
            info!("Updated rate limits for API key {}", key_id);
            Ok(true)
        } else {
            Ok(false)
        }
    }

    pub async fn get_key_usage(&self, key_id: Uuid) -> Option<ApiKeyUsage> {
        let usage = self.usage.read().await;
        usage.get(&key_id).cloned()
    }
}
