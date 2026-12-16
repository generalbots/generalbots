//! Regression expectations for the quick-print scale adapter (#3807).

use super::*;

#[test]
fn supported_percentages_keep_their_value() {
    assert_eq!(from_percent(10.0), Some(0.1));
    assert_eq!(from_percent(50.0), Some(0.5));
    assert_eq!(from_percent(100.0), Some(1.0));
    assert_eq!(from_percent(200.0), Some(2.0));
}

#[test]
fn unsupported_percentages_are_refused() {
    for percent in [0.0, 9.0, 9.9, 200.1, 201.0, 400.0, -10.0, f32::NAN] {
        assert_eq!(from_percent(percent), None, "{percent}");
    }
}

#[test]
fn the_request_field_is_a_percentage() {
    assert_eq!(from_request(Some("10")).ok(), Some(0.1));
    assert_eq!(from_request(Some("50%")).ok(), Some(0.5));
    assert_eq!(from_request(Some(" 100 ")).ok(), Some(1.0));
    assert_eq!(from_request(Some("200")).ok(), Some(2.0));
    assert_eq!(from_request(None).ok(), Some(1.0));
    assert_eq!(from_request(Some("   ")).ok(), Some(1.0));
}

#[test]
fn the_legacy_fraction_still_works() {
    assert_eq!(from_request(Some("0.1")).ok(), Some(0.1));
    assert_eq!(from_request(Some("0.5")).ok(), Some(0.5));
    assert_eq!(from_request(Some("1.0")).ok(), Some(1.0));
}

#[test]
fn invalid_scale_requests_are_typed_refusals() {
    for raw in ["9", "201", "400", "abc", "10mm", "NaN"] {
        let (status, Json(body)) = match from_request(Some(raw)) {
            Ok(scale) => panic!("{raw} must be refused, got {scale}"),
            Err(error) => error,
        };
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(body["code"], "invalid_scale");
    }
}
