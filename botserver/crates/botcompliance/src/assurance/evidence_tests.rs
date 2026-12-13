    use super::*;
    use chrono::Duration;

    fn now() -> DateTime<Utc> {
        Utc::now()
    }

    fn item(kind: &str, status: &str, age_days: i64) -> EvidenceItem {
        let at = now() - Duration::days(age_days);
        EvidenceItem {
            evidence_type: kind.to_string(),
            status: status.to_string(),
            approved_at: Some(at),
            created_at: at,
        }
    }

    fn classify(items: &[EvidenceItem]) -> ControlAssurance {
        classify_control(items, now(), &AssurancePolicy::default())
    }

    #[test]
    fn an_empty_control_has_no_assurance() {
        let result = classify(&[]);
        assert_eq!(result.stage, AssuranceStage::None);
        assert!(!result.documented);
        assert!(!result.tested);
        assert!(!result.operating);
        assert!(!result.complete);
        assert_eq!(result.gaps.len(), 3);
    }

    #[test]
    fn a_draft_policy_does_not_count_as_documented() {
        let result = classify(&[item("policy", "draft", 1)]);
        assert!(!result.documented);
        assert_eq!(result.stage, AssuranceStage::None);
        assert_eq!(result.pending_count, 1);
    }

    #[test]
    fn an_approved_policy_is_documented_but_not_operating() {
        let result = classify(&[item("information_security_policy", "approved", 400)]);
        assert!(result.documented);
        assert!(!result.tested);
        assert!(!result.operating);
        assert_eq!(result.stage, AssuranceStage::Documented);
        assert!(!result.complete);
    }

    #[test]
    fn a_test_without_a_policy_still_reports_tested_and_names_the_gap() {
        let result = classify(&[item("penetration_test_report", "approved", 20)]);
        assert!(result.tested);
        assert_eq!(result.stage, AssuranceStage::Tested);
        assert!(result.gaps.iter().any(|gap| gap.contains("documented")));
    }

    #[test]
    fn all_three_tiers_are_required_for_operating_complete() {
        let result = classify(&[
            item("access_control_policy", "approved", 300),
            item("internal_audit_report", "approved", 40),
            item("monitoring_alert", "approved", 5),
        ]);
        assert!(result.documented);
        assert!(result.tested);
        assert!(result.operating);
        assert!(result.complete);
        assert_eq!(result.stage, AssuranceStage::Operating);
        assert!(result.gaps.is_empty());
    }

    #[test]
    fn stale_operating_evidence_stops_being_operating() {
        let result = classify(&[
            item("policy", "approved", 300),
            item("test_report", "approved", 40),
            item("access_log", "approved", 120),
        ]);
        assert!(result.tested);
        assert!(!result.operating);
        assert_eq!(result.stage, AssuranceStage::Tested);
        assert_eq!(result.expired_count, 1);
        assert!(result
            .gaps
            .iter()
            .any(|gap| gap.contains("outside the validity window")));
    }

    #[test]
    fn stale_tests_stop_counting_as_tested() {
        let result = classify(&[
            item("policy", "approved", 300),
            item("test_report", "approved", 500),
        ]);
        assert!(result.documented);
        assert!(!result.tested);
        assert_eq!(result.stage, AssuranceStage::Documented);
    }

    #[test]
    fn evidence_types_are_classified_by_their_family() {
        assert_eq!(
            EvidenceKind::from_type("policy"),
            EvidenceKind::Documented
        );
        assert_eq!(
            EvidenceKind::from_type("procedure_v2"),
            EvidenceKind::Documented
        );
        assert_eq!(
            EvidenceKind::from_type("pen-test-report"),
            EvidenceKind::Tested
        );
        assert_eq!(
            EvidenceKind::from_type("audit_report"),
            EvidenceKind::Tested
        );
        assert_eq!(
            EvidenceKind::from_type("audit_log"),
            EvidenceKind::Operating
        );
        assert_eq!(
            EvidenceKind::from_type("SIEM dashboard"),
            EvidenceKind::Operating
        );
        assert_eq!(
            EvidenceKind::from_type("mystery artifact"),
            EvidenceKind::Unknown
        );
    }

    #[test]
    fn an_unclassified_approved_item_is_surfaced_not_guessed() {
        let result = classify(&[item("artifact", "approved", 1)]);
        assert_eq!(result.stage, AssuranceStage::None);
        assert_eq!(result.unclassified_count, 1);
        assert!(result
            .gaps
            .iter()
            .any(|gap| gap.contains("unrecognised type")));
    }
