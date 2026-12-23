//! Pure policy for the super-admin cloud login identity-provider API (#4591).
//!
//! Keeping normalization, version checks, write-only secret semantics,
//! discovery filtering and test-connection classification here lets the HTTP
//! handlers stay small and gives the rules deterministic offline tests.

mod model;
mod rules;
mod view;

pub use model::{
    audit_details, changed_fields, check_expected_version, domains_from_json, domains_to_json,
    start_url, vault_path, AuthProviderDraft, AuthProviderError, AuthProviderErrorKind,
    AuthProviderMetadata, LoginProvider, NormalizedAuthProvider, ProviderTestFailure,
    ProviderTestOutcome, VersionDecision, AUTH_PROVIDER_VAULT_PREFIX, MAX_ALLOWED_DOMAINS,
    MAX_CLIENT_ID_LEN, MAX_CLIENT_SECRET_LEN, MAX_REDIRECT_URI_LEN,
    PROVIDER_TEST_CONNECT_TIMEOUT_SECS, PROVIDER_TEST_MAX_RESPONSE_BYTES,
    PROVIDER_TEST_TIMEOUT_SECS,
};
pub use rules::{
    discovery_url, metadata_configuration_usable, normalize_allowed_email_domains,
    normalize_auth_provider, normalize_client_id, normalize_microsoft_tenant,
    normalize_redirect_uri, preflight_provider_test, provider_is_usable, validate_client_secret,
};
pub use view::{discovery_entries, provider_response, provider_test_response};

#[cfg(test)]
mod tests;
