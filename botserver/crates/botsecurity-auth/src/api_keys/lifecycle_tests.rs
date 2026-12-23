use super::*;

fn request() -> CreateApiKeyRequest {
    CreateApiKeyRequest {
        name: "Lifecycle fixture".into(),
        description: None,
        scopes: vec![ApiKeyScope::Read],
        expires_in_days: None,
        rate_limits: None,
        allowed_ips: None,
        allowed_origins: None,
        metadata: None,
    }
}

#[tokio::test]
async fn creation_respects_per_user_quota_and_keeps_indexes_together() -> Result<()> {
    let manager = ApiKeyManager::new(ApiKeyConfig {
        max_keys_per_user: 1,
        ..ApiKeyConfig::default()
    });
    let owner = Uuid::new_v4();
    let (first, second) = tokio::join!(
        manager.create_key(owner, request()),
        manager.create_key(owner, request())
    );
    assert_ne!(first.is_ok(), second.is_ok());
    let accepted = first.or(second)?;
    assert_eq!(manager.get_user_keys(owner).await.len(), 1);
    let other = manager.create_key(Uuid::new_v4(), request()).await?;
    let hashes = manager.key_hashes.read().await;
    assert_eq!(hashes.len(), 2);
    for response in [accepted, other] {
        assert_eq!(hashes.get(&response.key.key_hash), Some(&response.key.id));
    }
    Ok(())
}

#[tokio::test]
async fn cancelling_creation_while_the_hash_index_is_busy_publishes_nothing() {
    let manager = ApiKeyManager::with_defaults();
    let owner = Uuid::new_v4();
    let hashes = manager.key_hashes.write().await;
    // Poll once while the second write lock is held, then drop the future.
    let completed = tokio::select! {
        biased;
        _ = manager.create_key(owner, request()) => true,
        () = async {} => false,
    };
    assert!(!completed);
    assert!(hashes.is_empty());
    drop(hashes);
    assert!(manager.get_user_keys(owner).await.is_empty());
}

#[tokio::test]
async fn zero_quota_disables_key_creation() {
    let manager = ApiKeyManager::new(ApiKeyConfig {
        max_keys_per_user: 0,
        ..ApiKeyConfig::default()
    });
    assert!(manager.create_key(Uuid::new_v4(), request()).await.is_err());
    assert!(manager.keys.read().await.is_empty());
    assert!(manager.key_hashes.read().await.is_empty());
}

#[tokio::test]
async fn revoking_all_includes_grace_keys_and_only_their_owner() -> Result<()> {
    let manager = ApiKeyManager::with_defaults();
    let owner = Uuid::new_v4();
    let original = manager.create_key(owner, request()).await?;
    let other = manager.create_key(Uuid::new_v4(), request()).await?;
    let replacement = manager.rotate_key(original.key.id).await?;
    assert_eq!(replacement.key.rotated_from, Some(original.key.id));
    assert!(manager.validate_key(&original.secret).await?.is_some());
    assert!(manager.rotate_key(original.key.id).await.is_err());
    assert_eq!(manager.revoke_all_user_keys(owner).await?, 2);
    assert_eq!(manager.revoke_all_user_keys(owner).await?, 0);
    for secret in [original.secret, replacement.secret] {
        assert!(manager.validate_key(&secret).await?.is_none());
    }
    assert!(manager.validate_key(&other.secret).await?.is_some());
    assert!(manager.rotate_key(replacement.key.id).await.is_err());
    Ok(())
}

#[tokio::test]
async fn cancellation_cannot_start_grace_without_a_published_successor() -> Result<()> {
    let manager = ApiKeyManager::with_defaults();
    let owner = Uuid::new_v4();
    let original = manager.create_key(owner, request()).await?;
    let hashes = manager.key_hashes.write().await;
    let completed = tokio::select! {
        biased;
        _ = manager.rotate_key(original.key.id) => true,
        () = async {} => false,
    };
    assert!(!completed);
    drop(hashes);
    let keys = manager.get_user_keys(owner).await;
    assert_eq!(keys.len(), 1);
    assert_eq!(keys[0].status, ApiKeyStatus::Active);
    assert!(keys[0].rotation_deadline.is_none());
    Ok(())
}

#[tokio::test]
async fn expiry_and_grace_are_exclusive_and_require_a_grace_deadline() -> Result<()> {
    let manager = ApiKeyManager::with_defaults();
    let mut key = manager.create_key(Uuid::new_v4(), request()).await?.key;
    let now = key.created_at;
    key.expires_at = Some(now);
    assert!(!key.is_valid_at(now));
    key.expires_at = None;
    key.status = ApiKeyStatus::Rotating;
    assert!(!key.is_valid_at(now));
    key.rotation_deadline = Some(now + Duration::seconds(1));
    assert!(key.is_valid_at(now));
    assert!(!key.is_valid_at(now + Duration::seconds(1)));
    Ok(())
}

#[tokio::test]
async fn invalid_periods_do_not_publish_a_key_or_begin_rotation() -> Result<()> {
    let manager = ApiKeyManager::new(ApiKeyConfig {
        rotation_grace_period_hours: u32::MAX,
        ..ApiKeyConfig::default()
    });
    let owner = Uuid::new_v4();
    let mut invalid = request();
    invalid.expires_in_days = Some(u32::MAX);
    assert!(manager.create_key(owner, invalid).await.is_err());
    assert!(manager.get_user_keys(owner).await.is_empty());
    let original = manager.create_key(owner, request()).await?;
    assert!(manager.rotate_key(original.key.id).await.is_err());
    assert_eq!(manager.get_user_keys(owner).await.len(), 1);
    assert!(manager.validate_key(&original.secret).await?.is_some());
    Ok(())
}

#[tokio::test]
async fn cancellation_before_accounting_does_not_mark_a_key_used() -> Result<()> {
    let manager = ApiKeyManager::with_defaults();
    let original = manager.create_key(Uuid::new_v4(), request()).await?;
    let usage = manager.usage.write().await;
    let completed = tokio::select! {
        biased;
        _ = manager.validate_and_check_rate_limit(&original.secret) => true,
        () = async {} => false,
    };
    assert!(!completed);
    assert!(usage.is_empty());
    drop(usage);
    let stored = manager
        .get_key(original.key.id)
        .await
        .ok_or_else(|| anyhow!("key missing"))?;
    assert!(stored.last_used_at.is_none());
    let (used, limited) = manager
        .validate_and_check_rate_limit(&original.secret)
        .await?;
    assert!(!limited);
    assert!(used.last_used_at.is_some());
    assert!(manager.revoke_key(used.id).await?);
    assert!(manager
        .validate_and_check_rate_limit(&original.secret)
        .await
        .is_err());
    assert_eq!(
        manager
            .get_key_usage(used.id)
            .await
            .map(|u| u.total_requests),
        Some(1)
    );
    Ok(())
}

#[tokio::test]
async fn cleanup_removes_expired_usage_and_both_indexes() -> Result<()> {
    let manager = ApiKeyManager::with_defaults();
    let original = manager.create_key(Uuid::new_v4(), request()).await?;
    let (used, _) = manager
        .validate_and_check_rate_limit(&original.secret)
        .await?;
    {
        let mut keys = manager.keys.write().await;
        let stored = keys
            .get_mut(&used.id)
            .ok_or_else(|| anyhow!("key missing"))?;
        stored.expires_at = Some(stored.created_at);
    }
    assert!(manager.rotate_key(used.id).await.is_err());
    assert_eq!(manager.cleanup_expired_keys().await?, 1);
    assert!(manager.get_key(used.id).await.is_none());
    assert!(manager.get_key_usage(used.id).await.is_none());
    assert!(manager.key_hashes.read().await.is_empty());
    Ok(())
}
