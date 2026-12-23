use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

pub const AUTH_PROVIDER_VAULT_PREFIX: &str = "gbo/cloud/auth-providers";
pub const MAX_CLIENT_ID_LEN: usize = 255;
pub const MAX_REDIRECT_URI_LEN: usize = 700;
pub const MAX_CLIENT_SECRET_LEN: usize = 4096;
pub const MAX_ALLOWED_DOMAINS: usize = 100;
pub const PROVIDER_TEST_TIMEOUT_SECS: u64 = 5;
pub const PROVIDER_TEST_CONNECT_TIMEOUT_SECS: u64 = 3;
pub const PROVIDER_TEST_MAX_RESPONSE_BYTES: u64 = 1_048_576;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LoginProvider {
    Google,
    Microsoft,
}

impl LoginProvider {
    pub fn parse(raw: &str) -> Result<Self, AuthProviderError> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "google" => Ok(Self::Google),
            "microsoft" => Ok(Self::Microsoft),
            _ => Err(AuthProviderError::invalid_code(
                "invalid_provider",
                "The provider must be `google` or `microsoft`.",
            )),
        }
    }

    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Google => "google",
            Self::Microsoft => "microsoft",
        }
    }

    #[must_use]
    pub fn display_name(self) -> &'static str {
        match self {
            Self::Google => "Google",
            Self::Microsoft => "Microsoft",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AuthProviderErrorKind {
    InvalidInput,
    VersionRequired,
    StaleVersion,
}

impl AuthProviderErrorKind {
    #[must_use]
    pub fn http_status(self) -> u16 {
        match self {
            Self::InvalidInput | Self::VersionRequired => 400,
            Self::StaleVersion => 409,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuthProviderError {
    pub kind: AuthProviderErrorKind,
    pub code: &'static str,
    pub message: String,
}

impl AuthProviderError {
    fn new(kind: AuthProviderErrorKind, code: &'static str, message: impl Into<String>) -> Self {
        Self {
            kind,
            code,
            message: message.into(),
        }
    }

    pub fn invalid_code(code: &'static str, message: impl Into<String>) -> Self {
        Self::new(AuthProviderErrorKind::InvalidInput, code, message)
    }

    pub fn invalid(message: impl Into<String>) -> Self {
        Self::invalid_code("invalid_input", message)
    }

    fn stale(current_version: i64) -> Self {
        Self::new(
            AuthProviderErrorKind::StaleVersion,
            "stale_version",
            format!(
                "The provider was modified by another request; reload before saving (current version {current_version})."
            ),
        )
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuthProviderMetadata {
    pub id: Uuid,
    pub provider: LoginProvider,
    pub enabled: bool,
    pub client_id: String,
    pub microsoft_tenant: Option<String>,
    pub allowed_email_domains: Vec<String>,
    pub redirect_uri: String,
    pub version: i64,
    pub secret_version: i64,
    pub updated_by: Option<String>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AuthProviderDraft {
    pub client_id: String,
    pub microsoft_tenant: Option<String>,
    pub allowed_email_domains: Option<Vec<String>>,
    pub redirect_uri: String,
    pub enabled: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NormalizedAuthProvider {
    pub provider: LoginProvider,
    pub enabled: bool,
    pub client_id: String,
    pub microsoft_tenant: Option<String>,
    pub allowed_email_domains: Vec<String>,
    pub redirect_uri: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VersionDecision {
    Insert,
    Update,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProviderTestFailure {
    pub status: &'static str,
    pub message: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProviderTestOutcome {
    pub ok: bool,
    pub status: &'static str,
    pub http_status: Option<u16>,
    pub message: String,
}

impl ProviderTestOutcome {
    #[must_use]
    pub fn success(http_status: u16) -> Self {
        Self {
            ok: true,
            status: "ok",
            http_status: Some(http_status),
            message: "The provider discovery document is reachable and valid.".to_string(),
        }
    }

    #[must_use]
    pub fn failure(status: &'static str, http_status: Option<u16>, message: &str) -> Self {
        Self {
            ok: false,
            status,
            http_status,
            message: message.to_string(),
        }
    }
}

pub fn check_expected_version(
    expected: Option<i64>,
    existing: Option<i64>,
) -> Result<VersionDecision, AuthProviderError> {
    match existing {
        Some(current) => match expected {
            Some(version) if version == current => Ok(VersionDecision::Update),
            Some(_) => Err(AuthProviderError::stale(current)),
            None => Err(AuthProviderError::new(
                AuthProviderErrorKind::VersionRequired,
                "version_required",
                "expected_version is required when updating an existing provider.",
            )),
        },
        None => match expected {
            None | Some(1) => Ok(VersionDecision::Insert),
            Some(_) => Err(AuthProviderError::stale(1)),
        },
    }
}

#[must_use]
pub fn vault_path(provider: LoginProvider) -> String {
    format!("{AUTH_PROVIDER_VAULT_PREFIX}/{}", provider.as_str())
}

#[must_use]
pub fn start_url(provider: LoginProvider) -> String {
    format!("/api/cloud/auth/oauth/{}/start", provider.as_str())
}

#[must_use]
pub fn domains_from_json(value: &serde_json::Value) -> Vec<String> {
    value
        .as_array()
        .map(|items| {
            items
                .iter()
                .filter_map(|item| item.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default()
}

#[must_use]
pub fn domains_to_json(domains: &[String]) -> serde_json::Value {
    serde_json::json!(domains)
}

#[must_use]
pub fn changed_fields(
    previous: Option<&AuthProviderMetadata>,
    next: &NormalizedAuthProvider,
) -> Vec<&'static str> {
    let Some(previous) = previous else {
        return vec!["provider"];
    };
    let mut fields = Vec::new();
    if previous.enabled != next.enabled {
        fields.push("enabled");
    }
    if previous.client_id != next.client_id {
        fields.push("client_id");
    }
    if previous.microsoft_tenant != next.microsoft_tenant {
        fields.push("microsoft_tenant");
    }
    if previous.allowed_email_domains != next.allowed_email_domains {
        fields.push("allowed_email_domains");
    }
    if previous.redirect_uri != next.redirect_uri {
        fields.push("redirect_uri");
    }
    fields
}

/// Audit payload for `cloud_audit_log.details`. Actor and timestamps are
/// columns; this summary never carries secret material.
#[must_use]
pub fn audit_details(
    provider: LoginProvider,
    version: i64,
    change: &str,
    fields: &[&str],
) -> String {
    serde_json::json!({
        "provider": provider.as_str(),
        "version": version,
        "change": change,
        "fields": fields,
    })
    .to_string()
}
