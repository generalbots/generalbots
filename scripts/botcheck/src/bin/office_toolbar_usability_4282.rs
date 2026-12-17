//! Offline Rust contract checks for #4282 (Office toolbar usability epic).
//!
//! These tests audit source contracts only: no browser, server, Node, Python
//! or build process is started. They guard the cross-app command identity that
//! makes a toolbar trigger traceable across views and the shared overflow menu.

use std::fs;
use std::path::{Path, PathBuf};

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn read(relative: &str) -> String {
    let path = repo_root().join(relative);
    fs::read_to_string(&path)
        .unwrap_or_else(|error| panic!("read {}: {error}", path.display()))
}

fn line_count(source: &str) -> usize {
    source.lines().count()
}

fn section<'a>(source: &'a str, start: &str, end: &str) -> &'a str {
    let start_pos = source
        .find(start)
        .unwrap_or_else(|| panic!("missing source marker {start:?}"));
    let tail = &source[start_pos..];
    let end_pos = tail.find(end).unwrap_or(tail.len());
    &tail[..end_pos]
}

#[test]
fn toolbar_metadata_resolves_stable_command_ids_from_declarative_controls() {
    let command = read("botui/ui/suite/js/toolbar-command.js");
    let stable = section(&command, "function stableIdOf(el)", "function labelFor(el)");
    assert!(
        command.contains("function stableIdOf(el)"),
        "shared metadata exposes one stable command id resolver"
    );
    for attr in [
        "\"data-gb-command\"",
        "\"data-command-id\"",
        "\"data-action\"",
        "\"data-group-action\"",
        "\"data-gb-color-for\"",
        "\"data-view\"",
        "\"data-verb\"",
        "\"data-i18n-aria-label\"",
        "\"data-i18n-title\"",
        "\"data-i18n\"",
        "\"onclick\"",
    ] {
        assert!(
            stable.contains(attr),
            "stableIdOf accepts the declarative {attr} source"
        );
    }
    assert!(
        stable.contains("var direct = attr(el, \"data-gb-command\") || attr(el, \"data-command-id\");")
            && stable.contains("if (el && el.id) return textOf(el.id);"),
        "element ids remain the stable fallback after explicit command ids"
    );
    let label = section(&command, "function labelFor(el)", "function sourceIdOf(el)");
    assert!(
        label.contains("var registration = registryFor(stableIdOf(el));"),
        "label lookup keeps the shared registry fallback when the catalogue is missing"
    );
    assert!(
        label.contains("var fallback = registration.tooltip || registration.fallback || registration.labelKey || \"\";"),
        "registered commands keep an English fallback accessible name"
    );
    assert!(
        command.contains("var id = stableIdOf(el);"),
        "overflow metadata uses the shared resolver for every control"
    );
    assert!(
        command.contains("stableIdOf: stableIdOf,"),
        "apps can audit command identity with the same resolver"
    );
    assert!(
        line_count(&command) <= 450,
        "toolbar-command.js stays below the 450-line cap"
    );
}

#[test]
fn toolbar_overflow_keeps_stable_command_and_source_identity() {
    let command = read("botui/ui/suite/js/toolbar-command.js");
    let source = section(&command, "function sourceIdOf(el)", "function isStorageField(el)");
    assert!(
        command.contains("function sourceIdOf(el)"),
        "shared metadata derives a stable source id"
    );
    for attr in [
        "\"data-gb-color-for\"",
        "\"data-action\"",
        "\"data-group-action\"",
        "\"data-view\"",
        "\"data-verb\"",
        "\"data-i18n-title\"",
        "\"onclick\"",
    ] {
        assert!(source.contains(attr), "sourceIdOf accepts {attr}");
    }
    assert!(
        command.contains("sourceIdOf: sourceIdOf,"),
        "apps can audit source identity with the same resolver"
    );
    let overflow = read("botui/ui/suite/js/toolbar-overflow.js");
    assert!(
        overflow.contains("entry.setAttribute(\"data-command-id\", meta.id);"),
        "overflow rows carry the stable command id"
    );
    assert!(
        overflow.contains("TC.sourceIdOf ? TC.sourceIdOf(meta.el)")
            && overflow.contains("entry.setAttribute(\"data-source-id\""),
        "overflow rows carry the source control identity"
    );
    assert!(
        overflow.contains("dispatchCommand(meta.el);"),
        "the overflow row dispatches the owning control, not a detached copy"
    );
    assert!(
        line_count(&command) <= 450,
        "toolbar-command.js stays below the 450-line cap"
    );
    assert!(
        line_count(&overflow) <= 450,
        "toolbar-overflow.js stays below the 450-line cap"
    );
}

#[test]
fn office_and_mail_controls_declare_stable_identity_attributes() {
    let canvas = read("botui/ui/suite/canvas/canvas.html");
    for action in [
        "group", "ungroup", "lock", "front", "back", "duplicate", "delete", "chat",
    ] {
        let needle = format!("data-group-action=\"{action}\"");
        assert!(
            canvas.contains(&needle),
            "Canvas toolbar action {action} keeps its stable declarative id"
        );
    }

    let plan = read("botui/ui/suite/plan/plan.html");
    for view in ["kanban", "gantt", "list"] {
        let needle = format!("data-view=\"{view}\"");
        assert!(
            plan.contains(&needle),
            "Plan view trigger {view} keeps its stable declarative id"
        );
    }

    let designer = read("botui/ui/suite/designer.html");
    for direction in ["left", "center", "right", "top", "middle", "bottom"] {
        let needle = format!("data-i18n-title=\"designer-align-{direction}\"");
        assert!(
            designer.contains(&needle),
            "Designer align action {direction} keeps a localized stable identity"
        );
    }

    let sheet = read("botui/ui/suite/sheet/sheet.html");
    for target in ["fillColorBtn", "textColorBtn"] {
        let needle = format!("data-gb-color-for=\"{target}\"");
        assert!(
            sheet.contains(&needle),
            "Sheet colour trigger keeps source id {target}"
        );
    }

    let slides = read("botui/ui/suite/slides/slides.html");
    for target in ["slTextColor", "slFillColor"] {
        let needle = format!("data-gb-color-for=\"{target}\"");
        assert!(
            slides.contains(&needle),
            "Slides colour trigger keeps source id {target}"
        );
    }

    let mail = read("botui/ui/suite/mail/partials/05_compose_toolbar.html");
    let registered = mail.matches("data-gb-command=").count();
    assert!(
        registered >= 8,
        "Mail compose toolbar keeps its registered command ids (found {registered})"
    );
}

#[test]
fn shared_toolbar_modules_keep_local_assets_and_audit_surface() {
    for path in [
        "botui/ui/suite/js/toolbar-command.js",
        "botui/ui/suite/js/toolbar-overflow.js",
    ] {
        let source = read(path);
        assert!(
            !source.contains("http://") && !source.contains("https://"),
            "{path} keeps local-only assets"
        );
        assert!(
            line_count(&source) <= 450,
            "{path} stays below the 450-line cap"
        );
    }
    let command = read("botui/ui/suite/js/toolbar-command.js");
    assert!(
        command.contains("metaOf: metaOf,"),
        "toolbar metadata still exposes metaOf for command outcome checks"
    );
    let overflow = read("botui/ui/suite/js/toolbar-overflow.js");
    assert!(
        overflow.contains("metrics: metrics,"),
        "toolbar overflow still exposes metrics for focused-trigger checks"
    );
}
