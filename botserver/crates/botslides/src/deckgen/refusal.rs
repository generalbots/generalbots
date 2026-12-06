//! Typed refusals for prompt-to-deck generation (#3095).
//!
//! Generation is all or nothing. A prompt that is empty, or a model answer that
//! cannot be read as slides, is refused with one of these variants **before** a
//! single slide is built, so a caller never receives a half-written deck. The
//! variant carries a stable `code` the API returns next to the message, and the
//! detail text is always generated here and clipped, never a raw third-party
//! error.

use super::spec::sanitize_text;
use std::fmt;

/// Longest detail string a refusal carries, in characters.
const MAX_DETAIL_CHARS: usize = 180;

/// Why a generation request produced no deck.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DeckError {
    /// The request carried neither a prompt nor a model outline.
    EmptyPrompt,
    /// The model answer is not an outline that can be read as slides.
    UnparseableModelOutput { detail: String },
    /// The outline parsed but named no slide at all.
    NoSlides,
    /// The outline named more slides than a deck may hold.
    TooManySlides { found: usize, max: usize },
    /// The outline parsed into a spec the layout engine cannot build.
    InvalidSpec { detail: String },
}

impl DeckError {
    /// Stable machine code returned beside the message.
    pub fn code(&self) -> &'static str {
        match self {
            Self::EmptyPrompt => "slides.deck.empty_prompt",
            Self::UnparseableModelOutput { .. } => "slides.deck.unparseable_model_output",
            Self::NoSlides => "slides.deck.no_slides",
            Self::TooManySlides { .. } => "slides.deck.too_many_slides",
            Self::InvalidSpec { .. } => "slides.deck.invalid_spec",
        }
    }

    /// The sentence a caller shows the user. Free of markup and raw errors.
    pub fn message(&self) -> String {
        match self {
            Self::EmptyPrompt => "Describe the deck you want in a sentence".to_string(),
            Self::UnparseableModelOutput { detail } => {
                format!("The generated outline could not be read as slides: {detail}")
            }
            Self::NoSlides => "The generated outline named no slides".to_string(),
            Self::TooManySlides { found, max } => {
                format!("The generated outline named {found} slides; a deck holds at most {max}")
            }
            Self::InvalidSpec { detail } => {
                format!("The generated outline is not a valid deck: {detail}")
            }
        }
    }

    /// The clipped detail, when the variant carries one.
    pub fn detail(&self) -> Option<&str> {
        match self {
            Self::UnparseableModelOutput { detail } | Self::InvalidSpec { detail } => {
                Some(detail.as_str())
            }
            Self::EmptyPrompt | Self::NoSlides | Self::TooManySlides { .. } => None,
        }
    }

    /// A refusal for a model answer that is not an outline.
    pub fn unparseable(detail: &str) -> Self {
        Self::UnparseableModelOutput {
            detail: sanitize_text(detail, MAX_DETAIL_CHARS),
        }
    }

    /// A refusal for an outline the layout engine cannot build.
    pub fn invalid_spec(detail: &str) -> Self {
        Self::InvalidSpec {
            detail: sanitize_text(detail, MAX_DETAIL_CHARS),
        }
    }
}

impl fmt::Display for DeckError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{} ({})", self.message(), self.code())
    }
}

impl std::error::Error for DeckError {}

/// The generation result type: a whole artifact, or a typed refusal.
pub type DeckResult<T> = Result<T, DeckError>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_refusal_carries_a_stable_code() {
        let refusals = [
            DeckError::EmptyPrompt,
            DeckError::unparseable("not json"),
            DeckError::NoSlides,
            DeckError::TooManySlides { found: 40, max: 30 },
            DeckError::invalid_spec("slide 0 has no title"),
        ];
        for refusal in refusals {
            assert!(
                refusal.code().starts_with("slides.deck."),
                "unexpected code {}",
                refusal.code()
            );
            assert!(!refusal.message().is_empty());
        }
        assert_eq!(
            DeckError::unparseable("x").code(),
            "slides.deck.unparseable_model_output"
        );
    }

    #[test]
    fn a_refusal_detail_is_clipped_and_never_carries_markup() {
        let hostile = format!("<script>alert(1)</script>{}", "x".repeat(400));
        let refusal = DeckError::unparseable(&hostile);
        let detail = refusal.detail().unwrap_or_default();
        assert!(!detail.contains('<'));
        assert!(detail.chars().count() <= MAX_DETAIL_CHARS);
        assert!(!refusal.message().contains('<'));
    }

    #[test]
    fn a_no_slide_refusal_has_no_detail() {
        assert!(DeckError::NoSlides.detail().is_none());
        assert!(DeckError::EmptyPrompt.detail().is_none());
    }
}
