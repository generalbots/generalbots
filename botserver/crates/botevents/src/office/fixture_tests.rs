//! Deterministic fixture contract for the Events app MVP (#4742).

use super::{
    sample_event, sample_idempotency_key, DemoTransport, SAMPLE_ACTOR_ID, SAMPLE_DOC_ID,
    SAMPLE_EVENT_ID, SAMPLE_FAILURES_BEFORE_SUCCESS, SAMPLE_SUBSCRIPTION_ID, SAMPLE_WEBHOOK_URL,
    SAMPLE_WORKSPACE_ID,
};
use crate::office::delivery::DeliveryTransport;
use crate::office::taxonomy::OfficeEventType;

#[test]
fn sample_event_is_stable_metadata_only_and_uses_reserved_hosts() {
    let first = sample_event();
    let second = sample_event();

    assert_eq!(first.event_id, SAMPLE_EVENT_ID);
    assert_eq!(second.event_id, SAMPLE_EVENT_ID);
    assert_eq!(first.event_type, OfficeEventType::SheetsExported);
    assert_eq!(first.workspace_id, SAMPLE_WORKSPACE_ID);
    assert_eq!(first.doc_id, SAMPLE_DOC_ID);
    assert_eq!(first.actor_id, SAMPLE_ACTOR_ID);
    assert_eq!(first.tags, vec!["finance".to_string()]);
    assert_eq!(first.metadata.get("title"), Some(&serde_json::json!("Quarterly report")));
    assert!(first.content.is_none(), "fixture carries no document body");
    assert!(first.validate().is_ok(), "fixture event must validate");
    assert!(SAMPLE_WEBHOOK_URL.ends_with(".test/hook"));
    assert_eq!(
        sample_idempotency_key(),
        format!("{SAMPLE_EVENT_ID}:{SAMPLE_SUBSCRIPTION_ID}")
    );
}

#[test]
fn demo_transport_fails_the_retry_budget_then_recovers_per_key() {
    let transport = DemoTransport::new(SAMPLE_FAILURES_BEFORE_SUCCESS);
    let headers = vec![("X-GB-Delivery".to_string(), sample_idempotency_key())];

    for attempt in 1..=SAMPLE_FAILURES_BEFORE_SUCCESS {
        let outcome = transport.deliver(SAMPLE_WEBHOOK_URL, &headers, b"{}");
        assert_eq!(outcome.status_code, 503, "attempt {attempt} is a 5xx");
    }
    let replay = transport.deliver(SAMPLE_WEBHOOK_URL, &headers, b"{}");
    assert_eq!(replay.status_code, 200, "the replay recovers on its first try");
}

fn tenant(name: &str) -> crate::office::runtime::EventTenantScope {
    crate::office::runtime::EventTenantScope::new(
        format!("org-{name}-0000-0000-0000-000000000001"),
        format!("branch-{name}-1111-1111-1111-111111111111"),
    )
    .expect("test tenant scope is always valid")
}

#[test]
fn fresh_tenant_list_and_stream_seed_the_fixture_once() {
    use crate::office::runtime::OfficeEventsRuntime;

    let runtime = OfficeEventsRuntime::new();
    let tenant_a = tenant("a");

    assert!(runtime.prepare_tenant(&tenant_a));
    assert!(runtime.prepare_tenant(&tenant_a));
    let first = runtime.dead_letters_scoped(&tenant_a);
    assert_eq!(first.len(), 1, "fresh tenant sees the deterministic dead letter");
    assert_eq!(first[0].event_id, SAMPLE_EVENT_ID);
    assert_eq!(first[0].event_type, "sheets.exported");
    assert_eq!(first[0].idempotency_key, sample_idempotency_key());
    assert_eq!(first[0].attempts, 2);

    let second = runtime.dead_letters_scoped(&tenant_a);
    assert_eq!(second.len(), 1, "repeated reads never duplicate the fixture");
    assert_eq!(second[0].idempotency_key, first[0].idempotency_key);

    let (events, _) = runtime.stream().since_scoped(0, &tenant_a);
    assert_eq!(events.len(), 1, "the fixture is in the tenant stream once");
    assert_eq!(events[0].event_id, SAMPLE_EVENT_ID);
}

#[test]
fn fixture_is_tenant_scoped_and_replay_is_independent() {
    use crate::office::runtime::OfficeEventsRuntime;

    let runtime = OfficeEventsRuntime::new();
    let tenant_a = tenant("a");
    let tenant_b = tenant("b");
    assert!(runtime.prepare_tenant(&tenant_a));
    assert!(runtime.prepare_tenant(&tenant_b));

    let key = sample_idempotency_key();
    let replay_a = runtime.replay_scoped(&tenant_a, &key);
    assert!(replay_a.is_ok(), "tenant A replays its own fixture");
    assert!(
        !replay_a.map_or(true, |result| result.deduped),
        "the first replay performs the delivery"
    );
    assert!(runtime.dead_letters_scoped(&tenant_a).is_empty());

    let letters_b = runtime.dead_letters_scoped(&tenant_b);
    assert_eq!(letters_b.len(), 1, "tenant B keeps its own copy");
    assert_eq!(letters_b[0].idempotency_key, key);
    let (events_b, _) = runtime.stream().since_scoped(0, &tenant_b);
    assert_eq!(events_b.len(), 1, "tenant B sees only its own stream copy");
    assert!(runtime
        .stream()
        .since_scoped(0, &tenant_b)
        .0
        .iter()
        .all(|event| event.event_id == SAMPLE_EVENT_ID));

    let repeated = runtime.replay_scoped(&tenant_a, &key);
    assert!(
        repeated.map_or(false, |result| result.deduped),
        "replaying the same key again is deduped"
    );
    assert!(runtime.replay_scoped(&tenant_b, &key).is_ok());
}

#[test]
fn publishing_a_test_event_reacts_without_duplicating_the_fixture() {
    use crate::office::event::DomainEvent;
    use crate::office::runtime::OfficeEventsRuntime;

    let runtime = OfficeEventsRuntime::new();
    let scope = tenant("publish");
    assert!(runtime.prepare_tenant(&scope));
    assert_eq!(runtime.dead_letters_scoped(&scope).len(), 1);
    let event = DomainEvent::new(
        "evt-publish-test",
        OfficeEventType::SheetsExported,
        "ws-test",
        "sheet-test",
        "usr-test",
    );
    let report = runtime.publish_scoped(&scope, &event, None);
    assert_eq!(report.native_enqueued, 1, "native automation received the event");
    assert_eq!(report.webhooks_attempted, 0, "no webhook URL means no HTTP");
    let letters = runtime.dead_letters_scoped(&scope);
    assert_eq!(letters.len(), 1, "fixture remains the only dead letter");

    let (events, _) = runtime.stream().since_scoped(0, &scope);
    let ids: Vec<&str> = events.iter().map(|item| item.event_id.as_str()).collect();
    assert_eq!(ids, vec![SAMPLE_EVENT_ID, "evt-publish-test"]);
}
