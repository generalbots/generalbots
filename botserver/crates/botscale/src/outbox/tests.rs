    use super::*;
    use serde_json::json;

    #[test]
    fn rollback_produces_neither_visible_result_nor_event() {
        let log = OutboxLog::new();
        let result: Result<((), EventEnvelope), String> = log.append_with_business_write(
            || -> Result<(), String> { Err("transaction rolled back".to_string()) },
            "t1",
            "chat-1",
            "chat.done",
            json!({"ok": true}),
            10,
            Some("idem-rollback".to_string()),
        );
        assert!(result.is_err());
        let page = log
            .replay(
                true,
                &ReplayRequest {
                    stream: StreamKey::new("t1", "chat-1"),
                    after_sequence: 0,
                    limit: 10,
                },
                100,
            )
            .unwrap_or_else(|e| panic!("{e}"));
        assert!(page.events.is_empty());
    }

    #[test]
    fn idempotency_and_stream_sequences_are_gap_free() {
        let log = OutboxLog::new();
        let first = log
            .append("t1", "s1", "chat.delta", 1, json!({"n": 1}), 10, None, None, Some("k".into()))
            .unwrap_or_else(|e| panic!("{e}"));
        let duplicate = log
            .append("t1", "s1", "chat.delta", 1, json!({"n": 1}), 11, None, None, Some("k".into()))
            .unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(first.sequence, 1);
        assert_eq!(duplicate.event_id, first.event_id);
        let second = log
            .append("t1", "s1", "chat.done", 1, json!({"n": 2}), 12, None, None, None)
            .unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(second.sequence, 2);
        let other_tenant = log
            .append("t2", "s1", "chat.done", 1, json!({"n": 1}), 13, None, None, None)
            .unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(other_tenant.sequence, 1);
    }

    #[test]
    fn relay_crash_before_and_after_ack_delivers_once() {
        let log = OutboxLog::new();
        for n in 1..=3 {
            log.append("t1", "s1", "chat.delta", 1, json!({"n": n}), n as i64, None, None, None)
                .unwrap_or_else(|e| panic!("{e}"));
        }
        let first = log.claim_batch("relay-1", 10, 100, 50);
        assert_eq!(first.len(), 3);
        // crash before acknowledge: lease expires and another relay recovers
        let recovered = log.claim_batch("relay-2", 10, 200, 50);
        assert_eq!(recovered.len(), 3);
        assert!(log.acknowledge(&recovered[0].event_id));
        // crash after publish before ack is harmless: retry still sees only unacked
        let retry = log.claim_batch("relay-2", 10, 300, 50);
        assert_eq!(retry.len(), 2);
    }

    #[test]
    fn unauthorized_replay_discloses_nothing_and_expired_cursor_asks_snapshot() {
        let log = OutboxLog::new();
        log.append("t1", "s1", "chat.done", 1, json!({}), 1, None, None, None)
            .unwrap_or_else(|e| panic!("{e}"));
        let request = ReplayRequest {
            stream: StreamKey::new("t1", "s1"),
            after_sequence: 0,
            limit: 10,
        };
        assert_eq!(log.replay(false, &request, 100), Err(ReplayError::Forbidden));
        log.set_retention_floor("t1", "s1", 50);
        assert_eq!(
            log.replay(true, &request, 100),
            Err(ReplayError::CursorExpired { oldest_available: 50 })
        );
    }
