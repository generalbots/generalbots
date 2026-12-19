use super::office_notice::NoticeStore;
use super::office_outcome::{is_degraded, normalize, Options};
use super::read;
use super::repo_root;
use crate::apps_ui::batch_19::folder_impl_src::check;
use serde_json::{json, Map, Value};
use std::collections::BTreeMap;

fn opts(app: &str) -> Options {
    Options {
        kind: None,
        app: Some(app.to_string()),
        filename: None,
    }
}

fn export_opts(app: &str, filename: &str) -> Options {
    Options {
        kind: Some("export".to_string()),
        app: Some(app.to_string()),
        filename: Some(filename.to_string()),
    }
}

fn assert_contains(text: &str, needle: &str, label: &str) {
    check(text.contains(needle), &format!("{label} :: {text}"));
}

fn assert_missing(text: &str, needle: &str, label: &str) {
    check(!text.contains(needle), &format!("{label} :: {text}"));
}

fn refusal(overrides: Option<Map<String, Value>>) -> Value {
    let mut body = json!({
        "id": "doc-1",
        "success": true,
        "target": {"bucket": "u.gbai", "path": "docs/u/doc-1.json", "in_place": false},
        "overwrote": false,
        "previous_size": 4096,
        "new_size": 2048,
        "fidelity": "model_only",
        "fidelity_reason": "doc_save_fidelity_refused",
        "untouched_source": {"bucket": "u.gbai", "path": "report.docx", "in_place": false},
        "docx_patch": {
            "preserved": 0,
            "re_emitted": 0,
            "warnings": [{"code": "paragraph_count_drift", "source": 11, "model": 12}]
        },
        "message": "Saved to docs/u/doc-1.json (the opened file report.docx was left untouched)"
    });
    if let Some(overrides) = overrides {
        if let Some(map) = body.as_object_mut() {
            for (key, value) in overrides {
                map.insert(key, value);
            }
        }
    }
    body
}

pub fn run_3270() {
    let root = repo_root();
    let outcome_src = read(&root, "botui/ui/suite/js/office-save-outcome.js");
    let notice_src = read(&root, "botui/ui/suite/js/office-save-notice.js");
    check(
        outcome_src.contains("window.GBOfficeOutcome")
            && notice_src.contains("window.GBOfficeSaveNotice")
            && notice_src.contains("show: show")
            && notice_src.contains("fromHeaders: fromHeaders"),
        "GBOfficeSaveNotice.show/fromHeaders are exposed",
    );

    let mut notice = NoticeStore::new();

    notice.show(
        &json!({
            "success": true,
            "id": "doc-1",
            "target": {"bucket": "bot.gbai", "path": "notes.docx", "in_place": true},
            "fidelity": "in_place",
            "message": "Saved to notes.docx"
        }),
        &opts("docs"),
    );
    let text = notice.visible_text();
    assert_contains(&text, "Written in place: notes.docx", "in-place path missing");
    assert_contains(&text, "Fidelity: in place", "in-place fidelity missing");
    assert_missing(&text, "Save failed", "success must not say failed");
    check(notice.host.class_name.contains("is-ok"), "success state expected");

    notice.show(
        &json!({
            "success": true,
            "target": {"bucket": "bot.gbai", "path": "deck.gbslides.pptx", "in_place": false},
            "fidelity": "preserved"
        }),
        &opts("slides"),
    );
    let text = notice.visible_text();
    assert_contains(&text, "Written as a copy: deck.gbslides.pptx", "copy path missing");
    assert_contains(&text, "the opened file is unchanged", "copy must state original untouched");
    assert_contains(&text, "Fidelity: preserved", "preserved fidelity missing");
    check(notice.host.class_name.contains("is-ok"), "copy of preserved package is success");

    notice.show(
        &json!({
            "success": true,
            "target": {"bucket": "bot.gbai", "path": "deck.gbslides.pptx", "in_place": false},
            "fidelity": "regenerated",
            "reason": "structural_change",
            "message": "Saved to deck.gbslides.pptx (the opened file was left untouched)"
        }),
        &opts("slides"),
    );
    let text = notice.visible_text();
    assert_contains(&text, "Saved with a warning", "degraded title missing");
    assert_contains(&text, "Fidelity: regenerated", "regenerated fidelity missing");
    assert_contains(&text, "Why: the slide structure changed", "reason missing");
    assert_contains(&text, "Some formatting from the source may be lost.", "warning line missing");
    check(notice.host.class_name.contains("is-warn"), "warn state expected");

    notice.show(
        &json!({
            "success": true,
            "target": {"bucket": "bot.gbai", "path": "budget.xlsx", "in_place": true},
            "fidelity": "preserved",
            "cells_preserved": 12,
            "cells_reemitted": 1,
            "passthrough_warning_count": 2,
            "warnings": ["rich_text_flattened", "formula_structure_lost"]
        }),
        &opts("sheet"),
    );
    let text = notice.visible_text();
    assert_contains(&text, "Cells kept byte-identical: 12", "preserved count missing");
    assert_contains(&text, "Cells re-emitted: 1", "re-emitted count missing");
    assert_contains(&text, "Rich text was flattened to plain text.", "rich-text warning missing");
    assert_contains(&text, "shared/array structure was lost", "formula warning missing");
    check(notice.host.class_name.contains("is-warn"), "typed warnings are degradation");

    notice.show(
        &json!({
            "success": true,
            "target": {"bucket": "bot.gbai", "path": "docs/contract.html", "in_place": false},
            "fidelity": "html",
            "message": "Saved to docs/contract.html (the opened file contract.docx was left untouched: the format cannot carry the edit)"
        }),
        &opts("docs"),
    );
    let text = notice.visible_text();
    assert_contains(&text, "Saved with a warning", "untouched source must warn");
    assert_contains(&text, "only the General Bots copy changed", "html-only warning missing");
    check(notice.host.class_name.contains("is-warn"), "html-only is warning");

    notice.show(
        &json!({"success": false, "message": "HTTP 500"}),
        &opts("docs"),
    );
    let text = notice.visible_text();
    assert_contains(&text, "Save failed", "failure title missing");
    assert_contains(&text, "HTTP 500", "failure detail missing");
    assert_missing(&text, "Fidelity:", "failed write reports no fidelity");
    check(notice.host.class_name.contains("is-error"), "error state expected");
    assert_missing(&text, "Saved", "failed write must not claim saved");

    notice.show(
        &json!({
            "success": true,
            "fidelity": "not_written",
            "reason": "write_failed",
            "message": "Presentation saved, but the Drive copy was not updated"
        }),
        &opts("slides"),
    );
    let text = notice.visible_text();
    assert_contains(&text, "Saved with a warning", "not-written must warn");
    assert_contains(&text, "Fidelity: not written to Drive", "not-written fidelity missing");
    assert_contains(&text, "the Drive file could not be written", "write reason missing");
    assert_contains(&text, "the Drive file was not updated", "not-written warning missing");
    check(notice.host.class_name.contains("is-warn"), "not-written is warning");

    notice.show(
        &json!({
            "success": true,
            "target": {"path": "notes.docx", "in_place": true},
            "fidelity": "in_place"
        }),
        &Options::default(),
    );
    check(notice.host.attr("role") == Some("status"), "role=status missing");
    check(notice.host.attr("aria-live") == Some("polite"), "aria-live=polite missing");
    check(notice.host.attr("aria-atomic") == Some("true"), "aria-atomic missing");
    check(!notice.host.hidden, "notice must be visible after save");
    let dismiss_ok = notice
        .host
        .children
        .first()
        .and_then(|head| head.children.last())
        .and_then(|button| button.attr("aria-label"))
        == Some("Dismiss save notice");
    check(dismiss_ok, "dismiss label missing");
    notice.dismiss();
    check(notice.host.hidden, "dismiss must hide notice");
    check(notice.host.children.is_empty(), "dismiss must clear notice body");

    notice.show(
        &json!({
            "success": true,
            "model_saved": true,
            "write_back": {"state": "ok", "path": "budget.xlsx", "in_place": true, "attempts": 1},
            "message": "Saved to budget.xlsx"
        }),
        &opts("sheet"),
    );
    let ok_text = notice.visible_text();
    assert_contains(&ok_text, "Written in place: budget.xlsx", "write_back ok target missing");

    notice.show(
        &json!({
            "success": false,
            "model_saved": true,
            "write_back": {"state": "failed", "code": "storage_failed", "path": "budget.xlsx", "attempts": 3},
            "message": "the write to budget.xlsx failed (storage_failed)"
        }),
        &opts("sheet"),
    );
    let failed_text = notice.visible_text();
    assert_contains(&failed_text, "Save failed", "write_back failure must not read saved");
    assert_contains(&failed_text, "the Drive file could not be written", "write failure reason missing");
    check(notice.host.class_name.contains("is-error"), "write_back failure is error");

    notice.show(
        &json!({
            "success": true,
            "message": "Saved as budget.gbsheet.xlsx (the opened file was left untouched: no source workbook was retained)"
        }),
        &opts("sheet"),
    );
    let text = notice.visible_text();
    assert_contains(&text, "Saved", "server message missing");
    assert_contains(&text, "budget.gbsheet.xlsx", "server message must name copy");
    assert_missing(&text, "The server did not report", "must not contradict message naming file");

    let mut headers = BTreeMap::new();
    headers.insert("x-gb-xlsx-fidelity".to_string(), "regenerated".to_string());
    headers.insert(
        "x-gb-xlsx-fidelity-reason".to_string(),
        "non-ooxml-source".to_string(),
    );
    headers.insert("x-gb-cells-preserved".to_string(), "0".to_string());
    notice.from_headers(&headers, &export_opts("sheet", "budget.xlsx"));
    let text = notice.visible_text();
    assert_contains(&text, "Exported with a warning", "degraded export title missing");
    assert_contains(&text, "File: budget.xlsx", "export filename missing");
    assert_contains(&text, "Fidelity: regenerated", "export fidelity missing");
    assert_contains(&text, "the source file is not an OOXML package", "export reason missing");
}

pub fn run_3301() {
    let docs = opts("docs");
    let mut notice = NoticeStore::new();

    notice.show(&refusal(None), &docs);
    let text = notice.visible_text();
    check(!notice.host.hidden, "notice must be visible");
    check(!notice.host.class_name.contains("is-ok"), "refusal must not render is-ok");
    check(notice.host.class_name.contains("is-warn"), "refusal must render is-warn");
    assert_contains(&text, "Saved with a warning", "degraded title missing");
    assert_contains(&text, "the Drive file was not updated", "must state Drive file not updated");
    assert_missing(&text, "may be lost", "refusal does not lose formatting in file");

    notice.show(&refusal(None), &docs);
    let text = notice.visible_text();
    assert_contains(&text, "left untouched: report.docx", "untouched Drive file must be named");

    notice.show(&refusal(None), &docs);
    let text = notice.visible_text();
    assert_missing(&text, "doc_save_fidelity_refused", "raw machine code must not reach reader");
    assert_contains(&text, "Why:", "reason line missing");

    notice.show(&refusal(None), &docs);
    let text = notice.visible_text();
    assert_contains(&text, "could not be preserved", "unpreserved section missing");
    assert_contains(&text, "11", "source count missing");
    assert_contains(&text, "12", "model count missing");
    assert_missing(&text, "paragraph_count_drift", "raw warning code leaked");
    assert_missing(&text, "more warning", "rendered patch warning counted again");

    let mut overrides = Map::new();
    overrides.insert(
        "docx_patch".to_string(),
        json!({"preserved": 0, "re_emitted": 0, "warnings": [{"code": "unpatchable_paragraph", "paragraph": 4}]}),
    );
    notice.show(&refusal(Some(overrides)), &docs);
    let text = notice.visible_text();
    assert_contains(&text, "4", "paragraph number missing");
    assert_missing(&text, "unpatchable_paragraph", "raw code leaked");

    let mut overrides = Map::new();
    overrides.insert(
        "docx_patch".to_string(),
        json!({"preserved": 0, "re_emitted": 0, "warnings": [{"code": "package_unreadable", "detail": "docx_patch_not_a_package"}]}),
    );
    notice.show(&refusal(Some(overrides)), &docs);
    let text = notice.visible_text();
    assert_missing(&text, "package_unreadable", "raw code leaked");
    assert_contains(&text, "could not be read", "unreadable package warning missing");

    notice.show(
        &json!({
            "id": "doc-2",
            "success": true,
            "target": {"bucket": "u.gbai", "path": "report.docx", "in_place": true},
            "fidelity": "in_place",
            "docx_patch": {"preserved": 9, "re_emitted": 2, "warnings": []},
            "message": "Saved to report.docx"
        }),
        &docs,
    );
    let text = notice.visible_text();
    assert_contains(&text, "Written in place: report.docx", "in-place path missing");
    check(notice.host.class_name.contains("is-ok"), "clean patch stays success");
    assert_missing(&text, "could not be preserved", "nothing was refused");

    notice.show(
        &json!({"id": "doc-3", "success": true, "fidelity": "model_only", "message": "Saved"}),
        &docs,
    );
    let text = notice.visible_text();
    check(!notice.host.class_name.contains("is-warn"), "no untouched object means no refusal");
    assert_missing(&text, "left untouched", "nothing was left untouched");

    for code in [
        "docx_patch_refused",
        "doc_save_not_representable",
        "doc_save_regenerate_failed",
    ] {
        let mut overrides = Map::new();
        overrides.insert("fidelity_reason".to_string(), Value::String(code.to_string()));
        notice.show(&refusal(Some(overrides)), &docs);
        let text = notice.visible_text();
        assert_contains(&text, "Why:", &format!("reason line missing for {code}"));
        assert_missing(&text, code, &format!("raw code {code} leaked"));
        check(notice.host.class_name.contains("is-warn"), &format!("{code} must warn"));
    }

    notice.show(
        &json!({
            "success": true,
            "target": {"bucket": "u.gbai", "path": "report.docx", "in_place": false},
            "fidelity": "regenerated",
            "reason": "paragraph_count_drift",
            "docx_patch": {
                "preserved": 0,
                "re_emitted": 0,
                "warnings": [{"code": "paragraph_count_drift", "source": 11, "model": 12}]
            }
        }),
        &docs,
    );
    let text = notice.visible_text();
    assert_missing(&text, "paragraph_count_drift", "raw code leaked");
    assert_contains(&text, "The file has 11", "drift named with counts");

    for (code, needle) in [
        ("table_style_change", "changed its style or formatting"),
        ("table_structure_change", "changed its rows, columns, spans or cells"),
    ] {
        let mut overrides = Map::new();
        overrides.insert(
            "docx_patch".to_string(),
            json!({
                "preserved": 0,
                "re_emitted": 0,
                "warnings": [{"code": code, "table": 0}]
            }),
        );
        notice.show(&refusal(Some(overrides)), &docs);
        let text = notice.visible_text();
        assert_contains(&text, "Table 0", &format!("table number missing for {code}"));
        assert_contains(&text, needle, &format!("table detail missing for {code}"));
        assert_missing(&text, code, &format!("raw table warning {code} leaked"));
    }

    let root = repo_root();
    let outcome_src = read(&root, "botui/ui/suite/js/office-save-outcome.js");
    check(
        outcome_src.contains("table_style_change")
            && outcome_src.contains("table_structure_change")
            && outcome_src.contains("office-save-patch-table-style-change")
            && outcome_src.contains("office-save-patch-table-structure-change"),
        "table refusals map to localized UI copy",
    );
    for locale in [
        "en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN",
    ] {
        let catalog = read(&root, &format!("botlib/locales/{locale}/office-save.ftl"));
        for key in [
            "office-save-patch-table-style-change = ",
            "office-save-patch-table-structure-change = ",
            "office-save-rebuild-copy-action = ",
            "office-save-rebuild-copy-detail = ",
        ] {
            check(
                catalog.contains(key),
                &format!("{locale} catalog has {key}"),
            );
        }
    }

    let state = normalize(&refusal(None), &docs);
    check(
        state
            .untouched
            .as_ref()
            .and_then(|target| target.path.as_deref())
            == Some("report.docx"),
        "untouched_source not normalised",
    );
    check(is_degraded(&state), "refusal is degraded save");
}
