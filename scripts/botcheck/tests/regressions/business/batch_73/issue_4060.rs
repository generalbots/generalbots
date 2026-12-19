use super::alt_model::{
    build_form_data, clean, language_supported, read_description, render_alt, AltController,
    DescribeResult, Description, FileRef, FormData,
};
use super::support::{all_captures, catalog_file, parse_ftl, read, suite, LOCALES};
use std::collections::BTreeMap;

const FILE_A: FileRef = FileRef {
    name: "catalog-mug.png",
    size: 2048,
    kind: "image/png",
};
const FILE_B: FileRef = FileRef {
    name: "catalog-kettle.png",
    size: 4096,
    kind: "image/png",
};
const EDITED: &str = "Blue mug with its handle on the left";

fn ok(description: &str) -> DescribeResult {
    DescribeResult::Ok(Some((description.to_string(), "fixture".to_string())))
}

#[test]
fn alt_text_review_flow_suggest_fail_compare_stale_decorative_language() {
    let mut env_calls: Vec<(FileRef, FormData)> = Vec::new();
    let mut clipboard: Vec<String> = Vec::new();
    let mut controller = AltController::new("product-listing");
    assert_eq!(controller.provider_calls(), 0, "mounting the panel must not call the provider");
    controller.set_file(Some(FILE_A.clone()));
    assert_eq!(controller.provider_calls(), 0, "selecting a file must not call the provider by itself");
    let drafted = controller.suggest_now(ok("A green mug with a handle on the left."));
    if let Some(file) = drafted.file.clone() {
        let config = controller.snapshot();
        env_calls.push((file, build_form_data(&FILE_A, "concise", &config.language)));
    }
    assert_eq!(drafted.status, "ready");
    assert_eq!(drafted.text, "A green mug with a handle on the left.");
    assert_eq!(controller.provider_calls(), 1, "one explicit describe action means one provider call");
    controller.set_text(EDITED);
    let copied = controller.copy(Some(&mut clipboard));
    assert!(copied.0, "copy succeeds");
    assert_eq!(copied.1, EDITED);
    assert_eq!(clipboard.last().map(String::as_str), Some(EDITED), "the clipboard must contain the reviewed wording only");
    assert_eq!(controller.provider_calls(), 1);
    let form = build_form_data(&FILE_A, "concise", "product-listing");
    assert_eq!(form.get_file("file"), Some(FILE_A.clone()), "the request carries the selected file");
    let prompt = form.get_text("prompt").unwrap_or_default();
    assert!(prompt.to_lowercase().contains("one short sentence"), "concise style shapes the prompt");
    assert!(prompt.to_lowercase().contains("product listing"), "the purpose shapes the prompt");
    let _ = env_calls;
    assert_eq!(prompt.find(FILE_A.name), None, "the filename never leaks into the prompt shown or copied");
    assert_eq!(form.entries.len(), 2, "only the file and prompt are sent");

    let mut opened = AltController::new("product-listing");
    opened.set_file(Some(FILE_A.clone()));
    assert_eq!(opened.provider_calls(), 0, "opening the panel is not a describe request");
    let opened_html = render_alt(&opened);
    assert!(opened_html.contains(r#"id="visionAltText""#));
    assert!(opened_html.contains(r#"id="visionAltDecorative""#));

    let mut failed = AltController::new("product-listing");
    failed.set_file(Some(FILE_A.clone()));
    let first = failed.suggest_now(DescribeResult::Err);
    assert_eq!(first.status, "failed");
    assert_eq!(first.text, "", "nothing is invented when the backend fails");
    failed.set_text(EDITED);
    let retry = failed.suggest_now(DescribeResult::Err);
    assert_eq!(retry.status, "failed");
    assert_eq!(retry.text, EDITED, "a failed retry keeps the human wording");
    assert_eq!(failed.provider_calls(), 2);
    let mut manual_clip: Vec<String> = Vec::new();
    let copied_manual = failed.copy(Some(&mut manual_clip));
    assert_eq!(copied_manual.1, EDITED, "manual writing stays copyable without the backend");

    let mut delayed = AltController::new("product-listing");
    delayed.set_file(Some(FILE_A.clone()));
    let pending_id = delayed.begin_suggest();
    let request_id = match pending_id {
        Some(value) => value,
        None => {
            assert!(false, "suggest started");
            return;
        }
    };
    delayed.set_text(EDITED);
    let settled = delayed.settle(request_id, ok("A green mug."));
    assert_eq!(settled.text, EDITED, "a delayed result must not replace manual text");
    assert_eq!(settled.status, "compare", "the reviewer is offered a comparison instead");
    assert_eq!(settled.pending, "A green mug.");
    delayed.set_text("Blue mug, handle on the left.");
    let kept = delayed.keep_mine();
    assert_eq!(kept.text, "Blue mug, handle on the left.");
    assert_eq!(kept.pending, "", "keeping the edit drops the offered draft");
    let applied = delayed.use_suggestion();
    assert_eq!(applied.text, "Blue mug, handle on the left.", "nothing is applied after the reviewer declines");

    let mut retried = AltController::new("product-listing");
    retried.set_file(Some(FILE_A.clone()));
    retried.set_text(EDITED);
    let comparison = retried.suggest_now(ok("A green mug with a handle on the left."));
    assert_eq!(comparison.text, EDITED);
    assert_eq!(comparison.status, "compare");
    let applied = retried.use_suggestion();
    assert_eq!(applied.text, "A green mug with a handle on the left.", "use the draft is explicit");
    assert!(!retried.snapshot().manual);

    let mut stale = AltController::new("product-listing");
    stale.set_file(Some(FILE_A.clone()));
    let stale_id = match stale.begin_suggest() {
        Some(value) => value,
        None => {
            assert!(false, "suggest started");
            return;
        }
    };
    stale.set_file(Some(FILE_B.clone()));
    let settled = stale.settle(stale_id, ok("A green mug."));
    assert_eq!(settled.status, "stale");
    assert_eq!(settled.text, "", "a draft for a replaced image is discarded");
    assert_eq!(settled.file, Some(FILE_B.clone()));

    let mut decorative = AltController::new("product-listing");
    decorative.set_file(Some(FILE_A.clone()));
    let drafted = decorative.suggest_now(ok("A green mug with a handle on the left."));
    decorative.set_text(&drafted.text);
    let off = decorative.set_decorative(true);
    assert_eq!(off.status, "decorative");
    let skipped = decorative.suggest_now(ok("ignored"));
    assert_eq!(skipped.status, "decorative", "a decorative image is never described");
    assert_eq!(decorative.provider_calls(), 1, "no extra provider call for a decorative image");
    let mut deco_clip: Vec<String> = Vec::new();
    let copied = decorative.copy(Some(&mut deco_clip));
    assert!(copied.0);
    assert!(copied.2, "decorative copy result");
    assert_eq!(deco_clip.last().map(String::as_str), Some(""), "a decorative image copies an intentionally empty value");
    decorative.set_decorative(false);
    let mut restored_clip: Vec<String> = Vec::new();
    let restored = decorative.copy(Some(&mut restored_clip));
    assert_eq!(restored.1, "A green mug with a handle on the left.");

    let mut language = AltController::new("product-listing");
    language.set_file(Some(FILE_A.clone()));
    let unsupported = language.set_language("pt-BR");
    assert!(!unsupported.language_supported);
    let result = language.suggest_now(ok("ignored"));
    assert_eq!(result.status, "language-unavailable");
    assert_eq!(language.provider_calls(), 0, "an unavailable language never reaches the provider");
    assert!(language_supported("en"));
    assert!(!language_supported("pt-BR"), "the selector tells the truth");

    assert_eq!(clean("  \"Blue   mug\"\n"), "Blue mug");
    assert_eq!(clean("\u{201c}Blue mug\u{201d} "), "Blue mug");
    let parsed = read_description(Some("  A photo\n of a mug. "), Some("botmodels"));
    assert_eq!(
        parsed,
        Some(Description {
            text: "A photo of a mug.".to_string(),
            backend: "botmodels".to_string()
        })
    );
    assert_eq!(read_description(None, Some("botmodels")), None);
    assert_eq!(read_description(Some("   "), None), None);

    let mut escaped = AltController::new("product-listing");
    escaped.set_file(Some(FILE_A.clone()));
    escaped.set_text(r#"<img src=x onerror="alert(1)">"#);
    let html = render_alt(&escaped);
    assert!(!html.contains("<img src=x"), "the draft is escaped");
    assert!(html.contains("&lt;img src=x"));
    assert!(html.contains(r#"id="visionAltText""#));
    assert!(html.contains(r#"role="status" aria-live="polite""#), "state changes are announced");
    assert!(html.contains("visionAltHint"), "the textarea points at the guidance");
    assert!(html.contains(r#"id="visionAltDecorative""#));
}

#[test]
fn alt_text_catalogs_and_vision_wiring() {
    let module_source = format!(
        "{}\n{}",
        read("botui/ui/suite/vision/modules/23_alt_text.js"),
        read("botui/ui/suite/vision/modules/23b_alt_text_view.js")
    );
    let mut keys = all_captures(&module_source, r#"t\("(vision-alt-[\w-]+)""#, 1);
    keys.sort();
    keys.dedup();
    assert!(keys.len() >= 25, "the module should ship a full message set, found {}", keys.len());
    for locale in LOCALES {
        let source = catalog_file(locale, "suite-apps-extra.ftl");
        let entries: BTreeMap<String, String> = parse_ftl(&source);
        for key in &keys {
            assert!(entries.contains_key(key), "{locale} is missing {key}");
            assert!(!entries.get(key).map_or(true, |value| value.is_empty()), "{locale} has an empty value for {key}");
        }
        assert!(source.contains("vision-alt-tab"), "{locale} needs the tab label");
        let long = entries.get("vision-alt-tab").map(String::len).unwrap_or(0);
        assert!(long >= 5, "{locale} tab label is unexpectedly short");
    }
    let html = suite("vision/vision.html");
    assert!(html.contains(r#"data-tab="describe""#), "the action is a tab in Vision");
    assert!(html.contains(r#"data-i18n="vision-alt-tab""#), "the tab label comes from the catalog");
    assert!(html.contains("23_alt_text.js"), "the alt-text module is loaded");
}
