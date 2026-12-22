use super::*;

impl ApiKeyManager {
    pub async fn cleanup_expired_keys(&self) -> Result<usize> {
        let mut keys = self.keys.write().await;
        let mut hashes = self.key_hashes.write().await;
        let mut usage = self.usage.write().await;

        let now = Utc::now();
        let expired_ids: Vec<Uuid> = keys
            .iter()
            .filter(|(_, key)| key.expires_at.is_some_and(|expiry| now >= expiry))
            .map(|(id, _)| *id)
            .collect();

        for id in &expired_ids {
            if let Some(key) = keys.remove(id) {
                hashes.remove(&key.key_hash);
                usage.remove(id);
            }
        }

        if !expired_ids.is_empty() {
            info!("Cleaned up {} expired API keys", expired_ids.len());
        }

        Ok(expired_ids.len())
    }

    pub async fn cleanup_rotation_grace_periods(&self) -> Result<usize> {
        let mut keys = self.keys.write().await;
        let mut count = 0;

        let now = Utc::now();
        for key in keys.values_mut() {
            if key.status == ApiKeyStatus::Rotating && !key.is_valid_at(now) {
                key.status = ApiKeyStatus::Revoked;
                count += 1;
            }
        }

        if count > 0 {
            info!("Revoked {} API keys with invalid or expired grace", count);
        }

        Ok(count)
    }

    pub async fn get_expiring_keys(&self, days: i64) -> Vec<ApiKey> {
        let keys = self.keys.read().await;
        keys.values()
            .filter(|k| k.status == ApiKeyStatus::Active && k.is_expiring_soon(days))
            .cloned()
            .collect()
    }

    pub fn config(&self) -> &ApiKeyConfig {
        &self.config
    }
}
