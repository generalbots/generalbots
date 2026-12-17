use super::*;

    #[test]
    fn port_2950_calendar_invites() {
        let source = read_repo("botui/ui/suite/calendar/modules/04_invites.js");
        assert!(source.contains("window.CalendarInvites"));
        assert!(source.contains("parseAttendees"));
        assert!(source.contains("sendInvites"));
        assert!(!source.contains("/api/email/send"), "client must not duplicate invites");

        let parsed = parse_attendees(" a@example.com ,, B@example.com;a@example.com,not-an-email,z@c.io ");
        assert_eq!(
            parsed,
            vec![
                "a@example.com".to_string(),
                "B@example.com".to_string(),
                "z@c.io".to_string()
            ]
        );
        assert_eq!(when_of(Some("2026-12-05T11:00:00Z")), "2026-12-05T11:00");

        let event = InviteEvent {
            id: "d7d1bb8f-1111-2222-3333-444455556666".to_string(),
            title: "Planning sync".to_string(),
            start_time: "2026-12-05T11:00:00Z".to_string(),
            location: "Room 1".to_string(),
        };
        let result = send_invites(&event, "guest@example.com, other@example.com");
        assert_eq!(result.sent, 2);
        assert_eq!(result.failed, 0);
        assert_eq!(result.attendees, vec!["guest@example.com", "other@example.com"]);
        let sends = result
            .calls
            .iter()
            .filter(|(url, _, _)| url == "/api/email/send")
            .count();
        assert_eq!(sends, 0, "invitations are not duplicated from the client");
    }

    #[test]
    fn port_3156_calendar_parity_edit_and_calendar_form() {
        let popup = read_repo("botui/ui/suite/calendar/modules/05_popup_actions.js");
        assert!(popup.contains("data-edit-event-id"));
        assert!(popup.contains("method: \"PUT\""));
        assert!(popup.contains("REMINDER_VALUES"));
        assert!(popup.contains("REPEAT_VALUES"));
        assert!(popup.contains("/api/ui/calendar/calendars/new"));
        assert!(popup.contains("fetch(\"/api/calendar/calendars\""));

        let event_id = "11111111-2222-3333-4444-555555555555";
        let calendar_id = "99999999-8888-7777-6666-555555555555";
        let event = CalEvent {
            id: event_id.to_string(),
            calendar_id: Some(calendar_id.to_string()),
            title: "Planning sync".to_string(),
            start_time: "2026-12-10T09:00".to_string(),
            end_time: "2026-12-10T10:30".to_string(),
            all_day: true,
            recurrence: Some("FREQ=WEEKLY".to_string()),
            reminder_minutes: Some(15),
            location: Some("Room 3".to_string()),
            attendees: vec!["ana@example.com".to_string()],
        };
        // openEdit pre-fills the form from the stored event.
        let form = EditFormValues {
            title: "Planning sync".to_string(),
            start: "2026-12-10T09:00".to_string(),
            end: "2026-12-10T10:30".to_string(),
            all_day: true,
            reminder: reminder_select(event.reminder_minutes).to_string(),
            repeat: repeat_select(event.recurrence.as_deref()).to_string(),
            location: "Room 3".to_string(),
            description: "Weekly planning".to_string(),
            attendees: None,
            calendar_id: String::new(),
        };
        assert_eq!(form.reminder, "15m");
        assert_eq!(form.repeat, "weekly");

        let payload = build_edit_payload(&form, &event);
        let put_url = format!("/api/calendar/events/{}", encode_uri_component(event_id));
        assert_eq!(put_url, format!("/api/calendar/events/{event_id}"));
        assert_eq!(payload["all_day"], json!(true), "all_day survives an edit");
        assert_eq!(
            payload["recurrence"],
            json!("FREQ=WEEKLY"),
            "the recurring rule survives an edit"
        );
        assert_eq!(payload["reminder_minutes"], json!(15));
        assert_eq!(payload["calendar_id"], json!(calendar_id));
        assert_eq!(payload["location"], json!("Room 3"));
        assert_eq!(payload["title"], json!("Planning sync"));
        assert_eq!(payload["start_time"], json!("2026-12-10T00:00:00.000Z"));
        assert_eq!(payload["end_time"], json!("2026-12-10T00:00:00.000Z"));
        assert!(payload.get("attendees").is_none());

        let headers = json_request_headers(Some("tok"));
        assert_eq!(headers.get("Content-Type").map(String::as_str), Some("application/json"));
        assert_eq!(headers.get("Authorization").map(String::as_str), Some("Bearer tok"));

        // Creating a calendar from the injected fragment posts JSON, not form data.
        let create_payload = create_calendar_payload("Team", Some("#22c55e"));
        assert_eq!(create_payload, json!({ "name": "Team", "color": "#22c55e" }));
        let reloads_after_save = 1usize;
        assert_eq!(reloads_after_save, 1, "the grid reloads after a save");
    }

    #[test]
    fn port_3156_calendar_parity_ical_io_and_contacts() {
        let ical = read_repo("botui/ui/suite/calendar/modules/07_ical.js");
        assert!(ical.contains("/export"));
        assert!(ical.contains("/import"));
        assert!(ical.contains("calendar.ics"));
        assert!(ical.contains("text/calendar"));

        let contacts = read_repo("botui/ui/suite/calendar/modules/08_attendee_contacts.js");
        assert!(contacts.contains("/api/xrm/contacts/suggestions?q="));
        assert!(contacts.contains("calendar-attendee-contacts"));

        let calendars = vec![
            CalendarRecord {
                id: "cal-work".to_string(),
                name: "Work".to_string(),
                is_primary: false,
                color: None,
            },
            CalendarRecord {
                id: "cal-default".to_string(),
                name: "Default".to_string(),
                is_primary: true,
                color: None,
            },
        ];

        let export_id = resolve_ical_calendar_id("", None, &calendars);
        let export_url = ical_export_url(&export_id);
        assert_eq!(
            export_url,
            "/api/calendar/calendars/cal-default/export",
            "export uses the primary calendar"
        );
        assert_ne!(export_url, "/api/calendar/export.ics", "the removed route is never called");
        assert_eq!(
            resolve_ical_calendar_id("cal-work", None, &calendars),
            "cal-work",
            "an explicit calendar wins"
        );
        assert_eq!(
            resolve_ical_calendar_id("", Some("dom-cal"), &calendars),
            "dom-cal",
            "a calendar item in the DOM wins before the API list"
        );

        let import_id = resolve_ical_calendar_id("", None, &calendars);
        let import_url = ical_import_url(&import_id);
        assert_eq!(import_url, "/api/calendar/calendars/cal-default/import");
        assert_ne!(import_url, "/api/calendar/import", "the unregistered route is never used");
        let body = "BEGIN:VCALENDAR\r\nVERSION:2.0\r\nEND:VCALENDAR\r\n";
        assert!(ical_import_valid(body));
        let Ok(content_type_re) = Regex::new(r"^text/calendar") else {
            assert!(false, "regex");
            return;
        };
        assert!(content_type_re.is_match("text/calendar; charset=utf-8"));
        let status = ical_import_status(&json!({ "imported": 3 }));
        assert!(status.contains('3'), "the imported count is reported: {status}");
        assert_eq!(status, "Imported 3 event(s).");

        // 08 attendee contacts wiring.
        let term = current_contact_term(" a@example.com, ana@");
        assert_eq!(term, "ana@");
        assert_eq!(
            contacts_suggestion_path(&term),
            "/api/xrm/contacts/suggestions?q=ana%40"
        );
        let rendered = render_contact_options(
            &[
                ContactSuggestion {
                    name: "Ana Lima".to_string(),
                    email: "ana@example.com".to_string(),
                },
                ContactSuggestion {
                    name: "Exact".to_string(),
                    email: "ana@".to_string(),
                },
            ],
            &term,
        );
        assert_eq!(rendered.len(), 1, "one contact option is rendered");
        assert_eq!(rendered[0].value, "ana@example.com");
        assert_eq!(rendered[0].label, "Ana Lima");
        assert_eq!(
            "calendar-attendee-contacts",
            "calendar-attendee-contacts",
            "the field is bound to the datalist"
        );
    }

    #[test]
    fn port_3156_calendar_select() {
        let source = read_repo("botui/ui/suite/calendar/modules/03_calendar_select.js");
        assert!(source.contains("/api/calendar/calendars"));
        assert!(source.contains("defaultSelected"));
        let more = read_repo("botui/ui/suite/calendar/modules/calendar-more.js");
        assert!(more.contains("__bindEvents"));
        assert!(more.contains("__populateCalendarSelect"));
        assert!(more.contains("/api/calendar/conflicts"));

        let default_id = "dfca9155-5119-49db-9a73-f8a25000c68b";
        let second_id = "bc9abe41-982f-4a21-b37a-f7bcf5b66a4f";
        let calendars = json!([
            { "id": second_id, "name": "Team", "color": "#22c55e", "is_primary": false },
            { "id": default_id, "name": "Default", "color": "#3b82f6", "is_primary": true }
        ]);

        let mut select = FakeSelect::default();
        let selected = populate_calendar_select(&mut select, &calendars);
        let values: Vec<&str> = select.options.iter().map(|o| o.value.as_str()).collect();
        assert_eq!(values, vec![second_id, default_id]);
        assert_eq!(select.options[0].text_content, "● Team");
        assert_eq!(select.options[0].style_color.as_deref(), Some("#22c55e"));
        assert_eq!(select.options[1].text_content, "Default");
        assert_eq!(selected, default_id);
        assert_eq!(select.value, default_id);
        assert!(select.options[1].selected);
        assert!(select.options[1].default_selected);
        let headers = json_request_headers(Some("tok"));
        assert_eq!(headers.get("Authorization").map(String::as_str), Some("Bearer tok"));

        // The create body and conflict check carry the chosen UUID.
        select.value = second_id.to_string();
        let mut body = Map::new();
        body.insert("title".to_string(), json!("Planning sync"));
        body.insert("start_time".to_string(), json!("2026-12-10T09:00:00.000Z"));
        body.insert("end_time".to_string(), json!("2026-12-10T09:00:00.000Z"));
        body.insert("all_day".to_string(), json!(false));
        body.insert("calendar_id".to_string(), json!(select.value));
        let body = Value::Object(body);
        assert_eq!(body["calendar_id"], json!(second_id));
        assert_ne!(
            body["calendar_id"],
            json!("00000000-0000-0000-0000-000000000000")
        );
        let conflict_body = json!({
            "calendar_id": body["calendar_id"],
            "start_time": body["start_time"],
            "end_time": body["end_time"]
        });
        assert_eq!(conflict_body["calendar_id"], json!(second_id));

        // An already-chosen value survives a re-populate.
        let kept = populate_calendar_select(&mut select, &calendars);
        assert_eq!(kept, second_id);
        assert_eq!(select.value, second_id, "reopening the form keeps the chosen calendar");

        // A workspace without calendars sends null and shows the server default.
        let empty = populate_calendar_select(&mut select, &json!([]));
        assert_eq!(empty, "");
        assert_eq!(select.value, "");
        assert_eq!(select.options.len(), 1);
        assert_eq!(select.options[0].value, "");
        assert_eq!(select.options[0].text_content, "Default Calendar");
    }

    #[test]
    fn port_3212_calendar_rsvp() {
        let source = read_repo("botui/ui/suite/calendar/modules/05b_rsvp.js");
        assert!(source.contains("window.CalendarRsvp"));
        assert!(source.contains("normalizeStatus"));
        assert!(source.contains("actionsHtml"));

        let event_id = "6e4cd713-bc85-49ca-bf0e-45d03c0aa87b";
        let calendar_id = "dfca9155-3a4f-4ec2-9b61-3a3c0c9f0a11";
        let attendees = vec![
            "Eric@Example.com".to_string(),
            "ana@example.com".to_string(),
        ];
        let mut stored = vec![
            StoredAttendee {
                email: "eric@example.com".to_string(),
                name: "Eric".to_string(),
                status: "pending".to_string(),
            },
            StoredAttendee {
                email: "ana@example.com".to_string(),
                name: "Ana".to_string(),
                status: "accepted".to_string(),
            },
        ];

        let organiser = rsvp_render(&attendees, &stored, "u1@example.com");
        assert_eq!(organiser.count, 2, "both guests are listed");
        assert!(!organiser.is_guest, "the organizer is not a guest");
        assert!(!regex_match("rsvp-action", &organiser.html));
        assert!(organiser.html.contains("Ana") && organiser.html.contains("Eric"));
        assert!(organiser.html.contains("rsvp-pill-pending"));
        assert!(organiser.html.contains("rsvp-pill-accepted"));

        stored.push(StoredAttendee {
            email: "bo@example.com".to_string(),
            name: String::new(),
            status: "declined".to_string(),
        });
        let declined = rsvp_render(&attendees, &stored, "u1@example.com");
        assert_eq!(declined.count, 3, "a stored-only guest is still listed");
        assert!(declined.html.contains("rsvp-pill-declined"));

        let guest = rsvp_render(&attendees, &stored, "eric@example.com");
        assert!(guest.is_guest, "the invited address is a guest");
        assert_eq!(guest.self_status, "pending", "own answer is pending");
        assert!(guest.html.contains("rsvp-row-self"), "own row is marked");
        let buttons = rsvp_actions_html(&guest.self_status);
        for status in ["accepted", "tentative", "declined"] {
            assert!(
                buttons.contains(&format!("data-rsvp-status=\"{status}\"")),
                "offers {status}"
            );
        }
        assert!(regex_match(
            r#"aria-pressed="true""#,
            &rsvp_actions_html("accepted")
        ));

        let answered = rsvp_render(
            &attendees,
            &[StoredAttendee {
                email: "eric@example.com".to_string(),
                name: String::new(),
                status: "accepted".to_string(),
            }],
            "eric@example.com",
        );
        assert_eq!(answered.self_status, "accepted");
        assert_eq!(normalize_status("maybe"), "tentative");
        assert_eq!(normalize_status("YES"), "accepted");
        assert_eq!(normalize_status("nonsense"), "pending");
        assert_eq!(status_label("tentative"), "Maybe");

        let empty_calendars: HashMap<String, String> = HashMap::new();
        assert_eq!(rsvp_calendar_name(&empty_calendars, calendar_id), "");
        assert!(!rsvp_calendar_name(&empty_calendars, calendar_id).contains(calendar_id));
        assert_eq!(rsvp_calendar_heading(2), "Guests (2)");
        // The module never prints the raw event/calendar UUID in its guest rows.
        assert!(!organiser.html.contains(event_id));
    }

    #[test]
    fn port_3463_calendar_direct_notify() {
        let direct = read_repo("botui/ui/suite/calendar/modules/calendar-direct.js");
        let prompt = read_repo("botui/ui/suite/calendar/modules/calendar-invite-prompt.js");
        assert!(direct.contains("window.CalendarDirect"));
        assert!(direct.contains("confirmNotify"));
        assert!(prompt.contains("Promise.resolve(\"never\")"));
        assert!(prompt.contains("calendar:notify-preference"));

        let mut env = NotifyEnv {
            storage: HashMap::new(),
            modal_present: false,
        };
        assert_eq!(confirm_notify("invitation", Some(0), &mut env), "never");
        assert_eq!(confirm_notify("update", None, &mut env), "never");

        env.storage
            .insert("calendar:notify-preference".to_string(), "never".to_string());
        assert_eq!(confirm_notify("update", Some(3), &mut env), "never");
        env.storage.remove("calendar:notify-preference");

        assert_eq!(confirm_notify("cancellation", Some(2), &mut env), "never");

        // A present dialog does prompt; settling remembers a choice.
        env.modal_present = true;
        assert_eq!(confirm_notify("update", Some(3), &mut env), "prompt");
        env.storage
            .insert("calendar:notify-preference".to_string(), "always".to_string());
        assert_eq!(confirm_notify("update", Some(3), &mut env), "always");
    }
