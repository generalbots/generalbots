use super::*;

    #[test]
    fn reverse_resolution_keeps_each_filename_and_bytes() {
        let mut app = SheetApp::boot();
        app.start("xlsx");
        app.switch_to_b();
        app.start("csv");
        assert_eq!(app.last_request().job.id, "b-id");
        app.resolve(ok_response("marker-B"), Some("b-id"));
        assert_eq!(app.download_names()[0], "Budget_B.csv");
        assert_eq!(app.notices[0].filename, "Budget_B.csv");
        app.resolve(ok_response("marker-A"), Some("a-id"));
        assert_eq!(app.download_names(), vec!["Budget_B.csv".to_string(), "Budget_A.xlsx".to_string()]);
        assert_eq!(app.markers, vec!["marker-B".to_string(), "marker-A".to_string()]);
        assert_eq!(app.notices.len(), 1);
        assert_eq!(app.notices[0].filename, "Budget_B.csv");
        assert!(app.toast.contains("Budget_A.xlsx"));
    }

    #[test]
    fn failures_empty_packages_and_second_window() {
        let mut app = SheetApp::boot();
        app.start("xlsx");
        app.switch_to_b();
        app.resolve(failure_response(), None);
        assert!(app.download_names().is_empty());
        assert!(app.notices.is_empty());
        assert!(app.shown.is_empty());
        assert_eq!(app.toast, "");
        assert_eq!(
            app.instances["sheet-1"].loaded_sheet.as_ref().map(|s| s.id.as_str()),
            Some("b-id")
        );

        let mut live_fail = SheetApp::boot();
        live_fail.start("pdf");
        live_fail.resolve(failure_response(), None);
        assert!(live_fail.download_names().is_empty());
        assert!(live_fail.toast.contains("A could not be exported"));
        assert_eq!(live_fail.shown.len(), 1);
        assert!(!live_fail.shown[0].success);
        assert!(live_fail.shown[0].message.contains("A could not be exported"));

        let mut empty = SheetApp::boot();
        empty.start("xlsx");
        empty.resolve(empty_response(), None);
        assert!(empty.download_names().is_empty());
        assert!(empty.toast.contains("empty"));

        let mut reopened = SheetApp::boot();
        reopened.start("xlsx");
        reopened.switch_to_b();
        reopened.names.insert("sheet-1".to_string(), "Budget_A".to_string());
        assert!(reopened.bind_sheet("sheet-1", "a-id", Some(sheet_a())));
        reopened.resolve(ok_response("marker-A"), None);
        assert_eq!(reopened.download_names()[0], "Budget_A.xlsx");
        assert!(reopened.notices.is_empty());

        let mut windows = SheetApp::boot();
        windows.start("xlsx");
        windows.window_for("sheet-2", sheet_b());
        windows.activate("sheet-2");
        windows.resolve(ok_response("marker-A"), None);
        assert_eq!(windows.download_names(), vec!["Budget_A.xlsx".to_string()]);
        assert_eq!(windows.markers, vec!["marker-A".to_string()]);
        assert!(windows.notices.is_empty() && windows.shown.is_empty());
        assert_eq!(
            windows.instances["sheet-1"].loaded_sheet.as_ref().map(|s| s.id.as_str()),
            Some("a-id")
        );
        assert_eq!(
            windows.instances["sheet-2"].loaded_sheet.as_ref().map(|s| s.id.as_str()),
            Some("b-id")
        );

        let mut late = SheetApp::boot();
        late.start("xlsx");
        late.switch_to_b();
        late.start("csv");
        late.resolve(ok_response("marker-B"), Some("b-id"));
        assert_eq!(late.notices.len(), 1);
        assert_eq!(late.notices[0].filename, "Budget_B.csv");
        let live_toast = late.toast.clone();
        late.resolve(failure_response(), Some("a-id"));
        assert_eq!(late.download_names().len(), 1);
        assert_eq!(late.notices.len(), 1);
        assert_eq!(late.notices[0].filename, "Budget_B.csv");
        assert!(late.shown.is_empty());
        assert_eq!(late.toast, live_toast);
    }

    #[test]
    fn switch_mid_flight_keeps_a_name_and_bytes_for_all_formats() {
        for (method, format, ext) in FORMATS {
            let mut app = SheetApp::boot();
            app.start(method);
            let request = app.last_request();
            assert_eq!(request.job.id, "a-id");
            assert_eq!(request.job.format, format);
            app.switch_to_b();
            app.resolve(ok_response(&format!("marker-{format}")), None);
            let expected = format!("Budget_A.{ext}");
            assert_eq!(app.download_names(), vec![expected.clone()]);
            assert_eq!(app.markers[0], format!("marker-{format}"));
            assert!(app.notices.is_empty());
            assert!(app.toast.contains(&expected));
            assert!(!app.toast.contains("Budget_B"));
            assert_eq!(
                app.instances["sheet-1"].loaded_sheet.as_ref().map(|s| s.id.as_str()),
                Some("b-id")
            );
            assert_eq!(app.initial_id.as_deref(), Some("b-id"));
        }
    }

    #[test]
    fn export_source_and_binding_contracts() {
        let export = read_repo("botui/ui/suite/sheet/js/modules-sheet-advanced/12_export.js");
        for needle in [
            "function exportJob(format, ext)",
            "filename: slug(currentName(inst)) + \".\" + ext,",
            "generation: inst ? Number(inst.bindEpoch || 0) : -1,",
            "function jobStillBound(job)",
            "if (!liveId || liveId !== job.id) return false;",
            "if (!inst || String(inst.windowId || \"\") !== job.windowId) return false;",
            "return Number(inst.bindEpoch || 0) === job.generation;",
            "download(blob, job.filename);",
            "if (!jobStillBound(job)) {",
            "showToast(exportedLabel(job.filename), true);",
            "window.GBOfficeSaveNotice.fromHeaders(exportHeaders, { filename: job.filename, app: \"sheet\" });",
            "if (!jobStillBound(job)) return;",
            "Export returned an empty file",
            "window.GBOfficeSaveNotice.show({ success: false, message: msg }, { kind: \"export\", app: \"sheet\" });",
        ] {
            assert!(export.contains(needle), "missing export contract: {needle}");
        }
        let constants = read_repo("botui/ui/suite/sheet/js/constants/01_constants.js");
        for needle in [
            "function boundSheetId(inst)",
            "function mirrorBindingGlobals(inst)",
            "function bindSheet(inst, sheetId, loadedSheet)",
            "inst.bindEpoch = (inst.bindEpoch || 0) + 1;",
            "window.__LOADED_SHEET = inst.loadedSheet || null;",
            "window.__SHEET_INITIAL_ID = inst.sheetId || null;",
            "function setActiveSheetInstance(winIdOrEl)",
            "D.bindSheet = bindSheet;",
        ] {
            assert!(constants.contains(needle), "missing binding contract: {needle}");
        }
    }
