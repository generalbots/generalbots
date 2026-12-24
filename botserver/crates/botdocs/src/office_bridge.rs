//! Internal server-side bridge revalidation seam for Docs save paths (#4711).
//!
//! The story-patch production handler reaches this through
//! [`crate::docx_patch::patch_story_paragraph`] before any storage write. It
//! runs the requested plain-text paragraph replacement through botooxml's
//! bounded bridge engine and `server_revalidate_response`; authentication,
//! admission, locking and storage policy remain in the existing layers.

use botooxml::bridge::{
    encode_envelope, process_bridge_request_bytes, server_revalidate_response, BridgeEngine,
    BridgeEnvelope, BridgeError, BridgeOperation, BridgeOutcome, HostFocus, OpaqueId,
    MAX_DOCUMENT_BYTES,
};

const REVALIDATION_OPAQUE_ID: [u8; 16] = [0x52; 16];

/// Revalidates one full-text replacement against `before_text` through the
/// bounded bridge protocol. Rejections and stale/forged outcomes fail closed.
pub(crate) fn revalidate_text_replacement(
    before_text: &str,
    replacement: &str,
) -> Result<(), BridgeError> {
    if before_text.len() > MAX_DOCUMENT_BYTES || replacement.len() > MAX_DOCUMENT_BYTES {
        return Err(BridgeError::TooLarge);
    }
    let envelope = BridgeEnvelope::new(
        OpaqueId::from_bytes(REVALIDATION_OPAQUE_ID),
        0,
        1,
        BridgeOperation::ApplyTextEdit {
            start_byte: 0,
            end_byte: before_text.len(),
            replacement: replacement.to_string(),
            composition_id: None,
        },
    );
    let input = encode_envelope(&envelope);
    let mut engine = BridgeEngine::new(before_text, 0);
    let response = process_bridge_request_bytes(&mut engine, &input, HostFocus::default())?;
    if let BridgeOutcome::Rejected(error) = &response.outcome {
        return Err(error.clone());
    }
    if response.text != replacement {
        return Err(BridgeError::RevalidationFailed);
    }
    match response.outcome {
        BridgeOutcome::Applied { changed: true } => {}
        BridgeOutcome::Applied { changed: false } if before_text == replacement => {}
        _ => return Err(BridgeError::RevalidationFailed),
    }
    server_revalidate_response(before_text, &envelope, &response)
}

#[cfg(test)]
#[path = "office_bridge_tests.rs"]
mod tests;
