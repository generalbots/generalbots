//! Story-scoped paragraph patch for DOCX packages (#4681 / D01 wiring).
//!
//! The unified [`crate::docx_fidelity::story_map`] indexes every Word story
//! part independently (body, headers, footers, footnotes, endnotes). This
//! module uses that map to select one paragraph by explicit story part and
//! `w14:paraId`, applies the existing run-level text patcher inside only that
//! paragraph, validates the story part's preservation, and rewrites only that
//! ZIP entry. Every other package entry is raw-copied byte-for-byte (#3266).

use std::fmt;

use crate::docx_fidelity::{
    build_story_map, parse_source_paragraph, validate_document_preservation,
    validate_text_edit_allowed, StoryMapError,
};
use crate::office_bridge::revalidate_text_replacement;

use super::package::{read_story_parts, rewrite_story_part};
use super::{DocxPatchOutcome, DocxPatchReport, DocxPatchWarning};

/// Why a story-scoped patch could not be attempted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StoryPatchError {
    /// The package could not be opened or rewritten.
    Package(String),
    /// The unified story map could not resolve the requested part/paragraph.
    Story(StoryMapError),
    /// The request names an invalid or unsupported target edit.
    UnsupportedTarget(String),
    /// The rewritten container changed something outside the target part.
    PackageIntegrity(String),
}

impl fmt::Display for StoryPatchError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Package(detail)
            | Self::UnsupportedTarget(detail)
            | Self::PackageIntegrity(detail) => formatter.write_str(detail),
            Self::Story(error) => write!(formatter, "{error}"),
        }
    }
}

impl std::error::Error for StoryPatchError {}

impl From<StoryMapError> for StoryPatchError {
    fn from(error: StoryMapError) -> Self {
        Self::Story(error)
    }
}

fn refused(warning: DocxPatchWarning) -> Result<DocxPatchOutcome, StoryPatchError> {
    Ok(DocxPatchOutcome {
        report: DocxPatchReport::refused(warning),
        bytes: None,
    })
}

fn package_message(error: super::DocxPatchError) -> StoryPatchError {
    StoryPatchError::Package(format!("{}: {}", error.code(), error.detail()))
}

/// Patches one paragraph selected by its story part and `w14:paraId`.
///
/// Identical text in another story or a duplicate `paraId` never collapses
/// into this target: the story map resolves the explicit part, refuses reused
/// ids as ambiguous and refuses protected boundaries. The returned package
/// bytes differ only in `part`; when the text is unchanged the original package
/// bytes are returned verbatim.
pub fn patch_story_paragraph(
    original: &[u8],
    part: &str,
    para_id: &str,
    new_text: &str,
) -> Result<DocxPatchOutcome, StoryPatchError> {
    if new_text.contains(['\n', '\r', '\t']) {
        return Err(StoryPatchError::UnsupportedTarget(format!(
            "story paragraph {para_id} in {part} requires single-line plain text"
        )));
    }
    let parts = read_story_parts(original).map_err(package_message)?;
    let refs: Vec<(&str, &str)> = parts
        .iter()
        .map(|(name, xml)| (name.as_str(), xml.as_str()))
        .collect();
    let map = build_story_map(&refs)?;
    let part_name = part.trim_start_matches('/');
    let handle = map.resolve_paragraph_id(part_name, para_id)?;
    let node = map.resolve_handle(&handle)?;
    if !node.editable {
        return refused(DocxPatchWarning::PreservationConflict {
            detail: format!(
                "paragraph {para_id} in {part_name} overlaps protected story content"
            ),
        });
    }
    let (start, end) = (node.start, node.end);
    let xml = parts
        .iter()
        .find(|(name, _)| name == part_name)
        .map(|(_, xml)| xml.as_str())
        .ok_or_else(|| {
            StoryPatchError::UnsupportedTarget(format!(
                "story part {part_name} is not present in the package"
            ))
        })?;

    let spans = super::scan_paragraphs(xml);
    let index = spans
        .iter()
        .position(|span| span.start == start && span.end == end)
        .ok_or_else(|| {
            StoryPatchError::UnsupportedTarget(format!(
                "paragraph {para_id} in {part_name} is not a patchable paragraph"
            ))
        })?;
    let source = parse_source_paragraph(xml, start, end);
    if source.display_text == new_text {
        return Ok(DocxPatchOutcome {
            report: DocxPatchReport {
                preserved: spans.len(),
                re_emitted: 0,
                warnings: Vec::new(),
                unsupported_display: Vec::new(),
            },
            bytes: Some(original.to_vec()),
        });
    }
    if source.display_text.is_empty() {
        return refused(DocxPatchWarning::UnpatchableParagraph { paragraph: index });
    }
    if let Err(error) = revalidate_text_replacement(&source.display_text, new_text) {
        return refused(DocxPatchWarning::PreservationConflict {
            detail: format!("bridge revalidation refused story edit: {error}"),
        });
    }
    if let Err(detail) =
        validate_text_edit_allowed(xml, start, end, &source.display_text, new_text)
    {
        return refused(DocxPatchWarning::PreservationConflict { detail });
    }
    let Some(mut splices) = super::runs::paragraph_splices(xml, &spans, index, new_text) else {
        return refused(DocxPatchWarning::UnpatchableParagraph { paragraph: index });
    };
    if splices.is_empty()
        || splices
            .iter()
            .any(|splice| splice.start > splice.end || splice.start < start || splice.end > end)
    {
        return refused(DocxPatchWarning::UnpatchableParagraph { paragraph: index });
    }
    splices.sort_by(|left, right| right.start.cmp(&left.start));
    let mut patched = xml.to_string();
    for splice in splices {
        patched.replace_range(splice.start..splice.end, &splice.replacement);
    }
    if !patched.starts_with(&xml[..start]) || !patched.ends_with(&xml[end..]) {
        return refused(DocxPatchWarning::PreservationConflict {
            detail: "story patch changed XML outside the target paragraph".to_string(),
        });
    }
    if let Err(detail) = validate_document_preservation(xml, &patched) {
        return refused(DocxPatchWarning::PreservationConflict { detail });
    }

    let rewritten = rewrite_story_part(original, part_name, &patched).map_err(package_message)?;
    verify_only_part_changed(original, &rewritten, part_name)?;
    Ok(DocxPatchOutcome {
        report: DocxPatchReport {
            preserved: spans.len().saturating_sub(1),
            re_emitted: 1,
            warnings: Vec::new(),
            unsupported_display: Vec::new(),
        },
        bytes: Some(rewritten),
    })
}

fn verify_only_part_changed(
    before: &[u8],
    after: &[u8],
    changed_part: &str,
) -> Result<(), StoryPatchError> {
    let before_names = botcore::office_zip::part_names(before)
        .map_err(StoryPatchError::Package)?;
    let after_names =
        botcore::office_zip::part_names(after).map_err(StoryPatchError::Package)?;
    if before_names != after_names {
        return Err(StoryPatchError::PackageIntegrity(
            "story patch changed the package part list".to_string(),
        ));
    }
    for name in before_names {
        if name == changed_part {
            continue;
        }
        let old = botcore::office_zip::read_part_bytes(before, &name)
            .map_err(StoryPatchError::Package)?;
        let new = botcore::office_zip::read_part_bytes(after, &name)
            .map_err(StoryPatchError::Package)?;
        if old != new {
            return Err(StoryPatchError::PackageIntegrity(format!(
                "part {name} changed outside {changed_part}"
            )));
        }
    }
    Ok(())
}
