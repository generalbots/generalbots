use super::*;

    #[test]
    fn port_3510_calendar_conflicts() {
        let source = read_repo("botui/ui/suite/calendar/modules/09_conflict_preview.js");
        assert!(source.contains("window.CalendarConflicts"));
        assert!(source.contains("findLocal"));
        assert!(source.contains("overlaps"));

        let events = vec![
            CalEvent {
                id: "a".to_string(),
                calendar_id: None,
                title: "Standup".to_string(),
                start_time: "2026-12-16T09:00:00".to_string(),
                end_time: "2026-12-16T10:00:00".to_string(),
                all_day: false,
                recurrence: None,
                reminder_minutes: None,
                location: None,
                attendees: Vec::new(),
            },
            CalEvent {
                id: "b".to_string(),
                calendar_id: None,
                title: "Review".to_string(),
                start_time: "2026-12-16T10:00:00".to_string(),
                end_time: "2026-12-16T11:00:00".to_string(),
                all_day: false,
                recurrence: None,
                reminder_minutes: None,
                location: None,
                attendees: Vec::new(),
            },
            CalEvent {
                id: "c".to_string(),
                calendar_id: None,
                title: "Far".to_string(),
                start_time: "2026-12-16T14:00:00".to_string(),
                end_time: "2026-12-16T15:00:00".to_string(),
                all_day: false,
                recurrence: None,
                reminder_minutes: None,
                location: None,
                attendees: Vec::new(),
            },
            CalEvent {
                id: "d".to_string(),
                calendar_id: None,
                title: "Offsite".to_string(),
                start_time: "2026-12-17T00:00:00.000Z".to_string(),
                end_time: "2026-12-17T00:00:00.000Z".to_string(),
                all_day: true,
                recurrence: None,
                reminder_minutes: None,
                location: None,
                attendees: Vec::new(),
            },
        ];

        let ids = |rows: Vec<&CalEvent>| -> String {
            rows.iter()
                .map(|event| event.id.as_str())
                .collect::<Vec<_>>()
                .join(",")
        };
        let hit = find_local(
            &events,
            "2026-12-16T09:30:00",
            "2026-12-16T10:30:00",
            None,
        );
        assert_eq!(ids(hit), "a,b", "both touching events are previewed");

        let moved = find_local(
            &events,
            "2026-12-16T09:30:00",
            "2026-12-16T10:30:00",
            Some("a"),
        );
        assert_eq!(ids(moved), "b", "the event being moved never conflicts with itself");

        assert_eq!(
            find_local(
                &events,
                "2026-12-16T11:00:00",
                "2026-12-16T12:00:00",
                None
            )
            .len(),
            0,
            "back-to-back events are not a conflict"
        );
        assert!(!overlaps(
            "2026-12-16T11:00:00",
            "2026-12-16T12:00:00",
            &events[1]
        ));
        assert!(!overlaps(
            "2026-12-16T09:00:00",
            "2026-12-16T09:00:00",
            &events[0]
        ));

        let all_day = find_local(
            &events[3..4],
            "2026-12-17T08:00:00",
            "2026-12-17T09:00:00",
            None,
        );
        assert_eq!(all_day.len(), 1, "an all-day event blocks that civil day");
        assert_eq!(
            find_local(
                &events[3..4],
                "2026-12-18T08:00:00",
                "2026-12-18T09:00:00",
                None
            )
            .len(),
            0,
            "an all-day event does not block the next day"
        );
    }

    #[test]
    fn port_3510_calendar_free_slots() {
        let source = read_repo("botui/ui/suite/calendar/modules/09_free_slots.js");
        assert!(source.contains("window.CalendarFreeSlots"));
        assert!(source.contains("buildRequest"));
        assert!(source.contains("visibleRange"));
        assert!(source.contains("minutesFromInput"));

        let Some(range_start) = parse_iso("2026-12-13T00:00:00Z") else {
            assert!(false, "valid range start ISO date");
            return;
        };
        let Some(range_end) = parse_iso("2026-12-20T00:00:00Z") else {
            assert!(false, "valid range end ISO date");
            return;
        };
        let request = build_free_slot_request(
            range_start,
            range_end,
            &FreeSlotValues {
                duration: Some(0.0),
                day_start: Some(1500.0),
                day_end: Some(-5.0),
                calendar_ids: vec!["one".to_string(), "two".to_string()],
                buffer: Some(99999.0),
            },
        );
        assert_eq!(request.duration_minutes, 1);
        assert_eq!(request.day_start_minute, 1439);
        assert_eq!(request.day_end_minute, 1440);
        assert_eq!(request.buffer_minutes, 1440);
        assert_eq!(request.calendar_ids.join(","), "one,two");
        assert_eq!(request.window_start, "2026-12-13T00:00:00.000Z");
        assert_eq!(request.timezone_offset_minutes, 0);
        assert_eq!(request.max_slots, 20);

        let wide = build_free_slot_request(
            range_start,
            range_end,
            &FreeSlotValues {
                duration: Some(9000.0),
                day_start: Some(540.0),
                day_end: Some(1080.0),
                calendar_ids: Vec::new(),
                buffer: None,
            },
        );
        assert_eq!(wide.duration_minutes, 1440);
        assert_eq!(wide.calendar_ids.len(), 0);
        assert_eq!(wide.buffer_minutes, 0);
        assert_eq!(wide.day_end_minute, 1080);

        assert_eq!(minutes_from_input("09:30"), Some(570));
        assert_eq!(minutes_from_input("18:00"), Some(1080));
        assert_eq!(minutes_from_input("nope"), None);
        assert_eq!(minutes_from_input("24:00"), Some(1440));
        assert_eq!(minutes_from_input("24:01"), None);

        let selected = js_date_ms(2026, 11, 16, 0, 0, 0, 0);
        let (week_start, week_end) = visible_range(
            "week",
            selected,
            selected,
            Some(js_date_ms(2026, 11, 13, 0, 0, 0, 0)),
        );
        assert_eq!(civil_parts(week_start).day, 13);
        assert_eq!(civil_parts(week_end).day, 20);

        let (day_start, day_end) = visible_range("day", selected, selected, None);
        assert_eq!(civil_parts(day_start).hour, 0);
        assert_eq!(civil_parts(day_end).day, 17);

        let (month_start, month_end) = visible_range("month", selected, selected, None);
        let ms = civil_parts(month_start);
        let me = civil_parts(month_end);
        assert_eq!(ms.month - 1, 11);
        assert_eq!(ms.day, 1);
        assert_eq!(me.month - 1, 0);
        assert_eq!(me.year, 2027);

        let label = format_slot("2026-12-16T09:00:00Z", "2026-12-16T10:00:00Z");
        assert!(label.contains('–'), "a slot is rendered as a time range: {label}");
    }
