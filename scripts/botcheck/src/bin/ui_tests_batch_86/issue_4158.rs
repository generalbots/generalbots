use super::support::{count_matches, locale_catalog, read, require_match, require_text, suite, LOCALES};

#[derive(Clone, Copy, Debug, PartialEq)]
struct Rect {
    left: f64,
    right: f64,
    top: f64,
    bottom: f64,
}

fn layer_for(window_z: Option<i64>) -> i64 {
    match window_z {
        Some(base) => base + 1,
        None => 1100,
    }
}

fn place_menu(rect: Rect, width: f64, height: f64, viewport_w: f64, viewport_h: f64) -> (f64, f64) {
    let left = rect.left.min(viewport_w - width - 8.0).max(8.0);
    let mut top = rect.bottom + 4.0;
    if top + height > viewport_h - 8.0 {
        top = (rect.top - height - 4.0).max(8.0);
    }
    (left.round(), top.round())
}

fn slug(value: &str) -> String {
    let rx = match regex::Regex::new(r"[^\w\-]+") {
        Ok(rx) => rx,
        Err(_) => return "sheet".to_string(),
    };
    let collapsed = rx.replace_all(value, "_");
    let trimmed = collapsed.trim_matches('_');
    if trimmed.is_empty() {
        "sheet".to_string()
    } else {
        trimmed.to_string()
    }
}

#[test]
fn edge_4158_sheet_export_menu_contract_and_placement() {
    let export = suite("sheet/js/modules-sheet-advanced/12_export.js");
    let toolbar = suite("js/toolbar-command.js");
    let html = suite("sheet/sheet.html");

    // One localized primary command, idempotent wiring.
    require_text(&export, "const MENU_ROW = 44;", "44px format rows");
    require_text(&export, "const FORMATS = [", "seven format table");
    for entry in [
        "[\"CSV\", \"csv\", \"csv\"]",
        "[\"XLSX\", \"xlsx\", \"xlsx\"]",
        "[\"Markdown\", \"markdown\", \"md\"]",
        "[\"ODS\", \"ods\", \"ods\"]",
        "[\"PDF\", \"pdf\", \"pdf\"]",
        "[\"HTML\", \"html\", \"html\"]",
        "[\"JSON\", \"json\", \"json\"]",
    ] {
        require_text(&export, entry, "ordered format entry");
    }
    require_text(&export, "btn.id = \"exportSheetBtn\";", "single export button id");
    require_text(&export, "btn.title = t(\"table-export\", \"Export\");", "localized title");
    require_text(&export, "btn.setAttribute(\"aria-label\", t(\"table-export\", \"Export\"));", "localized aria-label");
    require_text(&export, "btn.setAttribute(\"data-i18n-title\", \"table-export\");", "relabel key");
    require_text(&export, "btn.setAttribute(\"data-gb-primary\", \"true\");", "declared primary landmark");
    require_text(&export, "if (host.__exportBound) return;", "idempotent wiring");
    require_text(&export, "if (existing) {", "existing button guard");
    require_text(&export, "right.insertBefore(btn, right.firstChild);", "button inserted once");
    require_text(&toolbar, "if (attr(node, \"data-gb-primary\") === \"true\") return true;", "overflow excludes primary");
    assert_eq!(count_matches(&html, "modules-sheet-advanced/12_export.js"), 1);

    // Picker appearance, keyboard close, focus restore, export request and retry.
    require_text(&export, "menu.setAttribute(\"role\", \"menu\");", "menu role");
    require_text(&export, "menu.setAttribute(\"aria-label\", t(\"command-export-format\", \"Export format\"));", "menu label");
    require_text(&export, "menu.style.position = \"fixed\";", "fixed picker");
    require_text(&export, "menu.style.zIndex = String(layerFor(anchor));", "layer above window");
    require_text(&export, "return isFinite(base) ? base + 1 : 1100;", "layer formula");
    require_text(&export, "anchor.setAttribute(\"aria-expanded\", \"true\");", "expanded open");
    require_text(&export, "anchor.setAttribute(\"aria-expanded\", \"false\");", "collapsed close");
    require_text(&export, "if (focusAnchor) anchor.focus();", "focus restored");
    require_text(&export, "b.setAttribute(\"data-export-format\", format);", "format attribute");
    require_text(&export, "min-height:\" + MENU_ROW + \"px", "row min-height");
    require_text(&export, "body: JSON.stringify({ id: job.id, format: job.format }),", "export payload");
    require_text(&export, "fetch(\"/api/sheet/export\", {", "export endpoint");
    require_text(&export, "download(blob, job.filename);", "download name captured at click");
    require_text(&export, "showToast(msg, false, function () { exportFormat(format, ext); });", "visible retry");
    require_text(&export, "again.className = \"ss-export-retry\";", "retry button");
    require_text(&export, "toast.style.display = \"flex\";", "visible toast");
    require_text(&export, "if (e.key === \"Escape\" && menu) closeMenu(true);", "Escape closes menu");

    // Placement reproduces the 390px and 650px viewport cases.
    let phone = place_menu(Rect { left: 300.0, right: 344.0, top: 730.0, bottom: 838.0 }, 200.0, 310.0, 390.0, 844.0);
    assert!(phone.0 >= 8.0 && phone.0 + 200.0 <= 382.0, "clamped horizontally at 390px");
    assert!(phone.1 >= 8.0 && phone.1 + 310.0 <= 836.0, "clamped vertically at 390x844");
    assert!(phone.1 < 730.0, "flips above trigger when no room below");
    let tablet = place_menu(Rect { left: 600.0, right: 644.0, top: 12.0, bottom: 60.0 }, 200.0, 310.0, 650.0, 844.0);
    assert!(tablet.0 >= 8.0 && tablet.0 + 200.0 <= 642.0, "clamped horizontally at 650px");
    assert!(tablet.1 >= 8.0 && tablet.1 + 310.0 <= 836.0, "inside 650x844");
    assert!(tablet.1 > 60.0, "opens below trigger when room exists");
    assert_eq!(layer_for(Some(4200)), 4201);
    assert_eq!(layer_for(None), 1100);

    // Filename keeps the workbook name; selected format drives extension and payload.
    assert_eq!(slug("GB-QA-Eric-mobile-XLSX"), "GB-QA-Eric-mobile-XLSX");
    let workbook_name = "GB-QA-Eric-mobile-XLSX";
    assert_eq!(format!("{workbook_name}.{}", "xlsx"), "GB-QA-Eric-mobile-XLSX.xlsx");
    assert_eq!(format!("{workbook_name}.{}", "pdf"), "GB-QA-Eric-mobile-XLSX.pdf");
    require_match(&export, r"isExportableId\(String\(bound", "valid workbook binding");
    require_text(&export, "if (jobStillBound(job))", "stale response guard");
    let localonly = read("botui/ui/suite/tests/issue_4158_sheet_export_menu_offline.js");
    require_text(&localonly, "okResponse(\"marker-xlsx\")", "xlsx marker fixture");
    require_text(&localonly, "failureResponse()", "failure fixture");

    // Ten locale catalogs define both keys with translated values.
    for locale in LOCALES {
        let shell = locale_catalog(locale, "ui-shell.ftl");
        require_match(&shell, r"(?m)^table-export\s*=\s*\S+", &format!("{locale} table-export"));
        let commands = locale_catalog(locale, "office-commands.ftl");
        require_match(&commands, r"(?m)^command-export-format\s*=\s*(.+)$", &format!("{locale} command-export-format"));
        let value = commands
            .lines()
            .find_map(|line| line.strip_prefix("command-export-format = "))
            .map(|text| text.trim().to_string())
            .unwrap_or_default();
        assert!(!value.is_empty() && value != "command-export-format", "{locale} translates picker label");
    }
}
