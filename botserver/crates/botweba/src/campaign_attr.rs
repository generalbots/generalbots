//! Campaign attribution for a hotsite form submission (#3078).
//!
//! A campaign link is `/render/{slug}?utm_campaign={id}`: the page fills the
//! seeded hidden `campaign` input, the submission carries it, and the lead is
//! attributed to the campaign in `marketing_campaign_events` — the table the
//! Campaign Studio monitor already reads. Everything here is pure except
//! [`attribute_campaign`], which writes one idempotent event row.

use super::*;
use crate::persistence::FormSubmission;
use diesel::prelude::*;

/// Accepts a campaign slug only in the shape the campaign-link endpoint mints
/// (`A-Z a-z 0-9 - _`). Anything else is dropped rather than persisted.
#[must_use]
pub fn campaign_id(value: &str) -> Option<String> {
    let trimmed = value.trim();
    if trimmed.is_empty() || trimmed.len() > 64 {
        return None;
    }
    if trimmed
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    {
        Some(trimmed.to_string())
    } else {
        None
    }
}

/// Campaign attribution for one submission: the form's hidden field first,
/// then the page that posted it (`Referer` still names `/render/…?utm_campaign=`).
#[must_use]
pub fn request_campaign(
    request: &FormSubmitRequest,
    headers: &axum::http::HeaderMap,
) -> Option<String> {
    request
        .campaign
        .as_deref()
        .and_then(campaign_id)
        .or_else(|| {
            let referer = headers.get(axum::http::header::REFERER)?.to_str().ok()?;
            let query = referer.split_once('?')?.1;
            query.split('&').find_map(|pair| {
                let (name, value) = pair.split_once('=')?;
                (name == "utm_campaign").then(|| campaign_id(value)).flatten()
            })
        })
}

/// Converts a plain-HTML form body into a submission request.
///
/// `serde_urlencoded` cannot decode the nested `fields` map, so a browser form
/// posting `company=…` lost every extra field. Known keys are lifted, the rest
/// stay in `fields` where the CRM lookup reads them.
#[must_use]
pub fn request_from_form(values: HashMap<String, String>) -> FormSubmitRequest {
    let mut fields = values;
    let take = |fields: &mut HashMap<String, String>, key: &str| {
        fields
            .remove(key)
            .map(|value| value.trim().to_string())
            .filter(|value| !value.is_empty())
    };
    let email = take(&mut fields, "email").unwrap_or_default();
    let name = take(&mut fields, "name");
    let message = take(&mut fields, "message");
    let website = take(&mut fields, "website");
    let campaign = take(&mut fields, "campaign").or_else(|| take(&mut fields, "utm_campaign"));
    fields.retain(|_, value| !value.trim().is_empty());
    FormSubmitRequest {
        email,
        name,
        message,
        fields,
        website,
        campaign,
    }
}

/// Records the campaign attribution of a captured form lead.
///
/// The row lands in `marketing_campaign_events` — the table the Campaign Studio
/// monitor already reads (`GET /api/crm/campaigns/:id/events`) — so the
/// attribution is durable and visible to both actors. Attribution to a campaign
/// of another branch is refused by the `WHERE` clause, and the `NOT EXISTS`
/// guard keeps a resubmit from recording the same lead twice.
pub(crate) fn attribute_campaign(
    site_branch: Uuid,
    campaign_id: &str,
    submission: &FormSubmission,
) {
    let Ok(pool) = botcore::shared::utils::pool() else {
        return;
    };
    let Ok(mut conn) = pool.get() else {
        return;
    };
    // The campaign link accepts the campaign id (UUID) or its slug-like name;
    // the join compares both as text so either shape resolves inside the
    // site's own branch.
    let inserted = diesel::sql_query(
        "INSERT INTO marketing_campaign_events \
             (id, branch_id, campaign_id, channel, event_type, recipient_email, status) \
         SELECT $1, c.branch_id, c.id, 'site', 'form_submit', $2, 'captured' \
         FROM marketing_campaigns c \
         WHERE (c.id::text = $3 OR c.name = $3) AND c.branch_id = $4 \
           AND NOT EXISTS ( \
               SELECT 1 FROM marketing_campaign_events e \
               WHERE e.campaign_id = c.id AND e.event_type = 'form_submit' \
                 AND e.recipient_email = $2 \
           )",
    )
    .bind::<diesel::sql_types::Uuid, _>(Uuid::new_v4())
    .bind::<diesel::sql_types::Text, _>(submission.email.clone())
    .bind::<diesel::sql_types::Text, _>(campaign_id.to_string())
    .bind::<diesel::sql_types::Uuid, _>(site_branch)
    .execute(&mut conn)
    .unwrap_or_else(|error| {
        log::warn!("WEBA campaign attribution failed for {campaign_id}: {error}");
        0
    });
    if inserted == 0 {
        log::info!(
            "WEBA campaign {campaign_id} not attributed: unknown campaign in branch \
             {site_branch} or already recorded for this e-mail"
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request(email: &str) -> FormSubmitRequest {
        FormSubmitRequest {
            email: email.to_string(),
            name: None,
            message: None,
            fields: HashMap::new(),
            website: None,
            campaign: None,
        }
    }

    #[test]
    fn accepts_only_mintable_campaign_ids() {
        assert_eq!(campaign_id("spring-promo_2"), Some("spring-promo_2".to_string()));
        assert_eq!(campaign_id("  lead-gen  "), Some("lead-gen".to_string()));
        assert_eq!(campaign_id("x y"), None);
        assert_eq!(campaign_id("<script>"), None);
        assert_eq!(campaign_id(""), None);
    }

    #[test]
    fn reads_the_campaign_from_the_referer() {
        use axum::http::{HeaderMap, HeaderValue};
        let mut headers = HeaderMap::new();
        headers.insert(
            axum::http::header::REFERER,
            HeaderValue::from_static("https://example.test/render/promo?utm_campaign=day-16"),
        );
        let found = request_campaign(&request("a@example.com"), &headers);
        assert_eq!(found.as_deref(), Some("day-16"));
        let mut direct = request("a@example.com");
        direct.campaign = Some("hidden-field".to_string());
        assert_eq!(
            request_campaign(&direct, &headers).as_deref(),
            Some("hidden-field")
        );
    }

    #[test]
    fn lifts_known_keys_out_of_a_plain_html_form() {
        let mut values = HashMap::new();
        values.insert("email".to_string(), "a@example.com".to_string());
        values.insert("name".to_string(), "Ana".to_string());
        values.insert("company".to_string(), "Acme".to_string());
        values.insert("campaign".to_string(), "day-16".to_string());
        values.insert("phone".to_string(), " ".to_string());
        let request = request_from_form(values);
        assert_eq!(request.email, "a@example.com");
        assert_eq!(request.name.as_deref(), Some("Ana"));
        assert_eq!(request.campaign.as_deref(), Some("day-16"));
        assert_eq!(
            request.fields.get("company").map(String::as_str),
            Some("Acme")
        );
        assert!(!request.fields.contains_key("phone"));
    }
}
