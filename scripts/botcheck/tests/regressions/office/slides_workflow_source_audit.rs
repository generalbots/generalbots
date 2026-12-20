//! Regression coverage for #4197, #4200 and #4202. Checks local deck editing, delivery and presentation workflows.

use std::fs;
use std::path::PathBuf;

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(|path| path.parent())
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."))
}

fn read(rel: &str) -> String {
    fs::read_to_string(repo_root().join(rel))
        .unwrap_or_else(|error| panic!("could not read {rel}: {error}"))
}

fn require(source: &str, needle: &str, label: &str) {
    assert!(source.contains(needle), "{label}: missing {needle:?}");
}

fn reject(source: &str, needle: &str, label: &str) {
    assert!(!source.contains(needle), "{label}: unexpected {needle:?}");
}

#[test]
fn local_deck_metadata_and_capture_contracts() {
    let init = read("botui/ui/suite/slides/modules/99_init.js");
    require(
        &init,
        "function abortPendingOpenRequest()",
        "new opens cancel a stale import",
    );
    require(
        &init,
        "abortPendingOpenRequest();\n  hideOpenProgress();",
        "blank deck clears the previous open progress",
    );
    require(
        &init,
        "localOnlyObjects: [],",
        "new/open deck clears previous local-only object warnings",
    );
    require(
        &init,
        "var warningText = warningParts.join(' · ');",
        "header keeps import notice and local-only warnings together",
    );
    require(
        &init,
        "el.dataset.previewId",
        "thumb previews keep stable element ids during capture",
    );
    require(
        &init,
        "thumbByIndex[thumbIndex] = thumbs[t];",
        "deck capture follows every available slide preview",
    );
    require(
        &init,
        "var count = Math.max(1, totalRaw || 0, maxThumbIndex + 1, currentIndex + 1);",
        "windowed rail total drives capture length",
    );
    require(
        &init,
        "if (meta.id && meta.persisted === true) return false;",
        "a persisted server deck is not local after a transient save failure",
    );
}

#[test]
fn save_close_target_and_stale_generation_contracts() {
    let close = read("botui/ui/suite/slides/modules/01b_save_close.js");
    require(
        &close,
        "function validDeckId(id)",
        "current/new ids are refused as durable deck ids",
    );
    require(
        &close,
        "var persistEpoch = 0;",
        "persistence generation invalidates stale saves",
    );
    require(
        &close,
        "if (epoch !== persistEpoch) {\n          return { ok: false, cancelled: true, reason: \"stale\" };",
        "stale save result is cancelled without touching the new deck",
    );
    require(
        &close,
        "if (persistInFlight === task) persistInFlight = null;",
        "an old save cannot clear a newer in-flight save",
    );
    require(
        &close,
        "if (typeof pointDeckAt === \"function\") pointDeckAt(savedId);",
        "a saved local deck is rebound to its durable target",
    );
    require(
        &close,
        "(!meta && state.notPersisted) ||",
        "only a legacy missing meta treats a refused save as local-only",
    );
    reject(
        &close,
        "nextPersistInFlight",
        "obsolete persistence variable",
    );
}

#[test]
fn export_toolbar_and_form_contracts() {
    let toolbar = read("botui/ui/suite/slides/modules/08_toolbar.js");
    require(
        &toolbar,
        "function validId(value)",
        "export resolves only real deck ids",
    );
    require(
        &toolbar,
        "if (ensure) {\n      gbSlidesSetExportProgress(form,",
        "export always flushes or asks for a save destination",
    );
    require(
        &toolbar,
        "gbSlidesReportExportFailure(form,\n            (result && result.message) || gbSlidesExportFailureMessage(result, format));",
        "direct export failures are announced too",
    );
    let form = read("botserver/crates/botslides/src/ui_fragments/toolbar/slide_forms.rs");
    require(
        &form,
        "\"markdown\" => \"md\".to_string(),",
        "export form normalizes markdown format selection",
    );
    require(
        &form,
        "v.as_str()\n                    .and_then(|text| text.trim().parse::<u64>().ok())",
        "notes form accepts string slide indexes",
    );
    let export = read("botserver/crates/botslides/src/handlers/export.rs");
    require(
        &export,
        "load_presentation_by_id(drive, &user_id, requested_id)",
        "export loads the trimmed deck id",
    );
    require(
        &export,
        "let req_format = req.format.trim().to_ascii_lowercase();",
        "export normalizes the requested format",
    );
    for code in [
        "slides_export_unsaved",
        "slides_export_not_found",
        "slides_export_read_failed",
        "slides_export_unavailable",
    ] {
        require(&export, code, "typed export error code");
    }
}

#[test]
fn files_browser_and_object_badge_contracts() {
    let files = read("botui/ui/suite/slides/modules/04c_sidebar_files.js");
    require(
        &files,
        "title.textContent = t(\"slides-open-drive\", \"Open from Drive\");\n    if (list) list.appendChild(title);",
        "drive picker renders one heading and tolerates missing list",
    );
    let heading_count = files
        .matches("title.textContent = t(\"slides-open-drive\", \"Open from Drive\")")
        .count();
    assert_eq!(heading_count, 1, "drive picker must not duplicate its heading");
    require(
        &files,
        "var result = window.GBModal.confirm(t(\"slides-delete-confirm\"",
        "delete supports both callback and promise modal contracts",
    );
    require(
        &files,
        "else handleListError(filesPanel(), response);",
        "delete failures are surfaced instead of swallowed",
    );
    let om = read("botui/ui/suite/slides/modules/48_om_canvas.js");
    require(
        &om,
        "if (layer) {\n      updateLocalBadge(layer);",
        "existing object layers refresh the badge",
    );
}

#[test]
fn delivery_state_and_console_contracts() {
    let state = read("botui/ui/suite/slides/modules/51_delivery_state.js");
    require(
        &state,
        "if (target && typeof target === \"object\") {\n      if (target.key) return String(target.key);",
        "slideKey resolves object targets",
    );
    require(
        &state,
        "function keyForTarget(target)",
        "notes fall back to the stable key on object targets",
    );
    require(
        &state,
        "Object.keys(params).forEach(function (name) {",
        "delivery fallback translation substitutes parameters",
    );
    let console = read("botui/ui/suite/slides/modules/52_delivery_console.js");
    require(
        &console,
        "if (!ok || !lastGood) return;\n        if (D.deck() !== deck || D.revision() !== revision) return;",
        "console preload callbacks reject stale decks",
    );
    require(
        &console,
        "if (lastGood.key !== info.key || info.key !== currentKey) return;",
        "current preview rejects a stale scene",
    );
    require(
        &console,
        "var wanted = nextInfoFor(lastGood);\n          if (!wanted || wanted.key !== info.key || wanted.index !== infoIndex) return;",
        "next preview rejects a superseded next slide",
    );
    require(
        &console,
        "loadNotes(info);\n    paintCommitted();",
        "console notes update before repainting the bound field",
    );
    require(
        &console,
        "strictRevision: true,",
        "console navigation rejects revision changes",
    );
}

#[test]
fn shows_sections_rehearsal_and_preshow_contracts() {
    let shows = read("botui/ui/suite/slides/modules/53_delivery_shows.js");
    require(
        &shows,
        "if (!canvasKey || !info.key || String(canvasKey) === String(info.key)) return canvas;",
        "live scene never comes from a mismatched stable slide key",
    );
    require(
        &shows,
        "if (!/^\\d+$/.test(parts[i])) return { order: [], invalid: true };",
        "custom show order rejects mixed numeric tokens",
    );
    let rehearsal = read("botui/ui/suite/slides/modules/56_delivery_rehearsal.js");
    require(
        &rehearsal,
        "function targetKeys() { return rehearsal().targetKeys || {}; }",
        "rehearsal exposes stable target keys",
    );
    require(
        &rehearsal,
        "data.rehearsal.targetKeys[key] = value;",
        "rehearsal targets are stored by stable slide key",
    );
    require(
        &rehearsal,
        "data.rehearsal.actualKeys[recordedKey] =",
        "rehearsal timings are stored by stable slide key",
    );
    require(
        &rehearsal,
        "if (mediaType === \"image\") return;",
        "pre-show summary does not warn about supported image media",
    );
    require(
        &rehearsal,
        "Object.prototype.hasOwnProperty.call(supported, type)",
        "transition support uses own properties",
    );
    require(
        &rehearsal,
        "function timingPresent(value)",
        "empty timing objects do not trigger warnings",
    );
}

#[test]
fn presenter_and_touch_stale_contracts() {
    let init = read("botui/ui/suite/slides/modules/59_delivery_init.js");
    require(
        &init,
        "if (!ok || !P.active || P.loadingKey !== info.key) return;",
        "presenter preload paints the initial or pending slide",
    );
    require(
        &init,
        "P.loadingKey = \"\";",
        "presenter clears the pending paint marker",
    );
    require(
        &init,
        "strictRevision: true,",
        "presenter navigation rejects revision changes",
    );
    let touch = read("botui/ui/suite/slides/modules/99_present_touch.js");
    require(
        &touch,
        "if (info.index !== pendingTarget.index || keyMismatch) {\n        pendingTarget = null;",
        "touch rejects and clears a mismatched pending target",
    );
    require(
        &touch,
        "D.preloadScene(info, function (ok) {",
        "touch paints a preloaded scene instead of staying stale",
    );
    require(
        &touch,
        "if (current && current.index === info.index && current.key === info.key &&",
        "touch goTo verifies the current deck identity",
    );
    let presenter = read("botserver/crates/botslides/src/handlers/presenter.rs");
    require(
        &presenter,
        "let presentation_id = req.presentation_id.trim();",
        "presenter start trims and validates the deck id",
    );
    require(
        &presenter,
        "code\": \"slides_present_unsaved\"",
        "local deck presenter start is a typed refusal",
    );
    require(
        &presenter,
        "Some(value) if !value.trim().is_empty() => match value.trim().parse::<usize>()",
        "presenter notes rejects malformed explicit slide indexes",
    );
    let notes = read("botui/ui/suite/slides/modules/91c_present_notes_review.js");
    require(
        &notes,
        "if (!isCurrent(snapshot)) { stale(snapshot); return; }",
        "notes review discards stale responses",
    );
}
