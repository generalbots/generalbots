use super::office_export::build_xlsx;
use super::office_zip::{
    count_tag, make_zip_stored, put_u16, read_stored_zip, read_stored_zip_local, read_u16,
    read_u32, text_of, ZipOptions, EOCD_SIG,
};

fn find_eocd(bytes: &[u8]) -> Option<usize> {
    if bytes.len() < 22 {
        return None;
    }
    let search_start = bytes.len().saturating_sub(65557);
    let mut index = bytes.len() - 22;
    loop {
        if read_u32(bytes, index) == EOCD_SIG {
            return Some(index);
        }
        if index == search_start {
            break;
        }
        index -= 1;
    }
    None
}

fn central_err(bytes: &[u8], options: &ZipOptions, label: &str) -> String {
    match read_stored_zip(bytes, options) {
        Ok(_) => {
            assert!(false, "{label}: expected central reader to reject");
            String::new()
        }
        Err(error) => error,
    }
}

fn local_err(bytes: &[u8], options: &ZipOptions, label: &str) -> String {
    match read_stored_zip_local(bytes, options) {
        Ok(_) => {
            assert!(false, "{label}: expected local reader to reject");
            String::new()
        }
        Err(error) => error,
    }
}

fn valid_xlsx() -> Vec<u8> {
    build_xlsx(&[
        vec!["A".to_string()],
        vec!["1".to_string()],
    ])
    .bytes
}

#[test]
fn fuzz_empty_and_short_inputs_fail_deterministically() {
    let inputs: Vec<Option<Vec<u8>>> = vec![
        None,
        Some(Vec::new()),
        Some(vec![0u8; 4]),
        Some(vec![0u8; 21]),
    ];
    let options = ZipOptions::default();
    for input in inputs {
        let bytes: &[u8] = match &input {
            Some(value) => value.as_slice(),
            None => &[],
        };
        let central = central_err(bytes, &options, "empty/short central");
        assert!(
            central.contains("not-a-zip"),
            "central error reads not-a-zip: {central}"
        );
        let local = local_err(bytes, &options, "empty/short local");
        assert!(
            local.contains("not-a-zip:too-short"),
            "local error reads too-short: {local}"
        );
    }
}

#[test]
fn fuzz_junk_with_local_signature_never_yields_part() {
    let mut junk = vec![0u8; 64];
    junk[0] = 0x50;
    junk[1] = 0x4b;
    junk[2] = 0x03;
    junk[3] = 0x04;
    let options = ZipOptions::default();
    let central = central_err(&junk, &options, "junk central");
    assert!(central.contains("no-eocd"), "central error: {central}");
    let local = local_err(&junk, &options, "junk local");
    assert!(local.contains("empty-name"), "local error: {local}");
}

#[test]
fn fuzz_corrupted_central_directory_is_rejected() {
    let mut bytes = valid_xlsx();
    let eocd = match find_eocd(&bytes) {
        Some(found) => found,
        None => {
            assert!(false, "valid fixture has EOCD");
            return;
        }
    };
    let central = read_u32(&bytes, eocd + 16) as usize;
    match bytes.get_mut(central) {
        Some(slot) => *slot = 0,
        None => {
            assert!(false, "central offset inside fixture");
            return;
        }
    }
    let error = central_err(&bytes, &ZipOptions::default(), "corrupted central");
    assert!(
        error.contains("central-signature"),
        "central error: {error}"
    );
}

#[test]
fn fuzz_flipped_data_byte_is_caught_by_crc() {
    let mut bytes = valid_xlsx();
    let name_length = read_u16(&bytes, 26) as usize;
    let extra_length = read_u16(&bytes, 28) as usize;
    let data_start = 30 + name_length + extra_length;
    match bytes.get_mut(data_start) {
        Some(slot) => *slot ^= 0xff,
        None => {
            assert!(false, "data start inside fixture");
            return;
        }
    }
    let error = local_err(&bytes, &ZipOptions::default(), "flipped byte");
    assert!(error.contains("bad-zip:crc"), "local error: {error}");
}

#[test]
fn fuzz_huge_declared_entry_count_is_capped() {
    let mut bytes = valid_xlsx();
    let eocd = match find_eocd(&bytes) {
        Some(found) => found,
        None => {
            assert!(false, "valid fixture has EOCD");
            return;
        }
    };
    put_u16(&mut bytes, eocd + 8, 60000);
    let options = ZipOptions {
        max_entries: 512,
        ..ZipOptions::default()
    };
    let error = central_err(&bytes, &options, "huge count");
    assert!(error.contains("too-many-entries"), "central error: {error}");
}

#[test]
fn fuzz_deflate_method_is_rejected() {
    let mut bytes = valid_xlsx();
    put_u16(&mut bytes, 8, 8);
    let error = local_err(&bytes, &ZipOptions::default(), "deflate");
    assert!(
        error.contains("unsupported-compression"),
        "local error: {error}"
    );
}

#[test]
fn fuzz_path_traversal_entry_name_is_rejected() {
    let files = vec![("../evil.xml".to_string(), b"<x/>".to_vec())];
    let bytes = make_zip_stored(&files);
    let error = local_err(&bytes, &ZipOptions::default(), "traversal");
    assert!(error.contains("unsafe-name"), "local error: {error}");
}

#[test]
fn fuzz_resource_caps_bound_work_before_allocation() {
    let valid = valid_xlsx();
    let entries = ZipOptions {
        max_entries: 1,
        ..ZipOptions::default()
    };
    let error = local_err(&valid, &entries, "max entries");
    assert!(error.contains("too-many-entries"), "entries: {error}");
    let total = ZipOptions {
        max_total_bytes: 1,
        ..ZipOptions::default()
    };
    let error = local_err(&valid, &total, "max total bytes");
    assert!(error.contains("too-much-data"), "total: {error}");
    let names = ZipOptions {
        max_name_bytes: 2,
        ..ZipOptions::default()
    };
    let error = local_err(&valid, &names, "max name bytes");
    assert!(error.contains("name-too-long"), "name: {error}");
}

#[test]
fn fuzz_xml_primitives_tolerate_hostile_strings() {
    let hostile = "\u{0000}<w:p>&amp;<w:p \u{0000}bad='1'>";
    assert_eq!(
        count_tag(hostile, "p"),
        2,
        "counts local names without crashing"
    );
    assert_eq!(count_tag("\u{0000}\u{0001}", "p"), 0, "binary junk has no tags");
    let parts = vec![
        "<w:t>a</w:t>".to_string(),
        "<a:t>b</a:t>".to_string(),
    ];
    assert_eq!(text_of(&parts), "a b", "text signature");
}
