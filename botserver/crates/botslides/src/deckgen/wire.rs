//! Wire contract for prompt-to-deck generation (#3095).
//!
//! The request carries a prompt and optional constraints; the response carries
//! the deck, the poster and the spec that produced them, so a client can show
//! exactly what was generated. Nothing in the payload can describe markup.

use super::history::HistoryEntry;
use super::spec::DeckSpec;
use crate::identity::DeckIdentity;
use crate::types::Presentation;
use serde::{Deserialize, Serialize};

/// `POST /api/slides/generate` — one prompt, one deck and one poster.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct GenerateDeckRequest {
    /// The prompt: topic, audience and page count in free text.
    #[serde(alias = "command")]
    pub prompt: String,
    /// Overrides the page count the prompt states.
    #[serde(default, deserialize_with = "super::spec::de_opt_usize")]
    pub page_count: Option<usize>,
    /// Overrides the audience the prompt states.
    #[serde(default)]
    pub audience: Option<String>,
    /// Theme preset name from the trusted table; the default comes from the spec.
    #[serde(default)]
    pub theme: Option<String>,
    /// Deck name; the default is the topic.
    #[serde(default)]
    pub name: Option<String>,
    /// `false` skips the poster for callers that only want the deck.
    #[serde(default = "default_true")]
    pub poster: bool,
    /// Deterministic seed: the same prompt and seed produce the same ids and
    /// timestamps, so a re-run is byte-identical. Absent means "new ids".
    #[serde(default, deserialize_with = "super::spec::de_opt_u64")]
    pub seed: Option<u64>,
    /// The model's own outline, as JSON. When present it replaces the offline
    /// outline; an answer that cannot be read as slides refuses the whole
    /// request with a typed `code` instead of producing part of a deck.
    #[serde(default)]
    pub model_outline: Option<String>,
    /// Active `--id-*` snapshot from the Slides shell (#3169). Optional: an
    /// older client keeps working and gets the documented identity defaults.
    #[serde(default)]
    pub identity: Option<DeckIdentity>,
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Serialize)]
pub struct GeneratedDeckResponse {
    pub deck: Presentation,
    pub poster: Presentation,
    pub spec: DeckSpec,
    pub history: Vec<HistoryEntry>,
}

/// `POST /api/slides/refine` — one refinement command against one deck.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct RefineDeckRequest {
    #[serde(alias = "id")]
    pub presentation_id: String,
    /// The refinement sentence ("make slide 3 a chart").
    #[serde(alias = "prompt")]
    pub command: String,
    /// The slide the editor has open, used when the sentence names none.
    #[serde(default, deserialize_with = "super::spec::de_opt_usize")]
    pub slide_index: Option<usize>,
    /// Active `--id-*` snapshot; a refinement of an identity-themed deck keeps
    /// following the person's identity (#3169).
    #[serde(default)]
    pub identity: Option<DeckIdentity>,
}

#[derive(Debug, Clone, Serialize)]
pub struct RefineDeckResponse {
    pub deck: Presentation,
    pub applied: bool,
    pub action: String,
    pub summary: String,
    pub history: Vec<HistoryEntry>,
}

/// `GET /api/slides/history` — the ordered history of one deck.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct DeckHistoryQuery {
    #[serde(alias = "id")]
    pub presentation_id: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct DeckHistoryResponse {
    pub presentation_id: String,
    pub history: Vec<HistoryEntry>,
}
