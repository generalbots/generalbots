use super::support::{
    parse_ftl, read, regex, require_text, strip_css_comments, suite, LOCALES,
};
use super::vision_word_review::{normalize_words, WordReview};
use serde_json::{json, Value};

const TEXT: &str = "Invoice AB1O due AB1O 2026 ??";

fn digest() -> String {
    "a".repeat(64)
}

fn words_value() -> Value {
    json!([
        {"id": "p1-w0", "text": "Invoice", "confidence": 0.99, "box": {"left": 10, "top": 10, "width": 80, "height": 20}},
        {"id": "p1-w1", "text": "AB1O", "confidence": 0.42, "box": {"left": 100, "top": 10, "width": 60, "height": 20}},
        {"id": "p1-w2", "text": "due", "confidence": 0.98, "box": {"left": 170, "top": 10, "width": 40, "height": 20}},
        {"id": "p1-w3", "text": "AB1O", "confidence": 0.97, "box": {"left": 220, "top": 10, "width": 60, "height": 20}},
        {"id": "p1-w4", "text": "2026", "confidence": 0.0, "box": {"left": 290, "top": 10, "width": 50, "height": 20}},
        {"id": "p1-w5", "text": "??", "confidence": null, "box": null}
    ])
}

fn record(id: &str) -> Value {
    json!({
        "id": id,
        "kind": "ocr",
        "status": "completed",
        "text": TEXT,
        "evidence": {
            "sha256": digest(),
            "width": 600,
            "height": 800,
            "ocr_text": TEXT,
            "ocr_words": words_value()
        },
        "created_at": "2026-12-15T10:00:00Z"
    })
}

fn placeholders(text: &str) -> String {
    let mut values: Vec<String> = regex(r"\{[a-z]+\}")
        .find_iter(text)
        .map(|m| m.as_str().to_string())
        .collect();
    values.sort();
    values.join(",")
}

#[test]
fn queue_normalization_threshold_and_service_words() {
    let mut review = WordReview::new();
    let data = record("run-1");
    let words = normalize_words(&data);
    assert_eq!(words.len(), 6);
    assert_eq!(words.iter().filter(|word| word.text == "AB1O").count(), 2);
    assert_ne!(words[1].id, words[3].id);
    assert_eq!(words[1].confidence, Some(0.42));
    assert_eq!(words[4].confidence, Some(0.0));
    assert_eq!(words[5].confidence, None);
    assert!(words[5].box_.is_none());
    match words[1].box_ {
        Some(box_) => assert!((box_.x - 100.0 / 600.0).abs() < 1e-9),
        None => assert!(false, "normalized box missing"),
    }
    let key = review.state_for(&data);
    assert_eq!(review.pending_words(&words, &key).len(), 2);
    assert_eq!(
        review
            .pending_words(&words, &key)
            .iter()
            .filter(|word| word.text == "AB1O")
            .count(),
        1
    );
    assert_eq!(review.unscored_words(&words, &key).len(), 1);
    if let Some(state) = review.state_mut(&key) {
        state.threshold = 0.4;
    }
    assert_eq!(review.pending_words(&words, &key).len(), 1);
    if let Some(state) = review.state_mut(&key) {
        state.threshold = 0.6;
    }

    let server_shaped = json!({
        "id": "run-3",
        "status": "completed",
        "text": "Total 9.00",
        "words": [
            {"id": "p1-w0", "text": "Total", "bbox": {"x": 0.1, "y": 0.2, "width": 0.2, "height": 0.05}, "confidence": 0.95, "page": 1},
            {"id": "p1-w1", "text": "9.00", "bbox": {"x": 0.4, "y": 0.2, "width": 0.1, "height": 0.05}, "confidence": 0.3, "page": 1}
        ]
    });
    let from_service = normalize_words(&server_shaped);
    match from_service[1].box_ {
        Some(box_) => assert!((box_.y - 0.2).abs() < 1e-9),
        None => assert!(false, "service bbox missing"),
    }
    let service_key = review.state_for(&server_shaped);
    assert_eq!(review.pending_words(&from_service, &service_key).len(), 1);

    let no_scores = json!({
        "id": "run-4",
        "text": "Legacy AB1O",
        "words": [
            {"id": "p1-w0", "text": "Legacy", "bbox": null, "confidence": null, "page": 1},
            {"id": "p1-w1", "text": "AB1O", "bbox": null, "confidence": null, "page": 1}
        ]
    });
    review.state_for(&no_scores);
    let unscored = review.render(&no_scores);
    assert!(unscored.contains("These words have no engine score"));
}

#[test]
fn correction_trail_undo_redo_and_serialization() {
    let mut review = WordReview::new();
    let data = record("run-1");
    let key = review.state_for(&data);
    let words = normalize_words(&data);
    assert_eq!(review.pending_words(&words, &key).len(), 2);
    let entry = match review.correct_word(&key, &words, "p1-w1", "AB10") {
        Some(value) => value,
        None => {
            assert!(false, "correction missing");
            return;
        }
    };
    assert_eq!(entry.original, "AB1O");
    assert_eq!(entry.current, "AB10");
    assert_eq!(entry.digest, digest());
    assert_eq!(entry.run_id, "run-1");
    assert_eq!(review.pending_words(&words, &key).len(), 1);
    let reviewed = review.reviewed_text(&data);
    assert!(reviewed.starts_with("Invoice AB10 due AB1O 2026"), "{reviewed}");
    assert_eq!(
        review.display_of(words.get(1), &key),
        "AB10"
    );
    assert_eq!(words[1].text, "AB1O");
    let rendered = review.render(&data);
    for needle in [
        "data-vision-word-review",
        "AB10",
        "Original text",
        "Correction trail",
        "Source area: left",
        "role=\"status\" aria-live=\"polite\"",
        "1 to review",
    ] {
        assert!(rendered.contains(needle), "missing {needle}");
    }
    review.undo(&key);
    assert_eq!(review.display_of(words.get(1), &key), "AB1O");
    assert_eq!(review.pending_words(&words, &key).len(), 2);
    review.redo(&key);
    assert_eq!(review.display_of(words.get(1), &key), "AB10");
    let serialized = review.serialize(&data);
    let corrections = match serialized.get("corrections").and_then(|v| v.as_array()) {
        Some(values) => values.clone(),
        None => Vec::new(),
    };
    assert_eq!(corrections.len(), 1);
    assert_eq!(
        corrections[0].get("original").and_then(|v| v.as_str()),
        Some("AB1O")
    );
    assert_eq!(
        corrections[0].get("current").and_then(|v| v.as_str()),
        Some("AB10")
    );
    match serialized.get("engine_text").and_then(|v| v.as_str()) {
        Some(text) => assert!(text.contains("AB1O")),
        None => assert!(false, "engine_text missing"),
    }
    match serialized.get("reviewed_text").and_then(|v| v.as_str()) {
        Some(text) => assert!(text.contains("AB10")),
        None => assert!(false, "reviewed_text missing"),
    }
    assert!(serialized.get("telemetry").is_none());
    assert!(serialized.get("event").is_none());
}

#[test]
fn reopen_keeps_state_and_isolates_other_runs() {
    let mut review = WordReview::new();
    let data = record("run-1");
    let key = review.state_for(&data);
    let words = normalize_words(&data);
    review.correct_word(&key, &words, "p1-w1", "AB10");
    let reopened = record("run-1");
    let reopened_key = review.state_for(&reopened);
    assert_eq!(reopened_key, key);
    assert_eq!(
        review.display_of(normalize_words(&data).get(1), &reopened_key),
        "AB10"
    );
    assert_eq!(
        review.pending_words(&normalize_words(&data), &reopened_key).len(),
        1
    );
    let other = record("run-2");
    let other_key = review.state_for(&other);
    assert_ne!(other_key, key);
    assert_eq!(
        review.display_of(normalize_words(&other).get(1), &other_key),
        "AB1O"
    );
    assert_eq!(
        review.pending_words(&normalize_words(&other), &other_key).len(),
        2
    );
    let serialized = review.serialize(&other);
    let len = match serialized.get("corrections").and_then(|v| v.as_array()) {
        Some(values) => values.len(),
        None => 0,
    };
    assert_eq!(len, 0);
}

#[test]
fn unscored_words_and_focus_overlay() {
    let mut review = WordReview::new();
    let data = record("run-1");
    let key = review.state_for(&data);
    if let Some(state) = review.state_mut(&key) {
        state.current = Some("p1-w5".to_string());
    }
    let rendered = review.render(&data);
    assert!(rendered.contains("No source area was recorded for this word."));
    assert!(!rendered.contains("left 0%"));
    assert!(rendered.contains("Words without a score"));
    assert!(rendered.contains("??"));
    let focus = review.focus_box(&data);
    assert!(focus.hidden);
    if let Some(state) = review.state_mut(&key) {
        state.current = Some("p1-w1".to_string());
    }
    let focus = review.focus_box(&data);
    assert!(!focus.hidden);
    assert!(focus.left.ends_with('%'));
    assert!(focus.width.ends_with('%'));
}

#[test]
fn render_integration_catalogs_styles_and_telemetry() {
    let mut review = WordReview::new();
    let data = record("run-1");
    let html = review.render_analysis(&data);
    assert_eq!(regex("data-vision-word-review").find_iter(&html).count(), 1);
    let review_at = html.find("data-vision-word-review");
    let raw_at = html.find("vision-raw");
    if let (Some(review_pos), Some(raw_pos)) = (review_at, raw_at) {
        assert!(review_pos < raw_pos);
    }
    assert!(html.contains("<textarea"));
    let no_words = json!({"id": "legacy", "status": "completed"});
    let no_words_html = review.render_analysis(&no_words);
    assert!(!no_words_html.contains("data-vision-word-review"));

    let english = parse_ftl("botlib/locales/en/ui-apps-runtime.ftl");
    let keys: Vec<String> = english
        .keys()
        .filter(|key| key.starts_with("vision-word-review-"))
        .cloned()
        .collect();
    assert_eq!(keys.len(), 22);
    for locale in LOCALES {
        let catalog = parse_ftl(&format!(
            "botlib/locales/{locale}/ui-apps-runtime.ftl"
        ));
        for key in &keys {
            let value = match catalog.get(key) {
                Some(text) => text,
                None => {
                    assert!(false, "{locale} translates {key}");
                    continue;
                }
            };
            assert!(!value.trim().is_empty(), "{locale} translates {key}");
            assert!(!value.contains("auto-"), "{locale} {key} is not a machine key");
            let english_value = match english.get(key) {
                Some(text) => text,
                None => "",
            };
            assert_eq!(
                placeholders(value),
                placeholders(english_value),
                "{locale} keeps placeholders of {key}"
            );
        }
    }
    let pt = parse_ftl("botlib/locales/pt-BR/ui-apps-runtime.ftl");
    let pt_heading = match pt.get("vision-word-review-heading") {
        Some(value) => value.clone(),
        None => String::new(),
    };
    let en_heading = match english.get("vision-word-review-heading") {
        Some(value) => value.clone(),
        None => String::new(),
    };
    assert_ne!(pt_heading, en_heading);
    assert!(pt_heading.chars().count() > 10);

    let css = suite("vision/vision-word-review.css");
    require_text(&css, ".vision-word-review", "section styled");
    require_text(&css, "flex-wrap: wrap", "actions wrap");
    require_text(&css, "min-block-size: 44px", "44px touch targets");
    require_text(
        &css,
        "@container vision-content (max-width: 550px)",
        "550px container layout",
    );
    let body = strip_css_comments(&css);
    assert!(body.contains("--id-"));
    assert!(!body.contains('#'));
    let source = format!(
        "{}{}",
        read("botui/ui/suite/vision/modules/23_vision_word_review.js"),
        read("botui/ui/suite/vision/modules/23b_vision_word_review_view.js")
    );
    assert!(!regex("sendBeacon|gtag|analytics|trackEvent").is_match(&source));
    assert!(source.contains("vision-word-review-"));
}
