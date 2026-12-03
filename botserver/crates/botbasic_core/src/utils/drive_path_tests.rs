//! Regression tests for #3175 — a Drive-relative path must never produce an
//! S3 key outside the bot's `key_prefix`, and the checked builders must return
//! a typed error for every traversal shape instead.

use super::*;

fn org() -> BotDriveLocation {
    resolve_bot_drive_location("cristo", Some("cristo"), Some("cristo-org"))
}

fn standalone() -> BotDriveLocation {
    resolve_bot_drive_location("beiner", None, None)
}

#[test]
fn parent_segments_are_refused() {
    let loc = org();
    for hostile in ["../outro.gbdrive/secret.txt", "a/../../b", "..", "a/.."] {
        assert_eq!(
            loc.checked_key_for(hostile),
            Err(BotDrivePathError::ParentDirectory),
            "{hostile} must be refused"
        );
    }
}

#[test]
fn encoded_traversal_is_refused() {
    let loc = org();
    for hostile in ["..%2fx", "a/%2e%2e/b", "%2E%2E%2Fx", "..%5cx", "%252e%252e/x"] {
        assert_eq!(
            loc.checked_key_for(hostile),
            Err(BotDrivePathError::EncodedTraversal),
            "{hostile} must be refused"
        );
    }
}

#[test]
fn absolute_paths_are_refused() {
    let loc = org();
    for hostile in ["//abs", "/etc/passwd", "/../x"] {
        assert_eq!(
            loc.checked_key_for(hostile),
            Err(BotDrivePathError::Absolute),
            "{hostile} must be refused"
        );
    }
}

#[test]
fn backslashes_and_control_characters_are_refused() {
    let loc = org();
    assert_eq!(
        loc.checked_key_for("a\\..\\b"),
        Err(BotDrivePathError::Backslash)
    );
    assert_eq!(
        loc.checked_key_for("a\\b"),
        Err(BotDrivePathError::Backslash)
    );
    for hostile in ["a\0b", "a\nb", "a\u{7f}b"] {
        assert_eq!(
            loc.checked_key_for(hostile),
            Err(BotDrivePathError::ControlCharacter),
            "{hostile:?} must be refused"
        );
    }
}

#[test]
fn empty_and_dot_only_paths_are_refused() {
    let loc = org();
    for hostile in ["", "   ", ".", "./"] {
        assert_eq!(
            loc.checked_key_for(hostile),
            Err(BotDrivePathError::Empty),
            "{hostile:?} must be refused"
        );
    }
}

#[test]
fn a_current_directory_segment_is_folded_away() {
    let loc = org();
    assert_eq!(
        loc.checked_key_for("a/./b").expect("plain path"),
        "cristo.gbai/cristo.gbdrive/a/b"
    );
}

#[test]
fn valid_paths_keep_the_previous_mapping() {
    let org = org();
    assert_eq!(
        org.checked_key_for("media/2026/10/a.mp4").expect("valid"),
        "cristo.gbai/cristo.gbdrive/media/2026/10/a.mp4"
    );
    let standalone = standalone();
    assert_eq!(
        standalone.checked_key_for("media/a.mp4").expect("valid"),
        "beiner.gbdrive/media/a.mp4"
    );
}

#[test]
fn a_refused_path_never_produces_a_key_outside_the_prefix() {
    let loc = org();
    let hostile = [
        "../outro.gbdrive/secret.txt",
        "../../outra-ws.gbai/outro.gbdrive/secret.txt",
        "../../../cristo.gborg/secret.txt",
        "..%2f..%2fsecret.txt",
        "a/../../b",
        "a\\..\\b",
    ];
    for path in hostile {
        let key = loc.key_for(path);
        assert!(
            key.starts_with(&loc.key_prefix),
            "key_for({path:?}) = {key} escaped {}",
            loc.key_prefix
        );
        assert_eq!(key, format!("{}{}", loc.key_prefix, REJECTED_DRIVE_KEY));
    }
    // An absolute path is refused by the checked builder and merely descends
    // in the legacy one — it must still stay under the prefix.
    let absolute = loc.key_for("//abs");
    assert!(loc.checked_key_for("//abs").is_err());
    assert!(absolute.starts_with(&loc.key_prefix), "{absolute} escaped");
}

#[test]
fn the_legacy_builder_still_tolerates_a_leading_slash() {
    let loc = org();
    assert_eq!(
        loc.key_for("/media/a.mp4"),
        "cristo.gbai/cristo.gbdrive/media/a.mp4"
    );
    assert!(loc.key_for("/media/a.mp4").starts_with(&loc.key_prefix));
}

#[test]
fn list_prefixes_stay_inside_the_bot_drive() {
    let loc = org();
    assert_eq!(loc.checked_key_prefix("").expect("root"), loc.key_prefix);
    assert_eq!(loc.checked_key_prefix("/").expect("root"), loc.key_prefix);
    assert_eq!(
        loc.checked_key_prefix("media").expect("dir"),
        "cristo.gbai/cristo.gbdrive/media/"
    );
    assert_eq!(
        loc.checked_key_prefix("/media/").expect("dir"),
        "cristo.gbai/cristo.gbdrive/media/"
    );
    for hostile in ["../outro.gbdrive", "..%2f", "/../outro.gbdrive"] {
        assert!(
            loc.checked_key_prefix(hostile).is_err(),
            "{hostile} must be refused as a LIST prefix"
        );
    }
}
