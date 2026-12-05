//! #3209 — the review state machine.
//!
//! Review status used to be a free-form string in `localStorage`
//! (`docs/modules/49_review_state.js`), so any client could set any status at
//! any time and nothing recorded who approved what. The server now owns one
//! [`ReviewStatus`] per document, moves it only through [`ALLOWED`], and checks
//! the caller's role against the persisted permissions matrix for the
//! capability that transition needs.
//!
//! The table is the single source of truth: [`can_transition_to`] and
//! [`required_capability`] are both derived from it, so they cannot disagree.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use super::model::timestamp;
use super::permissions::Capability;

/// Lifecycle of a document's review.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReviewStatus {
    /// Being written; not offered to a reviewer yet.
    Draft,
    /// Waiting for a reviewer's decision.
    InReview,
    /// Reviewer asked for changes; the author resubmits.
    ChangesRequested,
    /// Reviewer approved; sign-off has not happened yet.
    Approved,
    /// Owner signed off. The document is final.
    SignedOff,
}

/// One legal transition and the capability it requires.
pub struct Transition {
    pub from: ReviewStatus,
    pub to: ReviewStatus,
    pub capability: Capability,
}

/// The allowed-transition table. Any `(from, to)` pair absent from this list is
/// refused with 400 — that is the whole enforcement story for review changes.
pub const ALLOWED: [Transition; 7] = [
    Transition {
        from: ReviewStatus::Draft,
        to: ReviewStatus::InReview,
        capability: Capability::Edit,
    },
    Transition {
        from: ReviewStatus::InReview,
        to: ReviewStatus::ChangesRequested,
        capability: Capability::Review,
    },
    Transition {
        from: ReviewStatus::InReview,
        to: ReviewStatus::Approved,
        capability: Capability::Review,
    },
    Transition {
        from: ReviewStatus::ChangesRequested,
        to: ReviewStatus::InReview,
        capability: Capability::Edit,
    },
    Transition {
        from: ReviewStatus::Approved,
        to: ReviewStatus::ChangesRequested,
        capability: Capability::Review,
    },
    Transition {
        from: ReviewStatus::Approved,
        to: ReviewStatus::SignedOff,
        capability: Capability::Signoff,
    },
    Transition {
        from: ReviewStatus::SignedOff,
        to: ReviewStatus::InReview,
        capability: Capability::Manage,
    },
];

impl ReviewStatus {
    /// Stable wire word.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Draft => "draft",
            Self::InReview => "in_review",
            Self::ChangesRequested => "changes_requested",
            Self::Approved => "approved",
            Self::SignedOff => "signed_off",
        }
    }

    /// Parses a wire word. Unknown words are a caller error, never a default:
    /// folding a typo into `Draft` would silently reopen a signed document.
    #[must_use]
    pub fn parse(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "draft" => Some(Self::Draft),
            "in_review" | "review" => Some(Self::InReview),
            "changes_requested" | "changes" => Some(Self::ChangesRequested),
            "approved" => Some(Self::Approved),
            "signed_off" | "signed" => Some(Self::SignedOff),
            _ => None,
        }
    }

    /// Whether the table allows moving from `self` to `next`.
    #[must_use]
    pub fn can_transition_to(self, next: Self) -> bool {
        required_capability(self, next).is_some()
    }

    /// Wire words reachable from `self`, for the review panel.
    #[must_use]
    pub fn next_statuses(self) -> Vec<&'static str> {
        ALLOWED
            .iter()
            .filter(|transition| transition.from == self)
            .map(|transition| transition.to.as_str())
            .collect()
    }
}

impl Default for ReviewStatus {
    fn default() -> Self {
        Self::Draft
    }
}

/// The capability a transition requires, or `None` when the transition is not
/// in the table.
#[must_use]
pub fn required_capability(from: ReviewStatus, to: ReviewStatus) -> Option<Capability> {
    ALLOWED
        .iter()
        .find(|transition| transition.from == from && transition.to == to)
        .map(|transition| transition.capability)
}

/// Persisted review state: status, who moved it last, an optional comment and
/// the version used for stale-write rejection.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReviewState {
    pub status: ReviewStatus,
    pub version: i64,
    #[serde(default)]
    pub reviewer: String,
    #[serde(default)]
    pub comment: String,
    #[serde(default)]
    pub updated_at: String,
    #[serde(default)]
    pub updated_by: String,
}

impl Default for ReviewState {
    fn default() -> Self {
        Self {
            status: ReviewStatus::Draft,
            version: 0,
            reviewer: String::new(),
            comment: String::new(),
            updated_at: String::new(),
            updated_by: String::new(),
        }
    }
}

impl ReviewState {
    /// Versions the state after a validated transition.
    pub fn apply(
        &mut self,
        to: ReviewStatus,
        reviewer: &str,
        comment: &str,
        now: DateTime<Utc>,
    ) {
        self.version += 1;
        self.status = to;
        self.reviewer = reviewer.to_string();
        self.comment = comment.to_string();
        self.updated_at = timestamp(now);
        self.updated_by = reviewer.to_string();
    }
}

#[cfg(test)]
mod table_tests {
    use super::*;

    #[test]
    fn every_status_except_draft_has_an_inbound_transition() {
        for status in [
            ReviewStatus::InReview,
            ReviewStatus::ChangesRequested,
            ReviewStatus::Approved,
            ReviewStatus::SignedOff,
        ] {
            assert!(
                ALLOWED.iter().any(|transition| transition.to == status),
                "{} is unreachable",
                status.as_str()
            );
        }
    }

    #[test]
    fn unknown_status_words_are_rejected_not_defaulted() {
        assert_eq!(ReviewStatus::parse("signd_off"), None);
        assert_eq!(ReviewStatus::parse("signed_off"), Some(ReviewStatus::SignedOff));
    }

    #[test]
    fn draft_cannot_jump_straight_to_approved() {
        assert!(!ReviewStatus::Draft.can_transition_to(ReviewStatus::Approved));
        assert_eq!(required_capability(ReviewStatus::Draft, ReviewStatus::Approved), None);
    }
}
