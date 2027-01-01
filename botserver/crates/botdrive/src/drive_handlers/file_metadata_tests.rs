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

fn decode_b64(text: &str) -> Vec<u8> {
    use base64::Engine as _;
    base64::engine::general_purpose::STANDARD
        .decode(text)
        .unwrap_or_default()
}

#[test]
fn seven_z_plain_encoded_and_encrypted_metadata_parity() {
    let plain = decode_b64(
        "N3q8ryccAARJlMY/ogAAAAAAAAAiAAAAAAAAANmhUoMBABxzZWNvbmQgZmlsZSBib2R5CmhlbGxvIHdvcmxkCgAAAIEzB64P0B3SfJ8/R0EtHqDWMwgy78yajCn05iX2IfX/J79cHFQlg/M9xCgDyytgCaWoimV8j2OMoiE2aUo/6MgM02KQEecwQNqO2Gwk3/P1mBxZVpuwh1KDj9yTXbaReNqcTE0A/t8OBL88NmXsdWcXeqkQCBCOcCfb0PCAAAAXBiEBCYCBAAcLAQABIwMBAQVdABAAAAyAqgoB0CyRyAAA",
    );
    let unencoded = decode_b64(
        "N3q8ryccAAR9W2kIIQAAAAAAAACqAAAAAAAAANAskcgBABxzZWNvbmQgZmlsZSBib2R5CmhlbGxvIHdvcmxkCgABBAYAAQkhAAcLAQABISEBAAwdAAgNAgkRCgG9NRDJLTsIrwAABQMOAYAZAQARRwBmAG8AbABkAGUAcgAAAGYAbwBsAGQAZQByAC8AcwBlAGMAbwBuAGQALgB0AHgAdAAAAGgAZQBsAGwAbwAuAHQAeAB0AAAAGQQAAAAAFBoBANaVjLTjmd0B1pWMtOOZ3QFUXYu045ndARUOAQAQgP1BIIC0gSCAtIEAAA==",
    );
    for (bytes, encoded) in [(plain, true), (unencoded, false)] {
        let meta = extract_file_metadata("bundle.7z", &bytes);
        assert_eq!(meta["status_code"], "metadata-ok");
        assert_eq!(meta["facts"]["archive"]["headerEncoded"], encoded);
        assert_eq!(meta["facts"]["archive"]["container"], "7z");
        assert_eq!(meta["facts"]["archive"]["entryCount"], 3);
        assert_eq!(meta["facts"]["archive"]["totalUncompressed"], 29);
        assert_eq!(meta["facts"]["archive"]["totalCompressed"], 33);
        assert_eq!(meta["facts"]["archive"]["encrypted"], false);
        assert!(meta["facts"]["archive"]["topLevelNames"]
            .as_array()
            .is_some_and(|names| names.iter().any(|name| name == "folder")));
    }
    let encrypted_header = decode_b64(
        "N3q8ryccAASqKwrg0AAAAAAAAAA+AAAAAAAAADPXuz7NZbZHefnXGayarr4GXf5mBRlc16Nqb99L9DdxybG1nL8pfG2T5YBaZz6nOZUCAkbK15kGGNNtkYWIwU9uEgsGpNOEjsNuJ37RbKVcBMC+cLDl3XHuZ1+TN2FBRzTEd+wmqRkcNNx9AkzTMvjtyOEh/32LIsn0OBhY4l3fnlAFjAhnABSx92sAYBFThl0R3BTd5UujJj8IoB8g3lvm8MykT9lSQHN+bpjS/LQ+WvhASd69Z5Q03tIL6sjDErKnDkyM9RVs0xdC1SoJdYkrNSLzFwYwAQmAoAAHCwEAAiQG8QcBElMPEQYSmuSfdMYm+YWiD2lrcyMDAQEFXQAQAAABAAyAn4DKCgFWm0THAAA=",
    );
    let meta = extract_file_metadata("locked.7z", &encrypted_header);
    assert_eq!(meta["status_code"], "metadata-encrypted");
    assert_eq!(meta["facts"]["archive"]["encrypted"], true);
    assert_eq!(meta["facts"]["archive"]["warning"], "7z-header-encrypted");
    let encrypted_data = decode_b64(
        "N3q8ryccAASTNRplEAAAAAAAAABqAAAAAAAAAK4kWxdRL+foTBvcPI7v4SdB1VLbAQQGAAEJEAAHCwEAAiQG8QcBElMPh0qvDbeYYyQ43X1AkKqu4SEhAQABAAwQDAAICgEtOwivAAAFARkBABEVAGgAZQBsAGwAbwAuAHQAeAB0AAAAFAoBAK++Ovfomd0BFQYBACCAtIEAAA==",
    );
    let meta = extract_file_metadata("data-locked.7z", &encrypted_data);
    assert_eq!(meta["status_code"], "metadata-encrypted");
    assert_eq!(meta["facts"]["archive"]["entryCount"], 1);
    assert_eq!(meta["facts"]["archive"]["entries"][0]["name"], "hello.txt");
}

#[test]
fn rar_and_compressed_headers_expose_metadata_parity() {
    let rar = decode_b64(
        "UmFyIRoHAQAAAAAAAwEAAAAAAAAWAgIIAgwAAPFTZQAACWhlbGxvLnR4dEFBQUFBQUFBAAAAABICAAMAAADxU2UAAAZmb2xkZXIAAAAAIQIDAgoCFAAA8VNlAAARZm9sZGVyL3NlY3JldC50eHQCAUFBQUFBQUFBQUEAAAAAAgUA",
    );
    let meta = extract_file_metadata("bundle.rar", &rar);
    assert_eq!(meta["status_code"], "metadata-encrypted");
    assert_eq!(meta["facts"]["archive"]["entryCount"], 3);
    assert_eq!(meta["facts"]["archive"]["totalUncompressed"], 32);
    assert_eq!(meta["facts"]["archive"]["version"], "5");
    assert_eq!(meta["facts"]["archive"]["container"], "RAR 5");
    let rar4 = decode_b64(
        "UmFyIRoHAAAAcwAADQAAAAAAAAAAAHQAACcAAwAAAAQAAAAAAAAAAAAAPlwUAAcAAAAAAG9sZC50eHRCQkIAAH0AAAcA",
    );
    let meta = extract_file_metadata("old.rar", &rar4);
    assert_eq!(meta["status_code"], "metadata-ok");
    assert_eq!(meta["facts"]["archive"]["version"], "4");
    assert_eq!(meta["facts"]["archive"]["container"], "RAR 4");
    assert_eq!(meta["facts"]["archive"]["entryCount"], 1);
    let tgz = decode_b64(
        "H4sICAAAAAAAA2J1bmRsZS50YXIA7dU9DsIwDAVgz5yiJ4DnND/nQSSoQ0SkNAiOj4oqhi6IwS1S/S0eMtiS5Zch5VyO7dlIDgB4a98VwLJOr8SuZxcMm94TELxj6iA408d9bOdKWKXXHxqm/R+2nkJt5VpyTPUk2uP7/WN5/8YzdU50qtnO73/e/5gu5RaF/oGf85/ZBKv5v4ZHqTlq/iul1O68AGHF/msADgAA",
    );
    let meta = extract_file_metadata("bundle.tar.gz", &tgz);
    assert_eq!(meta["status_code"], "metadata-ok");
    assert_eq!(meta["facts"]["archive"]["entryCount"], 3);
    assert_eq!(meta["facts"]["archive"]["encrypted"], false);
    assert!(meta["facts"]["archive"]["topLevelNames"].is_array());

    let xz = decode_b64(
        "/Td6WFoAAATm1rRGBMAQDCEBFgAAAAAAAAAAAHuwVCgBAAtoZWxsbyB3b3JsZAoAofL/xGp/v88AASwMrpIBEB+2830BAAAAAARZWg==",
    );
    let meta = extract_file_metadata("hello.txt.xz", &xz);
    assert_eq!(meta["status_code"], "metadata-ok");
    assert_eq!(meta["facts"]["archive"]["totalUncompressed"], 12);
    assert_eq!(meta["facts"]["archive"]["blocks"], 1);
    assert_eq!(meta["facts"]["archive"]["streamCheck"], "CRC64");
    let zst = decode_b64(
        "KLUv/WQAJ0UFABJHFxlwadvQ/J8hDj7wZWFAVQOllxpFDMf/WfFkhmJ7cKyQ4xQ9b/bQBE7yzKAjpqoFFq/qw1i1GnG24KWArO1ld0ugJIvhWTJ5jnbMzzV/8oaOqUcpISKaklAArRQbAhoA/W26egAFKkhAzr+wMAZUAjocMF8AFtCCedYAkQEwoBaA4AGyDXrBggQTZwI1FBgbIFqgAQqGwgGghABICLAFOK9Y5iaABNSXZwQ=",
    );
    let meta = extract_file_metadata("bundle.tar.zst", &zst);
    assert_eq!(meta["status_code"], "metadata-ok");
    assert_eq!(meta["facts"]["archive"]["totalUncompressed"], 10240);
    assert_eq!(meta["facts"]["archive"]["streamCheck"], "XXH64");
    let bz2 = decode_b64(
        "QlpoOTFBWSZTWUhG8noAAND/hMKYCABAAf+AAACAoH/lnvAAECAIMADZoMaNGgGTIaMRpoGmBGoTIyA0AAAABFKm0mKNlGygPKAH6p6eqfqlaMzr54km0wgVi4QHPTncOhho5WaWuA5sIhwdqWBJm8H2tnESLTkN4hrrt1ISGGB7ZA0IKtC0KCAcg1LQp4HIjg0xGELADrMQUkmEt5u4jJfJwzPyZBosfpM8Dcb61oMfOw9I5FuRiWEEh34nQ/qN52Dh3O7lvm1O9oVGr46mOQ4oh/i7kinChIJCN5PQ",
    );
    let meta = extract_file_metadata("bundle.tar.bz2", &bz2);
    assert_eq!(meta["status_code"], "metadata-ok");
    assert_eq!(meta["facts"]["archive"]["compressionLevel"], 9);
    let cpio = decode_b64(
        "MDcwNzAxMDAwMDAwMDEwMDAwODFhNDAwMDAwMDAwMDAwMDAwMDAwMDAwMDAwMTAwMDAwMDAwMDAwMDAwMDIwMDAwMDAwMDAwMDAwMDAwMDAwMDAwMDAwMDAwMDAwMDAwMDAwMDA2MDAwMDAwMDBhLnR4dABoaQAAMDcwNzAxMDAwMDAwMDEwMDAwMDAwMDAwMDAwMDAwMDAwMDAwMDAwMDAwMDAwMTAwMDAwMDAwMDAwMDAwMDAwMDAwMDAwMDAwMDAwMDAwMDAwMDAwMDAwMDAwMDAwMDAwMDAwMDBiMDAwMDAwMDBUUkFJTEVSISEhAAAAAA==",
    );
    let meta = extract_file_metadata("bundle.cpio", &cpio);
    assert_eq!(meta["status_code"], "metadata-ok");
    assert_eq!(meta["facts"]["archive"]["entryCount"], 1);
    assert_eq!(meta["facts"]["archive"]["totalUncompressed"], 2);
}

#[test]
fn woff2_and_iso_volume_facts_are_exposed() {
    let mut woff2 = vec![0u8; 48];
    woff2[..4].copy_from_slice(b"wOF2");
    woff2[4..8].copy_from_slice(&[0, 1, 0, 0]);
    woff2[12..14].copy_from_slice(&12u16.to_be_bytes());
    woff2[24..26].copy_from_slice(&1u16.to_be_bytes());
    woff2[26..28].copy_from_slice(&0u16.to_be_bytes());
    let meta = extract_file_metadata("font.woff2", &woff2);
    assert_eq!(meta["status_code"], "metadata-ok");
    assert_eq!(meta["facts"]["font"]["formatVersion"], "WOFF2 1.0");
    assert_eq!(meta["facts"]["font"]["tables"], 12);

    let mut iso = vec![0u8; 33400];
    iso[32769..32774].copy_from_slice(b"CD001");
    iso[32776..32783].copy_from_slice(b"TESTSYS");
    iso[32808..32815].copy_from_slice(b"TESTVOL");
    iso[32848..32852].copy_from_slice(&123u32.to_le_bytes());
    iso[32888..32890].copy_from_slice(&1u16.to_le_bytes());
    iso[32892..32894].copy_from_slice(&1u16.to_le_bytes());
    iso[32896..32900].copy_from_slice(&2048u32.to_le_bytes());
    iso[33086..33093].copy_from_slice(b"PUBLISH");
    let meta = extract_file_metadata("disk.iso", &iso);
    assert_eq!(meta["status_code"], "metadata-ok");
    assert_eq!(meta["facts"]["archive"]["container"], "ISO 9660");
    assert_eq!(meta["facts"]["archive"]["formatVersion"], "ISO 9660");
    assert_eq!(meta["facts"]["archive"]["volumeId"], "TESTVOL");
    assert_eq!(meta["facts"]["archive"]["systemId"], "TESTSYS");
    assert_eq!(meta["facts"]["archive"]["publisher"], "PUBLISH");
    assert_eq!(meta["facts"]["archive"]["blockCount"], 123);
    assert_eq!(meta["facts"]["archive"]["blockSize"], 2048);
}
