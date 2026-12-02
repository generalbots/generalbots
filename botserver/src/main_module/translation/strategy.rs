//! Translation strategies, named in plain language (#3096).
//!
//! The strategy picker a reviewer sees never exposes a model id: it offers
//! three named ways of translating, each with the cost and the latency it adds
//! described in words. The engine turns the choice into a prompt instruction,
//! so the same choice behaves the same way behind any provider.

use serde::{Deserialize, Serialize};

/// How the text is translated.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Strategy {
    /// One pass over the text.
    #[default]
    Direct,
    /// One pass, then a rewrite in plain language.
    Paraphrase,
    /// Translate, reread the source against the result, then correct.
    Reflective,
}

/// One picker option, exactly as the workspace renders it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct StrategyOption {
    /// Wire name (`direct`, `paraphrase`, `reflective`).
    pub id: &'static str,
    /// Short name shown in the picker.
    pub name: &'static str,
    /// What the strategy does, in one sentence.
    pub summary: &'static str,
    /// Relative cost, in words.
    pub cost: &'static str,
    /// Relative speed, in words.
    pub speed: &'static str,
    /// Model passes the strategy costs.
    pub passes: u8,
}

impl Strategy {
    /// Resolves a strategy from the picker value, tolerating the synonyms a
    /// reviewer types. An unknown name answers `None` instead of a silent
    /// default that would charge for a strategy nobody chose.
    #[must_use]
    pub fn from_label(label: &str) -> Option<Self> {
        match label.trim().to_ascii_lowercase().as_str() {
            "direct" | "one-pass" | "single-pass" => Some(Self::Direct),
            "paraphrase" | "plain" | "plain-language" => Some(Self::Paraphrase),
            "reflective" | "multi-pass" | "review" => Some(Self::Reflective),
            _ => None,
        }
    }

    /// Wire name for API bodies and persisted rows.
    #[must_use]
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Direct => "direct",
            Self::Paraphrase => "paraphrase",
            Self::Reflective => "reflective",
        }
    }

    /// The picker entry for this strategy.
    #[must_use]
    pub fn option(&self) -> StrategyOption {
        match self {
            Self::Direct => StrategyOption {
                id: self.as_str(),
                name: "Direct",
                summary: "One pass over the text, closest to the source.",
                cost: "lowest cost",
                speed: "fastest",
                passes: 1,
            },
            Self::Paraphrase => StrategyOption {
                id: self.as_str(),
                name: "Paraphrase",
                summary: "One pass, then a rewrite in plain, direct language.",
                cost: "medium cost",
                speed: "medium speed",
                passes: 2,
            },
            Self::Reflective => StrategyOption {
                id: self.as_str(),
                name: "Reflective",
                summary: "Translate, reread the source against the result, then correct it.",
                cost: "highest cost",
                speed: "slowest",
                passes: 3,
            },
        }
    }

    /// Every picker option, cheapest first.
    #[must_use]
    pub fn all() -> Vec<StrategyOption> {
        vec![
            Self::Direct.option(),
            Self::Paraphrase.option(),
            Self::Reflective.option(),
        ]
    }

    /// The instruction the model receives for this strategy.
    #[must_use]
    pub fn instruction(&self) -> &'static str {
        match self {
            Self::Direct => {
                "Translate each segment once, keeping the meaning and the register of the source."
            }
            Self::Paraphrase => {
                "Translate each segment once, then rewrite it in plain, direct language that a \
                 non-specialist reads without effort."
            }
            Self::Reflective => {
                "Translate each segment, reread the source against your translation, and correct \
                 anything that drifted before answering."
            }
        }
    }

    /// The follow-up passes this strategy runs after the first translation.
    ///
    /// Each pass is a real model call, which is what makes the picker's cost and
    /// speed labels true rather than decorative: a direct translation costs one
    /// call, a paraphrase two, a reflective one three.
    #[must_use]
    pub fn follow_up_passes(&self) -> Vec<&'static str> {
        match self {
            Self::Direct => Vec::new(),
            Self::Paraphrase => vec![REWRITE_PASS],
            Self::Reflective => vec![REWRITE_PASS, REVIEW_PASS],
        }
    }
}

/// Rewrites a draft in plain language.
pub const REWRITE_PASS: &str = "Rewrite each segment in plain, direct language that a \
                               non-specialist reads without effort. Keep the meaning, the \
                               numbers and the order.";

/// Rereads a draft against its source and corrects what drifted.
pub const REVIEW_PASS: &str = "Compare each segment with its source and correct anything \
                              that drifted: a wrong number, a dropped condition, an invented \
                              detail. Reply with the corrected segments only.";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn labels_resolve_and_unknown_names_answer_none() {
        assert_eq!(Strategy::from_label("direct"), Some(Strategy::Direct));
        assert_eq!(
            Strategy::from_label(" Paraphrase "),
            Some(Strategy::Paraphrase)
        );
        assert_eq!(
            Strategy::from_label("multi-pass"),
            Some(Strategy::Reflective)
        );
        assert_eq!(Strategy::from_label("some-model-id"), None);
    }

    #[test]
    fn options_describe_cost_and_speed_in_words() {
        let options = Strategy::all();
        assert_eq!(options.len(), 3);
        assert_eq!(options[0].id, "direct");
        assert_eq!(options[2].id, "reflective");
        assert!(options[0].cost.contains("lowest"));
        assert!(options[2].cost.contains("highest"));
        assert!(options[0].speed.contains("fastest"));
        assert!(options[2].speed.contains("slowest"));
        for option in &options {
            assert!(!option.summary.is_empty());
            assert!(!option.name.is_empty());
        }
        assert!(options[2].passes > options[0].passes);
        assert!(Strategy::Direct.instruction().contains("once"));
    }

    #[test]
    fn each_strategy_adds_the_follow_up_passes_it_promises() {
        assert!(Strategy::Direct.follow_up_passes().is_empty());
        assert_eq!(Strategy::Paraphrase.follow_up_passes().len(), 1);
        assert_eq!(Strategy::Reflective.follow_up_passes().len(), 2);
        for strategy in [Strategy::Direct, Strategy::Paraphrase, Strategy::Reflective] {
            let option = strategy.option();
            assert_eq!(option.passes as usize, 1 + strategy.follow_up_passes().len());
        }
    }
}
