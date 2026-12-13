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
    assert!(sql.contains("a.user_id = $1"));
    assert!(sql.contains("LIMIT $2 OFFSET $3"));
    assert_eq!(sql.matches("$1").count(), 1);
    assert_eq!(sql.matches("$2").count(), 1);
    assert_eq!(sql.matches("$3").count(), 1);
    assert!(tracking_list_sql(" AND t.is_read = true").contains("t.is_read = true"));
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
    let mut no_mode = AppState {
        pool: state.pool.clone(),
        get_default_bot: state.get_default_bot.clone(),
        secrets_provider: Arc::new(|key: &str| match key {
            "email-tracking-origin" => Ok("https://gb.example".to_string()),
            "email-read-pixel" => Ok("true".to_string()),
            _ => Err(format!("secret {key} is not set")),
        }),
    };
    no_mode.secrets_provider = Arc::new(|key: &str| match key {
        "email-tracking-origin" => Ok("https://gb.example".to_string()),
        "email-read-pixel" => Ok("true".to_string()),
        _ => Err(format!("secret {key} is not set")),
    });
    assert!(!tracking_allowed(&Arc::new(no_mode), None, true, true, true, "<p>Hi</p>"));
}
