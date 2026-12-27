use serde::{Deserialize, Serialize};

/// Original language-tagged caption text; the service validates before writes.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CaptionTrack {
    pub language: String,
    pub webvtt: String,
}
