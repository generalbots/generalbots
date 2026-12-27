use super::*;

#[test]
fn fixture_mode_requires_an_explicit_flag_or_env() {
    assert!(!enabled_with(None, None));
    assert!(!enabled_with(Some("0"), Some("off")));
    assert!(!enabled_with(Some("no"), None));
    assert!(enabled_with(Some("1"), None));
    assert!(enabled_with(None, Some(" TRUE ")));
    assert!(enabled_with(None, Some("yes")));
    assert!(enabled_with(None, Some("on")));
}

#[test]
fn fixture_health_reports_the_local_fixture_engine() {
    let payload = health();
    assert_eq!(payload["status"], "ok");
    assert_eq!(payload["healthy"], true);
    assert_eq!(payload["engine"], "fixture");
    assert_eq!(payload["fixture"], true);
}

#[test]
fn fixture_jobs_are_deterministic_and_carry_a_local_track() {
    let request = json!({ "title": "Ambient Radio 01", "instrumental": true });
    let first = create_job(&request);
    let second = create_job(&request);
    assert_eq!(first, second);
    assert_eq!(first["status"], "queued");
    assert_eq!(first["fixture"], true);
    let job_id = first["job_id"].as_str().unwrap_or_default();
    assert!(job_id.starts_with("fixture-"), "fixture job id: {job_id}");
    assert!(job_id.len() <= 160, "fixture job id stays within API limit");

    let status = job_status(job_id);
    let status = match status {
        Some(value) => value,
        None => panic!("valid fixture job id must resolve: {job_id}"),
    };
    assert_eq!(status["status"], "succeeded");
    assert_eq!(status["fixture"], true);
    let tracks = match status["tracks"].as_array() {
        Some(tracks) => tracks,
        None => panic!("fixture job must return a tracks array"),
    };
    assert_eq!(tracks.len(), 1);
    assert_eq!(tracks[0]["title"], "Ambient Radio 01");
    assert_eq!(tracks[0]["duration"], FIXTURE_DURATION_SECONDS);
    assert_eq!(tracks[0]["fixture"], true);
    let audio_path = tracks[0]["audio_path"].as_str().unwrap_or_default();
    assert!(is_fixture_audio_path(audio_path));
    assert!(audio(audio_path).is_some(), "fixture track points at a local WAV");
}

#[test]
fn fixture_jobs_normalize_empty_and_overlong_titles() {
    let empty = create_job(&json!({}));
    let empty_id = empty["job_id"].as_str().unwrap_or_default();
    let empty_status = job_status(empty_id);
    assert_eq!(
        empty_status.as_ref().map(|value| value["tracks"][0]["title"].clone()),
        Some(json!(DEFAULT_TITLE))
    );

    let long_title = "x".repeat(200);
    let long = create_job(&json!({ "title": long_title }));
    let long_id = long["job_id"].as_str().unwrap_or_default();
    assert!(long_id.len() <= 160, "long titles are bounded in job ids");
    let long_status = job_status(long_id);
    let stored = long_status
        .as_ref()
        .and_then(|value| value["tracks"][0]["title"].as_str())
        .unwrap_or_default()
        .to_string();
    assert_eq!(stored.len(), MAX_TITLE_BYTES);
}

#[test]
fn malformed_or_unknown_fixture_jobs_are_rejected() {
    assert!(job_status("job-real").is_none());
    assert!(job_status("fixture-9-00").is_none());
    assert!(job_status("fixture-0-zz").is_none());
    assert!(job_status("fixture-0-abc").is_none());
    assert!(job_status("fixture-0-").is_none());
    assert!(job_status("fixture-x-00").is_none());
    assert!(job_status(&format!("fixture-0-{}", "00".repeat(80))).is_none());
    assert!(job_status("fixture-0-ff").is_none());
}

#[test]
fn fixture_audio_serves_embedded_wav_presets_only() {
    for index in 0..TONE_PATHS.len() {
        let path = TONE_PATHS[index];
        let bytes = match audio(path) {
            Some(bytes) => bytes,
            None => panic!("expected embedded fixture for {path}"),
        };
        assert!(bytes.starts_with(b"RIFF"), "RIFF header");
        assert_eq!(&bytes[8..12], &b"WAVE"[..]);
        assert_eq!(&bytes[12..16], &b"fmt "[..]);
        assert!(bytes.len() > 8000, "fixture WAV has audible duration");
        assert_eq!(&bytes[36..40], &b"data"[..]);
        let data_len = u32::from_le_bytes([bytes[40], bytes[41], bytes[42], bytes[43]]);
        assert_eq!(data_len as usize, bytes.len() - 44);
    }
    assert!(audio("/fixture/tone-9.wav").is_none());
    assert!(audio("/fixture/../tone-0.wav").is_none());
    assert!(audio("/music/real.wav").is_none());
    assert!(is_fixture_audio_path("/fixture/tone-0.wav"));
    assert!(!is_fixture_audio_path("/music/real.wav"));
}

#[test]
fn fixture_song_and_variation_jobs_are_deterministic_and_idempotent() {
    let song_request = super::super::payload::normalize_payload(&json!({
        "brief": "Sunny indie pop with handclaps",
        "title": "Sunny Days",
        "mode": "song",
        "lyrics": "We are alive tonight",
        "duration": 90,
    }))
    .unwrap_or_else(|error| panic!("song payload must normalize: {error}"));
    let first = create_job(&song_request);
    let second = create_job(&song_request);
    assert_eq!(first, second, "same normalized request returns the same job");
    let job_id = first["job_id"].as_str().unwrap_or_default();
    assert!(job_id.starts_with("fixture-"), "fixture job id: {job_id}");
    assert!(job_id.len() <= 160, "song fixture job id stays within API limit");
    assert_eq!(first["mode"], "song");
    assert_eq!(first["instrumental"], false);
    let status = match job_status(job_id) {
        Some(value) => value,
        None => panic!("valid song fixture job id must resolve: {job_id}"),
    };
    assert_eq!(status["mode"], "song");
    assert_eq!(status["instrumental"], false);
    let track = &status["tracks"][0];
    assert_eq!(track["title"], "Sunny Days");
    assert_eq!(track["mode"], "song");
    assert_eq!(track["instrumental"], false);
    assert_eq!(track["vocals"], true);
    assert_eq!(track["has_lyrics"], true);
    assert_eq!(track["duration"], FIXTURE_DURATION_SECONDS);
    assert_eq!(track["fixture"], true);
    let audio_path = track["audio_path"].as_str().unwrap_or_default();
    assert!(is_fixture_audio_path(audio_path));
    assert!(audio(audio_path).is_some());

    let instrumental_request = super::super::payload::normalize_payload(&json!({
        "brief": "Sunny indie pop with handclaps",
        "title": "Sunny Days",
        "mode": "instrumental",
        "lyrics": "dropped lyrics",
        "duration": 90,
    }))
    .unwrap_or_else(|error| panic!("instrumental payload must normalize: {error}"));
    let instrumental = create_job(&instrumental_request);
    let instrumental_id = instrumental["job_id"].as_str().unwrap_or_default();
    assert_ne!(job_id, instrumental_id, "mode participates in the fixture id");
    let instrumental_status = match job_status(instrumental_id) {
        Some(value) => value,
        None => panic!("valid instrumental fixture job id must resolve"),
    };
    let instrumental_track = &instrumental_status["tracks"][0];
    assert_eq!(instrumental_track["instrumental"], true);
    assert_eq!(instrumental_track["vocals"], false);
    assert_eq!(instrumental_track["has_lyrics"], false);

    let variation_request = super::super::payload::normalize_payload(&json!({
        "brief": "Same song with a soulful lead vocal",
        "title": "Sunny Days",
        "mode": "vocal_variation",
        "source_track_id": job_id,
        "lyrics": "We are alive tonight",
        "vocal_style": "soulful lead",
        "duration": 90,
    }))
    .unwrap_or_else(|error| panic!("variation payload must normalize: {error}"));
    let variation = create_job(&variation_request);
    let variation_again = create_job(&variation_request);
    assert_eq!(variation, variation_again, "variation fixture is idempotent");
    let variation_id = variation["job_id"].as_str().unwrap_or_default();
    assert_ne!(variation_id, job_id, "variation has its own deterministic id");
    assert!(variation_id.len() <= 160);
    let variation_status = match job_status(variation_id) {
        Some(value) => value,
        None => panic!("valid variation fixture job id must resolve"),
    };
    let variation_track = &variation_status["tracks"][0];
    assert_eq!(variation_status["mode"], "vocal_variation");
    assert_eq!(variation_track["mode"], "vocal_variation");
    assert_eq!(variation_track["instrumental"], false);
    assert_eq!(variation_track["vocals"], true);
    assert!(variation_track["variation_of"]
        .as_str()
        .map(|value| value.starts_with("variation-"))
        .unwrap_or(false));
}

#[test]
fn extended_fixture_ids_reject_malformed_descriptors() {
    assert!(job_status("fixture-0-i0-0000000000000000").is_none());
    assert!(job_status("fixture-0-z0-0000000000000000-00").is_none());
    assert!(job_status("fixture-0-i1-0000000000000000-00").is_none());
    assert!(job_status("fixture-0-s0-xyz-00").is_none());
    assert!(job_status("fixture-0-s0-0000000000000000-zz").is_none());
    assert!(job_status("fixture-0-s0-0000000000000000-").is_none());
    assert!(job_status(&format!(
        "fixture-0-s0-0000000000000000-{}",
        "00".repeat(80)
    ))
    .is_none());
}
