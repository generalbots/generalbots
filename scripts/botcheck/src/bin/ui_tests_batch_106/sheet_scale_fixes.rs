use super::support::{between, locale_catalog, ordered, read, require_text, LOCALES};
use regex::Regex;

const WIN_CACHE: &str = "botui/ui/suite/sheet/js/modules-sheet-advanced/46_window_cache.js";
const GRID_RENDER: &str = "botui/ui/suite/sheet/js/constants/03_grid_render.js";
const SHEET_HTML: &str = "botui/ui/suite/sheet/sheet.html";
const A11Y: &str = "botui/ui/suite/sheet/js/constants/03a_grid_a11y.js";
const SHEET_API: &str = "botui/ui/suite/sheet/js/constants/05_sheet_api.js";
const GRID_EDITING: &str = "botui/ui/suite/sheet/js/constants/04_grid_editing.js";
const BOOT: &str = "botui/ui/suite/sheet/js/constants/06_boot.js";
const VALIDATION_EDITOR: &str =
    "botui/ui/suite/sheet/js/modules-sheet-advanced/09_validation_editor.js";
const UNDO: &str = "botui/ui/suite/sheet/js/modules-sheet-advanced/04_undo.js";
const SHEET_KEYS: &str = "botui/ui/suite/sheet/js/modules-sheet-advanced/04a_undo_keys.js";

fn contains(rel: &str, needle: &str, message: &str) {
    let src = read(rel);
    assert!(
        src.contains(needle),
        "{message} <{needle}> in {rel}"
    );
}

#[test]
fn window_cache_negotiates_etag_reuses_304_caps_lru_and_installs() {
    let cache_src = read(WIN_CACHE);

    require_text(&cache_src, "function getWindow(range, ctx) {", "windowed reader is shipped");
    require_text(&cache_src, "function touch(key, entry) {", "LRU touch helper is shipped");
    require_text(&cache_src, "function installPrefetch() {", "getRange wrapper installer is shipped");
    require_text(
        &cache_src,
        "window.SheetWindowCache = {",
        "public window-cache hook is shipped",
    );

    let cap_rx = match Regex::new("var MAX_ENTRIES = (\\d+);") {
        Ok(rx) => rx,
        Err(error) => {
            assert!(false, "bad regex: {error}");
            return;
        }
    };
    let cap = match cap_rx.captures(&cache_src).and_then(|caps| caps.get(1)).and_then(|m| m.as_str().parse::<usize>().ok()) {
        Some(value) => value,
        None => {
            assert!(false, "MAX_ENTRIES must be a fixed integer cap");
            return;
        }
    };
    assert!(cap <= 40, "LRU cap must stay <= 40, found <{cap}>");

    let get_window = between(
        &cache_src,
        "  function getWindow(range, ctx) {",
        "  function invalidate(ctx) {",
        "getWindow",
    );
    require_text(
        &get_window,
        "headers[\"If-None-Match\"] = prior.etag;",
        "a cached ETag must be sent as If-None-Match",
    );
    require_text(
        &get_window,
        "\"/window?range=\"",
        "the bounded /window endpoint must be requested, not /range",
    );
    require_text(
        &get_window,
        "if (response && response.status === 304) {",
        "304 Not Modified must be handled distinctly",
    );

    let reuse = between(
        &get_window,
        "if (response && response.status === 304) {",
        "if (!response || !response.ok) return null;",
        "304 reuse span",
    );
    require_text(&reuse, "touch(key, prior);", "a 304 must refresh the entry's LRU position");
    require_text(&reuse, "cells: prior.cells,", "a 304 must reuse the cached cell body");
    require_text(&reuse, "version: prior.version,", "a 304 must reuse the cached version");
    require_text(&reuse, "etag: prior.etag,", "a 304 must reuse the cached ETag");
    require_text(&reuse, "fromCache: true", "a 304 hit must be marked as coming from the cache");

    let touch = between(
        &cache_src,
        "  function touch(key, entry) {",
        "  function parseA1(ref) {",
        "touch helper",
    );
    require_text(&touch, "remove(key);", "touch must re-insert to move a key to the LRU tail");
    require_text(&touch, "while (cache.size > MAX_ENTRIES || retainedBytes > maxBytes) {", "eviction must run whenever the cap is exceeded");
    require_text(&touch, "remove(cache.keys().next().value);", "eviction must drop the oldest insertion-order key");

    let install = between(
        &cache_src,
        "  function installPrefetch() {",
        "  window.SheetWindowCache = {",
        "installPrefetch",
    );
    assert!(
        install.contains("var original = api.getRange;")
            && install.contains("wrapped.__gbWindowPrefetch = true;")
            && install.contains("api.getRange = wrapped;"),
        "the getRange wrapper must be installed idempotently"
    );
    require_text(
        &install,
        "return original.call(api, startRow, startCol, endRow, endCol, ctx);",
        "the untouched /range original must remain the fallback",
    );
    require_text(
        &cache_src,
        "ensureInstalled: installPrefetch,",
        "defensive installer hook is exported",
    );
    require_text(
        &cache_src,
        "installPrefetch();",
        "module self-installs when loaded last",
    );

    let html = read(SHEET_HTML);
    require_text(
        &html,
        "<script src=\"/suite/sheet/js/modules-sheet-advanced/46_window_cache.js\"></script>",
        "window cache is loaded from an absolute /suite path",
    );
    ordered(
        &html,
        "js/constants/05_sheet_api.js",
        "js/modules-sheet-advanced/46_window_cache.js",
        "window cache must load after SheetAPI so self-install wraps getRange",
    );

    let render = read(GRID_RENDER);
    let init = between(
        &render,
        "  VirtualGrid.init = function (host) {",
        "  VirtualGrid.renderHeaders = function () {",
        "VirtualGrid.init",
    );
    require_text(
        &init,
        "if (window.SheetWindowCache && typeof window.SheetWindowCache.ensureInstalled === \"function\") {",
        "VirtualGrid.init must guard on the installer hook",
    );
    require_text(
        &init,
        "window.SheetWindowCache.ensureInstalled();",
        "VirtualGrid.init must install the prefetch",
    );
    ordered(
        &init,
        "window.SheetWindowCache.ensureInstalled();",
        "this.requestRange();",
        "installation must precede the first viewport read",
    );
}

#[test]
fn update_cell_refusals_are_typed_and_every_edit_path_rolls_back_and_announces() {
    let api_src = read(SHEET_API);
    let up = between(
        &api_src,
        "    updateCell: function (ref, value, ctx) {",
        "    evaluateFormula: function (formula, ctx) {",
        "updateCell",
    );
    require_text(&up, "if (r.ok) return r.json();", "the raw success JSON shape must stay unchanged");
    require_text(
        &up,
        "const out = { ok: false };",
        "a non-2xx reply must become a discriminated failure",
    );
    require_text(
        &up,
        "if (body && typeof body.error === \"string\") out.error = body.error;",
        "the guardrail's server message must be carried in out.error",
    );
    require_text(&up, "return out;", "the failure object must be returned to every caller");
    require_text(
        &up,
        "}).catch(function () { return { ok: false }; });",
        "an unparseable error body must still be a typed failure",
    );
    ordered(
        &up,
        "if (r.ok) return r.json();",
        "const out = { ok: false };",
        "success must be checked before the failure branch",
    );

    let editing = read(GRID_EDITING);
    let blur = between(
        &editing,
        "  VirtualGrid.onCellBlur = function (e) {",
        "  VirtualGrid.onCellKeyDown = function (e) {",
        "onCellBlur",
    );
    require_text(
        &blur,
        "D.SheetAPI.updateCell(ref, val, self.instance || self).then(function (res) {",
        "cell blur must go through updateCell",
    );
    require_text(&blur, "if (res && res.success) {", "cell blur must keep its success path");
    require_text(
        &blur,
        "cell.textContent = origVal;",
        "cell blur must restore the old cell text on refusal",
    );
    require_text(
        &blur,
        "const message = (res && res.error) || tr(\"status-error\", \"Error\");",
        "cell blur must surface the server message via the i18n fallback",
    );

    let boot = read(BOOT);
    let commit = between(
        &boot,
        "      var commitFormula = function () {",
        "      formulaInput.addEventListener(\"keydown\", function (e) {",
        "commitFormula",
    );
    require_text(
        &commit,
        "return commitCellEdit(ref, val, { inst: inst, grid: g, formulaInput: formulaInput });",
        "formula bar must go through the shared awaitable commit",
    );
    let commit_cell = between(
        &boot,
        "  function commitCellEdit(ref, value, options) {",
        "  D.commitCell = commitCellEdit;",
        "commitCellEdit",
    );
    require_text(
        &commit_cell,
        "result.ok === false || result.success === false",
        "the shared commit must branch on the refusal discriminant",
    );
    require_text(
        &commit_cell,
        "formulaInput.value = outcome.before;",
        "the shared commit must restore the old value on refusal",
    );
    require_text(
        &commit_cell,
        "message = commitText(\"sheet-cell-update-failed\"",
        "the shared commit must surface a user-safe refusal message",
    );

    let validation = read(VALIDATION_EDITOR);
    let dropdown = between(
        &validation,
        "    function commit() {",
        "    sel.addEventListener(\"change\", commit);",
        "dropdown commit",
    );
    require_text(
        &dropdown,
        "const req = a.updateCell(ref, val);",
        "dropdown must go through updateCell",
    );
    require_text(
        &dropdown,
        "if (!res || res.ok !== false) return;",
        "dropdown must branch on the refusal discriminant",
    );
    assert!(
        dropdown.contains("if (before) g.cells.set(key, before);")
            && dropdown.contains("else g.cells.delete(key);"),
        "dropdown must restore the old cached cell on refusal"
    );
    require_text(
        &dropdown,
        "if (node.isConnected) node.textContent = oldText;",
        "dropdown must restore the old visible text on refusal",
    );
    require_text(
        &dropdown,
        "const message = res.error || tr(\"status-error\", \"Error\");",
        "dropdown must surface the server message via the i18n fallback",
    );

    for (rel, src) in [
        (GRID_EDITING, &editing),
        (BOOT, &boot),
        (VALIDATION_EDITOR, &validation),
    ] {
        require_text(
            src,
            "if (window.sheetNotify) window.sheetNotify(message, true);",
            &format!("{rel} must show the refusal in the error toast"),
        );
        assert!(
            src.contains("grid.announce(message, true);")
                && src.contains("document.querySelector(\".sheet-a11y-live\")"),
            "{rel} announce helper must target the live region"
        );
        require_text(
            src,
            "window.gbT(key, fallback)",
            &format!("{rel} tr helper must route labels through gbT"),
        );
    }
    let a11y = read(A11Y);
    assert!(
        a11y.contains("this.a11yLive.className = \"sheet-a11y-live\";")
            && a11y.contains("this.a11yLive.setAttribute(\"role\", \"status\");")
            && a11y.contains("this.a11yLive.setAttribute(\"aria-live\", \"polite\");"),
        "the grid must ship the role=status / aria-live=polite live region"
    );
    for (rel, needle) in [
        (GRID_EDITING, "announce(self, message);"),
        (BOOT, "announce(grid, message);"),
        (VALIDATION_EDITOR, "announce(g, message);"),
    ] {
        contains(rel, needle, "refusal must be announced");
    }
}

#[test]
fn undo_never_records_refused_edit_and_reuses_status_error_key() {
    let keys = read(SHEET_KEYS);
    let wrap = between(
        &keys,
        "    writer.updateCell = function (ref, value) {",
        "  /** Undo/redo buttons plus the edit wrap",
        "undo updateCell wrapper",
    );
    require_text(
        &wrap,
        "const res = orig.apply(writer, [ref, value].concat(rest));",
        "the undo wrapper must delegate the full argument list to the real updateCell",
    );
    require_text(
        &wrap,
        "guardrail refusal resolves with {ok:false}.",
        "the refusal contract must be documented at the recording site",
    );
    assert!(
        wrap.contains("res.then(function (result) {")
            && wrap.contains("if (result && result.ok === false && !result.queued) return;"),
        "a refusal must short-circuit before any undo entry is pushed"
    );
    require_text(
        &wrap,
        "pushEntry(\"Edit\", oldSnap, newSnap, owner);",
        "successful edits must still be recorded as undoable",
    );
    ordered(
        &wrap,
        "if (result && result.ok === false && !result.queued) return;",
        "pushEntry(\"Edit\", oldSnap, newSnap, owner);",
        "the refusal guard must precede pushEntry",
    );

    let server_literals = ["Recalculation refused", "recalculation memory budget exceeded", "too many dependent formulas"];
    let guarded = [SHEET_API, GRID_EDITING, BOOT, VALIDATION_EDITOR, UNDO, SHEET_KEYS, WIN_CACHE];
    for rel in guarded {
        let src = read(rel);
        for literal in server_literals {
            assert!(!src.contains(literal), "{rel} must receive the guardrail text via res.error, no hardcoded <{literal}>");
        }
    }
    let editing = read(GRID_EDITING);
    let boot = read(BOOT);
    let validation = read(VALIDATION_EDITOR);
    require_text(&editing, "tr(\"status-error\", \"Error\")", "cell edit reuses status-error");
    require_text(&boot, "commitText(\"sheet-cell-update-failed\"", "formula bar surfaces a user-safe refusal");
    require_text(&validation, "tr(\"status-error\", \"Error\")", "dropdown reuses status-error");

    let rx = match Regex::new("(?m)^status-error\\s*=\\s*(\\S.*)$") {
        Ok(rx) => rx,
        Err(error) => {
            assert!(false, "bad regex: {error}");
            return;
        }
    };
    let mut values: Vec<String> = Vec::new();
    for loc in LOCALES {
        let rel = format!("botlib/locales/{loc}/common.ftl");
        let catalog = locale_catalog(loc, "common.ftl");
        let value = match rx.captures(&catalog) {
            Some(caps) => match caps.get(1) {
                Some(m) => m.as_str().trim().to_string(),
                None => String::new(),
            },
            None => String::new(),
        };
        assert!(
            !value.is_empty(),
            "{rel} must define status-error on its own line with a non-empty value"
        );
        values.push(value);
    }
    assert_eq!(values.len(), 8, "all 8 catalogs must define status-error");
    let mut distinct: Vec<&str> = Vec::new();
    for value in &values {
        if !distinct.iter().any(|seen| *seen == value.as_str()) {
            distinct.push(value.as_str());
        }
    }
    assert!(
        distinct.len() >= 2,
        "status-error must be genuinely translated, found <{}>",
        values.join(" | ")
    );
}
