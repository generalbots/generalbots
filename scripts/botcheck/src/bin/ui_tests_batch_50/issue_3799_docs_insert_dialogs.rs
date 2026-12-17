use super::support::OrAssert;
use super::docs_authoring_model::{field, Authoring};
use super::support::{require_text, suite};


#[test]
fn image_dialog_names_document_labels_fields_and_starts_on_address() {
    let mut env = Authoring::new();
    assert!(env.open_image());
    let request = env.dialog.clone().or_assert("image dialog open");
    assert_eq!(request.title, "Insert image");
    assert!(request.description.contains("Q3 Report"));
    let labels: Vec<&str> = request.fields.iter().map(|item| item.label.as_str()).collect();
    assert_eq!(labels, vec!["Image address", "Alt text"]);
    let url = field(&request, "url");
    let alt = field(&request, "alt");
    assert_eq!(url.kind, "url");
    assert!(url.required);
    assert!(alt.required, "alt text is required so the image is described");
    assert_eq!(env.active_focus, "url", "focus starts on address");
    assert_eq!(request.confirm_label, "Insert image");
    assert_eq!(request.cancel_label, "Cancel");
    assert_eq!(env.saves, 0);
    env.cancel_dialog();
    assert!(env.dialog.is_none());
    assert!(env.images.is_empty(), "Cancel inserted an image");
}

#[test]
fn empty_and_malformed_image_values_are_announced_next_to_fields() {
    let mut env = Authoring::new();
    env.open_image();
    assert!(!env.submit_image("", ""));
    assert!(env.dialog.is_some(), "invalid input keeps dialog open");
    assert_eq!(
        env.errors.get("url").map(String::as_str),
        Some("Enter an address starting with https:// or http://.")
    );
    assert_eq!(
        env.errors.get("alt").map(String::as_str),
        Some("Describe the image in a few words.")
    );
    assert!(!env.status_hidden);
    assert!(env.images.is_empty());

    assert!(!env.submit_image("ftp://example.com/pic.png", "Quarterly chart"));
    assert!(env.dialog.is_some(), "a bad scheme keeps dialog open");
    assert!(env.errors.contains_key("url"));
    assert!(!env.errors.contains_key("alt"), "alt text was accepted and retained");
    assert!(env.images.is_empty());
    env.cancel_dialog();
    assert!(env.dialog.is_none());
}

#[test]
fn valid_image_inserts_one_labelled_picture_and_saves_once() {
    let mut env = Authoring::new();
    env.open_image();
    assert!(env.submit_image("https://example.com/pic.png", "Quarterly chart"));
    assert!(env.dialog.is_none(), "dialog closes after insertion");
    assert_eq!(env.images.len(), 1);
    assert_eq!(env.images[0].src, "https://example.com/pic.png");
    assert_eq!(env.images[0].alt, "Quarterly chart");
    assert_eq!(env.images[0].class_name, "docs-image");
    assert_eq!(env.saves, 1, "insertion schedules exactly one save");
}

#[test]
fn escape_closes_image_dialog_without_inserting_and_restores_trigger() {
    let mut env = Authoring::new();
    env.open_image();
    env.escape_dialog();
    assert!(env.dialog.is_none(), "Escape closes the dialog");
    assert!(env.images.is_empty(), "Escape inserts nothing");
    assert_eq!(env.active_focus, "docs-insert-image", "focus returns to trigger");
}

#[test]
fn link_dialog_seeds_selection_validates_address_and_inserts_label() {
    let mut env = Authoring::new();
    env.open_link();
    let request = env.dialog.clone().or_assert("link dialog open");
    assert_eq!(request.title, "Insert link");
    assert!(request.description.contains("Quarterly results"));
    assert!(field(&request, "url").required);
    assert_eq!(field(&request, "text").value, "Quarterly results");
    assert_eq!(env.active_focus, "url");

    assert!(!env.submit_link("example.com/report", "Read the report"));
    assert!(env.formats.is_empty(), "scheme-less address is not inserted");
    assert_eq!(
        env.errors.get("url").map(String::as_str),
        Some("Enter an address starting with https://, http://, mailto: or tel:.")
    );

    assert!(env.submit_link("https://example.com/report", "Read the report"));
    assert_eq!(env.formats.len(), 1);
    assert_eq!(env.formats[0].command, "insertHTML");
    assert_eq!(
        env.formats[0].html,
        "<a href=\"https://example.com/report\">Read the report</a>"
    );
    assert_eq!(env.saves, 1);
}

#[test]
fn empty_label_reuses_selection_and_mailto_is_accepted() {
    let mut env = Authoring::new();
    env.open_link();
    assert!(env.submit_link("mailto:ana@example.com", ""));
    assert_eq!(env.formats.len(), 1);
    assert_eq!(
        env.formats[0].html,
        "<a href=\"mailto:ana@example.com\">Quarterly results</a>"
    );
    env.open_link();
    assert!(env.submit_link("https://example.com/report", ""));
    assert_eq!(
        env.formats[1].html,
        "<a href=\"https://example.com/report\">Quarterly results</a>",
        "empty label uses selected text before the URL"
    );
}

#[test]
fn shared_shell_declares_44px_controls_and_is_reused_by_both_forms() {
    let style = suite("js/office-task-dialog-style.js");
    for needle in [
        "min-block-size:44px",
        "min-inline-size:44px",
        "@media (max-width:480px)",
        "var STYLE_ID = \"gb-office-task-style\";",
    ] {
        require_text(&style, needle, "shared task shell");
    }
    let authoring_css = suite("docs/modules/01a_authoring_css.js");
    require_text(&authoring_css, "var CSS_ID = \"gb-docs-authoring-css\";", "authoring css id");

    let mut env = Authoring::new();
    assert!(env.open_link());
    let request = env.dialog.clone().unwrap_or_else(|| { assert!(false, "link dialog"); loop {} });
    assert_eq!(request.confirm_label, "Insert link");
    env.cancel_dialog();
    assert!(env.open_image());
    let request = env.dialog.clone().unwrap_or_else(|| { assert!(false, "image dialog"); loop {} });
    assert_eq!(request.title, "Insert image");
    env.cancel_dialog();
    assert_eq!(env.prompts, 0, "generic prompt is not used when shell exists");
}

#[test]
fn fallback_without_task_shell_keeps_explicit_image_form_and_link_prompt() {
    let mut env = Authoring::new();
    env.shell_available = false;
    assert!(!env.open_image(), "shell does not open without its module");
    assert!(env.dialog.is_none());
    env.fallback_image_apply("https://example.com/legacy.png", "Legacy chart");
    assert_eq!(env.images.len(), 1, "legacy image form inserts");
    assert_eq!(env.images[0].src, "https://example.com/legacy.png");
    assert_eq!(env.images[0].alt, "Legacy chart");

    let opening = env.fallback_link_prompt();
    assert_eq!(env.prompts, 1, "fallback link prompt is used");
    assert_eq!(opening, None, "fallback insertLink resolves undefined");
    assert_eq!(env.formats.len(), 1);
    assert_eq!(env.formats[0].command, "createLink", "selection is linked in place");
}

#[test]
fn docs_authoring_source_carries_dialog_copy_validation_and_fallback() {
    let source = suite("docs/modules/09_authoring.js");
    for needle in [
        "\"docs-image\",",
        "\"The image is inserted at the cursor in “{ $name }”.\",",
        "\"Image address\"",
        "\"Alt text\"",
        "type: \"url\"",
        "required: true",
        "\"docs-image-invalid-url\", \"Enter an address starting with https:// or http://.\"",
        "\"docs-image-alt-required\", \"Describe the image in a few words.\"",
        "\"docs-image-insert\", \"Insert image\"",
        "\"docs-link-selected\", \"The link is applied to “{ $text }”.\", { text: selected }",
        "\"docs-link-description\", \"The link is inserted at the cursor.\"",
        "\"Link address\"",
        "\"Text to display\"",
        "\"Leave empty to show the address itself.\"",
        "\"docs-link-invalid\", \"Enter an address starting with https://, http://, mailto: or tel:.\"",
        "gbFormat(\"insertHTML\", '<a href=\"' + esc(url) + '\">' + esc(label) + \"</a>\");",
        "value: selected,",
        "function openImageModalLegacy() {",
        "\"img-url\"",
        "\"img-alt\"",
        "\"img-apply\"",
        "document.getElementById(\"img-apply\").onclick = function () {",
        "window.GBModal.prompt(question, \"https://\")",
        "gbFormat(\"createLink\", url);",
        "window.DocsAuthoringCore = { ensureCss: ensureCss, insertNodeAtCaret: insertNodeAtCaret, insertTable: insertTable, openTableModal: openTableModal, insertImage: insertImage, openImageModal: openImageModal, insertLink: insertLink };",
    ] {
        require_text(&source, needle, "docs authoring");
    }
}
