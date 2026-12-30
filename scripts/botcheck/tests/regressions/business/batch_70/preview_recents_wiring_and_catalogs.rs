use super::preview_recents_model::PreviewRecents;
use super::support::{read_repo, regex, suite, Checks, LOCALES};

const KEYS: [&str; 18] = [
    "preview-recent-toggle",
    "preview-recent-clear",
    "preview-recent-close",
    "preview-recent-empty",
    "preview-recent-remove",
    "preview-recent-open",
    "preview-recent-remove-label",
    "preview-recent-source-chat",
    "preview-recent-source-drive",
    "preview-recent-updated",
    "preview-recent-missing",
    "preview-recent-just-now",
    "preview-recent-minutes",
    "preview-recent-hours",
    "preview-recent-days",
    "preview-recent-unavailable",
    "preview-recent-removed",
    "preview-recent-history-cleared",
];

fn open_bytes(app: &mut PreviewRecents, conversation: &str, path: &str, files: Option<&[String]>, bytes: &[u8]) {
    app.open_file(conversation, path, files, Ok(bytes));
}

#[test]
fn preview_recents_wiring_and_catalogs() {
    let mut checks = Checks::new();
    for locale in LOCALES {
        let ftl = read_repo(&format!("botlib/locales/{locale}/apps.ftl"));
        for key in KEYS {
            let pattern = format!("(?m)^{key} = .+");
            checks.matches(&ftl, &pattern, format!("{locale} missing {key}"));
        }
    }
    let html = suite("partials/preview.html");
    let recent_at = html.find("04_recent.js").map_or(usize::MAX, |value| value);
    let open_at = html.find("99_open.js").map_or(0, |value| value);
    checks.check(
        html.contains("04_recent.js") && recent_at < open_at,
        "preview.html loads recents before the window controller",
    );
    checks.check(
        html.contains("id=\"gbPreviewRecentPanel\"") && html.contains("id=\"gbPreviewRecentToggle\""),
        "preview.html has the dismissible recents panel",
    );
    let css = suite("css/preview-window.css");
    checks.check(
        css.contains(".gb-preview-recent") && css.contains("min-block-size: 44px"),
        "recents use 44px touch targets",
    );
    checks.check(
        css.contains("var(--id-accent)")
            && css.contains("var(--id-line)")
            && css.contains("@media (max-width: 600px)")
            && css.contains("minmax(0, 1fr)"),
        "recents use identity tokens and a narrow non-scrolling layout",
    );
    let registry = read_repo("botserver/src/apps/registry/entries_extra.rs");
    checks.matches(
        &registry,
        r#"app_internal\(AppSpec \{[\s\S]*?id: \"preview\""#,
        "Preview stays internal and outside the launcher",
    );
    checks.finish("4016_preview_recents_assets");
}

#[test]
fn preview_recents_order_missing_bounded_scope_panel_and_return() {
    let mut checks = Checks::new();
    let mut app = PreviewRecents::new("conv-a", "output/report.png");
    open_bytes(&mut app, "conv-a", "output/report.png", None, &[1, 2, 3]);
    checks.check(
        app.entries.len() == 1 && app.entries[0].origin == "chat:conv-a",
        "a successful render records the first reference",
    );
    let b_files = vec!["docs/report.png".to_string()];
    open_bytes(&mut app, "conv-b", "docs/report.png", Some(&b_files), &[1, 2, 3]);
    checks.check(
        app.entries.len() == 2
            && app.entries[0].origin == "chat:conv-b"
            && app.entries[1].origin == "chat:conv-a",
        "B becomes most recent while A remains",
    );
    let a_files = vec![
        "output/a1.png".to_string(),
        "output/report.png".to_string(),
    ];
    open_bytes(&mut app, "conv-a", "output/report.png", Some(&a_files), &[1, 2, 3]);
    checks.check(
        app.entries.len() == 2
            && app.entries[0].origin == "chat:conv-a"
            && app.entries[1].origin == "chat:conv-b",
        "A -> B -> A yields A, B without duplicate entries",
    );
    checks.check(
        app.entries[0].name == "report.png"
            && app.entries[1].name == "report.png"
            && app.entries[0].file_id != app.entries[1].file_id,
        "equal basenames stay distinct by origin and stable identity",
    );
    checks.check(
        app.list_text.contains("conv-a")
            && app.list_text.contains("conv-b")
            && app.list_text.contains("output")
            && app.list_text.contains("docs"),
        "list shows source and location hints for equal basenames",
    );

    // Failed loads and background refreshes never add or reorder entries.
    let order_before: Vec<String> = app.entries.iter().map(|e| e.file_id.clone()).collect();
    let missing_files = vec!["output/missing.png".to_string()];
    app.open_file("conv-a", "output/missing.png", Some(&missing_files), Err(404));
    checks.check(
        app.entries.iter().map(|e| e.file_id.clone()).collect::<Vec<_>>() == order_before,
        "a failed load never adds or reorders entries",
    );
    app.background_poll_404();
    checks.check(
        app.entries.iter().map(|e| e.file_id.clone()).collect::<Vec<_>>() == order_before,
        "a background refresh never adds or reorders entries",
    );

    // Updated version and missing version are explained.
    open_bytes(&mut app, "conv-a", "output/report.png", Some(&a_files), &[9, 9, 9, 9]);
    checks.check(
        app.entries[0].updated && app.list_text.contains("Updated version"),
        "reopening a changed file explains the updated version",
    );
    open_bytes(&mut app, "conv-b", "docs/report.png", Some(&b_files), &[1, 2, 3]);
    app.open_file("conv-b", "docs/report.png", Some(&b_files), Err(404));
    let missing = app.entries.iter().find(|e| e.origin == "chat:conv-b");
    checks.check(
        missing.map_or(false, |entry| !entry.available) && app.list_text.contains("Missing"),
        "reopening a removed file marks it missing",
    );
    checks.check(
        app.status.contains("no longer available"),
        "missing reopen explains availability to the user",
    );

    // Return preserves original sibling list, zoom, fit and scroll; no write/share calls.
    open_bytes(&mut app, "conv-a", "output/report.png", Some(&a_files), &[1, 2, 3]);
    app.set_zoom(1.5, false);
    app.body_scroll_top = 88;
    open_bytes(&mut app, "conv-b", "docs/report.png", Some(&b_files), &[1, 2, 3]);
    let row_a = app.origin_index("chat:conv-a");
    checks.check(row_a.is_some(), "recent row exposes a return action");
    if let Some(index) = row_a {
        app.panel_hidden = false;
        app.open_entry(index);
    }
    let joined = app.state.files.join("|");
    checks.check(
        app.state.path == "output/report.png"
            && app.state.index == 1
            && joined == "output/a1.png|output/report.png",
        "return reopens the exact item with its original sibling list",
    );
    checks.check(
        (app.state.zoom - 1.5).abs() < 0.001 && !app.state.fit && app.body_scroll_top == 88,
        "return restores zoom, fit and scroll",
    );
    checks.check(
        app.fetch_urls
            .iter()
            .all(|url| url.starts_with("/api/agent/vm/file?")),
        "recents only reuse preview reads; they never call share or write APIs",
    );

    // Bounded list, remove and clear without deleting files or fetching.
    for index in 0..9 {
        let path = format!("output/p{index}.png");
        let list = vec![path.clone()];
        open_bytes(&mut app, "conv-a", &path, Some(&list), &[1, 2, 3]);
    }
    checks.check(app.entries.len() == 8, "recent history is bounded");
    let fetch_before_remove = app.fetch_urls.len();
    app.remove_at(0);
    checks.check(
        app.entries.len() == 7 && app.fetch_urls.len() == fetch_before_remove,
        "Remove drops only the reference and sends no request",
    );
    app.clear_history();
    checks.check(
        app.entries.is_empty() && app.fetch_urls.len() == fetch_before_remove,
        "Clear history removes references without deleting files",
    );
    checks.check(
        app.list_text.contains("No recent previews yet."),
        "empty recents panel has a concise empty state",
    );
    checks.check(!app.groups.is_empty(), "host files remain after clearing history");

    // Scope isolation: another account/workspace sees its own empty list, then old scope returns.
    checks.check(
        !app.scope_key().contains("user-a"),
        "storage key does not expose raw account id",
    );
    let a_single = vec!["output/report.png".to_string()];
    open_bytes(&mut app, "conv-a", "output/report.png", Some(&a_single), &[1, 2, 3]);
    let old_key = app.scope_key();
    let saved = app.storage.get(&old_key).cloned().unwrap_or_default();
    checks.check(
        saved.contains("report.png"),
        "references persist in scoped storage",
    );
    app.session_user = "user-b".to_string();
    app.session_workspace = "workspace-b".to_string();
    app.emit_session_ready();
    checks.check(
        app.entries.is_empty() && app.scope_key() != old_key,
        "switching account/workspace isolates the recent list",
    );
    app.session_user = "user-a".to_string();
    app.session_workspace = "workspace-a".to_string();
    app.emit_session_ready();
    checks.check(
        !app.entries.is_empty() && app.scope_key() == old_key,
        "returning to the original scope restores only its entries",
    );

    // Dismissible panel, keyboard navigation and focus restoration.
    open_bytes(&mut app, "conv-b", "docs/report.png", Some(&b_files), &[1, 2, 3]);
    app.toggle_panel();
    checks.check(
        !app.panel_hidden && app.toggle_expanded,
        "toggle opens the dismissible recents panel",
    );
    checks.check(app.focus == "open:0", "opening the panel focuses the first recent item");
    app.key_list("ArrowDown");
    checks.check(app.focus == "open:1", "ArrowDown moves to the next recent item");
    app.key_list("ArrowUp");
    checks.check(app.focus == "open:0", "ArrowUp moves back to the previous recent item");
    let last = app.entries.len() - 1;
    app.key_list("End");
    checks.check(
        app.focus == format!("open:{last}"),
        "End reaches the last recent item",
    );
    app.key_list("Home");
    checks.check(app.focus == "open:0", "Home returns to the first recent item");
    let closed_before = app.wm_closed;
    app.emit_escape();
    checks.check(
        app.panel_hidden && !app.toggle_expanded,
        "Escape dismisses the panel first",
    );
    checks.check(
        app.wm_closed == closed_before && app.wm_active_window == "preview",
        "Escape on the panel does not close the preview window",
    );
    checks.check(app.focus == "toggle", "closing the panel restores focus to its trigger");
    checks.finish("4016_preview_recents_behaviour");
}
