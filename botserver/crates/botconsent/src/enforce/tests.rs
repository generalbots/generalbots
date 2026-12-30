use std::collections::HashMap;
use std::time::Instant;

use uuid::Uuid;

use crate::models::{ConsentScope, Decision};

use super::resolve::{resolve_in_memory, take_approved_match_scoped_from};
use super::service::{sweep_maps, ttl};
use super::{PendingMap, PendingRequest, ResolvedOutcome};

    fn req(id: &str) -> PendingRequest {
        PendingRequest {
            request_id: id.to_string(),
            user_id: Uuid::nil(),
            app_id: "xrm".to_string(),
            action_class: "create".to_string(),
            detail: serde_json::json!({ "name": "cmd" }),
            thread_id: None,
            run_id: None,
            risk_tier: "medium".to_string(),
        }
    }

    fn maps() -> (PendingMap, PendingMap) {
        (HashMap::new(), HashMap::new())
    }

    #[test]
    fn allow_once_marks_consumed_exactly_once() {
        let (mut p, mut a) = maps();
        p.insert("r1".into(), (req("r1"), Instant::now()));
        let out = resolve_in_memory(&mut p, &mut a, "r1", Decision::AllowOnce, Instant::now())
            .expect("transition ok");
        assert!(matches!(out, ResolvedOutcome::ConsumeOnce(_)));
        assert!(!p.contains_key("r1"));
        assert_eq!(
            take_from(&mut a, "r1").map(|r| r.request_id),
            Some("r1".to_string())
        );
        assert!(take_from(&mut a, "r1").is_none());
    }

    #[test]
    fn scoped_vibe_allow_once_only_consumes_matching_thread_project_and_intent() {
        let user_id = Uuid::from_u128(4344);
        let mut approved = HashMap::new();
        for (id, thread, project, intent) in [
            ("other-thread", "thread-b", "project-a", "Inspect project A"),
            ("other-project", "thread-a", "project-b", "Inspect project B"),
            ("other-intent", "thread-a", "project-a", "Edit project A"),
            ("matching", "thread-a", "project-a", "Inspect project A"),
        ] {
            let mut request = req(id);
            request.user_id = user_id;
            request.app_id = "vibe".to_string();
            request.action_class = "create".to_string();
            request.thread_id = Some(thread.to_string());
            request.detail = serde_json::json!({
                "project_id": project,
                "intent": intent,
                "params": { "project_id": project, "intent": intent },
                "resume": { "kind": "vibe_run" },
            });
            approved.insert(id.to_string(), (request, Instant::now()));
        }

        let matched = take_approved_match_scoped_from(
            &mut approved, user_id, "vibe", "create", "thread-a", "project-a", "Inspect project A",
        );
        assert_eq!(matched.map(|request| request.request_id), Some("matching".to_string()));
        assert_eq!(approved.len(), 3, "mismatched approvals remain available");
        assert!(approved.contains_key("other-thread"));
        assert!(approved.contains_key("other-project"));
        assert!(approved.contains_key("other-intent"));
    }

    #[test]
    fn scoped_vibe_allow_once_fails_closed_when_scope_is_incomplete() {
        let user_id = Uuid::from_u128(4345);
        let mut approved = HashMap::new();
        let mut request = req("incomplete");
        request.user_id = user_id;
        request.app_id = "vibe".to_string();
        request.action_class = "create".to_string();
        request.thread_id = Some("thread-a".to_string());
        request.detail = serde_json::json!({ "project_id": "project-a", "intent": "Inspect" });
        approved.insert("incomplete".to_string(), (request, Instant::now()));

        assert!(take_approved_match_scoped_from(
            &mut approved, user_id, "vibe", "create", "", "project-a", "Inspect",
        )
        .is_none());
        assert!(take_approved_match_scoped_from(
            &mut approved, user_id, "vibe", "create", "thread-a", "", "Inspect",
        )
        .is_none());
        assert!(approved.contains_key("incomplete"), "invalid scope does not consume approval");
    }

    #[test]
    fn always_does_not_populate_approved_once() {
        let (mut p, mut a) = maps();
        p.insert("r2".into(), (req("r2"), Instant::now()));
        let out = resolve_in_memory(&mut p, &mut a, "r2", Decision::Always, Instant::now())
            .expect("transition ok");
        assert_eq!(out, ResolvedOutcome::PersistGrant(req("r2"), ConsentScope::Always));
        assert!(a.is_empty());
        assert!(p.is_empty());
    }

    #[test]
    fn deny_records_without_approval() {
        let (mut p, mut a) = maps();
        p.insert("r3".into(), (req("r3"), Instant::now()));
        let out = resolve_in_memory(&mut p, &mut a, "r3", Decision::Deny, Instant::now())
            .expect("transition ok");
        assert!(matches!(out, ResolvedOutcome::RecordDenial(_)));
        assert!(a.is_empty());
        assert!(p.is_empty());
    }

    #[test]
    fn unknown_and_expired_requests_are_rejected() {
        let (mut p, mut a) = maps();
        assert!(resolve_in_memory(&mut p, &mut a, "ghost", Decision::AllowOnce, Instant::now()).is_err());

        let stale_born = Instant::now().checked_sub(ttl()).unwrap_or_else(Instant::now);
        p.insert("old".into(), (req("old"), stale_born));
        assert!(resolve_in_memory(&mut p, &mut a, "old", Decision::AllowOnce, Instant::now()).is_err());
    }

    #[test]
    fn sweeper_drops_expired_entries_only() {
        let (mut p, mut a) = maps();
        let fresh = Instant::now();
        let stale = fresh.checked_sub(ttl()).unwrap_or(fresh);
        p.insert("fresh".into(), (req("fresh"), fresh));
        p.insert("stale".into(), (req("stale"), stale));
        a.insert("astale".into(), (req("astale"), stale));
        sweep_maps(&mut p, &mut a, fresh);
        assert!(p.contains_key("fresh"));
        assert!(!p.contains_key("stale"));
        assert!(!a.contains_key("astale"));
    }

    fn take_from(
        a: &mut PendingMap,
        id: &str,
    ) -> Option<PendingRequest> {
        a.remove(id).map(|(req, _)| req)
    }
