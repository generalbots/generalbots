//! Relationship email campaigns use the same ordered, consented audience for
//! review, approval and dispatch. Never substitute a branch-wide list.
use axum::http::StatusCode;
use diesel::prelude::*;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::collections::HashSet;
use uuid::Uuid;

use crate::campaigns::XrmCampaign;
use crate::compliance::{evaluate_send_gate, MarketingChannel};
use crate::schema::{marketing_contacts, marketing_recipients, xrm_contacts};
use crate::segment::{consent_flags, suppressed_marketing_contact, suppressed_xrm_emails};

type ApiError = (StatusCode, String);
type Contact = (Uuid, String, String);
type Candidate = (Uuid, Option<String>, Option<String>, Option<String>, Option<Value>);

pub(crate) struct Audience {
    pub contacts: Vec<Contact>,
    pub excluded: usize,
    pub fingerprint: String,
}

pub(crate) fn targeted(campaign: &XrmCampaign) -> bool {
    campaign.metrics.as_ref().is_some_and(|m| m.get("xrm_category").is_some())
}

pub(crate) fn conflict() -> ApiError {
    (StatusCode::CONFLICT, "Refresh the campaign and review the audience again".into())
}

pub(crate) fn db_error(error: diesel::result::Error) -> ApiError {
    log::error!("XRM campaign database error: {error}");
    (StatusCode::INTERNAL_SERVER_ERROR, "Campaign database error".into())
}

fn fingerprint(campaign_id: Uuid, category: &str, subject: &str, body: &str, contacts: &[Contact]) -> String {
    let payload = json!([campaign_id, category, subject, body, contacts]);
    hex::encode(Sha256::digest(payload.to_string().as_bytes()))
}

/// XRM email drafts are plain text encoded for HTML delivery. A reviewer must
/// see the entire message, including any attempted markup.
pub(crate) fn validate(metrics: &Value, channel: &str) -> Result<(), ApiError> {
    let slug = metrics["xrm_category"].as_str().unwrap_or("");
    let subject = metrics["subject"].as_str().unwrap_or("");
    let body = metrics["body"].as_str().unwrap_or("");
    if channel != "email" || slug.trim().is_empty() || slug.len() > 40
        || subject.contains(char::is_control) || body.replace("<br>", "").contains(['<', '>']) {
        return Err((StatusCode::UNPROCESSABLE_ENTITY, "Invalid relationship email draft".into()));
    }
    Ok(())
}

pub(crate) fn resolve(conn: &mut PgConnection, campaign: &XrmCampaign) -> Result<Audience, ApiError> {
    let metrics = campaign.metrics.as_ref().ok_or_else(conflict)?;
    let category = metrics["xrm_category"].as_str().filter(|s| !s.is_empty()).ok_or_else(conflict)?;
    validate(metrics, &campaign.campaign_type)?;
    crate::compliance::suppression::hydrate_suppressions(conn)
        .map_err(|_| (StatusCode::SERVICE_UNAVAILABLE, "Suppression data unavailable".to_string()))?;
    let branch = campaign.branch_id;
    let mut blocked = suppressed_xrm_emails(conn, branch).map_err(db_error)?;
    let subscriptions = marketing_contacts::table
        .filter(marketing_contacts::branch_id.eq(branch))
        .select((marketing_contacts::email, marketing_contacts::subscribed, marketing_contacts::metadata))
        .load::<(String, Option<bool>, Option<Value>)>(conn).map_err(db_error)?;
    for (email, subscribed, metadata) in subscriptions {
        if suppressed_marketing_contact(subscribed, metadata.as_ref()) {
            blocked.insert(email.trim().to_lowercase());
        }
    }
    let previous = marketing_recipients::table
        .filter(marketing_recipients::branch_id.eq(branch))
        .filter(marketing_recipients::status.is_not_null())
        .select((marketing_recipients::email, marketing_recipients::status))
        .distinct()
        .load::<(Option<String>, Option<String>)>(conn).map_err(db_error)?;
    for (email, status) in previous {
        if crate::compliance::recipient_status_blocks_send(status.as_deref()) {
            if let Some(address) = email {
                blocked.insert(address.trim().to_lowercase());
            }
        }
    }
    let rows = xrm_contacts::table
        .filter(xrm_contacts::branch_id.eq(branch))
        .filter(xrm_contacts::category_slug.eq(category))
        .order(xrm_contacts::id.asc())
        .select((xrm_contacts::id, xrm_contacts::email, xrm_contacts::first_name,
                 xrm_contacts::last_name, xrm_contacts::custom_fields))
        .load::<Candidate>(conn).map_err(db_error)?;
    let total = rows.len();
    let mut seen = HashSet::new();
    let mut contacts = Vec::new();
    for (id, email, first, last, custom) in rows {
        let address = email.unwrap_or_default().trim().to_lowercase();
        let Some((local, domain)) = address.split_once('@') else { continue };
        if local.is_empty() || domain.is_empty() || domain.contains('@')
            || address.contains([',', ';', '<', '>']) || address.contains(char::is_whitespace)
            || address.contains(char::is_control) || blocked.contains(&address) {
            continue;
        }
        let consent = consent_flags(custom.as_ref()).email;
        let gate = evaluate_send_gate(branch, MarketingChannel::Email, &address, None, consent, custom.as_ref());
        if !gate.is_allowed() || !seen.insert(address.clone()) {
            continue;
        }
        let name = [first, last].into_iter().flatten().collect::<Vec<_>>().join(" ");
        contacts.push((id, address, name.trim().to_owned()));
    }
    let signature = fingerprint(campaign.id, category, metrics["subject"].as_str().unwrap_or(""),
                                metrics["body"].as_str().unwrap_or(""), &contacts);
    Ok(Audience { excluded: total - contacts.len(), contacts, fingerprint: signature })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_relationship_message_has_no_hidden_html_or_header_breaks() {
        let mut message = json!({"xrm_category":"partner","subject":"Hello","body":"Hi<br>&lt;team&gt;"});
        assert!(validate(&message, "email").is_ok());
        assert!(validate(&message, "whatsapp").is_err());
        message["body"] = json!("<img src='example'>");
        assert!(validate(&message, "email").is_err());
        message["body"] = json!("Hello");
        message["subject"] = json!("Hello\r\nTo: test@example.org");
        assert!(validate(&message, "email").is_err());
    }

    #[test]
    fn test_review_binds_recipient_and_message() {
        let id = Uuid::nil();
        let recipients = [(id, "a@example.org".to_owned(), "A".to_owned())];
        let original = fingerprint(id, "partner", "Hello", "Message", &recipients);
        assert_ne!(original, fingerprint(id, "partner", "Hello", "Changed", &recipients));
        assert_ne!(original, fingerprint(id, "partner", "Hello", "Message", &[]));
        assert_ne!(original, fingerprint(id, "customer", "Hello", "Message", &recipients));
    }
}
