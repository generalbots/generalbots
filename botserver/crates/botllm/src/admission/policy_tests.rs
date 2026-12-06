use super::*;
use std::time::Duration;

#[test]
fn every_bound_is_clamped_to_a_usable_value() {
    let policy = AdmissionPolicy::new(0, 0, 0, Duration::ZERO, Duration::ZERO);
    assert_eq!(policy.slots(), 1);
    assert_eq!(policy.queue_limit(WorkClass::Interactive), 1);
    assert_eq!(policy.queue_limit(WorkClass::Agent), 1);
    assert_eq!(policy.wait(WorkClass::Interactive), Duration::from_millis(1));
    assert_eq!(policy.wait(WorkClass::Agent), Duration::from_millis(1));
}

#[test]
fn a_single_slot_engine_reserves_the_slot_for_chat() {
    let policy = AdmissionPolicy::new(1, 8, 8, Duration::from_secs(1), Duration::from_secs(1));
    assert_eq!(policy.agent_capacity(), 0, "the slot is never an agent's");
    assert_eq!(policy.tenant_cap(), 1, "one person may hold the slot");
}

#[test]
fn more_slots_keep_one_for_chat() {
    let policy = AdmissionPolicy::new(4, 8, 8, Duration::from_secs(1), Duration::from_secs(1));
    assert_eq!(policy.agent_capacity(), 3);
    assert_eq!(policy.tenant_cap(), 2, "no tenant takes all four");
}

#[test]
fn classes_round_trip_their_codes() {
    for class in [WorkClass::Interactive, WorkClass::Agent] {
        assert_eq!(WorkClass::from_code(class.as_str()), Some(class));
        assert!(class.index() < WorkClass::COUNT);
    }
    assert_eq!(WorkClass::from_code("background"), Some(WorkClass::Agent));
    assert_eq!(WorkClass::from_code("batch"), None);
}

#[test]
fn the_retry_hint_is_a_quarter_of_the_wait_with_a_floor() {
    let policy = AdmissionPolicy::new(
        1,
        8,
        8,
        Duration::from_millis(20_000),
        Duration::from_millis(40),
    );
    assert_eq!(
        policy.retry_after(WorkClass::Interactive),
        Duration::from_secs(5)
    );
    assert_eq!(
        policy.retry_after(WorkClass::Agent),
        Duration::from_millis(250)
    );
}
