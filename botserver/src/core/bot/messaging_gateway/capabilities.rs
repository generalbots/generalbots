//! Per-platform capability matrix for the messaging gateway (#3094).
//!
//! Every platform the gateway advertises carries the same seven capabilities,
//! so the published matrix, the delivery planner and the degradation notes all
//! read one vocabulary. [`Support::No`] is not a failure: it selects the
//! degradation path, which answers the turn with a clear message instead of
//! dropping the reply or failing the whole turn.

use std::fmt;

/// What a channel does for one capability.
///
/// `Partial` means the platform serves the capability with a documented limit
/// (Telegram threads exist inside a group topic, for example). The gateway
/// still uses it and states the limit in the note it adds to the reply.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Support {
    Yes,
    Partial,
    No,
}

impl Support {
    /// Stable id used by the published matrix and by logs.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Yes => "yes",
            Self::Partial => "partial",
            Self::No => "no",
        }
    }

    /// Whether the gateway may use the capability at all.
    pub const fn is_supported(self) -> bool {
        matches!(self, Self::Yes | Self::Partial)
    }

    /// Whether the capability selects the degradation path.
    pub const fn is_missing(self) -> bool {
        matches!(self, Self::No)
    }

    /// The weaker of the two, with `No` absorbing everything.
    pub const fn weaken(self, other: Self) -> Self {
        match (self, other) {
            (Self::No, _) | (_, Self::No) => Self::No,
            (Self::Partial, _) | (_, Self::Partial) => Self::Partial,
            _ => Self::Yes,
        }
    }
}

impl fmt::Display for Support {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// The capability columns of the matrix, in published order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Capability {
    Voice,
    Images,
    Files,
    Threads,
    Reactions,
    Typing,
    Streaming,
}

impl Capability {
    /// Published column order — the matrix renders in exactly this order.
    pub const ALL: [Self; 7] = [
        Self::Voice,
        Self::Images,
        Self::Files,
        Self::Threads,
        Self::Reactions,
        Self::Typing,
        Self::Streaming,
    ];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Voice => "voice",
            Self::Images => "images",
            Self::Files => "files",
            Self::Threads => "threads",
            Self::Reactions => "reactions",
            Self::Typing => "typing",
            Self::Streaming => "streaming",
        }
    }

    /// Catalogue id of the localized column label.
    pub const fn label_key(self) -> &'static str {
        match self {
            Self::Voice => "channel-gateway-capability-voice",
            Self::Images => "channel-gateway-capability-images",
            Self::Files => "channel-gateway-capability-files",
            Self::Threads => "channel-gateway-capability-threads",
            Self::Reactions => "channel-gateway-capability-reactions",
            Self::Typing => "channel-gateway-capability-typing",
            Self::Streaming => "channel-gateway-capability-streaming",
        }
    }

    /// The degradation a reply carries when this capability is missing.
    pub const fn degradation(self) -> &'static str {
        match self {
            Self::Voice => "channel-gateway-degrade-voice",
            Self::Images => "channel-gateway-degrade-images",
            Self::Files => "channel-gateway-degrade-files",
            Self::Threads => "channel-gateway-degrade-threads",
            Self::Reactions => "channel-gateway-degrade-reactions",
            Self::Typing => "channel-gateway-degrade-typing",
            Self::Streaming => "channel-gateway-degrade-streaming",
        }
    }
}

impl fmt::Display for Capability {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// One matrix row: the support level of each of the seven capabilities.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
pub struct CapabilityMatrix {
    pub voice: Support,
    pub images: Support,
    pub files: Support,
    pub threads: Support,
    pub reactions: Support,
    pub typing: Support,
    pub streaming: Support,
}

impl CapabilityMatrix {
    /// The support level of one capability.
    pub const fn get(self, capability: Capability) -> Support {
        match capability {
            Capability::Voice => self.voice,
            Capability::Images => self.images,
            Capability::Files => self.files,
            Capability::Threads => self.threads,
            Capability::Reactions => self.reactions,
            Capability::Typing => self.typing,
            Capability::Streaming => self.streaming,
        }
    }

    /// Whether the gateway may use one capability.
    pub const fn supports(self, capability: Capability) -> bool {
        self.get(capability).is_supported()
    }

    /// The capabilities the platform cannot serve, in published order.
    pub fn missing(self) -> Vec<Capability> {
        Capability::ALL
            .into_iter()
            .filter(|capability| !self.supports(*capability))
            .collect()
    }

    /// (capability, support) pairs in published order.
    pub const fn entries(self) -> [(Capability, Support); 7] {
        [
            (Capability::Voice, self.voice),
            (Capability::Images, self.images),
            (Capability::Files, self.files),
            (Capability::Threads, self.threads),
            (Capability::Reactions, self.reactions),
            (Capability::Typing, self.typing),
            (Capability::Streaming, self.streaming),
        ]
    }

    /// The weaker of two matrices: a capability is only available when both
    /// sides have it, and a partial stays partial.
    pub const fn intersect(self, other: Self) -> Self {
        Self {
            voice: self.voice.weaken(other.voice),
            images: self.images.weaken(other.images),
            files: self.files.weaken(other.files),
            threads: self.threads.weaken(other.threads),
            reactions: self.reactions.weaken(other.reactions),
            typing: self.typing.weaken(other.typing),
            streaming: self.streaming.weaken(other.streaming),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::matrices::{MATRIX_DM, MATRIX_FULL, MATRIX_NONE, MATRIX_RICH, MATRIX_TEXT};
    use super::{Capability, Support};

    #[test]
    fn the_seven_capabilities_are_published_in_one_fixed_order() {
        assert_eq!(Capability::ALL.len(), 7);
        let rendered: Vec<&str> = Capability::ALL.iter().map(|c| c.as_str()).collect();
        assert_eq!(
            rendered,
            vec![
                "voice",
                "images",
                "files",
                "threads",
                "reactions",
                "typing",
                "streaming"
            ]
        );
        assert_eq!(MATRIX_FULL.entries().len(), 7);
    }

    #[test]
    fn a_missing_capability_lists_only_what_the_platform_cannot_do() {
        assert!(MATRIX_FULL.missing().is_empty());
        assert_eq!(
            MATRIX_TEXT.missing(),
            vec![
                Capability::Voice,
                Capability::Images,
                Capability::Files,
                Capability::Threads,
                Capability::Reactions,
                Capability::Typing,
                Capability::Streaming,
            ]
        );
        assert_eq!(
            MATRIX_DM.missing(),
            vec![Capability::Threads, Capability::Streaming]
        );
    }

    /// #3094 — an unconnected platform must never advertise a capability the
    /// gateway cannot deliver, so the published matrix cannot outrun behaviour.
    #[test]
    fn intersecting_with_an_empty_matrix_removes_every_capability() {
        let effective = MATRIX_RICH.intersect(MATRIX_NONE);
        assert_eq!(effective, MATRIX_NONE);
        assert!(!effective.supports(Capability::Files));
        assert!(!effective.supports(Capability::Typing));
    }

    #[test]
    fn a_partial_capability_survives_an_intersection() {
        let effective = MATRIX_DM.intersect(MATRIX_FULL);
        assert_eq!(effective.reactions, Support::Partial);
        assert_eq!(effective.threads, Support::No);
    }

    #[test]
    fn support_renders_the_id_the_published_matrix_uses() {
        assert_eq!(Support::Yes.to_string(), "yes");
        assert_eq!(Support::Partial.to_string(), "partial");
        assert_eq!(Support::No.to_string(), "no");
        assert_eq!(Support::No.as_str(), "no");
    }

    #[test]
    fn every_capability_has_a_label_and_a_degradation_id() {
        for capability in Capability::ALL {
            assert!(capability
                .label_key()
                .starts_with("channel-gateway-capability-"));
            assert!(capability
                .degradation()
                .starts_with("channel-gateway-degrade-"));
        }
        assert_eq!(
            Capability::Voice.degradation(),
            "channel-gateway-degrade-voice"
        );
    }
}
