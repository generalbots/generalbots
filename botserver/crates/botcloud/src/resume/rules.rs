//! Pure signup address, fingerprint, token, resend, polling and reservation
//! rules (#4230). No database, network or filesystem access.

use chrono::{DateTime, Duration, Utc};
use rand::RngCore;
use sha2::{Digest, Sha256};
use uuid::Uuid;

use crate::integration::slugify;

use super::model::{
    PublicSignupStatus, SignupAddressError, SignupSelection, SignupStatus, SignupStatusSnapshot,
    VerificationState, MAX_STATUS_POLLS, RESEND_COOLDOWN_SECONDS, RESEND_MAX_PER_WINDOW,
    RESEND_WINDOW_SECONDS, STATUS_REFRESH_AFTER_SECONDS,
};

/// Platform subdomains that never belong to a customer bot.
const RESERVED_BOT_LABELS: &[&str] = &[
    "api", "app", "admin", "bot", "chat", "cloud", "docs", "login", "mail", "smtp", "imap",
    "ns1", "ns2", "store", "www",
];

pub fn normalize_plan(raw: Option<&str>) -> String {
    let normalized = raw.map(str::trim).map(str::to_ascii_lowercase);
    match normalized.as_deref() {
        Some("shared") => "shared".to_string(),
        Some("private-cloud") => "private-cloud".to_string(),
        _ => "free".to_string(),
    }
}

/// #4649 — per-identity and per-domain attempt ceilings inside the rolling
/// 24h window. They stop start-over/cancel loops from minting unlimited
/// attempts while still allowing a legitimate retry after a failed attempt.
pub const SIGNUP_IDENTITY_ATTEMPTS_PER_DAY: i64 = 3;
pub const SIGNUP_DOMAIN_ATTEMPTS_PER_DAY: i64 = 10;

/// Common throwaway mailbox domains. Subdomains of a listed domain are also
/// refused. This is deliberately a small, explicit list: operator-configured
/// capacity and per-domain limits remain the primary controls.
const DISPOSABLE_EMAIL_DOMAINS: &[&str] = &[
    "10minutemail.com",
    "20minutemail.com",
    "burnermail.io",
    "discard.email",
    "dispostable.com",
    "emailondeck.com",
    "fakeinbox.com",
    "getnada.com",
    "guerrillamail.com",
    "guerrillamail.net",
    "inboxkitten.com",
    "luxusmail.org",
    "maildrop.cc",
    "mailinator.com",
    "mailnesia.com",
    "mintemail.com",
    "mohmal.com",
    "mytemp.email",
    "sharklasers.com",
    "spamgourmet.com",
    "temp-mail.org",
    "tempail.com",
    "tempmail.com",
    "throwawaymail.com",
    "trashmail.com",
    "yopmail.com",
];

/// Extracts the lowercase domain part of an address.
pub fn email_domain(email: &str) -> Option<String> {
    let (local, domain) = email.trim().rsplit_once('@')?;
    let domain = domain.trim().trim_end_matches('.').to_ascii_lowercase();
    if local.is_empty() || domain.is_empty() || !domain.contains('.') {
        return None;
    }
    Some(domain)
}

pub fn is_disposable_email_domain(domain: &str) -> bool {
    let domain = domain.trim().trim_end_matches('.').to_ascii_lowercase();
    DISPOSABLE_EMAIL_DOMAINS
        .iter()
        .any(|blocked| domain == *blocked || domain.ends_with(&format!(".{blocked}")))
}

pub fn is_disposable_email(email: &str) -> bool {
    email_domain(email).is_some_and(|domain| is_disposable_email_domain(&domain))
}

pub fn normalize_choice_label(raw: Option<&str>) -> Option<String> {
    let value = raw?.trim();
    if value.is_empty()
        || value.len() > 80
        || !value
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | ':' | '-'))
    {
        return None;
    }
    Some(value.to_string())
}

pub fn normalize_template(raw: Option<&str>) -> Result<Option<String>, &'static str> {
    let Some(value) = raw.map(str::trim).filter(|v| !v.is_empty()) else {
        return Ok(None);
    };
    if value.len() > 200
        || value.starts_with('/')
        || value.contains('\\')
        || value.contains('\0')
        || value.chars().any(|c| c.is_control())
        || value.split('/').any(|segment| segment == "..")
    {
        return Err("invalid_template_path");
    }
    Ok(Some(value.to_string()))
}

fn is_valid_bot_label(label: &str) -> bool {
    !label.is_empty()
        && label.len() <= 63
        && label
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
        && label
            .chars()
            .next()
            .is_some_and(|c| c.is_ascii_alphanumeric())
        && label
            .chars()
            .last()
            .is_some_and(|c| c.is_ascii_alphanumeric())
}

/// Applies DNS label rules and refuses reserved platform subdomains.
pub fn normalize_address_label(bot_name: &str) -> Result<String, SignupAddressError> {
    let label = slugify(bot_name);
    if label.is_empty() {
        return Err(SignupAddressError::Empty);
    }
    if !is_valid_bot_label(&label) {
        return Err(SignupAddressError::InvalidLabel);
    }
    if RESERVED_BOT_LABELS.contains(&label.as_str()) {
        return Err(SignupAddressError::ReservedLabel);
    }
    Ok(label)
}

/// Builds `{label}.{platform_domain}` after validating both DNS names.
pub fn bot_host(label: &str, platform_domain: &str) -> Result<String, SignupAddressError> {
    if !is_valid_bot_label(label) {
        return Err(SignupAddressError::InvalidLabel);
    }
    let domain = platform_domain.trim().trim_end_matches('.').to_ascii_lowercase();
    if domain.is_empty()
        || domain.len() > 253
        || domain.split('.').count() < 2
        || !domain.split('.').all(|part| {
            !part.is_empty()
                && part.len() <= 63
                && part.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
                && part
                    .chars()
                    .next()
                    .is_some_and(|c| c.is_ascii_alphanumeric())
                && part
                    .chars()
                    .last()
                    .is_some_and(|c| c.is_ascii_alphanumeric())
        })
    {
        return Err(SignupAddressError::InvalidHost);
    }
    let host = format!("{label}.{domain}");
    if host.len() > 253 {
        return Err(SignupAddressError::InvalidHost);
    }
    Ok(host)
}

pub fn sha256_hex(input: &[u8]) -> String {
    format!("{:x}", Sha256::digest(input))
}

/// Fingerprint of the non-secret signup selection. Passwords are deliberately
/// not fields of `SignupSelection`, so they can never enter the hash.
pub fn request_fingerprint(selection: &SignupSelection) -> String {
    let canonical = serde_json::json!({
        "email": selection.email.trim().to_ascii_lowercase(),
        "display_name": selection.display_name.trim(),
        "bot_name": selection.bot_name.trim().to_ascii_lowercase(),
        "bot_slug": selection.bot_slug.trim().to_ascii_lowercase(),
        "bot_host": selection.bot_host.trim().to_ascii_lowercase(),
        "plan": selection.plan,
        "template": selection.template,
        "provider": selection.provider,
        "offer": selection.offer,
        "provider_slug": selection.provider_slug,
    });
    sha256_hex(canonical.to_string().as_bytes())
}

/// Uses a client-supplied idempotency key when it is short and printable,
/// otherwise derives a stable key from the request fingerprint.
pub fn derive_idempotency_key(client_key: Option<&str>, fingerprint: &str) -> String {
    if let Some(key) = client_key.map(str::trim).filter(|k| {
        !k.is_empty() && k.len() <= 128 && k.chars().all(|c| !c.is_control() && !c.is_whitespace())
    }) {
        return key.to_string();
    }
    format!("fingerprint:{fingerprint}")
}

/// Extracts one cookie value from a `Cookie` header.
pub fn cookie_value(cookie_header: &str, name: &str) -> Option<String> {
    for part in cookie_header.split(';') {
        let Some((key, value)) = part.trim().split_once('=') else {
            continue;
        };
        if key.trim() == name {
            let value = value.trim();
            if !value.is_empty() {
                return Some(value.to_string());
            }
        }
    }
    None
}

pub fn new_resume_token() -> String {
    let mut bytes = [0u8; 32];
    rand::rng().fill_bytes(&mut bytes);
    use base64::{engine::general_purpose, Engine as _};
    general_purpose::URL_SAFE_NO_PAD.encode(bytes)
}

pub fn hash_resume_token(token: &str) -> String {
    sha256_hex(token.as_bytes())
}

/// Directory user ids are interpolated into Zitadel REST paths; accept only
/// opaque single-segment identifiers.
pub fn directory_user_id_is_safe(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 200
        && value != "."
        && value != ".."
        && value
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | '@' | ':'))
}

pub fn new_support_reference() -> String {
    let raw = Uuid::new_v4().simple().to_string();
    format!("SG-{}", raw[..8].to_ascii_uppercase())
}

pub fn effective_status(
    status: SignupStatus,
    completed_at: Option<DateTime<Utc>>,
    expires_at: DateTime<Utc>,
    now: DateTime<Utc>,
) -> SignupStatus {
    if matches!(
        status,
        SignupStatus::Cancelled | SignupStatus::Ready | SignupStatus::QuoteRequested
    ) {
        return status;
    }
    if completed_at.is_none() && now >= expires_at {
        return SignupStatus::Expired;
    }
    status
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResendDecision {
    Allowed,
    Cooldown { retry_after_seconds: i64 },
    WindowExhausted { retry_after_seconds: i64 },
}

pub fn resend_decision(
    now: DateTime<Utc>,
    last_notification_at: Option<DateTime<Utc>>,
    resend_window_started_at: Option<DateTime<Utc>>,
    resend_count_in_window: i32,
) -> ResendDecision {
    if let Some(last) = last_notification_at {
        let elapsed = (now - last).num_seconds().max(0);
        if elapsed < RESEND_COOLDOWN_SECONDS {
            return ResendDecision::Cooldown {
                retry_after_seconds: RESEND_COOLDOWN_SECONDS - elapsed,
            };
        }
    }
    if let Some(window_start) = resend_window_started_at {
        let elapsed = (now - window_start).num_seconds().max(0);
        if elapsed < RESEND_WINDOW_SECONDS && resend_count_in_window >= RESEND_MAX_PER_WINDOW {
            let remaining =
                (window_start + Duration::seconds(RESEND_WINDOW_SECONDS) - now).num_seconds();
            return ResendDecision::WindowExhausted {
                retry_after_seconds: remaining.clamp(1, RESEND_WINDOW_SECONDS),
            };
        }
    }
    ResendDecision::Allowed
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PollBudget {
    pub allowed: bool,
    pub remaining: i32,
    pub paused: bool,
}

pub fn poll_budget(refresh_count: i32) -> PollBudget {
    let remaining = (MAX_STATUS_POLLS - refresh_count.max(0)).max(0);
    PollBudget {
        allowed: remaining > 0,
        remaining,
        paused: remaining == 0,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReservationAction {
    Acquire,
    Reuse,
    Conflict,
}

pub fn reservation_action(
    current_attempt_id: Option<Uuid>,
    current_attempt_status: Option<SignupStatus>,
    current_attempt_expires_at: Option<DateTime<Utc>>,
    reservation_expires_at: Option<DateTime<Utc>>,
    requesting_attempt: Uuid,
    now: DateTime<Utc>,
) -> ReservationAction {
    let Some(holder) = current_attempt_id else {
        return ReservationAction::Acquire;
    };
    if holder == requesting_attempt {
        return ReservationAction::Reuse;
    }
    let reservation_expired = reservation_expires_at.is_some_and(|at| at <= now);
    let attempt_inactive = matches!(
        current_attempt_status,
        Some(SignupStatus::Expired | SignupStatus::Cancelled)
    ) || current_attempt_expires_at.is_some_and(|at| at <= now);
    if reservation_expired || attempt_inactive {
        ReservationAction::Acquire
    } else {
        ReservationAction::Conflict
    }
}

pub const fn can_start_over_status(state: SignupStatus) -> bool {
    matches!(
        state,
        SignupStatus::AwaitingVerification
            | SignupStatus::Failed
            | SignupStatus::NeedsTemplateChoice
            | SignupStatus::Expired
    )
}

pub fn build_public_status(snapshot: &SignupStatusSnapshot, now: DateTime<Utc>) -> PublicSignupStatus {
    let state = effective_status(
        snapshot.status,
        snapshot.completed_at,
        snapshot.expires_at,
        now,
    );
    let quote_only = snapshot.plan.as_str() == "private-cloud";
    let can_retry = snapshot.verification_state == VerificationState::Verified
        && matches!(
            state,
            SignupStatus::VerifiedSetupPending
                | SignupStatus::Provisioning
                | SignupStatus::NeedsTemplateChoice
                | SignupStatus::Failed
        );
    let can_resend = state == SignupStatus::AwaitingVerification
        && snapshot.verification_state != VerificationState::Verified;
    let resend_after_seconds = if can_resend {
        match resend_decision(
            now,
            snapshot.last_notification_at,
            snapshot.resend_window_started_at,
            snapshot.resend_count_in_window,
        ) {
            ResendDecision::Allowed => None,
            ResendDecision::Cooldown { retry_after_seconds }
            | ResendDecision::WindowExhausted { retry_after_seconds } => {
                Some(retry_after_seconds)
            }
        }
    } else {
        None
    };
    let budget = poll_budget(snapshot.refresh_count);
    let terminal = state.is_terminal();
    let refresh_after_seconds = if terminal || budget.paused {
        None
    } else {
        Some(STATUS_REFRESH_AFTER_SECONDS)
    };
    let next_action = match state {
        SignupStatus::AwaitingVerification => "verify_email",
        SignupStatus::VerifiedSetupPending | SignupStatus::Provisioning => "wait_for_setup",
        SignupStatus::Ready => "open_home",
        SignupStatus::QuoteRequested => "view_quote_request",
        SignupStatus::NeedsTemplateChoice => "choose_template",
        SignupStatus::Failed => "retry_setup",
        SignupStatus::Expired => "start_over",
        SignupStatus::Cancelled => "sign_up_again",
    }
    .to_string();
    PublicSignupStatus {
        state,
        verification_state: snapshot.verification_state,
        verification_required: state == SignupStatus::AwaitingVerification,
        setup_stage: snapshot.setup_stage,
        setup_pending: state.setup_pending(),
        ready: state == SignupStatus::Ready,
        terminal,
        can_retry,
        can_resend,
        can_start_over: can_start_over_status(state),
        resend_after_seconds,
        refresh_after_seconds,
        polling_paused: budget.paused,
        first_bot_id: if state == SignupStatus::Ready {
            snapshot.first_bot_id
        } else {
            None
        },
        plan: snapshot.plan.clone(),
        quote_only,
        private_cloud_request: quote_only.then(|| snapshot.request_summary.clone()),
        support_reference: snapshot.support_reference.clone(),
        last_safe_error: snapshot.last_safe_error.clone(),
        next_action,
    }
}
