//! Unit tests for the deterministic, idempotent, tenant/branch-scoped
//! monitoring fixture (#4756).

use super::*;

fn scope(tenant: &str, branch: &str) -> MonitoringScope {
    MonitoringScope::new(tenant, branch)
}

#[test]
fn fixture_is_deterministic_across_calls_and_fresh_scopes() {
    let first = scope("tenant-deterministic", "branch-a");
    let second = scope("tenant-deterministic", "branch-a");
    forget(&first);
    forget(&second);

    let one = seed(&first);
    let two = seed(&second);
    assert_eq!(one, two);
    assert!(!one.markers.is_empty());

    // Every known tile carries each of the three marker kinds.
    for tile_id in FIXTURE_TILES {
        let markers = markers_for(&first, tile_id);
        let kinds: Vec<&str> = markers.iter().map(|marker| marker.kind.as_str()).collect();
        assert_eq!(kinds, vec!["slo", "cost", "deploy"], "{tile_id}");
    }
}

#[test]
fn seeding_twice_is_idempotent_and_does_not_accumulate() {
    let scoped = scope("tenant-idempotent", "branch-a");
    forget(&scoped);

    let first = seed(&scoped);
    let expected = first.markers.len();
    let second = seed(&scoped);
    let third = seed(&scoped);

    assert_eq!(second.markers, first.markers);
    assert_eq!(third.markers, first.markers);
    assert_eq!(stored_marker_count(&scoped), expected);
    assert_eq!(expected, FIXTURE_TILES.len() * 3);
}

#[test]
fn tenants_and_branches_are_isolated() {
    let tenant_a_branch_a = scope("tenant-alpha", "branch-a");
    let tenant_a_branch_b = scope("tenant-alpha", "branch-b");
    let tenant_b_branch_a = scope("tenant-beta", "branch-a");
    for scoped in [&tenant_a_branch_a, &tenant_a_branch_b, &tenant_b_branch_a] {
        forget(scoped);
    }

    let a = seed(&tenant_a_branch_a);
    let b = seed(&tenant_b_branch_a);
    let branch_b = seed(&tenant_a_branch_b);

    assert_ne!(a.markers, b.markers);
    assert_ne!(a.markers, branch_b.markers);
    assert_ne!(a.scope.key(), b.scope.key());
    assert_ne!(a.scope.key(), branch_b.scope.key());
    assert!(a
        .markers
        .iter()
        .all(|marker| marker.id.starts_with("marker-")));
    // ids are scope-specific too: no cross-scope collisions.
    let a_ids: std::collections::HashSet<&str> =
        a.markers.iter().map(|marker| marker.id.as_str()).collect();
    let b_ids: std::collections::HashSet<&str> =
        b.markers.iter().map(|marker| marker.id.as_str()).collect();
    assert!(a_ids.is_disjoint(&b_ids));
}

#[test]
fn scope_headers_cannot_create_a_fixture_scope() {
    struct Unscoped;
    impl crate::MonitoringState for Unscoped {
        fn active_session_count(&self) -> usize { 0 }
        fn is_db_healthy(&self) -> bool { false }
    }
    let mut headers = HeaderMap::new();
    headers.insert("x-tenant-id", axum::http::HeaderValue::from_static("acme"));
    headers.insert("x-branch-id", axum::http::HeaderValue::from_static("south"));
    let user = AuthenticatedUser::new(Uuid::new_v4(), "test".into())
        .with_organization(Uuid::new_v4());
    assert_eq!(MonitoringScope::verified(None, &headers, &Unscoped), Err(StatusCode::UNAUTHORIZED));
    assert_eq!(MonitoringScope::verified(Some(&AuthenticatedUser::anonymous()), &headers, &Unscoped),
               Err(StatusCode::UNAUTHORIZED));
    assert_eq!(MonitoringScope::verified(Some(&user), &headers, &Unscoped), Err(StatusCode::FORBIDDEN));
}

#[test]
fn verified_scope_rejects_conflicts_and_missing_claims() {
    let org = Uuid::new_v4();
    let branch = Uuid::new_v4();
    let user = AuthenticatedUser::new(Uuid::new_v4(), "test".into()).with_organization(org);
    let subject = user.user_id.to_string();
    let fallback = MonitoringScope::for_principal(&user, &subject, Some(org), |requested| {
        assert_eq!(requested, org);
        Some(branch)
    });
    assert_eq!(fallback, Ok(MonitoringScope::new(org.to_string(), branch.to_string())));
    let conflict = MonitoringScope::for_principal(&user, &subject, Some(Uuid::new_v4()), |_| {
        panic!("conflicting organization must not trigger a branch lookup")
    });
    assert_eq!(conflict, Err(StatusCode::FORBIDDEN));
    let resolve = |sub: &str, o, b| MonitoringScope::for_principal(&user, sub, o, |_| b);
    assert_eq!(resolve(&subject, Some(org), Some(branch)),
               Ok(MonitoringScope::new(org.to_string(), branch.to_string())));
    assert!(resolve(&Uuid::new_v4().to_string(), Some(org), Some(branch)).is_err());
    assert!(resolve(&subject, Some(Uuid::new_v4()), Some(branch)).is_err());
    for missing in [None, Some(Uuid::nil())] {
        assert!(resolve(&subject, missing, Some(branch)).is_err());
        assert!(resolve(&subject, Some(org), missing).is_err());
    }
}

#[test]
fn scope_length_is_bounded() {
    let long = "x".repeat(MAX_SCOPE_COMPONENT_LEN + 20);
    let capped = MonitoringScope::new(long.as_str(), " ");
    assert_eq!(capped.tenant_id.len(), MAX_SCOPE_COMPONENT_LEN);
    assert_eq!(capped.branch_id, "default");
}

#[test]
fn long_scope_components_remain_distinct_after_bounding() {
    let shared_prefix = "x".repeat(MAX_SCOPE_COMPONENT_LEN + 20);
    let first = MonitoringScope::new(format!("{shared_prefix}-first"), "branch-a");
    let second = MonitoringScope::new(format!("{shared_prefix}-second"), "branch-a");

    assert_eq!(first.tenant_id.len(), MAX_SCOPE_COMPONENT_LEN);
    assert_eq!(second.tenant_id.len(), MAX_SCOPE_COMPONENT_LEN);
    assert_ne!(first.tenant_id, second.tenant_id);
    assert_ne!(first.key(), second.key());
    assert_ne!(seed(&first).markers, seed(&second).markers);
}

#[test]
fn unknown_tiles_have_no_fabricated_markers() {
    let scoped = scope("tenant-unknown", "branch-a");
    assert!(markers_for(&scoped, "not-a-tile").is_empty());
}

#[test]
fn markers_carry_localized_keys_and_honest_fixture_source() {
    let scoped = scope("tenant-markers", "branch-a");
    forget(&scoped);
    let fixture = seed(&scoped);
    for marker in &fixture.markers {
        assert!(marker.label_key.starts_with("monitoring-marker-"));
        assert_eq!(marker.source, "monitoring fixture");
        assert!(!marker.value.is_empty());
        assert!(FIXTURE_TILES.contains(&marker.tile_id.as_str()));
    }
    let slo = fixture
        .markers
        .iter()
        .find(|marker| marker.kind == "slo" && marker.tile_id == "response_time")
        .cloned();
    let slo = slo.unwrap_or_else(|| panic!("response_time SLO marker missing"));
    assert_eq!(slo.target.as_deref(), Some("99.9%"));
    assert!(slo.value.ends_with('%'));
}
