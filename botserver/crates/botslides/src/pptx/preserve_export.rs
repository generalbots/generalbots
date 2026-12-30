//! Choosing between the preserved package and a rebuild (#2041/#3270/#3268).
//!
//! The export result carries the fidelity, the machine reason, the patch
//! counters and whether the patch was refused, so every caller (the download
//! route and the save-back) can report the same facts without guessing.

use crate::ooxml::load_pptx_preserving;
use crate::storage::{
    load_presentation_pptx_checked, storage_failure_kind, DriveOps, StorageFailureKind,
};
use crate::types::{PptxPatchReport, PptxPatchWarning, Presentation};

use super::merge::keep_original_theme;
use super::model::model_slides;
use super::preserve::{preserve_pptx, PreservedPptx};
use super::source::SourceTexts;

/// Export result with the fidelity that was used, the patch counts and whether
/// a patch was refused, so the API can report all three.
pub struct ExportedPptx {
    pub bytes: Vec<u8>,
    /// `preserved` (original package, optionally patched), `regenerated`
    /// (rebuilt from the model) or `regenerated+theme` (rebuilt, but the
    /// author's theme was carried over).
    pub fidelity: &'static str,
    /// Machine-readable cause when `fidelity` is not `preserved`:
    /// `structural_change`, `timing_change`, `patch_refused`,
    /// `text_patch_failed`, `source_unreadable` or `no_source_package`. The
    /// save/export responses publish it so a client never has to guess why the
    /// package was rebuilt (#3270, #4849).
    pub reason: Option<&'static str>,
    /// What the patch did (or refused to do) with the modelled paragraphs.
    pub patch: PptxPatchReport,
    /// True when the preserve path refused the edit: nothing was written and
    /// the caller must leave the source package untouched (#3268).
    pub refused: bool,
    /// True when `bytes` is the opened package itself (patched or unchanged),
    /// so a save-back may write it to the same Drive object (#3268).
    pub in_place: bool,
    /// True when a transient storage error prevented reading the source
    /// package; the caller may retry the same revision without losing edits
    /// (#4700).
    pub retryable: bool,
    /// Why the source package could not be read, distinguishing missing
    /// (no error), inaccessible and temporary failures (#4700).
    pub source_failure: Option<StorageFailureKind>,
}

/// Export a deck as PPTX, preferring the preserved original package.
pub async fn export_presentation_pptx<D: DriveOps>(
    drive: &D,
    user_id: &str,
    presentation: &Presentation,
) -> Result<ExportedPptx, String> {
    let original = match load_presentation_pptx_checked(drive, user_id, &presentation.id).await {
        Ok(original) => original,
        Err(error) => {
            log::warn!(
                "slides export: source package for {} could not be read: {error}",
                presentation.id
            );
            let kind = storage_failure_kind(&error);
            let mut exported = export_pptx_with_original(presentation, None)?;
            // Keep the recovery bytes for direct diagnostics, but refuse every
            // authoritative download/write-back until the source is readable.
            exported.reason = Some("source_unreadable");
            exported.refused = true;
            exported.in_place = false;
            exported.retryable = kind == StorageFailureKind::Temporary;
            exported.source_failure = Some(kind);
            return Ok(exported);
        }
    };
    export_pptx_with_original(presentation, original.as_deref())
}

/// True when the editor model carries authored animation or transition data
/// (#4849). The in-place patch path preserves source timing bytes but never
/// rewrites them, so a deck with edited timing must be rebuilt to export it.
fn has_authored_timing(presentation: &Presentation) -> bool {
    presentation.slides.iter().any(|slide| {
        slide.transition_config.is_some()
            || slide.transition.is_some()
            || slide
                .elements
                .iter()
                .any(|element| !element.animations.is_empty())
    })
}

/// #4186 — unsupported media placeholders in the editor model. They are safe
/// only while the original package is preserved untouched; a rebuild would
/// lose the native media, so it is refused with the same explicit code.
fn unsupported_media_warnings(presentation: &Presentation) -> Vec<PptxPatchWarning> {
    let mut warnings = Vec::new();
    for (slide_index, slide) in presentation.slides.iter().enumerate() {
        for element in &slide.elements {
            let kind = match element.element_type.as_str() {
                "media" => Some(
                    element
                        .content
                        .shape_type
                        .clone()
                        .filter(|kind| !kind.trim().is_empty())
                        .unwrap_or_else(|| "media".to_string()),
                ),
                "unsupported" => {
                    let label = element.content.text.as_deref().unwrap_or("");
                    let lower = label.to_ascii_lowercase();
                    if element.content.shape_type.as_deref() == Some("embedded_object")
                        || lower.contains("embedded object")
                        || lower.contains("ole object")
                    {
                        Some("embedded_object".to_string())
                    } else {
                        None
                    }
                }
                _ => None,
            };
            if let Some(kind) = kind {
                warnings.push(PptxPatchWarning::UnsupportedMediaPreserved {
                    slide: slide_index,
                    kind,
                });
            }
        }
    }
    warnings
}

/// Export using an already loaded source package, if available.
pub fn export_pptx_with_original(
    presentation: &Presentation,
    original: Option<&[u8]>,
) -> Result<ExportedPptx, String> {
    let mut reason: Option<&'static str> = None;
    let mut patch = PptxPatchReport::new();
    let mut refused = false;
    let media_warnings = unsupported_media_warnings(presentation);
    let has_media = !media_warnings.is_empty();

    if let Some(original) = original {
        let staged =
            match super::export::picture_insert::stage_picture_insertions(original, presentation) {
                Ok(bytes) => bytes,
                Err(code) => {
                    patch.warn(crate::types::PptxPatchWarning::ElementAdded {
                        slide: 0,
                        kind: code,
                    });
                    return Ok(ExportedPptx {
                        bytes: original.to_vec(),
                        fidelity: "preserved",
                        reason: Some("picture_insert_refused"),
                        patch,
                        refused: true,
                        in_place: false,
                        retryable: false,
                        source_failure: None,
                    });
                }
            };
        let original = staged.as_slice();
        match load_pptx_preserving(original) {
            Ok(parsed) => {
                let source = SourceTexts::of(&parsed);
                let model = model_slides(presentation);
                match preserve_pptx(original, &source, &model) {
                    Ok(PreservedPptx::Unchanged(bytes, report))
                    | Ok(PreservedPptx::Patched(bytes, report)) => {
                        let with_sections = match super::sections::apply_package_sections(
                            &bytes,
                            &presentation.sections,
                        ) {
                            Ok(updated) => updated.unwrap_or(bytes),
                            Err(error) => {
                                log::warn!(
                                    "slides export: section list patch refused for {}: {error}",
                                    presentation.id
                                );
                                reason = Some("section_patch_failed");
                                refused = true;
                                patch = report.clone();
                                Vec::new()
                            }
                        };
                        if !with_sections.is_empty() && !has_authored_timing(presentation) {
                            let mut report = report;
                            report.warnings.extend(media_warnings.iter().cloned());
                            return Ok(ExportedPptx {
                                bytes: with_sections,
                                fidelity: "preserved",
                                reason: None,
                                patch: report,
                                refused: false,
                                in_place: true,
                                retryable: false,
                                source_failure: None,
                            });
                        }
                        if with_sections.is_empty() {
                            // The section extension could not be written; keep
                            // the refusal and rebuild the recovery package below.
                        } else {
                            log::info!(
                                "slides export: {} carries authored animation/transition timing; rebuilding the package instead of preserving stale timing",
                                presentation.id
                            );
                            reason = Some("timing_change");
                        }
                    }
                    Ok(PreservedPptx::Refused(report)) => {
                        log::warn!(
                            "slides export: patch refused for {} ({}) — the package is left untouched",
                            presentation.id,
                            report.warning_codes()
                        );
                        reason = Some("patch_refused");
                        refused = true;
                        patch = report;
                    }
                    Err(error) => {
                        log::warn!(
                            "slides export: could not patch {} into the original package: {error}",
                            presentation.id
                        );
                        reason = Some("text_patch_failed");
                        // A failed patch is not a clean rebuild: report it as a
                        // refusal so callers never treat the regenerated bytes
                        // as durable write-back of the original package.
                        refused = true;
                    }
                }
            }
            Err(error) => {
                log::warn!(
                    "slides export: preserved package for {} is unreadable: {error}",
                    presentation.id
                );
                reason = Some("source_unreadable");
                // The source manifest could not be validated (a missing part,
                // duplicate relationship id or non-slide target). A regenerated
                // recovery preview may still be downloaded, but it must never
                // be written back as an authoritative sequence.
                refused = true;
            }
        }
    }

    if has_media {
        // A regenerated package cannot carry the source's native video/audio or
        // embedded object bytes. Refuse instead of emitting a lossy rebuild.
        refused = true;
        reason = Some("media_rebuild_unsupported");
        for warning in &media_warnings {
            patch.warn(warning.clone());
        }
    }
    let regenerated = crate::pptx::export_to_pptx(presentation)?;
    if let Some(original) = original {
        if let Some(merged) = keep_original_theme(&regenerated, original) {
            return Ok(ExportedPptx {
                bytes: merged,
                fidelity: "regenerated+theme",
                reason: Some(reason.unwrap_or("no_source_package")),
                patch,
                refused,
                in_place: false,
                retryable: false,
                source_failure: None,
            });
        }
    }
    Ok(ExportedPptx {
        bytes: regenerated,
        fidelity: "regenerated",
        reason: Some(reason.unwrap_or("no_source_package")),
        patch,
        refused,
        in_place: false,
        retryable: false,
        source_failure: None,
    })
}
