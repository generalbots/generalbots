use super::*;

fn scope() -> DriveFixtureScope {
    DriveFixtureScope {
        branch_id: Uuid::from_u128(0x7000_0000_0000_0000_0000_0000_0000_0003),
        user_id: Uuid::from_u128(0x7000_0000_0000_0000_0000_0000_0000_0010),
        org_slug: "sample".to_string(),
        branch_slug: "sample".to_string(),
        bot_name: "sample".to_string(),
        user_email: "user@sample.com".to_string(),
    }
}

#[test]
fn fixture_ids_and_tokens_are_deterministic_per_scope() {
    let a = fixture_uuid("scope-a", "star");
    let b = fixture_uuid("scope-a", "star");
    let other = fixture_uuid("scope-b", "star");
    let key = fixture_uuid("scope-a", "share");
    assert_eq!(a, b);
    assert_ne!(a, other);
    assert_ne!(a, key);
    assert_ne!(a, Uuid::nil());
    assert_eq!(fixture_token("scope-a", "public-link").len(), 32);
    assert_eq!(
        fixture_token("scope-a", "public-link"),
        fixture_token("scope-a", "public-link")
    );
    assert_ne!(
        fixture_token("scope-a", "public-link"),
        fixture_token("scope-b", "public-link")
    );
}

#[test]
fn layout_covers_folders_pdf_csv_png_share_star_and_trash() {
    let layout = build_layout(&scope()).expect("fixture layout");
    assert_eq!(layout.bucket, "sample.gborg");
    assert_eq!(layout.prefix, "sample.gbai/sample.gbdrive/");
    assert!(layout
        .folder_markers
        .iter()
        .any(|key| key == "sample.gbai/sample.gbdrive/Reports/"));
    let keys: Vec<&str> = layout.files.iter().map(|file| file.key.as_str()).collect();
    assert!(keys.contains(&"sample.gbai/sample.gbdrive/Reports/quarterly-summary.pdf"));
    assert!(keys.contains(&"sample.gbai/sample.gbdrive/Reports/quarterly-sales.csv"));
    assert!(keys.contains(&"sample.gbai/sample.gbdrive/Images/sample-chart.png"));
    assert_eq!(layout.star_key, "sample.gbai/sample.gbdrive/Reports/quarterly-sales.csv");
    assert_eq!(layout.share_key, layout.star_key);
    assert_eq!(layout.link_key, "sample.gbai/sample.gbdrive/Reports/quarterly-summary.pdf");
    assert_eq!(
        layout.trash_original,
        "sample.gbai/sample.gbdrive/Reports/archived-report.txt"
    );
    assert!(layout.trash_key.starts_with(".trash/"));
    assert!(!layout.trash_key.contains(".."));
}

#[test]
fn layout_does_not_touch_the_fiscal_fixture_folders() {
    let layout = build_layout(&scope()).expect("fixture layout");
    assert!(!layout.prefix.contains("faturas"));
    assert!(layout
        .files
        .iter()
        .all(|file| !file.key.contains("/faturas/") && !file.key.contains("/financeiro/")));
}

#[test]
fn sample_objects_are_deterministic_valid_and_pii_free() {
    let layout = build_layout(&scope()).expect("fixture layout");
    let pdf = layout
        .files
        .iter()
        .find(|file| file.file_type == "pdf")
        .map(|file| file.bytes.as_slice())
        .expect("pdf fixture");
    assert!(pdf.starts_with(b"%PDF-1.4"));
    assert!(pdf.ends_with(b"%%EOF\n"));
    let png = layout
        .files
        .iter()
        .find(|file| file.file_type == "png")
        .map(|file| file.bytes.as_slice())
        .expect("png fixture");
    assert!(png.starts_with(&[0x89, b'P', b'N', b'G']));
    let csv = layout
        .files
        .iter()
        .find(|file| file.file_type == "csv")
        .map(|file| String::from_utf8_lossy(&file.bytes).to_string())
        .expect("csv fixture");
    assert!(csv.starts_with("period,product,revenue,branch"));
    for file in &layout.files {
        let text = String::from_utf8_lossy(&file.bytes);
        assert!(!text.contains('@'), "fixture must not carry email addresses");
    }
    let again = build_layout(&scope()).expect("fixture layout rerun");
    assert_eq!(again.files.len(), layout.files.len());
    assert_eq!(again.files[0].bytes, layout.files[0].bytes);
    assert_eq!(again.trash_key, layout.trash_key);
}
