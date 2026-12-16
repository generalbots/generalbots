use super::support::{path_exists, read_repo, regex, strip_css_comments, suite, Checks, LOCALES};
use super::vision_drive_model as model;
use model::{FakeTransport, Record, Receipt, SaveError, Session};
use std::collections::BTreeSet;

const SOURCE: &str = "Fatura nº 0001\r\nLinha um: café — AB1O\r\nTotal: 12,50 € ✅\r\n";
const REVIEWED: &str = "Fatura nº 0001\nLinha um: café — AB10\nTotal: 12,50 € ✅\n";

fn fixture() -> Record {
    let mut record = Record::fixture();
    record.text = SOURCE.to_string();
    record
}

fn transport_with(seed: Option<(&str, &str)>) -> FakeTransport {
    let mut transport = FakeTransport::default();
    if let Some((path, content)) = seed {
        transport.files.insert(path.to_string(), content.to_string());
    }
    transport
}

fn save_twice_ok(session: &mut Session, transport: &mut FakeTransport) {
    model::save(session, transport);
}

#[test]
fn vision_drive_format_and_session_matrix() {
    let mut checks = Checks::new();
    let hash_before = model::checksum(SOURCE.as_bytes());

    // 1. Exact bytes and provenance.
    let text_out = model::serialize(&fixture(), "output", Some("txt"), Some(REVIEWED), &[], None);
    checks.check(text_out.ok, "txt export serialized");
    checks.check(
        text_out.bytes == REVIEWED.as_bytes(),
        "txt bytes are exactly the reviewed UTF-8 text",
    );
    checks.check(
        text_out.text == REVIEWED,
        "no BOM, no trailing newline added",
    );
    checks.check(!text_out.text.contains('\r'), "line endings normalized to \\n");
    checks.check(
        text_out.text.find("café").map_or(false, |index| index > 0)
            && text_out.text.find("✅").map_or(false, |index| index > 0),
        "accents and non-Latin-1 characters preserved",
    );
    checks.check(
        text_out.text.contains("AB10") && !text_out.text.contains("AB1O"),
        "reviewed correction is what gets exported",
    );
    checks.check(
        !text_out.text.contains(&"a".repeat(64)) && !text_out.text.contains("run-4003"),
        "plain text keeps the source and technical record out",
    );
    checks.check(
        model::checksum(SOURCE.as_bytes()) == hash_before,
        "source text/hash stays unchanged",
    );
    checks.check(
        text_out.revision == text_out.checksum,
        "txt revision names the bytes",
    );

    // 2. JSON keeps both sides; markdown only when the engine returned it.
    let json_out = model::serialize(&fixture(), "output", Some("json"), Some(REVIEWED), &[], None);
    let parsed: serde_json::Value = match serde_json::from_str(&json_out.text) {
        Ok(value) => value,
        Err(_) => serde_json::Value::Null,
    };
    checks.check(
        parsed.pointer("/run/id").and_then(|v| v.as_str()) == Some("run-4003")
            && parsed.get("revision").and_then(|v| v.as_str()) == Some(json_out.revision.as_str()),
        "JSON names the run and the edit revision",
    );
    checks.check(
        parsed
            .pointer("/source/sha256")
            .and_then(|v| v.as_str())
            == Some("a".repeat(64).as_str()),
        "JSON keeps the source hash",
    );
    let original_json = parsed
        .pointer("/result/original_text")
        .and_then(|v| v.as_str())
        .map_or("", str::as_ref);
    let reviewed_json = parsed
        .pointer("/result/reviewed_text")
        .and_then(|v| v.as_str())
        .map_or("", str::as_ref);
    checks.check(
        original_json.contains("AB1O") && reviewed_json.contains("AB10"),
        "JSON keeps original and reviewed text",
    );
    checks.check(
        parsed.pointer("/result/original_checksum") != parsed.pointer("/result/reviewed_checksum"),
        "original and reviewed exports differ",
    );
    checks.check(json_out.text.ends_with('\n'), "JSON ends with one newline");
    checks.check(
        !model::formats_for(&fixture()).iter().any(|item| item == "md"),
        "Markdown is not offered without a Markdown result",
    );
    let mut with_md_record = fixture();
    with_md_record.markdown = "# Receipt\n\nAB10\n".to_string();
    let with_md_formats = model::formats_for(&with_md_record);
    let md_index = with_md_formats.iter().position(|item| item == "md");
    checks.check(
        md_index.map_or(false, |index| index > 0),
        "Markdown offered when the result backs it",
    );
    let md_out = model::serialize(
        &with_md_record,
        "",
        Some("md"),
        Some(REVIEWED),
        &[],
        None,
    );
    checks.check(
        md_out.text == "# Receipt\n\nAB10\n",
        "Markdown export is the returned Markdown",
    );
    let mut empty_record = fixture();
    empty_record.text.clear();
    empty_record.sha256.clear();
    let empty = model::serialize(&empty_record, "", Some("txt"), None, &[], None);
    checks.check(
        !empty.ok && matches!(empty.error.as_str(), "empty_text" | "unsupported_format"),
        "empty result refuses a text file",
    );
    checks.check(
        model::formats_for(&empty_record).join(",") == "json",
        "empty result still offers the truthful JSON record",
    );

    // 3. Names: new name by default, counter on collision.
    let record = fixture();
    checks.check(
        model::unique_file_name(&record, "txt", &[], None) == "scan - reviewed.txt",
        "default is a new recognizable name, never the source name",
    );
    checks.check(
        model::unique_file_name(
            &record,
            "txt",
            &["SCAN - REVIEWED.TXT".to_string()],
            None
        ) == "scan - reviewed (2).txt",
        "name collision is case-insensitive and adds a counter",
    );
    checks.check(
        model::unique_file_name(
            &record,
            "txt",
            &[
                "scan - reviewed.txt".to_string(),
                "scan - reviewed (2).txt".to_string(),
            ],
            None,
        ) == "scan - reviewed (3).txt",
        "two collisions keep counting",
    );
    checks.check(
        model::with_extension("scan - reviewed.txt", "json") == "scan - reviewed.json",
        "format change swaps the extension",
    );
    checks.check(
        model::join_path("project/b", "scan - reviewed.txt") == "project/b/scan - reviewed.txt",
        "destination and filename join into the Drive path",
    );

    // 4. Happy path.
    let mut transport = transport_with(None);
    let mut session = Session::create(
        fixture(),
        "project/b",
        Some("txt"),
        Some(REVIEWED),
        &[],
    );
    model::save(&mut session, &mut transport);
    checks.check(session.state == "saved", "first save succeeds");
    checks.check(transport.writes.len() == 1, "exactly one write");
    checks.check(
        transport.files.get("project/b/scan - reviewed.txt") == Some(&REVIEWED.to_string()),
        "the stored file is the reviewed result",
    );
    let receipt = session.receipt.clone();
    checks.check(
        receipt
            .as_ref()
            .map_or(false, |value| value.folder == "project/b" && value.file_name == "scan - reviewed.txt"),
        "receipt names folder and filename",
    );

    // 5. Cancel never writes.
    let mut transport = transport_with(None);
    let mut session = Session::create(
        fixture(),
        "project/b",
        Some("txt"),
        Some(REVIEWED),
        &[],
    );
    checks.check(session.cancel(), "Cancel is allowed before the write");
    model::save(&mut session, &mut transport);
    checks.check(
        session.state == "cancelled" && transport.writes.is_empty(),
        "cancelled session never writes",
    );

    // 6. Denied folder and insufficient space retain the review.
    let mut transport = transport_with(None);
    transport.fail_next = Some(SaveError {
        status: 403,
        message: "HTTP 403".to_string(),
        ambiguous: false,
    });
    let mut session = Session::create(fixture(), "locked", Some("txt"), Some(REVIEWED), &[]);
    model::save(&mut session, &mut transport);
    checks.check(
        session.state == "failed" && !session.uncertain,
        "denied folder is a definite failure",
    );
    checks.check(
        session.review_text.contains("AB10"),
        "corrections retained after denial",
    );
    checks.check(
        session.receipt.is_none() && transport.writes.is_empty(),
        "no receipt, no write",
    );

    let mut transport = transport_with(None);
    transport.fail_next = Some(SaveError {
        status: 507,
        message: "HTTP 507".to_string(),
        ambiguous: false,
    });
    let mut session = Session::create(fixture(), "full", Some("txt"), Some(REVIEWED), &[]);
    model::save(&mut session, &mut transport);
    checks.check(session.state == "failed", "insufficient space is a definite failure");
    model::save(&mut session, &mut transport);
    checks.check(
        session.state == "saved" && transport.writes.len() == 1,
        "retry after space is freed writes once",
    );

    // 7. Collision on the first write: rename, never overwrite.
    let mut transport = transport_with(Some(("project/b/scan - reviewed.txt", "someone else")));
    let mut session = Session::create(
        fixture(),
        "project/b",
        Some("txt"),
        Some(REVIEWED),
        &[],
    );
    model::save(&mut session, &mut transport);
    checks.check(
        session.state == "saved" && session.recovery == "renamed",
        "collision renames",
    );
    checks.check(
        transport.files.get("project/b/scan - reviewed.txt")
            == Some(&"someone else".to_string()),
        "the existing file is untouched",
    );
    checks.check(
        transport.files.get("project/b/scan - reviewed (2).txt")
            == Some(&REVIEWED.to_string()),
        "the reviewed copy lands beside it",
    );

    // 8. Lost acknowledgement: resolve, then adopt.
    let mut transport = transport_with(None);
    transport.lose_ack = true;
    let mut session = Session::create(
        fixture(),
        "project/b",
        Some("txt"),
        Some(REVIEWED),
        &[],
    );
    model::save(&mut session, &mut transport);
    checks.check(
        session.state == "uncertain" && session.uncertain,
        "lost acknowledgement leaves the session uncertain",
    );
    checks.check(transport.writes.len() == 1, "the bytes may already be on the server");
    model::save(&mut session, &mut transport);
    checks.check(
        session.state == "saved"
            && session
                .receipt
                .as_ref()
                .map_or(false, |value| value.recovered),
        "retry reads the folder and adopts the earlier write",
    );
    checks.check(
        transport.writes.len() == 1,
        "retry does not post the bytes twice",
    );
    checks.check(transport.files.len() == 1, "retry creates no duplicate file");

    // 9. Lost acknowledgement with foreign bytes at that name.
    let mut transport = transport_with(None);
    transport.lose_ack = true;
    let mut session = Session::create(
        fixture(),
        "project/b",
        Some("txt"),
        Some(REVIEWED),
        &[],
    );
    model::save(&mut session, &mut transport);
    transport
        .files
        .insert("project/b/scan - reviewed.txt".to_string(), "foreign edit".to_string());
    save_twice_ok(&mut session, &mut transport);
    checks.check(
        session.state == "saved" && transport.writes.len() == 2,
        "uncertain write with different bytes writes a new copy",
    );
    checks.check(
        transport.files.get("project/b/scan - reviewed.txt")
            == Some(&"foreign edit".to_string()),
        "the foreign bytes stay untouched",
    );
    checks.check(
        transport.files.get("project/b/scan - reviewed (2).txt")
            == Some(&REVIEWED.to_string()),
        "the reviewed copy uses the next free name",
    );

    // 10. Reopen by the returned identity.
    let mut transport = transport_with(None);
    let mut session = Session::create(
        fixture(),
        "project/b",
        Some("txt"),
        Some(REVIEWED),
        &[],
    );
    model::save(&mut session, &mut transport);
    let receipt = match session.receipt.clone() {
        Some(value) => value,
        None => Receipt {
            id: String::new(),
            bucket: String::new(),
            path: String::new(),
            folder: String::new(),
            file_name: String::new(),
            version: None,
            checksum: String::new(),
            recovered: false,
        },
    };
    let opened = model::open_saved(&receipt, &transport);
    checks.check(opened.ok, "saved file reopens by id/path");
    checks.check(
        opened.text == REVIEWED,
        "reopened bytes are exactly the reviewed output",
    );
    checks.check(
        opened.receipt.folder == "project/b"
            && opened.receipt.file_name == "scan - reviewed.txt",
        "reopen verifies folder and filename",
    );
    checks.check(
        opened.version.as_deref() == Some("2026-12-15T10:05:00Z"),
        "reopen reports the stored version",
    );
    transport.files.insert(
        "project/b/scan - reviewed.txt".to_string(),
        format!("{REVIEWED}tampered"),
    );
    let changed = model::open_saved(&receipt, &transport);
    checks.check(
        !changed.ok && changed.error == "changed",
        "changed bytes are reported, not shown as success",
    );

    // 11. Helpers.
    let emoji = "aé✅";
    let hex = model::utf8_hex(emoji.as_bytes());
    checks.check(
        hex == "61c3a9e29c85",
        "UTF-8 encoder handles accents and emoji",
    );
    let encoded = model::bytes_to_base64(emoji.as_bytes());
    checks.check(
        model::base64_decode(&encoded) == emoji.as_bytes(),
        "base64 round-trip keeps every byte",
    );
    checks.check(
        model::folder_of("project/b/scan.txt") == "project/b"
            && model::file_name_of("project/b/scan.txt") == "scan.txt",
        "path helpers split folder and file",
    );
    checks.finish("4003_vision_drive_format");
}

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
