//! Shared fidelity vocabulary for the rich-content reports (#3193).
//!
//! Charts, rich-text runs and pivots each keep some features in the typed
//! model and some only as package bytes. The reports use this one vocabulary so
//! a caller can tell the two cases apart without format-specific knowledge.
//! Pivots predate this module and keep their own [`super::pivot_report::PivotFidelity`].

use serde::{Deserialize, Serialize};

/// How a rich-content feature is carried across an import/save.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ContentFidelity {
    /// Parsed into the model and re-emittable from it.
    Modelled,
    /// Present in the package only; the Preserve path copies the bytes, but the
    /// model cannot inspect or re-emit it.
    Passthrough,
    /// Referenced by the file but not resolvable any more (a dangling range, a
    /// run whose span falls outside the cell text).
    Missing,
}

impl ContentFidelity {
    /// Stable machine token (also the JSON enum value).
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Modelled => "modelled",
            Self::Passthrough => "passthrough",
            Self::Missing => "missing",
        }
    }
}
