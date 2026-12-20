//! Offline source contract for Mail keyboard guide issue #4499.

use std::fs;
use std::path::{Path, PathBuf};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .expect("repository root")
}

fn read(path: &str) -> String {
    fs::read_to_string(root().join(path)).expect("Mail source file")
}

#[test]
fn shortcuts_guide_is_separate_and_restores_focus() {
    let html = read("botui/ui/suite/mail/mail.html");
    let add_modal = html.find("id=\"add-account-modal\"").expect("add account dialog");
    let add_end = html[add_modal..]
        .find("</dialog>")
        .map(|offset| add_modal + offset)
        .expect("add account dialog closes");
    let guide_slot = html.find("id=\"mailTplSlot4\"").expect("guide slot");
    assert!(guide_slot > add_end, "guide slot must be outside Add account");

    let layout = read("botui/ui/suite/mail/mail-layout.js");
    assert!(layout.contains("id=\"mail-shortcuts-button\""));
    assert!(layout.contains("GBMailKeys.openGuide()"));
    assert!(layout.contains("data-mail-shortcuts-close"));
    assert!(layout.contains("data-i18n=\"mail-shortcut-next\""));

    assert_eq!(layout.matches("id=\"mail-shortcuts-modal\"").count(), 1);
    assert!(layout.contains("class=\"modal-content mail-shortcut-panel\""));
    let css = read("botui/ui/suite/mail/mail/10_mail_reader.css");
    let panel = css.split_once("#mail-shortcuts-modal .mail-shortcut-panel {")
        .expect("guide must have its own visible surface").1.split('}').next().unwrap();
    assert!(panel.contains("background: var(--id-surface-solid"));
    assert!(panel.contains("overflow: auto"));

    let keys = read("botui/ui/suite/mail/modules/09b_mail_keys.js");
    for contract in [
        "if (!modal || !modal.showModal || modal.open) return;",
        "modal.__mailGuideOpener = document.activeElement;",
        "modal.showModal();",
        "close.focus();",
        "modal.addEventListener(\"close\"",
        "document.getElementById(\"mail-shortcuts-button\")",
        "if (key === \"?\")",
        "api.isTyping(event.target) || api.dialogOpen()",
    ] {
        assert!(keys.contains(contract), "missing shortcut guide contract: {contract}");
    }
}
