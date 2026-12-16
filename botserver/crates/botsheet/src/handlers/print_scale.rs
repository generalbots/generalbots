//! Print-dialog scale adapter (#3807).
//!
//! The quick-print form is a percentage field (`10` means 10%), while the PDF
//! writer takes a fractional factor (`0.1` means 10%). Converting in the
//! handler keeps one unit on each side of the boundary: the form and its
//! preview label show a percentage, the writer receives the matching fraction.
//!
//! Older callers sent the writer factor itself (`0.5` meant 50%). Values below
//! `1.0` stay fractional so those requests keep working; values at or above
//! `1.0` are percentages and must fall in the supported `10..=200` range.

use axum::http::StatusCode;
use axum::Json;

/// Smallest percentage the quick-print dialog offers.
pub(super) const MIN_PERCENT: f32 = 10.0;
/// Largest percentage the quick-print dialog offers.
pub(super) const MAX_PERCENT: f32 = 200.0;

/// Converts a percentage from the dialog to the writer's fractional factor.
///
/// `None` means the percentage is outside the supported range, so the caller
/// can refuse it instead of silently changing the user's choice.
pub(crate) fn from_percent(percent: f32) -> Option<f32> {
    if !percent.is_finite() || !(MIN_PERCENT..=MAX_PERCENT).contains(&percent) {
        return None;
    }
    Some(percent / 100.0)
}

/// Whether the dialog orientation names landscape.
///
/// The writer defaults to portrait, so anything that is not an explicit
/// landscape/horizontal token keeps the portrait page.
pub(super) fn landscape_from_request(raw: Option<&str>) -> bool {
    raw.map(|value| {
        value.trim().eq_ignore_ascii_case("landscape")
            || value.trim().eq_ignore_ascii_case("horizontal")
    })
    .unwrap_or(false)
}

/// Resolves the dialog layout once, for both the preview and the download.
///
/// The preview and the file the user downloads must agree on page size,
/// row/column metrics and page count: this is the single place where the
/// request's orientation and percentage become the writer's options.
pub(crate) fn layout_from_request(
    orientation: Option<&str>,
    scale: Option<&str>,
) -> Result<(bool, f32), (StatusCode, Json<serde_json::Value>)> {
    Ok((landscape_from_request(orientation), from_request(scale)?))
}

/// Resolves the request's `scale` field.
///
/// The field is the dialog percentage (`10`, `11`, `49`, `50`, `100`, `200`,
/// optionally suffixed with `%`). A fractional value below `1.0` is the legacy
/// writer factor and is passed through unchanged. Missing/blank keeps 100%.
pub(super) fn from_request(
    raw: Option<&str>,
) -> Result<f32, (StatusCode, Json<serde_json::Value>)> {
    let Some(raw) = raw else {
        return Ok(1.0);
    };
    let text = raw.trim();
    if text.is_empty() {
        return Ok(1.0);
    }
    let value = text
        .trim_end_matches('%')
        .trim()
        .parse::<f32>()
        .map_err(|_| refusal())?;
    if let Some(scale) = from_percent(value) {
        return Ok(scale);
    }
    // Compatibility adapter: 0.1..=1.0 is the old fractional contract.
    if (0.1..=1.0).contains(&value) {
        return Ok(value);
    }
    Err(refusal())
}

fn refusal() -> (StatusCode, Json<serde_json::Value>) {
    log::warn!("sheet print preview refused an unsupported scale");
    (
        StatusCode::UNPROCESSABLE_ENTITY,
        Json(serde_json::json!({
            "error": "Scale must be between 10 and 200 percent.",
            "code": "invalid_scale",
        })),
    )
}

#[cfg(test)]
#[path = "print_scale_tests.rs"]
mod print_scale_tests;
