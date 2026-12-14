//! One turn, in and out, for every messaging platform (#3094).
//!
//! Adapters speak the platform's protocol; the gateway speaks turns. An
//! inbound turn is what an adapter produced from a webhook payload, and an
//! outbound turn is what the bot produced for one chat. Keeping both shapes
//! here means the session store, the delivery planner and the degradation
//! notes never learn a platform protocol.

use super::capabilities::Capability;
use super::session::ChatSessionKey;
use uuid::Uuid;

/// What an attachment is, from the platform's point of view.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AttachmentKind {
    Image,
    Document,
    VoiceNote,
    Audio,
    Video,
    Sticker,
    Location,
    Contact,
}

impl AttachmentKind {
    /// The capability the platform needs for this kind.
    pub const fn capability(self) -> Option<Capability> {
        match self {
            Self::Image | Self::Sticker => Some(Capability::Images),
            Self::Document | Self::Video | Self::Location | Self::Contact => {
                Some(Capability::Files)
            }
            Self::VoiceNote | Self::Audio => Some(Capability::Voice),
        }
    }
}

/// One file the turn carries.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Attachment {
    pub kind: AttachmentKind,
    /// Path relative to the bot's `gbdrive` directory: where the gateway
    /// stages inbound media and reads outbound media from.
    pub drive_path: String,
    pub byte_len: u64,
    pub mime: String,
    /// Duration in seconds for voice notes and audio.
    pub duration_seconds: Option<u32>,
}

/// Where a reply belongs on the platform.
#[derive(Debug, Clone, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
pub struct ReplyTarget {
    /// The platform's own thread id, when the turn landed inside a topic.
    pub platform_thread_id: Option<String>,
    /// Id of the turn this reply answers.
    pub turn_id: Option<String>,
}

impl ReplyTarget {
    /// Whether the reply carries enough information to address a turn.
    pub fn is_addressable(&self) -> bool {
        let turn = self.turn_id.as_deref().unwrap_or_else(Default::default);
        let thread = self
            .platform_thread_id
            .as_deref()
            .unwrap_or_else(Default::default);
        !turn.trim().is_empty() || !thread.trim().is_empty()
    }
}

/// One inbound turn, as the adapter handed it to the gateway.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct InboundTurn {
    pub key: ChatSessionKey,
    pub text: String,
    pub attachments: Vec<Attachment>,
    pub reply: ReplyTarget,
    /// The platform's own message id, so a later reply can address this turn.
    pub platform_message_id: String,
}

/// One outbound turn, as the gateway hands it to an adapter.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct OutboundTurn {
    pub key: ChatSessionKey,
    pub session_id: Uuid,
    pub text: String,
    pub attachments: Vec<Attachment>,
    pub reply: Option<ReplyTarget>,
    /// `true` when no further chunk follows for this turn.
    pub is_final: bool,
    /// Streaming chunk index, present only while the platform streams.
    pub chunk_index: Option<u32>,
}
