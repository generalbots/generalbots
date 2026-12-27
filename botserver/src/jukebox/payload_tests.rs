use super::*;

#[test]
fn instrumental_radio_keeps_lyrics_empty_and_clamps_duration() {
    let payload = json!({
        "title": "  Ambient Radio 01 ",
        "brief": "  warm   analog pads \n with soft piano ",
        "lyrics": "should not be sung",
        "instrumental": true,
        "duration": 9999,
    });
    let normalized = normalize_payload(&payload);
    let normalized = match normalized {
        Ok(value) => value,
        Err(error) => panic!("valid payload must normalize: {error}"),
    };
    assert_eq!(normalized["mode"], "instrumental");
    assert_eq!(normalized["instrumental"], true);
    assert_eq!(normalized["vocals"], false);
    assert_eq!(normalized["lyrics"], "");
    assert_eq!(normalized["brief"], "warm analog pads with soft piano");
    assert_eq!(normalized["description"], "warm analog pads with soft piano");
    assert_eq!(normalized["prompt"], "warm analog pads with soft piano");
    assert_eq!(normalized["duration"], MAX_DURATION);
    assert_eq!(normalized["title"], "Ambient Radio 01");
    assert_eq!(normalize_payload(&normalized), Ok(normalized.clone()));
}

#[test]
fn song_from_brief_preserves_lyrics_and_uses_safe_defaults() {
    let payload = json!({
        "description": "A bright summer pop anthem",
        "lyrics": "  Sun on the water\nWe sing together  ",
        "duration": "4",
        "mode": "song"
    });
    let normalized = match normalize_payload(&payload) {
        Ok(value) => value,
        Err(error) => panic!("song payload must normalize: {error}"),
    };
    assert_eq!(normalized["mode"], "song");
    assert_eq!(normalized["instrumental"], false);
    assert_eq!(normalized["vocals"], true);
    assert_eq!(normalized["lyrics"], "Sun on the water\nWe sing together");
    assert_eq!(normalized["brief"], "A bright summer pop anthem");
    assert_eq!(normalized["duration"], MIN_DURATION);
    assert_eq!(normalized["title"], "A bright summer pop anthem");
    assert_eq!(normalize_payload(&normalized), Ok(normalized.clone()));
}

#[test]
fn brief_only_without_mode_defaults_to_song_and_accepts_aliases() {
    let payload = json!({ "prompt": "  jazzy  night  drive " });
    let normalized = match normalize_payload(&payload) {
        Ok(value) => value,
        Err(error) => panic!("brief payload must normalize: {error}"),
    };
    assert_eq!(normalized["mode"], "song");
    assert_eq!(normalized["instrumental"], false);
    assert_eq!(normalized["vocals"], true);
    assert_eq!(normalized["brief"], "jazzy night drive");
    assert_eq!(normalized["duration"], DEFAULT_DURATION);

    let alias = json!({ "kind": "inst", "idea": "rainy lofi" });
    let aliased = match normalize_payload(&alias) {
        Ok(value) => value,
        Err(error) => panic!("alias payload must normalize: {error}"),
    };
    assert_eq!(aliased["mode"], "instrumental");
    assert_eq!(aliased["instrumental"], true);
    assert_eq!(aliased["lyrics"], "");
}

#[test]
fn vocal_variation_keeps_source_and_vocal_style() {
    let payload = json!({
        "brief": "Same melody with a soulful lead",
        "mode": "vocal-variation",
        "source_track_id": " fixture-track-1 ",
        "lyrics": "  Hold me close  ",
        "vocal_style": "  soulful   alto ",
        "duration": 120
    });
    let normalized = match normalize_payload(&payload) {
        Ok(value) => value,
        Err(error) => panic!("variation payload must normalize: {error}"),
    };
    assert_eq!(normalized["mode"], "vocal_variation");
    assert_eq!(normalized["instrumental"], false);
    assert_eq!(normalized["vocals"], true);
    assert_eq!(normalized["vocal_variation"], true);
    assert_eq!(normalized["variation_of"], "fixture-track-1");
    assert_eq!(normalized["source_track_id"], "fixture-track-1");
    assert_eq!(normalized["lyrics"], "Hold me close");
    assert_eq!(normalized["vocal_style"], "soulful alto");
    assert_eq!(normalized["duration"], 120);
    let prompt = normalized["prompt"].as_str().unwrap_or_default();
    assert!(prompt.contains("soulful alto"), "prompt: {prompt}");
    assert_eq!(normalize_payload(&normalized), Ok(normalized.clone()));
}

#[test]
fn variation_without_source_or_brief_gets_a_stable_default_style() {
    let payload = json!({ "variation_of": "", "vocal_variation": true, "brief": "Soft R&B" });
    let normalized = match normalize_payload(&payload) {
        Ok(value) => value,
        Err(error) => panic!("variation payload must normalize: {error}"),
    };
    assert_eq!(normalized["mode"], "vocal_variation");
    assert_eq!(normalized["vocal_style"], "expressive lead vocal");
    assert_eq!(normalized["variation_of"], Value::Null);
}

#[test]
fn non_object_payload_is_rejected() {
    assert_eq!(
        normalize_payload(&json!(["not", "an", "object"])),
        Err("Invalid music generation request".to_string())
    );
    assert_eq!(
        normalize_payload(&json!("text")),
        Err("Invalid music generation request".to_string())
    );
}

#[test]
fn overlong_brief_lyrics_and_title_are_bounded() {
    let payload = json!({
        "brief": "b".repeat(MAX_BRIEF_CHARS + 50),
        "lyrics": "l".repeat(MAX_LYRICS_CHARS + 50),
        "title": "t".repeat(MAX_TITLE_CHARS + 50),
        "mode": "song"
    });
    let normalized = match normalize_payload(&payload) {
        Ok(value) => value,
        Err(error) => panic!("bounded payload must normalize: {error}"),
    };
    assert_eq!(normalized["brief"].as_str().map(str::len), Some(MAX_BRIEF_CHARS));
    assert_eq!(normalized["lyrics"].as_str().map(str::len), Some(MAX_LYRICS_CHARS));
    assert_eq!(normalized["title"].as_str().map(str::len), Some(MAX_TITLE_CHARS));
}
