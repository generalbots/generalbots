//! Static regression contracts for the suite UI batch #4173/#4178/#4181/
//! #4182/#4183/#4184. These read the shipped sources only; no browser, node
//! or Python process is started.

use regex::Regex;
use std::io::{self, Write};
use std::path::Path;

fn read(root: &Path, rel: &str) -> io::Result<String> {
    let path = root.join(rel);
    std::fs::read_to_string(&path)
        .map_err(|error| io::Error::new(error.kind(), format!("{}: {error}", path.display())))
}

fn require_contains(text: &str, needle: &str, label: &str, failures: &mut Vec<String>) {
    if !text.contains(needle) {
        failures.push(format!("{label}: missing {needle:?}"));
    }
}

fn require_re(
    text: &str,
    pattern: &str,
    label: &str,
    failures: &mut Vec<String>,
) -> io::Result<()> {
    let regex = Regex::new(pattern).map_err(io::Error::other)?;
    if !regex.is_match(text) {
        failures.push(format!("{label}: missing /{pattern}/"));
    }
    Ok(())
}

fn forbid_re(
    text: &str,
    pattern: &str,
    label: &str,
    failures: &mut Vec<String>,
) -> io::Result<()> {
    let regex = Regex::new(pattern).map_err(io::Error::other)?;
    if regex.is_match(text) {
        failures.push(format!("{label}: forbidden /{pattern}/"));
    }
    Ok(())
}

fn check_boot_ready(root: &Path, failures: &mut Vec<String>) -> io::Result<()> {
    let tauri = read(root, "botui/ui/suite/js/tauri-api.js")?;
    let splash = read(root, "botapp/src/desktop/splash.rs")?;
    require_contains(
        &tauri,
        r#"var BOOT_READY_MARKER = "\u200b\u200c\u200b";"#,
        "boot marker is title-only and zero-width",
        failures,
    );
    require_contains(
        &splash,
        r#"const BOOT_READY_MARKER: &str = "\u{200b}\u{200c}\u{200b}";"#,
        "Rust splash reads the same zero-width title marker",
        failures,
    );
    require_contains(
        &tauri,
        r##"window.location.hash === "#gb-boot-ready""##,
        "legacy boot fragment is only cleaned up, never written",
        failures,
    );
    require_contains(
        &tauri,
        "window.location.pathname + window.location.search",
        "legacy cleanup preserves path and query",
        failures,
    );
    let boot_files = [
        "botui/ui/suite/js/tauri-api.js",
        "botui/ui/suite/login.html",
        "botui/ui/suite/assistant/modules/99_init.js",
        "botui/ui/suite/desktop-inline/04_auth_fullscreen_a.js",
    ];
    for rel in boot_files {
        let source = read(root, rel)?;
        forbid_re(
            &source,
            r#"replaceState\s*\([^)]*#gb-boot-ready"#,
            rel,
            failures,
        )?;
        forbid_re(&source, r#"pushState\s*\([^)]*#gb-boot-ready"#, rel, failures)?;
        forbid_re(
            &source,
            r#"location\.hash\s*=\s*["']#gb-boot-ready"#,
            rel,
            failures,
        )?;
    }
    Ok(())
}

fn check_field_wizard(root: &Path, failures: &mut Vec<String>) -> io::Result<()> {
    let wizard = read(root, "botui/ui/suite/js/gb-field-wizard.js")?;
    require_contains(
        &wizard,
        "function activate(field, anchor)",
        "field wizard shares one activation path",
        failures,
    );
    require_re(
        &wizard,
        r#"anchor\.addEventListener\("click"[\s\S]*?activate\(field, anchor\)"#,
        "field wizard click opens/toggles the menu",
        failures,
    )?;
    require_re(
        &wizard,
        r#"anchor\.addEventListener\("keydown"[\s\S]*?activate\(field, anchor\)"#,
        "field wizard keyboard activation opens/toggles the menu",
        failures,
    )?;
    require_re(
        &wizard,
        r"function fieldScope[\s\S]*?try\s*\{[\s\S]*?tools\.scope\(",
        "field wizard falls back when scope resolution throws",
        failures,
    )?;
    require_contains(
        &wizard,
        "rememberAnchor(field, anchor)",
        "field wizard tracks the anchor per field",
        failures,
    );
    require_contains(
        &wizard,
        "anchorFor(field)",
        "field wizard updates the correct anchor when switching fields",
        failures,
    );
    Ok(())
}

fn check_mail_panes(root: &Path, failures: &mut Vec<String>) -> io::Result<()> {
    let layout = read(root, "botui/ui/suite/mail/mail-layout.js")?;
    let contract = read(root, "botui/ui/suite/js/panes/01_contract.js")?;
    let narrow = read(root, "botui/ui/suite/mail/mail/12_mail_narrow.css")?;
    require_contains(
        &layout,
        r#"data-gb-panes-min-viewport="721""#,
        "Mail pane root opts into the desktop viewport guard",
        failures,
    );
    require_contains(
        &contract,
        "data-gb-panes-min-viewport",
        "shared pane contract honors the minimum desktop viewport",
        failures,
    );
    require_contains(
        &contract,
        "window.innerWidth",
        "pane mode checks the browser viewport as well as the measured root",
        failures,
    );
    require_re(
        &contract,
        r#"function modeOf[\s\S]*?desktopViewportForced\(root\)[\s\S]*?return width <= MEDIUM_MAX \? "medium" : "wide""#,
        "narrow desktop Mail windows stay split instead of entering compact replace-list mode",
        failures,
    )?;
    require_re(
        &narrow,
        r"@media\s*\(min-width:\s*721px\)[\s\S]*?\.mail-panes\.gb-panes > #mail-list[\s\S]*?display:\s*block\s*!important",
        "Mail CSS keeps the list visible on a desktop viewport",
        failures,
    )?;
    require_re(
        &narrow,
        r"@media\s*\(min-width:\s*721px\)[\s\S]*?\.mail-panes\.gb-panes > #mail-content[\s\S]*?display:\s*block\s*!important",
        "Mail CSS keeps the reading pane visible on a desktop viewport",
        failures,
    )?;
    require_re(
        &narrow,
        r"is-reader-hidden[\s\S]*?\.mail-panes\.gb-panes > #mail-content[\s\S]*?display:\s*none\s*!important",
        "Mail explicit hide-reader preference still hides the reader",
        failures,
    )?;
    Ok(())
}

fn check_project_drawer(root: &Path, failures: &mut Vec<String>) -> io::Result<()> {
    let css = read(root, "botui/ui/suite/project/project-mobile.css")?;
    let Some(phone_at) = css.find("@media (max-width: 768px)") else {
        failures.push("project phone media query is missing".into());
        return Ok(());
    };
    let Some(desktop_at) = css.find("@media (min-width: 769px)") else {
        failures.push("project desktop bottom-drawer block is missing".into());
        return Ok(());
    };
    let Some(drawer_at) = css.find(".project-app .details-panel {") else {
        failures.push("project desktop bottom drawer rule is missing".into());
        return Ok(());
    };
    if !(phone_at < desktop_at && desktop_at < drawer_at) {
        failures.push(
            "project desktop bottom-drawer rules must be scoped to min-width:769px after the phone sheet".into(),
        );
    }
    if css[..desktop_at].contains(".project-app .details-panel") {
        failures.push(
            "project desktop drawer specificity must not override the phone sheet".into(),
        );
    }
    require_re(
        &css,
        r"@media\s*\(max-width:\s*768px\)[\s\S]*?\.details-panel\s*\{[^}]*position:\s*fixed[^}]*max-height:\s*min\(\s*78vh\s*,\s*560px\s*\)",
        "phone details sheet keeps fixed positioning and 78vh cap",
        failures,
    )?;
    require_re(
        &css,
        r"@media\s*\(min-width:\s*769px\)[\s\S]*?\.project-app \.details-panel\s*\{[^}]*position:\s*absolute[^}]*left:\s*0[^}]*right:\s*0[^}]*bottom:\s*0",
        "desktop details drawer opens from the bottom across the workspace",
        failures,
    )?;
    Ok(())
}

fn check_chat_composer(root: &Path, failures: &mut Vec<String>) -> io::Result<()> {
    let css = read(root, "botui/ui/suite/chat/chat-composer-actions.css")?;
    let drafts = read(root, "botui/ui/suite/chat/chat-ask-drafts.js")?;
    let send = read(root, "botui/ui/suite/chat/chat-send_a.js")?;
    let multichat = read(root, "botui/ui/suite/chat/modules/multichat/07_boot.js")?;
    require_re(
        &css,
        r"\.composer-actions > #gbIntakeBtn\s*\{[^}]*display:\s*none",
        "only one Add control participates on desktop",
        failures,
    )?;
    require_re(
        &css,
        r"@media\s*\(max-width:\s*768px\)[\s\S]*?\.composer-actions > #fileBtn\s*\{[^}]*display:\s*none[\s\S]*?\.composer-actions > #gbIntakeBtn\s*\{[^}]*display:\s*inline-flex",
        "phone swaps Add controls mutually exclusively",
        failures,
    )?;
    require_re(
        &css,
        r#"html\[data-shell-mode="compact"\] #chat-app #chatForm #composerActions #fileBtn\s*\{[^}]*display:\s*none"#,
        "compact shell hides the desktop Add",
        failures,
    )?;
    require_re(
        &css,
        r"#messageInput[\s\S]*?max-height:\s*180px[\s\S]*?overflow-y:\s*auto",
        "composer writing area caps multiline growth and scrolls internally",
        failures,
    )?;
    require_contains(
        &drafts,
        r#"if (input.tagName === "TEXTAREA") input.style.height = "";"#,
        "switching/clearing a draft restores the compact idle height",
        failures,
    );
    require_contains(
        &send,
        r#"if (input.tagName === "TEXTAREA") input.style.height = "";"#,
        "sending restores the compact idle height",
        failures,
    );
    require_contains(
        &multichat,
        r#"if (input.tagName === "TEXTAREA") input.style.height = "";"#,
        "multi-chat send restores the compact idle height",
        failures,
    );
    Ok(())
}

fn check_window_controls(root: &Path, failures: &mut Vec<String>) -> io::Result<()> {
    let root_css = read(
        root,
        "botui/ui/suite/css/desktop/windows-partials/01_root.css",
    )?;
    let dot_css = read(
        root,
        "botui/ui/suite/css/desktop/windows-partials/02_window-dot.css",
    )?;
    let fullscreen = read(
        root,
        "botui/ui/suite/css/desktop/windows-partials/04_fullscreen.css",
    )?;
    require_contains(
        &root_css,
        "--win-control-w: 44px;",
        "window caption controls have a 44px width",
        failures,
    );
    require_contains(
        &root_css,
        "--win-control-h: 36px;",
        "window caption controls are at least 36px tall",
        failures,
    );
    require_re(
        &dot_css,
        r"\.window-dot\s*\{[^}]*min-width:\s*44px[^}]*min-height:\s*36px",
        "caption control hit target is larger than the old 32x26",
        failures,
    )?;
    require_re(
        &dot_css,
        r"\.window-dot::after\s*\{[^}]*font-size:\s*17px",
        "caption glyphs are visibly larger",
        failures,
    )?;
    require_re(
        &dot_css,
        r"\.window-dot:focus-visible\s*\{[^}]*outline:\s*2px solid",
        "caption controls keep a visible focus ring",
        failures,
    )?;
    require_re(
        &dot_css,
        r"@media \(pointer: coarse\)[\s\S]*?\.window-dot\s*\{[^}]*min-height:\s*44px",
        "coarse-pointer caption controls reach 44px",
        failures,
    )?;
    require_re(
        &fullscreen,
        r"\.window-dot-fullscreen::after\s*\{[^}]*font-size:\s*17px",
        "fullscreen/maximize glyph shares the larger caption size",
        failures,
    )?;
    Ok(())
}

pub(super) fn check(root: &Path, out: &mut impl Write) -> io::Result<u8> {
    let mut failures = Vec::new();
    check_boot_ready(root, &mut failures)?;
    check_field_wizard(root, &mut failures)?;
    check_mail_panes(root, &mut failures)?;
    check_project_drawer(root, &mut failures)?;
    check_chat_composer(root, &mut failures)?;
    check_window_controls(root, &mut failures)?;
    if failures.is_empty() {
        writeln!(
            out,
            "OK: suite regressions #4173 #4178 #4181 #4182 #4183 #4184 pass"
        )?;
        return Ok(0);
    }
    for failure in &failures {
        writeln!(out, "FAIL: {failure}")?;
    }
    writeln!(
        out,
        "FAIL: {} suite regression contract(s) failed",
        failures.len()
    )?;
    Ok(1)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn checked_in_suite_contracts_pass() {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
        let mut out = Vec::new();
        match check(&root, &mut out) {
            Ok(status) => assert_eq!(
                status,
                0,
                "{}",
                String::from_utf8_lossy(&out)
            ),
            Err(error) => panic!("regression check failed to run: {error}"),
        }
    }
}
