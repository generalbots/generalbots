use super::*;

pub(crate) fn jwt_sign_inner(message: &str, secret: &[u8]) -> String {
    use hmac::{Hmac, Mac};
    use sha2::Sha256;
    let mut mac = match Hmac::<Sha256>::new_from_slice(secret) {
        Ok(m) => m,
        Err(_) => return String::new(),
    };
    mac.update(message.as_bytes());
    base64_url_encode(&mac.finalize().into_bytes())
}

#[derive(Debug, Deserialize)]
pub struct CheckoutBody {
    pub payload: String,
    pub email: String,
    pub organization_name: Option<String>,
    pub return_url: Option<String>,
    /// Recipient language for the transactional email (#2094). Optional so
    /// older clients keep working; the notifier falls back to English.
    #[serde(default)]
    pub locale: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct SignupBody {
    /// Resume action on the single public auth route: create (default),
    /// status, retry, resend or start_over.
    #[serde(default)]
    pub action: Option<String>,
    #[serde(default)]
    pub email: Option<String>,
    #[serde(default)]
    pub name: Option<String>,
    pub bot_name: Option<String>,
    pub password: Option<String>,
    pub plan: Option<String>,
    pub template: Option<String>,
    #[serde(default)]
    pub provider: Option<String>,
    #[serde(default)]
    pub offer: Option<String>,
    #[serde(default)]
    pub idempotency_key: Option<String>,
    #[serde(default)]
    pub use_default_template: Option<bool>,
    /// Optional public seller slug chosen on signup. When absent the explicit
    /// installation default provider (if any) is used; never inferred from
    /// e-mail or row order.
    #[serde(default)]
    pub provider_slug: Option<String>,
    /// Recipient language for the welcome email (#2094). Optional so older
    /// clients keep working; the notifier falls back to English.
    #[serde(default)]
    pub locale: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct LoginBody {
    pub email: String,
    pub password: String,
    /// Optional Zitadel auth request ID. When present, a successful password
    /// check finalizes this OIDC authorization request server-side. Never a
    /// token: the value is an opaque, short request identifier from Zitadel.
    #[serde(default, alias = "authRequest")]
    pub auth_request: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct CreateOrgBody {
    pub name: String,
    pub plan: Option<String>,
    pub period: Option<String>,
    pub storage_gb: Option<f64>,
    pub ai_addons: Option<Vec<String>>,
    pub domain: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct UpdateOrgBody {
    pub name: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct OrgResponse {
    pub id: Uuid,
    pub name: String,
    pub plan: String,
    pub status: String,
    pub created_at: String,
}

#[derive(Debug, Deserialize)]
pub struct ProfileUpdateBody {
    pub name: Option<String>,
    #[serde(alias = "company")]
    pub organization: Option<String>,
    #[serde(default)]
    pub email: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn login_body_accepts_the_browser_auth_request_alias() {
        let body: LoginBody = serde_json::from_str(
            r#"{"email":"user@example.com","password":"secret","authRequest":"V2_123"}"#,
        )
        .expect("valid login body");
        assert_eq!(body.auth_request.as_deref(), Some("V2_123"));
    }
}

