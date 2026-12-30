use super::support::{exists, forbid_text, read, require_match, require_text};

const JS_PATH: &str = "botui/ui/login/js/signup-resume.js";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct PollBudget {
    allowed: bool,
    remaining: i32,
    paused: bool,
}

fn poll_budget(refresh_count: i32) -> PollBudget {
    let remaining = (120 - refresh_count.max(0)).max(0);
    PollBudget {
        allowed: remaining > 0,
        remaining,
        paused: remaining == 0,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ResendDecision {
    Allowed,
    Cooldown(i64),
    WindowExhausted(i64),
}

fn resend_decision(
    now: i64,
    last_notification_at: Option<i64>,
    resend_window_started_at: Option<i64>,
    resend_count_in_window: i32,
) -> ResendDecision {
    if let Some(last) = last_notification_at {
        let elapsed = (now - last).max(0);
        if elapsed < 60 {
            return ResendDecision::Cooldown(60 - elapsed);
        }
    }
    if let Some(start) = resend_window_started_at {
        let elapsed = (now - start).max(0);
        if elapsed < 3600 && resend_count_in_window >= 5 {
            let remaining = (start + 3600 - now).clamp(1, 3600);
            return ResendDecision::WindowExhausted(remaining);
        }
    }
    ResendDecision::Allowed
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SignupStatus {
    AwaitingVerification,
    VerifiedSetupPending,
    Provisioning,
    Ready,
    QuoteRequested,
    NeedsTemplateChoice,
    Failed,
    Expired,
    Cancelled,
}

impl SignupStatus {
    fn as_str(self) -> &'static str {
        match self {
            Self::AwaitingVerification => "awaiting_verification",
            Self::VerifiedSetupPending => "verified_setup_pending",
            Self::Provisioning => "provisioning",
            Self::Ready => "ready",
            Self::QuoteRequested => "quote_requested",
            Self::NeedsTemplateChoice => "needs_template_choice",
            Self::Failed => "failed",
            Self::Expired => "expired",
            Self::Cancelled => "cancelled",
        }
    }
    fn is_terminal(self) -> bool {
        matches!(
            self,
            Self::Ready
                | Self::QuoteRequested
                | Self::NeedsTemplateChoice
                | Self::Failed
                | Self::Expired
                | Self::Cancelled
        )
    }
    fn setup_pending(self) -> bool {
        matches!(
            self,
            Self::VerifiedSetupPending
                | Self::Provisioning
                | Self::NeedsTemplateChoice
                | Self::Failed
        )
    }
    fn next_action(self) -> &'static str {
        match self {
            Self::AwaitingVerification => "verify_email",
            Self::VerifiedSetupPending | Self::Provisioning => "wait_for_setup",
            Self::Ready => "open_home",
            Self::QuoteRequested => "view_quote_request",
            Self::NeedsTemplateChoice => "choose_template",
            Self::Failed => "retry_setup",
            Self::Expired => "start_over",
            Self::Cancelled => "sign_up_again",
        }
    }
    fn can_start_over(self) -> bool {
        matches!(
            self,
            Self::AwaitingVerification
                | Self::Failed
                | Self::NeedsTemplateChoice
                | Self::Expired
        )
    }
}


#[test]
fn issue_4230_resend_and_poll_budget_rules() {
let budget = poll_budget(0);
assert!(budget.allowed && !budget.paused);
assert_eq!(budget.remaining, 120);
let paused = poll_budget(120);
assert!(!paused.allowed && paused.paused);
assert_eq!(paused.remaining, 0);
let now = 10_000;
assert_eq!(resend_decision(now, Some(now - 10), None, 0), ResendDecision::Cooldown(50));
assert_eq!(
    resend_decision(now, Some(now - 120), Some(now - 60), 5),
    ResendDecision::WindowExhausted(3540)
);
assert_eq!(
    resend_decision(now, Some(now - 120), Some(now - 60), 1),
    ResendDecision::Allowed
);
assert_eq!(
    resend_decision(now, None, Some(now + 7200), 5),
    ResendDecision::WindowExhausted(3600)
);
}

#[test]
fn issue_4230_server_resume_rules_and_security_contracts() {
    assert!(exists(JS_PATH), "signup-resume module exists");
    let model = read("botserver/crates/botcloud/src/resume/model.rs");
    let rules = read("botserver/crates/botcloud/src/resume/rules.rs");
    let api = read("botserver/crates/botcloud/src/api/signup_resume.rs");
    let cookie = read("botserver/crates/botcloud/src/api/login_cookie.rs");
    let migration = read("botserver/migrations/6.9.71-signup-resume/up.sql");

    for line in [
        "pub const SIGNUP_RESUME_COOKIE: &str = \"gb-signup-resume\";",
        "pub const SIGNUP_RESUME_PATH: &str = \"/api/cloud/auth/signup\";",
        "pub const SIGNUP_ATTEMPT_TTL_SECONDS: i64 = 86_400;",
        "pub const RESEND_COOLDOWN_SECONDS: i64 = 60;",
        "pub const RESEND_WINDOW_SECONDS: i64 = 3_600;",
        "pub const RESEND_MAX_PER_WINDOW: i32 = 5;",
        "pub const MAX_STATUS_POLLS: i32 = 120;",
        "pub const STATUS_REFRESH_AFTER_SECONDS: i64 = 5;",
    ] {
        require_text(&model, line, "resume model constant");
    }
    for variant in [
        "AwaitingVerification",
        "VerifiedSetupPending",
        "Provisioning",
        "Ready",
        "QuoteRequested",
        "NeedsTemplateChoice",
        "Failed",
        "Expired",
        "Cancelled",
    ] {
        require_text(&model, variant, "signup status variant");
    }

    require_text(&rules, "pub fn build_public_status", "public status builder");
    require_text(&rules, "let quote_only = snapshot.plan.as_str() == \"private-cloud\";", "quote-only flag");
    require_text(&rules, "verification_required: state == SignupStatus::AwaitingVerification", "verification required rule");
    require_text(&rules, "private_cloud_request: quote_only.then(|| snapshot.request_summary.clone())", "quote summary gated");
    require_text(&rules, "first_bot_id: if state == SignupStatus::Ready", "first bot id gated");
    require_text(&rules, "pub fn resend_decision", "resend decision rule");
    require_text(&rules, "pub fn poll_budget", "poll budget rule");
    require_text(&rules, "pub const fn can_start_over_status", "start-over rule");
    require_text(&rules, "pub enum ReservationAction", "reservation action");
    for action in ["\"verify_email\"", "\"wait_for_setup\"", "\"open_home\"", "\"view_quote_request\"", "\"choose_template\"", "\"retry_setup\"", "\"start_over\"", "\"sign_up_again\""] {
        require_text(&rules, action, "next_action mapping");
    }
    for (state, expected) in [
        (SignupStatus::AwaitingVerification, "awaiting_verification"),
        (SignupStatus::VerifiedSetupPending, "verified_setup_pending"),
        (SignupStatus::Provisioning, "provisioning"),
        (SignupStatus::Ready, "ready"),
        (SignupStatus::QuoteRequested, "quote_requested"),
        (SignupStatus::NeedsTemplateChoice, "needs_template_choice"),
        (SignupStatus::Failed, "failed"),
        (SignupStatus::Expired, "expired"),
        (SignupStatus::Cancelled, "cancelled"),
    ] {
        assert_eq!(state.as_str(), expected);
        require_text(&model, &format!("\"{expected}\""), "server state string");
    }
    assert!(SignupStatus::Ready.is_terminal());
    assert!(SignupStatus::Failed.is_terminal());
    assert!(!SignupStatus::Provisioning.is_terminal());
    assert!(SignupStatus::Provisioning.setup_pending());
    assert!(!SignupStatus::AwaitingVerification.setup_pending());
    assert!(SignupStatus::AwaitingVerification.can_start_over());
    assert!(SignupStatus::Failed.can_start_over());
    assert!(!SignupStatus::Provisioning.can_start_over());
    assert!(!SignupStatus::Ready.can_start_over());
    assert_eq!(SignupStatus::Ready.next_action(), "open_home");
    assert_eq!(SignupStatus::Failed.next_action(), "retry_setup");

    for needle in [
        "resume_token_from_headers",
        "resume_cookie_header",
        "authorized_attempt",
        "hash_resume_token",
        "mint_ready_session_token",
        "attempt.parsed_status() != SignupStatus::Ready",
        "attempt.first_bot_ready",
        "handle_signup_retry",
        "handle_signup_resend",
        "handle_signup_start_over",
        "claim_resend_slot",
        "directory_identity_owned",
        "\"signup_session_required\"",
        "\"verification_required\"",
        "\"verification_delivery_unavailable\"",
        "\"resend_rate_limited\"",
        "\"signin_required\"",
        "\"setup_in_progress\"",
        "retry_after_seconds",
        "header::RETRY_AFTER",
        "map.insert(\"cancelled\".to_string(), json!(true));",
    ] {
        require_text(&api, needle, "signup resume API contract");
    }
    require_match(&api, r#"json!\(\{"error": "signup_session_required""#, "unauthorized response code");
    require_text(
        &cookie,
        "{SIGNUP_RESUME_COOKIE}={token}; Path={SIGNUP_RESUME_PATH}; Max-Age={max_age_secs}; HttpOnly; Secure; SameSite=Lax",
        "HttpOnly resume cookie header",
    );
    require_text(&cookie, "fn signup_resume_cookie_is_httponly_path_scoped_and_never_in_a_body", "cookie regression test");

    require_text(&migration, "directory_identity_owned BOOLEAN NOT NULL DEFAULT FALSE", "ownership column");
    forbid_text(&migration, "idempotency_key TEXT NOT NULL UNIQUE", "cancelled/expired ids can be reused");
    require_text(&migration, "WHERE status NOT IN ('cancelled', 'expired')", "active attempt index");
    require_text(&migration, "idx_signup_attempts_active_idempotency", "active idempotency index");
}

#[test]
fn issue_4649_deferred_allocation_and_provisional_cleanup_contracts() {
    let migration = read("botserver/migrations/6.10.16-signup-provisional-cleanup/up.sql");
    let allocation = read("botserver/crates/botcloud/src/resume/allocation.rs");
    let store_create = read("botserver/crates/botcloud/src/resume/store_create.rs");
    let store = read("botserver/crates/botcloud/src/resume/store.rs");
    let cleanup = read("botserver/crates/botcloud/src/resume/cleanup.rs");
    let cleanup_sql = read("botserver/crates/botcloud/src/resume/cleanup_sql.rs");
    let provision = read("botserver/crates/botcloud/src/resume/provision.rs");
    let signup = read("botserver/crates/botcloud/src/api/signup.rs");
    let signup_resume = read("botserver/crates/botcloud/src/api/signup_resume.rs");
    let directory = read("botserver/crates/botcloud/src/resume/directory.rs");
    let background = read("botserver/src/main_module/background.rs");

    for needle in [
        "allocation_started_at TIMESTAMPTZ",
        "cleanup_state TEXT NOT NULL DEFAULT 'none'",
        "cleanup_attempted_at TIMESTAMPTZ",
        "cleanup_error TEXT",
        "idx_signup_attempts_cleanup",
        "signup_provisional_cleanup_audit",
        "resource_type TEXT NOT NULL",
    ] {
        require_text(&migration, needle, "signup cleanup migration");
    }

    for needle in [
        "pub(crate) fn ensure_allocation",
        "pub(crate) fn active_plan_accounts",
        "pub(crate) fn signup_identity_attempt_count",
        "pub(crate) fn signup_domain_attempt_count",
        "create_organization_inner",
        "create_branch_inner",
        "create_bot_inner",
        "create_xrm_contact_inner",
        "create_free_subscription_inner",
        "create_cloud_workspace_inner",
        "bind_signup_customer_inner",
        "trial subscription requires a verified voucher or paid checkout",
        "cleanup_state = 'none', cleanup_error = NULL",
    ] {
        require_text(&allocation, needle, "deferred allocation");
    }

    require_text(&store_create, "reserve_address", "attempt creation reserves only the address");
    require_text(&store_create, "cleanup_provisional_resources_in_tx", "expired attempts are cleaned before reuse");
    for forbidden in [
        "create_organization_inner",
        "create_branch_inner",
        "create_bot_inner",
        "create_xrm_contact_inner",
        "create_free_subscription_inner",
        "create_cloud_workspace_inner",
        "bind_signup_customer_inner",
        "is_free_plan",
        "is_custom_plan",
        "trial_days",
    ] {
        forbid_text(&store_create, forbidden, "pre-verification allocation removed");
    }
    require_text(&store, "allocation_started_at, cleanup_state, cleanup_attempted_at, cleanup_error", "attempt cleanup columns");
    require_text(&store, "tenant_id = COALESCE($7, tenant_id)", "save preserves allocated owners");

    for needle in [
        "pub struct SweepSummary",
        "pub fn sweep_provisional_cleanup",
        "verification_state <> 'verified'",
        "cleanup_state IN ('none', 'failed')",
        "cleanup_state = 'failed'",
        "pub(crate) fn expire_attempt_cleanup_aware",
        "pub(crate) fn cleanup_provisional_resources_in_tx",
        "SAVEPOINT signup_cleanup",
    ] {
        require_text(&cleanup, needle, "provisional cleanup sweep");
    }
    for table in [
        "saas_commercial_record_links",
        "saas_customer_service_bindings",
        "saas_customer_accounts",
        "bot_shared_memory",
        "workflow_executions",
        "billing_invoice_items",
        "billing_invoices",
        "billing_recurring",
        "cloud_workspaces",
        "xrm_contacts",
        "DELETE FROM bots",
        "DELETE FROM branches",
        "DELETE FROM organizations",
        "signup_provisional_cleanup_audit",
    ] {
        require_text(&cleanup_sql, table, "FK-safe cleanup deletion");
    }
    let position = |needle: &str| cleanup_sql.find(needle).unwrap_or(usize::MAX);
    assert!(position("DELETE FROM saas_customer_accounts") < position("DELETE FROM organizations"));
    assert!(position("DELETE FROM saas_commercial_record_links") < position("DELETE FROM organizations"));
    assert!(position("DELETE FROM bot_shared_memory") < position("DELETE FROM bots"));
    assert!(position("DELETE FROM workflow_executions") < position("DELETE FROM bots"));
    assert!(position("DELETE FROM bots") < position("DELETE FROM branches"));
    assert!(position("DELETE FROM branches") < position("DELETE FROM organizations"));

    for needle in [
        "ensure_allocation(conn, attempt, now)?;",
        "crate::api::provision_user_row",
        "expire_attempt_cleanup_aware",
    ] {
        require_text(&provision, needle, "post-verification allocation wiring");
    }

    for needle in [
        "is_disposable_email(&email)",
        "\"disposable_email\"",
        "signup_identity_attempt_count",
        "signup_domain_attempt_count",
        "active_plan_accounts",
        "SIGNUP_IDENTITY_ATTEMPTS_PER_DAY",
        "SIGNUP_DOMAIN_ATTEMPTS_PER_DAY",
        "rate_limited_signup",
        "insert_stage",
    ] {
        require_text(&signup, needle, "signup validation and capacity gate");
    }
    require_text(&signup_resume, "expire_attempt_cleanup_aware", "resume expiry cleanup");
    require_text(&signup_resume, "cleanup_provisional_resources_standalone", "start-over cleanup");
    require_text(&directory, "DIRECTORY_PROVISIONING_SLOTS", "bounded directory provisioning");
    require_text(&directory, "\"directory_busy\"", "directory queue backpressure");
    require_text(&background, "start_signup_cleanup_sweep", "periodic cleanup sweep registration");
    require_text(&background, "sweep_provisional_cleanup", "periodic cleanup sweep call");
}
