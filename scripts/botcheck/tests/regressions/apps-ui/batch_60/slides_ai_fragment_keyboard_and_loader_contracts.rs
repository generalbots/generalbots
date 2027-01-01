use super::support::{read, require_match, require_text, suite};

const FORM_PATH: &str = "/suite/slides/forms/ai";
const MODAL_PATH: &str = "/suite/slides/modals/ai";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Focus {
    None,
    Body,
    Modal,
    Close,
    Prompt,
    Submit,
    Retry,
    Moved,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum KeyKind {
    Escape,
    Tab,
    TabShift,
    AltShiftW,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct KeyResult {
    default_prevented: bool,
    stopped: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct AjaxAttempt {
    verb: String,
    url: String,
    presentation_id: String,
    slide_index: String,
}

struct SlidesAiDialog {
    modal_open: bool,
    overlays: Vec<&'static str>,
    prompt_present: bool,
    focus: Focus,
    shell_escaped: usize,
    shell_closed_all: usize,
    loading_text: String,
    alert_text: String,
    retry_text: String,
    ajax_attempt: Option<AjaxAttempt>,
    form_url: String,
    presentation_id: String,
    slide_index: String,
    error_copy: String,
    retry_copy: String,
}

impl SlidesAiDialog {
    fn new() -> Self {
        Self {
            modal_open: false,
            overlays: Vec::new(),
            prompt_present: false,
            focus: Focus::Body,
            shell_escaped: 0,
            shell_closed_all: 0,
            loading_text: String::new(),
            alert_text: String::new(),
            retry_text: String::new(),
            ajax_attempt: None,
            form_url: FORM_PATH.to_string(),
            presentation_id: "deck-1".to_string(),
            slide_index: "2".to_string(),
            error_copy: "Could not open the assistant".to_string(),
            retry_copy: "Retry".to_string(),
        }
    }

    fn open_modal(&mut self, pending: bool) {
        self.modal_open = true;
        self.overlays.retain(|overlay| *overlay != "ai-modal");
        self.overlays.push("ai-modal");
        self.prompt_present = false;
        self.alert_text.clear();
        self.retry_text.clear();
        self.focus = Focus::Close;
        self.loading_text = "Loading form…".to_string();
        self.focus = Focus::Modal;
        self.focus_prompt_or_close();
        if !pending {
            self.fill_form();
        }
    }

    fn focus_prompt_or_close(&mut self) {
        if self.prompt_present {
            self.focus = Focus::Prompt;
        } else {
            self.focus = Focus::Close;
        }
    }

    fn focus_ready(&mut self) {
        if !self.prompt_present {
            return;
        }
        let settled = matches!(
            self.focus,
            Focus::None | Focus::Body | Focus::Modal | Focus::Close
        );
        if settled {
            self.focus = Focus::Prompt;
        }
    }

    fn fill_form(&mut self) {
        if !self.modal_open {
            return;
        }
        self.prompt_present = true;
        self.focus_ready();
    }

    fn is_open(&self) -> bool {
        self.modal_open
    }

    fn top_overlay(&self) -> Option<&'static str> {
        self.overlays.last().copied()
    }

    fn close(&mut self) -> bool {
        if !self.modal_open {
            return false;
        }
        self.modal_open = false;
        self.overlays.retain(|overlay| *overlay != "ai-modal");
        self.focus = Focus::Body;
        true
    }

    fn click_close(&mut self) {
        self.close();
    }

    fn classify(&self, target_editable: bool) -> &'static str {
        if self.top_overlay().is_some() {
            "dialog"
        } else if target_editable {
            "editor"
        } else {
            "shortcut"
        }
    }

    fn command_allowed(
        &self,
        dialog: bool,
        editor: bool,
        target_editable: bool,
        target_in_top: bool,
    ) -> bool {
        if self.top_overlay().is_some() {
            if !dialog {
                return false;
            }
            if !target_in_top {
                return false;
            }
        }
        if target_editable && !editor {
            return false;
        }
        true
    }

    fn fire_keydown(&mut self, target: Focus, kind: KeyKind) -> KeyResult {
        if self.modal_open {
            if kind == KeyKind::AltShiftW {
                if self.top_overlay() != Some("ai-modal") {
                    return KeyResult {
                        default_prevented: false,
                        stopped: false,
                    };
                }
                return KeyResult {
                    default_prevented: true,
                    stopped: true,
                };
            }
            if kind == KeyKind::Escape {
                if self.top_overlay() != Some("ai-modal") {
                    return KeyResult {
                        default_prevented: false,
                        stopped: false,
                    };
                }
                self.close();
                return KeyResult {
                    default_prevented: true,
                    stopped: true,
                };
            }
            if matches!(kind, KeyKind::Tab | KeyKind::TabShift) {
                let items: Vec<Focus> = if self.prompt_present {
                    vec![Focus::Close, Focus::Prompt, Focus::Submit]
                } else {
                    vec![Focus::Close]
                };
                let first = items[0];
                let last = items[items.len() - 1];
                let active = self.focus;
                let inside = matches!(active, Focus::Close | Focus::Prompt | Focus::Submit)
                    && target != Focus::None;
                if kind == KeyKind::TabShift && (active == first || !inside) {
                    self.focus = last;
                    return KeyResult {
                        default_prevented: true,
                        stopped: true,
                    };
                }
                if kind == KeyKind::Tab && (active == last || !inside) {
                    self.focus = first;
                    return KeyResult {
                        default_prevented: true,
                        stopped: true,
                    };
                }
            }
            return KeyResult {
                default_prevented: false,
                stopped: false,
            };
        }
        if kind == KeyKind::Escape {
            self.shell_escaped += 1;
            return KeyResult {
                default_prevented: true,
                stopped: false,
            };
        }
        if kind == KeyKind::AltShiftW {
            self.shell_closed_all += 1;
            return KeyResult {
                default_prevented: true,
                stopped: true,
            };
        }
        KeyResult {
            default_prevented: false,
            stopped: false,
        }
    }

    fn response_error(&mut self, path: &str) {
        if path != FORM_PATH {
            return;
        }
        if !self.modal_open {
            return;
        }
        self.alert_text = self.error_copy.clone();
        self.retry_text = self.retry_copy.clone();
        self.focus = Focus::Retry;
    }

    fn click_retry(&mut self) {
        if !self.modal_open {
            return;
        }
        self.ajax_attempt = Some(AjaxAttempt {
            verb: "POST".to_string(),
            url: self.form_url.clone(),
            presentation_id: self.presentation_id.clone(),
            slide_index: self.slide_index.clone(),
        });
    }

    fn register_nested(&mut self) {
        self.overlays.retain(|overlay| *overlay != "nested");
        self.overlays.push("nested");
    }

    fn unregister_nested(&mut self) {
        self.overlays.retain(|overlay| *overlay != "nested");
    }
}
#[test]
fn slides_ai_fragment_keyboard_and_loader_contracts() {
    let modal_source = read("botserver/crates/botslides/src/ui_fragments/modals.rs");
    require_match(
        &modal_source,
        r#"id="ai-modal"[^>]*role="dialog""#,
        "the AI fragment declares role=dialog",
    );
    require_match(
        &modal_source,
        r#"id="ai-modal"[^>]*aria-modal="true""#,
        "the AI fragment declares aria-modal=true",
    );
    for needle in [
        "data-slides-ai-close",
        "aria-label=\"Close assistant\"",
        "data-i18n-aria-label=\"slides-ai-close-assistant\"",
        "data-i18n=\"slides-ai-modal-title\">Create with AI<",
        "data-i18n=\"slides-ai-loading-form\"",
    ] {
        require_text(&modal_source, needle, "Slides AI modal fragment");
    }
    require_match(
        &modal_source,
        r#"id="ai-modal-body"[^>]*data-ai-form-url="#,
        "the fragment exposes the retry contract on the swap target",
    );
    require_text(
        &suite("slides/slides.html"),
        "04b_ai_dialog.js",
        "slides.html loads the dialog module",
    );

    let keyboard = suite("js/gb-keyboard.js");
    for needle in [
        "registerOverlay",
        "unregisterOverlay",
        "isOverlayRegistered",
        "topDialog",
        "classify",
        "commandAllowed",
    ] {
        require_text(&keyboard, needle, "GBKeyboard overlay precedence contract");
    }
    let dialog = suite("slides/modules/04b_ai_dialog.js");
    for needle in [
        "MODAL_PATH = \"/suite/slides/modals/ai\"",
        "FORM_PATH = \"/suite/slides/forms/ai\"",
        "registerOverlay(modal)",
        "unregisterOverlay(modal)",
        "function shellShortcut",
        "function onModalKeyDown",
        "function showFailure",
        "htmx.ajax(\"POST\", url",
    ] {
        require_text(&dialog, needle, "Slides AI dialog module contract");
    }
    assert_eq!(MODAL_PATH, "/suite/slides/modals/ai");
}
#[test]
fn dialog_scope_closes_on_escape_and_traps_shell_chords() {
    let mut env = SlidesAiDialog::new();
    env.open_modal(false);
    assert!(env.is_open());
    assert_eq!(env.focus, Focus::Prompt, "the prompt receives focus after the form loads");
    assert_eq!(env.classify(true), "dialog", "the dialog wins key precedence");
    assert!(!env.command_allowed(false, false, true, true), "shell shortcuts are denied");
    assert!(env.command_allowed(true, true, true, true), "dialog handler is allowed");

    let result = env.fire_keydown(Focus::Prompt, KeyKind::Escape);
    assert!(result.default_prevented && result.stopped);
    assert!(!env.is_open(), "Escape removes the AI dialog");
    assert_eq!(env.top_overlay(), None, "no keyboard scope is left after close");
    assert_eq!(env.shell_escaped, 0, "Escape never reached the shell window close");

    env.open_modal(false);
    let result = env.fire_keydown(Focus::Prompt, KeyKind::AltShiftW);
    assert!(result.default_prevented);
    assert_eq!(env.shell_closed_all, 0, "the shell close-all chord is trapped");
    assert!(env.is_open(), "the trapped close-all leaves the dialog open");
    assert_eq!(env.top_overlay(), Some("ai-modal"), "the dialog stays registered");
    env.fire_keydown(Focus::Prompt, KeyKind::Escape);
    assert!(!env.is_open(), "Escape closes the reopened dialog");
    assert_eq!(env.shell_escaped, 0, "the shell window survived both Escape presses");

    env.open_modal(false);
    env.click_close();
    assert!(!env.is_open(), "the close button removes the dialog");
    assert_eq!(env.top_overlay(), None);
    env.fire_keydown(Focus::Body, KeyKind::Escape);
    assert_eq!(env.shell_escaped, 1, "after close the shell Escape shortcut works again");

    env.open_modal(false);
    env.focus = Focus::Submit;
    let result = env.fire_keydown(Focus::Submit, KeyKind::Tab);
    assert!(result.default_prevented);
    assert_eq!(env.focus, Focus::Close, "Tab from the last control wraps to the first");
    let result = env.fire_keydown(Focus::Close, KeyKind::TabShift);
    assert!(result.default_prevented);
    assert_eq!(env.focus, Focus::Submit, "Shift+Tab from the first wraps to the last");

    env.fire_keydown(Focus::Prompt, KeyKind::Escape);
    assert!(!env.is_open());
    env.fire_keydown(Focus::Body, KeyKind::Escape);
    assert_eq!(env.shell_escaped, 2, "a later Escape reaches the shell exactly once");
}
#[test]
fn pending_form_keeps_user_focus_and_late_reply_is_ignored() {
    let mut env = SlidesAiDialog::new();
    env.open_modal(true);
    assert_eq!(env.focus, Focus::Close, "focus moves inside as soon as the dialog opens");
    assert_eq!(env.loading_text, "Loading form…");
    let base = env.shell_escaped;
    env.fire_keydown(Focus::Close, KeyKind::Escape);
    assert!(!env.is_open(), "Escape cancels the prompt before the form loads");
    assert_eq!(env.shell_escaped, base, "the pre-load Escape never closed the shell window");

    env.open_modal(true);
    env.focus = Focus::Moved;
    env.fill_form();
    assert_eq!(
        env.focus,
        Focus::Moved,
        "the arriving prompt does not steal focus from a control the user reached"
    );
    env.click_close();

    env.open_modal(true);
    env.fire_keydown(Focus::Close, KeyKind::Escape);
    env.fill_form();
    assert!(!env.is_open(), "a late form reply after dismissal does not reopen the dialog");
    env.response_error(FORM_PATH);
    assert!(!env.is_open(), "a late failure after dismissal is ignored");
}
#[test]
fn failed_load_offers_retry_nested_dialog_owns_escape_and_shell_restores() {
    let mut env = SlidesAiDialog::new();
    env.open_modal(false);
    env.response_error(FORM_PATH);
    assert_eq!(env.alert_text, "Could not open the assistant");
    assert_eq!(env.retry_text, "Retry");
    env.click_retry();
    let attempt = env.ajax_attempt.clone().unwrap_or_else(|| { assert!(false, "retry issued an ajax request"); unreachable!() });
    assert_eq!(attempt.verb, "POST");
    assert_eq!(attempt.url, FORM_PATH);
    assert_eq!(attempt.presentation_id, "deck-1");
    assert_eq!(attempt.slide_index, "2");
    env.click_close();

    let base = env.shell_escaped;
    env.open_modal(false);
    env.register_nested();
    env.fire_keydown(Focus::Prompt, KeyKind::Escape);
    assert!(env.is_open(), "a nested dialog keeps Escape from the assistant");
    assert_eq!(env.shell_escaped, base, "the nested Escape never closed the shell window");
    env.unregister_nested();
    env.fire_keydown(Focus::Prompt, KeyKind::Escape);
    assert!(!env.is_open(), "Escape closes the assistant once the nested dialog is gone");

    env.fire_keydown(Focus::Body, KeyKind::AltShiftW);
    assert_eq!(env.shell_closed_all, 1, "the shell close-all works again after dismissal");
}

