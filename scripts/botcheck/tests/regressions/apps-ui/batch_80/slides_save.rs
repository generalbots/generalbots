//! Port of `issue_4140_slides_save_identity_offline.js`.

use crate::apps_ui::batch_80::batch_common::common::{Checks, LOCALES};
use crate::apps_ui::batch_80::batch_common::office_outcome::normalize;
use serde_json::json;

fn receipt_for(body: &serde_json::Value, app: &str) -> (String, String) {
    let outcome = normalize(body, Some(app), "save", None);
    (outcome.title(), outcome.receipt_lines().join("\n"))
}

pub fn run(checks: &mut Checks) {
    let root = crate::apps_ui::batch_80::batch_common::common::repo_root();
    let module = "botui/ui/suite/slides/modules/01b_save_close.js";
    checks.file_contains(
        &root,
        module,
        "window.GBSlidesClose",
        "the Slides close module exposes its API",
    );
    checks.file_contains(
        &root,
        module,
        "app.gbBeforeClose = async function",
        "the slides app gets an async gbBeforeClose hook",
    );
    checks.file_contains(
        &root,
        module,
        "retry: retrySave",
        "the close module exposes a retry",
    );

    let durable = json!({
        "success": true,
        "id": "deck1",
        "fidelity": "model_only",
        "target": {
            "bucket": "gbo",
            "path": "users/user-a/presentations/deck1.json",
            "in_place": true
        },
        "message": "Saved to users/user-a/presentations/deck1.json"
    });
    let legacy = json!({
        "success": true,
        "id": "deck1",
        "fidelity": "model_only",
        "message": "Presentation saved successfully"
    });
    let empty_target = json!({
        "success": true,
        "id": "deck1",
        "fidelity": "model_only",
        "target": { "bucket": "", "path": "", "in_place": false },
        "message": "Presentation saved successfully"
    });

    checks.check(
        normalize(&durable, Some("slides"), "save", None).ok,
        "a Slides model-only save with a target is a real save",
    );
    let legacy_slides = normalize(&legacy, Some("slides"), "save", None);
    checks.check(
        !legacy_slides.ok,
        "a Slides model-only receipt without a target renders as not saved",
    );
    checks.check(
        legacy_slides.reason.as_deref() == Some("not_persisted"),
        "the local-only receipt carries the not_persisted reason",
    );
    checks.check(
        normalize(&legacy, Some("docs"), "save", None).ok,
        "Docs keeps its server-side model-only copy as a save",
    );
    let empty_slides = normalize(&empty_target, Some("slides"), "save", None);
    checks.check(
        !empty_slides.ok,
        "a Slides model-only response whose target has no bucket/path is not a save",
    );
    checks.check(
        empty_slides.reason.as_deref() == Some("not_persisted"),
        "the identity-less target carries the not_persisted reason",
    );
    checks.check(
        normalize(&empty_target, Some("docs"), "save", None).ok,
        "Docs keeps its model-only copy as a save when the target has no identity",
    );
    checks.check(
        normalize(&empty_target, Some("sheet"), "save", None).ok,
        "Sheet keeps its model-only copy as a save when the target has no identity",
    );
    let notice_source = checks.read(&root, "botui/ui/suite/js/office-save-notice.js");
    checks.contains_in(
        &notice_source,
        "slides-save-not-persisted",
        "the shared receipt renders the not-saved text instead of a legacy success message",
    );

    let legacy_receipt = receipt_for(&legacy, "slides");
    checks.check(
        legacy_receipt.0 != "Saved",
        "the shared receipt does not title a targetless 200 as Saved",
    );
    checks.check(
        legacy_receipt.0 == "Save failed",
        "the shared receipt titles a targetless 200 as Save failed",
    );
    checks.check(
        legacy_receipt.1.contains("Not saved"),
        "the shared receipt body says the presentation was not saved",
    );
    let empty_receipt = receipt_for(&empty_target, "slides");
    checks.check(
        empty_receipt.0 != "Saved",
        "the shared receipt does not title an identity-less target 200 as Saved",
    );
    checks.check(
        empty_receipt.1.contains("Not saved"),
        "the shared receipt body says an identity-less target was not saved",
    );
    checks.check(
        receipt_for(&empty_target, "docs").0 == "Saved",
        "Docs keeps its green Saved receipt for a model-only copy without a target",
    );
    checks.check(
        receipt_for(&empty_target, "sheet").0 == "Saved",
        "Sheet keeps its green Saved receipt for a model-only copy without a target",
    );

    crate::apps_ui::batch_80::batch_common::slides_close::run(checks);

    let save = checks.read(
        &root,
        "botserver/crates/botslides/src/handlers/presentations/save.rs",
    );
    checks.contains_in(
        &save,
        "\"code\": \"slides_save_unavailable\"",
        "a save without Drive answers the typed slides_save_unavailable code",
    );
    checks.contains_in(&save, "\"retryable\": true", "the refusal is retryable");
    checks.contains_in(
        &save,
        "model_identity",
        "the save records the deck object identity",
    );
    checks.check(
        !save.contains("Presentation saved successfully"),
        "the unconditional success message is gone",
    );
    checks.contains_in(
        &save,
        "PresentationSaveResponse::model_saved",
        "a model-only save reports model_saved with its identity",
    );
    let report = checks.read(
        &root,
        "botserver/crates/botslides/src/types/save_report.rs",
    );
    checks.contains_in(
        &report,
        "pub fn model_saved",
        "the save response can carry the deck object as its target",
    );
    checks.check(
        !report.contains("pub fn model_only"),
        "the target-less model_only success constructor is gone",
    );

    for locale in LOCALES {
        let relative = format!("botlib/locales/{locale}/ui-apps-runtime.ftl");
        checks.file_contains(
            &root,
            &relative,
            "slides-save-not-persisted =",
            format!("{locale} defines the not-saved status key"),
        );
    }
}
