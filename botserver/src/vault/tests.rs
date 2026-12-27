//! Pure unit tests for the Vault metadata contract (#3321).

use serde_json::json;
use uuid::Uuid;

use super::models::{
    normalize_metadata, normalize_optional, normalize_tags, valid_category, valid_share_role,
    valid_status, vault_path_for, SecretFields,
};

#[test]
fn credential_path_is_stable() {
    let id = Uuid::from_u128(0x1111_1111_2222_3333_4444_5555_5555_5555);
    assert_eq!(
        vault_path_for(id),
        "gbo/credentials/11111111-2222-3333-4444-555555555555"
    );
}

#[test]
fn categories_and_statuses_are_allowlisted() {
    for category in ["app", "infra", "llm", "other"] {
        assert!(valid_category(category), "{category} should be allowed");
    }
    assert!(!valid_category("secret"));
    for status in ["active", "archived", "expired", "needs_review", "needs_secret_reentry"] {
        assert!(valid_status(status), "{status} should be allowed");
    }
    assert!(!valid_status("deleted"));
    assert!(valid_share_role("viewer"));
    assert!(valid_share_role("revealer"));
    assert!(!valid_share_role("owner"));
}

#[test]
fn empty_secret_fields_are_omitted() {
    let empty = SecretFields {
        username: Some("  ".into()),
        password: None,
        notes: None,
        api_key: None,
    };
    assert!(empty.to_fields().is_none());

    let filled = SecretFields {
        username: Some("User One".into()),
        password: Some("synthetic-password".into()),
        notes: Some("".into()),
        api_key: Some("synthetic-key".into()),
    };
    let fields = filled.to_fields().unwrap_or_default();
    assert!(!fields.is_empty(), "filled fields should not be empty");
    assert_eq!(fields.get("username").map(String::as_str), Some("User One"));
    assert_eq!(
        fields.get("api_key").map(String::as_str),
        Some("synthetic-key")
    );
    assert!(!fields.contains_key("notes"));
}

#[test]
fn metadata_and_tags_are_normalized() {
    assert_eq!(
        normalize_metadata(Some(json!({"provider": "example"}))),
        json!({"provider": "example"})
    );
    assert_eq!(normalize_metadata(Some(json!("not-an-object"))), json!({}));
    assert_eq!(
        normalize_metadata(Some(json!({
            "provider": "example",
            "password": "synthetic",
            "nested": { "api_key": "synthetic", "models": ["one"] }
        }))),
        json!({ "provider": "example", "nested": { "models": ["one"] } })
    );
    assert!(normalize_tags(None).is_empty());
    assert_eq!(
        normalize_tags(Some(vec![" one ".into(), "".into(), "two".into(), "one".into()])),
        vec![Some("one".to_string()), Some("two".to_string())]
    );
    assert_eq!(
        normalize_optional(Some(" x ".to_string())),
        Some("x".to_string())
    );
    assert_eq!(normalize_optional(Some(" ".into())), None);
}

fn sample_item(owner: Uuid) -> super::models::VaultItem {
    super::models::VaultItem {
        id: Uuid::from_u128(9),
        org_id: Uuid::from_u128(1),
        branch_id: None,
        owner_user_id: owner,
        owner_username: "owner".into(),
        name: "Sample".into(),
        category: "app".into(),
        environment: "prod".into(),
        username: None,
        url: None,
        notes: None,
        status: "active".into(),
        expires_at: None,
        last_rotated_at: None,
        credential_version: 1,
        tags: None,
        metadata: json!({}),
        vault_path: "gbo/credentials/sample".into(),
        secret_present: true,
        created_at: chrono::Utc::now(),
        updated_at: chrono::Utc::now(),
    }
}

#[test]
fn owner_share_and_admin_are_separate_permissions() {
    use botsecurity::auth::{AuthenticatedUser, Role};

    let owner = AuthenticatedUser::new(Uuid::from_u128(10), "owner".into());
    let mut other = AuthenticatedUser::new(Uuid::from_u128(11), "other".into());
    let item = sample_item(owner.user_id);

    let own = super::acl::evaluate(&item, &owner, None);
    assert!(own.can_view && own.can_reveal && own.can_manage);

    let viewer = super::acl::evaluate(&item, &other, Some("viewer"));
    assert!(viewer.can_view && !viewer.can_reveal && !viewer.can_manage);

    let revealer = super::acl::evaluate(&item, &other, Some("revealer"));
    assert!(revealer.can_view && revealer.can_reveal && !revealer.can_manage);

    let stranger = super::acl::evaluate(&item, &other, None);
    assert!(!stranger.can_view && !stranger.can_reveal && !stranger.can_manage);

    other.roles.push(Role::Admin);
    let admin = super::acl::evaluate(&item, &other, None);
    assert!(admin.can_view && admin.can_reveal && admin.can_manage);
}

#[test]
fn secret_whitespace_is_preserved_and_legacy_metadata_is_scrubbed() {
    let secret = SecretFields {
        username: None,
        password: Some(" example ".into()),
        notes: None,
        api_key: None,
    };
    let fields = secret.to_fields().unwrap_or_default();
    assert_eq!(fields.get("password").map(String::as_str), Some(" example "));

    let mut item = sample_item(Uuid::new_v4());
    item.metadata = json!({"nested": {"api_key": "example", "origin": "legacy"}});
    item.url = Some("https://example.org".into());
    item.notes = Some("Private notes".into());
    item.tags = Some(vec![Some("private".into()), None]);

    let viewer = item.to_response(false, false);
    assert!(!viewer.can_reveal && !viewer.can_manage);
    assert!(viewer.notes.is_none() && viewer.url.is_none());
    assert!(viewer.tags.is_empty());
    assert_eq!(viewer.metadata, json!({}));

    for (can_reveal, can_manage) in [(true, false), (false, true), (true, true)] {
        let response = item.to_response(can_reveal, can_manage);
        assert_eq!(response.url, item.url);
        assert_eq!(response.notes, item.notes);
        assert_eq!(response.tags, vec!["private"]);
        assert_eq!(response.metadata, json!({"nested": {"origin": "legacy"}}));
    }
}

#[test]
fn step_up_hash_classification_handles_directory_accounts() {
    use super::stepup::{classify_password_hash, LocalPassword};

    assert_eq!(classify_password_hash(None), LocalPassword::Absent);
    assert_eq!(classify_password_hash(Some("")), LocalPassword::Absent);
    assert_eq!(classify_password_hash(Some("   ")), LocalPassword::Absent);
    assert_eq!(
        classify_password_hash(Some("OAUTH_USER_NO_PASSWORD")),
        LocalPassword::Absent
    );
    assert_eq!(
        classify_password_hash(Some("not-an-argon2-hash")),
        LocalPassword::Unusable
    );

    let password = "synthetic-step-up-password";
    let hash = botsecurity::password::hash_password(password).unwrap_or_default();
    match classify_password_hash(Some(&hash)) {
        LocalPassword::Verify(phc) => {
            assert_eq!(
                botsecurity::password::verify_password(password, &phc).unwrap_or(false),
                true
            );
            assert_eq!(
                botsecurity::password::verify_password("wrong-password", &phc).unwrap_or(true),
                false
            );
        }
        other => assert!(false, "expected Argon2 hash classification, got {other:?}"),
    }
}

#[test]
fn fixture_ids_are_deterministic_and_scope_sensitive() {
    use super::fixture::{
        fixture_item_id, fixture_metadata, FIXTURE_ITEMS, FIXTURE_SHARES, REVEAL_KEY,
    };

    let org = Uuid::from_u128(0x7000_0000_0000_0000_0000_0000_0000_0002);
    let branch = Some(Uuid::from_u128(0x7000_0000_0000_0000_0000_0000_0000_0003));
    let other_org = Uuid::from_u128(0x7000_0000_0000_0000_0000_0000_0000_0092);
    let other_branch = Some(Uuid::from_u128(0x7000_0000_0000_0000_0000_0000_0000_0093));

    assert_eq!(
        fixture_item_id(org, branch, "mail-gateway"),
        fixture_item_id(org, branch, "mail-gateway")
    );
    assert_ne!(
        fixture_item_id(org, branch, "mail-gateway"),
        fixture_item_id(other_org, branch, "mail-gateway")
    );
    assert_ne!(
        fixture_item_id(org, branch, "mail-gateway"),
        fixture_item_id(org, other_branch, "mail-gateway")
    );

    let mut keys: Vec<&str> = Vec::new();
    for spec in FIXTURE_ITEMS {
        assert!(!keys.contains(&spec.key), "duplicate fixture key {}", spec.key);
        keys.push(spec.key);
        assert!(valid_category(spec.category), "bad category {}", spec.category);
        assert!(valid_status(spec.status), "bad status {}", spec.status);
        let text = fixture_metadata(spec).to_string().to_ascii_lowercase();
        for forbidden in [
            "password",
            "api_key",
            "secret_value",
            "private_key",
            "client_secret",
            "access_key",
        ] {
            assert!(
                !text.contains(forbidden),
                "fixture {} metadata contains forbidden key {forbidden}",
                spec.key
            );
        }
    }
    assert!(keys.contains(&REVEAL_KEY));
    for &(key, role) in FIXTURE_SHARES {
        assert!(keys.contains(&key), "fixture share references unknown item {key}");
        assert!(valid_share_role(role), "fixture share has bad role {role}");
    }
}
