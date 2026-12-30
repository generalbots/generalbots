use super::*;

    #[test]
    fn scope_parses_canonical_and_alias_values() {
        assert_eq!(parse_recurrence_scope(None), Ok(RecurrenceScope::Series));
        assert_eq!(
            parse_recurrence_scope(Some(" all ")),
            Ok(RecurrenceScope::Series)
        );
        assert_eq!(
            parse_recurrence_scope(Some("instance")),
            Ok(RecurrenceScope::Instance)
        );
        assert_eq!(
            parse_recurrence_scope(Some("single")),
            Ok(RecurrenceScope::Instance)
        );
        assert!(parse_recurrence_scope(Some("forever")).is_err());
    }

    #[test]
    fn timezone_validation_accepts_iana_and_utc_but_refuses_unsafe_values() {
        assert_eq!(validate_timezone(None), Ok(None));
        assert_eq!(validate_timezone(Some("  ")), Ok(None));
        assert_eq!(
            validate_timezone(Some(" America/New_York ")),
            Ok(Some("America/New_York".to_string()))
        );
        assert_eq!(
            validate_timezone(Some("Etc/GMT+3")),
            Ok(Some("Etc/GMT+3".to_string()))
        );
        assert_eq!(
            validate_timezone(Some("UTC+05:30")),
            Ok(Some("UTC+05:30".to_string()))
        );
        assert!(validate_timezone(Some("Bad Zone")).is_err());
        assert!(validate_timezone(Some("../etc")).is_err());
        assert!(validate_timezone(Some(&"a".repeat(101))).is_err());
    }

    fn record(recurrence: Option<&str>) -> CalendarEventRecord {
        let now = Utc::now();
        CalendarEventRecord {
            id: Uuid::nil(),
            org_id: Uuid::nil(),
            bot_id: Uuid::nil(),
            branch_id: Uuid::nil(),
            calendar_id: Uuid::nil(),
            owner_id: Uuid::nil(),
            title: "Series".to_string(),
            description: None,
            location: None,
            start_time: now,
            end_time: now + Duration::hours(1),
            all_day: false,
            recurrence_rule: recurrence.map(str::to_string),
            recurrence_id: None,
            color: None,
            status: "confirmed".to_string(),
            visibility: "default".to_string(),
            busy_status: "busy".to_string(),
            reminders: serde_json::json!([]),
            attendees: serde_json::json!([]),
            conference_data: None,
            metadata: serde_json::json!({}),
            created_at: now,
            updated_at: now,
            timezone: Some("UTC".to_string()),
            recurrence_original_start: None,
        }
    }

    #[test]
    fn recurrence_detection_uses_rule_or_parent_link() {
        assert!(is_recurring(&record(Some("FREQ=WEEKLY"))));
        assert!(!is_recurring(&record(None)));
        let mut child = record(None);
        child.recurrence_id = Some(Uuid::new_v4());
        assert!(is_recurring(&child));
    }
