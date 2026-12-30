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
        "editor-inline.js",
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
    assert!(!page.contains("editor-inline-monaco.js"));
    assert!(!page.contains("vendor/vs"));
    assert!(!page.contains("monaco-script"));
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
        !boot.contains("let gbEditorInstance"),
        "the repeatable boot script must not declare a global lexical editor variable"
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
        "root && root.__gbEditorInstance",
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
fn surface_and_standalone_editor_dispose_their_root_resources() {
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
        "surface.engineApi",
        "editor-file-surface",
        "onDidChangeContent",
        "onDidChangeSelection",
        "onDidScroll",
    ] {
        contains(&surface, needle, "per-window editor surface");
    }
    assert!(!surface.contains("monaco"), "surface uses the local editor engine");
    let inline = read("botui/ui/suite/editor-inline.js");
    for needle in [
        "disposeEditorRoot",
        "root.__gbEditorInstance",
        "root.__gbEditorContentDisposable",
        "RT.onCleanup",
        "instance.dispose()",
        "GBEditorSurface.handlesProjectEditor(root)",
        "GBEditorSurface.enhance(window.GBEditorEngine, root)",
        "gbLoadEditorEngine",
    ] {
        contains(&inline, needle, "standalone editor lifecycle");
    }
    assert!(!inline.contains("monaco"), "standalone editor uses the local engine");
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

#[test]
fn local_editor_engine_replaces_vendored_monaco_bundle() {
    let vendor = root().join("botui/ui/suite/js/vendor/vs");
    assert!(!vendor.exists(), "the vendored Monaco tree must be removed");
    let engine_dir = root().join("botui/ui/suite/editor/vendor");
    let mut files = Vec::new();
    let mut bytes = 0u64;
    for entry in fs::read_dir(&engine_dir).expect("editor vendor directory") {
        let entry = entry.expect("editor vendor entry");
        let path = entry.path();
        assert!(path.is_file(), "editor vendor holds files only");
        assert!(
            !path.to_string_lossy().ends_with(".min.js"),
            "the local engine ships unminified source"
        );
        bytes += entry.metadata().expect("editor vendor metadata").len();
        files.push(path.file_name().expect("file name").to_string_lossy().into_owned());
    }
    assert!(files.len() <= 8, "local engine stays a small set of files: {files:?}");
    assert!(bytes < 64 * 1024, "local engine stays below 64 KiB, got {bytes}");
    for required in [
        "editor-engine.js",
        "editor-engine.css",
        "editor-engine-highlight.js",
        "editor-engine-model.js",
        "editor-engine-loader.js",
    ] {
        assert!(files.iter().any(|name| name == required), "missing {required}");
    }
    let engine = read("botui/ui/suite/editor/vendor/editor-engine.js");
    for needle in [
        "GBEditorEngine",
        "onDidChangeContent",
        "onDidChangeSelection",
        "onDidScroll",
        "addCommand",
        "getPositionAt",
        "getOffsetAt",
        "setSelection",
        "revealLineInCenter",
        "trigger",
        "CtrlCmd+Z",
        "CtrlCmd+Shift+Z",
        "insertText",
    ] {
        contains(&engine, needle, "local editor engine API");
    }
    assert!(!engine.to_lowercase().contains("monaco"));
    let highlighter = read("botui/ui/suite/editor/vendor/editor-engine-highlight.js");
    for needle in ["highlight", "languageForPath", "\"keyword\"", "\"string\"", "\"comment\""] {
        contains(&highlighter, needle, "local syntax highlighter");
    }
    let engine_css = read("botui/ui/suite/editor/vendor/editor-engine.css");
    for needle in [".gb-editor-surface", ".gb-hl-keyword", ".gb-hl-string", ".gb-hl-comment"] {
        contains(&engine_css, needle, "local editor theme");
    }
    let surface = read("botui/ui/suite/editor/modules/06_editor_surface.js");
    let page = read("botui/ui/suite/editor.html");
    let adapter = page.find("06_editor_adapter.js").expect("buffer adapter script");
    let view = page.find("06_editor_surface.js").expect("project editor script");
    assert!(adapter < view, "the buffer adapter must load before the editor surface");
    contains(&surface, "surface.engineApi.languageForPath(buffer.path)", "shared file language detection");
    for binding in ["CtrlCmd+S", "Alt+ArrowDown", "Alt+ArrowUp", "Alt+Shift+C"] {
        contains(&surface, binding, "surface command binding");
    }
    let boot = read("botui/ui/suite/editor/modules/03_editor_boot_vibe.js");
    contains(&boot, "/suite/editor/vendor/editor-engine-loader.js", "editor boot loader");
    contains(&boot, "gbLoadEditorEngine", "shared editor loader");
    assert!(!boot.contains("window.monaco"));
    assert!(!boot.contains("vendor/vs"));
    let partial = read("botui/ui/suite/partials/editor.html");
    contains(&partial, "/suite/editor/vendor/editor-engine-loader.js", "partial editor loader");
    assert!(!partial.contains("vendor/vs"));
    let legacy = read("botui/ui/suite/js/editor.js");
    contains(&legacy, "GBEditorEngine", "legacy editor uses local engine");
    assert!(!legacy.contains("window.require"));
    assert!(!legacy.contains("monaco"));
    let vibe = read("botui/ui/suite/vibe/dialog-code/02_editor_engine.js");
    for needle in ["loadEditorEngine", "showEditorFor", "GBEditorEngine", "onDidChangeContent"] {
        contains(&vibe, needle, "Vibe code dialog engine adapter");
    }
    assert!(!vibe.contains("monaco"));
    assert!(!root().join("botui/ui/suite/vibe/dialog-code/02_monaco.js").exists());
    let vibe_editor = read("botui/ui/suite/vibe/dialog-code/01_editor.js");
    contains(&vibe_editor, "vibeEditorHost", "Vibe code dialog host");
    let vibe_register = read("botui/ui/suite/vibe/dialog-code/99_register.js");
    contains(&vibe_register, "showEditorFor", "Vibe dialog renders engine");
    assert!(!vibe_register.contains("monaco"));
}
