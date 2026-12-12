//! Grammar contract tests for #3219.

use super::*;
use uuid::Uuid;

const KINDS: &[LinkKind] = &[
    LinkKind::Contact,
    LinkKind::Person,
    LinkKind::Deal,
    LinkKind::Lead,
    LinkKind::Account,
    LinkKind::Goal,
    LinkKind::KeyResult,
    LinkKind::Task,
    LinkKind::Ticket,
    LinkKind::Document,
    LinkKind::Message,
    LinkKind::Event,
    LinkKind::Sheet,
    LinkKind::Project,
    LinkKind::Product,
    LinkKind::Branch,
    LinkKind::Supplier,
];

#[test]
fn every_kind_round_trips_through_the_grammar() {
    let id = Uuid::new_v4().to_string();
    for kind in KINDS {
        let reference = EntityRef::new(*kind, id.clone()).expect("valid reference");
        let link = reference.link();
        assert!(link.starts_with("gb://"));
        assert_eq!(parse_link(&link), Ok(reference.clone()));
        assert_eq!(parse_subject(&link), Ok(reference.clone()));
        assert_eq!(
            parse_subject(&format!("{}:{}:{}", kind.app(), kind.as_str(), id)),
            Ok(reference.clone())
        );
        assert_eq!(
            parse_subject(&format!("{}:{}", kind.as_str(), id)),
            Ok(reference)
        );
    }
}

#[test]
fn app_mapping_is_single_and_stable() {
    let cases = [
        (LinkKind::Contact, "xrm", "person_id"),
        (LinkKind::Deal, "xrm", "deal_id"),
        (LinkKind::Goal, "goals", "okr_id"),
        (LinkKind::KeyResult, "goals", "kr_id"),
        (LinkKind::Task, "tasks", "task_id"),
        (LinkKind::Ticket, "tickets", "ticket_id"),
        (LinkKind::Document, "docs", "id"),
        (LinkKind::Event, "calendar", "event_id"),
        (LinkKind::Message, "mail", "message_id"),
    ];
    for (kind, app, param) in cases {
        assert_eq!(kind.app(), app);
        assert_eq!(kind.param(), param);
        let reference = EntityRef::new(kind, "abc-1").expect("valid reference");
        assert_eq!(
            reference.app_link(),
            format!("app://{app}?{param}=abc-1")
        );
    }
}

#[test]
fn aliases_resolve_to_the_canonical_kind() {
    let reference = parse_link("gb://opportunity/abc").expect("alias parses");
    assert_eq!(reference.kind(), LinkKind::Deal);
    assert_eq!(reference.link(), "gb://deal/abc");
    assert_eq!(
        parse_link("gb://objective/xyz").map(|r| r.kind()),
        Ok(LinkKind::Goal)
    );
}

#[test]
fn unknown_scheme_is_refused() {
    // A raw URL or path is never a gb:// link.
    for input in [
        "http://example.com/contact/1",
        "https://example.com/contact/1",
        "file:///etc/passwd",
        "app://xrm?person_id=1",
    ] {
        assert_eq!(parse_link(input), Err(LinkError::UnknownScheme), "{input}");
        // Subject form: a foreign scheme names the real problem, not "unknown
        // entity kind" (which would suggest http was a kind we might support).
        assert_eq!(
            parse_subject(input),
            Err(LinkError::UnknownScheme),
            "{input}"
        );
    }
    // Not a URL at all: no scheme to blame, so the compact form fails parsing.
    assert_eq!(
        parse_subject("/suite/xrm/xrm.html?person_id=1"),
        Err(LinkError::Malformed)
    );
    assert_eq!(parse_subject("gb:/contact/1"), Err(LinkError::UnknownKind));
}

#[test]
fn unknown_kind_and_empty_input_are_refused() {
    assert_eq!(parse_link("gb://widget/1"), Err(LinkError::UnknownKind));
    assert_eq!(parse_subject("widget:1"), Err(LinkError::UnknownKind));
    assert_eq!(parse_link(""), Err(LinkError::Empty));
    assert_eq!(parse_subject("   "), Err(LinkError::Empty));
}

#[test]
fn ids_that_could_be_a_path_or_markup_are_refused() {
    for input in [
        "gb://contact/..",
        "gb://contact/../etc/passwd",
        "gb://contact/a/b",
        "gb://contact/a?x=1",
        "gb://contact/a#frag",
        "gb://contact/a%2fb",
        "gb://contact/a b",
        "gb://contact/<script>",
    ] {
        assert!(
            parse_link(input).is_err(),
            "input should be refused: {input}"
        );
    }
}

#[test]
fn oversized_link_is_refused_before_parsing() {
    let huge = format!("gb://contact/{}", "a".repeat(MAX_LINK_LEN));
    assert_eq!(parse_link(&huge), Err(LinkError::TooLong));
    let too_long_id = "a".repeat(MAX_ID_LEN + 1);
    assert_eq!(
        EntityRef::new(LinkKind::Contact, too_long_id),
        Err(LinkError::InvalidId)
    );
}

#[test]
fn app_that_does_not_own_the_kind_is_refused() {
    assert_eq!(
        parse_subject(&format!("crm:goal:{}", Uuid::new_v4())),
        Err(LinkError::AppMismatch)
    );
    assert_eq!(
        parse_subject(&format!("goals:goal:{}", Uuid::new_v4())).map(|r| r.kind()),
        Ok(LinkKind::Goal)
    );
}

#[test]
fn unknown_id_parses_and_stays_typed() {
    // A typed but nonexistent id must be a valid reference: the resolver
    // answers "nothing found" instead of the parser crashing.
    let reference = parse_link("gb://task/00000000-0000-0000-0000-000000000099")
        .expect("unknown but well-formed id parses");
    assert_eq!(reference.kind(), LinkKind::Task);
    assert_eq!(reference.id(), "00000000-0000-0000-0000-000000000099");
}
