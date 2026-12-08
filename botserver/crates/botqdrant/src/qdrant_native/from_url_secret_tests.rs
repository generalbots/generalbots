//! The Qdrant credential resolves from Vault only (#3242).

use super::resolve_qdrant_api_key;

/// The client header comes from Vault, not `QDRANT_API_KEY`/`VECTORDB_API_KEY`.
#[test]
fn the_qdrant_key_ignores_the_environment() {
    std::env::set_var("QDRANT_API_KEY", "environment-owned");
    std::env::set_var("VECTORDB_API_KEY", "environment-owned");
    assert_ne!(resolve_qdrant_api_key().as_deref(), Some("environment-owned"));
}
