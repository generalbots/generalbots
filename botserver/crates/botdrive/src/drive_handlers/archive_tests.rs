//! #4663 — Offline archive registry, safety and handler-helper regressions.
//! Fixtures are deterministic bytes built in memory; no server or disk state.

#[path = "archive_fixture.rs"]
mod fixture;

use super::archive_compress_handler::{default_zip_base, relative_archive_name};
use super::archive_format::{detect_format, format_matrix};
use super::archive_safe::*;
use super::archive_service;
use super::archive_types::*;
use super::archive_zip;

#[test]
fn format_matrix_detects_supported_and_unsupported_families_by_magic() {
    let zip = fixture::make_zip(&[("a.txt", b"hello", 0, None)]);
    assert_eq!(detect_format("a.zip", &zip).id, "zip");
    assert_eq!(detect_format("a.jar", &zip).id, "zip");
    assert_eq!(detect_format("spoof.zip", b"plain text").id, "unknown");
    let tar = fixture::make_tar(&[("a.txt", b"hi", b'0', 0o644)]);
    assert_eq!(detect_format("a.tar", &tar).id, "tar");
    assert_eq!(detect_format("a.7z", b"7z\xbc\xaf'\x1c").can_extract, false);
    assert_eq!(detect_format("a.rar", b"Rar!\x1a\x07\x00").id, "rar");
    assert_eq!(detect_format("a.gz", &[0x1f, 0x8b, 0x08, 0]).id, "gz");
    assert_eq!(detect_format("a.bz2", b"BZh9").id, "bz2");
    assert_eq!(detect_format("a.xz", &[0xfd, 0x37, 0x7a, 0x58, 0x5a, 0]).id, "xz");
    assert_eq!(detect_format("a.zst", &[0x28, 0xb5, 0x2f, 0xfd]).id, "zst");
    assert_eq!(detect_format("a.lz4", &[0x04, 0x22, 0x4d, 0x18]).id, "lz4");
    assert_eq!(detect_format("a.cab", b"MSCF").id, "cab");
    let mut iso = vec![b'0'; 32769];
    iso.extend_from_slice(b"CD001");
    assert_eq!(detect_format("a.iso", &iso).id, "iso");
    assert_eq!(detect_format("a.part1.rar", b"Rar!\x1a\x07\x00").id, "multi-volume");
    let matrix = format_matrix();
    assert!(matrix.iter().any(|spec| spec.id == "zip" && spec.can_create));
    let json = archive_service::format_matrix_json();
    assert_eq!(json["schema"], "gb.drive.archive-matrix.v1");
    assert!(json["formats"].as_array().map(|rows| rows.len()).unwrap_or(0) >= 10);
}

#[test]
fn unsafe_paths_duplicates_special_types_and_bombs_fail_closed() {
    for bad in [
        "../evil.txt",
        "/etc/passwd",
        "C:\\Windows\\system.ini",
        "\\\\server\\share\\x",
        "a//b.txt",
        "a/./b.txt",
        "a/../b.txt",
        "bad\u{0007}.txt",
    ] {
        assert!(safe_entry_path(bad, false).is_err(), "must reject {bad}");
    }
    assert_eq!(safe_entry_path("pasta/ção/arquivo.txt", false), Ok("pasta/ção/arquivo.txt".to_string()));
    assert_eq!(classify_mode(false, Some(0o120777)), "symlink");
    assert_eq!(classify_mode(false, Some(0o020644)), "device");
    assert_eq!(classify_mode(false, Some(0o104755)), "special");
    assert!(reject_special_entry("link", "symlink").is_err());
    assert!(reject_special_entry("dev", "device").is_err());

    let mut budget = ExtractionBudget::new();
    assert!(budget.accept_name("Dir/File.txt", false).is_ok());
    assert_eq!(
        budget.accept_name("dir/file.txt", false).err().map(|err| err.code),
        Some("duplicate_entry")
    );
    assert!(budget.charge(10, 10).is_ok());
    assert_eq!(budget.charge(1_000_000, 1).err().map(|err| err.code), Some("archive_bomb"));
    let mut big = ExtractionBudget::new();
    assert_eq!(
        big.charge(ARCHIVE_MAX_ENTRY_BYTES + 1, ARCHIVE_MAX_ENTRY_BYTES + 1)
            .err().map(|err| err.code),
        Some("budget_exceeded")
    );
    assert!(ratio_within_budget(150, 1));
    assert!(!ratio_within_budget(201, 1));
}

#[test]
fn zip_listing_extraction_encryption_corruption_and_traversal() {
    let zip = fixture::make_zip(&[
        ("docs/", b"", 0, None),
        ("docs/readme.txt", b"hello", 0, None),
        ("unicodé/ção.txt", b"ok", 0, None),
    ]);
    let summary = archive_service::summarize("bundle.zip", &zip);
    assert_eq!(summary.status, "ok");
    assert_eq!(summary.entry_count, 3);
    assert_eq!(summary.total_uncompressed, 7);
    assert_eq!(summary.entries[0].entry_type, "directory");
    let extracted = archive_service::extract_entries("bundle.zip", &zip, None);
    assert!(extracted.is_ok(), "valid ZIP extracts");
    if let Ok(entries) = extracted {
        let readme = entries.iter().find(|entry| entry.name == "docs/readme.txt");
        assert!(readme.map(|entry| entry.data.as_slice()) == Some(&b"hello"[..]));
    }
    let one = archive_service::read_entry("bundle.zip", &zip, "unicodé/ção.txt");
    assert!(matches!(one, Ok(entry) if entry.data == b"ok"));

    let encrypted = fixture::make_zip(&[("secret.txt", b"x", 1, None)]);
    let summary = archive_service::summarize("locked.zip", &encrypted);
    assert_eq!(summary.status, "encrypted");
    assert_eq!(
        archive_service::extract_entries("locked.zip", &encrypted, None)
            .err().map(|err| err.code),
        Some("encrypted_archive")
    );

    let traversal = fixture::make_zip(&[("../evil.txt", b"x", 0, None)]);
    assert_eq!(
        archive_service::extract_entries("evil.zip", &traversal, None)
            .err().map(|err| err.code),
        Some("traversal_blocked")
    );
    let duplicate = fixture::make_zip(&[("A.txt", b"1", 0, None), ("a.TXT", b"2", 0, None)]);
    assert_eq!(
        archive_service::extract_entries("dup.zip", &duplicate, None)
            .err().map(|err| err.code),
        Some("duplicate_entry")
    );
    let bomb = fixture::make_zip(&[("bomb.txt", b"x", 0, Some(1))]);
    assert_eq!(
        archive_service::extract_entries("bomb.zip", &bomb, None)
            .err().map(|err| err.code),
        Some("archive_bomb")
    );
    let corrupt = b"PK\x03\x04broken";
    let summary = archive_service::summarize("broken.zip", corrupt);
    assert!(summary.status == "truncated" || summary.status == "corrupt");
    assert!(archive_service::extract_entries("broken.zip", corrupt, None).is_err());
}

#[test]
fn tar_listing_extraction_and_special_entry_rejection() {
    let tar = fixture::make_tar(&[
        ("folder", b"", b'5', 0o755),
        ("folder/a.txt", b"alpha", b'0', 0o644),
        ("folder/ção.txt", b"beta", b'0', 0o644),
    ]);
    let summary = archive_service::summarize("bundle.tar", &tar);
    assert_eq!(summary.status, "ok");
    assert_eq!(summary.entry_count, 3);
    let extracted = archive_service::extract_entries("bundle.tar", &tar, None);
    assert!(extracted.is_ok(), "valid TAR extracts");
    if let Ok(entries) = extracted {
        assert!(entries.iter().any(|entry| entry.name == "folder/a.txt" && entry.data == b"alpha"));
    }
    let symlink = fixture::make_tar(&[("link", b"../outside", b'2', 0o777)]);
    assert_eq!(
        archive_service::extract_entries("link.tar", &symlink, None)
            .err().map(|err| err.code),
        Some("symlink_blocked")
    );
    let traversal = fixture::make_tar(&[("../evil.txt", b"x", b'0', 0o644)]);
    assert_eq!(
        archive_service::extract_entries("evil.tar", &traversal, None)
            .err().map(|err| err.code),
        Some("traversal_blocked")
    );
    let mut truncated = tar;
    truncated.truncate(700);
    let summary = archive_service::summarize("cut.tar", &truncated);
    assert_eq!(summary.status, "truncated");
}

#[test]
fn ar_and_cpio_list_and_extract_bounded() {
    let ar = fixture::make_ar(&[("debian-binary", b"2.0\n"), ("control.tar", b"data")]);
    let summary = archive_service::summarize("pkg.deb", &ar);
    assert_eq!(summary.format, "ar");
    assert_eq!(summary.entry_count, 2);
    let extracted = archive_service::extract_entries("pkg.deb", &ar, None);
    assert!(extracted.is_ok(), "valid ar extracts");

    let cpio = fixture::make_cpio(&[
        ("dir", b"", 0o040755),
        ("dir/a.txt", b"cpio", 0o100644),
    ]);
    let summary = archive_service::summarize("bundle.cpio", &cpio);
    assert_eq!(summary.status, "ok");
    assert_eq!(summary.entry_count, 2);
    let extracted = archive_service::extract_entries("bundle.cpio", &cpio, None);
    assert!(extracted.is_ok(), "valid cpio extracts");
    let link_cpio = fixture::make_cpio(&[("link", b"target", 0o120777)]);
    assert_eq!(
        archive_service::extract_entries("link.cpio", &link_cpio, None)
            .err().map(|err| err.code),
        Some("symlink_blocked")
    );
}

#[test]
fn compress_roundtrip_helpers_and_limits() {
    assert_eq!(default_zip_base(&["folder/a.txt".to_string()], &[]), "a.txt");
    assert_eq!(default_zip_base(&[], &["folder".to_string()]), "folder");
    assert_eq!(
        default_zip_base(&["a".to_string(), "b".to_string()], &[]),
        "archive"
    );
    assert_eq!(relative_archive_name("work/sub/a.txt", "work"), "sub/a.txt");
    assert_eq!(relative_archive_name("other/a.txt", "work"), "a.txt");
    let entries = vec![
        ("docs/".to_string(), Vec::new()),
        ("docs/a.txt".to_string(), b"alpha".to_vec()),
        ("empty.txt".to_string(), Vec::new()),
    ];
    let zip = archive_service::compress_zip(&entries);
    assert!(zip.is_ok(), "compress builds a zip");
    if let Ok(bytes) = zip {
        let summary = archive_service::summarize("out.zip", &bytes);
        assert_eq!(summary.entry_count, 3);
        let extracted = archive_service::extract_entries("out.zip", &bytes, None);
        assert!(extracted.is_ok(), "compressed zip extracts");
        if let Ok(found) = extracted {
            assert!(found.iter().any(|entry| entry.name == "docs/a.txt" && entry.data == b"alpha"));
            assert!(found.iter().any(|entry| entry.name == "empty.txt" && entry.data.is_empty()));
        }
    }
    let duplicate = vec![
        ("a.txt".to_string(), b"1".to_vec()),
        ("A.TXT".to_string(), b"2".to_vec()),
    ];
    assert_eq!(
        archive_service::compress_zip(&duplicate).err().map(|err| err.code),
        Some("duplicate_entry")
    );
    assert_eq!(
        archive_service::compress_zip(&[]).err().map(|err| err.code),
        Some("no_entries")
    );
    assert_eq!(
        archive_service::extract_entries("a.7z", b"7z\xbc\xaf'\x1c", None)
            .err().map(|err| err.code),
        Some("unsupported_format")
    );
    assert_eq!(
        archive_service::extract_entries("a.gz", &[0x1f, 0x8b, 0x08, 0], None)
            .err().map(|err| err.code),
        Some("codec_unavailable")
    );
    assert!(archive_zip::create_zip(&[("a.txt".to_string(), b"x".to_vec())]).is_ok());
}
