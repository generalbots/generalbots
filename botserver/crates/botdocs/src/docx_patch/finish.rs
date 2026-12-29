//! Finishing a DOCX patch: no-op returns the original bytes, otherwise the
//! document part is validated, rewritten and the whole package is checked for
//! section, relationship, numbering and settings preservation (#4258).

use super::package::rewrite_package_known;
use super::{
    DocxPatchError, DocxPatchOutcome, DocxPatchReport, DocxPatchWarning, DOCUMENT_PART,
};

fn refused_with_display(xml: &str, detail: String) -> DocxPatchReport {
    crate::docx_fidelity::attach_unsupported_display(
        DocxPatchReport::refused(DocxPatchWarning::PreservationConflict { detail }),
        xml,
        DOCUMENT_PART,
    )
}

pub(super) fn finish_patch(
    original: &[u8],
    xml: String,
    patched: Option<String>,
    report: DocxPatchReport,
    edit: Option<(&[String], &str)>,
) -> Result<DocxPatchOutcome, DocxPatchError> {
    let report =
        crate::docx_fidelity::attach_unsupported_display(report, &xml, DOCUMENT_PART);
    let Some(patched) = patched else {
        return Ok(DocxPatchOutcome {
            report,
            bytes: None,
        });
    };
    if patched == xml {
        return Ok(DocxPatchOutcome {
            report,
            bytes: Some(original.to_vec()),
        });
    }
    // #4256/#4257/#4258 — a body edit must never detach review/field/note
    // anchors, section properties, list references or floating anchors. If the
    // structural snapshot moved, refuse the whole package untouched.
    // Replay the explicit operation against the original part. Exact equality
    // covers every byte outside the single approved span, including anchors.
    //
    // #4833 — the normal paragraph patch already ran
    // `validate_document_preservation` inside `patch_document_xml_core`; this
    // closure only adds the replay checks for explicit body edits (`edit`).
    // Skipping a second identical whole-document pass keeps one autosave from
    // rescanning every paragraph three times.
    let validate = |before: &str, after: &str| -> Result<(), String> {
        let Some((model, html)) = edit else {
            return Ok(());
        };
        let expected = super::body::stage(before, model, html)
            .map_err(|reason| format!("DOCX body edit refused ({reason:?})"))?;
        if expected != after {
            return Err("DOCX body edit differs from verified splice".into());
        }
        for part in [before, after] {
            crate::docx_fidelity::validate_review_pairing(part)?;
            crate::docx_fidelity::fields::validate_field_structure(part, DOCUMENT_PART)?;
        }
        Ok(())
    };
    if let Err(detail) = validate(&xml, &patched) {
        log::warn!("docs: refusing DOCX patch that would violate preservation: {detail}");
        return Ok(DocxPatchOutcome {
            report: refused_with_display(&xml, detail),
            bytes: None,
        });
    }
    if let Err(detail) =
        crate::docx_fidelity::package::validate_review_parts(original, &patched)
    {
        log::warn!("docs: refusing DOCX patch with detached review parts: {detail}");
        return Ok(DocxPatchOutcome {
            report: refused_with_display(&xml, detail),
            bytes: None,
        });
    }
    let bytes = rewrite_package_known(original, &patched)?;
    // #4258 — verify the written OPC package itself: only word/document.xml may
    // differ, every section/relationship/settings/numbering part is intact and
    // every header/footer reference resolves to the right kind of part.
    if let Err(errors) = crate::docx_fidelity::package::validate_package_with_document(
        original,
        &bytes,
        &xml,
        &patched,
        validate,
    ) {
        let detail = errors.join("; ");
        log::warn!("docs: refusing DOCX patch that would violate package preservation: {detail}");
        return Ok(DocxPatchOutcome {
            report: refused_with_display(&xml, detail),
            bytes: None,
        });
    }
    Ok(DocxPatchOutcome {
        report,
        bytes: Some(bytes),
    })
}
