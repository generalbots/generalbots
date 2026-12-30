//! Offline contract tests for the release-safe Mail fixture (#4752).

use super::*;
use std::collections::HashSet;

const FIXTURE_SOURCE: &str = include_str!("fixture.rs");
const SEED_SOURCE: &str = include_str!("fixture_seed.rs");
const OBJECTS_SOURCE: &str = include_str!("fixture_objects.rs");
const COPY_SOURCE: &str = include_str!("fixture_copy.rs");
const ROUTES_SOURCE: &str = include_str!("routes.rs");
const RBAC_UI_SOURCE: &str =
    include_str!("../../botsecurity-auth/src/rbac_middleware/routes_user/ui.rs");
const CONTRACT_SOURCE: &str = include_str!("../../../../issues/app-contracts/apps.toml");
const DATA_SCOPE_SOURCE: &str = include_str!("../../../../security/assurance/suite-data-scope.toml");

fn sample_scope() -> FixtureScope<'static> {
    FixtureScope {
        user_id: Uuid::from_u128(0x7000_0000_0000_0000_0000_0000_0000_0011),
        branch_id: Uuid::from_u128(0x7000_0000_0000_0000_0000_0000_0000_0001),
        bot_id: Uuid::from_u128(0x7000_0000_0000_0000_0000_0000_0000_0002),
        locale: "en",
    }
}

#[test]
fn fixture_ids_are_deterministic_and_scoped_by_owner_and_branch() {
    let scope = sample_scope();
    let first = fixture_id(scope.user_id, scope.branch_id, "message:welcome");
    assert_eq!(first, fixture_id(scope.user_id, scope.branch_id, "message:welcome"));
    assert_ne!(
        first,
        fixture_id(scope.user_id, scope.branch_id, "message:invoice")
    );
    assert_ne!(
        first,
        fixture_id(scope.user_id, Uuid::from_u128(42), "message:welcome")
    );
    assert_ne!(
        first,
        fixture_id(Uuid::from_u128(43), scope.branch_id, "message:welcome")
    );
    assert_ne!(
        first,
        legacy_fixture_id(scope.user_id, "message:welcome"),
        "branch-scoped ids stay distinct from the legacy owner-only namespace"
    );
}

#[test]
fn fixture_copy_localizes_and_falls_back_to_english() {
    for locale in ["en", "pt-BR", "es", "fr", "de", "it", "ru", "ja", "ko", "zh-CN"] {
        let copy = copy_for(locale);
        assert_eq!(copy.messages.len(), 8);
        assert!(!copy.draft_subject.trim().is_empty());
        assert!(!copy.draft_body.trim().is_empty());
        assert!(!copy.rule_name.trim().is_empty());
        assert!(!copy.signature_name.trim().is_empty());
        assert!(copy.signature_html.contains("demo@generalbots.local"));
    }
    let english = copy_for("en");
    let portuguese = copy_for("pt-BR");
    assert_ne!(english.messages[0].0, portuguese.messages[0].0);
    assert_eq!(copy_for("xx-unknown").messages[0].0, english.messages[0].0);
    assert_eq!(copy_for("zh-Hans").messages[0].0, copy_for("zh-CN").messages[0].0);
    assert_eq!(normalized_locale(" pt_BR "), "pt-BR");
}

#[test]
fn fixture_metadata_covers_the_mail_mvp_views_without_external_contacts() {
    assert_eq!(MESSAGE_META.len(), 8);
    assert_eq!(
        MESSAGE_META
            .iter()
            .filter(|item| item.folder.eq_ignore_ascii_case("INBOX"))
            .count(),
        4
    );
    let folders: HashSet<&str> = MESSAGE_META.iter().map(|item| item.folder).collect();
    for folder in ["INBOX", "Sent", "Work", "Finance", "archive"] {
        assert!(folders.contains(folder), "missing folder {folder}");
    }
    assert!(MESSAGE_META.iter().any(|item| item.is_flagged));
    assert!(MESSAGE_META.iter().any(|item| !item.is_read));
    assert!(MESSAGE_META.iter().any(|item| item.attachment.is_some()));
    assert!(MESSAGE_META.iter().any(|item| item.folder == "Sent"));
    assert_eq!(FIXTURE_FOLDERS.len(), 2);
    assert_eq!(FIXTURE_LABELS.len(), 3);
    for item in &MESSAGE_META {
        assert!(
            item.from_address.ends_with("@generalbots.local")
                || item.from_address.ends_with("@sample.com")
                || item.from_address.ends_with("@sample1.example.com"),
            "synthetic sender expected, got {}",
            item.from_address
        );
    }
    for (_, _, keys) in FIXTURE_LABELS {
        assert!(!keys.is_empty());
    }
}

#[test]
fn fixture_seed_is_owner_scoped_idempotent_and_never_deletes_real_rows() {
    assert!(SEED_SOURCE.contains("WHERE user_id = $1 AND email = $2"));
    assert!(SEED_SOURCE.contains("WHERE account_id = $1 AND LOWER(folder_name) = LOWER($2)"));
    assert!(SEED_SOURCE.contains("WHERE account_id = $1 AND message_id_header = $2"));
    assert!(SEED_SOURCE.contains("UPDATE email_messages SET"));
    assert!(SEED_SOURCE.contains("INSERT INTO email_messages"));
    assert!(OBJECTS_SOURCE.contains("WHERE (id = $1 OR id = $2 OR LOWER(name) = LOWER($3)) AND user_id = $4"));
    assert!(OBJECTS_SOURCE.contains("WHERE user_id = $1 AND (id = $2 OR id = $3 OR name = $4 OR name = $5)"));
    assert!(OBJECTS_SOURCE.contains("UPDATE email_drafts SET"));
    assert!(OBJECTS_SOURCE.contains("UPDATE email_rules SET"));
    assert!(OBJECTS_SOURCE.contains("UPDATE email_signatures SET"));
    assert!(OBJECTS_SOURCE.contains("WHERE NOT EXISTS ("));
    for source in [SEED_SOURCE, OBJECTS_SOURCE] {
        assert!(!source.contains("DELETE FROM"), "fixture must never delete caller rows");
    }
}

#[test]
fn fixture_account_keeps_real_mailbox_primary_and_stays_offline() {
    assert!(SEED_SOURCE.contains("'localhost', 993, 'localhost', 587"));
    assert!(SEED_SOURCE.contains("auth_mode = 'password'"));
    assert!(SEED_SOURCE.contains("crate::secret_box::seal"));
    assert!(!SEED_SOURCE.contains("::new_v4().to_string()") || SEED_SOURCE.contains("secret_box::seal"));
    assert!(
        !SEED_SOURCE.contains("UPDATE user_email_accounts SET is_primary = false"),
        "fixture seeding must not demote the owner's real primary mailbox"
    );
    assert!(
        SEED_SOURCE.contains("fixture_is_primary = other_primary.is_none() && oldest_real.is_none()"),
        "fixture is primary only when the owner has no real mailbox"
    );
    assert!(
        SEED_SOURCE.contains("AND is_primary = true") && SEED_SOURCE.contains("ORDER BY created_at ASC LIMIT 1"),
        "an older fixture run that demoted a real mailbox restores the oldest real account"
    );
    assert!(
        SEED_SOURCE.contains("UPDATE user_email_accounts SET is_primary = true, updated_at = NOW()"),
        "the fixture cleanup path restores the real primary explicitly"
    );
    let accounts = include_str!("handlers/accounts.rs");
    assert!(
        accounts.contains("NOT EXISTS (") && accounts.contains("Failed to restore primary account"),
        "deactivating a primary/fixture account restores another active primary"
    );
    for source in [FIXTURE_SOURCE, SEED_SOURCE, OBJECTS_SOURCE, COPY_SOURCE] {
        assert!(!source.contains("GB_ALLOW_SAMPLEDATA"));
        assert!(!source.contains("reqwest"));
        assert!(!source.contains("smtp_transport"));
        assert!(!source.contains("send_email::"));
    }
    assert!(FIXTURE_SOURCE.contains("extract_user_from_session(&headers)"));
    assert!(FIXTURE_SOURCE.contains("StatusCode::UNAUTHORIZED"));
    assert!(FIXTURE_SOURCE.contains("sanitized_branch"));
    assert!(FIXTURE_SOURCE.contains("seed_scope"));
}

#[test]
fn fixture_route_rbac_contract_and_data_scope_are_wired() {
    assert!(ROUTES_SOURCE.contains(
        r#".route(
            "/api/ui/email/fixture",
            post(crate::fixture::handle_email_fixture),
        )"#
    ));
    assert!(RBAC_UI_SOURCE.contains(r#"RoutePermission::new("/api/ui/email/**", "POST", "")"#));
    assert!(RBAC_UI_SOURCE.contains(r#"RoutePermission::new("/api/ui/email/**", "DELETE", "")"#));
    assert!(CONTRACT_SOURCE.contains("[app.mail]"));
    let mail_section = CONTRACT_SOURCE
        .split("[app.mail]")
        .nth(1)
        .and_then(|rest| rest.split("\n[app.").next())
        .unwrap_or_default();
    assert!(mail_section.contains(r#"qa_decision = "decided""#));
    assert!(mail_section.contains(r#"qa_fixture = "authored""#));
    assert!(mail_section.contains("qa_fixture_issue = 4752"));
    assert!(mail_section.contains("/api/ui/email/fixture"));
    assert!(mail_section.contains("/api/email/rules"));
    assert!(mail_section.contains("/api/email/send"));
    assert!(DATA_SCOPE_SOURCE.contains("[fixture.evidence.mail]"));
    assert!(DATA_SCOPE_SOURCE.contains("tracking_issue = 4752"));
    assert!(DATA_SCOPE_SOURCE.contains("mail/messages-accounts-drafts-attachments"));
}

#[test]
fn mail_delete_and_content_report_missing_rows_as_404() {
    let htmx = include_str!("handlers/htmx/list_emails_htmx.rs");
    assert!(
        htmx.contains("Result<Option<LoadedMessage>, String>"),
        "content lookup distinguishes a missing row from a query error"
    );
    assert!(
        !htmx.contains(".ok_or_else(|| \"Email not found\".to_string())"),
        "a deleted/foreign row must not become EmailError -> 500"
    );
    assert!(
        htmx.contains("Ok(None) => {") && htmx.contains("StatusCode::NOT_FOUND"),
        "missing content returns 404"
    );
    assert!(
        htmx.contains("Ok(Ok(0)) => (\n            StatusCode::NOT_FOUND"),
        "deleting an already-deleted row returns 404"
    );
    assert!(
        htmx.contains("StatusCode::UNAUTHORIZED") && htmx.contains("StatusCode::BAD_REQUEST"),
        "delete keeps explicit auth and id validation statuses"
    );
}

#[test]
fn rule_delete_route_has_owner_predicate_and_route_registration() {
    let rule_delete = include_str!("handlers/htmx/rule_delete.rs");
    assert!(ROUTES_SOURCE.contains(r#".route("/api/email/rules/:id", delete(htmx::delete_rule))"#));
    assert!(rule_delete.contains("DELETE FROM email_rules WHERE id = $1 AND user_id = $2"));
    assert!(rule_delete.contains("StatusCode::UNAUTHORIZED"));
    assert!(rule_delete.contains("StatusCode::NOT_FOUND"));
}

#[test]
fn fixture_branch_input_is_sanitized_to_a_uuid() {
    assert_eq!(sanitized_branch(None), None);
    assert_eq!(sanitized_branch(Some("")), None);
    assert_eq!(sanitized_branch(Some("not-a-branch")), None);
    assert_eq!(sanitized_branch(Some("00000000-0000-0000-0000-000000000007")), Some(Uuid::from_u128(7)));
    assert_eq!(
        sanitized_branch(Some(" 00000000-0000-0000-0000-000000000007 ")),
        Some(Uuid::from_u128(7))
    );
}

#[tokio::test]
async fn fixture_handler_rejects_unauthenticated_callers_with_401() {
    let manager = diesel::r2d2::ConnectionManager::<diesel::PgConnection>::new(
        "postgres://localhost/unused",
    );
    let pool = diesel::r2d2::Pool::builder()
        .max_size(1)
        .build_unchecked(manager);
    let default_bot: crate::models::GetDefaultBotFn =
        Arc::new(|_conn: &mut diesel::PgConnection| (Uuid::nil(), String::new()));
    let state = Arc::new(AppState {
        pool: Arc::new(pool),
        get_default_bot: default_bot,
        secrets_provider: Arc::new(|_key: &str| Err("unused in this test".to_string())),
    });
    let response = handle_email_fixture(
        State(state),
        HeaderMap::new(),
        Query(EmailFixtureQuery::default()),
    )
    .await;
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
}
