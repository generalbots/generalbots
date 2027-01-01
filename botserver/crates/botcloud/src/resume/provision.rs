//! Durable post-verification setup stages and login reconciliation (#4230).
//!
//! Required stages (`bot_files`, `route`) are replayed one at a time. Every
//! database write is a short autocommit statement; bucket/CLI calls never run
//! inside a transaction.

use chrono::{Duration, Utc};
use diesel::deserialize::QueryableByName;
use diesel::prelude::*;
use diesel::sql_types::{Nullable, Text as SqlText, Uuid as SqlUuid};
use diesel::{OptionalExtension, RunQueryDsl};
use uuid::Uuid;

use crate::SaasService;

use super::allocation::ensure_allocation;
use super::cleanup::expire_attempt_cleanup_aware;
use super::model::{
    PublicSignupStatus, SetupStage, SignupStatus, StageStatus, VerificationState,
    SIGNUP_ATTEMPT_TTL_SECONDS, STAGE_BOT_FILES, STAGE_DIRECTORY, STAGE_ROUTE,
};
use super::rules::{build_public_status, effective_status, hash_resume_token, new_resume_token};
use super::store::{
    finish_stage, load_attempt_by_email, release_reservation, save_attempt, stage_status,
    start_stage, AttemptRow,
};

#[derive(QueryableByName)]
struct DomainBotRow {
    #[diesel(sql_type = SqlUuid)]
    bot_id: Uuid,
}

fn ensure_route(
    conn: &mut PgConnection,
    attempt: &AttemptRow,
    now: chrono::DateTime<Utc>,
) -> Result<(), &'static str> {
    let (Some(bot_id), Some(org_id), Some(branch_id)) =
        (attempt.bot_id, attempt.org_id, attempt.branch_id)
    else {
        return Err("route_missing_owner");
    };
    let inserted = diesel::sql_query(
        r#"INSERT INTO bot_domains (id, domain, bot_id, org_id, branch_id, created_at, updated_at)
           VALUES ($1, $2, $3, $4, $5, $6, $6)
           ON CONFLICT (domain) DO NOTHING"#,
    )
    .bind::<SqlUuid, _>(Uuid::new_v4())
    .bind::<SqlText, _>(&attempt.bot_host)
    .bind::<SqlUuid, _>(bot_id)
    .bind::<Nullable<SqlUuid>, _>(Some(org_id))
    .bind::<Nullable<SqlUuid>, _>(Some(branch_id))
    .bind::<diesel::sql_types::Timestamptz, _>(now)
    .execute(conn);
    if inserted.is_err() {
        tracing::warn!("signup route stage failed for attempt {}", attempt.id);
        return Err("route_failed");
    }
    let owner = diesel::sql_query("SELECT bot_id FROM bot_domains WHERE domain = $1 LIMIT 1")
        .bind::<SqlText, _>(&attempt.bot_host)
        .get_result::<DomainBotRow>(conn)
        .optional()
        .map_err(|_| "route_failed")?;
    match owner {
        Some(row) if row.bot_id == bot_id => Ok(()),
        _ => Err("route_conflict"),
    }
}

/// Advances the post-verification required stages for one attempt. Failures
/// are persisted as safe error codes; this function returns `Err` only for a
/// database write error.
pub(crate) fn advance_verified_attempt(
    service: &SaasService,
    conn: &mut PgConnection,
    attempt: &mut AttemptRow,
    use_default_template: bool,
) -> Result<(), String> {
    let now = Utc::now();
    if attempt.parsed_verification() != VerificationState::Verified {
        return Ok(());
    }
    if let Some(directory_user_id) = attempt.directory_user_id.as_deref() {
        crate::api::provision_user_row(conn, directory_user_id, &attempt.email);
    }
    let status = effective_status(attempt.parsed_status(), attempt.completed_at, attempt.expires_at, now);
    if status == SignupStatus::Expired && attempt.parsed_status() != SignupStatus::Expired {
        expire_attempt_cleanup_aware(conn, attempt, "advance_expired", now)?;
        return Ok(());
    }
    if matches!(
        status,
        SignupStatus::Ready | SignupStatus::QuoteRequested | SignupStatus::Cancelled | SignupStatus::Expired
    ) {
        return Ok(());
    }
    if status == SignupStatus::NeedsTemplateChoice && !use_default_template {
        return Ok(());
    }
    ensure_allocation(conn, attempt, now)?;
    super::allocation::ensure_owner_membership(conn, attempt)?;
    if let Err(error) = crate::integration::record_verified_signup(conn, attempt) {
        tracing::warn!("Commercial signup projection deferred: {error}");
    }
    if attempt.plan.as_str() == "private-cloud" {
        for stage in [STAGE_BOT_FILES, STAGE_ROUTE] {
            if !matches!(
                stage_status(conn, attempt.id, stage)?,
                Some(StageStatus::Done | StageStatus::Skipped)
            ) {
                finish_stage(conn, attempt.id, stage, StageStatus::Skipped, None, now)?;
            }
        }
        attempt.status = SignupStatus::QuoteRequested.as_str().to_string();
        attempt.setup_stage = SetupStage::Quote.as_str().to_string();
        attempt.first_bot_ready = false;
        attempt.last_safe_error = None;
        attempt.completed_at = Some(now);
        attempt.updated_at = now;
        release_reservation(conn, attempt.id, now)?;
        save_attempt(conn, attempt)?;
        return Ok(());
    }

    let bot_files_status = stage_status(conn, attempt.id, STAGE_BOT_FILES)?;
    if !matches!(bot_files_status, Some(StageStatus::Done | StageStatus::Skipped)) {
        start_stage(conn, attempt.id, STAGE_BOT_FILES, now)?;
        attempt.status = SignupStatus::Provisioning.as_str().to_string();
        attempt.setup_stage = SetupStage::BotFiles.as_str().to_string();
        attempt.first_bot_ready = false;
        attempt.last_safe_error = None;
        attempt.updated_at = now;
        save_attempt(conn, attempt)?;
        let org_slug = attempt
            .org_slug
            .clone()
            .unwrap_or_else(|| attempt.bot_slug.clone());
        let template = if use_default_template {
            None
        } else {
            attempt.template.clone()
        };
        match crate::integration::create_bot_bucket_resumable(
            &service.config,
            &org_slug,
            &attempt.bot_slug,
            &attempt.bot_name,
            template.as_deref(),
        ) {
            Ok(()) => {
                finish_stage(conn, attempt.id, STAGE_BOT_FILES, StageStatus::Done, None, now)?;
            }
            Err(error) => {
                let code = error.safe_code();
                finish_stage(
                    conn,
                    attempt.id,
                    STAGE_BOT_FILES,
                    StageStatus::Failed,
                    Some(code),
                    now,
                )?;
                let next_status = if error.is_missing_template() {
                    SignupStatus::NeedsTemplateChoice
                } else {
                    SignupStatus::Failed
                };
                attempt.status = next_status.as_str().to_string();
                attempt.setup_stage = SetupStage::BotFiles.as_str().to_string();
                attempt.first_bot_ready = false;
                attempt.last_safe_error = Some(code.to_string());
                attempt.updated_at = now;
                save_attempt(conn, attempt)?;
                return Ok(());
            }
        }
    }

    let route_status = stage_status(conn, attempt.id, STAGE_ROUTE)?;
    if !matches!(route_status, Some(StageStatus::Done | StageStatus::Skipped)) {
        start_stage(conn, attempt.id, STAGE_ROUTE, now)?;
        attempt.status = SignupStatus::Provisioning.as_str().to_string();
        attempt.setup_stage = SetupStage::Route.as_str().to_string();
        attempt.first_bot_ready = false;
        attempt.last_safe_error = None;
        attempt.updated_at = now;
        save_attempt(conn, attempt)?;
        match ensure_route(conn, attempt, now) {
            Ok(()) => {
                finish_stage(conn, attempt.id, STAGE_ROUTE, StageStatus::Done, None, now)?;
            }
            Err(code) => {
                finish_stage(
                    conn,
                    attempt.id,
                    STAGE_ROUTE,
                    StageStatus::Failed,
                    Some(code),
                    now,
                )?;
                attempt.status = SignupStatus::Failed.as_str().to_string();
                attempt.setup_stage = SetupStage::Route.as_str().to_string();
                attempt.first_bot_ready = false;
                attempt.last_safe_error = Some(code.to_string());
                attempt.updated_at = now;
                save_attempt(conn, attempt)?;
                return Ok(());
            }
        }
    }

    attempt.status = SignupStatus::Ready.as_str().to_string();
    attempt.setup_stage = SetupStage::Complete.as_str().to_string();
    attempt.first_bot_ready = true;
    attempt.ready_at = Some(now);
    attempt.completed_at = Some(now);
    attempt.last_safe_error = None;
    attempt.updated_at = now;
    release_reservation(conn, attempt.id, now)?;
    save_attempt(conn, attempt)?;
    Ok(())
}

pub(crate) struct LoginResume {
    pub public: PublicSignupStatus,
    pub resume_token: String,
    pub resume_ttl_seconds: i64,
    pub pending: bool,
}

/// Reconciles a verified login with the same browser-bound attempt, even when
/// verification happened on another device. The raw resume token is returned
/// only so the login response can place it in an HttpOnly cookie.
pub(crate) fn reconcile_login_attempt(
    conn: &mut PgConnection,
    service: &SaasService,
    email: &str,
    directory_user_id: Option<&str>,
) -> Result<Option<LoginResume>, String> {
    let Some(mut attempt) = load_attempt_by_email(conn, email)? else {
        return Ok(None);
    };
    let now = Utc::now();
    let current = effective_status(attempt.parsed_status(), attempt.completed_at, attempt.expires_at, now);
    if matches!(current, SignupStatus::Cancelled | SignupStatus::Expired) {
        return Ok(None);
    }
    attempt.verification_state = VerificationState::Verified.as_str().to_string();
    if attempt.directory_user_id.is_none() {
        attempt.directory_user_id = directory_user_id.map(str::to_string);
    }
    if attempt.verified_at.is_none() {
        attempt.verified_at = Some(now);
    }
    if matches!(
        attempt.parsed_status(),
        SignupStatus::AwaitingVerification | SignupStatus::Failed
    ) {
        if !matches!(
            stage_status(conn, attempt.id, STAGE_DIRECTORY)?,
            Some(StageStatus::Done | StageStatus::Skipped)
        ) {
            finish_stage(conn, attempt.id, STAGE_DIRECTORY, StageStatus::Done, None, now)?;
        }
        attempt.status = SignupStatus::VerifiedSetupPending.as_str().to_string();
        attempt.setup_stage = SetupStage::Directory.as_str().to_string();
        attempt.last_safe_error = None;
    }
    let raw_token = new_resume_token();
    attempt.resume_token_hash = hash_resume_token(&raw_token);
    attempt.expires_at = now + Duration::seconds(SIGNUP_ATTEMPT_TTL_SECONDS);
    attempt.updated_at = now;
    save_attempt(conn, &attempt)?;
    if matches!(
        attempt.parsed_status(),
        SignupStatus::VerifiedSetupPending | SignupStatus::Provisioning
    ) {
        advance_verified_attempt(service, conn, &mut attempt, false)?;
    }
    let public = build_public_status(&attempt.snapshot(), Utc::now());
    let pending = public.state != SignupStatus::Ready;
    Ok(Some(LoginResume {
        public,
        resume_token: raw_token,
        resume_ttl_seconds: SIGNUP_ATTEMPT_TTL_SECONDS,
        pending,
    }))
}
