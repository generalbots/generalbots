//! Bounded conversion receipts and the package assessment result.

use serde::Serialize;

use super::{
    action_for, AssessmentOutcome, ContentAction, ContentFeature, ConversionSurface, OfficeFamily,
    MAX_REPORT_ITEMS, MAX_REPORT_NAME_CHARS,
};

/// A bounded, machine-readable conversion receipt.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct ConversionReceipt {
    pub preserved: usize,
    pub omitted: usize,
    pub neutralized: usize,
    pub unsupported: usize,
    pub refused: usize,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub items: Vec<ReceiptItem>,
}

/// One removed or neutralized item. Names are bounded; targets are never
/// echoed in full by callers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ReceiptItem {
    pub feature: ContentFeature,
    pub name: String,
    pub action: ContentAction,
}

impl ConversionReceipt {
    /// Records one decision and increments the matching counter.
    pub fn record(&mut self, feature: ContentFeature, name: &str, action: ContentAction) {
        match action {
            ContentAction::PreserveInert => self.preserved = self.preserved.saturating_add(1),
            ContentAction::Strip => self.omitted = self.omitted.saturating_add(1),
            ContentAction::Neutralize => self.neutralized = self.neutralized.saturating_add(1),
            ContentAction::Refuse => self.refused = self.refused.saturating_add(1),
            ContentAction::FailClosed => {
                self.unsupported = self.unsupported.saturating_add(1);
                self.refused = self.refused.saturating_add(1);
            }
        }
        if self.items.len() < MAX_REPORT_ITEMS {
            let mut bounded = name.to_string();
            if bounded.chars().count() > MAX_REPORT_NAME_CHARS {
                bounded = bounded.chars().take(MAX_REPORT_NAME_CHARS).collect();
            }
            self.items.push(ReceiptItem {
                feature,
                name: bounded,
                action,
            });
        }
    }

    /// Records an element the policy cannot classify. The element is already
    /// removed by the caller; the receipt keeps the unsupported count explicit
    /// without pretending the whole fragment was refused.
    pub fn record_unsupported(&mut self, feature: ContentFeature, name: &str) {
        self.unsupported = self.unsupported.saturating_add(1);
        if self.items.len() < MAX_REPORT_ITEMS {
            let mut bounded = name.to_string();
            if bounded.chars().count() > MAX_REPORT_NAME_CHARS {
                bounded = bounded.chars().take(MAX_REPORT_NAME_CHARS).collect();
            }
            self.items.push(ReceiptItem {
                feature,
                name: bounded,
                action: ContentAction::Neutralize,
            });
        }
    }

    /// Applies the table lookup and records the decision.
    pub fn apply(
        &mut self,
        feature: ContentFeature,
        name: &str,
        surface: ConversionSurface,
    ) -> ContentAction {
        let action = action_for(feature, surface);
        self.record(feature, name, action);
        action
    }

    /// Merge a second receipt (package inventory plus HTML sanitization).
    pub fn merge(&mut self, other: &Self) {
        self.preserved = self.preserved.saturating_add(other.preserved);
        self.omitted = self.omitted.saturating_add(other.omitted);
        self.neutralized = self.neutralized.saturating_add(other.neutralized);
        self.unsupported = self.unsupported.saturating_add(other.unsupported);
        self.refused = self.refused.saturating_add(other.refused);
        for item in &other.items {
            if self.items.len() >= MAX_REPORT_ITEMS {
                break;
            }
            self.items.push(item.clone());
        }
    }

    /// Concise receipt for an HTML comment. Empty when nothing was removed.
    #[must_use]
    pub fn html_comment(&self) -> String {
        if self.omitted == 0
            && self.neutralized == 0
            && self.unsupported == 0
            && self.refused == 0
        {
            return String::new();
        }
        format!(
            "<!-- gb-active-content preserved={} omitted={} neutralized={} unsupported={} refused={} -->",
            self.preserved, self.omitted, self.neutralized, self.unsupported, self.refused
        )
    }
}

/// Assessment of one package or fragment.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Assessment {
    pub family: OfficeFamily,
    pub outcome: AssessmentOutcome,
    pub receipt: ConversionReceipt,
}

impl Assessment {
    #[must_use]
    pub fn is_allowed(&self) -> bool {
        self.outcome == AssessmentOutcome::Allowed
    }

    pub(crate) fn allowed(family: OfficeFamily) -> Self {
        Self {
            family,
            outcome: AssessmentOutcome::Allowed,
            receipt: ConversionReceipt::default(),
        }
    }

    pub(crate) fn note(&mut self, feature: ContentFeature, name: &str, surface: ConversionSurface) {
        let action = self.receipt.apply(feature, name, surface);
        if matches!(action, ContentAction::Refuse | ContentAction::FailClosed) {
            self.outcome = AssessmentOutcome::Refused;
        }
    }
}

/// A package or boundary error. The caller must not convert on `Err`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PolicyError {
    pub code: &'static str,
}

impl PolicyError {
    #[must_use]
    pub fn new(code: &'static str) -> Self {
        Self { code }
    }
}

impl std::fmt::Display for PolicyError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "office active-content policy: {}", self.code)
    }
}

impl std::error::Error for PolicyError {}
