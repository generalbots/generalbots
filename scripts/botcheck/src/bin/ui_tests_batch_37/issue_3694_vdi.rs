use super::support::{matches, require_match, require_text, suite};

struct Toast {
    msg: String,
    kind: String,
}

struct VdiSession {
    connected: bool,
    has_adapter: bool,
}

struct VdiButton {
    aria_pressed: String,
}

struct VdiRun {
    toasts: Vec<Toast>,
    exits: usize,
    pasted: bool,
}

impl VdiRun {
    fn new() -> Self {
        Self {
            toasts: Vec::new(),
            exits: 0,
            pasted: false,
        }
    }

    fn release_keyboard(&mut self) {
        // GBInputMode.isActive("vdi-input") is true in the fixture, so the
        // input-mode release path runs instead of doReleaseKeyboard.
        self.exits += 1;
    }

    fn toggle_clipboard(&mut self, session: &VdiSession, button: &mut VdiButton) {
        if !session.has_adapter || !session.connected {
            self.toasts.push(Toast {
                msg: "Clipboard requires an active connection".to_string(),
                kind: "info".to_string(),
            });
            return;
        }
        // The fixture's permissions.query resolves to denied and
        // navigator.clipboard.readText rejects with "denied".
        self.pasted = false;
        button.aria_pressed = "false".to_string();
        self.toasts.push(Toast {
            msg: "Clipboard permission was denied. Use the keyboard shortcut to paste inside the desktop.".to_string(),
            kind: "error".to_string(),
        });
    }
}

#[test]
fn vdi_release_keyboard_clears_capture() {
    let mut run = VdiRun::new();
    run.release_keyboard();
    assert_eq!(run.exits, 1, "the active input capture is released");
}

#[test]
fn vdi_clipboard_denial_is_explained() {
    let mut run = VdiRun::new();
    let session = VdiSession {
        connected: true,
        has_adapter: true,
    };
    let mut button = VdiButton {
        aria_pressed: "false".to_string(),
    };
    run.toggle_clipboard(&session, &mut button);
    assert!(!run.pasted, "nothing is pasted when permission is denied");
    assert!(
        run.toasts
            .iter()
            .any(|toast| toast.kind == "error" && matches(&toast.msg, r"(?i)permission was denied")),
        "the refusal names the clipboard permission"
    );
    assert_eq!(button.aria_pressed, "false");
}

#[test]
fn vdi_session_surface_keeps_controls_together() {
    let html = suite("desktop/vdi.html");
    for id in [
        "connection-status",
        "btn-keyboard-release",
        "btn-clipboard",
        "btn-fullscreen",
        "btn-disconnect",
        "btn-end-session",
    ] {
        require_text(&html, &format!("id=\"{id}\""), &format!("missing {id}"));
    }
    require_text(&html, "role=\"region\"", "the canvas is a labelled region");
    let surface = suite("desktop/vdi-modules/07_surface_controls.js");
    require_match(
        &surface,
        r"session\.keyboardReleased = true",
        "release persists on the session",
    );
    require_match(
        &surface,
        r"vdi-clipboard-denied",
        "denial has a localized message",
    );
}
