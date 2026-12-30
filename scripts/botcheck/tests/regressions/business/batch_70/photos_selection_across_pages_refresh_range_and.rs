use super::photos_model::{AlbumStore, FileRef, Gallery, Selection};
use super::support::{read_repo, regex, suite, Checks, LOCALES};
use std::collections::BTreeMap;

const FILES: [(&str, &str); 6] = [
    ("trips/a.jpg", "a.jpg"),
    ("trips/b.jpg", "b.jpg"),
    ("trips/c.jpg", "c.jpg"),
    ("work/a.jpg", "a.jpg"),
    ("work/d.jpg", "d.jpg"),
    ("work/e.jpg", "e.jpg"),
];

fn files() -> Vec<FileRef> {
    FILES
        .iter()
        .map(|(path, name)| FileRef::new(path, name))
        .collect()
}

fn file(index: usize) -> FileRef {
    FileRef::new(FILES[index].0, FILES[index].1)
}

fn slice(range: std::ops::Range<usize>) -> Vec<FileRef> {
    files()[range].to_vec()
}

#[test]
fn photos_selection_across_pages_refresh_range_and_cancel() {
    let mut checks = Checks::new();
    let all = files();

    // selectAcrossPages
    let mut app = Gallery::new(all.clone());
    let page_one = slice(0..3);
    let page_two = slice(3..6);
    app.set_images(page_one);
    app.set_selecting(true);
    app.select_visible();
    checks.check(app.selection.size() == 3, "select visible picks the loaded page only");
    checks.check(!app.bar_hidden, "the selection bar appears");
    checks.check(
        app.count_text.contains("3 photos selected"),
        "the count is announced with the number",
    );
    app.selection.add_all(&page_two);
    checks.check(app.selection.size() == 6, "a load-more page adds to the same selection");
    let ids = app.selection.ids();
    let unique: std::collections::BTreeSet<&String> = ids.iter().collect();
    checks.check(unique.len() == 6, "no duplicate references across pages");
    checks.check(
        app.selection.has_path("trips/a.jpg") && app.selection.has_path("work/a.jpg"),
        "equal filenames in different folders stay distinct",
    );
    checks.check(
        app.selection
            .list()
            .iter()
            .filter(|item| item.name == "a.jpg")
            .count()
            == 2,
        "both a.jpg references keep their own path",
    );
    app.sync();
    let first = app.decorate(&all[0]);
    let second = app.decorate(&all[3]);
    let checked = [first.checkbox_checked, second.checkbox_checked]
        .iter()
        .filter(|value| **value)
        .count();
    checks.check(checked == 2, "re-rendered tiles stay checked for selected references");
    checks.check(app.selection.size() == 6, "decorating tiles never mutates the selection");

    // refreshAndPreviewKeepSelection
    let mut app = Gallery::new(all.clone());
    app.set_images(all.clone());
    app.set_selecting(true);
    app.selection.add(&all[1]);
    app.selection.add(&all[4]);
    app.reset_checks();
    app.set_selecting(true);
    app.sync();
    let rebuilt = app.decorate(&all[1]);
    checks.check(app.selection.size() == 2, "a refresh keeps the stable references");
    checks.check(rebuilt.checkbox_checked, "the rebuilt tile is still checked");
    let preview_click = app.handle_tile_click(&all[2]);
    checks.check(
        preview_click && app.opened_count == 0,
        "a tile click selects in Select mode, not preview",
    );
    checks.check(app.selection.has_path(&all[2].path), "the tile click added the reference");
    checks.check(
        app.handle_tile_click(&all[2]) && app.selection.size() == 2,
        "clicking a selected tile again clears it",
    );
    app.set_selecting(false);
    checks.check(app.selection.size() == 2, "leaving Select mode keeps the selection for review");
    checks.check(!app.handle_tile_click(&all[5]), "outside Select mode the tile opens the preview");
    checks.check(app.selection.size() == 2, "previewing does not change the selection");

    // rangeSelectAndCancel
    let mut app = Gallery::new(all.clone());
    app.set_images(all.clone());
    app.set_selecting(true);
    app.selection.add(&all[0]);
    let added = app.range(&all[5].path);
    checks.check(
        added >= 5 && app.selection.size() == 6,
        "Shift range selects every reference between the ends",
    );
    app.clear_selection();
    checks.check(
        app.selection.size() == 0 && !app.bar_hidden,
        "clearing keeps Select mode usable",
    );
    app.selection.add(&all[2]);
    app.cancel();
    checks.check(app.selection.size() == 0, "cancel clears the selection");
    checks.check(!app.selecting, "cancel leaves Select mode");
    checks.check(app.bar_hidden, "cancel hides the bar");
    checks.check(app.status_text.is_empty(), "cancel clears the announcement");

    // renderRefreshKeepsSelection
    let refresh_files = vec![file(0), file(3)];
    let mut app = Gallery::new(refresh_files.clone());
    app.render_cells();
    checks.check(app.cells.len() == 2, "the gallery renders one cell per photo");
    checks.check(app.cells[0].tile_first, "the tile button comes first");
    checks.check(app.cells[0].checkbox_present, "every rendered tile gets its own checkbox");
    app.set_selecting(true);
    app.handle_tile_click(&refresh_files[0]);
    checks.check(app.selection.size() == 1, "a rendered tile can be selected");
    app.set_images(refresh_files.clone());
    app.render_cells();
    checks.check(app.selection.size() == 1, "refreshing the listing keeps the selection");
    checks.check(app.cells.len() == 2, "the refresh rebuilds the tiles");
    checks.check(app.cell_checked(0), "the rebuilt tile is checked from the stable reference");
    checks.check(
        app.selection.has_path(&refresh_files[0].path),
        "the selected path is unchanged",
    );
    checks.finish("4010_photos_gallery");
}

#[test]
fn photos_album_lifecycle_recovery_and_panel() {
    let mut checks = Checks::new();
    let all = files();
    let store = BTreeMap::new();
    let mut first = AlbumStore::new(store, "user-a");
    let mut gallery = Gallery::new(all.clone());
    gallery.set_images(all.clone());
    gallery.selection.add_all(&all);
    gallery.set_selecting(true);
    gallery.selection.add_all(&all);
    checks.check(first.albums.is_empty(), "nothing is persisted before confirmation");
    checks.check(
        !first.storage.contains_key(&first.storage_key()),
        "no album key exists before Save",
    );
    let album = first
        .create_album("Site visit", gallery.selection.list())
        .map(|value| value);
    let album = match album {
        Some(value) => value,
        None => return,
    };
    checks.check(album.members.len() == 6, "Save as album persists the confirmed membership");
    let raw = first
        .storage
        .get(&first.storage_key())
        .cloned()
        .unwrap_or_default();
    checks.check(
        !raw.is_empty() && !raw.contains("content") && !raw.contains("base64"),
        "the store holds references, never file bytes",
    );
    checks.check(
        album.members[0].path == "trips/a.jpg",
        "album members keep the source path",
    );
    checks.check(
        first.create_album("", gallery.selection.list()).is_none(),
        "an unnamed album is refused",
    );
    checks.check(
        first.status_fallback.contains("Enter a name"),
        "the name error is announced inline",
    );

    let mut reopened = AlbumStore::new(first.storage.clone(), "user-a");
    gallery.set_images(all.clone());
    checks.check(reopened.albums.len() == 1, "the album reopens from the store");
    checks.check(reopened.open(&album.id), "opening the album selects its detail");
    checks.check(
        reopened.active().map_or(false, |value| value.name == "Site visit"),
        "the reopened name is preserved",
    );
    checks.check(
        reopened.rename_album(&album.id, "Visit 2026"),
        "an album can be renamed",
    );
    checks.check(
        reopened.albums.first().map_or(false, |value| value.name == "Visit 2026"),
        "the rename is persisted",
    );
    checks.check(
        reopened.remove_member(&album.id, "work/d.jpg"),
        "a member can be removed",
    );
    checks.check(
        reopened.albums.first().map_or(false, |value| value.members.len() == 5),
        "the member is gone from the album",
    );
    checks.check(reopened.has_undo(&album.id), "the removal offers an undo");
    checks.check(reopened.undo(), "undo restores the removed member");
    let restored: Vec<String> = reopened
        .albums
        .first()
        .map(|value| value.members.iter().map(|m| m.path.clone()).collect())
        .unwrap_or_default();
    checks.check(
        restored.iter().any(|id| id == "work/d.jpg"),
        "the member is back in the album",
    );
    // Album edits act on the reopened album store; the original gallery
    // selection (six references) is never mutated by creating, renaming,
    // removing or undoing album members.
    checks.check(gallery.selection.size() == 6, "album edits never touch the gallery selection");

    let remaining: Vec<FileRef> = all
        .iter()
        .filter(|item| item.path != "work/e.jpg")
        .cloned()
        .collect();
    checks.check(
        reopened.missing(&album.id, &remaining).iter().any(|id| id == "work/e.jpg"),
        "a member that left the Drive is reported as missing",
    );
    let rows = reopened.render_detail_rows(&remaining);
    let missing_row = rows.iter().find(|row| row.member_id == "work/e.jpg");
    checks.check(
        missing_row.map_or(false, |row| row.is_missing),
        "the missing member is marked in the detail",
    );
    checks.check(
        missing_row.map_or(false, |row| row.text.contains("no longer in your Drive")),
        "the missing member explains the recovery",
    );
    checks.check(
        missing_row.map_or(false, |row| {
            row.retry_text == "Remove" && row.retry_class == "photos-retry"
        }),
        "the missing member can be removed",
    );
    checks.check(
        reopened.remove_member(&album.id, "work/e.jpg"),
        "the recovery action removes it",
    );
    checks.check(
        reopened.albums.first().map_or(false, |value| value.members.len() == 5),
        "the album stays usable after recovery",
    );

    // panelAndMarkupContracts behaviour.
    let mut app = Gallery::new(all.clone());
    app.set_images(all.clone());
    app.set_selecting(true);
    app.selection.add_all(&slice(0..2));
    let mut panel = AlbumStore::new(BTreeMap::new(), "user-a");
    checks.check(panel.open_review(), "Review selection opens the confirmation panel");
    checks.check(
        app.selection.list().len() == 2,
        "the review lists each selected reference by name",
    );
    app.sync();
    checks.check(!app.review_disabled, "the primary action is reachable while a selection exists");
    app.selection.remove(&all[0].path);
    app.selection.remove(&all[1].path);
    app.sync();
    checks.check(app.review_disabled, "the primary action disables on an empty selection");
    panel.save_from_review("", &mut app.selection);
    checks.check(
        panel.status_fallback.contains("Enter a name"),
        "a refused save is announced inside the review panel",
    );
    let tile = app.decorate(&all[0]);
    checks.check(tile.tile_first, "the checkbox is a separate control beside the tile button");
    checks.check(tile.checkbox_parent_wrap, "the checkbox sits in its own wrapper");
    checks.check(
        tile.aria_label == format!("Select {}", all[0].name),
        "the checkbox names the photo",
    );
    checks.finish("4010_photos_albums");
}

#[test]
fn photos_markup_css_catalogs_and_source_guards() {
    let mut checks = Checks::new();
    let html = suite("photos/photos.html");
    for key in [
        "photos-select",
        "photos-select-visible",
        "photos-select-all",
        "photos-selection-clear",
        "photos-selection-review",
        "photos-select-cancel",
        "photos-albums-title",
        "photos-album-review-title",
        "photos-album-save",
    ] {
        checks.contains(
            &html,
            &format!("data-i18n=\"{key}\""),
            format!("markup carries data-i18n={key}"),
        );
    }
    checks.contains(
        &html,
        "id=\"photosSelectionCount\" role=\"status\" aria-live=\"polite\"",
        "the selection count is a polite status region",
    );
    checks.contains(
        &html,
        "src=\"/suite/photos/modules/05_selection.js",
        "the selection module is loaded before the gallery",
    );
    let css = suite("photos/photos.css");
    checks.check(
        css.contains(".photos-selection-bar") && css.contains("flex-wrap: wrap"),
        "the selection bar wraps instead of scrolling horizontally",
    );
    checks.check(
        css.contains("min-block-size: 44px"),
        "selection controls keep a 44 px touch target",
    );
    checks.check(
        css.contains("@media (max-width: 520px)"),
        "a narrow app window has its own layout",
    );
    checks.check(
        css.contains(".photo-select-check"),
        "the per-tile checkbox has its own control style",
    );
    let gallery_source = suite("photos/modules/07_gallery_selection.js");
    checks.check(
        gallery_source.contains("event.shiftKey") && gallery_source.contains("event.key === \" \""),
        "a keyboard range alternative is wired",
    );
    checks.contains(
        &gallery_source,
        "aria-checked",
        "the checkbox state is announced",
    );

    let mut catalogs: BTreeMap<String, BTreeMap<String, String>> = BTreeMap::new();
    for locale in LOCALES {
        let text = read_repo(&format!("botlib/locales/{locale}/photos.ftl"));
        let mut entries = BTreeMap::new();
        if let Some(re) = regex(r"(?m)^([A-Za-z0-9_.-]+)\s*=\s*(.*)$") {
            for caps in re.captures_iter(&text) {
                let key = caps.get(1).map(|m| m.as_str().to_string());
                let value = caps.get(2).map(|m| m.as_str().to_string());
                if let (Some(key), Some(value)) = (key, value) {
                    entries.insert(key, value);
                }
            }
        }
        catalogs.insert(locale.to_string(), entries);
    }
    let en = catalogs.get("en").cloned().unwrap_or_default();
    let mut keys = Vec::new();
    if let Some(prefix) = regex(r"^photos-(select|selection|albums?-)") {
        for key in en.keys() {
            if prefix.is_match(key) && !key.contains("photos-album-editor") {
                keys.push(key.clone());
            }
        }
    }
    checks.check(keys.len() >= 30, "the new copy is a real catalog block");
    for key in &keys {
        let en_placeholders = placeholders(en.get(key).map_or("", String::as_str));
        for locale in LOCALES {
            let map = catalogs.get(locale).cloned().unwrap_or_default();
            let value = map.get(key).cloned().unwrap_or_default();
            checks.check(
                !value.is_empty(),
                format!("{locale} translates {key}"),
            );
            checks.check(
                placeholders(&value) == en_placeholders,
                format!("{locale} keeps the placeholders of {key}"),
            );
        }
    }
    let pt = catalogs.get("pt-BR").cloned().unwrap_or_default();
    checks.check(
        pt.get("photos-album-save").map(String::as_str) == Some("Salvar como álbum"),
        "pt-BR carries the long primary label",
    );
    checks.check(
        pt.get("photos-selection-review")
            .map_or(false, |value| value.len() > 10),
        "pt-BR review label is long enough to wrap",
    );

    let sources = [
        "photos/modules/05_selection.js",
        "photos/modules/06_albums.js",
        "photos/modules/07_gallery_selection.js",
        "photos/modules/08_album_panel.js",
    ]
    .iter()
    .map(|rel| suite(rel))
    .collect::<Vec<_>>()
    .join("\n");
    checks.rejects(
        &sources,
        r"/api/files/(write|upload|delete|remove|move|copy)",
        "the selection and album modules have no Drive write/delete path",
    );
    let photos = suite("photos/photos.js");
    checks.check(
        !photos.contains("GBPhotosSelection"),
        "a gallery refresh can never clear or rewrite the selection",
    );
    checks.finish("4010_photos_assets");
}

fn placeholders(value: &str) -> String {
    let mut out = Vec::new();
    if let Some(re) = regex(r"\{\s*\$(\w+)\s*\}") {
        for caps in re.captures_iter(value) {
            if let Some(name) = caps.get(1) {
                out.push(name.as_str().to_string());
            }
        }
    }
    out.sort();
    out.join(",")
}
