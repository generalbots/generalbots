//! Offline Rust regression for issue #4505: closing and reopening the Editor
//! window must mount a fresh, root-scoped explorer/editor lifecycle without
//! duplicate declarations or stacked wrappers, and must clean up on close.
//! Source/catalog inspection only; no browser, server, Node or Python.

use std::fs;
use std::path::{Path, PathBuf};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn read(relative: &str) -> String {
    let path = root().join(relative);
    fs::read_to_string(&path).unwrap_or_else(|error| panic!("read {relative}: {error}"))
}

fn contains(source: &str, needle: &str, label: &str) {
    assert!(source.contains(needle), "missing {label}: expected {needle:?}");
}

#[test]
fn editor_window_lifecycle_is_loaded_before_the_boot_script() {
    let page = read("botui/ui/suite/editor.html");
    let runtime_at = page
        .find("editor/modules/00_editor_runtime.js")
        .expect("editor runtime module is loaded");
    let boot_at = page
        .find("editor/modules/03_editor_boot_vibe.js")
        .expect("editor boot module is loaded");
    assert!(runtime_at < boot_at, "the lifecycle runtime loads before boot");
    for script in [
        "01_editor_magic.js",
        "02_editor_save_csv.js",
        "editor-inline-monaco.js",
        "03_editor_boot_vibe.js",
        "entity-chat-app.js",
        "03b_editor_diff.js",
        "03c_editor_nav.js",
        "offline-draft.js",
        "04_editor_changes.js",
        "04b_editor_navigation.js",
        "06_editor_surface.js",
        "05_editor_save.js",
        "editor-ask.js",
    ] {
        assert!(page.contains(script), "editor.html must load {script}");
    }
    let runtime = read("botui/ui/suite/editor/modules/00_editor_runtime.js");
    for needle in [
        "GBEditorRuntime",
        "resolveRoot",
        "scriptRoot",
        "onCleanup",
        "trackTimeout",
        "trackInterval",
        "cleanupEntry",
        "\"gb-window-close\"",
        "window.clearTimeout(id)",
        "window.clearInterval(id)",
        "removeEventListener",
    ] {
        contains(&runtime, needle, "runtime cleanup");
    }
}

#[test]
fn vibe_boot_is_repeatable_root_scoped_and_does_not_wrap_save() {
    let boot = read("botui/ui/suite/editor/modules/03_editor_boot_vibe.js");
    assert!(
        !boot.contains("let monacoEditorInstance"),
        "the repeatable boot script must not declare a global lexical Monaco variable"
    );
    assert!(
        !boot.contains("__driveSaveEditorFile"),
        "reopening must not wrap the previous saveEditorFile implementation"
    );
    assert!(
        !boot.contains("saveEditorFile = function"),
        "reopening must not assign a new saveEditorFile wrapper"
    );
    for needle in [
        "GBEditorRuntime",
        "RT.mount(root)",
        "RT.onCleanup",
        "root && root.__monacoEditorInstance",
        "showProjectError",
        "editor-project-load-failed",
        "action-retry",
        "data-editor-project-retry",
        "vibeLoadTree",
        "root.__gbEditorVibeSave",
        "root.__vibeSetActiveFile",
        "RT.listen(root, document, \"gb:vibe-app-refresh\"",
    ] {
        contains(&boot, needle, "repeatable Vibe boot");
    }
    assert!(
        boot.contains("seq !== treeRequestSeq") || boot.contains("treeRequestSeq"),
        "tree requests are sequenced per mounted root"
    );
    for line in boot.lines() {
        let trimmed = line.trim_start();
        assert!(
            !trimmed.starts_with("let ") && !trimmed.starts_with("const "),
            "lexical declarations inside the IIFE only: {trimmed}"
        );
    }
}

#[test]
fn changes_and_save_state_are_per_window_and_dispose_cleanly() {
    let changes = read("botui/ui/suite/editor/modules/04_editor_changes.js");
    for needle in [
        "instances",
        "instanceForScope",
        "activeInstance",
        "onInstance",
        "setProjectIdForRoot",
        "openFileForRoot",
        "if (isDirty(buffer)) persistDraft(buffer, true);",
        "gbBeforeClose",
        "flushDrafts",
        "window.clearTimeout(draftTimers[path])",
        "pendingOpens[key]",
        "projectId()) + \"\\u0000\"",
        "openNavigation",
        "navigation !== openNavigation",
        "if (buffers[path]) { activate(path, entry.line); return; }",
        "rememberPosition",
        "restorePosition",
        "rememberCaret",
        "closest(\".editor-diff-line\")",
        "aria-keyshortcuts\", \"Alt+ArrowDown",
        "aria-keyshortcuts\", \"Alt+Shift+C",
    ] {
        contains(&changes, needle, "per-window buffer manager");
    }

    let save = read("botui/ui/suite/editor/modules/05_editor_save.js");
    assert!(
        !save.contains("window.saveEditorFile = function"),
        "save must not stack wrappers on window.saveEditorFile"
    );
    for needle in [
        "E.saveBuffer = saveBuffer;",
        "buffer.savePromise",
        "buffer.saveQueued",
        "saveBuffer(buffer, queuedForce)",
        "E.persistDraft(buffer);",
        "E.clearDraft(buffer)",
        "var submittedValue = buffer.value;",
        "var submittedPath = buffer.path;",
        "var submittedProject = buffer.project || E.projectId();",
        "body: JSON.stringify({ path: submittedPath, content: submittedValue })",
        "buffer.saved = submittedValue;",
        "var stillCurrent = buffer.value === submittedValue;",
        "Saved. Newer edits remain unsaved.",
        "Save failed: {error}. Your draft is kept.",
    ] {
        contains(&save, needle, "save contract");
    }
    for needle in [
        "changes.boot(root)",
        "GBEditorRuntime.scriptRoot",
    ] {
        contains(&save, needle, "per-root save boot");
    }
}

#[test]
fn surface_and_standalone_monaco_dispose_their_root_resources() {
    let surface = read("botui/ui/suite/editor/modules/06_editor_surface.js");
    for needle in [
        "surfaces",
        "scopeOf",
        "createSurface",
        "disposeSurface",
        "RT.onCleanup(scope",
        "surface.editor.dispose()",
        "surface.editorDisposables",
        "surface.resizeObserver.disconnect()",
        "removeEventListener",
        "surface.cleanups",
        "function bindToolbar(surface)",
        "window.GBEditorSurface",
    ] {
        contains(&surface, needle, "per-window Monaco surface");
    }
    let inline = read("botui/ui/suite/editor-inline-monaco.js");
    for needle in [
        "disposeMonacoRoot",
        "root.__monacoEditorInstance",
        "root.__monacoContentDisposable",
        "RT.onCleanup",
        "instance.dispose()",
        "GBEditorSurface.handlesProjectEditor(root)",
        "GBEditorSurface.enhance(window.monaco, root)",
    ] {
        contains(&inline, needle, "standalone Monaco lifecycle");
    }
    let ask = read("botui/ui/suite/editor/editor-ask.js");
    for needle in [
        ".editor-file-pane:not([hidden]) .editor-file-textarea",
        "container.__gbEditorAskMounted",
        "handle.dispose",
        "RT.onCleanup",
        "instanceFor(root)",
    ] {
        contains(&ask, needle, "root-scoped ask assistant");
    }
    let chat = read("botui/ui/suite/js/entity-chat-app.js");
    for needle in [
        "function onDocumentKeydown",
        "document.removeEventListener(\"keydown\", onDocumentKeydown)",
        "dispose: function ()",
        "button.removeEventListener(\"click\", onButtonClick)",
    ] {
        contains(&chat, needle, "assistant panel disposal");
    }
}

#[test]
fn window_params_are_scoped_per_window() {
    let deep = read("botui/ui/suite/js/window-manager/06_deeplinks.js");
    contains(&deep, "__gbWindowParams", "deep-link per-window params");
    contains(&deep, "launchBody.__gbWindowParams = launchParams;", "body params stored");
    let menu = read("botui/ui/suite/js/window-manager/05_start_menu.js");
    contains(&menu, "__gbWindowParams = {}", "fresh launcher launch clears window params");
}

#[test]
fn project_load_failure_copy_is_localized_in_all_ten_catalogs() {
    let keys = ["editor-project-load-failed", "editor-workspace-empty"];
    for locale in ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"] {
        let catalog = read(&format!("botlib/locales/{locale}/suite-system.ftl"));
        for key in keys {
            let marker = format!("\n{key} = ");
            let occurrences = catalog.matches(marker.as_str()).count();
            assert!(occurrences >= 1, "{locale} is missing {key}");
            assert_eq!(occurrences, 1, "{locale} defines {key} more than once");
        }
    }
}
