//! Fixed-shape OIDC audit records. Never includes codes, tokens or secrets.

use super::*;

use crate::SaasService;
use uuid::Uuid;

pub(crate) fn record_oidc_audit(
    service: &SaasService,
    actor_email: Option<&str>,
    action: &str,
    provider: &str,
    reason: Option<&str>,
    linked: bool,
) {
    let details = serde_json::json!({
        "provider": provider,
        "reason": reason,
        "linked": linked,
    })
    .to_string();
    crate::payment_cards::record_cloud_audit(
        service,
        Uuid::nil(),
        actor_email,
        action,
        "auth_provider",
        Some(provider),
        Some(&details),
    );
}
