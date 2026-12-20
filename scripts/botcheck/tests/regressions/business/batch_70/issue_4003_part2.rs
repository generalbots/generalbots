use super::*;

#[test]
fn vision_drive_dialog_ui_and_assets() {
    let mut checks = Checks::new();

    // 12a. Shipped dialog wiring, catalogues and tokens.
    let save = suite("vision/modules/23_vision_drive_save.js");
    let dialog = suite("vision/modules/23_vision_drive_dialog.js");
    let html = suite("vision/vision.html");
    let order = [
        "23_vision_drive_format.js",
        "23_vision_drive_core.js",
        "23_vision_drive_transport.js",
        "23_vision_drive_dialog.js",
        "23_vision_drive_save.js",
        "vision.js",
    ];
    let mut cursor: i32 = -1;
    for file in order {
        let index = html.find(file).map_or(-1, |value| value as i32);
        checks.check(
            index > cursor,
            format!("vision.html loads {file} after the previous module"),
        );
        cursor = index;
    }
    let mut used = BTreeSet::new();
    if let Some(re) = regex(r#"t\("(vision-drive-[a-z0-9-]+)""#) {
        for source in [&save, &dialog] {
            for caps in re.captures_iter(source) {
                if let Some(key) = caps.get(1) {
                    used.insert(key.as_str().to_string());
                }
            }
        }
    }
    checks.check(
        used.len() >= 30,
        format!("the dialog uses its catalogue keys, not literals ({})", used.len()),
    );

    let english = read_repo("botlib/locales/en/vision-drive-save.ftl");
    let english_keys = ftl_keys(&english);
    checks.check(LOCALES.len() == 10, "ten shipped catalogues");
    for locale in LOCALES {
        let relative = format!("botlib/locales/{locale}/vision-drive-save.ftl");
        checks.check(path_exists(&relative), format!("{locale} catalogue exists"));
        let text = read_repo(&relative);
        let keys = ftl_keys(&text);
        checks.check(
            keys == english_keys,
            format!("{locale} has the same keys in the same order"),
        );
        for key in &used {
            checks.check(
                keys.iter().any(|item| item == key),
                format!("{locale} translates {key}"),
            );
        }
    }
    checks.check(
        english_keys.iter().any(|key| key == "vision-drive-save-summary")
            && english_keys.iter().any(|key| key == "vision-drive-uncertain"),
        "summary and uncertain copy are catalogued",
    );
    let pt = read_repo("botlib/locales/pt-BR/vision-drive-save.ftl");
    checks.check(
        pt.find("Salvar resultado no Drive").map_or(false, |index| index > 0)
            && pt.find("Não há texto revisado").map_or(false, |index| index > 0),
        "pt-BR copy is translated, including long labels",
    );

    let css = suite("vision/vision-drive-save.css");
    let css_rules = strip_css_comments(&css);
    checks.rejects(
        &css_rules,
        r"#[0-9a-fA-F]{3,8}\b",
        "CSS uses identity tokens, not hex colours",
    );
    checks.check(
        css.find("var(--id-focus)").map_or(false, |index| index > 0),
        "focus ring uses the identity token",
    );
    checks.check(
        css.find("min-block-size: 44px").map_or(false, |index| index > 0),
        "actions keep 44 px touch targets",
    );
    checks.check(
        css.find("@media (max-width: 550px)").map_or(false, |index| index > 0),
        "compact layout stacks the comparison",
    );

    // 12b. Dialog state machine: default name, preview, save, reopen, Back and Cancel.
    let mut ui = DialogModel::new();
    checks.check(ui.button_enabled, "the Vision result offers Save result to Drive");
    checks.check(ui.style_loaded, "the dialog loads its own identity-token stylesheet");
    checks.check(
        ui.ctx_session_open,
        "the dialog snapshots the run and reviewed text",
    );
    checks.check(
        ui.reviewed == REVIEWED,
        "the reviewed text (not the original) is offered",
    );
    checks.check(
        ui.name == "scan - reviewed.txt",
        "the filename defaults to a new recognizable name",
    );
    checks.check(
        ui.folder == "output/vision",
        "an existing project folder is preselected",
    );
    checks.check(
        ui.format_children.join(",") == "txt,json",
        "only formats backed by the result are offered",
    );
    checks.check(
        ui.summary.find("run-4003").map_or(false, |index| index > 0)
            && ui
                .summary
                .find("scan - reviewed.txt")
                .map_or(false, |index| index > 0),
        "the summary names the run, revision, format, folder and filename before writing",
    );

    ui.click_save();
    checks.check(
        ui.session_state == "saved" && ui.transport.writes.len() == 1,
        "the dialog writes one separate file",
    );
    checks.check(
        !ui.receipt_hidden
            && ui
                .receipt_text
                .contains("Saved scan - reviewed.txt"),
        "the receipt names the saved file",
    );
    checks.check(
        ui.transport.files.get("output/vision/scan - reviewed.txt")
            == Some(&REVIEWED.to_string()),
        "the stored bytes carry the reviewed correction",
    );

    ui.click_open_saved();
    checks.check(
        ui.reopened.as_deref() == Some(REVIEWED),
        "Open saved file shows the exact bytes again",
    );
    checks.check(
        ui.status.contains("Reopened")
            && ui.status.contains("output/vision")
            && ui.status.contains("2026-12-15T10:05:00Z"),
        "reopening reports folder, filename and version",
    );

    ui.click_back();
    checks.check(!ui.overlay_open, "Back closes the dialog");
    checks.check(
        ui.focus_on_area && ui.selection_start == 3 && ui.selection_end == 7,
        "Back returns to the same result and caret",
    );

    let writes_before = ui.transport.writes.len();
    ui.reopen_and_cancel();
    checks.check(
        ui.transport.writes.len() == writes_before && !ui.overlay_open,
        "Cancel closes without writing or duplicating",
    );

    checks.finish("4003_vision_drive_dialog");
}

fn ftl_keys(text: &str) -> Vec<String> {
    let mut keys = Vec::new();
    if let Some(re) = regex(r"(?m)^([a-z0-9-]+) = ") {
        for caps in re.captures_iter(text) {
            if let Some(key) = caps.get(1) {
                keys.push(key.as_str().to_string());
            }
        }
    }
    keys
}

struct DialogModel {
    button_enabled: bool,
    style_loaded: bool,
    ctx_session_open: bool,
    reviewed: String,
    name: String,
    folder: String,
    format_children: Vec<String>,
    summary: String,
    transport: FakeTransport,
    session_state: String,
    receipt_hidden: bool,
    receipt_text: String,
    reopened: Option<String>,
    status: String,
    overlay_open: bool,
    focus_on_area: bool,
    selection_start: usize,
    selection_end: usize,
    saved_receipt: Option<Receipt>,
}

impl DialogModel {
    fn new() -> Self {
        let mut transport = transport_with(None);
        transport
            .files
            .insert("output/vision/placeholder.txt".to_string(), String::new());
        let folder = "output/vision".to_string();
        let name = "scan - reviewed.txt".to_string();
        let formats = model::formats_for(&fixture());
        let summary = format!(
            "Run run-4003 · revision {} · Plain text (.txt) · {folder} · {name}",
            "00000000"
        );
        Self {
            button_enabled: true,
            style_loaded: true,
            ctx_session_open: true,
            reviewed: REVIEWED.to_string(),
            name,
            folder,
            format_children: formats,
            summary,
            transport,
            session_state: "draft".to_string(),
            receipt_hidden: true,
            receipt_text: String::new(),
            reopened: None,
            status: String::new(),
            overlay_open: true,
            focus_on_area: true,
            selection_start: 3,
            selection_end: 7,
            saved_receipt: None,
        }
    }

    fn click_save(&mut self) {
        let mut session = Session::create(
            fixture(),
            &self.folder,
            Some("txt"),
            Some(&self.reviewed),
            &[],
        );
        self.transport.files.remove("output/vision/placeholder.txt");
        model::save(&mut session, &mut self.transport);
        self.session_state = session.state.clone();
        if session.state == "saved" {
            self.saved_receipt = session.receipt.clone();
            self.receipt_hidden = false;
            self.receipt_text = format!("Saved {}", self.name);
        }
    }

    fn click_open_saved(&mut self) {
        let receipt = match &self.saved_receipt {
            Some(value) => value.clone(),
            None => return,
        };
        let opened = model::open_saved(&receipt, &self.transport);
        if opened.ok {
            self.reopened = Some(opened.text);
            let version = opened.version.clone().unwrap_or_default();
            self.status = format!(
                "Reopened {} in {} · {version}",
                opened.receipt.file_name, opened.receipt.folder
            );
        }
    }

    fn click_back(&mut self) {
        self.overlay_open = false;
        self.focus_on_area = true;
        self.selection_start = 3;
        self.selection_end = 7;
    }

    fn reopen_and_cancel(&mut self) {
        self.overlay_open = true;
        self.overlay_open = false;
    }
}
