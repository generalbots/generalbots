//! #4777 — only the dedicated sample organization and branch get demo data.

#[cfg(feature = "sampledata")]
use super::AuthenticatedUser;
use super::{fixture_installs, StoreScope, StoreState};
use uuid::Uuid;

#[cfg(feature = "sampledata")]
use botsampledata::sample::{SAMPLE_BRANCH_ID, SAMPLE_ORG_ID, SAMPLE_USER_ID};

#[test]
fn ordinary_and_missing_scopes_start_empty_and_count_real_installs() {
    let state = StoreState::new();
    let user = Uuid::from_u128(42);
    for scope in [
        StoreScope::from_user(None),
        StoreScope::new(Uuid::from_u128(11), Uuid::from_u128(22)),
    ] {
        state.seed_scope(scope);
        assert!(fixture_installs(scope).is_empty());
        assert!(state.stats(scope).is_empty());
        assert_eq!(state.install(scope, user, "chat").installs, 1);
        state.seed_scope(scope);
        assert_eq!(state.stats(scope).len(), 1);
        assert_eq!(state.uninstall(scope, user, "chat").installs, 0);
    }
}

#[cfg(feature = "sampledata")]
fn sample_user() -> AuthenticatedUser {
    AuthenticatedUser::new(SAMPLE_USER_ID, "sample".into())
        .with_organization(SAMPLE_ORG_ID)
        .with_metadata("branch_id", SAMPLE_BRANCH_ID.to_string())
}

#[cfg(feature = "sampledata")]
#[test]
fn sample_branch_requires_authenticated_user_and_matching_organization() {
    let state = StoreState::new();
    let mut missing = sample_user();
    missing.metadata.remove("branch_id");
    for user in [
        missing,
        sample_user().with_metadata("branch_id", "invalid"),
        sample_user().with_metadata("branch_id", Uuid::from_u128(22).to_string()),
        sample_user().with_organization(botsampledata::sample::SAMPLE_TENANT_ID),
        AuthenticatedUser::new(SAMPLE_USER_ID, "sample".into())
            .with_metadata("branch_id", SAMPLE_BRANCH_ID.to_string()),
        AuthenticatedUser::bot_user(Uuid::from_u128(45), "fixture".into())
            .with_organization(SAMPLE_ORG_ID)
            .with_metadata("branch_id", SAMPLE_BRANCH_ID.to_string()),
        AuthenticatedUser::anonymous()
            .with_organization(SAMPLE_ORG_ID)
            .with_metadata("branch_id", SAMPLE_BRANCH_ID.to_string()),
    ] {
        let scope = StoreScope::from_user(Some(&user));
        state.seed_scope(scope);
        assert!(fixture_installs(scope).is_empty());
        let snapshot = state.snapshot(scope, SAMPLE_USER_ID);
        assert!(snapshot.installs.is_empty());
        assert!(snapshot.installed.is_empty());
        assert!(snapshot.pinned.is_empty());
    }
}

#[cfg(feature = "sampledata")]
#[test]
fn sample_seed_is_deterministic_and_preserves_user_changes() {
    let scope = StoreScope::from_user(Some(&sample_user()));
    assert_eq!(scope, StoreScope::new(SAMPLE_ORG_ID, SAMPLE_BRANCH_ID));
    let state = StoreState::new();
    let first = state.snapshot(scope, SAMPLE_USER_ID);
    assert_eq!(first.installs.len(), 4);
    for id in ["chat", "drive", "calendar", "docs"] {
        assert!(first.installs.get(id).is_some_and(|count| *count > 0));
    }
    assert_eq!(first.installed, ["chat", "drive"]);
    assert_eq!(first.pinned, ["chat"]);
    state.seed_scope(scope);
    assert_eq!(first, state.snapshot(scope, SAMPLE_USER_ID));
    assert_eq!(first, StoreState::new().snapshot(scope, SAMPLE_USER_ID));

    let other = state.snapshot(scope, Uuid::from_u128(42));
    assert_eq!(other.installs, first.installs);
    assert!(other.installed.is_empty() && other.pinned.is_empty());
    assert!(!state.install(scope, SAMPLE_USER_ID, "chat").changed);
    assert!(state.set_pinned(scope, SAMPLE_USER_ID, "chat", Some(false)).changed);
    state.seed_scope(scope);
    assert!(state.snapshot(scope, SAMPLE_USER_ID).pinned.is_empty());
    let removed = state.uninstall(scope, SAMPLE_USER_ID, "chat");
    assert!(removed.changed && !removed.pinned);
    state.seed_scope(scope);
    let after = state.snapshot(scope, SAMPLE_USER_ID);
    assert_eq!(after.installed, ["drive"]);
    assert!(after.pinned.is_empty());
    assert_eq!(after.installs.get("chat"), Some(&removed.installs));
}
