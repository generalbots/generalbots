use botcoresecrets::SecretsManager;

// A separate test binary isolates the process-wide singleton and environment.
#[test]
fn issuing_the_first_token_enables_subsequent_lookups() -> anyhow::Result<()> {
    std::env::remove_var("VAULT_TOKEN");
    std::env::remove_var("VAULT_TOKEN_FILE");
    std::env::set_var("VAULT_ADDR", "http://localhost:8200");
    assert!(!SecretsManager::get()?.is_enabled());

    let _ = rustls::crypto::ring::default_provider().install_default();
    std::env::set_var("VAULT_TOKEN", "test-only");
    let authenticated = SecretsManager::get()?;
    assert!(authenticated.is_enabled());
    assert!(std::ptr::eq(authenticated, SecretsManager::get()?));
    Ok(())
}
