//! Offline Canvas text-tool regressions for issue #4482.
//! Run the shipped text/history methods in QuickJS alongside the catalog checks.

use std::fs;
use std::path::{Path, PathBuf};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn read(relative: &str) -> String {
    let path = root().join(relative);
    fs::read_to_string(&path).unwrap_or_else(|error| panic!("cannot read {relative}: {error}"))
}

fn between<'a>(source: &'a str, start: &str, end: &str, reason: &str) -> &'a str {
    let after = source
        .split_once(start)
        .unwrap_or_else(|| panic!("{reason}: missing start `{start}`"))
        .1;
    after
        .split_once(end)
        .unwrap_or_else(|| panic!("{reason}: missing end `{end}`"))
        .0
}

#[test]
fn first_label_undo_restores_the_exact_pre_prompt_board() {
    let runtime = rquickjs::Runtime::new().expect("QuickJS runtime");
    let context = rquickjs::Context::full(&runtime).expect("QuickJS context");
    context.with(|ctx| {
        ctx.eval::<(), _>("globalThis.window = { _canvasApp: {} };").expect("window");
        ctx.eval::<(), _>(include_str!("../../../../../botui/ui/suite/canvas/modules/03_canvas_tools.js"))
            .expect("Canvas tools");
        let result = ctx.eval::<bool, _>(r#"
            const board = window._canvasApp;
            board.redraw = function () {};
            board.hideElementProperties = function () {};
            [[], [{id: 1, type: "rectangle"}]].every(function (initial) {
                board.elements = initial;
                board.history = [];
                board.historyIndex = -1;
                const before = JSON.stringify(initial);
                const prompt = {elements: initial, x: 15, y: 35, fontSize: 18};
                board.applyTextPrompt(prompt, null);
                board.applyTextPrompt(prompt, " ");
                if (board.history.length || JSON.stringify(board.elements) !== before) return false;
                board.applyTextPrompt(prompt, "Ação日本🚀");
                const after = JSON.stringify(board.elements);
                board.undo();
                if (JSON.stringify(board.elements) !== before) return false;
                board.redo();
                return JSON.stringify(board.elements) === after && after.includes("Ação日本🚀");
            })
        "#).expect("prompt and history");
        assert!(result, "one Undo and Redo must round-trip the first accepted label");
    });
}

#[test]
fn drive_save_and_reopen_use_utf8_and_require_acknowledgement() {
    let drive = read("botui/ui/suite/canvas/modules/06_drive_draw.js");
    assert!(drive.contains("new TextEncoder().encode(text)"));
    assert!(drive.contains("content: encodeDraw(content)"));
    assert!(drive.contains("new TextDecoder(\"utf-8\", { fatal: true }).decode(bytes)"));
    assert!(drive.contains("text = decodeDraw(d.content)"));
    assert!(!drive.contains("content: btoa(content)"));
    let write = between(&drive, "function writeDraw(", "if (!f.bucket", "save acknowledgement");
    let order = write.find("result.success !== true").zip(write.find("__setCanvasPath(path)"));
    assert!(matches!(order, Some((ack, saved)) if ack < saved));
}

#[test]
fn escape_is_allowed_in_the_prompt_input_without_bypassing_keyboard_guards() {
    let modal = read("botui/ui/suite/js/gb-modal.js");
    let keydown = between(&modal, "var onKeydown = function (event)", "dialog.onKeydown = onKeydown", "modal");
    assert!(keydown.contains("event.key === \"Escape\" && dialog.input && event.target === dialog.input"));
    assert!(keydown.contains("commandAllowed(event, { dialog: true, editor: !!promptEscape })"));
    assert!(keydown.contains("cancel(dialog)"));
}

#[test]
fn text_prompt_waits_for_a_string_before_creating_an_element() {
    let state = read("botui/ui/suite/canvas/modules/01_canvas_state_events.js");
    let tools = read("botui/ui/suite/canvas/modules/03_canvas_tools.js");

    let branch = between(
        &state,
        "} else if (C.currentTool === \"text\") {",
        "} else if (C.currentTool === \"image\") {",
        "text mouse-up branch",
    );
    for required in [
        "elements: C.elements",
        "layer: C.activeLayerId",
        "x: C.startX",
        "y: C.startY",
        "fontSize: C.fontSize",
        "base: base",
        "window.gbT(\"canvas-text-prompt\", \"Text content:\")",
        "if (result && typeof result.then === \"function\")",
        "result.then(finish, function () { return null; });",
        "finish(result);",
        "return;",
    ] {
        assert!(branch.contains(required), "text prompt branch missing `{required}`");
    }
    for forbidden in [
        "C.elements.push",
        "C.saveHistory",
        "text.length",
        "text: text",
        ".then(function",
    ] {
        assert!(
            !branch.contains(forbidden),
            "text prompt branch must not create or serialize before resolving: `{forbidden}`"
        );
    }

    let helper = between(
        &tools,
        "C.applyTextPrompt = function applyTextPrompt(context, value) {",
        "C.saveHistory = function saveHistory() {",
        "text prompt helper",
    );
    for required in [
        "if (!context || C.elements !== context.elements) return null;",
        "if (typeof value !== \"string\") return null;",
        "var text = value.trim();",
        "if (!text) return null;",
        "finiteNumber(context.fontSize",
        "var width = finiteNumber(glyphs * fontSize * 0.6, fontSize * 0.6);",
        "if (!(width > 0)) width = fontSize * 0.6;",
        "var height = finiteNumber(fontSize * 1.4, 25.2);",
        "if (!(height > 0)) height = 25.2;",
        "x: finiteNumber(context.x, 0),",
        "y: finiteNumber(context.y, 0),",
        "text: text,",
        "layer: context.layer !== undefined ? context.layer : C.activeLayerId,",
        "C.elements.push(element);",
        "if (typeof C.saveHistory === \"function\") C.saveHistory();",
        "if (typeof C.redraw === \"function\") C.redraw();",
    ] {
        assert!(helper.contains(required), "text prompt helper missing `{required}`");
    }
    for forbidden in ["text: value", "text === \"\"", "width: glyphs"] {
        assert!(
            !helper.contains(forbidden),
            "text prompt helper must reject/validate prompt values: `{forbidden}`"
        );
    }
}

#[test]
fn text_prompt_catalog_entry_exists_in_every_locale() {
    for locale in ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"] {
        let catalog = read(&format!("botlib/locales/{locale}/suite-canvas.ftl"));
        let value = catalog
            .lines()
            .find_map(|line| line.strip_prefix("canvas-text-prompt = "))
            .map(str::trim)
            .unwrap_or("");
        assert!(!value.is_empty(), "{locale} is missing canvas-text-prompt");
    }
}
