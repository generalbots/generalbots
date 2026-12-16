use super::docs_title_model::{
    DocsTitleModel, DOC_ID, NEW_TITLE, OLD_TITLE,
};
use super::support::{suite, Checks};

#[test]
fn docs_rename_save_then_share_uses_one_title() -> Result<(), String> {
    let mut checks = Checks::new();
    let mut app = DocsTitleModel::boot();
    app.set_title(NEW_TITLE);
    app.schedule_save(DOC_ID, "<p>Body</p>", Some(NEW_TITLE));
    app.flush_success(DOC_ID);

    checks.same(app.fetches.len(), 1, "rename is saved once");
    if let Some(fetch) = app.fetches.first() {
        checks.same(fetch.url.as_str(), "/api/docs/save", "title-aware save endpoint used");
        checks.same(fetch.title.as_deref(), Some(NEW_TITLE), "saved rename is sent");
    }
    checks.same(app.title_value.as_str(), NEW_TITLE, "toolbar keeps saved title");
    checks.same(app.heading.as_str(), NEW_TITLE, "article heading shows saved title");
    checks.same(app.rows[0].text.as_str(), NEW_TITLE, "file-list row shows saved title");
    checks.same(app.view_title.as_str(), NEW_TITLE, "document view carries saved title");

    app.open_share();
    if let Some(share) = &app.share {
        checks.same(share.resource_id.as_str(), DOC_ID, "Share opens for saved document");
        checks.same(
            share.title.clone(),
            format!("Share {NEW_TITLE}"),
            "Share dialog names saved title",
        );
    } else {
        checks.ok(false, "Share dialog opened");
    }
    checks.finish("4122_rename_save_share")
}

#[test]
fn docs_failed_rename_leaves_saved_surfaces_untouched() -> Result<(), String> {
    let mut checks = Checks::new();
    let mut app = DocsTitleModel::boot();
    app.set_title(NEW_TITLE);
    app.schedule_save(DOC_ID, "<p>Body</p>", Some(NEW_TITLE));
    app.flush_failure(DOC_ID);

    checks.same(app.heading.as_str(), OLD_TITLE, "failed save leaves saved heading");
    checks.same(app.rows[0].text.as_str(), OLD_TITLE, "failed save leaves saved file-list row");
    checks.same(app.view_title.as_str(), OLD_TITLE, "failed save leaves saved view title");
    checks.same(app.title_value.as_str(), NEW_TITLE, "toolbar keeps pending rename for retry");
    checks.finish("4122_failed_rename")
}

#[test]
fn docs_late_save_never_renames_another_document() -> Result<(), String> {
    let mut checks = Checks::new();
    let mut app = DocsTitleModel::boot();
    app.schedule_save(DOC_ID, "<p>Body</p>", Some(NEW_TITLE));
    app.switch_document("doc-other", "Other saved");
    app.flush_success(DOC_ID);

    checks.same(app.view_title.as_str(), "Other saved", "late save does not rename open document");
    checks.same(app.heading.as_str(), "Other saved", "late save does not repaint open heading");
    checks.finish("4122_late_save")
}

#[test]
fn docs_server_modal_and_modules_resolve_stored_title() -> Result<(), String> {
    let mut checks = Checks::new();
    let modals = match checks.read("botserver/crates/botdocs/src/ui_fragments/modals.rs") {
        Some(text) => text,
        None => String::new(),
    };
    checks.matches(&modals, r"async fn share_title", "intermediate dialog resolves a title");
    checks.matches(
        &modals,
        r"load_document_from_drive\(state, user\.id\(\), doc_id\)",
        "intermediate dialog reads stored title from document id",
    );
    checks.ok(
        modals
            .find("share_title(&state, &user, doc_id, requested)")
            .is_some(),
        "intermediate dialog uses resolved title",
    );

    let save = suite("docs/modules/02_save.js")?;
    checks.contains(
        &save,
        "entry.title === undefined ? \"/api/docs/autosave\" : \"/api/docs/save\"",
        "save chooses title-aware endpoint",
    );
    checks.contains(
        &save,
        "if (active()) docsApplyDocumentTitle(entry.title, docId);",
        "confirmed rename repaints active title surfaces",
    );
    let title = suite("docs/modules/02c_title.js")?;
    checks.contains(
        &title,
        "if (docId && viewId && viewId !== String(docId)) return;",
        "title helper ignores late saves for another document",
    );
    let export = suite("docs/docs-export-helpers.js")?;
    checks.contains(&export, "title: \"Share \" + title", "Share dialog names current title");
    checks.finish("4122_source_contracts")
}
