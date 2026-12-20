//! Offline Rust-only contract/regression checks for #4378:
//! Preview attachment navigation, zoom/fit and Download targeting, stale
//! response isolation, Recent return/missing-file truthfulness, per-scope
//! history, Clear history and the absence of a launcher entry.
//!
//! These read the shipped source and catalogs only; no Node, Python, browser,
//! server or Cargo sub-build is started.
//!
//!   cargo test --manifest-path scripts/botcheck/Cargo.toml --test qa_preview_4378

use std::fs;
use std::path::{Path, PathBuf};

const LOCALES: [&str; 10] = [
    "en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN",
];

const RECENT_KEYS: [&str; 18] = [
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

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
}

fn repo(relative: &str) -> String {
    let path = repo_root().join(relative);
    fs::read_to_string(&path)
        .unwrap_or_else(|error| panic!("cannot read {relative}: {error}"))
}

fn suite(relative: &str) -> String {
    repo(&format!("botui/ui/suite/{relative}"))
}

fn contains(source: &str, needle: &str, label: &str) {
    assert!(
        source.contains(needle),
        "{label}: missing `{needle}`"
    );
}

fn absent(source: &str, needle: &str, label: &str) {
    assert!(
        !source.contains(needle),
        "{label}: unexpected `{needle}`"
    );
}

fn section<'a>(source: &'a str, start: &str, end: &str) -> &'a str {
    let begin = source
        .find(start)
        .unwrap_or_else(|| panic!("missing section start: {start}"));
    let rest = &source[begin..];
    let finish = rest
        .find(end)
        .unwrap_or_else(|| panic!("missing section end: {end}"));
    &rest[..finish]
}

#[test]
fn preview_attachment_group_navigation_contract() {
    let files = suite("js/preview-window/02_files.js");
    let open = suite("js/preview-window/99_open.js");
    let html = suite("partials/preview.html");

    contains(&files, "function siblingPaths(list)", "sibling list normalization");
    contains(&files, "if (!path || seen[path]) return;", "sibling paths are deduplicated");
    contains(&files, "seen[path] = true;", "sibling path seen map");
    contains(&files, "return !own || own === conversation;", "conversation filter keeps own conversation");
    contains(&files, "closestOf(card, \".gb-attachment-folder\")", "folder is the preferred attachment group");
    contains(&files, "closestOf(card, \".gb-attachments\")", "attachments wrapper is an attachment group");
    contains(&files, "var scoped = pathsIn(attachmentScope(currentPath, conversation), conversation);",
        "sibling discovery is scoped to the attachment group");
    contains(&files, "if (scoped.length) return scoped;", "scoped siblings win over other conversations");

    contains(&open, "var supplied = files ? siblingPaths(files) : [];",
        "caller supplied sibling list is normalized");
    contains(&open, "var list = supplied.length ? supplied : discoverSiblings(path, conversation);",
        "supplied group wins, otherwise group discovery is used");
    contains(&open, "if (path && list.indexOf(path) === -1) list.unshift(path);",
        "opened path belongs to the displayed list");
    contains(&open, "state.index = list.indexOf(state.path);",
        "position agrees with the selected path");
    contains(&open, "if (name) name.textContent = currentName();",
        "filename agrees with the selected path");
    contains(&open, "position.textContent = count > 1", "position label covers a group");
    contains(&open, "t(\"preview-position\", \"{index} of {total}\", { index: state.index + 1, total: count })",
        "position shows one-based index");
    contains(&open, "if (prev) prev.disabled = state.index <= 0;", "Previous disables at group start");
    contains(&open, "if (next) next.disabled = state.index < 0 || state.index >= count - 1;",
        "Next disables at group end");
    contains(&open, "if (next < 0 || next >= state.files.length) return;",
        "navigation cannot leave the attachment group");
    contains(&open, "open(state.conversation, state.files[next], state.files);",
        "Previous/Next reopen inside the same group");

    for id in [
        "gbPreviewName",
        "gbPreviewPosition",
        "gbPreviewPrevious",
        "gbPreviewNext",
        "gbPreviewFit",
        "gbPreviewZoomIn",
        "gbPreviewZoomOut",
        "gbPreviewDownload",
    ] {
        contains(&html, &format!("id=\"{id}\""), "preview markup control");
    }
}

#[test]
fn chat_image_open_in_window_uses_the_attachment_groups_preview() {
    let bind = suite("chat/modules/vm_attachments/04_bind.js");
    let preview = suite("chat/modules/vm_attachments/03_preview.js");
    let launch = section(&preview, "function vmOpenImageInPreview(", "function vmToggleInlinePreview(");

    contains(&bind, "explicitConv || (image && vmConversationIdForElement(card))",
        "the attachment reference or its own chat pane supplies the conversation");
    contains(&preview, "kind === \"image\" && vmOpenImageInPreview(card, convId, path)",
        "the existing image action opens the internal viewer");
    contains(launch, "card.closest(\".gb-attachment-folder\") || card.closest(\".gb-attachments\") || card.closest(\".message\")",
        "siblings are taken from the clicked attachment group");
    contains(launch, "return !owner || owner === conversationId;",
        "a different conversation cannot contribute a sibling");
    contains(launch, "manager.openDeepLink(\"preview\", { conversation: conversationId, path: path, files: files });",
        "selected file and siblings are passed together to Preview");
}

#[test]
fn preview_zoom_fit_download_and_stale_response_contract() {
    let render = suite("js/preview-window/01_render.js");
    let open = suite("js/preview-window/99_open.js");

    contains(&render, "state.zoom = Math.max(0.25, Math.min(4, next));", "zoom is bounded");
    contains(&render, "if (zoomLabel) zoomLabel.textContent = Math.round(state.zoom * 100) + \"%\";",
        "zoom percentage follows state");
    contains(&render, "if (fitBtn) fitBtn.setAttribute(\"aria-pressed\", state.fit ? \"true\" : \"false\");",
        "Fit pressed state follows state");
    contains(&render, "image.style.transform = \"scale(\" + state.zoom + \")\";",
        "zoom scales the selected image");
    contains(&open, "if (fit) fit.addEventListener(\"click\", function () { setZoom(1, true); });",
        "Fit restores fit mode");
    contains(&open, "if (zoomIn) zoomIn.addEventListener(\"click\", function () { setZoom(state.fit ? 1.25 : state.zoom + 0.25, false); });",
        "Zoom in leaves fit mode");
    contains(&open, "if (zoomOut) zoomOut.addEventListener(\"click\", function () { setZoom(state.fit ? 0.75 : state.zoom - 0.25, false); });",
        "Zoom out leaves fit mode");

    requires_download_target(&open);
    contains(&open, "if (generation !== state.generation) return;",
        "initial load ignores a stale response");
    contains(&open, "if (generation !== state.generation || path !== state.path) return;",
        "watcher ignores a stale response");
    contains(&open, "state.generation += 1;", "each selection advances the generation");
    contains(&open, "if (source.generation === state.generation && source.path === state.path) {",
        "Save to Drive completion is confined to its source");
    contains(&open, "if (generation !== state.generation) return;\n        N.showFailure(err);",
        "failed initial load cannot paint over a newer selection");
}

fn requires_download_target(open: &str) {
    contains(
        open,
        "var url = state.conversation && state.path ? fileUrl(state.conversation, state.path) : \"\";",
        "toolbar actions follow the selected path",
    );
    contains(
        open,
        "download.onclick = function () {",
        "Download is rewired for each selection",
    );
    contains(
        open,
        "fetchPreviewFile(state.conversation, state.path).then(function (bytes) {",
        "Download fallback reads the selected path",
    );
    contains(
        open,
        "var downloadName = currentName();",
        "Download filename follows the selected path",
    );
}

#[test]
fn preview_recent_return_missing_file_and_scope_contract() {
    let recent = suite("js/preview-window/04_recent.js");
    let render = suite("js/preview-window/01_render.js");
    let open = suite("js/preview-window/99_open.js");

    contains(&recent, "var STORAGE_PREFIX = \"gb-preview-recent:v1:\";", "recent storage version");
    contains(&recent, "var LIMIT = 8;", "recent list is bounded");
    contains(&recent, "entries = [entry].concat(entries.filter(function (item) {",
        "recent entries stay newest first without duplicates");
    contains(&recent, "files: Array.isArray(state.files) ? state.files.slice(0, 200) : [],",
        "recent return keeps the original sibling list");
    contains(&recent, "window.GBPreview.open(entry.conversation, entry.path,",
        "recent return reopens the exact path and conversation");
    contains(&recent, "Array.isArray(entry.files) && entry.files.length ? entry.files : null,",
        "recent return passes its original group");
    contains(&recent, "{ zoom: entry.zoom, fit: entry.fit, scrollTop: entry.scrollTop });",
        "recent return restores zoom, Fit and scroll");
    contains(&recent, "body.scrollTop = Number(state.restoreScroll) || 0;",
        "recent return restores the scrolling position");

    // Missing file: mark the reference unavailable and replace the body with
    // an explicit alert instead of leaving another file's bytes on screen.
    contains(&recent, "function markMissing(state, error) {", "missing helper exists");
    contains(&recent, "if (!/HTTP 404/.test(message)) return false;", "only HTTP 404 marks missing");
    contains(&recent, "entries[index].available = false;", "missing entry is flagged unavailable");
    contains(&recent, "entries[index].updated = false;", "missing entry drops updated flag");
    contains(&recent, "missing.textContent = t(\"preview-recent-missing\", \"Missing\");",
        "missing badge is rendered");
    contains(&render, "function showFailure(error) {", "load failure renderer exists");
    contains(&render, "var missingRecent = !!(N.recents && N.recents.markMissing(state, error));",
        "load failure marks the recent entry missing");
    contains(&render, "\"preview-recent-unavailable\"", "unavailable message is used");
    contains(&render, "body.innerHTML = '<div class=\"gb-preview-empty\" role=\"alert\">' +",
        "failure replaces previous contents with an alert");
    contains(&render, "Nothing from the previous file is shown.", "generic failure is explicit");
    contains(&open, "if (body) body.innerHTML = '<div class=\"gb-preview-empty\" role=\"status\" aria-live=\"polite\">' +",
        "opening clears previous contents while loading");
    contains(&open, "return { missing: true, error: err };",
        "background watcher treats HTTP 404 as missing");
    contains(&open, "if (data && data.missing) {\n          stop();\n          N.showFailure(data.error);",
        "background 404 stops watching and reports unavailable");
    contains(&open, "N.showFailure(err);", "initial failure uses the shared failure renderer");

    // Account, workspace, branch and bot dimensions all isolate histories.
    contains(&recent, "var session = window.__GB_SESSION__ || {};", "scope reads session");
    contains(&recent, "var branch = session.branch_id || user.branch_id || \"\";",
        "scope separates branch switches");
    contains(&recent, "var bot = session.bot_id || session.bot_name || user.bot_id || \"\";",
        "scope separates bot/workspace switches");
    contains(&recent, "if (branch && String(branch) !== String(workspace)) identity += \"|\" + String(branch);",
        "branch is part of the hashed scope");
    contains(&recent, "if (bot) identity += \"|\" + String(bot);",
        "bot/workspace is part of the hashed scope");
    contains(&recent, "return STORAGE_PREFIX + hash(identity);", "scope key is hashed");
    contains(&recent, "document.addEventListener(\"gb:session:ready\", function () { activeScope = null; ensureScope(); renderList(); });",
        "session changes reload the scoped list");
    contains(&recent, "window.__GB_ORGANIZATION_ID__", "organization fallback scope is included");
}

#[test]
fn preview_clear_history_keeps_files_and_has_no_launcher_entry() {
    let recent = suite("js/preview-window/04_recent.js");
    let html = suite("partials/preview.html");
    let registry = repo("botserver/src/apps/registry/entries_extra.rs");
    let window_registry = suite("js/window-manager/01_registry.js");

    let clear = section(&recent, "function clearHistory()", "function moveFocus(");
    contains(&clear, "entries = [];", "Clear history empties the current list");
    contains(&clear, "save();", "Clear history persists the empty current scope");
    contains(&clear, "renderList();", "Clear history repaints the empty list");
    contains(&clear, "t(\"preview-recent-history-cleared\", \"Recent previews cleared. Files were not deleted.\")",
        "Clear history states files were not deleted");
    absent(&clear, "fetch(", "Clear history sends no file request");
    absent(&clear, "/api/files/delete", "Clear history deletes nothing");
    absent(&clear, "/api/files/remove", "Clear history removes nothing from Drive");
    contains(&recent, "empty.textContent = t(\"preview-recent-empty\", \"No recent previews yet.\");",
        "empty state is shown after clearing");

    contains(&html, "id=\"gbPreviewRecentPanel\"", "recent panel markup");
    contains(&html, "id=\"gbPreviewRecentClear\"", "Clear history control");
    contains(&html, "data-i18n=\"preview-recent-clear\"", "Clear history is localized");
    contains(&html, "id=\"gbPreviewRecentList\"", "recent list container");
    let recent_at = html.find("04_recent.js").map_or(usize::MAX, |value| value);
    let open_at = html.find("99_open.js").map_or(0, |value| value);
    assert!(
        recent_at < open_at,
        "preview.html loads recents before the window controller"
    );

    // Preview stays an internal contextual surface, never a launcher tile.
    let preview_entry = section(&registry, "app_internal(AppSpec {\n            id: \"preview\"", "app_always(AppSpec {\n            id: \"photos\"");
    contains(&preview_entry, "app_internal(AppSpec {", "Preview registry entry is internal");
    contains(&preview_entry, "id: \"preview\"", "Preview registry id");
    absent(&preview_entry, "app_always(", "Preview is not an always-visible launcher entry");
    absent(&preview_entry, "app(AppSpec {", "Preview is not a preview-mode launcher entry");
    contains(&window_registry, "{ id: \"preview\", title: \"Preview\", category: \"tools\", color: \"#0ea5e9\", hxGet: \"/suite/partials/preview.html\", width: 780, height: 640, internal: true,",
        "window-manager Preview entry stays internal");
}

#[test]
fn preview_recent_strings_exist_in_all_locale_catalogs() {
    for locale in LOCALES {
        let catalog = repo(&format!("botlib/locales/{locale}/apps.ftl"));
        for key in RECENT_KEYS {
            let prefix = format!("{key} = ");
            assert!(
                catalog.lines().any(|line| line.starts_with(&prefix) && line.len() > prefix.len()),
                "{locale} missing {key}"
            );
        }
        contains(
            &catalog,
            "preview-recent-unavailable = ",
            "localized unavailable message",
        );
        contains(
            &catalog,
            "preview-recent-history-cleared = ",
            "localized clear-history message",
        );
    }
}
