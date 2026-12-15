//! Tenant-isolation tests for the process-wide Office event runtime (#2825).
//!
//! The dead-letter list and replay surface is scoped by the caller's verified
//! org/branch. These tests exercise both the pure ownership predicate and the
//! two-tenant runtime behaviour without a server or a database.

use super::{new_tenant_runtime, scope_owns, EventTenantScope, OfficeEventsRuntime, NIL_SCOPE_ID};
use crate::office::event::DomainEvent;
use crate::office::taxonomy::OfficeEventType;
use crate::office::ReplayError;
use std::sync::Arc;

fn tenant_scope(name: &str) -> EventTenantScope {
    EventTenantScope::new(
        format!("{name}-0000-0000-0000-000000000001"),
        format!("{name}-1111-1111-1111-111111111111"),
    )
    .expect("test scope has valid ids")
}

#[test]
fn scope_ownership_is_exact_and_fails_closed() {
    let owner = tenant_scope("tenant-a");
    let same = tenant_scope("tenant-a");
    let other_org = tenant_scope("tenant-b");
    let other_branch = EventTenantScope::new(
        "tenant-a-0000-0000-0000-000000000001",
        "2222-2222-2222-2222-222222222222",
    )
    .expect("test scope has valid ids");

    assert!(scope_owns(&owner, &same), "identical verified scopes match");
    assert!(!scope_owns(&owner, &other_org), "a foreign org is refused");
    assert!(
        !scope_owns(&owner, &other_branch),
        "a foreign branch is refused"
    );
    assert!(
        EventTenantScope::new(NIL_SCOPE_ID, "branch-1").is_none(),
        "a nil org is never a scope"
    );
    assert!(
        EventTenantScope::new("org-1", "").is_none(),
        "a missing branch is never a scope"
    );
}

#[test]
fn two_tenants_cannot_list_or_replay_each_others_dead_letters() {
    let runtime = OfficeEventsRuntime::new();
    let tenant_a = tenant_scope("tenant-a");
    let tenant_b = tenant_scope("tenant-b");

    // Use a type distinct from the seeded demo event (SheetsExported) so only
    // this tenant's own subscription fires — keeping the count assertion stable.
    let event_a = DomainEvent::new(
        "evt-tenant-a",
        OfficeEventType::DocCreated,
        "ws-a",
        "doc-a",
        "usr-a",
    );
    let key_a = event_a.idempotency_key(&format!("sub-{}", event_a.event_id));
    let report = runtime.publish_scoped(
        &tenant_a,
        &event_a,
        Some("https://events.example.test/hook"),
    );
    assert_eq!(report.dead_lettered, 1, "tenant A dead letters its event");

    // Tenant B has no entry for A's key: neither an unknown id nor A's id is
    // visible in its list or replayable through its scope.
    assert!(
        runtime
            .dead_letters_scoped(&tenant_b)
            .iter()
            .all(|letter| letter.idempotency_key != key_a),
        "tenant B must not list tenant A's dead letter"
    );
    assert!(matches!(
        runtime.replay_scoped(&tenant_b, &key_a),
        Err(ReplayError::NotFound)
    ));

    // Give tenant B its own dead letter; cross-tenant reads must still be
    // empty and a foreign replay key must never reach A's subscription URL.
    let event_b = DomainEvent::new(
        "evt-tenant-b",
        OfficeEventType::DocCreated,
        "ws-b",
        "doc-b",
        "usr-b",
    );
    let key_b = event_b.idempotency_key(&format!("sub-{}", event_b.event_id));
    assert_eq!(
        runtime
            .publish_scoped(
                &tenant_b,
                &event_b,
                Some("https://events.example.test/hook"),
            )
            .dead_lettered,
        1
    );
    assert!(
        runtime
            .dead_letters_scoped(&tenant_b)
            .iter()
            .all(|letter| letter.idempotency_key != key_a),
        "a populated foreign tenant still cannot list A's letter"
    );
    assert!(
        runtime
            .dead_letters_scoped(&tenant_a)
            .iter()
            .all(|letter| letter.idempotency_key != key_b),
        "tenant A cannot list tenant B's letter"
    );
    assert!(matches!(
        runtime.replay_scoped(&tenant_a, &key_b),
        Err(ReplayError::NotFound)
    ));
    assert!(matches!(
        runtime.replay_scoped(&tenant_a, "missing:key"),
        Err(ReplayError::NotFound)
    ));

    let replay = runtime.replay_scoped(&tenant_a, &key_a);
    assert!(replay.is_ok(), "the owner can replay its own letter");
    assert_eq!(
        replay.map_or(0, |result| result.receipt.status_code),
        200,
        "the owner's replay delivers to its own stored URL"
    );
    assert!(
        matches!(
            runtime.replay_scoped(&tenant_b, &key_a),
            Err(ReplayError::NotFound)
        ),
        "a foreign tenant still cannot replay after the owner drained its DLQ"
    );
}

#[test]
fn an_invalid_scope_has_no_pipeline_at_all() {
    let runtime = OfficeEventsRuntime::new();
    let invalid = EventTenantScope {
        org_id: NIL_SCOPE_ID.to_string(),
        branch_id: NIL_SCOPE_ID.to_string(),
    };
    assert!(!invalid.is_valid());
    let event = DomainEvent::new(
        "evt-invalid-scope",
        OfficeEventType::DocExported,
        "ws",
        "doc",
        "usr",
    );
    let report = runtime.publish_scoped(&invalid, &event, Some("https://events.example.test/hook"));
    assert_eq!(
        report.webhooks_attempted + report.native_enqueued + report.dead_lettered,
        0,
        "a nil scope performs no delivery"
    );
}

#[test]
fn delayed_replay_keeps_its_branch_when_the_active_scope_changes() {
    let runtime = OfficeEventsRuntime::new();
    let first = EventTenantScope::new("org-a", "branch-a").expect("first branch");
    let second = EventTenantScope::new("org-a", "branch-b").expect("second branch");
    let foreign = EventTenantScope::new("org-b", "branch-c").expect("foreign branch");
    // These scopes are supplied by the fixture after authorization. The
    // runtime sees the selected scope, while the actor is the same in A and B.
    let scopes = [
        (
            &first,
            "event-a",
            "actor-a",
            "https://branch-a.example.test/hook",
        ),
        (
            &second,
            "event-b",
            "actor-a",
            "https://branch-b.example.test/hook",
        ),
        (
            &foreign,
            "event-c",
            "actor-c",
            "https://branch-c.example.test/hook",
        ),
    ];
    let mut cursor = runtime.stream().len();
    for (scope, event_id, actor, url) in scopes {
        // Start each scoped dispatcher empty so the counts refer to the
        // fixture events. Lazy registration would seed a demo letter.
        runtime.register_tenant(Arc::new(new_tenant_runtime(scope)));
        let event =
            DomainEvent::new(event_id, OfficeEventType::DocCreated, "workspace", "doc", actor);
        let report = runtime.publish_scoped(scope, &event, Some(url));
        assert_eq!(report.dead_lettered, 1);
        assert_eq!(report.native_enqueued, 1);

        let (page, next_cursor) = runtime.stream().since_scoped(cursor, scope);
        assert_eq!(next_cursor, cursor + 1);
        assert_eq!(page.len(), 1);
        assert_eq!(page[0].event_id, event_id);
        cursor = next_cursor;
    }
    for (scope, event_id, _, url) in scopes {
        let (events, next_cursor) = runtime.stream().since_scoped(0, scope);
        assert_eq!(next_cursor, cursor);
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].event_id, event_id);
        let (remaining, _) = runtime.stream().since_scoped(next_cursor, scope);
        assert!(remaining.is_empty());

        let letters = runtime.dead_letters_scoped(scope);
        assert_eq!(letters.len(), 1);
        assert_eq!(letters[0].event_id, event_id);
        assert_eq!(letters[0].url, url);
    }

    let queued = runtime
        .dead_letters_scoped(&first)
        .into_iter()
        .next()
        .expect("the first branch has a pending delivery");
    let second_before = runtime.dead_letters_scoped(&second);
    let foreign_before = runtime.dead_letters_scoped(&foreign);

    // The same actor has selected B while A's delivery is pending. Only the
    // issuing branch can replay the job, even though B has its own queue.
    assert!(matches!(
        runtime.replay_scoped(&second, &queued.idempotency_key),
        Err(ReplayError::NotFound)
    ));
    assert_eq!(runtime.dead_letters_scoped(&first), vec![queued.clone()]);

    let replay = runtime
        .replay_scoped(&first, &queued.idempotency_key)
        .expect("replay in the issuing branch");
    assert_eq!(replay.receipt.status_code, 200);
    assert_eq!(replay.receipt.event_id, queued.event_id);
    assert_eq!(replay.receipt.subscription_id, queued.subscription_id);
    assert!(!replay.deduped);
    assert!(runtime.dead_letters_scoped(&first).is_empty());
    assert_eq!(runtime.dead_letters_scoped(&second), second_before);
    assert_eq!(runtime.dead_letters_scoped(&foreign), foreign_before);
}
