//! Tests for the 02_zip.js port (stored-ZIP + XML helpers).

use super::zip::*;
use std::collections::BTreeMap;

#[test]
fn zip_crc_and_text_helpers() {
    assert_eq!(crc32(b"123456789"), 0xcbf4_3926);
    assert_eq!(crc32(b""), 0);
    let bom = [0xef, 0xbb, 0xbf, b'h', b'i'];
    assert_eq!(decode(&bom), "hi");
    assert_eq!(decode_entities("&lt;a&gt; &amp; &#65;"), "<a> & A");
    assert_eq!(normalize_text("  a\t\n b &amp;  c "), "a b & c");
    let xml = "<w:p><w:r><w:t> one </w:t></w:r></w:p><w:p><w:r><w:t>two</w:t></w:r></w:p>";
    assert_eq!(count_tag(xml, "p"), 2);
    assert_eq!(count_tag(xml, "t"), 2);
    assert_eq!(count_tag("<w:pPr/><p/><w:p id='1'></w:p>", "p"), 2);
    assert_eq!(count_attr("<a:rPr b=\"1\"/><a:rPr b='1'/>", "b", "1"), 2);
    assert_eq!(
        text_of(&[xml.to_string()]),
        "one two"
    );
}

#[test]
fn zip_roundtrip_central_and_local() {
    let files: &[(&str, &[u8])] = &[
        ("word/document.xml", b"<w:document><w:body/></w:document>"),
        ("xl/sharedStrings.xml", b"<sst><si><t>Product</t></si></sst>"),
    ];
    let bytes = make_stored_zip(files);
    let central = match read_stored_zip(&bytes, &Limits::default()) {
        Ok(archive) => archive,
        Err(error) => {
            assert!(false, "central zip failed: {error}");
            Archive {
                files: BTreeMap::new(),
                names: Vec::new(),
                entries: 0,
                central_offset: 0,
                local_scan: false,
            }
        }
    };
    assert_eq!(central.entries, 2);
    assert!(!central.local_scan);
    assert_eq!(central.names.len(), 2);
    assert_eq!(central.files["word/document.xml"], files[0].1.to_vec());
    assert_eq!(
        read_xml(&central.files, "xl/sharedStrings.xml").as_deref(),
        Some("<sst><si><t>Product</t></si></sst>")
    );
    assert_eq!(read_xml(&central.files, "missing.xml"), None);

    let local = match read_stored_zip_local(&bytes, &Limits::default()) {
        Ok(archive) => archive,
        Err(error) => {
            assert!(false, "local zip failed: {error}");
            central.clone()
        }
    };
    assert_eq!(local.entries, 2);
    assert!(local.local_scan);
    assert_eq!(local.names, central.names);
    assert_eq!(local.files, central.files);
}

#[test]
fn zip_rejects_broken_and_unsafe_archives() {
    let short = read_stored_zip_local(&[1, 2, 3], &Limits::default());
    assert_eq!(short, Err("not-a-zip:too-short".to_string()));
    let short_central = read_stored_zip(&[1, 2, 3], &Limits::default());
    assert_eq!(short_central, Err("not-a-zip:too-short".to_string()));

    let mut bad_sig = vec![0u8; 30];
    bad_sig[0] = 0x50;
    bad_sig[1] = 0x4b;
    bad_sig[2] = 0x03;
    bad_sig[3] = 0x04;
    let no_eocd = match read_stored_zip(&bad_sig, &Limits::default()) {
        Err(error) => error,
        Ok(_) => String::new(),
    };
    assert_eq!(no_eocd, "bad-zip:no-eocd");

    let bytes = make_stored_zip(&[("a.txt", b"hello".as_slice())]);
    let mut corrupt = bytes.clone();
    corrupt[30 + 5] ^= 0xff;
    let central_err = match read_stored_zip(&corrupt, &Limits::default()) {
        Err(error) => error,
        Ok(_) => String::new(),
    };
    assert!(central_err.starts_with("bad-zip:crc:"));
    let local_err = match read_stored_zip_local(&corrupt, &Limits::default()) {
        Err(error) => error,
        Ok(_) => String::new(),
    };
    assert!(local_err.starts_with("bad-zip:crc:"));

    let unsafe_zip = make_stored_zip(&[("../evil.txt", b"x".as_slice())]);
    let unsafe_err = match read_stored_zip_local(&unsafe_zip, &Limits::default()) {
        Err(error) => error,
        Ok(_) => String::new(),
    };
    assert_eq!(unsafe_err, "bad-zip:unsafe-name:../evil.txt");

    let limits = Limits {
        max_entries: 1,
        max_total: 1024,
        max_name: 4096,
    };
    let two = make_stored_zip(&[("a", b"1".as_slice()), ("b", b"2".as_slice())]);
    let limit_err = match read_stored_zip_local(&two, &limits) {
        Err(error) => error,
        Ok(_) => String::new(),
    };
    assert_eq!(limit_err, "limit:too-many-entries");
}
