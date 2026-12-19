use super::docs_conflict_model::{
    DocsSaveModel, CONFLICT_TEXT, DOC_ID, SAVED_TEXT,
};
use super::support::{block_at, declaration, extract_string_array, suite, Checks};

fn text_width(text: &str) -> f64 {
    text.chars().count() as f64 * 6.6
}

#[test]
fn docs_conflict_receipt_flow_replaces_and_restores_receipt() -> Result<(), String> {
    let mut checks = Checks::new();
    let mut app = DocsSaveModel::boot();
    app.schedule_save("<p>owner base</p><p>first local words</p>");
    app.flush_with_saved(1, 2);
    checks.same(app.status_text.as_str(), SAVED_TEXT, "successful save reports saved state");
    checks.ok(!app.status_has_conflict, "normal save is not marked as conflict");
    checks.ok(!app.receipt_hidden, "green receipt is visible after save");
    checks.ok(app.receipt_text().contains("Saved"), "receipt says write succeeded");
    checks.ok(
        app.receipt_text().contains("/docs/report.docx"),
        "receipt names the file it wrote",
    );
    checks.same(app.guard.base_version, Some(2), "accepted write advances guard base");

    app.schedule_save("<p>owner base</p><p>first local words + two more</p>");
    checks.ok(app.receipt_hidden, "new edit hides previous write receipt");
    checks.ok(app.receipt_lines.is_empty(), "new edit removes previous receipt content");
    checks.same(app.status_text.as_str(), "Saving...", "new edit shows one current status");

    app.flush_with_saved(3, 4);
    checks.same(app.status_text.as_str(), CONFLICT_TEXT, "conflict warning is current status");
    checks.ok(app.status_has_conflict, "conflict warning marked for full-width rule");
    checks.same(app.status_color.as_str(), "err", "conflict warning uses error colour");
    checks.ok(app.receipt_hidden, "green receipt hidden while conflict is current");
    checks.ok(app.receipt_lines.is_empty(), "green receipt content gone instead of stacking");
    let bar = app.bar_text();
    checks.ok(!bar.contains("Saved"), "no stale Saved text remains in status area");
    checks.ok(!bar.contains("/docs/report.docx"), "no stale file location remains");
    checks.ok(bar.contains(CONFLICT_TEXT), "status area shows conflict instead");
    checks.ok(
        app.drafts.iter().any(|entry| entry.0 == format!("docs:{DOC_ID}")),
        "conflicted draft is kept locally",
    );

    app.schedule_save("<p>owner base</p><p>first local words + two more + resolved</p>");
    checks.ok(!app.status_has_conflict, "next write drops conflict-only layout");
    checks.ok(app.receipt_hidden, "receipt stays gone until write lands");
    app.flush_with_saved(4, 5);
    checks.same(app.status_text.as_str(), SAVED_TEXT, "resolved write reports saved state");
    checks.ok(!app.status_has_conflict, "resolved write is not left marked conflict");
    checks.same(app.guard.pending(), 0, "conflict is settled, not left pending forever");
    checks.same(app.guard.status().as_str(), "", "guard no longer reports conflict after write");
    checks.ok(!app.receipt_hidden, "one truthful receipt is visible after resolution");
    checks.ok(app.receipt_text().contains("Saved"), "restored receipt reports successful write");
    checks.ok(
        app.receipt_text().contains("/docs/report.docx"),
        "restored receipt names current file",
    );
    checks.ok(
        app.drafts.iter().any(|entry| entry.0 == "clear"),
        "stored conflict draft is cleared once write lands",
    );
    if let Some(fetch) = app.fetches.last() {
        checks.same(
            fetch.body.expected_version,
            Some(4),
            "resolving write based on revision server named",
        );
        checks.same(fetch.url.as_str(), "/api/docs/save", "save uses docs save route");
        checks.same(fetch.body.id.as_str(), DOC_ID, "save body names the document");
    } else {
        checks.ok(false, "resolution issued a save request");
    }
    checks.finish("4127_receipt_flow")
}

#[test]
fn docs_conflict_receipt_geometry_and_live_regions() -> Result<(), String> {
    let mut checks = Checks::new();
    let mut app = DocsSaveModel::boot();
    app.inject_editor_styles();
    checks.ok(app.styles_injected, "editor CSS is injected before status bar renders");

    let layout_source = suite("docs/modules/04_ui_a_layout.js")?;
    let css = extract_string_array(&layout_source, "style.textContent = [", "].join(\"\")")
        .ok_or_else(|| "editor stylesheet array not found".to_string())?;

    let compact_block = block_at(&css, ".save-status{")?;
    checks.same(
        declaration(compact_block, "white-space")?.as_str(),
        "nowrap",
        "compact status stays on one line",
    );
    checks.same(
        declaration(compact_block, "max-width")?.as_str(),
        "320px",
        "compact status keeps its 320 px column",
    );

    let conflict_block = block_at(&css, ".save-status[data-conflict]{")?;
    checks.same(
        declaration(conflict_block, "white-space")?.as_str(),
        "normal",
        "conflict warning wraps instead of ellipsizing",
    );
    checks.same(
        declaration(conflict_block, "text-overflow")?.as_str(),
        "clip",
        "conflict warning is not clipped",
    );
    checks.same(
        declaration(conflict_block, "max-width")?.as_str(),
        "100%",
        "conflict warning takes full status-bar width",
    );
    checks.same(
        declaration(conflict_block, "overflow-wrap")?.as_str(),
        "anywhere",
        "long pt-BR warning breaks anywhere",
    );

    let bar_block = block_at(&css, ".docs-status-bar{")?;
    checks.same(
        declaration(bar_block, "flex-wrap")?.as_str(),
        "wrap",
        "status bar wraps onto extra lines",
    );
    checks.same(
        declaration(bar_block, "flex")?.as_str(),
        "0 0 auto",
        "status bar keeps its height",
    );
    let receipt_block = block_at(&css, "#docs-app .gb-office-save{")?;
    checks.same(
        declaration(receipt_block, "flex")?.as_str(),
        "0 0 auto",
        "receipt keeps its height above status bar",
    );

    let needed = text_width(CONFLICT_TEXT);
    checks.ok(needed > 320.0, "warning is wider than old 320 px column");
    for viewport in [1366.0_f64, 1024.0_f64] {
        let available = viewport - 32.0;
        checks.ok(
            needed <= available,
            format!(
                "full warning fits across {viewport} px once bar is full width ({}px)",
                needed.round()
            ),
        );
    }

    let html = suite("docs/docs.html")?;
    checks.matches(
        &html,
        r#"id="saveStatus"[^>]*role="status"[^>]*aria-live="polite""#,
        "status region keeps role=status and aria-live=polite",
    );
    checks.matches(
        &html,
        r#"id="officeSaveStatus"[^>]*role="status""#,
        "receipt region is a status region too",
    );

    let save_source = suite("docs/modules/02_save.js")?;
    checks.contains(&save_source, "function setSaveConflictStatus(text)", "conflict status helper exists");
    checks.contains(&save_source, "docsClearSaveReceipt();", "conflict clears receipt content");
    let guard_source = suite("docs/docs-conflict-guard.js")?;
    checks.contains(&guard_source, "NS.settle = function (docId)", "guard settles overwritten conflicts");
    checks.contains(&guard_source, "NS.status = function (docId)", "guard reports pending status");
    checks.finish("4127_geometry")
}
