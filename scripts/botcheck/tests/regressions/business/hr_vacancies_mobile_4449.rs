//! Offline Botcheck contracts for HR vacancies mobile issue #4449.

use std::fs;
use std::path::{Path, PathBuf};

const LOCALES: [&str; 10] = [
    "en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN",
];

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

fn require(source: &str, needle: &str, label: &str) {
    assert!(source.contains(needle), "{label}: missing {needle:?}");
}

fn require_before(source: &str, first: &str, second: &str, label: &str) {
    let first_at = source.find(first).unwrap_or_else(|| panic!("{label}: missing {first:?}"));
    let second_at = source.find(second).unwrap_or_else(|| panic!("{label}: missing {second:?}"));
    assert!(first_at < second_at, "{label}: {first:?} must load before {second:?}");
}

#[test]
fn vacancy_cards_and_pipeline_fit_the_hr_frame() {
    let html = read("botui/ui/suite/hr/hr.html");
    require(&html, "/suite/hr/hr-recruitment.css?v=2", "mobile stylesheet linked");
    require(&html, "/suite/hr/hr-frame.css?v=6", "frame stylesheet cache busted");
    require_before(
        &html,
        "/suite/hr/modules/04a_recruitment_modal.js?",
        "/suite/hr/modules/04_recruitment.js?",
        "dialog helper loads before recruitment",
    );

    let frame = read("botui/ui/suite/hr/hr-frame.css");
    let apps = read("botui/ui/suite/js/gb-frame-apps.js");
    require(&apps, r#"content: ".hr-frame-content""#, "HR registers its content pane");
    let shared = read("botui/ui/suite/css/gb-frame.css");
    require(
        &shared,
        ".gb-frame > .gb-frame-content {\n  grid-column: 2;",
        "shared desktop frame places content beside the rail",
    );
    require(&frame, "min-width: 0;", "frame content can shrink");
    require(&frame, "overflow-y: auto;", "frame content still scrolls vertically");
    require(&frame, "overflow-x: hidden;", "frame content cannot swipe horizontally");
    require(
        &frame,
        ".hr-app.gb-frame > .hr-frame-content > *",
        "frame children stay within the pane",
    );

    let css = read("botui/ui/suite/hr/hr-recruitment.css");
    require(&css, "container-type: inline-size;", "HR owns an inline-size container");
    require(&css, "container-name: hr;", "HR container is named");
    require(&css, "#panel-recruitment {", "recruitment panel is scoped");
    require(&css, "overflow-x: hidden;", "recruitment panel does not scroll sideways");
    require(&css, "flex-wrap: wrap;", "vacancy card row wraps");
    require(&css, "overflow-wrap: anywhere;", "long titles and references break");
    require(&css, ".job-list > .job-card .job-meta {", "vacancy metadata is targeted");
    require(&css, ".job-card .job-actions {", "vacancy actions are grouped");
    require(&css, "justify-content: flex-start;", "actions align within stacked cards");
    require(
        &css,
        "@container hr (max-width: 600px)",
        "card stacks from the frame width, not only the viewport",
    );
    require(&css, "flex-direction: column;", "narrow card stacks its column");
    require(&css, "min-height: 44px;", "primary touch targets stay 44px");
    require(&css, "box-shadow: var(--id-focus);", "keyboard focus stays visible");

    let recruitment = read("botui/ui/suite/hr/modules/04_recruitment.js");
    require(&recruitment, "hr-vacancy-view-details", "View action names its vacancy");
    require(
        &recruitment,
        "aria-label=\"${escAttr(viewLabel)}\"",
        "View button carries the localized vacancy label",
    );
    require(
        &recruitment,
        "type=\"button\" class=\"btn-outline btn-view\"",
        "View does not submit a form",
    );
    require(&recruitment, "hr-vacancy-candidates", "candidate count is localized");
    require(&recruitment, "status-unavailable", "missing count shows unavailable");
}

#[test]
fn vacancy_dialog_stays_reachable_and_returns_to_the_list() {
    let modal = read("botui/ui/suite/hr/modules/04a_recruitment_modal.js");
    require(&modal, "scrollHostFor(origin)", "dialog remembers the list scroll owner");
    require(&modal, "scroller.scrollTop = savedScroll;", "close restores list position");
    require(&modal, "returnFocus", "dialog remembers the opening control");
    require(&modal, "preventScroll: true", "focus return keeps the list position");
    require(&modal, "window.visualViewport", "dialog follows the software keyboard");
    require(&modal, "viewport.offsetTop", "visual viewport top is honored");
    require(&modal, "viewport.height", "visual viewport height is honored");
    require(&modal, "'resize', syncViewport", "keyboard resize resyncs the dialog");
    require(&modal, "'scroll', syncViewport", "visual viewport scroll resyncs the dialog");
    require(&modal, "event.key === 'Escape'", "Escape closes the dialog");
    require(&modal, "event.key !== 'Tab'", "focus stays inside the dialog");
    require(&modal, "scrollIntoView", "focused fields stay visible above the keyboard");
    require(&modal, "data-hr-modal-close", "cancel and close controls are wired");

    let recruitment = read("botui/ui/suite/hr/modules/04_recruitment.js");
    require(
        &recruitment,
        "returnFocus: document.getElementById('postJobBtn')",
        "vacancy dialog returns focus to Post Job",
    );
    require(&recruitment, "returnFocus: origin", "details dialog returns to its View button");
    require(&recruitment, "setAttribute('aria-invalid', 'true')", "invalid field is announced");
    require(&recruitment, "removeAttribute('aria-invalid')", "editing clears invalid state");
    require(&recruitment, "event.preventDefault()", "submit never reloads the page");
    require(&recruitment, "submit.disabled = true;", "submit guards duplicate writes");
    require(&recruitment, "submit.disabled = false;", "failed validation allows retry");
    assert!(
        !recruitment.contains("form.reset()"),
        "validation must preserve entered vacancy text"
    );
    assert!(
        !recruitment.contains("titleInput.value = ''"),
        "validation must keep the typed title"
    );

    let css = read("botui/ui/suite/hr/hr-recruitment.css");
    require(&css, "height: 100dvh;", "dialog tracks the dynamic viewport height");
    require(&css, "max-height: 100%;", "dialog sheet stays within the viewport");
    require(&css, "overflow-y: auto;", "dialog body scrolls internally");
    require(&css, "[data-hr-dialog] .modal .form-group .form-actions {\n  position: static;",
        "nested actions scroll independently of the sticky footer");
    require(&css, "position: sticky;", "dialog actions remain reachable");
    require(&css, "bottom: 0;", "dialog actions stick to the visible bottom");
    require(&css, "env(safe-area-inset-bottom)", "dialog respects the safe area");
    require(
        &css,
        ".modal-overlay .modal :is(button, input, select, textarea):focus-visible",
        "dialog controls keep visible focus",
    );

    let publication = read("botui/ui/suite/hr/modules/04_recruitment_public.js");
    require(
        &publication,
        "document.querySelectorAll('#jobList .btn-view')",
        "publication editor can restore focus to the selected vacancy",
    );
    require(
        &publication,
        "button.getAttribute('data-id') === String(id)",
        "focus restoration matches the selected vacancy rather than list order",
    );
    require(
        &publication,
        "{ returnFocus: returnFocus }",
        "publication editor gives its selected vacancy back focus on close",
    );
}

#[test]
fn candidate_review_keeps_private_narrow_layout_and_decisions() {
    let candidates_css = read("botui/ui/suite/hr/hr-candidates.css");
    require(&candidates_css, "@media (max-width:900px)", "existing narrow candidate layout stays");
    require(&candidates_css, "grid-template-columns:1fr", "candidate layout folds to one column");
    require(&candidates_css, ".hr-candidate-card", "private candidate card is styled");

    let css = read("botui/ui/suite/hr/hr-recruitment.css");
    require(&css, ".job-list > .hr-candidate-card", "shared job card cannot flatten candidate review");
    require(&css, "flex-direction: column;", "candidate card stays a column");
    require(
        &css,
        "@container hr (max-width: 900px)",
        "candidate pane folds by frame width",
    );
    require(&css, ".hr-candidate-detail {", "candidate detail surface is scoped");
    require(&css, "position: static;", "candidate detail does not stick on narrow frames");
    require(&css, ".hr-candidate-head {", "candidate head wraps independently");
    require(
        &css,
        ".hr-candidate-detail-actions .hr-candidate-action {",
        "candidate review actions can shrink",
    );
    require(
        &css,
        "#panel-recruitment button:focus-visible",
        "candidate and vacancy controls keep visible focus",
    );

    let candidates = read("botui/ui/suite/hr/modules/04_candidates.js");
    require(&candidates, "(reviewsDenied ? '' : reviewForm(person))", "permission state hides decisions");
    require(&candidates, "hr-review-restricted", "restricted review state is explained");
    require(&candidates, "hr-review-save", "review save remains available");
    require(&candidates, "data-hr-reason", "private reason stays in the review form");
    assert!(
        !candidates.contains("localStorage") && !candidates.contains("sessionStorage"),
        "candidate review notes stay out of browser storage"
    );

    let actions = read("botui/ui/suite/hr/modules/07_candidate_actions.js");
    require(&actions, "selectedId", "selected candidate survives rotation");
    require(&actions, "function reselect()", "selection is restored after render");
    require(&actions, "function canDecide()", "review decisions keep role checks");
    require(&actions, "restrictedProfile(card)", "restricted profile keeps its boundary");
    require(&actions, "allowedDetail(card)", "authorized actions stay explicit");
}

#[test]
fn every_locale_has_the_vacancy_accessibility_label() {
    for locale in LOCALES {
        let path = format!("botlib/locales/{locale}/ui-apps-runtime.ftl");
        let catalog = read(&path);
        require(
            &catalog,
            "hr-vacancy-view-details = ",
            &format!("{locale} carries the View vacancy label key"),
        );
        let line = catalog
            .lines()
            .find(|line| line.starts_with("hr-vacancy-view-details = "))
            .unwrap_or_else(|| panic!("{locale} has no hr-vacancy-view-details line"));
        require(line, "{ $title }", &format!("{locale} keeps the title placeholder"));
        require(
            &catalog,
            "hr-vacancy-candidates = ",
            &format!("{locale} keeps the candidate count key"),
        );
        assert!(!catalog.contains("auto-"), "{locale} must not invent auto keys");
    }
}
