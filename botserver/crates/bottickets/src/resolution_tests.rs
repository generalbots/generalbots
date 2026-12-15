use super::*;

fn manual_worksheet() -> Worksheet {
    Worksheet {
        source: None,
        steps: vec![Step {
            id: Uuid::new_v4(),
            text: "Check the synthetic device status".into(),
            outcome: Outcome::Worked,
            reason: "Status was available".into(),
            evidence: "https://example.invalid/check".into(),
        }],
        summary: "Customer confirms status is visible".into(),
        customer_confirmed: true,
        action: Action::Record,
        expected_status: "open".into(),
    }
}

#[test]
fn manual_resolution_has_no_required_article() {
    let worksheet = manual_worksheet();
    assert!(worksheet.validate().is_ok());
    assert!(worksheet.action.target().is_none());
}

#[test]
fn uncertain_and_skipped_steps_need_reasons() {
    let mut worksheet = manual_worksheet();
    worksheet.steps[0].reason.clear();
    for outcome in [Outcome::Tried, Outcome::Failed, Outcome::Skipped] {
        worksheet.steps[0].outcome = outcome;
        assert!(matches!(worksheet.validate(), Err(Failure::Invalid)));
    }
}

#[test]
fn repeated_step_ids_and_unsafe_evidence_are_rejected() {
    let mut worksheet = manual_worksheet();
    worksheet.steps[0].evidence = "file:///private".into();
    assert!(matches!(worksheet.validate(), Err(Failure::Invalid)));
    worksheet.steps[0].evidence.clear();
    worksheet.steps.push(Step {
        id: worksheet.steps[0].id,
        text: "Second synthetic step".into(),
        outcome: Outcome::Pending,
        reason: String::new(),
        evidence: String::new(),
    });
    assert!(matches!(worksheet.validate(), Err(Failure::Invalid)));
}
