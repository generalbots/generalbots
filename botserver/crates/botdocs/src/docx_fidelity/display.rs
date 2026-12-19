//! Unsupported display recording for DOCX fields (#4257).
//!
//! Field instructions such as REF, PAGEREF, IF and DATE are preserved
//! opaquely and are never executed while saving. The editor displays the
//! cached result stored by Word; that display is recorded separately from
//! destructive save warnings so a lossless body patch can still succeed while
//! callers can explain that cached field results are not recalculated.
//!
//! Native updates are never performed by product saves; evidence-only native
//! updates are limited to synthetic local references (REF/PAGEREF pointing at
//! a local bookmark in the companion fixture).

use serde::{Deserialize, Serialize};

use crate::docx_fidelity::fields::{snapshot_fields, FieldStructure};
use crate::docx_patch::DocxPatchReport;

/// A cached field display that the editor cannot recalculate.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UnsupportedDisplayRecord {
    pub part: String,
    pub paragraph: Option<usize>,
    pub field_type: String,
    pub instruction: String,
    pub displayed_result: String,
    pub locked: bool,
    pub dirty: bool,
    /// Whether the field is a synthetic-safe local reference (REF/PAGEREF to
    /// a local bookmark). No product save executes or updates it.
    pub local_reference: bool,
    pub reason: String,
}

/// Whether a field instruction is a local REF/PAGEREF that the synthetic
/// companion may update natively in Word without touching external content.
pub fn is_local_reference(structure: &FieldStructure) -> bool {
    if !matches!(structure.field_type.as_str(), "REF" | "PAGEREF") {
        return false;
    }
    let mut tokens = structure.instruction.split_whitespace();
    tokens.next();
    match tokens.next() {
        Some(target) => {
            !target.starts_with('\\') && !target.starts_with('"') && !target.is_empty()
        }
        None => false,
    }
}

fn record_reason(structure: &FieldStructure, local_reference: bool) -> String {
    if structure.locked {
        "locked field display is cached; instruction is preserved opaquely and never executed"
            .to_string()
    } else if local_reference {
        "cached local reference display; instruction is preserved opaquely and native updates are limited to synthetic local references"
            .to_string()
    } else {
        "cached field display; instruction is preserved opaquely and never executed"
            .to_string()
    }
}

/// Records every cached field display of one story part without modifying or
/// executing any instruction. The result is informational and must never be
/// treated as a destructive save refusal by itself.
pub fn record_unsupported_display(
    xml: &str,
    part: &str,
) -> Result<Vec<UnsupportedDisplayRecord>, String> {
    let fields = snapshot_fields(xml, part)?;
    Ok(fields
        .into_iter()
        .map(|snapshot| {
            let structure = snapshot.structure;
            let local_reference = is_local_reference(&structure);
            let reason = record_reason(&structure, local_reference);
            UnsupportedDisplayRecord {
                part: structure.part,
                paragraph: structure.paragraph,
                field_type: structure.field_type,
                instruction: structure.instruction,
                displayed_result: structure.result_text,
                locked: structure.locked,
                dirty: structure.dirty,
                local_reference,
                reason,
            }
        })
        .collect())
}

/// Attaches cached field displays to a patch report without ever refusing the
/// save; preservation warnings remain the only refusal signal (#4257).
pub fn attach_unsupported_display(
    mut report: DocxPatchReport,
    xml: &str,
    part: &str,
) -> DocxPatchReport {
    match record_unsupported_display(xml, part) {
        Ok(records) => report.unsupported_display = records,
        Err(detail) => log::debug!("docs: unsupported display snapshot skipped: {detail}"),
    }
    report
}
