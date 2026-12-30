use super::*;

    #[test]
    fn destinations_carry_a_return_reference() {
        let thread = Uuid::nil();
        assert!(FollowUp::Task
            .destination(thread, "Budget", "")
            .contains("from_mail=00000000-0000-0000-0000-000000000000"));
        assert!(FollowUp::Calendar
            .destination(thread, "Budget", "2026-12-20T10:00")
            .contains("start=2026-12-20T10%3A00"));
    }

    #[test]
    fn the_same_payload_has_the_same_idempotency_key() {
        let payload = r#"{"title":"Budget"}"#;
        assert_eq!(
            stable_key(FollowUp::Task, payload),
            stable_key(FollowUp::Task, payload)
        );
        assert_ne!(
            stable_key(FollowUp::Task, payload),
            stable_key(FollowUp::Calendar, payload)
        );
    }

    #[test]
    fn the_preview_never_claims_the_action_is_complete() {
        let prepared = PreparedAction {
            id: Uuid::nil(),
            action: FollowUp::Task,
            status: "prepared".to_string(),
            thread_id: Uuid::nil(),
            title: "Budget".to_string(),
            start: "2026-12-20T10:00".to_string(),
            destination: "/tasks?from_mail=x".to_string(),
            permissions: "Workspace".to_string(),
            preview_at: "2026-12-13T10:00:00+00:00".to_string(),
            attached: vec!["budget.pdf".to_string()],
            participants: vec!["guest@example.com".to_string()],
            calendar_id: Some("primary".to_string()),
            retry: false,
        };
        let html = preview_html(&prepared);
        assert!(html.contains(r#"data-status="prepared""#), "{html}");
        assert!(html.contains("mail-followup-status"), "{html}");
        assert!(!html.contains(r#"data-status="completed""#), "{html}");
        assert!(html.contains("budget.pdf"), "{html}");
        assert!(!html.contains(r#"target="_blank""#), "{html}");
        assert!(html.contains("data-mail-followup-open"), "{html}");
        assert!(html.contains("data-followup-app=\"tasks\""), "{html}");
        assert!(html.contains("data-followup-participants"), "{html}");
        assert!(html.contains("guest@example.com"), "{html}");
    }

    #[test]
    fn participants_are_normalized_and_bounded() {
        let values = vec![
            "Ana <ANA@example.com>".to_string(),
            "ana@example.com".to_string(),
            "not-an-address".to_string(),
            "bo@example.com".to_string(),
        ];
        let normalized = normalized_followup_emails(&values);
        assert_eq!(normalized, vec!["ana@example.com", "bo@example.com"]);
    }
}