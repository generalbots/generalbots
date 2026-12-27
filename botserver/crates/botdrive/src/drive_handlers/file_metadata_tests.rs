//! #4661 — Unit tests for the shared format registry and metadata endpoint.

use super::extract_file_metadata;
use super::registry::{format_by_id, registry};

fn push_u16(out: &mut Vec<u8>, value: u16) {
    out.extend_from_slice(&value.to_le_bytes());
}
fn push_u32(out: &mut Vec<u8>, value: u32) {
    out.extend_from_slice(&value.to_le_bytes());
}
fn make_zip(entries: &[(&str, &[u8], bool)]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut central = Vec::new();
    for (name, body, encrypted) in entries {
        let local_offset = out.len() as u32;
        out.extend_from_slice(b"PK\x03\x04");
        push_u16(&mut out, 20);
        push_u16(&mut out, if *encrypted { 1 } else { 0 });
        push_u16(&mut out, 0);
        push_u16(&mut out, 0);
        push_u16(&mut out, 0);
        push_u32(&mut out, 0);
        push_u32(&mut out, body.len() as u32);
        push_u32(&mut out, body.len() as u32);
        push_u16(&mut out, name.len() as u16);
        push_u16(&mut out, 0);
        out.extend_from_slice(name.as_bytes());
        out.extend_from_slice(body);

        central.extend_from_slice(b"PK\x01\x02");
        push_u16(&mut central, 20);
        push_u16(&mut central, 20);
        push_u16(&mut central, if *encrypted { 1 } else { 0 });
        push_u16(&mut central, 0);
        push_u16(&mut central, 0);
        push_u16(&mut central, 0);
        push_u32(&mut central, 0);
        push_u32(&mut central, body.len() as u32);
        push_u32(&mut central, body.len() as u32);
        push_u16(&mut central, name.len() as u16);
        push_u16(&mut central, 0);
        push_u16(&mut central, 0);
        push_u16(&mut central, 0);
        push_u16(&mut central, 0);
        push_u32(&mut central, 0);
        push_u32(&mut central, local_offset);
        central.extend_from_slice(name.as_bytes());
    }
    let cd_offset = out.len() as u32;
    let cd_size = central.len() as u32;
    out.extend_from_slice(&central);
    out.extend_from_slice(b"PK\x05\x06");
    push_u16(&mut out, 0);
    push_u16(&mut out, 0);
    push_u16(&mut out, entries.len() as u16);
    push_u16(&mut out, entries.len() as u16);
    push_u32(&mut out, cd_size);
    push_u32(&mut out, cd_offset);
    push_u16(&mut out, 0);
    out
}

#[test]
fn registry_covers_at_least_one_hundred_formats_with_required_families() {
    let reg = registry();
    assert!(reg.formats.len() >= 100, "registry must cover >= 100 formats");
    for required in [
        "7z", "rar", "tar", "gz", "tgz", "bz2", "xz", "zst", "lz4", "zip", "jar", "doc",
        "docx", "odt", "rtf", "pdf", "txt", "md", "epub", "xls", "xlsx", "ods", "csv",
        "tsv", "ppt", "pptx", "odp", "pages", "numbers", "key", "png", "jpg", "gif", "webp",
        "bmp", "tiff", "svg", "ico", "avif", "heic", "psd", "cr2", "nef", "arw", "dng",
        "mp3", "wav", "flac", "aac", "ogg", "m4a", "opus", "mp4", "m4v", "mov", "webm",
        "mkv", "avi", "ogv", "wmv", "flv", "ts", "m3u", "m3u8", "json", "xml", "yaml",
        "toml", "ini", "cfg", "conf", "html", "css", "js", "ts", "jsx", "py", "rs", "go",
        "java", "c", "cpp", "cs", "php", "rb", "sh", "bat", "ps1", "sql", "sqlite", "log",
        "env", "ttf", "otf", "woff", "woff2", "exe", "dll", "so", "dylib", "msi", "apk",
        "dmg", "bin", "elf", "eml", "msg", "ics", "vcf", "stl", "obj", "glb", "gltf",
        "fbx", "step", "dwg",
    ] {
        assert!(
            format_by_id(reg, required).is_some(),
            "registry missing format {required}"
        );
    }
    for format in &reg.formats {
        assert!(!format.name.is_empty(), "{} must have a name", format.id);
        assert!(!format.mime.is_empty(), "{} must have a MIME type", format.id);
        assert!(!format.extensions.is_empty(), "{} must have an extension", format.id);
        assert!(!format.fields.is_empty(), "{} must define metadata fields", format.id);
        assert!(
            !format.signatures.is_empty() || format.sniff.is_some(),
            "{} must define magic or sniffing rules",
            format.id
        );
        assert!(format.renderer.is_some(), "{} must declare a renderer", format.id);
    }
}

#[test]
fn text_named_zip_is_reported_as_text_and_spoofed() {
    let meta = extract_file_metadata("spoof.zip", b"this is plain text, not a zip archive");
    assert_eq!(meta["format"]["id"], "txt");
    assert_eq!(meta["detection"]["spoofed"], true);
    assert_eq!(meta["detection"]["expectedExtension"], "zip");
    assert_eq!(meta["status_code"], "metadata-ok");
    assert_eq!(meta["file"]["sha256"].as_str().map(str::len), Some(64));
}

#[test]
fn zip_metadata_lists_entries_without_extraction() {
    let bytes = make_zip(&[
        ("docs/readme.txt", b"hello", false),
        ("secret.txt", b"hidden", true),
    ]);
    let meta = extract_file_metadata("archive.zip", &bytes);
    assert_eq!(meta["format"]["id"], "zip");
    assert_eq!(meta["facts"]["archive"]["entryCount"], 2);
    assert_eq!(meta["facts"]["archive"]["totalUncompressed"], 11);
    assert_eq!(meta["facts"]["archive"]["encrypted"], true);
    assert_eq!(meta["facts"]["archive"]["entries"][0]["name"], "docs/readme.txt");
    assert_eq!(meta["status_code"], "metadata-encrypted");
}

#[test]
fn truncated_and_corrupt_inputs_return_explicit_statuses() {
    let gz = extract_file_metadata("tiny.gz", &[0x1f, 0x8b, 0x08, 0, 0]);
    assert_eq!(gz["status_code"], "metadata-truncated");
    let corrupt_zip = extract_file_metadata("bad.zip", b"not a zip at all");
    assert_eq!(corrupt_zip["format"]["id"], "txt");
    assert_eq!(corrupt_zip["detection"]["spoofed"], true);
    let png = [0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A];
    let meta = extract_file_metadata("image.bin", &png);
    assert_eq!(meta["format"]["id"], "png");
    assert_eq!(meta["detection"]["method"], "magic");
}

#[test]
fn truncated_png_metadata_does_not_read_past_the_buffer() {
    let mut png_prefix = b"\x89PNG\r\n\x1a\n".to_vec();
    png_prefix.resize(25, 0);
    let meta = extract_file_metadata("truncated.png", &png_prefix);
    assert_eq!(meta["format"]["id"], "png");
    assert!(meta["facts"]["image"]["colorSpace"].is_null());
}

#[test]
fn unknown_binary_extension_receives_not_catalogued_metadata_card() {
    let meta = extract_file_metadata("payload.zzz", &[0x00, 0x01, 0x02, 0xff, 0xfe, 0x7f]);
    assert_eq!(meta["status_code"], "metadata-not-catalogued");
    assert!(meta["format"].is_null());
    assert_eq!(meta["file"]["size"], 6);
}
