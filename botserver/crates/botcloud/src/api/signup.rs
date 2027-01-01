#[path = "signup_name.rs"]
mod signup_name;
#[path = "signup_support.rs"]
mod signup_support;

use signup_support::{
    bad_request, client_idempotency_key, rate_limited_signup, safe_internal,
    spawn_vibe_bootstrap,
};

use super::login::{body_token_allowed, session_cookie_header};
use super::signup_resume::{
    error_response_with_public, handle_signup_resend, handle_signup_retry,
    handle_signup_start_over, handle_signup_status, json_response, mint_ready_session_token,
    public_response_body, resume_cookie_header, resume_token_from_headers, signup_response_body,
};
use super::*;
use crate::resume::{
    active_plan_accounts, advance_verified_attempt, bot_host, create_or_resume_attempt,
    derive_idempotency_key, effective_status, email_domain, expire_attempt_cleanup_aware,
    finish_stage, hash_resume_token, insert_stage, is_disposable_email, load_attempt_by_email,
    load_attempt_by_id, new_resume_token, new_support_reference, normalize_address_label,
    normalize_choice_label, normalize_plan, normalize_template, provision_directory_identity,
    request_fingerprint, save_attempt, signup_domain_attempt_count,
    signup_identity_attempt_count, start_stage, CreateAttemptInput, CreateAttemptOutcome,
    DirectoryStageOutcome, SignupSelection, SignupStatus, StageStatus, VerificationState,
    SIGNUP_DOMAIN_ATTEMPTS_PER_DAY, SIGNUP_IDENTITY_ATTEMPTS_PER_DAY, STAGE_DIRECTORY,
};
use chrono::Utc;
use serde_json::json;
/// #2811 — only the IdP's verified-email echo for this exact address may mark
/// a signup verified; a client-supplied flag or a missing echo never does.
pub(crate) fn signup_email_verified(idp_verified_email: Option<&str>, signup_email: &str) -> bool {
    match idp_verified_email {
        Some(verified) => verified.trim().eq_ignore_ascii_case(signup_email.trim()),
        None => false,
    }
}
/// Creates or resumes a signup attempt, runs verification and advances setup.
async fn handle_signup_create(
    service: Arc<SaasService>,
    headers: HeaderMap,
    body: SignupBody,
) -> Result<Response, (StatusCode, String)> {
    let Some(email) = body
        .email
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .and_then(normalize_login_email)
    else {
        return Err(bad_request("invalid_email", "A valid email address is required."));
    };
    let Some(display_name) = body
        .name
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string)
    else {
        return Err(bad_request("invalid_name", "Your name is required."));
    };
    let bot_name = signup_name::derive(body.bot_name.as_deref(), &email)
        .map_err(signup_name::invalid_name_response)?;
    let raw_password = body.password.as_deref().filter(|p| !p.trim().is_empty());
    if let Some(password) = raw_password {
        if let Some(violation) = password_policy_violation(password.trim()) {
            return Err(bad_request("invalid_password", &violation));
        }
    }
    let chosen_plan = normalize_plan(body.plan.as_deref());
    // #4650 — a Standard (Shared) trial is never minted from an unauthenticated
    // public signup request. Trials start from a single-use voucher or a paid
    // checkout; signup itself creates Free accounts or a Private Cloud quote.
    if chosen_plan == "shared" {
        return Err((
            StatusCode::PAYMENT_REQUIRED,
            json!({
                "error": "trial_requires_checkout",
                "message": "Standard trials require a trial voucher or paid checkout. Create a Free account and upgrade, or redeem a voucher."
            })
            .to_string(),
        ));
    }
    if is_disposable_email(&email) {
        return Err(bad_request(
            "disposable_email",
            "Use a permanent email address to create an account.",
        ));
    }
    let now = Utc::now();
    let mut conn = service
        .pool()
        .get()
        .map_err(|e| safe_internal("signup pool", format!("DB pool: {e}")))?;
    let storefront_selection = crate::domains::storefront_context::selection_from_headers_for_signup(
        &mut conn,
        &service,
        &headers,
        body.provider.as_deref(),
        body.offer.as_deref(),
        now,
    )
    .map_err(crate::domains::storefront_context::error_response)?;
    let active_existing = load_attempt_by_email(&mut conn, &email)
        .map_err(|e| safe_internal("signup existing lookup", e))?
        .is_some_and(|row| {
            effective_status(row.parsed_status(), row.completed_at, row.expires_at, now)
                != SignupStatus::Expired
        });
    if !active_existing {
        let since = now - chrono::Duration::hours(24);
        let identity_attempts = signup_identity_attempt_count(&mut conn, &email, since)
            .map_err(|e| safe_internal("signup identity attempts", e))?;
        if identity_attempts >= SIGNUP_IDENTITY_ATTEMPTS_PER_DAY {
            return Err(rate_limited_signup(
                "Too many signup attempts for this email address. Please try again later.",
            ));
        }
        if let Some(domain) = email_domain(&email) {
            let domain_attempts = signup_domain_attempt_count(&mut conn, &domain, since)
                .map_err(|e| safe_internal("signup domain attempts", e))?;
            if domain_attempts >= SIGNUP_DOMAIN_ATTEMPTS_PER_DAY {
                return Err(rate_limited_signup(
                    "Too many signup attempts for this email domain. Please try again later.",
                ));
            }
        }
    }
    if chosen_plan == "free"
        && std::env::var("SAAS_DISABLE_CAPACITY_CHECK").as_deref() != Ok("1")
    {
        let (free_accounts, shared_accounts) = active_plan_accounts(&mut conn)
            .map_err(|e| safe_internal("signup capacity counts", e))?;
        let capacity = botbilling::server_capacity::calculate_server_capacity(
            &botbilling::server_capacity::ServerCapacityConfig::default(),
            free_accounts,
            shared_accounts,
        );
        if !capacity.new_signups_allowed {
            let cpu_pct = capacity.cpu_usage_pct;
            let ram_pct = if capacity.ram_total_gb > 0.0 {
                capacity.ram_used_gb / capacity.ram_total_gb * 100.0
            } else {
                0.0
            };
            let disk_pct = if capacity.disk_total_gb > 0.0 {
                capacity.disk_used_gb / capacity.disk_total_gb * 100.0
            } else {
                0.0
            };
            tracing::warn!(
                "signup blocked: server at capacity (cpu={cpu_pct:.1}% ram={ram_pct:.1}% disk={disk_pct:.1}%) plan={chosen_plan}"
            );
            return Err((StatusCode::SERVICE_UNAVAILABLE, json!({
                "error": "server_at_capacity",
                "message": format!("{chosen_plan} plan temporarily unavailable (cpu {cpu_pct:.0}%, memory {ram_pct:.0}%, disk {disk_pct:.0}%). Please try again later."),
                "capacity_health": capacity.capacity_health,
                "retry_after_seconds": 300
            }).to_string()));
        }
    }
    let product_config = botbilling::default_product_config();
    if !product_config.plans.contains_key(&chosen_plan) {
        return Err(bad_request("invalid_plan", "Invalid plan"));
    }
    let template = normalize_template(body.template.as_deref())
        .map_err(|code| bad_request(code, "The selected template path is invalid."))?;
    let provider = storefront_selection
        .as_ref()
        .map(|selection| selection.provider_handle.clone())
        .or_else(|| normalize_choice_label(body.provider.as_deref()));
    let offer = storefront_selection
        .as_ref()
        .and_then(|selection| selection.offer_handle.clone())
        .or_else(|| normalize_choice_label(body.offer.as_deref()));
    let provider_slug = normalize_choice_label(body.provider_slug.as_deref())
        .or_else(|| provider.clone());
    let bot_slug = normalize_address_label(&bot_name)
        .map_err(|_| bad_request("invalid_bot_address", "Choose a valid, non-reserved bot name."))?;
    let platform = crate::domains::platform_domain();
    let host = bot_host(&bot_slug, &platform)
        .map_err(|_| safe_internal("signup platform domain", "platform domain is invalid".to_string()))?;
    let selection = SignupSelection {
        email: email.clone(),
        display_name: display_name.clone(),
        bot_name: bot_name.clone(),
        bot_slug: bot_slug.clone(),
        bot_host: host.clone(),
        plan: chosen_plan.clone(),
        template: template.clone(),
        provider: provider.clone(),
        offer: offer.clone(),
        provider_slug: provider_slug.clone(),
    };
    let fingerprint = request_fingerprint(&selection);
    let idempotency_key = derive_idempotency_key(
        client_idempotency_key(&headers, &body).as_deref(),
        &fingerprint,
    );
    let resume_token = new_resume_token();
    let mut request_summary = json!({
        "plan": &chosen_plan,
        "provider": &provider,
        "offer": &offer,
        "provider_slug": &provider_slug,
        "template": &template,
        "bot_name": &bot_name,
        "bot_address": &host,
        "locale": &body.locale,
        "quote_only": chosen_plan == "private-cloud",
        "submitted_at": now.to_rfc3339(),
    });
    if let Some(selection) = storefront_selection.as_ref() {
        if let Some(object) = request_summary.as_object_mut() {
            object.insert(
                "storefront_selection_id".to_string(),
                json!(selection.id),
            );
        }
    }
    let input = CreateAttemptInput {
        idempotency_key,
        resume_token_hash: hash_resume_token(&resume_token),
        request_fingerprint: fingerprint,
        email,
        display_name,
        bot_name,
        bot_slug,
        bot_host: host,
        provider,
        offer,
        provider_slug,
        plan: chosen_plan,
        template,
        locale: body.locale.clone(),
        request_summary,
        support_reference: new_support_reference(),
    };
    let provided_resume = resume_token_from_headers(&headers);
    let outcome = create_or_resume_attempt(&mut conn, input, now)
        .map_err(|error| {
            if let Some(message) = error.strip_prefix("signup_seller: ") {
                (
                    StatusCode::CONFLICT,
                    json!({"error": "provider_unavailable", "message": message}).to_string(),
                )
            } else {
                safe_internal("signup attempt", error)
            }
        })?;
    let (mut attempt, created, authorized, existing_cookie) = match outcome {
        CreateAttemptOutcome::Created(row) => (row, true, true, Some(resume_token)),
        CreateAttemptOutcome::Existing(row) => {
            let valid_cookie = provided_resume.as_ref().is_some_and(|token| {
                hash_resume_token(token) == row.resume_token_hash
            });
            let cookie = if valid_cookie {
                provided_resume.clone()
            } else {
                None
            };
            (row, false, valid_cookie, cookie)
        }
        CreateAttemptOutcome::ReviewRequired => {
            return Err((
                StatusCode::CONFLICT,
                json!({
                    "error": "signup_review_required",
                    "message": "An account for this email already has signup in progress with different details. Start over or sign in to review it."
                })
                .to_string(),
            ));
        }
        CreateAttemptOutcome::AddressUnavailable => {
            return Err((
                StatusCode::CONFLICT,
                json!({
                    "error": "bot_address_unavailable",
                    "message": "That bot address is already reserved or in use. Choose a different bot name."
                })
                .to_string(),
            ));
        }
    };
    let cookie_token = existing_cookie.clone();
    let mut cookies = Vec::new();
    if let Some(token) = cookie_token.as_deref() {
        let ttl = (attempt.expires_at - Utc::now()).num_seconds().max(1);
        if let Some(cookie) = resume_cookie_header(token, ttl, &headers) {
            cookies.push(cookie);
        }
    }

    let current = effective_status(attempt.parsed_status(), attempt.completed_at, attempt.expires_at, now);
    if current == SignupStatus::Expired && attempt.parsed_status() != SignupStatus::Expired {
        expire_attempt_cleanup_aware(&mut conn, &mut attempt, "signup_expired", now)
            .map_err(|e| safe_internal("signup expiry", e))?;
    }

    let directory_done = matches!(
        crate::resume::stage_status(&mut conn, attempt.id, STAGE_DIRECTORY)
            .map_err(|e| safe_internal("signup stage lookup", e))?,
        Some(StageStatus::Done | StageStatus::Skipped)
    );
    let directory_user_unknown = !directory_done
        && attempt.directory_user_id.is_none()
        && attempt.parsed_verification() != VerificationState::Verified;
    let run_directory = created
        || (authorized && !directory_done)
        || (directory_user_unknown
            && matches!(
                attempt.parsed_status(),
                SignupStatus::AwaitingVerification
                    | SignupStatus::Failed
                    | SignupStatus::Provisioning
            ));
    let mut directory_failed: Option<&'static str> = None;
    if run_directory && attempt.parsed_verification() != VerificationState::Verified {
        insert_stage(
            &mut conn,
            attempt.id,
            STAGE_DIRECTORY,
            StageStatus::Pending,
            Utc::now(),
        )
        .map_err(|e| safe_internal("signup directory stage", e))?;
        start_stage(&mut conn, attempt.id, STAGE_DIRECTORY, Utc::now())
            .map_err(|e| safe_internal("signup directory stage start", e))?;
        attempt.updated_at = Utc::now();
        save_attempt(&mut conn, &attempt).map_err(|e| safe_internal("signup directory save", e))?;
        drop(conn);
        let outcome = provision_directory_identity(&service, &attempt, raw_password).await;
        conn = service
            .pool()
            .get()
            .map_err(|e| safe_internal("signup pool", format!("DB pool: {e}")))?;
        attempt = load_attempt_by_id(&mut conn, attempt.id)
            .map_err(|e| safe_internal("signup reload", e))?
            .ok_or_else(|| safe_internal("signup reload", "attempt disappeared".to_string()))?;
        let stage_now = Utc::now();
        match outcome {
            DirectoryStageOutcome::Provisioned { user_id, verified } => {
                attempt.directory_user_id = Some(user_id);
                finish_stage(&mut conn, attempt.id, STAGE_DIRECTORY, StageStatus::Done, None, stage_now)
                    .map_err(|e| safe_internal("signup directory finish", e))?;
                if verified {
                    attempt.verification_state = VerificationState::Verified.as_str().to_string();
                    attempt.verified_at = Some(stage_now);
                    attempt.status = SignupStatus::VerifiedSetupPending.as_str().to_string();
                    attempt.setup_stage = crate::resume::SetupStage::Directory.as_str().to_string();
                    attempt.last_safe_error = None;
                } else {
                    attempt.notification_count = attempt.notification_count.max(1);
                    attempt.last_notification_at = Some(stage_now);
                    attempt.resend_window_started_at = Some(stage_now);
                    attempt.resend_count_in_window = attempt.resend_count_in_window.max(1);
                    attempt.status = SignupStatus::AwaitingVerification.as_str().to_string();
                    attempt.setup_stage = crate::resume::SetupStage::Directory.as_str().to_string();
                }
                attempt.updated_at = stage_now;
                save_attempt(&mut conn, &attempt).map_err(|e| safe_internal("signup directory save", e))?;
                if verified {
                    advance_verified_attempt(&service, &mut conn, &mut attempt, false)
                        .map_err(|e| safe_internal("signup advance", e))?;
                }
            }
            DirectoryStageOutcome::Skipped => {
                finish_stage(&mut conn, attempt.id, STAGE_DIRECTORY, StageStatus::Skipped, None, stage_now)
                    .map_err(|e| safe_internal("signup directory skip", e))?;
                attempt.status = SignupStatus::AwaitingVerification.as_str().to_string();
                attempt.setup_stage = crate::resume::SetupStage::Directory.as_str().to_string();
                attempt.updated_at = stage_now;
                save_attempt(&mut conn, &attempt).map_err(|e| safe_internal("signup directory save", e))?;
            }
            DirectoryStageOutcome::Failed { code, verification } => {
                finish_stage(&mut conn, attempt.id, STAGE_DIRECTORY, StageStatus::Failed, Some(code), stage_now)
                    .map_err(|e| safe_internal("signup directory fail", e))?;
                attempt.verification_state = verification.as_str().to_string();
                attempt.status = SignupStatus::Failed.as_str().to_string();
                attempt.setup_stage = crate::resume::SetupStage::Directory.as_str().to_string();
                attempt.last_safe_error = Some(code.to_string());
                attempt.updated_at = stage_now;
                save_attempt(&mut conn, &attempt).map_err(|e| safe_internal("signup directory save", e))?;
                directory_failed = Some(code);
            }
        }
    } else if authorized
        && attempt.parsed_verification() == VerificationState::Verified
        && matches!(
            attempt.parsed_status(),
            SignupStatus::VerifiedSetupPending | SignupStatus::Provisioning | SignupStatus::Failed
        )
    {
        attempt.updated_at = Utc::now();
        advance_verified_attempt(&service, &mut conn, &mut attempt, false)
            .map_err(|e| safe_internal("signup advance", e))?;
    }

    if created && directory_failed.is_none() {
        notifier::notify_welcome(
            &notifier::EmailVars::new(
                &attempt.display_name,
                &attempt.email,
                &attempt.plan,
                0.0,
                "USD",
            )
            .with_locale(notifier::recipient_locale(attempt.locale.as_deref())),
        );
    }
    let host_for_cookie = botsecurity_auth::sso_cookie::request_host(&headers);
    if let Some(code) = directory_failed {
        return Ok(error_response_with_public(
            &attempt,
            Utc::now(),
            StatusCode::BAD_GATEWAY,
            code,
            "The account identity could not be provisioned. Retry or sign in to resume.",
            code != "identity_reauthentication_required",
            cookies,
        ));
    }
    let mut body = if authorized {
        signup_response_body(&attempt, Utc::now())
    } else {
        public_response_body(&attempt, Utc::now())
    };
    if authorized && attempt.parsed_status() == SignupStatus::Ready && attempt.first_bot_ready {
        if let Some(token) = mint_ready_session_token(&service, &mut conn, &attempt)
            .await
            .map_err(|e| safe_internal("signup session mint", e))?
        {
            if let Some(cookie) = session_cookie_header(&token, host_for_cookie.as_deref()) {
                cookies.push(cookie);
            }
            if body_token_allowed(host_for_cookie.as_deref()) {
                if let Some(map) = body.as_object_mut() {
                    map.insert("token".to_string(), json!(token));
                }
            }
        }
        spawn_vibe_bootstrap(&attempt);
    }
    Ok(json_response(StatusCode::OK, body, cookies))
}

/// `POST /api/cloud/auth/signup` — starts or resumes a signup attempt.
/// The action field keeps all resume operations on the public auth route so
/// the existing CSRF/origin allow-list applies unchanged (#4230).
pub(crate) async fn handle_signup(
    State(service): State<Arc<SaasService>>,
    headers: HeaderMap,
    Json(body): Json<SignupBody>,
) -> Result<Response, (StatusCode, String)> {
    let action = body.action.as_deref().unwrap_or("create").trim().to_string();
    match action.as_str() {
        "" | "create" => handle_signup_create(service, headers, body).await,
        "status" => handle_signup_status(State(service), headers).await,
        "retry" => handle_signup_retry(State(service), headers, &body).await,
        "resend" => handle_signup_resend(State(service), headers).await,
        "start_over" => handle_signup_start_over(State(service), headers).await,
        other => Err(bad_request("invalid_action", &format!("Unknown signup action '{other}'."))),
    }
}

#[cfg(test)]
#[path = "signup_tests.rs"]
mod signup_tests;
