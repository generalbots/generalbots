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
