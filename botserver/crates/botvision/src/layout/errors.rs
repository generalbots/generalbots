//! Errors of the layout parser (#3091).
//!
//! Every variant renders a short, client-safe sentence: no paths, no upstream
//! URLs, no stack traces. The underlying cause is logged server-side by the
//! handler through the shared sanitizer before this message is returned.

use std::fmt;

/// Why a layout parse did not produce a document.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LayoutError {
    /// The payload is not a PDF and not a supported image.
    UnsupportedMedia,
    /// The payload is truncated or structurally broken.
    CorruptFile,
    /// The PDF is password protected; the parser never guesses a password.
    EncryptedFile,
    /// The payload exceeds the size budget.
    PayloadTooLarge,
    /// No OCR engine is reachable and the document needs one.
    EngineNotConfigured,
    /// The OCR engine answered with something unusable.
    EngineFailed,
}

impl LayoutError {
    /// Stable, documented, client-safe message. Never includes the cause.
    pub fn message(&self) -> String {
        match self {
            Self::UnsupportedMedia => {
                "unsupported file type: expected a PDF or an image".to_string()
            }
            Self::CorruptFile => "file is corrupt or truncated".to_string(),
            Self::EncryptedFile => {
                "file is password protected; remove the password and try again".to_string()
            }
            Self::PayloadTooLarge => "file is too large to parse".to_string(),
            Self::EngineNotConfigured => "document layout OCR engine is not configured".to_string(),
            Self::EngineFailed => "document layout OCR engine failed".to_string(),
        }
    }

    /// True when the failure is a property of the file, not of the session.
    pub fn is_file_error(&self) -> bool {
        matches!(
            self,
            Self::UnsupportedMedia
                | Self::CorruptFile
                | Self::EncryptedFile
                | Self::PayloadTooLarge
        )
    }
}

impl fmt::Display for LayoutError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message())
    }
}

impl std::error::Error for LayoutError {}
