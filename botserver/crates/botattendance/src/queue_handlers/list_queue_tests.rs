use super::*;

    fn queued() -> serde_json::Value {
        serde_json::json!({
            "needs_human": true,
            "status": "queued",
            "transfer_requested_at": "2026-01-01T00:00:00Z"
        })
    }

    #[test]
    fn only_marked_sessions_enter_the_queue() {
        assert!(needs_human(&queued()));
        assert!(!needs_human(&serde_json::json!({"status": "queued"})));
        assert!(!needs_human(&serde_json::json!({"needs_human": "yes"})));
    }

    #[test]
    fn an_unassigned_transfer_waits_and_an_assigned_one_is_active() {
        assert!(matches!(queue_status(&queued()), QueueStatus::Waiting));
        let mut context = queued();
        context["assigned_to"] = serde_json::json!(Uuid::new_v4().to_string());
        assert!(matches!(queue_status(&context), QueueStatus::Active));
        context["status"] = serde_json::json!("resolved");
        assert!(matches!(queue_status(&context), QueueStatus::Resolved));
    }

    #[test]
    fn assigned_agent_ignores_ids_that_are_not_uuids() {
        let mut context = queued();
        assert_eq!(assigned_agent(&context), None);
        context["assigned_to"] = serde_json::json!("joao");
        assert_eq!(assigned_agent(&context), None);
        let id = Uuid::new_v4();
        context["assigned_to"] = serde_json::json!(id.to_string());
        assert_eq!(assigned_agent(&context), Some(id));
    }
