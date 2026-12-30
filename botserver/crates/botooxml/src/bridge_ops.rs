use super::{
    BridgeEnvelope, BridgeError, BridgeOperation, BridgeOutcome, BridgeResponse, HostFocus,
    OpaqueId, SaveStatus, BRIDGE_PROTOCOL_VERSION, MAX_DOCUMENT_BYTES,
};

impl BridgeResponse {
    pub fn rejected(
        opaque_id: OpaqueId,
        sequence: u64,
        document_revision: u64,
        error: BridgeError,
        host_focus: HostFocus,
        text: &str,
    ) -> Self {
        Self {
            protocol_version: BRIDGE_PROTOCOL_VERSION,
            opaque_id,
            sequence,
            document_revision,
            outcome: BridgeOutcome::Rejected(error),
            save_status: SaveStatus::NotSaved,
            host_focus,
            text: text.to_string(),
            shaping: None,
        }
    }
}

pub fn apply_text_edit_to_text(
    text: &str,
    start_byte: usize,
    end_byte: usize,
    replacement: &str,
) -> Result<String, BridgeError> {
    if start_byte > end_byte || end_byte > text.len() {
        return Err(BridgeError::InvalidTextRange {
            start: start_byte,
            end: end_byte,
        });
    }
    if !text.is_char_boundary(start_byte) {
        return Err(BridgeError::NotACharBoundary { offset: start_byte });
    }
    if !text.is_char_boundary(end_byte) {
        return Err(BridgeError::NotACharBoundary { offset: end_byte });
    }
    if replacement.len() > MAX_DOCUMENT_BYTES {
        return Err(BridgeError::TooLarge);
    }
    let mut result = String::with_capacity(text.len().saturating_add(replacement.len()));
    result.push_str(text.get(..start_byte).unwrap_or(""));
    result.push_str(replacement);
    result.push_str(text.get(end_byte..).unwrap_or(""));
    Ok(result)
}

/// Server-side revalidation of a bridge response against the source text and
/// the command envelope. Stale responses and any attempt to mark a save as
/// verified without server evidence are refused.
pub fn server_revalidate_response(
    before_text: &str,
    envelope: &BridgeEnvelope,
    response: &BridgeResponse,
) -> Result<(), BridgeError> {
    if response.protocol_version != BRIDGE_PROTOCOL_VERSION {
        return Err(BridgeError::UnsupportedProtocol(response.protocol_version));
    }
    if response.opaque_id != envelope.opaque_id || response.sequence != envelope.sequence {
        return Err(BridgeError::StaleResponse);
    }
    if let SaveStatus::SavedVerified { .. } = response.save_status {
        return Err(BridgeError::RevalidationFailed);
    }
    match &response.outcome {
        BridgeOutcome::Rejected(_) | BridgeOutcome::Cancelled | BridgeOutcome::DuplicateComposition { .. } => Ok(()),
        BridgeOutcome::Duplicate { already_applied } => {
            if !*already_applied {
                return Err(BridgeError::RevalidationFailed);
            }
            Ok(())
        }
        BridgeOutcome::Applied { changed } => {
            if !*changed {
                if response.document_revision != envelope.document_revision || response.text != before_text {
                    return Err(BridgeError::RevalidationFailed);
                }
                return Ok(());
            }
            if response.document_revision != envelope.document_revision.saturating_add(1) {
                return Err(BridgeError::RevalidationFailed);
            }
            let expected = match &envelope.operation {
                BridgeOperation::ApplyTextEdit {
                    start_byte,
                    end_byte,
                    replacement,
                    ..
                } => apply_text_edit_to_text(before_text, *start_byte, *end_byte, replacement)?,
                BridgeOperation::Undo => return Ok(()),
                BridgeOperation::Rerender | BridgeOperation::Shape { .. } => {
                    return Err(BridgeError::RevalidationFailed)
                }
            };
            if expected != response.text {
                return Err(BridgeError::RevalidationFailed);
            }
            Ok(())
        }
        BridgeOutcome::Rendered { glyph_count } => {
            if response.document_revision != envelope.document_revision || response.text != before_text {
                return Err(BridgeError::RevalidationFailed);
            }
            if let Some(report) = &response.shaping {
                if report.glyph_count != *glyph_count {
                    return Err(BridgeError::RevalidationFailed);
                }
            }
            Ok(())
        }
        BridgeOutcome::Shaped { glyph_count, warning_count } => {
            if response.document_revision != envelope.document_revision || response.text != before_text {
                return Err(BridgeError::RevalidationFailed);
            }
            if !matches!(&envelope.operation, BridgeOperation::Shape { .. }) {
                return Err(BridgeError::RevalidationFailed);
            }
            match &response.shaping {
                Some(report) if report.glyph_count == *glyph_count && report.warnings.len() == *warning_count => Ok(()),
                _ => Err(BridgeError::RevalidationFailed),
            }
        }
    }
}

pub fn worker_unavailable_response(
    opaque_id: OpaqueId,
    sequence: u64,
    document_revision: u64,
    host_focus: HostFocus,
    text: &str,
) -> BridgeResponse {
    BridgeResponse::rejected(
        opaque_id,
        sequence,
        document_revision,
        BridgeError::WorkerUnavailable,
        host_focus,
        text,
    )
}
