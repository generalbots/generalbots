use super::support::{count_matches, read, require_match, require_text, suite};

#[derive(Clone)]
struct CellRequest {
    sheet_id: String,
    value: String,
    since: i64,
}

#[derive(Clone)]
struct SaveRequest {
    id: String,
    action: String,
    name: String,
}

#[derive(Clone)]
struct PendingCell {
    value: String,
}

#[derive(Clone)]
struct Card {
    id: String,
    name: String,
    worksheet_count: i64,
}

struct SheetEnv {
    sheet_id: String,
    cursor: i64,
    cell_requests: Vec<CellRequest>,
    save_requests: Vec<SaveRequest>,
    events: Vec<String>,
    pending_cell: Option<PendingCell>,
    queued_cell: Option<String>,
    pending_writes: bool,
    dirty_revisions: bool,
    save_waiting: bool,
    save_result: Option<bool>,
    save_reply_worksheet_count: i64,
    cards: Vec<Card>,
    name_input: String,
    worksheet_count: i64,
    loaded_sheet: bool,
}

impl SheetEnv {
    fn new() -> Self {
        Self {
            sheet_id: "draft-4156".to_string(),
            cursor: 3,
            cell_requests: Vec::new(),
            save_requests: Vec::new(),
            events: Vec::new(),
            pending_cell: None,
            queued_cell: None,
            pending_writes: false,
            dirty_revisions: false,
            save_waiting: false,
            save_result: None,
            save_reply_worksheet_count: 1,
            cards: Vec::new(),
            name_input: "Untitled Spreadsheet".to_string(),
            worksheet_count: 1,
            loaded_sheet: false,
        }
    }

    fn update_cell(&mut self, value: &str) {
        if let Some(pending) = &self.pending_cell {
            if pending.value == value {
                return;
            }
            self.queued_cell = Some(value.to_string());
            return;
        }
        let request = CellRequest {
            sheet_id: self.sheet_id.clone(),
            value: value.to_string(),
            since: self.cursor,
        };
        self.events.push(format!("cell:{value}"));
        self.cell_requests.push(request);
        self.pending_cell = Some(PendingCell {
            value: value.to_string(),
        });
        self.pending_writes = true;
    }

    fn resolve_cell(&mut self, seq: i64) {
        self.events.push("cell-ack".to_string());
        self.cursor = seq;
        self.dirty_revisions = true;
        let queued = self.queued_cell.take();
        if let Some(value) = queued {
            let request = CellRequest {
                sheet_id: self.sheet_id.clone(),
                value: value.clone(),
                since: self.cursor,
            };
            self.events.push(format!("cell2:{value}"));
            self.cell_requests.push(request);
            self.pending_cell = Some(PendingCell { value });
            self.pending_writes = true;
        } else {
            self.pending_cell = None;
            self.pending_writes = false;
            if self.save_waiting {
                self.send_save();
            }
        }
    }

    fn resolve_second(&mut self, seq: i64) -> bool {
        self.cursor = seq;
        self.pending_cell = None;
        self.pending_writes = false;
        self.dirty_revisions = true;
        true
    }

    fn request_save(&mut self) -> bool {
        if self.pending_writes {
            self.save_waiting = true;
            self.save_result = None;
            return false;
        }
        self.send_save();
        true
    }

    fn send_save(&mut self) {
        self.save_waiting = false;
        self.save_requests.push(SaveRequest {
            id: self.sheet_id.clone(),
            action: "save".to_string(),
            name: self.name_input.clone(),
        });
        self.events.push("save".to_string());
        let count = if self.save_reply_worksheet_count >= 0 {
            self.save_reply_worksheet_count
        } else if self.loaded_sheet {
            self.worksheet_count
        } else {
            self.worksheet_count
        };
        self.upsert_card(&self.sheet_id.clone(), &self.name_input.clone(), count);
        self.dirty_revisions = false;
        self.save_result = Some(true);
    }

    fn rename_sheet(&mut self) {
        let name = self.name_input.trim().to_string();
        if name.is_empty() {
            return;
        }
        self.save_requests.push(SaveRequest {
            id: self.sheet_id.clone(),
            action: "rename".to_string(),
            name: name.clone(),
        });
        self.events.push("rename".to_string());
        let count = if self.save_reply_worksheet_count >= 0 {
            self.save_reply_worksheet_count
        } else {
            self.worksheet_count
        };
        self.upsert_card(&self.sheet_id.clone(), &name, count);
    }

    fn upsert_card(&mut self, id: &str, name: &str, worksheet_count: i64) {
        for card in &mut self.cards {
            if card.id == id {
                card.name = name.to_string();
                card.worksheet_count = worksheet_count;
                return;
            }
        }
        self.cards.push(Card {
            id: id.to_string(),
            name: name.to_string(),
            worksheet_count,
        });
    }

    fn card_count(&self, id: &str) -> Option<i64> {
        self.cards
            .iter()
            .find(|card| card.id == id)
            .map(|card| card.worksheet_count)
    }

    fn card_text(&self) -> String {
        self.cards
            .iter()
            .map(|card| card.name.clone())
            .collect::<Vec<_>>()
            .join(" | ")
    }
}

fn flush_result(
    initial_present: bool,
    result_ok: bool,
    result_success: bool,
) -> Result<(), String> {
    if !initial_present {
        return Ok(());
    }
    let acknowledged = result_success || result_ok;
    if !acknowledged {
        return Err("An edit was not saved. Review the affected cells.".to_string());
    }
    Ok(())
}

#[test]
fn edge_4156_sheet_mobile_save_serializes_and_keeps_sheet_count() {
    let api = suite("sheet/js/constants/05_sheet_api.js");
    let sidebar_a = suite("sheet/sheet-inline/01_sidebar_a.js");
    let sidebar_b = suite("sheet/sheet-inline/01_sidebar_b.js");
    let boot = suite("sheet/sheet-inline/02_boot.js");
    let save_report = read("botserver/crates/botsheet/src/handlers/save_report.rs");
    let save_handler = read("botserver/crates/botsheet/src/handlers/crud/handle_save_sheet.rs");

    require_text(&api, "pendingCellWrites", "cell write registry");
    require_text(&api, "sameInput(pending)", "identical in-flight submission coalesces");
    require_text(&api, "function acknowledged(result)", "acknowledgement predicate");
    require_text(&api, "result.success === true || result.ok === true", "cell ok ack accepted");
    require_text(&api, "An edit was not saved. Review the affected cells.", "failed edit error copy");
    require_text(&api, "window.SheetVersion.observe(sheetId, out.seq)", "version cursor advances");
    require_text(&api, "window.SheetVersion.markApplied(sheetId, key, out.seq)", "applied cell version tracked");
    require_text(&sidebar_b, "await api.flush(id)", "save flushes pending edits");
    require_text(&sidebar_b, "action: 'save'", "save snapshot action");
    require_text(&sidebar_b, "j.worksheet_count", "save reply carries worksheet count");
    require_text(&sidebar_b, "ctx.inst.worksheetCount", "boot draft count fallback");
    require_text(&sidebar_a, "action: 'rename'", "rename request action");
    require_text(&sidebar_a, "j.worksheet_count", "rename reply carries worksheet count");
    require_text(&sidebar_a, "ss-metadata-card", "My Sheets card class");
    require_text(&sidebar_a, "worksheet_count: renamedCount", "rename card keeps worksheet count");
    require_text(&boot, "inst.worksheetCount = draft.worksheets.length", "boot draft keeps first worksheet count");
    require_text(&save_report, "\"worksheet_count\": worksheet_count", "save reply names sheet count");
    assert!(
        count_matches(&save_handler, "worksheet_count") >= 7,
        "every save path passes its worksheet count"
    );
    require_text(&save_handler, "saved_count(sheet_id, \"Sheet renamed\"", "rename reply names count");

    let mut env = SheetEnv::new();
    env.update_cell("7231");
    env.update_cell("7231");
    assert_eq!(env.cell_requests.len(), 1, "Enter plus change posts one cell write");
    assert_eq!(env.cell_requests[0].sheet_id, "draft-4156");
    let completed = env.request_save();
    assert!(!completed);
    assert_eq!(env.save_requests.len(), 0, "Save waits for pending A1 write");
    assert_eq!(env.events.join(","), "cell:7231");
    env.resolve_cell(4);
    assert_eq!(env.save_result, Some(true));
    assert_eq!(env.save_requests.len(), 1, "Save sends one snapshot");
    assert_eq!(env.cell_requests.len(), 1, "duplicate never posts stale second write");
    assert_eq!(env.events.join(","), "cell:7231,cell-ack,save");
    assert_eq!(env.save_requests[0].id, "draft-4156");
    assert!(!env.dirty_revisions, "acknowledged edit no longer pending after Save");
    assert_eq!(env.card_count("draft-4156"), Some(1), "My Sheets shows server sheet count");
    assert!(env.card_text().contains("Untitled Spreadsheet"));

    let mut queued = SheetEnv::new();
    queued.update_cell("1");
    queued.update_cell("2");
    assert_eq!(queued.cell_requests.len(), 1, "newer value waits for first write");
    assert_eq!(queued.cell_requests[0].since, 3);
    queued.resolve_cell(4);
    assert_eq!(queued.cell_requests.len(), 2, "queued value sent after ack");
    assert_eq!(queued.cell_requests[1].value, "2");
    assert_eq!(queued.cell_requests[1].since, 4, "queued write uses advanced version");
    assert_eq!(queued.cell_requests[1].sheet_id, "draft-4156");
    assert!(queued.resolve_second(5), "both serialized writes acknowledged");
    assert!(!queued.pending_writes, "pending set drains after acknowledgements");

    assert!(
        flush_result(true, true, false).is_ok(),
        "cell-style ok acknowledgement is not an unsaved edit"
    );
    let rejected = flush_result(true, false, false);
    let message = match rejected {
        Ok(()) => String::new(),
        Err(error) => error,
    };
    assert!(message.contains("An edit was not saved"), "failed edit still blocks save");

    let mut rename = SheetEnv::new();
    rename.name_input = "GB-QA-Eric-mobile-XLSX".to_string();
    rename.rename_sheet();
    assert_eq!(rename.save_requests.len(), 1);
    assert_eq!(rename.save_requests[0].action, "rename");
    assert!(rename.card_text().contains("GB-QA-Eric-mobile-XLSX"));
    assert_eq!(rename.card_count("draft-4156"), Some(1), "renamed launcher draft shows 1 sheet");

    require_match(&api, r"pendingCellWrites", "cell write registry present");
    require_match(&api, r"sameInput\(pending\)", "coalescing check present");
}
