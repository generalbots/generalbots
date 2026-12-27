//! Deterministic offline fixture for the translation MVP journey.
//!
//! The demo text, terminology and request shape are fixed, so detection,
//! segmentation, glossary enforcement and the idempotency fingerprint can be
//! asserted without a provider, a database or a browser. The owner dimension
//! of the fingerprint proves the fixture's request key stays tenant-scoped.

use super::detect;
use super::glossary::{enforce, GlossaryTerm};
use super::job::{fingerprint, JobMode};
use super::segments;
use super::strategy::Strategy;

const DEMO_SOURCE: &str = "Quarterly report\n\nThe invoice is overdue. Please confirm the ledger.";

fn term(source: &str, target: &str) -> GlossaryTerm {
    GlossaryTerm {
        source: source.to_string(),
        target: target.to_string(),
        note: String::new(),
        case_sensitive: false,
    }
}

fn demo_terms() -> Vec<GlossaryTerm> {
    vec![term("invoice", "Fatura"), term("ledger", "Livro Razão")]
}

#[test]
fn fixture_journey_is_deterministic_and_owner_scoped() {
    let first = detect::detect(DEMO_SOURCE);
    let second = detect::detect(DEMO_SOURCE);
    assert_eq!(first, second);
    assert_eq!(first.language, "en");

    let slices = segments::split(DEMO_SOURCE);
    assert_eq!(
        slices,
        vec![
            "Quarterly report".to_string(),
            "The invoice is overdue. Please confirm the ledger.".to_string(),
        ]
    );

    let (target, report) = enforce(
        "The invoice is overdue.",
        "A fatura está atrasada.",
        &demo_terms(),
    );
    assert_eq!(target, "A Fatura está atrasada.");
    assert_eq!(report.applied, vec!["invoice".to_string()]);
    assert!(report.misses.is_empty());

    let key = |owner: &str| {
        fingerprint(
            owner,
            DEMO_SOURCE,
            "pt-BR",
            JobMode::Faithful,
            Strategy::Reflective,
            &["demo-glossary".to_string()],
            &demo_terms(),
        )
    };
    assert_eq!(key("owner-a"), key("owner-a"));
    assert_ne!(key("owner-a"), key("owner-b"));
}
