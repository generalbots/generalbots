use super::*;

fn complete() -> RiskInput<'static> {
    RiskInput {
        legal_name: Some("Acme Customer"),
        tax_id: Some("000.000.000-00"),
        stored_score: None,
        document_count: 2,
        pending_documents: 0,
        case_status: Some("approved"),
        previously_rejected: false,
    }
}

#[test]
fn a_complete_approved_customer_scores_the_baseline() {
    let assessment = assess(&complete());
    assert_eq!(assessment.score, BASELINE);
    assert_eq!(assessment.level, "low");
    assert!(assessment.reasons.is_empty());
}

#[test]
fn missing_facts_add_their_reason_codes() {
    let input = RiskInput {
        legal_name: Some("  "),
        tax_id: None,
        document_count: 0,
        pending_documents: 0,
        case_status: Some("under_review"),
        previously_rejected: true,
        stored_score: None,
    };
    let assessment = assess(&input);
    for reason in [
        REASON_MISSING_LEGAL_NAME,
        REASON_MISSING_TAX_ID,
        REASON_NO_DOCUMENTS,
        REASON_UNDER_REVIEW,
        REASON_PREVIOUSLY_REJECTED,
    ] {
        assert!(
            assessment.reasons.iter().any(|r| r == reason),
            "missing {reason} in {:?}",
            assessment.reasons
        );
    }
    assert_eq!(assessment.score, 100);
    assert_eq!(assessment.level, "high");
}

#[test]
fn pending_documents_are_less_severe_than_no_documents() {
    let pending = assess(&RiskInput {
        document_count: 3,
        pending_documents: 1,
        ..complete()
    });
    let none = assess(&RiskInput {
        document_count: 0,
        pending_documents: 0,
        ..complete()
    });
    assert!(pending.score < none.score);
    assert!(pending.reasons.iter().any(|r| r == REASON_PENDING_DOCUMENTS));
    assert!(!pending.reasons.iter().any(|r| r == REASON_NO_DOCUMENTS));
}

#[test]
fn a_stored_score_can_raise_but_not_lower_the_assessment() {
    let raised = assess(&RiskInput {
        stored_score: Some(85),
        ..complete()
    });
    assert_eq!(raised.score, 85);
    assert_eq!(raised.level, "high");
    assert!(raised.reasons.iter().any(|r| r == REASON_STORED_SCORE));

    let lowered = assess(&RiskInput {
        stored_score: Some(0),
        ..complete()
    });
    assert_eq!(lowered.score, BASELINE);
    assert!(!lowered.reasons.iter().any(|r| r == REASON_STORED_SCORE));
}

#[test]
fn the_score_never_leaves_its_bounds() {
    let assessment = assess(&RiskInput {
        stored_score: Some(500),
        ..RiskInput::default()
    });
    assert_eq!(assessment.score, 100);
    assert_eq!(level_for(-10), "low");
    assert_eq!(level_for(40), "medium");
    assert_eq!(level_for(70), "high");
}

#[test]
fn scoring_is_deterministic() {
    let input = complete();
    assert_eq!(assess(&input), assess(&input));
}
