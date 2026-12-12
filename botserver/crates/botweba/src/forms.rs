//! Form capture for published WebA sites (#2538).
//!
//! A visitor submits a form to the suite endpoint (the published document
//! itself stays sandboxed by [`crate::csp::WEBA_CSP`]). We validate the payload,
//! rate-limit it, store it in the durable branch snapshot with one submission
//! per e-mail, and hand it to the existing XRM lead-form service which creates
//! or updates the contact and the lead with source `site:{slug}`.

use super::persistence::FormSubmission;
use super::*;

pub use crate::campaign_attr::{campaign_id, request_campaign, request_from_form};
use std::sync::Mutex;
use std::time::{Duration, Instant};

const MAX_EMAIL_LEN: usize = 320;
const MAX_NAME_LEN: usize = 200;
const MAX_MESSAGE_LEN: usize = 8_000;
const MAX_FIELDS: usize = 50;
const MAX_FIELD_KEY_LEN: usize = 64;
const MAX_FIELD_VALUE_LEN: usize = 2_000;

/// Payload accepted by `POST /forms/:slug/submit`.
#[derive(Debug, Deserialize)]
pub struct FormSubmitRequest {
    pub email: String,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub message: Option<String>,
    #[serde(default)]
    pub fields: HashMap<String, String>,
    /// Honeypot: real browsers leave it empty; bots tend to fill every input.
    #[serde(default)]
    pub website: Option<String>,
    /// Campaign attribution carried by the page (`utm_campaign`). A published
    /// page renders it into the form's hidden `campaign` input (#3078).
    #[serde(default)]
    pub campaign: Option<String>,
}

/// Stable validation result. `None` means the payload is acceptable.
pub fn validate(request: &FormSubmitRequest) -> Option<&'static str> {
    let email = request.email.trim();
    if email.is_empty() || email.len() > MAX_EMAIL_LEN || !email.contains('@') {
        return Some("invalid_email");
    }
    if email.split('@').count() != 2 {
        return Some("invalid_email");
    }
    if request
        .name
        .as_ref()
        .is_some_and(|name| name.len() > MAX_NAME_LEN)
    {
        return Some("invalid_name");
    }
    if request
        .message
        .as_ref()
        .is_some_and(|text| text.len() > MAX_MESSAGE_LEN)
    {
        return Some("invalid_message");
    }
    if request.fields.len() > MAX_FIELDS {
        return Some("too_many_fields");
    }
    if request
        .fields
        .iter()
        .any(|(key, value)| key.len() > MAX_FIELD_KEY_LEN || value.len() > MAX_FIELD_VALUE_LEN)
    {
        return Some("invalid_field");
    }
    None
}

/// Case-insensitive e-mail key used for dedupe and XRM lookup.
#[must_use]
pub fn normalize_email(email: &str) -> String {
    email.trim().to_lowercase()
}

struct Bucket {
    tokens: f64,
    last_refill: Instant,
}

/// Fixed-capacity token bucket keyed by slug and caller address.
pub struct RateLimiter {
    buckets: Mutex<HashMap<String, Bucket>>,
    capacity: f64,
    refill_per_second: f64,
}

impl RateLimiter {
    #[must_use]
    pub fn new(capacity: u32, refill_per_second: f64) -> Self {
        Self {
            buckets: Mutex::new(HashMap::new()),
            capacity: f64::from(capacity),
            refill_per_second,
        }
    }

    /// Returns `false` when the caller has exhausted its budget.
    pub fn allow(&self, key: &str) -> bool {
        let now = Instant::now();
        let mut buckets = match self.buckets.lock() {
            Ok(buckets) => buckets,
            Err(_) => return false,
        };
        let bucket = buckets.entry(key.to_string()).or_insert(Bucket {
            tokens: self.capacity,
            last_refill: now,
        });
        let elapsed = now
            .saturating_duration_since(bucket.last_refill)
            .as_secs_f64();
        bucket.tokens = (bucket.tokens + elapsed * self.refill_per_second).min(self.capacity);
        bucket.last_refill = now;
        if bucket.tokens < 1.0 {
            return false;
        }
        bucket.tokens -= 1.0;
        true
    }

    /// Drops stale buckets so the map cannot grow without bound.
    pub fn prune(&self, max_idle: Duration) {
        let now = Instant::now();
        if let Ok(mut buckets) = self.buckets.lock() {
            buckets
                .retain(|_, bucket| now.saturating_duration_since(bucket.last_refill) < max_idle);
        }
    }
}

/// Resolves the default bot *inside the tenant that owns the site* (#2888).
/// A branch-scoped lookup can never pull a bot from another tenant's branch.
fn default_bot_in_branch(conn: &mut diesel::PgConnection, branch: Uuid) -> Uuid {
    use diesel::prelude::*;
    #[derive(diesel::QueryableByName)]
    struct BotRow {
        #[diesel(sql_type = diesel::sql_types::Uuid)]
        id: Uuid,
    }
    diesel::sql_query(
        "SELECT id FROM bots WHERE branch_id = $1 AND is_active = true \
         ORDER BY is_default_for_branch DESC LIMIT 1",
    )
    .bind::<diesel::sql_types::Uuid, _>(branch)
    .get_result::<BotRow>(conn)
    .map(|row| row.id)
    .unwrap_or_else(|error| {
        log::warn!("WEBA default bot lookup for branch {branch} failed: {error}");
        Uuid::nil()
    })
}

fn contact_change(conn: &mut diesel::PgConnection, id: Uuid, action: &str, user: Uuid) {
    drop((conn, id, action, user));
}

/// True when this site already produced a lead for the e-mail inside the
/// branch (#3078). The lead form records `source = site:{slug}` on every deal,
/// so the check is a durable idempotency key even when the in-memory capture
/// claim was lost to a restart or another process served the retry.
fn site_lead_exists(
    conn: &mut diesel::PgConnection,
    branch: Uuid,
    slug: &str,
    email: &str,
) -> bool {
    use diesel::prelude::*;
    #[derive(diesel::QueryableByName)]
    struct PresentRow {
        #[diesel(sql_type = diesel::sql_types::Integer)]
        present: i32,
    }
    let source = format!("site:{slug}");
    diesel::sql_query(
        "SELECT 1 AS present FROM xrm_deals d \
         JOIN xrm_contacts c ON c.id = d.contact_id \
         WHERE d.branch_id = $1 AND d.source = $2 AND c.email ILIKE $3 LIMIT 1",
    )
    .bind::<diesel::sql_types::Uuid, _>(branch)
    .bind::<diesel::sql_types::Text, _>(source)
    .bind::<diesel::sql_types::Text, _>(email.to_string())
    .load::<PresentRow>(conn)
    .map(|rows| rows.first().is_some_and(|row| row.present == 1))
    .unwrap_or_else(|error| {
        log::warn!("WEBA lead lookup for site {slug} failed: {error}");
        false
    })
}

fn deal_stage_change(conn: &mut diesel::PgConnection, id: Uuid, old: &str, next: &str, user: Uuid) {
    drop((conn, id, old, next, user));
}

fn field(fields: &HashMap<String, String>, name: &str) -> Option<String> {
    fields
        .iter()
        .find(|(key, _)| key.eq_ignore_ascii_case(name))
        .map(|(_, value)| value.clone())
}

/// Creates or updates the XRM contact and lead through the existing XRM
/// lead-form handler. `source` is always `site:{slug}`.
///
/// `site_branch` is the server-resolved tenant that owns the site/form (#2888).
/// It is validated again here so a caller can never smuggle a nil branch into
/// the XRM write, and it is passed explicitly to the scoped lead handler — no
/// client-supplied org and no "default bot" fallback is consulted.
pub async fn sync_crm(
    site_branch: Uuid,
    slug: &str,
    submission: &FormSubmission,
) -> Result<(), String> {
    let branch = crate::configure_routes::resolve_form_branch(site_branch, None)
        .map_err(|error| format!("form tenant rejected: {error:?}"))?;
    let pool = botcore::shared::utils::pool().map_err(|error| {
        let (status, detail) = error;
        format!("pool status {} detail {detail}", status.as_u16())
    })?;
    {
        // #3078 — a second process (or a lost in-memory claim) must not create
        // a duplicate lead for the same site + e-mail. The stored snapshot's
        // `xrm_synced` flag covers the common case; this durable lookup keeps
        // the double-submit claim true across restarts.
        let mut conn = pool
            .get()
            .map_err(|error| format!("pool checkout failed: {error}"))?;
        if site_lead_exists(&mut conn, branch, slug, &submission.email) {
            log::info!(
                "WEBA lead for {} on site {slug} already exists in branch {branch}",
                submission.email
            );
            return Ok(());
        }
    }
    let bot_lookup: botxrm::GetDefaultBotFn =
        std::sync::Arc::new(move |conn: &mut diesel::PgConnection| {
            default_bot_in_branch(conn, branch)
        });
    let state = botxrm::CrateState::new(
        (*pool).clone(),
        bot_lookup,
        std::sync::Arc::new(contact_change),
        std::sync::Arc::new(deal_stage_change),
    );
    let source = format!("site:{slug}");
    let lead = botxrm::requests::CreateLeadForm {
        title: Some(slug.to_string()),
        first_name: submission.name.clone(),
        last_name: field(&submission.fields, "last_name"),
        email: Some(submission.email.clone()),
        phone: field(&submission.fields, "phone"),
        company: field(&submission.fields, "company"),
        job_title: field(&submission.fields, "job_title"),
        source: Some(source),
        value: None,
        description: submission.message.clone(),
        currency: None,
        lost_reason: None,
        category: None,
        custom_fields: None,
    };
    match botxrm::handlers::deals::create_lead_form_for_site(
        branch,
        std::sync::Arc::new(state),
        axum::http::HeaderMap::new(),
        lead,
    )
    .await
    {
        Ok(_) => Ok(()),
        Err((status, detail)) => Err(format!("XRM status {} detail {detail}", status.as_u16())),
    }
}

/// Builds a fresh submission or updates the existing one for the same e-mail.
///
/// `campaign` is the already-validated attribution; `None` keeps whatever the
/// stored submission carried so an unrelated later submit cannot erase it.
pub fn upsert_submission(
    existing: Option<&FormSubmission>,
    site_id: Uuid,
    request: &FormSubmitRequest,
    slug: &str,
    campaign: Option<&str>,
) -> FormSubmission {
    let now = chrono::Utc::now();
    let source = format!("site:{slug}");
    match existing {
        Some(previous) => FormSubmission {
            id: previous.id,
            site_id: previous.site_id,
            slug: previous.slug.clone(),
            email: previous.email.clone(),
            name: request.name.clone().or_else(|| previous.name.clone()),
            message: request.message.clone().or_else(|| previous.message.clone()),
            fields: request.fields.clone(),
            source,
            campaign_id: campaign
                .map(str::to_string)
                .or_else(|| previous.campaign_id.clone()),
            xrm_synced: previous.xrm_synced,
            branch_id: previous.branch_id,
            attributed: previous.attributed,
            attribution_error: previous.attribution_error.clone(),
            created_at: previous.created_at,
            updated_at: now,
        },
        None => FormSubmission {
            id: Uuid::new_v4(),
            site_id,
            slug: slug.to_string(),
            email: normalize_email(&request.email),
            name: request.name.clone(),
            message: request.message.clone(),
            fields: request.fields.clone(),
            source,
            campaign_id: campaign.map(str::to_string),
            xrm_synced: false,
            branch_id: Uuid::nil(),
            attributed: false,
            attribution_error: None,
            created_at: now,
            updated_at: now,
        },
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
    fn validates_required_fields() {
        assert_eq!(validate(&request("")), Some("invalid_email"));
        assert_eq!(validate(&request("no-at-sign")), Some("invalid_email"));
        assert_eq!(validate(&request("a@example.com")), None);
    }

    #[test]
    fn normalizes_email_for_dedupe() {
        assert_eq!(normalize_email("  Foo@Example.COM "), "foo@example.com");
    }

    #[test]
    fn dedupes_by_email() {
        let first = upsert_submission(None, Uuid::nil(), &request("a@example.com"), "signup", None);
        let updated = upsert_submission(
            Some(&first),
            Uuid::nil(),
            &request("a@example.com"),
            "signup",
            None,
        );
        assert_eq!(first.id, updated.id);
        assert_eq!(first.email, updated.email);
    }

    #[test]
    fn keeps_the_campaign_attribution_on_resubmit() {
        let first = upsert_submission(
            None,
            Uuid::nil(),
            &request("a@example.com"),
            "signup",
            Some("spring-promo"),
        );
        let resubmit = upsert_submission(
            Some(&first),
            Uuid::nil(),
            &request("a@example.com"),
            "signup",
            None,
        );
        assert_eq!(resubmit.campaign_id.as_deref(), Some("spring-promo"));
        assert!(!resubmit.xrm_synced);
    }

    #[test]
    fn rate_limits_a_burst() {
        let limiter = RateLimiter::new(2, 0.0);
        assert!(limiter.allow("signup"));
        assert!(limiter.allow("signup"));
        assert!(!limiter.allow("signup"));
    }
}
