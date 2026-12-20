//! Offline Rust botcheck regression for #4489.
//!
//! Paper's toolbar previously bound every `[data-cmd]` in the document,
//! including its own slash-menu items and other apps' toolbars. Selecting
//! Table/Image in the slash menu therefore ran the command twice, and the
//! second slash cleanup rewrote `range.startContainer.textContent`, wiping
//! the paragraph and the freshly inserted table. The fix scopes the handlers
//! to the owning Paper window/toolbar/menu, saves and validates the original
//! slash range, and deletes only that trigger range in place.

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
fn paper_handlers_are_scoped_to_their_own_window() {
    let core = read("botui/ui/suite/paper/modules/01_paper_core.js");
    let toolbar = read("botui/ui/suite/paper/modules/02_paper_toolbar.js");

    require(
        &core,
        &[
            "function appScope(el)",
            "const moduleRoot = appScope(document.currentScript);",
            "function scopedById(id)",
            "function scopedQuery(selector)",
            "scopedById(\"editor-content\")",
            "scopedById(\"paper-title\")",
            "scopedById(\"slash-menu\")",
            "scopedById(\"ai-panel\")",
            "scopedById(\"paper-sidebar\")",
            "scopedById(\"save-status\")",
        ],
        "Paper core window scoping",
    );
    assert!(
        !core.contains("document.getElementById(\"editor-content\")"),
        "Paper core resolves the editor only through its owning window scope"
    );

    require(
        &toolbar,
        &[
            "const toolbar = query(\"#editor-toolbar\") || query(\".editor-toolbar\");",
            "toolbar.querySelectorAll(\"[data-cmd]\")",
            "if (slashMenu) {",
            "slashMenu.querySelectorAll(\".slash-item\")",
            "executeSlashCommand(this.dataset.cmd);",
            "if (cmd !== \"image\" && cmd !== \"link\") editor.focus();",
        ],
        "Paper toolbar/slash-menu scoping",
    );
    assert!(
        !toolbar.contains("queryAll(\"[data-cmd]\")"),
        "toolbar must not bind every [data-cmd] in the owning app/window"
    );
    assert!(
        !toolbar.contains("document.querySelectorAll(\"[data-cmd]\")"),
        "toolbar must not bind another app's buttons"
    );
    assert_eq!(
        toolbar.matches("executeSlashCommand(this.dataset.cmd)").count(),
        1,
        "the slash menu dispatches a click once"
    );
}

#[test]
fn slash_trigger_range_is_saved_validated_and_consumed_in_place() {
    let core = read("botui/ui/suite/paper/modules/01_paper_core.js");

    require(
        &core,
        &[
            "let slashTrigger = null;",
            "function caretTextPosition(range, root)",
            "function makeTextRange(node, start, end)",
            "function setRangeBounds(range, node, start, end)",
            "function selectionInsideEditor()",
            "startOffset: caret.offset - 1,",
            "endOffset: caret.offset,",
            "range: makeTextRange(caret.node, caret.offset - 1, caret.offset),",
            "function updateSlashFilter(range) {",
            "value.charAt(trigger.startOffset) !== \"/\"",
            "function consumeSlashTrigger(trigger) {",
            "if (!trigger || trigger.editor !== editor || !trigger.node ||",
            "!editor.contains(trigger.node)) return false;",
            "caretRange.deleteContents();",
            "node.nodeValue = nextValue;",
            "if (!consumeSlashTrigger(trigger)) return false;",
            "function executeSlashCommand(cmd) {",
            "case \"table\":",
            "insertTable();",
            "case \"image\":",
            "insertImage();",
            "GBModal.prompt(\"Image URL\", \"\", \"Insert image\"",
            "gbFormat(\"insertHTML\", `<img src=\"${safe}\" style=\"max-width: 100%;\">`);",
        ],
        "Paper slash trigger contract",
    );
    assert!(
        !core.contains("range.startContainer.textContent"),
        "slash cleanup never replaces a text node/paragraph wholesale"
    );
    assert!(
        !core.contains("slashPosition"),
        "the old offset-only slash state is gone"
    );
    assert!(
        core.contains("filter = value.slice(trigger.startOffset + 1, caret.offset);"),
        "the filter is measured from the saved slash start to the caret"
    );
}

#[derive(Debug, PartialEq)]
struct Consumed {
    text: String,
    caret: usize,
}

/// Mirrors `consumeSlashTrigger`: validate the original slash range and
/// remove only that range from the owning text node.
fn consume_slash(text: &str, start: usize, end: usize) -> Option<Consumed> {
    let chars: Vec<char> = text.chars().collect();
    if start >= chars.len() || chars[start] != '/' {
        return None;
    }
    if end < start + 1 || end > chars.len() {
        return None;
    }
    let removed: String = chars[start..end].iter().collect();
    if !removed.starts_with('/') {
        return None;
    }
    let mut next: Vec<char> = Vec::with_capacity(chars.len());
    next.extend_from_slice(&chars[..start]);
    next.extend_from_slice(&chars[end..]);
    Some(Consumed {
        text: next.into_iter().collect(),
        caret: start,
    })
}

#[test]
fn slash_trigger_consumption_preserves_prefix_and_suffix() {
    for (input, expected) in [
        ("Alpha target/ omega", "Alpha target omega"),
        ("/Alpha target omega", "Alpha target omega"),
        ("Alpha target omega/", "Alpha target omega"),
        ("/", ""),
        ("Alpha target/tab omega", "Alpha target omega"),
    ] {
        let slash = input.find('/').expect("fixture slash");
        let start = input[..slash].chars().count();
        let end = if input.contains("/tab") {
            start + 4
        } else {
            start + 1
        };
        let consumed = consume_slash(input, start, end).expect("valid slash trigger");
        assert_eq!(consumed.text, expected, "input {input:?}");
        assert_eq!(
            consumed.caret,
            start,
            "the caret stays where the slash trigger began"
        );
    }

    // Styled runs: only the owning text node changes; siblings/runs are left
    // exactly as they were.
    let prefix = "Alpha ";
    let strong_before = "target";
    let strong_after = " omega";
    let consumed = consume_slash(&format!("{strong_before}/"), strong_before.len(), strong_before.len() + 1)
        .expect("styled slash trigger");
    assert_eq!(consumed.text, strong_before);
    assert_eq!(format!("{prefix}{}{strong_after}", consumed.text), "Alpha target omega");

    // An invalid/stale range points at ordinary text and must not mutate it.
    assert_eq!(consume_slash("Alpha target omega", 6, 7), None);
    assert_eq!(consume_slash("", 0, 1), None);
    assert_eq!(consume_slash("/abc", 0, 8), None);

    // A second dispatch with the already-consumed trigger is a no-op, so the
    // paragraph and the first insertion are never touched twice.
    let first = consume_slash("Alpha target/ omega", 12, 13).expect("first dispatch");
    assert_eq!(first.text, "Alpha target omega");
    assert_eq!(consume_slash(&first.text, 12, 13), None);
}

#[test]
fn keyboard_dispatch_consumes_only_a_current_matching_trigger() {
    let runtime = rquickjs::Runtime::new().expect("QuickJS");
    let context = rquickjs::Context::full(&runtime).expect("Paper context");
    context.with(|ctx| {
        ctx.eval::<(), _>(r#"
            globalThis.window = globalThis;
            function classes(...initial) {
                const set = new Set(initial);
                return {contains: x => set.has(x), add: x => set.add(x), remove: x => set.delete(x)};
            }
            const items = ["h1", "table", "image"].map(cmd => ({
                classList: classes(), dataset: {cmd}, textContent: cmd, style: {},
                querySelector: () => null
            }));
            const menu = {
                classList: classes("hidden"), style: {}, querySelectorAll: () => items,
                querySelector: s => s.endsWith(".selected")
                    ? items.find(i => i.classList.contains("selected")) : items[0]
            };
            const node = {nodeType: 3};
            const on = {}, calls = [];
            const editor = {
                contains: n => n === node, addEventListener: (name, cb) => on[name] = cb,
                style: {setProperty() {}}, getAttribute: () => null, removeAttribute() {}
            };
            const document = {getElementById: id => id === "slash-menu" ? menu : null};
            const range = {startContainer: node};
            globalThis.getSelection = () => ({rangeCount: 1, getRangeAt: () => range});
            globalThis.gbFormat = (cmd, value) => calls.push([cmd, value]);
            globalThis.GBModal = {prompt: () => calls.push(["prompt"])};
            function input(text, offset) {
                node.nodeValue = text;
                range.startOffset = offset;
                on.input({});
            }
            function enter() { on.keydown({key: "Enter", preventDefault() {}}); }
        "#).expect("fixture");
        let core = read("botui/ui/suite/paper/modules/01_paper_core.js");
        ctx.eval::<(), _>(core.as_str()).expect("Paper script");
        ctx.eval::<(), _>(r#"
            __gbPaper.bindToolbar = ctx => globalThis.dispatch = ctx.executeSlashCommand;
            __gbPaper.init(editor);
            input("abc/xyz", 4);
            input("abc/xayz", 6);
            dispatch("table");
        "#).expect("caret moved into suffix");
        for (step, expected) in [
            ("", "abc/xayz|0"),
            ("input('/',1); input('/zz',3); enter()", "/zz|0"),
            ("input('/',1); input('/im',3); enter()", "|1"),
            ("input('/',1); on.keydown({key:'ArrowDown', preventDefault(){}}); enter()", "|2"),
            ("input('a/b',2); node.nodeValue='a/c'; dispatch('table')", "a/c|2"),
        ] {
            let expression = format!("{step}; node.nodeValue + '|' + calls.length");
            assert_eq!(ctx.eval::<String, _>(expression.as_str()).expect("dispatch"), expected, "{step}");
        }
        assert!(ctx.eval::<bool, _>(
            "calls[0][0] === 'prompt' && calls[1][0] === 'insertHTML' && calls[1][1].startsWith('<table')"
        ).expect("image and table dispatched once"));
    });
}
