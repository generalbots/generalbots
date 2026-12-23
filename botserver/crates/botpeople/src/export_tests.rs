use super::*;

fn sample() -> DirectoryContact {
    DirectoryContact {
        id: Uuid::nil(),
        first_name: Some("José".to_string()),
        last_name: Some("O\"Brien, Jr".to_string()),
        email: Some("jose@example.com".to_string()),
        phone: None,
        mobile: None,
        company: Some("Acme, Inc".to_string()),
        job_title: Some("Head of \"Ops\"".to_string()),
        source: Some("import".to_string()),
        status: "active".to_string(),
        tags: Some(vec![
            Some("vip".to_string()),
            Some("line\nbreak".to_string()),
            None,
        ]),
        owner_id: None,
        address_line1: None,
        address_line2: None,
        city: Some("São Paulo".to_string()),
        state: None,
        postal_code: None,
        country: Some("BR".to_string()),
        notes: Some("first line\nsecond line".to_string()),
        custom_fields: Some(serde_json::json!({ "tier": 2 })),
        created_at: chrono::DateTime::from_timestamp(1_700_000_000, 0).expect("fixed timestamp"),
        updated_at: chrono::DateTime::from_timestamp(1_700_000_000, 0).expect("fixed timestamp"),
    }
}

#[test]
fn csv_field_quotes_comma_quote_and_newline() {
    assert_eq!(csv_field("+551234"), "\"'+551234\"");
    assert_eq!(csv_field(" =1,2"), "\"' =1,2\"");
    assert_eq!(csv_field("plain"), "\"plain\"");
    assert_eq!(csv_field("a,b"), "\"a,b\"");
    assert_eq!(csv_field("say \"hi\""), "\"say \"\"hi\"\"\"");
    assert_eq!(csv_field("line1\nline2"), "\"line1\nline2\"");
    assert_eq!(csv_field("crlf\r\n"), "\"crlf\r\n\"");
    assert_eq!(csv_field("São Paulo"), "\"São Paulo\"");
    assert_eq!(csv_field(""), "\"\"");
}

#[test]
fn header_lists_every_documented_column_with_crlf() {
    let header = csv_header();
    assert!(header.ends_with("\r\n"));
    let body = header.trim_end_matches("\r\n");
    let fields: Vec<&str> = body.split("\",\"").collect();
    assert_eq!(fields.len(), 21);
    assert_eq!(body, "\"id\",\"first_name\",\"last_name\",\"email\",\"phone\",\"mobile\",\"company\",\"job_title\",\"source\",\"status\",\"tags\",\"owner_id\",\"address_line1\",\"address_line2\",\"city\",\"state\",\"postal_code\",\"country\",\"notes\",\"created_at\",\"updated_at\"");
}

#[test]
fn row_escapes_embedded_quotes_commas_and_newlines() {
    let mut out = Vec::new();
    push_csv_row(&mut out, &sample());
    let line = String::from_utf8(out).expect("csv row is utf-8");

    assert!(line.ends_with("\r\n"));
    assert!(line.contains("\"O\"\"Brien, Jr\""));
    assert!(line.contains("\"Acme, Inc\""));
    assert!(line.contains("\"Head of \"\"Ops\"\"\""));
    assert!(line.contains("\"vip;line\nbreak\""), "tags join with ';'");
    assert!(line.contains("\"São Paulo\""));
    assert!(line.contains("\"2023-11-14T22:13:20Z\""));
    // 21 fields, each quoted, means 22 quote characters per field boundary.
    assert_eq!(line.matches("\",\"").count(), 20);
}

#[test]
fn json_record_keeps_full_detail() {
    let record = contact_json(&sample());

    assert_eq!(record["first_name"].as_str(), Some("José"));
    assert_eq!(record["tags"].clone(), serde_json::json!(["vip", "line\nbreak"]));
    assert_eq!(record["custom_fields"].clone(), serde_json::json!({ "tier": 2 }));
    assert_eq!(record["created_at"].as_str(), Some("2023-11-14T22:13:20Z"));
    assert!(record.get("pass_hash").is_none());
}

#[test]
fn zip_contains_csv_and_ndjson_in_a_fixed_order() {
    let rendered = Rendered {
        csv: b"\"id\"\r\n".to_vec(),
        json: b"{\"id\":null}\n".to_vec(),
    };
    let bytes = build_zip(&rendered).expect("zip builds");

    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(bytes)).expect("zip is readable");
    let names: Vec<String> = (0..archive.len())
        .filter_map(|index| {
            archive
                .by_index(index)
                .ok()
                .and_then(|file| file.name().ok().map(|name| name.into_owned()))
        })
        .collect();
    assert_eq!(names, vec!["contacts.csv", "people.json"]);

    let mut csv = String::new();
    {
        use std::io::Read;
        archive
            .by_name("contacts.csv")
            .expect("contacts.csv entry")
            .read_to_string(&mut csv)
            .expect("read csv");
    }
    assert_eq!(csv, "\"id\"\r\n");
}

#[test]
fn bom_is_the_utf8_marker_only() {
    assert_eq!(UTF8_BOM, &[0xEFu8, 0xBB, 0xBF][..]);
}

#[test]
fn chunk_size_stays_smaller_than_the_row_cap() {
    assert!(CHUNK > 0);
    assert!(DEFAULT_MAX_ROWS > CHUNK);
}
