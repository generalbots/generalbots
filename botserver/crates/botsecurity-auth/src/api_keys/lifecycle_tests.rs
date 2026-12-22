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
