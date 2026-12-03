//! #3175 — every file keyword sink builds its keys through the checked
//! builders (`checked_key_for` / `checked_key_prefix`), which refuse a path
//! that would leave the bot's Drive directory. The infallible `key_for` stays
//! available only for call sites outside these keywords; it swallows a refusal
//! into a poison key, which is safe but silent. This guard fails if a keyword
//! goes back to it.

const DRIVE_SINK_SOURCES: [(&str, &str); 7] = [
    ("basic_io", include_str!("basic_io.rs")),
    ("copy_move", include_str!("copy_move.rs")),
    ("transfer", include_str!("transfer.rs")),
    ("archive", include_str!("archive.rs")),
    ("create", include_str!("create.rs")),
    ("create_shortcut", include_str!("create_shortcut.rs")),
    ("pdf", include_str!("pdf.rs")),
];

#[test]
fn no_file_keyword_uses_the_infallible_key_builder() {
    for (name, source) in DRIVE_SINK_SOURCES {
        assert!(
            !source.contains(".key_for("),
            "{name} builds a Drive key with the unchecked builder; \
             use checked_key_for (READ/WRITE/CREATE/DELETE/COPY/MOVE/UPLOAD) \
             or checked_key_prefix (LIST)"
        );
    }
}

/// The four hostile shapes from the issue, applied to both builders a keyword
/// can use. `BotDriveLocation` is the same type every sink resolves from the
/// bot row, so this exercises the exact choke point of READ, WRITE, CREATE
/// FILE, DELETE FILE, LIST, COPY, MOVE, UPLOAD, COMPRESS and EXTRACT.
#[test]
fn the_issue_traversal_forms_are_refused_at_the_choke_point() {
    use botbasic_core::utils::{BotDriveLocation, BotDrivePathError};

    let loc = BotDriveLocation {
        bucket: "org.gborg".to_string(),
        key_prefix: "ws.gbai/bot.gbdrive/".to_string(),
        bot_prefix: "ws.gbai/".to_string(),
    };
    for hostile in [
        "../outro.gbdrive/secret.txt",
        "..%2f..%2fsecret.txt",
        "a/../../b",
    ] {
        assert!(
            loc.checked_key_for(hostile).is_err(),
            "key builder accepted {hostile}"
        );
        assert!(
            loc.checked_key_prefix(hostile).is_err(),
            "prefix builder accepted {hostile}"
        );
        assert!(
            loc.key_for(hostile).starts_with(&loc.key_prefix),
            "legacy builder escaped the prefix for {hostile}"
        );
    }
    // An absolute KEY is refused; an absolute LIST prefix only descends.
    assert!(loc.checked_key_for("//abs").is_err());
    assert_eq!(
        loc.checked_key_prefix("//abs").expect("descends"),
        "ws.gbai/bot.gbdrive/abs/"
    );
    assert_eq!(
        loc.checked_key_for("a/../../b"),
        Err(BotDrivePathError::ParentDirectory)
    );
}
