//! Tests for the published risk criteria (ISO 27001 clause 6.1.2/6.1.3).

use chrono::NaiveDate;

use super::*;

fn date(year: i32, month: u32, day: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(year, month, day).unwrap_or_default()
}

#[test]
fn both_scales_cover_every_score_exactly_once() {
    for score in MIN_SCORE..=MAX_SCORE {
        assert_eq!(
            likelihood_criterion(score).map(|item| item.score),
            Some(score)
        );
        assert_eq!(impact_criterion(score).map(|item| item.score), Some(score));
    }
    assert!(likelihood_criterion(0).is_none());
    assert!(impact_criterion(6).is_none());
    assert_eq!(LIKELIHOOD_SCALE.len(), 5);
    assert_eq!(IMPACT_SCALE.len(), 5);
}

#[test]
fn the_band_table_is_contiguous_and_matches_the_register_bands() {
    let rules = band_rules();
    assert_eq!(rules.len(), 4);
    assert_eq!(rules[0].min_score, 1);
    assert_eq!(rules[3].max_score, 25);
    for pair in rules.windows(2) {
        assert_eq!(pair[0].max_score + 1, pair[1].min_score);
    }
    for rule in rules {
        for score in rule.min_score..=rule.max_score {
            assert_eq!(RiskBand::from_score(score), rule.band);
        }
        assert_eq!(rule.band.max_review_days(), rule.max_review_days);
        assert_eq!(rule.band.required_authority(), rule.required_authority);
    }
    assert_eq!(RiskBand::from_score(0), RiskBand::Low);
    assert_eq!(RiskBand::from_score(99), RiskBand::Critical);
}

#[test]
fn the_product_is_clamped_to_the_published_domain() {
    assert_eq!(risk_score(4, 5), 20);
    assert_eq!(risk_score(0, 9), 5);
    assert_eq!(risk_score(9, 9), 25);
    assert_eq!(RiskBand::from_scores(4, 5), RiskBand::Critical);
    assert_eq!(RiskBand::from_scores(2, 2), RiskBand::Low);
}

#[test]
fn invalid_and_inflated_residual_scores_are_rejected() {
    let defects = check_scores(6, 0, Some((7, 1)));
    for field in [
        "likelihood_score",
        "impact_score",
        "residual_likelihood_score",
    ] {
        assert!(
            defects.iter().any(|defect| defect.field == field),
            "missing defect for {field}: {defects:?}"
        );
    }

    let inflated = check_scores(2, 3, Some((5, 5)));
    assert!(
        inflated
            .iter()
            .any(|defect| defect.field == "residual_risk_score")
    );
}

#[test]
fn acceptance_escalates_with_the_band() {
    let as_of = date(2026, 12, 13);
    let review = date(2027, 1, 1);

    let low = check_acceptance(
        RiskBand::Low,
        Some(AcceptanceAuthority::RiskOwner),
        Some(review),
        as_of,
        Some("Compensating control A.5.1"),
    );
    assert!(low.is_empty(), "{low:?}");

    let critical = check_acceptance(
        RiskBand::Critical,
        Some(AcceptanceAuthority::Ciso),
        Some(date(2027, 1, 2)),
        as_of,
        Some("Board-approved, time-boxed pilot"),
    );
    assert!(critical.iter().any(
        |defect| defect.field == "accepting_authority" && defect.message.contains("executive")
    ));
    assert!(
        critical
            .iter()
            .any(|defect| defect.field == "next_review"
                && defect.message.contains("at most 30 days"))
    );
}

#[test]
fn an_higher_authority_may_accept_a_lower_band() {
    let as_of = date(2026, 12, 13);
    let defects = check_acceptance(
        RiskBand::Medium,
        Some(AcceptanceAuthority::Executive),
        Some(date(2027, 3, 1)),
        as_of,
        Some("Accepted for the migration window"),
    );
    assert!(defects.is_empty(), "{defects:?}");
}

#[test]
fn acceptance_without_rationale_authority_or_review_is_never_a_pass() {
    let as_of = date(2026, 12, 13);
    let defects = check_acceptance(RiskBand::High, None, None, as_of, None);
    for field in ["description", "accepting_authority", "next_review"] {
        assert!(
            defects.iter().any(|defect| defect.field == field),
            "missing {field}: {defects:?}"
        );
    }
}

#[test]
fn an_expired_review_date_is_rejected() {
    let as_of = date(2026, 12, 13);
    let defects = check_acceptance(
        RiskBand::Low,
        Some(AcceptanceAuthority::RiskOwner),
        Some(as_of),
        as_of,
        Some("Rationale"),
    );
    assert!(defects.iter().any(|defect| defect.field == "next_review"));
}

#[test]
fn authority_labels_are_normalized_but_never_guessed() {
    assert_eq!(
        AcceptanceAuthority::from_key("risk owner"),
        Some(AcceptanceAuthority::RiskOwner)
    );
    assert_eq!(
        AcceptanceAuthority::from_key("Head-of-Data"),
        Some(AcceptanceAuthority::DomainLead)
    );
    assert_eq!(
        AcceptanceAuthority::from_key("CISO"),
        Some(AcceptanceAuthority::Ciso)
    );
    assert_eq!(
        AcceptanceAuthority::from_key("board"),
        Some(AcceptanceAuthority::Executive)
    );
    assert_eq!(AcceptanceAuthority::from_key("somebody"), None);
}
