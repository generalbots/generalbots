use super::support::{read, require_match, require_text, suite};

#[test]
fn edge_3871_slides_masters_status_requires_editable_fields() {
    let state = suite("slides/modules/60_masters_state.js");
    let dialog = suite("slides/modules/62_masters_dialog.js");
    let panels_a = suite("slides/modules/63_masters_panels_a.js");
    let panels_b = suite("slides/modules/64_masters_panels_b.js");
    let init = suite("slides/modules/65_masters_init.js");
    let html = suite("slides/slides.html");
    let locale = read("botlib/locales/en/slides-masters.ftl");

    require_text(&state, "M.fresh = function ()", "fresh master state");
    require_text(&state, "theme_default", "default theme id");
    require_text(&state, "M.TOKEN_KEYS = [", "editable token catalogue");

    require_text(&dialog, "M.hasEditableFields = function (root) {", "editable field detector");
    require_text(&dialog, "var sections = root.querySelectorAll(\".sm-section\");", "requires a section");
    require_text(&dialog, "var fields = root.querySelectorAll(\"input,select,textarea\");", "requires a field");
    require_text(&dialog, "var masterFields = root.querySelectorAll(\".sm-theme-select,.sm-token-input\");", "requires master control");
    require_text(&dialog, "return sections.length > 0 && fields.length > 0 && masterFields.length > 0;", "all three must exist");
    require_text(&dialog, "wrap.controlNode = input;", "label association stored without assigning readonly control");
    require_text(&dialog, "wrap.controlNode = select;", "select association stored safely");
    assert!(!dialog.contains("label.control =") && !dialog.contains("wrap.control ="), "never assigns HTMLLabelElement.control");

    require_text(&dialog, "M.unavailablePanel = function (api) {", "unavailable panel factory");
    require_text(&dialog, "box.className = \"sm-empty\";", "empty block class");
    require_text(&dialog, "\"slides-masters-empty-title\",", "localized title key");
    require_text(&dialog, "\"The master editor could not be loaded\"", "title fallback");
    require_text(&dialog, "\"slides-masters-empty-body\",", "localized hint key");
    require_text(&dialog, "\"No theme or layout fields were rendered. Nothing was changed.\"", "hint explains no change");
    require_text(&dialog, "\"slides-masters-empty-retry\", \"Reload editor\"", "reload action key and copy");
    require_text(&dialog, "api.rebuild();", "reload rebuilds editor");
    require_text(&dialog, "retry.className += \" sm-empty-retry\";", "retry action hook");

    require_text(&dialog, "overlay.className = \"sm-overlay\";", "overlay container");
    require_text(&dialog, "dialog.className = \"sm-dialog\";", "dialog container");
    require_text(&dialog, "status.className = \"sm-dialog-status\";", "status region class");
    require_text(&dialog, "status.setAttribute(\"data-state\", \"pending\");", "initial pending state");
    require_text(&dialog, "status.textContent = \"\";", "status starts empty");
    require_text(&dialog, "var wasReady = status.getAttribute(\"data-state\") === \"ready\";", "remembers ready state");
    require_text(&dialog, "if (!wasReady) status.textContent = \"\";", "not-ready build keeps status blank");
    require_text(&dialog, "built = M.hasEditableFields(body);", "Ready requires editable fields");
    require_text(&dialog, "api.lastBuildError = error;", "construction failure captured");
    require_text(&dialog, "built = false;", "failure can never be ready");
    require_match(&dialog, r#"if \(!built\) \{[\s\S]*?while \(body\.firstChild\) body\.removeChild\(body\.firstChild\);\s*body\.appendChild\(M\.unavailablePanel\(api\)\);\s*status\.setAttribute\("data-state", "unavailable"\);"#, "failed or empty build is cleared and unavailable");
    require_text(&dialog, "status.setAttribute(\"data-state\", \"unavailable\");", "unavailable state attribute");
    require_text(&dialog, "\"Editor unavailable — nothing was changed. Reload to try again.\"", "unavailable status copy");
    require_text(&dialog, "status.setAttribute(\"data-state\", \"ready\");", "ready state attribute");
    require_text(&dialog, "if (!wasReady) status.textContent = t(\"slides-masters-status-ready\", \"Ready\");", "Ready set only after successful build");
    require_text(&dialog, "var first = focusables(built ? body : dialog)[0];", "focus moves to first real control or dialog");
    require_text(&dialog, "if (overlay.parentNode) overlay.parentNode.removeChild(overlay);", "close removes overlay");
    require_text(&dialog, "if (previous && typeof previous.focus === \"function\") previous.focus();", "close restores focus");

    require_text(&panels_a, "picker.controlNode.className = \"sm-theme-select\";", "theme picker editable control");
    require_text(&panels_a, "input.className = \"sm-token-input\";", "token input editable control");
    require_text(&panels_a, "layoutPick.controlNode.className = \"sm-layout-select\";", "layout select editable control");
    require_text(&panels_b, "M.buildLayoutPanel = function (api, state) {", "layout panel builder");
    require_text(&init, "M.open = function () {", "dialog opener");
    require_text(&init, "M.buildThemePanel(dialog, state)", "theme panel is built");
    require_text(&init, "M.buildLayoutPanel(dialog, state)", "layout panel is built");
    require_text(&init, "M.buildReviewPanel(dialog, state)", "review panel is built");
    require_text(&init, "document.getElementById(\"slMastersBtn\")", "toolbar button binding");
    require_text(&init, "M.open();", "button opens dialog");
    require_text(&html, "id=\"slMastersBtn\"", "masters trigger in markup");
    for script in [
        "60_masters_state.js",
        "61_masters_cascade.js",
        "62_masters_dialog.js",
        "63_masters_panels_a.js",
        "64_masters_panels_b.js",
        "64b_masters_review.js",
        "64c_masters_review_dom.js",
        "65_masters_init.js",
    ] {
        require_text(&html, script, &format!("slides.html loads {script}"));
    }
    require_text(&locale, "slides-masters-status-ready = Ready", "English ready catalog");
    require_text(&locale, "slides-masters-status-unavailable = Editor unavailable — nothing was changed. Reload to try again.", "English unavailable catalog");
    require_text(&locale, "slides-masters-empty-title = The master editor could not be loaded", "English empty title");
    require_text(&locale, "slides-masters-empty-body = No theme or layout fields were rendered. Nothing was changed.", "English empty body");
    require_text(&locale, "slides-masters-empty-retry = Reload editor", "English reload action");

    #[derive(Clone, Debug, PartialEq, Eq)]
    enum Outcome {
        Fields {
            sections: usize,
            fields: usize,
            master_fields: usize,
        },
        Failed,
        Empty,
    }
    fn has_editable_fields(sections: usize, fields: usize, master_fields: usize) -> bool {
        sections > 0 && fields > 0 && master_fields > 0
    }
    assert!(!has_editable_fields(0, 0, 0));
    assert!(!has_editable_fields(1, 2, 0));
    assert!(!has_editable_fields(0, 2, 1));
    assert!(has_editable_fields(1, 1, 1));
    assert!(has_editable_fields(7, 20, 3));

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    enum State {
        Pending,
        Ready,
        Unavailable,
    }
    struct MastersDialog {
        state: State,
        status: String,
        overlay: bool,
        theme_select: bool,
        token_input: bool,
        layout_select: bool,
        empty_block: bool,
        local_notes: usize,
        last_build_error: bool,
        focus: &'static str,
        was_ready: bool,
    }
    impl MastersDialog {
        fn new() -> Self {
            Self {
                state: State::Pending,
                status: String::new(),
                overlay: true,
                theme_select: false,
                token_input: false,
                layout_select: false,
                empty_block: false,
                local_notes: 0,
                last_build_error: false,
                focus: "dialog",
                was_ready: false,
            }
        }
        fn begin_build(&mut self) -> String {
            self.was_ready = self.state == State::Ready;
            self.state = State::Pending;
            if !self.was_ready {
                self.status.clear();
            }
            self.local_notes = 0;
            self.status.clone()
        }
        fn finish_build(&mut self, outcome: Outcome) -> bool {
            let (built, fields, master_fields) = match outcome {
                Outcome::Fields {
                    sections,
                    fields,
                    master_fields,
                } => (
                    has_editable_fields(sections, fields, master_fields),
                    fields,
                    master_fields,
                ),
                Outcome::Failed => {
                    self.last_build_error = true;
                    (false, 0, 0)
                }
                Outcome::Empty => (false, 0, 0),
            };
            if !built {
                self.theme_select = false;
                self.token_input = false;
                self.layout_select = false;
                self.local_notes = 0;
                self.empty_block = true;
                self.state = State::Unavailable;
                self.status =
                    "Editor unavailable — nothing was changed. Reload to try again.".to_string();
                self.focus = "retry";
            } else {
                self.empty_block = false;
                self.theme_select = master_fields > 0;
                self.token_input = master_fields > 0;
                self.layout_select = fields > 0;
                self.local_notes = 1;
                self.state = State::Ready;
                if !self.was_ready {
                    self.status = "Ready".to_string();
                }
                self.focus = "theme-select";
            }
            built
        }
        fn close(&mut self) {
            self.overlay = false;
            self.focus = "mastersBtn";
        }
    }

    let mut populated = MastersDialog::new();
    let during = populated.begin_build();
    assert_eq!(during, "", "status stays empty while editor is being built");
    assert!(populated.finish_build(Outcome::Fields {
        sections: 7,
        fields: 30,
        master_fields: 8,
    }));
    assert_eq!(populated.state, State::Ready);
    assert_eq!(populated.status, "Ready");
    assert!(populated.theme_select);
    assert!(populated.token_input);
    assert!(populated.layout_select);
    assert_eq!(populated.local_notes, 1);
    assert!(!populated.empty_block);
    let editable_dialog = has_editable_fields(7, 30, 8);
    assert!(editable_dialog);
    populated.close();
    assert!(!populated.overlay);
    assert_eq!(populated.focus, "mastersBtn");

    let mut failing = MastersDialog::new();
    let during = failing.begin_build();
    assert_eq!(during, "");
    assert!(!failing.finish_build(Outcome::Failed));
    assert_eq!(failing.state, State::Unavailable);
    assert!(!failing.status.contains("Ready"));
    assert!(failing.status.contains("nothing was changed"));
    assert!(failing.empty_block);
    assert!(failing.last_build_error);
    assert!(!failing.theme_select);
    assert!(!failing.token_input);
    assert!(!failing.layout_select);
    assert!(failing.finish_build(Outcome::Fields {
        sections: 7,
        fields: 30,
        master_fields: 8,
    }));
    assert_eq!(failing.state, State::Ready);
    assert_eq!(failing.status, "Ready");
    assert!(failing.theme_select);
    assert!(!failing.empty_block);

    let mut empty = MastersDialog::new();
    let _ = empty.begin_build();
    assert!(!empty.finish_build(Outcome::Empty));
    assert_eq!(empty.state, State::Unavailable);
    assert_eq!(empty.focus, "retry");
    assert!(!empty.status.contains("Ready"));
    assert!(empty.empty_block);
    assert!(!empty.theme_select);

    let mut partial = MastersDialog::new();
    let _ = partial.begin_build();
    assert!(!partial.finish_build(Outcome::Fields {
        sections: 2,
        fields: 6,
        master_fields: 0,
    }));
    assert_eq!(partial.state, State::Unavailable);
    assert!(partial.empty_block);
    assert!(!partial.theme_select);

    let mut retry_dialog = MastersDialog::new();
    let _ = retry_dialog.begin_build();
    assert!(!retry_dialog.finish_build(Outcome::Failed));
    let during_retry = retry_dialog.begin_build();
    assert_eq!(during_retry, "", "retry clears stale unavailable status while pending");
    assert!(retry_dialog.finish_build(Outcome::Fields {
        sections: 5,
        fields: 18,
        master_fields: 4,
    }));
    assert_eq!(retry_dialog.status, "Ready");
}
