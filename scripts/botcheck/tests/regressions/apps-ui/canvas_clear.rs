//! Offline regression contracts for Canvas issue #4480.
//!
//! Clear must await the shared modal, keep the originating board and
//! revision intact while the dialog is pending, ignore repeated clicks,
//! and only clear/save after an explicit confirmation on the same board.

use std::fs;
use std::path::{Path, PathBuf};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .expect("repository root")
}

fn read(path: &str) -> String {
    fs::read_to_string(root().join(path))
        .unwrap_or_else(|error| panic!("cannot read {path}: {error}"))
}

fn require(source: &str, needles: &[&str], label: &str) {
    for needle in needles {
        assert!(
            source.contains(needle),
            "{label}: missing contract {needle:?}"
        );
    }
}

#[test]
fn clear_waits_for_confirmation_and_guards_the_originating_board() {
    let html = read("botui/ui/suite/canvas/canvas.html");
    let tools = read("botui/ui/suite/canvas/modules/03_canvas_tools.js");
    let clear = read("botui/ui/suite/canvas/modules/03b_canvas_clear.js");

    let tools_at = html
        .find("modules/03_canvas_tools.js")
        .expect("canvas loads 03_canvas_tools.js");
    let clear_at = html
        .find("modules/03b_canvas_clear.js")
        .expect("canvas loads 03b_canvas_clear.js");
    let export_at = html
        .find("modules/04_canvas_export_api.js")
        .expect("canvas loads 04_canvas_export_api.js");
    assert!(tools_at < clear_at && clear_at < export_at, "clear module loads after tools and before the API wrapper");

    assert!(
        !tools.contains("confirm((window.gbT"),
        "clear no longer treats the modal Promise as a boolean"
    );
    require(
        &tools,
        &[
            "C.clearCanvas = function clearCanvas() {",
            "return C.requestClearCanvas.apply(C, arguments);",
            "return Promise.resolve(false);",
        ],
        "03_canvas_tools clear delegate",
    );

    require(
        &clear,
        &[
            "var pendingClear = null;",
            "if (pendingClear) return Promise.resolve(false);",
            "if (!Array.isArray(C.elements) || !C.elements.length) return Promise.resolve(false);",
            "if (!window.GBModal || typeof window.GBModal.confirm !== \"function\") return Promise.resolve(false);",
            "var snapshot = captureBoard();",
            "answer = window.GBModal.confirm(clearMessage());",
            "Promise.resolve(answer).then(function (confirmed) {",
            "if (confirmed !== true) return false;",
            "if (!sameBoard(snapshot)) return false;",
            "applyClear();",
            "return true;",
            "pendingClear = request.then(function (cleared) {",
            "pendingClear = null;",
            "window.gbT(\"canvas-clear-confirm\", \"Clear all elements?\")",
        ],
        "pending/async clear contract",
    );
    assert!(
        !clear.contains("||{confirm"),
        "clear never falls back to a native confirmation"
    );

    require(
        &clear,
        &[
            "function captureBoard() {",
            "root: root,",
            "host: boardHost(root),",
            "canvas: C.canvas,",
            "elements: C.elements,",
            "elementsJson: serialize(C.elements || []),",
            "layersJson: serialize(C.layers || []),",
            "activeLayerId: C.activeLayerId,",
            "historyLength: history.length,",
            "historyIndex: C.historyIndex,",
            "historyEntry: history[C.historyIndex],",
            "path: context.path,",
            "bucket: context.bucket,",
            "name: nameEl ? String(nameEl.value || \"\") : \"\",",
            "project: String((window.__gbAppParams__ && window.__gbAppParams__.project) || \"\"),",
            "search: typeof window.location !== \"undefined\" && window.location ? String(window.location.search || \"\") : \"\"",
            "function sameBoard(snapshot) {",
            "if (root !== snapshot.root) return false;",
            "if (root && root.isConnected === false) return false;",
            "if (snapshot.root && snapshot.root.isConnected === false) return false;",
            "if (boardHost(root) !== snapshot.host) return false;",
            "if (snapshot.host && snapshot.host.isConnected === false) return false;",
            "if (C.canvas !== snapshot.canvas) return false;",
            "if (context.path !== snapshot.path || context.bucket !== snapshot.bucket) return false;",
            "if (C.historyIndex !== snapshot.historyIndex || history.length !== snapshot.historyLength) return false;",
            "if (history[C.historyIndex] !== snapshot.historyEntry) return false;",
            "if (C.elements !== snapshot.elements) return false;",
            "if (serialize(C.elements || []) !== snapshot.elementsJson) return false;",
            "if (serialize(C.layers || []) !== snapshot.layersJson) return false;",
            "if (C.activeLayerId !== snapshot.activeLayerId) return false;",
            "if ((nameEl ? String(nameEl.value || \"\") : \"\") !== snapshot.name) return false;",
            "if (String((window.__gbAppParams__ && window.__gbAppParams__.project) || \"\") !== snapshot.project) return false;",
            "if ((typeof window.location !== \"undefined\" && window.location ? String(window.location.search || \"\") : \"\") !== snapshot.search) return false;",
        ],
        "originating board and revision guard",
    );

    require(
        &clear,
        &[
            "function applyClear() {",
            "C.elements = [];",
            "C.selectedElement = null;",
            "C.selectedElements.clear();",
            "C.isDrawing = false;",
            "if (typeof C.saveHistory === \"function\") C.saveHistory();",
            "if (typeof C.redraw === \"function\") C.redraw();",
        ],
        "single clear mutation",
    );
    assert_eq!(
        clear.matches("C.saveHistory()").count(),
        1,
        "the cleared drawing is pushed to history exactly once"
    );
    assert_eq!(
        clear.matches("applyClear();").count(),
        1,
        "clear mutation exists only in the confirmed branch"
    );
}

#[test]
fn bridges_only_persist_after_a_confirmed_clear() {
    let project = read("botui/ui/suite/canvas/modules/05_project_draw.js");
    require(
        &project,
        &[
            "function syncClear() {",
            "if (!origClear) return Promise.resolve(false);",
            "var result = origClear.apply(this, arguments);",
            "return Promise.resolve(result).then(function (cleared) {",
            "if (cleared !== false) saveProjectDraw();",
            "return cleared;",
        ],
        "project bridge waits for clear result",
    );
    assert!(
        !project.contains("if (origClear) origClear();\n        saveProjectDraw();"),
        "project bridge no longer saves an empty drawing while the dialog is pending"
    );

    let drive = read("botui/ui/suite/canvas/modules/06_drive_draw.js");
    require(
        &drive,
        &[
            "function isPromiseLike(value) {",
            "if (isPromiseLike(result)) {",
            "return result.then(function (cleared) {",
            "if (cleared !== false && driveFileOpen()) saveDriveDraw();",
            "return cleared;",
            "window.clearCanvas = function canvasClearHandler() {",
            "var handler = window._canvasApp && window._canvasApp.clearCanvas;",
            "return handler.apply(window._canvasApp, arguments);",
        ],
        "drive bridge waits for clear result and header routes through it",
    );
}

#[test]
fn clear_confirmation_key_is_present_in_shipped_locale_catalogs() {
    // `fr`, `de`, `ja` and `zh-CN` are documented partial catalogues
    // (`botlib/locales/README.md`) that fall back to the English `gbT` fallback;
    // every catalogue shipping the canvas copy carries the clear confirmation.
    let locales = ["en", "it", "ru", "pt-BR", "es", "ko"];
    for locale in locales {
        let catalog = read(&format!("botlib/locales/{locale}/ui-apps-runtime.ftl"));
        assert!(
            catalog.contains("canvas-clear-confirm ="),
            "{locale} catalog is missing canvas-clear-confirm"
        );
    }
}
