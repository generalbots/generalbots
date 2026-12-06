//! Why a bundle cannot be imported *at all*: a typed, stable refusal.
//!
//! The importer reads exactly one bundle shape (see [`super::bundle`]). When the
//! archive declares another format or another version, or when its manifest is
//! missing, the answer is a refusal with its own machine-readable code — never a
//! best-effort read of a shape the importer does not know, because guessing is
//! how one product's chats are mapped into another product's tables wrongly.
//!
//! Two codes exist, and both are catalogue keys so every locale explains them:
//!
//! * `error-migration-bundle-unsupported` — the archive is an export bundle,
//!   but of a format/version this importer does not read. The body carries the
//!   declared and the accepted shape.
//! * `error-migration-bundle-unreadable` — `manifest.json` is missing or is not
//!   a manifest. Nothing can be planned without it.
//!
//! Any other refusal (empty, too large, hostile archive, malware) keeps the
//! upload gate's own code, because that is the layer that decided it.

use std::fmt;

use axum::http::{HeaderMap, StatusCode};
use axum::Json;
use botcore::i18n::{LocalizedError, MessageArgs};
use botsecurity_core::upload_policy::{locale_from_headers, rejection_json, UploadError};
use serde_json::{json, Value};

use super::bundle::{BUNDLE_FORMAT, BUNDLE_VERSION};

/// The archive is an export bundle, but not a shape this importer reads.
pub const CODE_UNSUPPORTED: &str = "error-migration-bundle-unsupported";
/// `manifest.json` is missing, or is not a manifest.
pub const CODE_UNREADABLE: &str = "error-migration-bundle-unreadable";

/// A refusal that stops the whole import before anything is read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BundleRefusal {
    /// The bundle declares another format or another schema version.
    UnsupportedShape {
        declared_format: String,
        declared_version: u32,
    },
    /// The manifest is absent or unreadable, so the bundle cannot be planned.
    UnreadableManifest { reason: &'static str },
    /// The shared upload gate refused the archive (size, structure, malware…).
    Gate(UploadError),
}

impl BundleRefusal {
    /// Stable catalogue code the client can branch on.
    pub fn code(&self) -> &'static str {
        match self {
            Self::UnsupportedShape { .. } => CODE_UNSUPPORTED,
            Self::UnreadableManifest { .. } => CODE_UNREADABLE,
            Self::Gate(error) => error.code(),
        }
    }

    /// HTTP answer for the upload route, localized from the request headers.
    pub fn response(&self, headers: &HeaderMap) -> (StatusCode, Json<Value>) {
        self.reply(headers, &locale_from_headers(headers))
    }

    /// HTTP answer for a caller that has no request headers (the apply re-reads
    /// a stored bundle and reports with the default locale).
    pub fn api_error(&self) -> super::ApiError {
        let headers = HeaderMap::new();
        self.reply(&headers, &botcore::i18n::Locale::default())
    }

    fn reply(
        &self,
        headers: &HeaderMap,
        locale: &botcore::i18n::Locale,
    ) -> (StatusCode, Json<Value>) {
        match self {
            Self::Gate(error) => rejection_json(error, headers),
            Self::UnsupportedShape {
                declared_format,
                declared_version,
            } => {
                let mut args = MessageArgs::new();
                args.insert("expectedFormat".to_string(), BUNDLE_FORMAT.to_string());
                args.insert("expectedVersion".to_string(), BUNDLE_VERSION.to_string());
                args.insert("detectedFormat".to_string(), declared_format.clone());
                args.insert("detectedVersion".to_string(), declared_version.to_string());
                let body = LocalizedError::with_args(locale, CODE_UNSUPPORTED, &args)
                    .with_details(json!({
                        "expected_format": BUNDLE_FORMAT,
                        "expected_version": BUNDLE_VERSION,
                        "declared_format": declared_format,
                        "declared_version": declared_version,
                    }))
                    .body();
                (StatusCode::UNSUPPORTED_MEDIA_TYPE, Json(body))
            }
            Self::UnreadableManifest { reason } => {
                let body = LocalizedError::new(locale, CODE_UNREADABLE)
                    .with_details(json!({ "reason": reason }))
                    .body();
                (StatusCode::BAD_REQUEST, Json(body))
            }
        }
    }
}

impl From<UploadError> for BundleRefusal {
    fn from(error: UploadError) -> Self {
        Self::Gate(error)
    }
}

/// Short, locale-independent description for logs and test output. The declared
/// format and version are caller-controlled data, so they are never
/// interpolated here.
impl fmt::Display for BundleRefusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let message = match self {
            Self::UnsupportedShape { .. } => "the bundle declares an unsupported shape",
            Self::UnreadableManifest { .. } => "the bundle manifest is missing or unreadable",
            Self::Gate(_) => "the upload gate refused the bundle",
        };
        f.write_str(message)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn declared() -> BundleRefusal {
        BundleRefusal::UnsupportedShape {
            declared_format: "other-assistant".to_string(),
            declared_version: 7,
        }
    }

    #[test]
    fn an_unknown_shape_has_its_own_code() {
        assert_eq!(declared().code(), CODE_UNSUPPORTED);
        assert_eq!(
            BundleRefusal::UnreadableManifest { reason: "missing" }.code(),
            CODE_UNREADABLE
        );
    }

    #[test]
    fn a_gate_refusal_keeps_the_upload_code() {
        let refusal = BundleRefusal::from(UploadError::Empty);
        assert_eq!(refusal.code(), "error-file-empty");
    }

    #[test]
    fn the_unsupported_body_carries_both_shapes() {
        let (status, Json(body)) = declared().response(&HeaderMap::new());
        assert_eq!(status, StatusCode::UNSUPPORTED_MEDIA_TYPE);
        assert_eq!(body["code"], CODE_UNSUPPORTED);
        assert_eq!(body["details"]["declared_format"], "other-assistant");
        assert_eq!(body["details"]["declared_version"], 7);
        assert_eq!(body["details"]["expected_format"], BUNDLE_FORMAT);
        assert_eq!(body["details"]["expected_version"], BUNDLE_VERSION);
    }

    #[test]
    fn an_unreadable_manifest_is_a_bad_request() {
        let (status, Json(body)) =
            BundleRefusal::UnreadableManifest { reason: "missing" }.response(&HeaderMap::new());
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert_eq!(body["code"], CODE_UNREADABLE);
    }

    #[test]
    fn the_log_line_never_interpolates_the_declared_shape() {
        let refusal = BundleRefusal::UnsupportedShape {
            declared_format: "evil\nformat".to_string(),
            declared_version: 2,
        };
        assert_eq!(
            refusal.to_string(),
            "the bundle declares an unsupported shape"
        );
    }
}
