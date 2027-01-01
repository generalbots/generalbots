//! #4663 — Typed reasons for encrypted and multi-volume unsupported formats.
//! Fixtures are deterministic bytes built in memory; no server or disk state.

use super::archive_service;

#[test]
fn encrypted_and_multivolume_unsupported_formats_are_typed() {
    let mut seven = vec![0u8; 36];
    seven[..8].copy_from_slice(b"7z\xbc\xaf'\x1c\x00\x04");
    seven[20..28].copy_from_slice(&4u64.to_le_bytes());
    seven[32..36].copy_from_slice(&[0x06, 0xf1, 0x07, 0x01]);
    let summary = archive_service::summarize("locked.7z", &seven);
    assert_eq!(summary.status, "encrypted");
    assert_eq!(summary.reason.as_deref(), Some("encrypted_archive"));
    assert_eq!(
        archive_service::extract_entries("locked.7z", &seven, None)
            .err()
            .map(|err| err.code),
        Some("encrypted_archive")
    );
    let rar5 = [
        0x52, 0x61, 0x72, 0x21, 0x1a, 0x07, 0x01, 0x00, 0, 0, 0, 0, 2, 4, 0,
    ];
    let summary = archive_service::summarize("locked.rar", &rar5);
    assert_eq!(summary.status, "encrypted");
    assert_eq!(summary.capabilities.can_extract, false);
    assert_eq!(
        archive_service::extract_entries("locked.rar", &rar5, None)
            .err()
            .map(|err| err.code),
        Some("encrypted_archive")
    );
    let plain_rar = b"Rar!\x1a\x07\x01\x00";
    assert_eq!(
        archive_service::extract_entries("plain.rar", plain_rar, None)
            .err()
            .map(|err| err.code),
        Some("unsupported_format")
    );
    let multi = b"Rar!\x1a\x07\x00";
    let summary = archive_service::summarize("part1.rar", multi);
    assert_eq!(summary.reason.as_deref(), Some("multi_volume_archive"));
    assert_eq!(
        archive_service::extract_entries("part1.rar", multi, None)
            .err()
            .map(|err| err.code),
        Some("multi_volume_archive")
    );
}
