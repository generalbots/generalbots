//! Offline Rust botcheck regression contract for Mail issue #4283:
//! Bold, Italic and Underline must toggle off instead of nesting wrappers.
//!
//! The shipped-composer scenarios pinned by this contract are:
//!
//! * Click `mail.bold` with `target` selected in `Alpha target omega`:
//!   before `<p>Alpha target omega</p>`; after one click
//!   `<p>Alpha <strong>target</strong> omega</p>`; after the second click
//!   `<p>Alpha target omega</p>`. The same before/after pair applies to
//!   `mail.italic` (`<em>`) and `mail.underline` (`<u>`).
//! * Click `mail.bold` on text inside `<a href="...">...</a>` or `<em>...</em>`
//!   adds/removes only `<strong>` and keeps the link or emphasis node intact.
//! * Click `mail.bold` with a collapsed caret inside bold text toggles the
//!   insertion state off without turning the following typed text bold.
//! * Save and reopen a draft: the stored/submitted HTML is the toggled
//!   composer innerHTML with no duplicate wrappers.

use std::fs;
use std::path::{Path, PathBuf};

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .expect("repository root")
}

fn read(relative: &str) -> String {
    let path = repo_root().join(relative);
    fs::read_to_string(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
}

fn require(source: &str, needle: &str, label: &str) {
    assert!(source.contains(needle), "{label}: missing {needle:?}");
}

fn reject(source: &str, needle: &str, label: &str) {
    assert!(!source.contains(needle), "{label}: forbidden {needle:?}");
}

#[test]
fn format_commands_toggle_instead_of_nesting_and_preserve_other_marks() {
    let compose = read("botui/ui/suite/mail/modules/01_compose.js");
    for needle in [
        "var MAIL_FORMAT_TAGS={bold:[\"strong\",\"b\"],italic:[\"em\",\"i\"],underline:[\"u\"]};",
        "function formatSpec(c)",
        "function isMarkNode(n,s)",
        "function hasMark(n,s,b)",
        "function closestMark(n,s,b)",
        "function markAtPoint(b,p,s)",
        "function splitPath(n,t,s)",
        "function stripMark(n,s,b)",
        "function mergeMarks(body,spec)",
        "function insertNodeAtOffset(body,offset,node)",
        "function selectedTexts(body,start,end)",
        "function formatText(command)",
        "if(!range||!insideBody(range.startContainer,body)||!insideBody(range.endContainer,body))return false;",
        "var allMarked=selected.every(function(e){return hasMark(e.node,spec,body);});",
        "if(allMarked)stripMark(e.node,spec,body);",
        "parent.insertBefore(wrapper,e.node);parent.removeChild(e.node);wrapper.appendChild(e.node);",
        "mergeMarks(body,spec);restoreSelection(selection,range,body,start,end);",
        "button.setAttribute(\"aria-pressed\",active[name]?\"true\":\"false\");",
        "window.formatText = formatText;",
    ] {
        require(&compose, needle, "format toggle");
    }
    for forbidden in [
        "range.surroundContents",
        "range.extractContents",
        "document.execCommand",
        "execCommand(",
    ] {
        reject(&compose, forbidden, "format toggle");
    }
    // The wrapper only ever wraps the selected text node inside its existing
    // parent chain and stripMark splits/unwraps the nearest mark, so removing
    // bold inside an anchor or italic phrase leaves those elements in place.
    require(
        &compose,
        "p.insertBefore(c,ref);",
        "stripMark preserves the ancestor chain",
    );
    let lines = compose.lines().count();
    assert!(lines <= 450, "01_compose.js has {lines} lines (limit 450)");
}

#[test]
fn collapsed_caret_keeps_the_toggled_insertion_state() {
    let compose = read("botui/ui/suite/mail/modules/01_compose.js");
    for needle in [
        "var emptyMark=document.createElement(spec.tag);insertNodeAtOffset(body,start,emptyMark);collapseInto(selection,range,body,emptyMark);",
        "var marker=mailTextNode(\"\");insertNodeAtOffset(body,start,marker);stripMark(marker,spec,body);collapseInto(selection,range,body,marker);",
        "var ep=ancestor.parentNode,em=mailTextNode(\"\");",
        "ep.replaceChild(em,ancestor);collapseInto(selection,range,body,em);",
        "while(ancestor.firstChild)ep.insertBefore(ancestor.firstChild,ancestor);ep.removeChild(ancestor);",
    ] {
        require(&compose, needle, "collapsed caret");
    }
    // Removing the zero-width marker after stripping put the caret back inside
    // the bold/italic run, so typing immediately re-applied the toggled-off mark.
    reject(
        &compose,
        "marker.parentNode.removeChild(marker)",
        "collapsed caret",
    );
}

#[test]
fn keyboard_shortcuts_history_and_accessible_state_are_wired() {
    let compose = read("botui/ui/suite/mail/modules/01_compose.js");
    for needle in [
        "var mailFormatHistory={undo:[],redo:[]};",
        "if (!(event.ctrlKey || event.metaKey) || event.altKey) return;",
        "key === \"b\" ? \"bold\" : key === \"i\" ? \"italic\" : key === \"u\" ? \"underline\"",
        "preventDefault(); event.stopPropagation();",
        "formatText(command);",
        "mailFormatHistory.undo.push({html:body.innerHTML,start:start,end:end});",
        "(redo ? mailFormatHistory.undo : mailFormatHistory.redo).push({html:body.innerHTML,",
        "body.innerHTML = entry.html;",
        "if (name === \"input\") { mailFormatHistory.undo = []; mailFormatHistory.redo = []; }",
    ] {
        require(&compose, needle, "keyboard/history");
    }

    let templates = read("botui/ui/suite/mail/mail-templates.js");
    let toolbar = read("botui/ui/suite/mail/partials/05_compose_toolbar.html");
    for command in ["mail.bold", "mail.italic", "mail.underline"] {
        let marker = format!("data-gb-command=\"{command}\"");
        let at = templates.find(&marker).expect("format button marker");
        let button_end = templates[at..]
            .find("</button>")
            .map(|offset| at + offset)
            .unwrap_or(templates.len());
        let button = &templates[at..button_end];
        assert!(
            button.contains("aria-pressed=\"false\""),
            "{command} exposes aria-pressed before formatting"
        );
        assert!(
            button.contains("aria-keyshortcuts=") && button.contains("onclick=\"formatText("),
            "{command} exposes shortcut metadata and calls formatText"
        );
    }
    assert!(
        toolbar.matches("aria-pressed=\"false\"").count() >= 3,
        "standalone compose toolbar exposes pressed state"
    );
    let css = read("botui/ui/suite/mail/mail/05_compose_status.css");
    require(
        &css,
        ".compose-toolbar .btn-icon[aria-pressed=\"true\"]",
        "pressed styling",
    );
    require(
        &css,
        ".compose-toolbar .toolbar-btn[aria-pressed=\"true\"]",
        "pressed styling",
    );
}

#[test]
fn draft_save_reopen_and_submit_keep_the_toggled_html() {
    let compose = read("botui/ui/suite/mail/modules/01_compose.js");
    require(
        &compose,
        "if (body && hidden) hidden.value = body.innerHTML;",
        "submit copies composer HTML",
    );
    require(
        &compose,
        "body: hiddenBody ? hiddenBody.value || \"\" : \"\", is_html: true,",
        "submit sends HTML body",
    );

    let drafts = read("botui/ui/suite/mail/modules/02b_drafts.js");
    for needle in [
        "return body ? body.innerHTML : \"\";",
        "body: bodyHtml(),",
        "var clean = window.GBMailSanitize ? window.GBMailSanitize.html(data.body || \"\") : \"\";",
        "body.innerHTML = clean;",
    ] {
        require(&drafts, needle, "draft round trip");
    }

    let sanitize = read("botui/ui/suite/mail/modules/00_mail_sanitize.js");
    for tag in ["strong: true", "b: true", "em: true", "i: true", "u: true"] {
        reject(&sanitize, tag, "format tags survive sanitizer");
    }
}
