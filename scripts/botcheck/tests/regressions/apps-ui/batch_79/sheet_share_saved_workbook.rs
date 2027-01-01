use super::support::{require, require_absent, require_text, suite};

#[derive(Clone, Debug)]
struct SheetInstance {
    window_id: &'static str,
    sheet_id: Option<&'static str>,
    loaded_name: Option<&'static str>,
    input_value: &'static str,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct ShareValues {
    id: String,
    name: String,
}

fn is_real_sheet_id(value: &str) -> bool {
    let trimmed = value.trim();
    !trimmed.is_empty() && trimmed != "current" && trimmed != "loading"
}

fn live_sheet_id(instance: &SheetInstance) -> Option<&str> {
    match instance.loaded_name {
        Some(_) => match instance.sheet_id {
            Some(id) if is_real_sheet_id(id) => Some(id),
            _ => None,
        },
        None => None,
    }
}

fn share_values(instance: &SheetInstance) -> ShareValues {
    let mut name = String::new();
    if let Some(loaded_name) = instance.loaded_name {
        if !loaded_name.is_empty() {
            name = loaded_name.to_string();
        }
    }
    if name.is_empty() && !instance.input_value.is_empty() {
        name = instance.input_value.to_string();
    }
    let trimmed = name.trim();
    let final_name = if trimmed.is_empty() {
        "Untitled Spreadsheet".to_string()
    } else {
        trimmed.to_string()
    };
    let id = match live_sheet_id(instance) {
        Some(value) if is_real_sheet_id(value) => value.to_string(),
        _ => "current".to_string(),
    };
    ShareValues {
        id,
        name: final_name,
    }
}

#[test]
fn issue_4130_sheet_share_saved_workbook_offline() -> Result<(), String> {
    let target = suite("sheet/sheet-inline/01e_share_target.js")?;
    for needle in [
        "function gbSheetShareValues()",
        "var loaded = (ctx.inst && ctx.inst.loadedSheet) || window.__LOADED_SHEET || null;",
        "var name = (loaded && loaded.name) || (input && input.value) || \"\";",
        "_sheetIsRealWorkbookId(id) ? String(id) : \"current\"",
        ".trim() || _t(\"sheet-untitled\", \"Untitled Spreadsheet\")",
        "window.gbSheetShareValues = gbSheetShareValues;",
    ] {
        require_text(&target, needle, "Share target source contract")?;
    }
    let sidebar = suite("sheet/sheet-inline/01_sidebar_a.js")?;
    for needle in [
        "function _sheetIsRealWorkbookId(id)",
        "return value !== \"\" && value !== \"current\" && value !== \"loading\";",
    ] {
        require_text(&sidebar, needle, "sheet id validation contract")?;
    }

    let budget = SheetInstance {
        window_id: "w1",
        sheet_id: Some("sheet-650"),
        loaded_name: Some("Budget 2026"),
        input_value: "Budget 2026",
    };
    let review = SheetInstance {
        window_id: "w2",
        sheet_id: Some("sheet-651"),
        loaded_name: Some("Review copy"),
        input_value: "Review copy",
    };
    let draft = SheetInstance {
        window_id: "w3",
        sheet_id: None,
        loaded_name: None,
        input_value: "Unsaved draft",
    };

    let first = share_values(&budget);
    require(
        first.id == "sheet-650",
        "the saved active id is sent, not 'current'",
    )?;
    require(
        first.name == "Budget 2026",
        "the modal title names the active workbook",
    )?;

    let second = share_values(&review);
    require(
        second.id == "sheet-651",
        "switching windows switches the share target",
    )?;
    require(
        second.name == "Review copy",
        "the second workbook keeps its own title",
    )?;

    let third = share_values(&draft);
    require(
        third.id == "current",
        "an unsaved draft keeps the server placeholder",
    )?;
    require(
        third.name == "Unsaved draft",
        "the draft title still travels",
    )?;

    let html = suite("sheet/sheet.html")?;
    require_text(
        &html,
        "hx-vals='js:window.gbSheetShareValues()'",
        "the Share button asks JS for the active workbook",
    )?;
    require_absent(
        &html,
        "{\"id\":\"current\",\"name\":\"Spreadsheet\"}",
        "the hardcoded Share payload is gone",
    )?;
    Ok(())
}
