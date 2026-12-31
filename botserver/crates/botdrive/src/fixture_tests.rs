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
    assert_eq!(
        layout.star_key,
        "sample.gbai/sample.gbdrive/Reports/quarterly-sales.csv"
    );
    assert_eq!(layout.share_key, layout.star_key);
    assert_eq!(
        layout.link_key,
        "sample.gbai/sample.gbdrive/Reports/quarterly-summary.pdf"
    );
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
        assert!(
            !text.contains('@'),
            "fixture must not carry email addresses"
        );
    }
    let again = build_layout(&scope()).expect("fixture layout rerun");
    assert_eq!(again.files.len(), layout.files.len());
    assert_eq!(again.files[0].bytes, layout.files[0].bytes);
    assert_eq!(again.trash_key, layout.trash_key);
}

/// Opt-in integration harness for #4740. It requires a dedicated local
/// database whose migrated schema already contains the synthetic branch.
/// The isolated database is disposable; no shared/live endpoint is accepted.
#[tokio::test]
#[ignore = "requires an explicitly provisioned local botdrive_fixture_* database"]
async fn local_synthetic_branch_seed_is_idempotent_across_two_runs() {
    use diesel::r2d2::{ConnectionManager, Pool};

    let database_url = std::env::var("BOTDRIVE_4740_TEST_DATABASE_URL")
        .expect("set only to a dedicated local botdrive_fixture_* database");
    let parsed = url::Url::parse(&database_url).expect("valid PostgreSQL URL");
    assert!(
        matches!(parsed.host_str(), Some("localhost" | "127.0.0.1" | "::1")),
        "test DB must be local"
    );
    assert!(
        parsed
            .path()
            .trim_start_matches('/')
            .starts_with("botdrive_fixture_"),
        "test DB name must start botdrive_fixture_"
    );
    let branch_id = std::env::var("BOTDRIVE_4740_TEST_BRANCH_ID")
        .expect("set an existing synthetic branch UUID")
        .parse::<Uuid>()
        .expect("synthetic branch UUID");
    let scope = DriveFixtureScope {
        branch_id,
        user_id: Uuid::from_u128(0x7474_0000_0000_0000_0000_0000_0000_0010),
        org_slug: "fixture-org".to_string(),
        branch_slug: "fixture-branch".to_string(),
        bot_name: "fixture-bot".to_string(),
        user_email: "fixture-user@example.invalid".to_string(),
    };
    let layout = build_layout(&scope).expect("fixture layout");
    let manager = ConnectionManager::<diesel::PgConnection>::new(database_url);
    let pool: botlib::db_pool::DbPool = Pool::builder()
        .max_size(1)
        .build(manager)
        .expect("connect to isolated local fixture database");
    {
        let mut conn = pool.get().expect("fixture DB connection");
        let branch_exists =
            diesel::sql_query("SELECT count(*) AS count FROM branches WHERE id = $1")
                .bind::<diesel::sql_types::Uuid, _>(branch_id)
                .get_result::<CountRow>(&mut conn)
                .expect("check pre-provisioned synthetic branch");
        assert_eq!(
            branch_exists.count, 1,
            "synthetic branch must exist before seeding"
        );
    }

    let drive = crate::gbarchive::fixture::FakeDrive::default();
    assert_eq!(
        fixture_row_counts(&pool, &scope),
        vec![0; 5],
        "dedicated DB must start without fixture rows"
    );
    seed_drive_fixture(&pool, &drive, &scope)
        .await
        .expect("first fixture seed");
    let first_objects = drive.keys(&layout.bucket, &layout.prefix);
    assert_eq!(
        first_objects.len(),
        7,
        "four folder markers and three files"
    );
    let first_db = fixture_row_counts(&pool, &scope);
    assert_eq!(first_db, vec![7, 1, 1, 1, 1]);

    seed_drive_fixture(&pool, &drive, &scope)
        .await
        .expect("second fixture seed");
    let second_objects = drive.keys(&layout.bucket, &layout.prefix);
    assert_eq!(second_objects, first_objects, "second seed adds no objects");
    assert_eq!(
        fixture_row_counts(&pool, &scope),
        first_db,
        "second seed adds no SQL rows"
    );
}

fn fixture_row_counts(pool: &botlib::db_pool::DbPool, scope: &DriveFixtureScope) -> Vec<i64> {
    let mut conn = pool.get().expect("fixture DB connection");
    let scope_id = scope_key(scope);
    let layout = build_layout(scope).expect("fixture layout");
    let ids = ["star", "share", "public-link", "trash"].map(|key| fixture_uuid(&scope_id, key));
    let file_count: i64 = diesel::sql_query(
        "SELECT count(*) AS count FROM drive_files WHERE branch_id = $1 AND file_path LIKE $2",
    )
    .bind::<SqlUuid, _>(scope.branch_id)
    .bind::<Text, _>(format!("{}%", layout.prefix))
    .get_result::<CountRow>(&mut conn)
    .expect("count fixture drive files")
    .count;
    let star_count: i64 =
        diesel::sql_query("SELECT count(*) AS count FROM drive_stars WHERE id = $1")
            .bind::<SqlUuid, _>(ids[0])
            .get_result::<CountRow>(&mut conn)
            .expect("count fixture stars")
            .count;
    let share_count: i64 =
        diesel::sql_query("SELECT count(*) AS count FROM drive_shares WHERE id = $1")
            .bind::<SqlUuid, _>(ids[1])
            .get_result::<CountRow>(&mut conn)
            .expect("count fixture shares")
            .count;
    let link_count: i64 =
        diesel::sql_query("SELECT count(*) AS count FROM drive_public_links WHERE id = $1")
            .bind::<SqlUuid, _>(ids[2])
            .get_result::<CountRow>(&mut conn)
            .expect("count fixture links")
            .count;
    let trash_count: i64 =
        diesel::sql_query("SELECT count(*) AS count FROM drive_trash WHERE id = $1")
            .bind::<SqlUuid, _>(ids[3])
            .get_result::<CountRow>(&mut conn)
            .expect("count fixture trash")
            .count;
    vec![file_count, star_count, share_count, link_count, trash_count]
}

#[derive(diesel::QueryableByName)]
struct CountRow {
    #[diesel(sql_type = diesel::sql_types::BigInt)]
    count: i64,
}
