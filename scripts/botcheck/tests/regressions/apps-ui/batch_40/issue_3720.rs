use super::destination::{decide, Destination, World};
use std::collections::BTreeMap;

fn params() -> BTreeMap<String, String> {
    BTreeMap::new()
}

fn machine() -> Destination {
    Destination::new("machine", "localhost", "Local engine", "")
}

fn external() -> Destination {
    Destination::new("external", "api.example.com", "OpenAI", "")
}

#[test]
fn docs_ai_allowed_destination_requires_consent_and_carries_metadata() {
    let mut world = World::new();
    let form = world.mount_form(Some(machine()), Some("internal"), "Alfa 42", "d1");
    assert_eq!(world.notice_state(form), "allowed");
    assert!(world.field(form, "destination").contains("This computer"));
    assert_eq!(world.field(form, "provider"), "Local engine");
    assert_eq!(world.field(form, "classification"), "Internal");
    assert!(world.field(form, "selection").contains("7 characters"));
    assert!(world.field(form, "status").contains("allowed"));
    assert!(world.submit_disabled(form));

    let mut withheld = params();
    assert!(world.request(form, &mut withheld));
    assert!(!withheld.contains_key("classification"));
    assert_eq!(withheld.len(), 0);

    assert!(world.accept(form));
    assert!(!world.submit_disabled(form));
    assert!(world.field(form, "status").contains("allowed"));

    let mut sent_params = params();
    assert!(!world.request(form, &mut sent_params));
    assert_eq!(
        sent_params.get("classification").map(|v| v.as_str()),
        Some("internal")
    );
    assert_eq!(
        sent_params.get("destination_scope").map(|v| v.as_str()),
        Some("machine")
    );
    assert_eq!(
        sent_params.get("destination_host").map(|v| v.as_str()),
        Some("localhost")
    );
    assert!(world
        .field(form, "status")
        .contains("Sending 7 characters"));

    let external_form = world.mount_form(Some(external()), Some("internal"), "Alfa 42", "d1");
    assert_eq!(world.notice_state(external_form), "allowed");
    assert!(world
        .field(external_form, "consent_text")
        .contains("leaves my organization's network"));
    assert!(world.accept(external_form));
    let mut external_params = params();
    assert!(!world.request(external_form, &mut external_params));
    assert_eq!(
        external_params.get("destination_scope").map(|v| v.as_str()),
        Some("external")
    );
}

#[test]
fn docs_ai_blocked_and_unknown_fail_closed() {
    let mut world = World::new();
    let blocked = world.mount_form(Some(external()), Some("confidential"), "Alfa 42", "d1");
    assert_eq!(world.notice_state(blocked), "blocked");
    assert!(world.field(blocked, "status").contains("cannot be sent"));
    assert!(world.consent_disabled(blocked));
    assert!(world.submit_disabled(blocked));
    assert!(!world.accept(blocked));
    assert!(!world.consent_checked(blocked));
    assert!(world.submit_disabled(blocked));
    let mut blocked_params = params();
    assert!(world.request(blocked, &mut blocked_params));
    assert_eq!(blocked_params.len(), 0);

    let unknown = world.mount_form(None, Some("internal"), "Alfa 42", "d1");
    assert_eq!(world.notice_state(unknown), "unknown");
    assert!(world
        .field(unknown, "status")
        .contains("could not be confirmed"));
    assert!(world.submit_disabled(unknown));
    assert!(!world.accept(unknown));
    let mut unknown_params = params();
    assert!(world.request(unknown, &mut unknown_params));
    assert_eq!(unknown_params.len(), 0);

    let undeclared =
        world.mount_form(Some(machine()), Some("unknown-level"), "Alfa 42", "d1");
    assert_eq!(world.notice_state(undeclared), "blocked");
    assert_eq!(world.field(undeclared, "classification"), "Unclassified");
    assert!(!world.accept(undeclared));
    let mut undeclared_params = params();
    assert!(world.request(undeclared, &mut undeclared_params));
    assert_eq!(undeclared_params.len(), 0);

    let matrix: [(&str, [&str; 4]); 5] = [
        ("public", ["allowed", "allowed", "allowed", "unknown"]),
        ("internal", ["allowed", "allowed", "allowed", "unknown"]),
        ("confidential", ["allowed", "allowed", "blocked", "unknown"]),
        ("restricted", ["allowed", "blocked", "blocked", "unknown"]),
        ("unclassified", ["blocked", "blocked", "blocked", "unknown"]),
    ];
    let scopes = ["machine", "network", "external", "unknown"];
    for (level, expected) in matrix {
        for (index, scope) in scopes.iter().enumerate() {
            let dest = Destination::new(*scope, "", "", "");
            let decision = decide(Some(&dest), level);
            assert_eq!(
                decision.state, expected[index],
                "{level}/{scope} is {}",
                expected[index]
            );
        }
    }
}

#[test]
fn docs_ai_driver_authorization_and_independent_assistants() {
    let mut world = World::new();
    let form = world.mount_form(Some(machine()), Some("internal"), "Alfa 42", "d1");
    assert!(!world.authorize(Some("d1")));
    assert!(world.accept(form));
    let mut sent = params();
    assert!(!world.request(form, &mut sent));
    assert!(world.authorize(Some("d1")));
    assert!(!world.authorize(Some("d2")));

    let mut dual = World::new();
    let allowed = dual.mount_form(Some(machine()), Some("internal"), "First", "d1");
    let blocked = dual.mount_form(Some(external()), Some("restricted"), "Second", "d2");
    assert!(dual.accept(allowed));
    let mut allowed_params = params();
    assert!(!dual.request(allowed, &mut allowed_params));
    let mut blocked_params = params();
    assert!(dual.request(blocked, &mut blocked_params));
    assert_eq!(dual.notice_state(blocked), "blocked");
}

#[test]
fn docs_ai_selection_count_tracks_live_passage_and_resets_consent() {
    let mut world = World::new();
    let form = world.mount_form(Some(machine()), Some("internal"), "Alfa 42", "d1");
    world.edit_source(form, "Beta 99 has more characters");
    assert!(world
        .field(form, "selection")
        .contains("27 characters"));

    let mut again = World::new();
    let edit_form = again.mount_form(Some(machine()), Some("internal"), "Alfa 42", "d1");
    assert!(again.accept(edit_form));
    assert!(!again.submit_disabled(edit_form));
    again.edit_source(edit_form, "A different passage");
    assert!(!again.consent_checked(edit_form));
    assert!(again.submit_disabled(edit_form));
    let mut stale = params();
    assert!(again.request(edit_form, &mut stale));
}
