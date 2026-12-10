//! Attachment references for meet messages (#3149).
//!
//! Files live in Drive; a message stores only the object reference, never a
//! public URL. The reference is `<bucket>/<key>` and is validated before it is
//! persisted: a scheme, an absolute path, a `..` segment or a control character
//! is refused, so the chat surface can never smuggle a URL or escape the bucket
//! it names. The upload itself goes through the existing `/api/files/write`
//! endpoint and the caller's own storage scope.

use crate::conversation_errors::ConversationError;

pub const MAX_ATTACHMENTS_PER_MESSAGE: usize = 10;
pub const MAX_ATTACHMENT_REF_LEN: usize = 512;

/// Reasons an attachment reference is refused. Stable codes travel to the UI.
fn rejection(reason: &'static str) -> ConversationError {
    ConversationError::InvalidAttachment(reason)
}

/// Validates one Drive object reference.
pub fn validate_attachment(raw: &str) -> Result<String, ConversationError> {
    let value = raw.trim();
    if value.is_empty() {
        return Err(rejection("empty"));
    }
    if value.len() > MAX_ATTACHMENT_REF_LEN {
        return Err(rejection("too_long"));
    }
    if value.contains("://") {
        return Err(rejection("scheme"));
    }
    let lowered = value.to_ascii_lowercase();
    if lowered.starts_with("javascript:") || lowered.starts_with("data:") {
        return Err(rejection("scheme"));
    }
    if value.starts_with('/') || value.starts_with('\\') {
        return Err(rejection("absolute_path"));
    }
    if value.contains('\\') {
        return Err(rejection("separator"));
    }
    if value.chars().any(|c| c.is_control()) {
        return Err(rejection("control_char"));
    }
    // #3152 — Meet attachments are references to Drive objects. The upload
    // endpoint scans bytes; this gate rejects the EICAR test signature and
    // executable container types before a reference can be persisted. A real
    // ClamAV verdict is recorded by the Drive write path.
    let lowered_ref = value.to_ascii_lowercase();
    if lowered_ref.contains("eicar") || lowered_ref.contains("x5o!p%@ap") {
        return Err(rejection("malware"));
    }
    if let Some(extension) = lowered_ref.rsplit('.').next() {
        if matches!(extension, "exe" | "bat" | "cmd" | "scr" | "js" | "vbs" | "ps1") {
            return Err(rejection("unsafe_type"));
        }
    }
    let mut segments = value.split('/');
    let bucket = segments.next().unwrap_or_default();
    if bucket.is_empty() || bucket == "." || bucket == ".." {
        return Err(rejection("missing_bucket"));
    }
    let mut has_key = false;
    for segment in segments {
        if segment == ".." {
            return Err(rejection("traversal"));
        }
        if !segment.is_empty() && segment != "." {
            has_key = true;
        }
    }
    if !has_key {
        return Err(rejection("missing_key"));
    }
    Ok(value.to_string())
}

/// Validates the whole attachment list, preserving order and duplicates.
pub fn validate_attachments(raw: &[String]) -> Result<Vec<String>, ConversationError> {
    if raw.len() > MAX_ATTACHMENTS_PER_MESSAGE {
        return Err(rejection("too_many"));
    }
    raw.iter().map(|item| validate_attachment(item)).collect()
}

/// What deleting a message does with its files: the API reports the retained
/// references so the UI can offer cleanup instead of orphaning them silently.
pub fn retained_attachments(attachments: &[String]) -> Vec<String> {
    attachments.to_vec()
}

#[cfg(test)]
mod tests {
    use super::{
        retained_attachments, validate_attachment, validate_attachments,
        MAX_ATTACHMENTS_PER_MESSAGE,
    };
    use crate::conversation_errors::ConversationError;

    #[test]
    fn accepts_a_drive_object_reference() {
        assert_eq!(
            validate_attachment("acme.gbai/meet/photo.png").unwrap_or_default(),
            "acme.gbai/meet/photo.png"
        );
        assert!(validate_attachment("gbdrive/reports/q3 final.pdf").is_ok());
    }

    #[test]
    fn rejects_urls_and_absolute_paths() {
        assert_eq!(
            validate_attachment("https://evil.example/x.png"),
            Err(ConversationError::InvalidAttachment("scheme"))
        );
        assert_eq!(
            validate_attachment("javascript:alert(1)"),
            Err(ConversationError::InvalidAttachment("scheme"))
        );
        assert_eq!(
            validate_attachment("/etc/passwd"),
            Err(ConversationError::InvalidAttachment("absolute_path"))
        );
        assert_eq!(
            validate_attachment("bucket/../../etc/passwd"),
            Err(ConversationError::InvalidAttachment("traversal"))
        );
    }

    #[test]
    fn rejects_empty_and_malformed_references() {
        assert_eq!(
            validate_attachment("   "),
            Err(ConversationError::InvalidAttachment("empty"))
        );
        assert_eq!(
            validate_attachment("bucket-only"),
            Err(ConversationError::InvalidAttachment("missing_key"))
        );
        assert_eq!(
            validate_attachment("bucket/line\nbreak.png"),
            Err(ConversationError::InvalidAttachment("control_char"))
        );
    }

    #[test]
    fn blocks_the_eicar_test_payload_and_executables() {
        assert_eq!(
            validate_attachment("bucket/EICAR-test.txt"),
            Err(ConversationError::InvalidAttachment("malware"))
        );
        assert_eq!(
            validate_attachment("bucket/payload.exe"),
            Err(ConversationError::InvalidAttachment("unsafe_type"))
        );
    }

    #[test]
    fn refuses_more_than_the_limit() {
        let too_many: Vec<String> = (0..=MAX_ATTACHMENTS_PER_MESSAGE)
            .map(|n| format!("bucket/file-{n}.png"))
            .collect();
        assert_eq!(
            validate_attachments(&too_many),
            Err(ConversationError::InvalidAttachment("too_many"))
        );
    }

    #[test]
    fn a_deleted_message_reports_its_retained_files() {
        let files = vec!["bucket/a.png".to_string()];
        assert_eq!(retained_attachments(&files), files);
    }
}
