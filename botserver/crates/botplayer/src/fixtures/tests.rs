//! Offline unit tests for the Player sample fixture (#4765). No database or
//! Drive access is needed: the fixture data and deterministic ids are pure.

use super::*;

#[test]
fn fixture_ids_are_deterministic_and_branch_scoped() {
    let first = sample_playlist_id(SAMPLE_BRANCH_ID);
    assert_eq!(first, sample_playlist_id(SAMPLE_BRANCH_ID));
    let other_branch = Uuid::from_u128(1);
    assert_ne!(first, sample_playlist_id(other_branch));
    assert_ne!(
        sample_item_id(SAMPLE_BRANCH_ID, "document"),
        sample_item_id(SAMPLE_BRANCH_ID, "audio")
    );
    assert_ne!(
        sample_event_id(SAMPLE_BRANCH_ID, "play-audio"),
        sample_event_id(SAMPLE_BRANCH_ID, "complete-video")
    );
}

#[test]
fn fixture_media_are_real_small_pdf_png_mp3_mp4_files() {
    let media = sample_media();
    assert_eq!(media.len(), 4);
    let pdf = &media[0];
    let png = &media[1];
    let mp3 = &media[2];
    let mp4 = &media[3];
    assert_eq!(pdf.mime_type, "application/pdf");
    assert!(pdf.bytes.starts_with(b"%PDF-"));
    assert_eq!(png.mime_type, "image/png");
    assert!(png.bytes.starts_with(&[0x89, b'P', b'N', b'G']));
    assert_eq!(mp3.mime_type, "audio/mpeg");
    assert!(mp3.bytes.len() > 500);
    assert!(mp3.bytes.starts_with(b"ID3") || (mp3.bytes[0] == 0xff && (mp3.bytes[1] & 0xe0) == 0xe0));
    assert_eq!(mp4.mime_type, "video/mp4");
    assert!(mp4.bytes.len() > 8);
    assert_eq!(&mp4.bytes[4..8], b"ftyp");
    for item in media {
        assert!(item.bytes.len() < 64 * 1024, "{} stays small", item.file_name);
        assert!(item.file_name.is_ascii());
    }
}

#[test]
fn fixture_playlist_covers_every_sample_media_in_order() {
    let media = sample_media();
    let mut media_paths: Vec<String> = media
        .iter()
        .map(|item| format!("{SAMPLE_MEDIA_FOLDER}{}", item.file_name))
        .collect();
    media_paths.sort();
    let mut item_paths: Vec<String> = SAMPLE_PLAYLIST_ITEMS
        .iter()
        .map(|item| item.media_path.to_string())
        .collect();
    item_paths.sort();
    assert_eq!(media_paths, item_paths, "playlist references the seeded Drive files");
    let positions: Vec<i32> = SAMPLE_PLAYLIST_ITEMS.iter().map(|item| item.position).collect();
    assert_eq!(positions, vec![0, 1, 2, 3]);
    assert_eq!(SAMPLE_PLAYLIST_VISIBILITY, "org");
    assert_eq!(SAMPLE_PLAYLIST_NAME, "Sample media");
}

#[test]
fn fixture_events_reference_playlist_items_and_cover_play_and_complete() {
    let item_keys: Vec<&str> = SAMPLE_PLAYLIST_ITEMS.iter().map(|item| item.key).collect();
    let mut types: Vec<&str> = SAMPLE_PLAYBACK_EVENTS.iter().map(|event| event.event_type).collect();
    types.sort();
    assert_eq!(types, vec!["complete", "play"]);
    for event in &SAMPLE_PLAYBACK_EVENTS {
        assert!(item_keys.contains(&event.item_key), "event points at an existing item");
        let item = SAMPLE_PLAYLIST_ITEMS
            .iter()
            .find(|item| item.key == event.item_key)
            .map(|item| item.media_path)
            .unwrap_or("");
        assert_eq!(event.media_path, item, "event media path matches its item");
        assert!(event.position_seconds >= 0);
    }
}
