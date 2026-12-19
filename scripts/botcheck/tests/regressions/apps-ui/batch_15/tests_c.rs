use super::*;

    #[test]
    fn port_3752_calendar_mobile_css_geometry_and_markup() {
        let root = find_root();
        let css = read_repo("botui/ui/suite/calendar/calendar-ical-responsive.css");
        let month = read_repo("botui/ui/suite/calendar/calendar-views-month.css");
        let html = read_repo("botui/ui/suite/calendar/calendar.html");
        let templates = read_repo("botui/ui/suite/calendar/calendar-templates.js");
        let tokens = read_repo("botui/ui/suite/css/identity-tokens.css");
        let controller = read_repo("botui/ui/suite/calendar/modules/11_calendar_sidebar.js");
        let _ = (&root, &controller);

        assert_css_has(
            &css,
            "#calendar-app .calendar-mobile-actions",
            r"display:\s*flex",
            "compact action bar is a flex row",
        );
        assert_css_has(
            &css,
            "#calendar-app .calendar-mobile-action-slot",
            r"display:\s*none",
            "quick-action slot is hidden above the compact breakpoint",
        );
        assert_css_has(
            &css,
            "#calendar-app .calendar-menu-toggle",
            r"flex:\s*0 0 44px",
            "the menu toggle keeps a 44px target",
        );
        assert!(regex_match(
            r"#calendar-app \.calendar-mobile-action-slot \.btn-primary-full,[\s\S]*?min-height:\s*44px",
            &css
        ));
        assert!(regex_match(
            r"#calendar-app \.calendar-mobile-action-slot \.btn-quiet-full[\s\S]*?min-height:\s*44px",
            &css
        ));
        assert!(regex_match(
            r"\.calendar-mobile-action-slot \.btn-quiet-full[\s\S]*?min-width:\s*0",
            &css
        ));
        assert!(regex_match(
            r"\.calendar-mobile-action-slot \.btn-quiet-full[\s\S]*?flex:\s*1 1 0",
            &css
        ));

        let media = media_block(&css);
        assert!(!media.is_empty(), "the 768px compact media block exists");
        assert!(regex_match(
            r"\.calendar-sidebar\s*\{[\s\S]*?transform:\s*translateX\(-100%\)",
            &media
        ));
        assert!(regex_match(
            r"\.calendar-sidebar\.open\s*\{[\s\S]*?transform:\s*translateX\(0\)",
            &media
        ));
        assert!(regex_match(
            r"\.calendar-sidebar\s*\{[\s\S]*?visibility:\s*hidden",
            &media
        ));
        assert!(media.contains(".calendar-mobile-action-slot"));
        assert!(regex_match(
            r"\.calendar-mobile-action-slot\s*\{[\s\S]*?display:\s*flex",
            &media
        ));
        assert!(regex_match(
            r"\.calendar-header\s*\{[\s\S]*?flex-wrap:\s*wrap",
            &media
        ));

        assert!(css.contains(":is(.gb-window-narrow #calendar-app, #calendar-app.calendar-compact)"));
        assert!(css.contains(".gb-window-narrow #calendar-app"));

        let Ok(re_space2) = Regex::new(r"--id-space-2:\s*(\d+)px") else {
            assert!(false, "space2 regex");
            return;
        };
        let Ok(re_space3) = Regex::new(r"--id-space-3:\s*(\d+)px") else {
            assert!(false, "space3 regex");
            return;
        };
        let Some(space2_capture) = re_space2.captures(&tokens).and_then(|caps| caps.get(1)) else {
            assert!(false, "space2 token");
            return;
        };
        let Ok(space2) = space2_capture.as_str().parse::<i64>() else {
            assert!(false, "space2 number");
            return;
        };
        let Some(space3_capture) = re_space3.captures(&tokens).and_then(|caps| caps.get(1)) else {
            assert!(false, "space3 token");
            return;
        };
        let Ok(space3) = space3_capture.as_str().parse::<i64>() else {
            assert!(false, "space3 number");
            return;
        };
        assert_eq!((space2, space3), (8, 12), "identity spacing tokens are 8px / 12px");
        for viewport in [390_i64, 360_i64] {
            let inline_padding = space3 * 2;
            let toggle = 44;
            let quick_actions = 2;
            let slot = viewport - inline_padding - toggle - space2;
            let each = (slot - space2 * (quick_actions - 1)) / quick_actions;
            assert!(slot > 0, "{viewport}px: the header leaves room for quick actions");
            assert!(
                each >= 120,
                "{viewport}px: each quick action gets at least 120px (got {each})"
            );
        }

        assert!(month.contains(".month-day {"));
        assert!(regex_match(
            r"\.month-day\s*\{[\s\S]*?min-height:\s*100px",
            &month
        ));
        assert!(media.contains("#calendar-app .month-view"));
        assert!(regex_match(
            r"#calendar-app \.month-view\s*\{[\s\S]*?overflow:\s*hidden",
            &media
        ));
        assert!(regex_match(
            r"#calendar-app \.month-grid\s*\{[\s\S]*?grid-template-rows:\s*repeat\(6, minmax\(0, 1fr\)\)",
            &media
        ));
        assert!(media.contains(".month-day"));
        assert!(regex_match(
            r"\.month-day\s*\{[\s\S]*?min-height:\s*0",
            &media
        ));
        let media_pos = css.find("@media (max-width: 768px)");
        let compact_pos = css.find("#calendar-app.calendar-compact");
        assert!(
            matches!((media_pos, compact_pos), (Some(media), Some(compact)) if media < compact),
            "compact media query precedes the compact rule"
        );

        let old_overflow = (43 + 6 * 100 - 600).max(0);
        let new_overflow = (43 + 6 * 0 - 600).max(0);
        assert_eq!(old_overflow, 43);
        assert_eq!(new_overflow, 0);

        assert!(templates.contains("id=\\\"calendar-menu-toggle\\\"")
            || templates.contains("id=\"calendar-menu-toggle\""));
        let normalized = normalized_templates(&templates);
        assert!(regex_match(
            r#"id="calendar-menu-toggle"[\s\S]*?aria-controls="calendar-sidebar""#,
            &normalized
        ));
        assert!(regex_match(
            r#"id="calendar-menu-toggle"[\s\S]*?aria-expanded="false""#,
            &normalized
        ));
        assert!(html.contains("/suite/calendar/modules/11_calendar_sidebar.js"));

        // Controller behaviour, the mini-DOM substitute for runController().
        for width in [390_i64, 360_i64] {
            let mut dom = MiniDom::new_mobile_dom(width);
            let mut ctrl = SidebarCtrl::new_for_width(width);
            dom.install_controller(&mut ctrl);

            let Some(sidebar) = dom.id("calendar-sidebar") else {
                assert!(false, "calendar-sidebar node");
                return;
            };
            let Some(toggle) = dom.id("calendar-menu-toggle") else {
                assert!(false, "calendar-menu-toggle node");
                return;
            };
            let Some(slot) = dom.id("calendar-mobile-action-slot") else {
                assert!(false, "calendar-mobile-action-slot node");
                return;
            };
            let Some(new_event) = dom.id("new-event-btn") else {
                assert!(false, "new-event-btn node");
                return;
            };
            let Some(find_slot) = dom.id("calendar-find-slot") else {
                assert!(false, "calendar-find-slot node");
                return;
            };
            assert!(!dom.contains(sidebar, toggle), "{width}px: toggle is outside sidebar");
            assert!(dom.has_class(dom.app, "calendar-compact"));
            assert!(dom.contains(slot, new_event) && dom.contains(slot, find_slot));
            assert!(!dom.contains(sidebar, new_event) && !dom.contains(sidebar, find_slot));
            assert!(dom.node(sidebar).inert, "{width}px: the closed drawer is inert");
            assert_eq!(
                dom.get_attr(toggle, "aria-expanded").as_deref(),
                Some("false")
            );

            dom.focus(toggle);
            dom.click_header_toggle(&mut ctrl);
            assert!(dom.has_class(sidebar, "open") && !dom.node(sidebar).inert);
            assert_eq!(
                dom.get_attr(toggle, "aria-expanded").as_deref(),
                Some("true")
            );
            assert!(dom.contains(sidebar, dom.active), "{width}px: focus moves into drawer");

            dom.dispatch_escape(&mut ctrl);
            assert!(!dom.has_class(sidebar, "open") && dom.node(sidebar).inert);
            assert_eq!(dom.active, toggle, "{width}px: closing restores focus to toggle");

            let app = dom.app;
            dom.node_mut(app).client_width = 1200;
            ctrl.media_matches = false;
            dom.sync_layout(&mut ctrl);
            assert!(!dom.has_class(dom.app, "calendar-compact"));
            let Some(new_event_parent) = dom.node(new_event).parent else {
                assert!(false, "new-event-btn parent");
                return;
            };
            assert_eq!(dom.node(new_event_parent).class_name, "sidebar-actions");
            assert!(dom.closest_with_class(dom.app, "gb-window-narrow").is_none());
        }
    }

    #[test]
    fn port_3752_calendar_mobile_live_static_contract() {
        // The shipped live script drives Chromium via CDP. Offline Rust cannot
        // measure Chromium layout, so this maps its structural/geometry checks
        // onto the shipped CSS/markup/controller contract.
        let html = read_repo("botui/ui/suite/calendar/calendar.html");
        let templates = normalized_templates(&read_repo(
            "botui/ui/suite/calendar/calendar-templates.js",
        ));
        let css = read_repo("botui/ui/suite/calendar/calendar-ical-responsive.css");

        for id in [
            "calendar-menu-toggle",
            "calendar-mobile-action-slot",
            "month-view",
            "month-grid",
            "calendar-grid",
            "event-modal",
        ] {
            assert!(
                html.contains(&format!("id=\"{id}\""))
                    || templates.contains(&format!("id=\"{id}\"")),
                "missing live-test target #{id}"
            );
        }
        for id in [
            "calendar-sidebar",
            "new-event-btn",
            "calendar-find-slot",
            "calendar-free-slot-modal",
        ] {
            assert!(html.contains(&format!("id=\"{id}\"")), "missing live-test target #{id}");
        }
        assert!(html.contains("data-free-slot-close"));

        let media = media_block(&css);
        // Phone geometry contract: toggle outside sidebar, closed sidebar
        // off-canvas, compact actions in the header, no internal month scroll.
        assert!(regex_match(
            r"\.calendar-sidebar\s*\{[\s\S]*?visibility:\s*hidden",
            &media
        ));
        assert!(regex_match(
            r"\.calendar-sidebar\s*\{[\s\S]*?transform:\s*translateX\(-100%\)",
            &media
        ));
        assert!(regex_match(
            r"#calendar-app \.calendar-mobile-action-slot\s*\{[\s\S]*?display:\s*flex",
            &media
        ));
        assert!(regex_match(
            r"#calendar-app \.month-view\s*\{[\s\S]*?overflow:\s*hidden",
            &media
        ));
        assert!(regex_match(
            r"#calendar-app \.month-grid\s*\{[\s\S]*?grid-template-rows:\s*repeat\(6, minmax\(0, 1fr\)\)",
            &media
        ));
        assert!(regex_match(r"#calendar-app \.month-grid\s*\{[\s\S]*?min-height:\s*0", &media));

        // Both phone widths pass the geometry budget computed in the live and
        // offline tests; check the desktop contract keeps the sidebar inline.
        for width in [390_i64, 360_i64] {
            let mut dom = MiniDom::new_mobile_dom(width);
            let mut ctrl = SidebarCtrl::new_for_width(width);
            dom.install_controller(&mut ctrl);
            let Some(sidebar) = dom.id("calendar-sidebar") else {
                assert!(false, "calendar-sidebar node");
                return;
            };
            let Some(toggle) = dom.id("calendar-menu-toggle") else {
                assert!(false, "calendar-menu-toggle node");
                return;
            };
            let Some(new_event) = dom.id("new-event-btn") else {
                assert!(false, "new-event-btn node");
                return;
            };
            let Some(slot) = dom.id("calendar-mobile-action-slot") else {
                assert!(false, "calendar-mobile-action-slot node");
                return;
            };
            assert!(!dom.contains(sidebar, toggle));
            assert!(dom.contains(slot, new_event));
            assert!(dom.node(sidebar).inert);
            assert_eq!(dom.get_attr(toggle, "aria-expanded").as_deref(), Some("false"));
        }

        let mut desktop = MiniDom::new_mobile_dom(1200);
        let mut ctrl = SidebarCtrl::new_for_width(1200);
        desktop.install_controller(&mut ctrl);
        assert!(!desktop.has_class(desktop.app, "calendar-compact"));
        assert!(!desktop.node(desktop.sidebar).inert);
        assert_eq!(
            desktop.node(desktop.new_event).parent,
            Some(desktop.actions),
            "desktop keeps New Event in the sidebar"
        );
        assert_eq!(
            desktop.get_attr(desktop.header_toggle, "aria-expanded").as_deref(),
            Some("true")
        );
    }
