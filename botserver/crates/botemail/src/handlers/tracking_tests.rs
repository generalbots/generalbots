//! Read-tracking pixel injection and privacy guards (#3468/#3469).
//!
//! The pixel must land inside the document for every spelling of the closing
//! tag, and it must not exist at all when the public origin is unusable or the
//! message carries a signed payload.
use super::*;

use diesel::r2d2::{ConnectionManager, Pool};

fn state(origin: &'static str) -> Arc<AppState> {
    let manager = ConnectionManager::new("postgres://localhost/gb_test");
    let pool = Pool::builder().build_unchecked(manager);
    Arc::new(AppState {
        pool: Arc::new(pool),
        get_default_bot: Arc::new(|_conn: &mut diesel::PgConnection| {
            (Uuid::nil(), "default".to_string())
        }),
        secrets_provider: Arc::new(move |key: &str| match key {
            "email-tracking-origin" => Ok(origin.to_string()),
            "email-read-pixel" => Ok("true".to_string()),
            "email-tracking-mode" => Ok("opt-in".to_string()),
            _ => Err(format!("secret {key} is not set")),
        }),
    })
}

const TRACKING_ID: &str = "3f2504e0-4f89-11d3-9a0c-0305e82c3301";

#[test]
fn tracking_list_sql_scopes_to_the_authenticated_user() {
    let sql = tracking_list_sql("");
    assert!(
        sql.contains("JOIN user_email_accounts a ON a.id = t.account_id"),
        "listing must join the owning mailbox: {sql}"
    );
    assert!(
        sql.contains("WHERE a.user_id = $1 AND a.is_active = true"),
        "listing must filter by the authenticated owner: {sql}"
    );
    assert_eq!(
        sql.matches("a.user_id").count(),
        1,
        "the owner scope must appear exactly once: {sql}"
    );
    let owner_at = sql.find("a.user_id = $1").unwrap_or(usize::MAX);
    let page_at = sql.find("LIMIT $2 OFFSET $3").unwrap_or(0);
    assert!(
        owner_at < page_at,
        "the owner binds as $1 before the page window ($2/$3): {sql}"
    );
    for filter in [
        "",
        " AND t.is_read = true",
        " AND t.is_read = false",
        " AND t.eligible_read_count = 0 AND t.read_count > 0",
    ] {
        let scoped = tracking_list_sql(filter);
        assert!(
            scoped.contains("a.user_id = $1"),
            "filter {filter:?} dropped the owner scope: {scoped}"
        );
        assert!(
            filter.is_empty() || scoped.contains(filter),
            "filter {filter:?} was not applied: {scoped}"
        );
        assert_eq!(
            scoped.matches("$1").count(),
            1,
            "filter {filter:?} rebinds $1: {scoped}"
        );
        assert_eq!(
            scoped.matches("$2").count(),
            1,
            "filter {filter:?} rebinds $2: {scoped}"
        );
        assert_eq!(
            scoped.matches("$3").count(),
            1,
            "filter {filter:?} rebinds $3: {scoped}"
        );
        assert!(
            !scoped.contains("OR $"),
            "filter {filter:?} widened the owner scope: {scoped}"
        );
    }
}

#[test]
fn tracking_list_binds_the_owner_before_the_page_window() {
    let source = include_str!("tracking.rs");
    let list = source
        .split("pub(crate) fn list_tracking_records")
        .nth(1)
        .expect("list_tracking_records must exist in tracking.rs");
    let owner = list
        .find(".bind::<diesel::sql_types::Uuid, _>(user_id)")
        .expect("the list query must bind the authenticated user first");
    let limit = list
        .find(".bind::<diesel::sql_types::BigInt, _>(limit)")
        .expect("the list query must bind the page limit second");
    let offset = list
        .find(".bind::<diesel::sql_types::BigInt, _>(offset)")
        .expect("the list query must bind the page offset third");
    assert!(
        owner < limit && limit < offset,
        "binds must stay $1=user, $2=limit, $3=offset"
    );
}

#[test]
fn tracking_record_and_stats_queries_join_the_owner() {
    let source = include_str!("tracking.rs");
    assert!(
        source.contains("diesel::sql_query(TRACKING_RECORD_SQL)"),
        "the status query must execute the owner-scoped constant"
    );
    assert!(
        source.contains("diesel::sql_query(TRACKING_STATS_SQL)"),
        "the stats query must execute the owner-scoped constant"
    );
    assert!(
        TRACKING_RECORD_SQL.contains("JOIN user_email_accounts a ON a.id = t.account_id"),
        "status lookup must join the owning mailbox: {TRACKING_RECORD_SQL}"
    );
    assert!(
        TRACKING_RECORD_SQL
            .contains("WHERE t.tracking_id = $1 AND a.user_id = $2 AND a.is_active = true"),
        "status lookup must scope to the authenticated owner: {TRACKING_RECORD_SQL}"
    );
    assert!(
        TRACKING_STATS_SQL.contains("JOIN user_email_accounts a ON a.id = t.account_id"),
        "stats query must join the owning mailbox: {TRACKING_STATS_SQL}"
    );
    assert!(
        TRACKING_STATS_SQL.contains("WHERE a.user_id = $1 AND a.is_active = true"),
        "stats query must scope to the authenticated owner: {TRACKING_STATS_SQL}"
    );
    for sql in [TRACKING_RECORD_SQL, TRACKING_STATS_SQL] {
        assert!(
            !sql.contains("OR $"),
            "owner scope must not be widened: {sql}"
        );
        assert!(
            !sql.contains("00000000-0000-0000-0000-000000000000"),
            "owner scope must not fall back to the nil sentinel: {sql}"
        );
    }
}

/// GHSA-r5vx-4997-379x: a caller-scoped query must never regain the
/// `$1 = nil` / nil-UUID escape hatch that returned every account's rows.
#[test]
fn tracking_sql_has_no_nil_sentinel_scope() {
    let source = include_str!("tracking.rs").to_lowercase();
    for forbidden in [
        "or $1",
        "$1 = nil",
        "$1 = null",
        "or a.user_id",
        "or t.user_id",
    ] {
        assert!(
            !source.contains(forbidden),
            "tracking.rs must not reintroduce the nil sentinel scope: {forbidden}"
        );
    }
    assert!(
        !source.contains("or $1 = '00000000-0000-0000-0000-000000000000'"),
        "tracking.rs must not fall back to the nil UUID sentinel for $1"
    );
}

#[test]
fn the_pixel_is_appended_when_there_is_no_body_tag() {
    let html = inject_tracking_pixel("<p>Hello</p>", TRACKING_ID, &state("https://gb.example"))
        .unwrap_or_default();

    assert!(html.starts_with("<p>Hello</p>"));
    assert!(html.ends_with("/>"));
    assert!(html.contains("https://gb.example/api/email/tracking/pixel/"));
    assert!(html.contains(TRACKING_ID));
}

#[test]
fn the_pixel_is_inserted_before_a_lowercase_closing_tag() {
    let html = inject_tracking_pixel(
        "<html><body><p>Hi</p></body></html>",
        TRACKING_ID,
        &state("https://gb.example"),
    )
    .unwrap_or_default();

    let pixel = html.find("<img").unwrap_or(usize::MAX);
    let closing = html.find("</body>").unwrap_or(0);
    assert!(pixel < closing, "the pixel must be inside the body");
    assert!(html.ends_with("</body></html>"));
}

#[test]
fn an_uppercase_closing_tag_is_still_detected() {
    let html = inject_tracking_pixel(
        "<HTML><BODY><p>Hi</p></BODY></HTML>",
        TRACKING_ID,
        &state("https://gb.example"),
    )
    .unwrap_or_default();

    let pixel = html.find("<img").unwrap_or(usize::MAX);
    let closing = html.find("</BODY>").unwrap_or(0);
    assert!(pixel < closing);
    assert!(html.contains("</BODY></HTML>"));
}

#[test]
fn the_pixel_is_inserted_only_once() {
    let html = inject_tracking_pixel(
        "<body><p>Hi</p></body><body><p>Bye</p></body>",
        TRACKING_ID,
        &state("https://gb.example"),
    )
    .unwrap_or_default();

    assert_eq!(html.matches("<img").count(), 1);
}

#[test]
fn a_plain_http_origin_omits_tracking_entirely() {
    assert!(inject_tracking_pixel("<p>Hi</p>", TRACKING_ID, &state("http://gb.example")).is_none());
    assert!(inject_tracking_pixel("<p>Hi</p>", TRACKING_ID, &state("")).is_none());
}

#[test]
fn a_signed_payload_is_never_modified() {
    let body = "<body><p>-----BEGIN PGP MESSAGE-----</p></body>";
    assert!(inject_tracking_pixel(body, TRACKING_ID, &state("https://gb.example")).is_none());
}

#[test]
fn non_ascii_content_keeps_its_bytes_intact() {
    let body = "<body><p>Ação & coração</p></body>";
    let html = inject_tracking_pixel(body, TRACKING_ID, &state("https://gb.example"))
        .unwrap_or_default();

    assert!(html.contains("<p>Ação & coração</p>"));
    assert!(html.contains("</body>"));
}

#[test]
fn the_choice_requires_the_flag_the_origin_and_the_disclosure() {
    let state = state("https://gb.example");
    assert!(tracking_allowed(&state, None, true, true, true, "<p>Hi</p>"));
    assert!(!tracking_allowed(&state, None, false, true, true, "<p>Hi</p>"));
    assert!(!tracking_allowed(&state, None, true, false, true, "<p>Hi</p>"));
    assert!(!tracking_allowed(&state, None, true, true, false, "<p>Hi</p>"));
    assert!(!tracking_allowed(&state, None, true, true, true, ""));
    assert!(!tracking_allowed(
        &state,
        None,
        true,
        true,
        true,
        "-----BEGIN PGP MESSAGE-----"
    ));
    let no_mode = Arc::new(AppState {
        pool: state.pool.clone(),
        get_default_bot: state.get_default_bot.clone(),
        secrets_provider: Arc::new(|key: &str| match key {
            "email-tracking-origin" => Ok("https://gb.example".to_string()),
            "email-read-pixel" => Ok("true".to_string()),
            _ => Err(format!("secret {key} is not set")),
        }),
    });
    assert!(!tracking_allowed(&no_mode, None, true, true, true, "<p>Hi</p>"));
}
