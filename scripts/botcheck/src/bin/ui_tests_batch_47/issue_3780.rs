//! Port of `botui/ui/suite/tests/issue_3780_sheet_export_identity_offline.js` (#3780).
//!
//! The original test drives `12_export.js` with deferred export responses and
//! the shipped `SheetDefaults.bindSheet` binding helpers. This port models the
//! same workbook binding generation, click-time filename capture, stale-reply
//! discard and save-notice rules, then pins the source contracts.

#[cfg(test)]
mod tests {
    use crate::batch::common::read_repo;
    use regex::Regex;
    use std::collections::BTreeMap;

    const FORMATS: [(&str, &str, &str); 7] = [
        ("csv", "csv", "csv"),
        ("xlsx", "xlsx", "xlsx"),
        ("markdown", "markdown", "md"),
        ("ods", "ods", "ods"),
        ("pdf", "pdf", "pdf"),
        ("html", "html", "html"),
        ("json", "json", "json"),
    ];

    #[derive(Clone, Debug, PartialEq, Eq)]
    struct Sheet {
        id: String,
        name: String,
    }

    impl Sheet {
        fn new(id: &str, name: &str) -> Self {
            Self { id: id.to_string(), name: name.to_string() }
        }
    }

    fn sheet_a() -> Sheet {
        Sheet::new("a-id", "Budget_A")
    }

    fn sheet_b() -> Sheet {
        Sheet::new("b-id", "Budget_B")
    }

    #[derive(Clone)]
    struct Instance {
        window_id: String,
        sheet_id: String,
        loaded_sheet: Option<Sheet>,
        bind_epoch: u32,
    }

    #[derive(Clone)]
    struct ExportJob {
        id: String,
        format: String,
        filename: String,
        window_id: String,
        generation: u32,
    }

    #[derive(Clone)]
    struct ExportRequest {
        job: ExportJob,
        settled: bool,
    }

    #[derive(Clone)]
    struct Notice {
        filename: String,
        app: String,
    }

    #[derive(Clone)]
    struct Shown {
        success: bool,
        message: String,
    }

    enum Response {
        Ok { marker: String },
        Empty,
        Failure { error: String },
    }

    fn ok_response(marker: &str) -> Response {
        Response::Ok { marker: marker.to_string() }
    }

    fn empty_response() -> Response {
        Response::Empty
    }

    fn failure_response() -> Response {
        Response::Failure { error: "A could not be exported".to_string() }
    }

    fn is_real_sheet_id(id: &str) -> bool {
        let value = id.trim();
        !value.is_empty() && value != "current" && value != "loading"
    }

    fn is_exportable_id(id: &str) -> bool {
        let value = id.trim();
        !value.is_empty() && value != "current" && value != "loading" && value != "new"
    }

    fn bound_sheet_id(inst: &Instance) -> String {
        inst.loaded_sheet
            .as_ref()
            .map(|sheet| sheet.id.clone())
            .unwrap_or_else(|| inst.sheet_id.clone())
            .trim()
            .to_string()
    }

    fn slug(value: &str) -> String {
        let source = if value.is_empty() { "sheet" } else { value };
        let non_word = Regex::new(r"[^\w\-]+").expect("valid regex");
        let collapsed = non_word.replace_all(source, "_").to_string();
        let under = Regex::new(r"_+").expect("valid regex");
        let collapsed = under.replace_all(&collapsed, "_").to_string();
        let trimmed = collapsed.trim_matches('_').to_string();
        if trimmed.is_empty() {
            "sheet".to_string()
        } else {
            trimmed
        }
    }

    struct SheetApp {
        instances: BTreeMap<String, Instance>,
        active_window: Option<String>,
        names: BTreeMap<String, String>,
        loaded_sheet: Option<Sheet>,
        initial_id: Option<String>,
        requests: Vec<ExportRequest>,
        anchors: Vec<String>,
        markers: Vec<String>,
        notices: Vec<Notice>,
        shown: Vec<Shown>,
        perf: Vec<(String, String, String)>,
        toast: String,
    }

    impl SheetApp {
        fn boot() -> Self {
            let a = sheet_a();
            let mut app = Self {
                instances: BTreeMap::new(),
                active_window: Some("sheet-1".to_string()),
                names: BTreeMap::new(),
                loaded_sheet: None,
                initial_id: None,
                requests: Vec::new(),
                anchors: Vec::new(),
                markers: Vec::new(),
                notices: Vec::new(),
                shown: Vec::new(),
                perf: Vec::new(),
                toast: String::new(),
            };
            app.names.insert("sheet-1".to_string(), a.name.clone());
            app.instances.insert(
                "sheet-1".to_string(),
                Instance {
                    window_id: "sheet-1".to_string(),
                    sheet_id: a.id.clone(),
                    loaded_sheet: Some(a.clone()),
                    bind_epoch: 0,
                },
            );
            app.bind_sheet("sheet-1", &a.id, Some(a));
            app
        }

        fn mirror_binding_globals(&mut self, win_id: &str) {
            if self.active_window.as_deref() != Some(win_id) {
                return;
            }
            if let Some(inst) = self.instances.get(win_id) {
                self.loaded_sheet = inst.loaded_sheet.clone();
                self.initial_id = Some(inst.sheet_id.clone());
            }
        }

        fn bind_sheet(&mut self, win_id: &str, sheet_id: &str, loaded: Option<Sheet>) -> bool {
            let Some(inst_snapshot) = self.instances.get(win_id).cloned() else {
                return false;
            };
            let next_id = sheet_id.trim().to_string();
            let current_id = bound_sheet_id(&inst_snapshot);
            if !is_real_sheet_id(&next_id) && is_real_sheet_id(&current_id) {
                return false;
            }
            if let Some(inst) = self.instances.get_mut(win_id) {
                inst.sheet_id = next_id.clone();
                if loaded.is_some() {
                    inst.loaded_sheet = loaded;
                }
                if is_real_sheet_id(&next_id) {
                    inst.bind_epoch += 1;
                }
            }
            self.mirror_binding_globals(win_id);
            true
        }

        fn activate(&mut self, win_id: &str) {
            self.active_window = Some(win_id.to_string());
            self.mirror_binding_globals(win_id);
        }

        fn active_instance(&self) -> Option<Instance> {
            let win_id = self.active_window.as_ref()?;
            self.instances.get(win_id).cloned()
        }

        fn current_sheet_id(&self, inst: Option<&Instance>) -> String {
            if let Some(inst) = inst {
                if let Some(sheet) = &inst.loaded_sheet {
                    if !sheet.id.is_empty() {
                        return sheet.id.clone();
                    }
                }
                if !inst.sheet_id.is_empty() {
                    return inst.sheet_id.clone();
                }
            }
            if let Some(sheet) = &self.loaded_sheet {
                if !sheet.id.is_empty() {
                    return sheet.id.clone();
                }
            }
            if let Some(id) = &self.initial_id {
                if !id.is_empty() {
                    return id.clone();
                }
            }
            "current".to_string()
        }

        fn current_name(&self, inst: Option<&Instance>) -> String {
            if let Some(inst) = inst {
                if let Some(name) = self.names.get(&inst.window_id) {
                    if !name.trim().is_empty() {
                        return name.trim().to_string();
                    }
                }
                if let Some(sheet) = &inst.loaded_sheet {
                    if !sheet.name.is_empty() {
                        return sheet.name.clone();
                    }
                }
            }
            "sheet".to_string()
        }

        fn start(&mut self, method: &str) {
            let Some(entry) = FORMATS.iter().copied().find(|entry| entry.0 == method) else {
                return;
            };
            let (_, format, ext) = entry;
            let inst = self.active_instance();
            let id = self.current_sheet_id(inst.as_ref());
            if !is_exportable_id(&id) {
                self.toast = "Save or open a sheet before exporting".to_string();
                return;
            }
            let filename = format!("{}.{}", slug(&self.current_name(inst.as_ref())), ext);
            let job = ExportJob {
                id,
                format: format.to_string(),
                filename,
                window_id: inst.as_ref().map(|item| item.window_id.clone()).unwrap_or_default(),
                generation: inst.as_ref().map(|item| item.bind_epoch).unwrap_or(0),
            };
            self.requests.push(ExportRequest { job, settled: false });
        }

        fn last_request(&self) -> &ExportRequest {
            self.requests.last().expect("no export request issued")
        }

        fn job_still_bound(&self, job: &ExportJob) -> bool {
            let inst = self.active_instance();
            let live_id = self.current_sheet_id(inst.as_ref());
            if live_id.is_empty() || live_id != job.id {
                return false;
            }
            if job.window_id.is_empty() {
                return true;
            }
            let Some(inst) = inst else { return false };
            if inst.window_id != job.window_id {
                return false;
            }
            inst.bind_epoch == job.generation
        }

        fn resolve(&mut self, response: Response, id: Option<&str>) {
            let position = self
                .requests
                .iter()
                .position(|request| {
                    !request.settled && id.map_or(true, |wanted| request.job.id == wanted)
                })
                .expect("no pending export request");
            self.requests[position].settled = true;
            let job = self.requests[position].job.clone();
            match response {
                Response::Ok { marker } => {
                    self.anchors.push(job.filename.clone());
                    self.markers.push(marker);
                    self.perf.push(("sheet".to_string(), "export".to_string(), job.format.clone()));
                    if !self.job_still_bound(&job) {
                        self.toast = format!("Exported {}", job.filename);
                        return;
                    }
                    self.notices.push(Notice {
                        filename: job.filename.clone(),
                        app: "sheet".to_string(),
                    });
                }
                Response::Empty => {
                    if !self.job_still_bound(&job) {
                        return;
                    }
                    self.toast = "Export returned an empty file".to_string();
                }
                Response::Failure { error } => {
                    if !self.job_still_bound(&job) {
                        return;
                    }
                    self.toast = error.clone();
                    self.shown.push(Shown { success: false, message: error });
                }
            }
        }

        fn switch_to_b(&mut self) {
            let b = sheet_b();
            self.names.insert("sheet-1".to_string(), b.name.clone());
            assert!(self.bind_sheet("sheet-1", &b.id, Some(b.clone())));
            assert_eq!(self.loaded_sheet.as_ref().map(|sheet| sheet.id.as_str()), Some(b.id.as_str()));
        }

        fn window_for(&mut self, win_id: &str, sheet: Sheet) {
            self.names.insert(win_id.to_string(), sheet.name.clone());
            self.instances.insert(
                win_id.to_string(),
                Instance {
                    window_id: win_id.to_string(),
                    sheet_id: sheet.id.clone(),
                    loaded_sheet: Some(sheet.clone()),
                    bind_epoch: 0,
                },
            );
            self.bind_sheet(win_id, &sheet.id, Some(sheet));
        }

        fn download_names(&self) -> Vec<String> {
            self.anchors.clone()
        }

        fn labels_for(&self, ext: &str) -> Vec<String> {
            let a = format!("Budget_A.{ext}");
            let b = format!("Budget_B.{ext}");
            self.anchors
                .iter()
                .filter(|name| *name == &a || *name == &b)
                .cloned()
                .collect()
        }
    }

    #[test]
    fn start_a_switch_b_resolve_a_keeps_a_identity() {
        let mut app = SheetApp::boot();
        app.start("xlsx");
        assert_eq!(app.last_request().job.id, "a-id");
        app.switch_to_b();
        app.resolve(ok_response("marker-A"), None);
        assert_eq!(app.download_names(), vec!["Budget_A.xlsx".to_string()]);
        assert!(!app.download_names().contains(&"Budget_B.xlsx".to_string()));
        assert_eq!(app.markers, vec!["marker-A".to_string()]);
        assert!(app.notices.is_empty());
        assert!(app.shown.is_empty());
        assert!(app.toast.contains("Budget_A.xlsx"));
        assert!(!app.toast.contains("Budget_B"));
        let inst = app.instances.get("sheet-1").expect("instance");
        assert_eq!(inst.loaded_sheet.as_ref().map(|s| s.id.as_str()), Some("b-id"));
        assert_eq!(app.initial_id.as_deref(), Some("b-id"));
    }

    #[test]
    fn normal_live_export_downloads_and_notices_a() {
        let mut app = SheetApp::boot();
        app.start("xlsx");
        app.resolve(ok_response("marker-A"), None);
        assert_eq!(app.download_names()[0], "Budget_A.xlsx");
        assert_eq!(app.notices.len(), 1);
        assert_eq!(app.notices[0].filename, "Budget_A.xlsx");
        assert_eq!(app.notices[0].app, "sheet");
        assert_eq!(app.perf.len(), 1);
        assert_eq!(app.perf[0].2, "xlsx");
    }

    #[test]
    fn all_seven_formats_keep_extension_and_click_time_name() {
        let mut app = SheetApp::boot();
        for (method, format, ext) in FORMATS {
            app.start(method);
            let request = app.last_request();
            assert_eq!(request.job.id, "a-id");
            assert_eq!(request.job.format, format);
            app.resolve(ok_response(&format!("marker-{format}")), None);
            let expected = format!("Budget_A.{ext}");
            let matches = app.labels_for(ext);
            assert_eq!(matches, vec![expected.clone()]);
            let notice = app.notices.last().expect("notice");
            assert_eq!(notice.filename, expected);
            let expected_marker = format!("marker-{format}");
            assert_eq!(app.markers.last().map(String::as_str), Some(expected_marker.as_str()));
        }
        assert_eq!(app.download_names().len(), 7);
        assert!(!app.download_names().contains(&"Budget_B.csv".to_string()));
    }

    #[test]
    fn rename_during_request_keeps_click_time_name() {
        let mut app = SheetApp::boot();
        app.start("csv");
        app.names.insert("sheet-1".to_string(), "Budget_A_renamed".to_string());
        let inst = app.instances.get("sheet-1").expect("instance");
        assert_eq!(inst.loaded_sheet.as_ref().map(|s| s.id.as_str()), Some("a-id"));
        app.resolve(ok_response("marker-A"), None);
        assert_eq!(app.download_names()[0], "Budget_A.csv");
        assert_eq!(app.notices[0].filename, "Budget_A.csv");
    }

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
}
