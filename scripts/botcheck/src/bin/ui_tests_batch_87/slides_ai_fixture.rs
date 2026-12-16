use super::support::{read, require_match, require_text, suite};

#[test]
fn edge_3862_slides_ai_fixture_dom_and_keyboard_scope() {
    let fixture = suite("tests/lib/slides_ai_fixture.js");
    for token in [
        "const COMPOUND = /([#.]?[\\w-]+)|(\\[[^\\]]+\\])/g;",
        "function matches(node, compound)",
        "function splitSelector(selector)",
        "function queryAll(root, selector)",
        "function El(tag)",
        "nodeType: 1",
        "getAttribute: function (name)",
        "setAttribute: function (name, value)",
        "addEventListener: function (type, fn, capture)",
        "removeEventListener: function (type, fn, capture)",
        "Object.defineProperty(node, \"id\"",
        "Object.defineProperty(node, \"textContent\"",
        "focus: function () { if (activeDoc) activeDoc.activeElement = node; }",
        "function makeDocument()",
        "function makeWindow()",
        "function runListeners(nodes, type, capture, event)",
        "const captureChain = [win].concat(path.slice().reverse());",
        "event.stopImmediatePropagation = function ()",
        "function fire(env, node, type, init)",
        "function key(name, extra)",
        "module.exports = { El, makeDocument, makeWindow, fire, key };",
    ] {
        require_text(&fixture, token, "slides AI fixture DOM");
    }

    let keyboard = suite("js/gb-keyboard.js");
    for token in [
        "[aria-modal='true'], dialog[open], [role='dialog'][aria-modal='true']",
        "function registerOverlay(el)",
        "function unregisterOverlay(el)",
        "function isOverlayRegistered(el)",
        "function topOverlay()",
        "function topDialog()",
        "function classify(event)",
        "if (isComposingEvent(event)) return \"composition\";",
        "if (topDialog()) return \"dialog\";",
        "if (event && isEditable(event.target)) return \"editor\";",
        "return \"shortcut\";",
        "function commandAllowed(event, options)",
        "if (opts.dialog !== true) return false;",
        "!top.contains(event.target)",
        "if (isEditable(event.target) && opts.editor !== true) return false;",
        "win.GBKeyboard = {",
        "registerOverlay: registerOverlay",
        "unregisterOverlay: unregisterOverlay",
        "isOverlayRegistered: isOverlayRegistered",
    ] {
        require_text(&keyboard, token, "shared keyboard precedence");
    }

    let dialog = suite("slides/modules/04b_ai_dialog.js");
    for token in [
        "var MODAL_ID = \"ai-modal\";",
        "var HOST_ID = \"slides-modal-container\";",
        "var MODAL_PATH = \"/suite/slides/modals/ai\";",
        "var FORM_PATH = \"/suite/slides/forms/ai\";",
        "var FOCUSABLE = \"button, input, textarea, select, a[href], [tabindex]\";",
        "function focusPrompt(modal)",
        "function focusReady(modal)",
        "function showFailure(modal)",
        "data-ai-error",
        "data-ai-retry",
        "min-height:44px",
        "function shellShortcut(event)",
        "if (key === \"Escape\") return \"escape\";",
        "event.altKey && event.shiftKey && key.toLowerCase() === \"w\"",
        "function onModalKeyDown(event)",
        "function onModalClick(event)",
        "modal.setAttribute(\"role\", \"dialog\")",
        "modal.setAttribute(\"aria-modal\", \"true\")",
        "kb.registerOverlay(modal)",
        "kb.unregisterOverlay(modal)",
        "root.removeChild(modal)",
        "document.addEventListener(\"htmx:afterSwap\"",
        "window.GBSlidesAiDialog = {",
    ] {
        require_text(&dialog, token, "slides AI dialog module");
    }

    let modals = read("botserver/crates/botslides/src/ui_fragments/modals.rs");
    for pattern in [
        r#"id="ai-modal"[^>]*role="dialog""#,
        r#"id="ai-modal"[^>]*aria-modal="true""#,
        r#"data-slides-ai-close"#,
        r#"aria-label="Fechar assistente""#,
        r#"Criar com IA"#,
        r#"Carregando formulário…#"#,
        r#"id="ai-modal-body"[^>]*data-ai-form-url="#,
    ] {
        require_match(&modals, pattern, "AI modal fragment markup");
    }
    let slides_html = suite("slides/slides.html");
    require_text(&slides_html, "04b_ai_dialog.js", "slides page loads AI dialog module");

    #[derive(Clone, Default)]
    struct MiniEvent {
        prevented: bool,
        stopped: bool,
        immediate: bool,
    }
    #[derive(Clone, Copy)]
    struct Listener {
        label: &'static str,
        prevent: bool,
        stop: bool,
        immediate: bool,
    }
    fn run_listeners(
        listeners: &[Listener],
        phase: &str,
        event: &mut MiniEvent,
        seen: &mut Vec<&'static str>,
    ) {
        for listener in listeners {
            if event.immediate {
                return;
            }
            if listener.prevent {
                event.prevented = true;
            }
            if listener.stop {
                event.stopped = true;
            }
            if listener.immediate {
                event.immediate = true;
            }
            seen.push(listener.label);
            let _ = phase;
        }
    }
    fn fire(
        capture: &[(LiListenerPhase, Listener)],
        bubble: &[(ListenerPhase, Listener)],
        event: &mut MiniEvent,
    ) -> Vec<&'static str> {
        let mut seen = Vec::new();
        for (phase, listener) in capture {
            if event.immediate {
                return seen;
            }
            run_listeners(&[*listener], phase.name(), event, &mut seen);
        }
        if !event.immediate {
            for (phase, listener) in bubble {
                if event.immediate {
                    return seen;
                }
                run_listeners(&[*listener], phase.name(), event, &mut seen);
            }
        }
        seen
    }
    #[derive(Clone, Copy)]
    struct ListenerPhase;
    #[derive(Clone, Copy)]
    enum LiListenerPhase {
        Capture,
    }
    impl ListenerPhase {
        fn name(self) -> &'static str {
            "bubble"
        }
    }
    impl LiListenerPhase {
        fn name(self) -> &'static str {
            "capture"
        }
    }
    let capture = [(
        LiListenerPhase::Capture,
        Listener {
            label: "window-capture",
            prevent: false,
            stop: false,
            immediate: false,
        },
    )];
    let bubble = [(
        ListenerPhase,
        Listener {
            label: "shell-escape",
            prevent: true,
            stop: true,
            immediate: false,
        },
    )];
    let mut event = MiniEvent::default();
    let seen = fire(&capture, &bubble, &mut event);
    assert_eq!(seen, vec!["window-capture", "shell-escape"]);
    assert!(event.prevented);
    assert!(event.stopped);
    let capture_trap = [(
        LiListenerPhase::Capture,
        Listener {
            label: "dialog-escape",
            prevent: true,
            stop: true,
            immediate: true,
        },
    )];
    let mut event = MiniEvent::default();
    let seen = fire(&capture_trap, &bubble, &mut event);
    assert_eq!(seen, vec!["dialog-escape"]);
    assert!(event.immediate);
    assert!(event.prevented);

    #[derive(Clone, Copy, Debug, PartialEq)]
    enum Precedence {
        Composition,
        Dialog,
        Editor,
        Shortcut,
    }
    #[derive(Clone, Default)]
    struct Keyboard {
        overlays: Vec<&'static str>,
        composing: bool,
        editable: bool,
    }
    impl Keyboard {
        fn register(&mut self, id: &'static str) -> bool {
            self.overlays.retain(|item| *item != id);
            self.overlays.push(id);
            true
        }
        fn unregister(&mut self, id: &'static str) -> bool {
            match self.overlays.iter().position(|item| *item == id) {
                Some(at) => {
                    self.overlays.remove(at);
                    true
                }
                None => false,
            }
        }
        fn is_registered(&self, id: &'static str) -> bool {
            self.overlays.iter().any(|item| *item == id)
        }
        fn top_dialog(&self) -> Option<&'static str> {
            self.overlays.last().copied()
        }
        fn classify(&self, key: &str) -> Precedence {
            let _ = key;
            if self.composing {
                Precedence::Composition
            } else if self.top_dialog().is_some() {
                Precedence::Dialog
            } else if self.editable {
                Precedence::Editor
            } else {
                Precedence::Shortcut
            }
        }
        fn command_allowed(&self, dialog_owner: bool, editor_owner: bool, target_in_top: bool) -> bool {
            if self.composing {
                return false;
            }
            if let Some(_top) = self.top_dialog() {
                if !dialog_owner {
                    return false;
                }
                if !target_in_top {
                    return false;
                }
            }
            if self.editable && !editor_owner {
                return false;
            }
            true
        }
    }
    let mut kb = Keyboard {
        overlays: Vec::new(),
        composing: false,
        editable: true,
    };
    assert!(kb.register("ai-modal"));
    let modal = kb.top_dialog();
    assert_eq!(modal, Some("ai-modal"));
    assert!(kb.is_registered("ai-modal"));
    assert_eq!(kb.classify("Escape"), Precedence::Dialog);
    assert!(!kb.command_allowed(false, false, true));
    assert!(kb.command_allowed(true, true, true));
    assert!(!kb.command_allowed(true, true, false));
    assert!(kb.unregister("ai-modal"));
    assert!(!kb.is_registered("ai-modal"));
    assert_eq!(kb.top_dialog(), None);
    assert_eq!(kb.classify("Escape"), Precedence::Editor);
    kb.composing = true;
    assert_eq!(kb.classify("Escape"), Precedence::Composition);
    assert!(!kb.command_allowed(true, true, true));
    kb.composing = false;
    kb.editable = false;
    assert_eq!(kb.classify("w"), Precedence::Shortcut);
    assert!(kb.command_allowed(false, false, true));
}
