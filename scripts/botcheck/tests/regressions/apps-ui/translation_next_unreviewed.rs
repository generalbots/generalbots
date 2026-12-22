//! Offline regression contracts for Translation issue #4497.
//!
//! "Next unreviewed" must navigate eligible segments by stable segment id,
//! re-evaluate eligibility after every review/re-render, never fall back to an
//! approved row, and disable itself with localized feedback when unavailable.

use std::fs;
use std::path::{Path, PathBuf};

const LOCALES: [&str; 10] = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];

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
fn next_unreviewed_tracks_segment_id_and_wraps_explicitly() {
    let render = read("botui/ui/suite/translation/modules/03_render.js");
    require(
        &render,
        &[
            "function syncReviewDraft(draft) {",
            "var key = draft && draft.id != null ? String(draft.id) : \"\";",
            "A.state.reviewSegmentId = null;",
            "row.getAttribute(\"data-segment-id\")",
            "var currentId = A.state.reviewSegmentId == null ? \"\" : String(A.state.reviewSegmentId);",
            "if (currentId !== \"\" && String(item.id) === currentId) currentIndex = item.index;",
            "if (!next && item.index > currentIndex) next = item;",
            "wrapped = currentIndex !== -1;",
            "next = eligible[0];",
            "A.state.reviewSegmentId = String(next.id);",
            "A.setStatus(A.t(\"translation-review-wrap\"), null);",
            "target.scrollIntoView({ block: \"center\", behavior: \"smooth\" });",
            "var target = box || next.row;",
            "if (box) box.focus({ preventScroll: true });",
            "(prefers-reduced-motion: reduce)",
            "target.scrollIntoView({ block: \"center\", behavior: \"instant\" });",
            "window.clearTimeout(highlightTimer);",
        ],
        "segment-id navigation",
    );
    assert!(
        !render.contains("|| rows[0]"),
        "next-unreviewed must never fall back to the first row"
    );
    let start = render
        .find("function nextUnreviewed()")
        .expect("nextUnreviewed exists");
    let end = render[start..]
        .find("\n  function renderAll()")
        .map(|offset| start + offset)
        .expect("nextUnreviewed ends before renderAll");
    let body = &render[start..end];
    assert!(
        body.contains("var rows = syncReview();"),
        "eligibility is re-evaluated on every activation"
    );
    assert!(
        !body.contains("rows[0]"),
        "the activation path cannot focus the first approved row"
    );
    let unavailable = body
        .find("if (!eligible.length) {")
        .map(|offset| &body[offset..])
        .expect("empty candidate branch");
    let unavailable = &unavailable[..unavailable.find("    }\n").unwrap_or(unavailable.len())];
    assert!(
        unavailable.contains("return;") && !unavailable.contains("focus"),
        "the unavailable branch announces completion without stealing focus"
    );
}

#[test]
fn next_unreviewed_reevaluates_differences_pending_and_disabled_state() {
    let render = read("botui/ui/suite/translation/modules/03_render.js");
    let run = read("botui/ui/suite/translation/modules/06_run.js");
    let state = read("botui/ui/suite/translation/modules/01_state.js");
    let html = read("botui/ui/suite/translation/translation.html");
    let init = read("botui/ui/suite/translation/modules/99_init.js");
    require(
        &render,
        &[
            "diffs.textContent && diffs.textContent.trim()",
            "badge.classList.contains(\"is-pending\")",
            "function emptyReviewKey() {",
            "if (!A.state.reviewHasDraft) return \"translation-review-empty\";",
            "if (!A.state.reviewHasSegments) return \"translation-segments-empty\";",
            "return \"translation-review-complete\";",
            "button.disabled = !hasCandidate;",
            "button.setAttribute(\"title\", reason);",
            "button.setAttribute(\"aria-label\", reason);",
            "if (hint) hint.textContent = reason;",
            "syncReviewDraft(draft);",
            "syncReview();",
            "syncReview: syncReview,",
        ],
        "eligibility and disabled feedback",
    );
    assert!(
        render.matches("syncReview();").count() >= 4,
        "renderSegments and nextUnreviewed keep the action state in sync"
    );
    require(
        &run,
        &["if (A.render && typeof A.render.syncReview === \"function\") A.render.syncReview();"],
        "stream patches refresh the review action",
    );
    require(
        &init,
        &["if (A.render && typeof A.render.syncReview === \"function\") A.render.syncReview();"],
        "initial render disables unavailable review action",
    );
    require(
        &state,
        &[
            "reviewDraftId: null,",
            "reviewSegmentId: null,",
            "reviewHasDraft: false,",
            "reviewHasSegments: false",
            "\"translation-review-complete\": \"Review complete. No unreviewed segments remain.\"",
            "\"translation-review-wrap\": \"End of review reached. Back to the first unreviewed segment.\"",
        ],
        "review navigation state and fallbacks",
    );
    require(
        &html,
        &[
            "id=\"trNextUnreviewed\"",
            "type=\"button\"",
            "aria-describedby=\"trNextUnreviewedHint\"",
            "id=\"trNextUnreviewedHint\"",
            "role=\"status\" aria-live=\"polite\"",
        ],
        "review action hint",
    );
}

#[test]
fn next_unreviewed_supports_keyboard_activation() {
    let events = read("botui/ui/suite/translation/modules/04_events.js");
    require(
        &events,
        &[
            "function activateNextUnreviewed() {",
            "on(\"trNextUnreviewed\", \"click\", activateNextUnreviewed);",
            "on(\"trNextUnreviewed\", \"keydown\", function (event) {",
            "if (event.key !== \"Enter\" && event.key !== \" \") return;",
            "if (event.repeat) return;",
            "event.preventDefault();",
            "activateNextUnreviewed();",
        ],
        "keyboard activation",
    );
}

#[test]
fn next_unreviewed_strings_are_in_all_ten_catalogs() {
    for locale in LOCALES {
        let catalog = read(&format!("botlib/locales/{locale}/translation.ftl"));
        for key in ["translation-review-complete", "translation-review-wrap"] {
            let prefix = format!("{key} = ");
            let value = catalog
                .lines()
                .find_map(|line| line.strip_prefix(&prefix))
                .unwrap_or_else(|| panic!("{locale} catalog is missing {key}"));
            assert!(!value.trim().is_empty(), "{locale} key {key} is empty");
        }
    }
}
