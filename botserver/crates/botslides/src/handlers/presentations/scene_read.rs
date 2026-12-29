//! Additive scene geometry for authorized presentation reads.
//!
//! The legacy read response stays byte-for-byte compatible when callers do not
//! request scene geometry. An explicit query request flattens the same
//! `Presentation` fields and adds only the portable scene record (or a typed
//! omission when a preserved package fails or the static scene cannot be
//! composed). Reading never writes or mutates the stored deck or package.

use serde::Serialize;

use crate::slide_scene_adapter::{
    compose_presentation_scenes, compose_presentation_scenes_from_pptx,
    PresentationSceneGeometry, SlideSceneAdapterError, SlideSceneOptions,
};
use crate::storage::{load_presentation_pptx_checked, DriveOps};
use crate::types::{LoadQuery, Presentation};

/// True when either additive read query spelling asks for scene geometry.
pub fn includes_scene_geometry(query: &LoadQuery) -> bool {
    [query.scene_geometry.as_deref(), query.include_scene_geometry.as_deref()]
        .into_iter()
        .flatten()
        .map(|value| value.trim().to_ascii_lowercase())
        .any(|value| matches!(value.as_str(), "1" | "true" | "yes" | "on"))
}

/// Typed reason scene geometry was omitted from an otherwise successful read.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SceneGeometryIssue {
    pub code: String,
    pub message: String,
    pub retryable: bool,
}

/// Authorized deck read response with optional additive scene geometry.
///
/// `Presentation` is flattened so legacy clients see the exact same fields and
/// bytes when no geometry was requested. The additive fields are skipped when
/// absent, so unsupported previews never fail the deck read.
#[derive(Debug, Serialize)]
pub struct PresentationReadResponse {
    #[serde(flatten)]
    pub presentation: Presentation,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scene_geometry: Option<PresentationSceneGeometry>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scene_geometry_source: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scene_geometry_error: Option<SceneGeometryIssue>,
    /// #4853 — explicit measurement/consent state for the deck owner.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub measurement: Option<crate::analytics::config::MeasurementConfig>,
}

fn issue(code: &str, message: &str, retryable: bool) -> SceneGeometryIssue {
    SceneGeometryIssue {
        code: code.to_string(),
        message: message.to_string(),
        retryable,
    }
}

fn adapter_issue(error: SlideSceneAdapterError) -> SceneGeometryIssue {
    match error {
        SlideSceneAdapterError::Package(_) => issue(
            "scene_package_unsupported",
            "The preserved presentation package could not be composed into scene geometry.",
            false,
        ),
        SlideSceneAdapterError::Scene(_) => issue(
            "scene_geometry_unsupported",
            "The presentation contains geometry that cannot be represented as a static scene.",
            false,
        ),
        SlideSceneAdapterError::AnimationPlaybackRefused => issue(
            "scene_animation_unsupported",
            "A static slide scene cannot validate animation playback.",
            false,
        ),
    }
}

fn package_read_issue() -> SceneGeometryIssue {
    issue(
        "scene_package_unavailable",
        "The preserved presentation package could not be read; scene geometry was omitted.",
        true,
    )
}

/// Builds the additive read response for an already authorized deck.
///
/// Package composition is preferred when the preserved `.pptx` exists. A deck
/// with no preserved package is composed from the deterministic model adapter.
/// A failed package read, malformed package or unsupported scene is reported as
/// a typed omission without replacing or failing the legacy deck payload.
pub async fn presentation_read_response<D: DriveOps>(
    drive: &D,
    owner_id: &str,
    presentation: Presentation,
    include_scene_geometry: bool,
) -> PresentationReadResponse {
    if !include_scene_geometry {
        return PresentationReadResponse {
            presentation,
            scene_geometry: None,
            scene_geometry_source: None,
            scene_geometry_error: None,
            measurement: None,
        };
    }

    let options = SlideSceneOptions::default();
    let (geometry, source, error) =
        match load_presentation_pptx_checked(drive, owner_id, &presentation.id).await {
            Ok(Some(bytes)) => match compose_presentation_scenes_from_pptx(&bytes, &options) {
                Ok(scenes) => (Some(scenes.geometry()), Some("package"), None),
                Err(failure) => (None, None, Some(adapter_issue(failure))),
            },
            Ok(None) => match compose_presentation_scenes(&presentation, &options) {
                Ok(scenes) => (Some(scenes.geometry()), Some("model"), None),
                Err(failure) => (None, None, Some(adapter_issue(failure))),
            },
            Err(_) => (None, None, Some(package_read_issue())),
        };

    PresentationReadResponse {
        presentation,
        scene_geometry: geometry,
        scene_geometry_source: source,
        scene_geometry_error: error,
        measurement: None,
    }
}
