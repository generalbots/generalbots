use super::{count_words, normalize_language, validate_transcript};
use axum::http::StatusCode;

#[test]
fn language_tags_are_normalized_to_catalogues() {
    assert_eq!(normalize_language(None), "pt-BR");
    assert_eq!(normalize_language(Some("")), "pt-BR");
    assert_eq!(normalize_language(Some("en")), "en-US");
    assert_eq!(normalize_language(Some("pt_BR")), "pt-BR");
    assert_eq!(normalize_language(Some("zh-CN")), "zh-CN");
    assert_eq!(normalize_language(Some("de-AT")), "de");
    assert_eq!(normalize_language(Some("unknown")), "pt-BR");
}

#[test]
fn word_count_ignores_extra_whitespace() {
    assert_eq!(count_words("  one two\n three  "), 3);
    assert_eq!(count_words("   "), 0);
}

#[test]
fn transcript_validation_rejects_empty_content_and_bad_meeting_id() {
    let ok = validate_transcript(
        "00000000-0000-0000-0000-000000000001",
        " one two ",
        Some("en"),
    );
    let (meeting, content, language, words) = ok.expect("valid transcript");
    assert_eq!(meeting.to_string(), "00000000-0000-0000-0000-000000000001");
    assert_eq!(content, "one two");
    assert_eq!(language, "en-US");
    assert_eq!(words, 2);

    let err = validate_transcript("not-a-uuid", "x", None).err();
    assert_eq!(err.map(|(status, _)| status), Some(StatusCode::BAD_REQUEST));
    let err = validate_transcript(
        "00000000-0000-0000-0000-000000000001",
        "   ",
        None,
    )
    .err();
    assert_eq!(err.map(|(status, _)| status), Some(StatusCode::BAD_REQUEST));
}
