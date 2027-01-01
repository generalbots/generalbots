//! #4663 — Offline archive registry, safety and handler-helper regressions.
//! Fixtures are deterministic bytes built in memory; no server or disk state.

#[path = "archive_fixture.rs"]
mod fixture;

#[path = "archive_compress_fixture.rs"]
mod compressed_fixture;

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
    assert_eq!(detect_format("a.tar.gz", &[0x1f, 0x8b, 0x08, 0]).id, "tgz");
    assert_eq!(detect_format("a.bz2", b"BZh9").id, "bz2");
    assert_eq!(detect_format("a.tar.bz2", b"BZh9").id, "tbz2");
    assert_eq!(detect_format("a.xz", &[0xfd, 0x37, 0x7a, 0x58, 0x5a, 0]).id, "xz");
    assert_eq!(detect_format("a.tar.xz", &[0xfd, 0x37, 0x7a, 0x58, 0x5a, 0]).id, "txz");
    assert_eq!(detect_format("a.zst", &[0x28, 0xb5, 0x2f, 0xfd]).id, "zst");
    assert_eq!(detect_format("a.tar.zst", &[0x28, 0xb5, 0x2f, 0xfd]).id, "tzst");
    assert_eq!(detect_format("a.tzst", &[0x28, 0xb5, 0x2f, 0xfd]).id, "tzst");
    assert_eq!(detect_format("a.lz4", &[0x04, 0x22, 0x4d, 0x18]).id, "lz4");
    assert_eq!(detect_format("a.tar.lz4", &[0x04, 0x22, 0x4d, 0x18]).id, "tlz4");
    assert_eq!(detect_format("a.tlz4", &[0x04, 0x22, 0x4d, 0x18]).id, "tlz4");
    assert_eq!(detect_format("a.cab", b"MSCF").id, "cab");
    let mut iso = vec![b'0'; 32769];
    iso.extend_from_slice(b"CD001");
    assert_eq!(detect_format("a.iso", &iso).id, "iso");
    assert_eq!(detect_format("a.part1.rar", b"Rar!\x1a\x07\x00").id, "multi-volume");
    let matrix = format_matrix();
    assert!(matrix.iter().any(|spec| spec.id == "zip" && spec.can_create));
    for id in ["gz", "tgz", "bz2", "tbz2", "xz", "txz", "zst", "tzst", "lz4", "tlz4"] {
        assert!(
            matrix
                .iter()
                .any(|spec| spec.id == id && spec.can_list && spec.can_extract),
            "{id} must advertise list/extract support"
        );
    }
    assert!(matrix.iter().any(|spec| spec.id == "7z"
        && !spec.can_extract
        && spec.reason == Some("unsupported_format")));
    assert!(matrix.iter().any(|spec| spec.id == "rar"
        && !spec.can_extract
        && spec.reason == Some("unsupported_format")));
    let json = archive_service::format_matrix_json();
    assert_eq!(json["schema"], "gb.drive.archive-matrix.v1");
    assert!(matrix.iter().any(|spec| spec.id == "tzst"
        && spec.can_list
        && spec.can_extract
        && spec.extensions.contains(&"tzst")));
    assert_eq!(default_extract_folder_name("bundle.tzst"), "bundle");
    assert!(json["formats"].as_array().map(|rows| rows.len()).unwrap_or(0) >= 10);
    let formats = json["formats"].as_array();
    assert!(formats.is_some_and(|rows| rows.iter().any(|row| {
        row["id"] == "tgz" && row["canList"] == true && row["canExtract"] == true
    })));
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
    assert!(archive_zip::create_zip(&[("a.txt".to_string(), b"x".to_vec())]).is_ok());
}

#[test]
fn compressed_streams_list_extract_and_fail_closed_on_bombs() {
    let cases = [
        ("hello.txt.gz", compressed_fixture::make_stream_gzip()),
        ("hello.txt.bz2", compressed_fixture::make_stream_bzip2()),
        ("hello.txt.xz", compressed_fixture::make_stream_xz()),
        ("hello.txt.zst", compressed_fixture::make_stream_zstd()),
        ("hello.txt.lz4", compressed_fixture::make_stream_lz4()),
    ];
    for (name, bytes) in cases {
        let summary = archive_service::summarize(name, &bytes);
        assert_eq!(summary.status, "ok", "{name} summary status");
        assert!(summary.capabilities.can_list && summary.capabilities.can_extract);
        assert_eq!(summary.entry_count, 1, "{name} entry count");
        assert_eq!(summary.entries[0].name, "hello.txt", "{name} derived name");
        assert_eq!(
            summary.total_uncompressed,
            compressed_fixture::STREAM_PAYLOAD.len() as u64,
            "{name} uncompressed size"
        );
        assert_eq!(summary.total_compressed, bytes.len() as u64, "{name} compressed size");
        assert!(summary.ratio.is_some(), "{name} ratio");
        let extracted = archive_service::extract_entries(name, &bytes, None);
        assert!(extracted.is_ok(), "{name} extracts");
        if let Ok(entries) = extracted {
            assert_eq!(entries.len(), 1, "{name} extracted count");
            assert_eq!(entries[0].name, "hello.txt");
            assert_eq!(entries[0].data.as_slice(), compressed_fixture::STREAM_PAYLOAD);
        }
        let one = archive_service::read_entry(name, &bytes, "hello.txt");
        assert!(
            matches!(one, Ok(entry) if entry.data.as_slice() == compressed_fixture::STREAM_PAYLOAD),
            "{name} reads derived entry"
        );
        let missing = vec!["other.txt".to_string()];
        assert_eq!(
            archive_service::extract_entries(name, &bytes, Some(missing.as_slice()))
                .err()
                .map(|err| err.code),
            Some("no_entries"),
            "{name} missing selection"
        );
    }

    let empty_summary = archive_service::summarize("empty.gz", &[]);
    assert_eq!(empty_summary.status, "truncated");
    assert_eq!(empty_summary.reason.as_deref(), Some("truncated_archive"));
    assert_eq!(
        archive_service::extract_entries("empty.gz", &[], None)
            .err()
            .map(|err| err.code),
        Some("truncated_archive")
    );

    let broken = [0x1f, 0x8b, 0x08, 0];
    let summary = archive_service::summarize("broken.gz", &broken);
    assert!(summary.capabilities.can_extract);
    assert!(matches!(summary.status.as_str(), "truncated" | "corrupt"));
    let broken_code = archive_service::extract_entries("broken.gz", &broken, None)
        .err()
        .map(|err| err.code);
    assert!(matches!(
        broken_code,
        Some("truncated_archive") | Some("corrupt_archive")
    ));

    let broken_lz4 = [0x04, 0x22, 0x4d, 0x18, 0, 0, 0, 0, 0, 0];
    let lz4_summary = archive_service::summarize("broken.lz4", &broken_lz4);
    assert!(matches!(lz4_summary.status.as_str(), "truncated" | "corrupt"));
    assert!(archive_service::extract_entries("broken.lz4", &broken_lz4, None).is_err());
    assert_eq!(
        archive_service::extract_entries("bad.lz4", b"not-lz4-data", None)
            .err()
            .map(|err| err.code),
        Some("corrupt_archive")
    );

    let bomb = compressed_fixture::make_bomb_gzip();
    let bomb_summary = archive_service::summarize("bomb.gz", &bomb);
    assert_eq!(bomb_summary.status, "corrupt");
    assert_eq!(bomb_summary.reason.as_deref(), Some("archive_bomb"));
    assert_eq!(
        archive_service::extract_entries("bomb.gz", &bomb, None)
            .err()
            .map(|err| err.code),
        Some("archive_bomb")
    );
}

#[test]
fn compressed_tarballs_reuse_path_safety_and_tar_budgets() {
    let cases = [
        ("bundle.tar.gz", compressed_fixture::make_tar_gzip(), "tgz"),
        ("bundle.tbz2", compressed_fixture::make_tar_bzip2(), "tbz2"),
        ("bundle.txz", compressed_fixture::make_tar_xz(), "txz"),
        ("bundle.tzst", compressed_fixture::make_tar_zstd(), "tzst"),
        ("bundle.tar.lz4", compressed_fixture::make_tar_lz4(), "tlz4"),
    ];
    for (name, bytes, format_id) in cases {
        let summary = archive_service::summarize(name, &bytes);
        assert_eq!(summary.format, format_id, "{name} format");
        assert_eq!(summary.status, "ok", "{name} summary status");
        assert!(summary.capabilities.can_list && summary.capabilities.can_extract);
        assert_eq!(summary.entry_count, 3, "{name} entry count");
        assert_eq!(summary.total_uncompressed, 9, "{name} data total");
        assert_eq!(summary.total_compressed, bytes.len() as u64, "{name} compressed total");
        assert!(summary.ratio.is_some(), "{name} ratio");
        let extracted = archive_service::extract_entries(name, &bytes, None);
        assert!(extracted.is_ok(), "{name} extracts");
        if let Ok(entries) = extracted {
            assert_eq!(entries.len(), 3, "{name} extracted count");
            assert!(entries
                .iter()
                .any(|entry| entry.name == "folder" && entry.directory));
            assert!(entries
                .iter()
                .any(|entry| entry.name == "folder/a.txt" && entry.data == b"alpha"));
            assert!(entries
                .iter()
                .any(|entry| entry.name == "folder/ção.txt" && entry.data == b"beta"));
        }
        let selected = vec!["folder/a.txt".to_string()];
        let only = archive_service::extract_entries(name, &bytes, Some(selected.as_slice()));
        assert!(only.is_ok(), "{name} selected extraction");
        if let Ok(entries) = only {
            assert_eq!(entries.len(), 1);
            assert_eq!(entries[0].name, "folder/a.txt");
            assert_eq!(entries[0].data, b"alpha");
        }
        let one = archive_service::read_entry(name, &bytes, "folder/ção.txt");
        assert!(matches!(one, Ok(entry) if entry.data == b"beta"));
    }
    assert_eq!(
        archive_service::summarize("bundle.tar.bz2", &compressed_fixture::make_tar_bzip2()).format,
        "tbz2"
    );
    assert_eq!(
        archive_service::summarize("bundle.tar.xz", &compressed_fixture::make_tar_xz()).format,
        "txz"
    );
    assert_eq!(
        archive_service::summarize("bundle.tar.zst", &compressed_fixture::make_tar_zstd()).format,
        "tzst"
    );
    assert_eq!(
        archive_service::summarize("bundle.tlz4", &compressed_fixture::make_tar_lz4()).format,
        "tlz4"
    );

    assert_eq!(
        archive_service::extract_entries(
            "evil.tar.gz",
            &compressed_fixture::make_tar_traversal_gzip(),
            None
        )
        .err()
        .map(|err| err.code),
        Some("traversal_blocked")
    );
    assert_eq!(
        archive_service::extract_entries(
            "link.tar.gz",
            &compressed_fixture::make_tar_symlink_gzip(),
            None
        )
        .err()
        .map(|err| err.code),
        Some("symlink_blocked")
    );

    let mut cut = compressed_fixture::make_tar_gzip();
    cut.truncate(40);
    let summary = archive_service::summarize("cut.tar.gz", &cut);
    assert!(matches!(summary.status.as_str(), "truncated" | "corrupt"));
    assert!(archive_service::extract_entries("cut.tar.gz", &cut, None).is_err());
}
