//! Offline Rust botcheck regression for #4386 — read-only banking consent
//! bound to the authorized workspace and selected accounts.
//!
//! Exercises the standard-library-only consent rules. Migration/botschema,
//! hosted flow, dispatch/job/handoff guards, UI and locale wiring live in
//! `issue_4386_banking_consent_wiring.rs`.

#[path = "../../../../../botserver/crates/botintegrations/src/banking_core.rs"]
mod banking_core;

use banking_core::{
    accounts_within_grant, action_allowed_for_feed, consent_event_metadata, is_banking_provider,
    is_read_only_action, is_read_only_scope, mask_account, required_read_scopes,
    validate_read_only_scopes, validate_required_scopes, AuthorizationContext, BankingConsent,
    BankingError, ConsentGrant, ConsentStatus, PendingAuthorization, WorkspaceBinding,
};

fn binding() -> WorkspaceBinding {
    WorkspaceBinding {
        org_id: "org-1".to_string(),
        branch_id: "branch-1".to_string(),
        bot_id: "bot-1".to_string(),
        owner_user_id: "owner-1".to_string(),
    }
}

fn grant(accounts: &[&str], scopes: &[&str]) -> ConsentGrant {
    ConsentGrant {
        institution_id: Some("inst-1".to_string()),
        institution_name: Some("Synthetic Bank".to_string()),
        accounts: accounts.iter().map(|value| (*value).to_string()).collect(),
        scopes: scopes.iter().map(|value| (*value).to_string()).collect(),
        expires_at: Some(2_000),
        item_id: None,
        connector_id: None,
        consent_id: None,
    }
}

#[test]
fn read_only_scopes_and_actions_fail_closed() {
    assert!(is_banking_provider("pluggy"));
    assert!(is_banking_provider("Wise"));
    assert!(!is_banking_provider("github"));
    assert!(is_read_only_scope("accounts.read"));
    assert!(is_read_only_scope("transactions.read"));
    assert!(is_read_only_scope("offline_access"));
    assert!(!is_read_only_scope("transfers:write"));
    assert!(!is_read_only_scope("payments.create"));
    assert!(!is_read_only_scope("pix.send"));
    assert!(validate_read_only_scopes(&["accounts.read".to_string()]).is_ok());
    assert!(matches!(
        validate_read_only_scopes(&["payments:write".to_string()]),
        Err(BankingError::ScopeNotReadOnly(_))
    ));
    assert_eq!(
        required_read_scopes("wise"),
        &["accounts.read", "statements.read"][..]
    );
    assert_eq!(
        required_read_scopes("truelayer"),
        &["accounts", "balance", "transactions"][..]
    );
    assert!(validate_required_scopes(
        "pluggy",
        &["accounts.read".to_string(), "transactions.read".to_string()]
    )
    .is_ok());
    assert!(matches!(
        validate_required_scopes("pluggy", &["accounts.read".to_string()]),
        Err(BankingError::MissingRequiredScope(_))
    ));
    assert!(is_read_only_action("accounts.list"));
    assert!(is_read_only_action("transactions.search"));
    assert!(!is_read_only_action("payments.create"));
    assert!(action_allowed_for_feed("pluggy", "payments.create", true).is_err());
    assert!(action_allowed_for_feed("pluggy", "accounts.list", true).is_ok());
    assert!(accounts_within_grant(
        &["acct-1".to_string(), "acct-2".to_string()],
        &["acct-1".to_string()]
    ));
    assert!(!accounts_within_grant(
        &["acct-1".to_string()],
        &["acct-1".to_string(), "acct-2".to_string()]
    ));
    assert_eq!(mask_account("BR-1234567890"), "•••• 7890");
    assert_eq!(mask_account("1234"), "••••");
}

#[test]
fn consent_binds_workspace_accounts_revisions_and_revocation() {
    let mut consent = BankingConsent::new_pending("conn-1", binding(), "pluggy", "sandbox", 100);
    assert_eq!(consent.status, ConsentStatus::Pending);
    assert!(consent.authorize_use(&binding(), 100).is_err());
    consent
        .activate(
            110,
            grant(
                &["acct-1", "acct-2"],
                &["accounts.read", "transactions.read", "statements.read"],
            ),
        )
        .expect("activate");
    assert_eq!(consent.status, ConsentStatus::Active);
    assert!(consent.authorize_use(&binding(), 120).is_ok());
    assert!(consent.authorize_account(&binding(), "acct-1", 120).is_ok());
    assert!(matches!(
        consent.authorize_account(&binding(), "acct-3", 120),
        Err(BankingError::AccountNotAuthorized)
    ));
    let mut other = binding();
    other.bot_id = "bot-2".to_string();
    assert!(matches!(
        consent.authorize_use(&other, 120),
        Err(BankingError::WorkspaceMismatch)
    ));
    assert!(consent.authorize_statements(&binding(), 120).is_ok());
    let revision = consent.consent_revision;
    consent
        .reauthorize(
            130,
            grant(&["acct-1"], &["accounts.read", "transactions.read"]),
        )
        .expect("shrink");
    assert_eq!(consent.allowed_accounts, vec!["acct-1".to_string()]);
    assert_eq!(consent.consent_revision, revision + 1);
    assert!(matches!(
        consent.reauthorize(
            140,
            grant(&["acct-1", "acct-2"], &["accounts.read", "transactions.read"])
        ),
        Err(BankingError::AccountExpansionDenied)
    ));
    assert!(!consent.granted_scopes.contains(&"statements.read".to_string()));
    assert!(matches!(
        consent.authorize_statements(&binding(), 140),
        Err(BankingError::StatementPermissionRequired)
    ));
    consent.revoke(150);
    let revoked_revision = consent.consent_revision;
    consent.revoke(160);
    assert_eq!(consent.status, ConsentStatus::Revoked);
    assert_eq!(consent.revoked_at, Some(150));
    assert_eq!(consent.consent_revision, revoked_revision);
    assert!(matches!(
        consent.authorize_use(&binding(), 170),
        Err(BankingError::ConsentRevoked)
    ));
    let metadata = consent_event_metadata(&consent, "revoked by owner");
    let rendered = format!("{metadata:?}");
    assert!(rendered.contains("account_count"));
    assert!(rendered.contains("consent_revision"));
    assert!(!rendered.contains("acct-1"));
    assert!(!rendered.contains("acct-2"));
}

#[test]
fn pending_authorization_is_single_use_and_session_bound() {
    let context = AuthorizationContext {
        session_id: "session-hash".to_string(),
        binding: binding(),
        provider_slug: "Pluggy".to_string(),
    };
    let mut pending = PendingAuthorization::new("state-1", context.clone(), 100, 60);
    let mut replay = pending.clone();
    pending.consume(120, &context).expect("first consume");
    assert!(matches!(
        pending.consume(121, &context),
        Err(BankingError::CallbackReused)
    ));
    let mut mismatched = replay.clone();
    let mut other_session = context.clone();
    other_session.session_id = "another-session".to_string();
    assert!(matches!(
        mismatched.consume(120, &other_session),
        Err(BankingError::CallbackMismatch)
    ));
    assert!(matches!(
        replay.consume(161, &context),
        Err(BankingError::CallbackExpired)
    ));
}
