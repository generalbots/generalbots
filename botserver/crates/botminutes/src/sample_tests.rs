use super::{deterministic_id, locale_from_headers, texts_for};
use axum::http::{HeaderMap, HeaderValue};
use uuid::Uuid;

#[test]
fn deterministic_ids_are_stable_per_branch_and_label() {
    let branch = Uuid::from_u128(1);
    let other = Uuid::from_u128(2);
    assert_eq!(
        deterministic_id(branch, "meeting"),
        deterministic_id(branch, "meeting")
    );
    assert_ne!(
        deterministic_id(branch, "meeting"),
        deterministic_id(branch, "transcript")
    );
    assert_ne!(
        deterministic_id(branch, "meeting"),
        deterministic_id(other, "meeting")
    );
}

#[test]
fn fixture_texts_are_localized_and_fall_back_to_english() {
    assert_eq!(texts_for("pt-BR").meeting_title, "Reunião semanal da equipe");
    assert_eq!(texts_for("es").meeting_title, "Reunión semanal del equipo");
    assert_eq!(texts_for("ja").meeting_title, "週次チーム会議");
    assert_eq!(texts_for("en-US").meeting_title, "Weekly team meeting");
    assert_eq!(texts_for("xx-YY").meeting_title, "Weekly team meeting");
}

#[test]
fn transcript_fixture_has_two_speakers_and_actions_have_owners() {
    let text = texts_for("en-US");
    assert!(text.transcript.contains("Alex Sample:"));
    assert!(text.transcript.contains("Blair Sample:"));
    assert!(!text.meeting_title.is_empty());
    assert!(!text.action_one.is_empty());
    assert!(!text.action_two.is_empty());
}

#[test]
fn locale_headers_select_the_fixture_language() {
    let mut headers = HeaderMap::new();
    headers.insert(
        axum::http::header::ACCEPT_LANGUAGE,
        HeaderValue::from_static("pt-BR,pt;q=0.9,en;q=0.8"),
    );
    assert_eq!(locale_from_headers(&headers), "pt-BR");

    let mut explicit = HeaderMap::new();
    explicit.insert("x-gb-locale", HeaderValue::from_static("ja"));
    explicit.insert(
        axum::http::header::ACCEPT_LANGUAGE,
        HeaderValue::from_static("en-US"),
    );
    assert_eq!(locale_from_headers(&explicit), "ja");

    assert_eq!(locale_from_headers(&HeaderMap::new()), "en-US");
}
