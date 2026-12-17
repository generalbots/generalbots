use serde_json::json;

use super::super::common::{check, root_path, suite_file};
use super::super::mini_dom::{create_document, NodeExt};
use super::docs::{sanitize_html, DocsHarness};
use super::sheets::SheetsHarness;
use super::slides::{
    is_deck_write, is_durable_save, is_save_request, save_failure, target_from_body, SlidesHarness,
};

#[test]
fn docs_save_close_sanitize_and_reopen_contract() {
    let mut docs = DocsHarness::new();
    docs.bind_docs_close();
    check(docs.docs_close_bound, "bindDocsClose binds app.gbBeforeClose");
    docs.schedule_save("a", "earlier", None);
    docs.flush_doc_save("a");
    check(docs.requests.len() == 1, "first debounce flush starts the earlier write");
    let rich = r#"<p><strong>Bold</strong> <em>italic</em></p><table><tbody><tr><td style="color: red;">Cell</td></tr></tbody></table>"#;
    docs.set_article_html(rich);
    docs.schedule_save("a", rich, Some("Report"));
    docs.schedule_save("b", "<u>second</u>", None);
    check(docs.request_close_docs(), "first close starts the close guard");
    let still_mounted = docs.article_connected;
    check(docs.request_close_docs(), "second close joins the same close guard");
    check(
        docs.finish_close_docs(),
        "close resolves after flushing the queued a save",
    );
    docs.flush_and_complete("b");
    check(still_mounted, "article stays mounted while save flushes");
    check(!docs.article_connected, "article is disconnected after close");
    check(docs.requests.len() == 3, "earlier, Report and second requests ran");
    let saved_a = match docs.saved_value("a") {
        Some(value) => value.clone(),
        None => {
            assert!(false, "missing saved a payload");
            return;
        }
    };
    let saved_b = match docs.saved_value("b") {
        Some(value) => value.clone(),
        None => {
            assert!(false, "missing saved b payload");
            return;
        }
    };
    check(saved_a["title"] == "Report", "saved a keeps the renamed title");
    check(
        saved_b["content"] == "<u>second</u>",
        "saved b keeps its content",
    );
    let reopened_html = sanitize_html(saved_a["content"].as_str());
    let doc = create_document();
    let article = doc.create_element("article");
    article.set_inner_html(&reopened_html);
    let strong = match article.query_selector("strong") {
        Some(node) => node,
        None => {
            assert!(false, "strong missing after reopen");
            return;
        }
    };
    let em = match article.query_selector("em") {
        Some(node) => node,
        None => {
            assert!(false, "em missing after reopen");
            return;
        }
    };
    let td = match article.query_selector("td") {
        Some(node) => node,
        None => {
            assert!(false, "td missing after reopen");
            return;
        }
    };
    check(strong.text_content() == "Bold", "reopen keeps strong text");
    check(em.text_content() == "italic", "reopen keeps em text");
    let style_attr = td.get_attribute("style").unwrap_or_default();
    let color = style_attr
        .split(';')
        .find_map(|part| {
            let mut pieces = part.splitn(2, ':');
            let key = pieces.next().unwrap_or("").trim();
            let value = pieces.next().unwrap_or("").trim();
            if key == "color" {
                Some(value.to_string())
            } else {
                None
            }
        })
        .unwrap_or_default();
    check(color == "red", "reopen keeps the cell text color");
}

#[test]
fn docs_sanitize_self_test_cases() {
    let cases: [(&str, Option<&str>, Option<&str>, &str); 6] = [
        (
            "formatting preserved",
            Some("<p>Hello <b>world</b></p>"),
            Some("<b>world</b>"),
            "",
        ),
        (
            "script removed",
            Some("<p>a</p><script>alert(1)</script><p>b</p>"),
            None,
            "alert(1)",
        ),
        (
            "event handler removed",
            Some("<img src=\"x\" onerror=\"alert(1)\">"),
            None,
            "onerror",
        ),
        (
            "javascript url removed",
            Some("<a href=\"javascript:alert(1)\">x</a>"),
            None,
            "javascript:",
        ),
        (
            "iframe removed",
            Some("<iframe src=\"x\"></iframe>ok"),
            None,
            "<iframe",
        ),
        (
            "obfuscated url removed",
            Some("<a href=\"java\nscript:alert(1)\">x</a>"),
            None,
            "script:alert",
        ),
    ];
    let mut passed = 0;
    for (name, input, keep, drop) in cases {
        let output = sanitize_html(input).to_lowercase();
        let ok = match keep {
            Some(keep) => output.contains(keep.to_lowercase().as_str()),
            None => !output.contains(drop.to_lowercase().as_str()),
        };
        check(ok, &format!("docs sanitize case failed: {name}"));
        if ok {
            passed += 1;
        }
    }
    check(passed == 6, "docs sanitizer selfTest passes all cases");
    let link = sanitize_html(Some("<a href=\"/x\">x</a>"));
    check(
        link.contains("rel=\"noopener noreferrer\"") && link.contains("target=\"_blank\""),
        "links get noopener noreferrer and _blank",
    );
}

#[test]
fn sheets_format_flush_precedes_close_save() {
    let mut sheets = SheetsHarness::new();
    sheets.format(json!({
        "sheet_id": "budget",
        "style": {"font_weight": "bold"}
    }));
    check(
        sheets.pending_writes_for("budget") == 1,
        "format is tracked as a pending write",
    );
    let closed = sheets.gb_before_close();
    check(closed, "gbBeforeClose succeeds after flushing format");
    check(
        sheets.call_urls()
            == vec![
                "/api/sheet/format".to_string(),
                "/api/sheet/save".to_string()
            ],
        "format response is awaited before save is posted",
    );
    check(
        sheets.calls[0].body == json!({
            "sheet_id": "budget",
            "style": {"font_weight": "bold"}
        }),
        "format request body is preserved",
    );
    check(
        sheets.calls[1].body == json!({
            "name": "Budget",
            "action": "save",
            "id": "budget"
        }),
        "save payload uses the sheet name, action and id",
    );
    let mut clean = SheetsHarness::new();
    check(clean.gb_before_close(), "clean sheet closes without saving");
    check(clean.calls.is_empty(), "clean sheet makes no requests");
    let mut modified = SheetsHarness::new();
    modified.title_modified = true;
    check(modified.gb_before_close(), "modified title still closes after save");
    check(
        modified.call_urls() == vec!["/api/sheet/save".to_string()],
        "modified title posts save",
    );
}

#[test]
fn slides_flush_before_close_and_cancel_discard_contract() {
    let mut slides = SlidesHarness::new();
    slides.load_save_close();
    slides.start_fetch("/api/slides/element/update", "POST");
    check(slides.pending == 1, "element update is tracked as a pending write");
    check(slides.request_close_slides(), "close starts");
    let mounted_while_flushing = slides.host_mounted;
    check(mounted_while_flushing, "window stays mounted while flushing");
    slides.finish_fetch("/api/slides/element/update", "POST", true);
    check(slides.pending == 0, "completed write decrements pending");
    check(slides.finish_close_slides(), "close resolves after flush");
    check(!slides.host_mounted, "window is unmounted after flush");
    check(
        slides.request_urls() == vec!["/api/slides/element/update".to_string()],
        "only the in-flight update request is present",
    );
    check(
        slides.confirm_calls.is_empty(),
        "clean flush does not ask to discard",
    );

    let mut cancel = SlidesHarness::new();
    cancel.mode_fail = true;
    cancel.load_save_close();
    cancel.start_fetch("/api/slides/element/update", "POST");
    cancel.request_close_slides();
    let mounted_during = cancel.host_mounted;
    cancel.finish_fetch("/api/slides/element/update", "POST", false);
    let first_close = cancel.finish_close_slides();
    let kept = cancel.host_mounted;
    let asked = cancel.confirm_calls.len();
    cancel.confirm_answer = true;
    cancel.request_close_slides();
    let second_close = cancel.finish_close_slides();
    check(mounted_during, "window stays mounted while failing flush settles");
    check(!first_close, "cancelled discard keeps close unresolved");
    check(kept, "host remains connected after cancel");
    check(asked == 1, "one discard confirmation is shown");
    check(second_close, "discard confirms and closes");
    check(!cancel.host_mounted, "window unmounts after discard confirmation");
}

#[test]
fn slides_durability_and_failure_helpers() {
    check(is_save_request("/api/slides/save"), "save endpoint recognized");
    check(is_save_request("/api/slides/save?x=1"), "save query recognized");
    check(!is_save_request("/api/slides/save-as"), "other routes are not save");
    check(is_deck_write("/api/slides/save", "POST"), "save is a deck write");
    check(is_deck_write("/api/slides/element/update", "POST"), "element update is a deck write");
    check(is_deck_write("/api/slides/slide/reorder?x=1", "PATCH"), "slide reorder is a deck write");
    check(!is_deck_write("/api/slides/save", "GET"), "GET save is not a deck write");
    check(!is_deck_write("/api/slides/export", "POST"), "export is not a deck write");
    check(!is_deck_write("/api/slides/ai", "POST"), "AI call is not a deck write");

    check(!is_durable_save(None), "missing body is not durable");
    check(!is_durable_save(Some(&json!({}))), "empty body is not durable");
    check(!is_durable_save(Some(&json!({"success": true}))), "bare success is not durable");
    check(
        !is_durable_save(Some(&json!({"success": false, "durable": true}))),
        "success false refuses durable",
    );
    check(
        !is_durable_save(Some(&json!({"ok": false, "server_id": "x"}))),
        "ok false refuses durable",
    );
    check(is_durable_save(Some(&json!({"durable": true}))), "durable flag is durable");
    check(is_durable_save(Some(&json!({"server_id": "d1"}))), "server_id is durable");
    check(is_durable_save(Some(&json!({"serverId": "d1"}))), "serverId is durable");
    check(
        is_durable_save(Some(&json!({"fidelity": "not_written"}))),
        "not_written fidelity remains durable for close",
    );
    check(
        is_durable_save(Some(&json!({"target": {"path": "p"}}))),
        "target path is durable",
    );
    check(
        is_durable_save(Some(&json!({"save_target": {"bucket": "b"}}))),
        "save_target bucket is durable",
    );
    check(
        !is_durable_save(Some(&json!({"target": {"path": ""}}))),
        "empty target is not durable",
    );
    check(
        is_durable_save(Some(&json!({"write_back": {"state": "ok", "path": "p"}}))),
        "ok write_back path is durable",
    );
    check(
        !is_durable_save(Some(&json!({"write_back": {"state": "failed", "path": "p"}}))),
        "failed write_back is not durable",
    );

    let target = target_from_body(Some(&json!({
        "target": {"bucket": "b", "path": "p", "in_place": true}
    })));
    check(
        target == Some(json!({"bucket": "b", "path": "p", "in_place": true})),
        "targetFromBody normalizes target",
    );
    let from_write_back = target_from_body(Some(&json!({
        "write_back": {"state": "ok", "bucket": "b", "path": "p", "in_place": true}
    })));
    check(
        from_write_back == Some(json!({"bucket": "b", "path": "p", "in_place": true})),
        "targetFromBody falls back to write_back",
    );
    check(
        target_from_body(Some(&json!({"target": {"path": ""}}))).is_none(),
        "empty target normalizes to none",
    );

    check(save_failure(0, None)["reason"] == "offline", "offline failure");
    check(save_failure(401, None)["reason"] == "denied", "401 denied");
    check(save_failure(403, None)["retryable"] == false, "403 is not retryable");
    check(save_failure(500, None)["reason"] == "temporary", "500 temporary");
    check(
        save_failure(400, Some("slides_save_unavailable"))["reason"] == "temporary",
        "unavailable code maps to temporary",
    );
    check(save_failure(404, None)["reason"] == "deleted", "404 deleted");
    check(save_failure(400, None)["reason"] == "failed", "other failure");
}

#[test]
fn office_save_close_source_contract() {
    let docs_save = suite_file("docs/modules/02_save.js");
    let docs_sanitize = suite_file("docs/docs-sanitize.js");
    let window_state = suite_file("js/window-manager/04_window_state.js");
    let sheet_b = suite_file("sheet/sheet-inline/01_sidebar_b.js");
    let sheet_api = suite_file("sheet/js/constants/05_sheet_api.js");
    let slides_close = suite_file("slides/modules/01b_save_close.js");
    for snippet in [
        "function bindDocsClose(article)",
        "app.gbBeforeClose = async function ()",
        "await flushDocSave(id);",
        "if (!docsWrites.has(id)) return true;",
        "entry.running = Promise.resolve().then(write).finally(function () {",
        "if (!entry.next && !entry.failed && !entry.sourceUnchanged) docsWrites.delete(id);",
        "function scheduleSave(id, content)",
        "entry.timer = setTimeout(function () { flushDocSave(docId); }, SAVE_DEBOUNCE_MS);",
    ] {
        check(docs_save.contains(snippet), &format!("docs 02_save.js keeps: {snippet}"));
    }
    for snippet in [
        "var BLOCKED_TAGS = [\"script\", \"iframe\", \"object\", \"embed\", \"form\", \"meta\", \"link\", \"base\"];",
        "var URL_ATTRS = [\"href\", \"src\", \"xlink:href\", \"action\", \"formaction\"];",
        "function isScriptUrl(value)",
        "global.docsSanitizeHtml = sanitize;",
        "el.setAttribute(\"rel\", \"noopener noreferrer\");",
        "el.setAttribute(\"target\", \"_blank\");",
    ] {
        check(
            docs_sanitize.contains(snippet),
            &format!("docs-sanitize.js keeps: {snippet}"),
        );
    }
    for snippet in [
        "if (app && typeof app.gbBeforeClose === \"function\"",
        "host.gbClosing = Promise.resolve().then(() => app.gbBeforeClose())",
        "host.inert = true;",
        "this._closeNow(id, opts)",
    ] {
        check(
            window_state.contains(snippet),
            &format!("04_window_state.js keeps: {snippet}"),
        );
    }
    for snippet in [
        "async function saveSheet(arg)",
        "if (api && api.flush) await api.flush(id);",
        "var payload = { name: name, action: 'save' };",
        "fetch('/api/sheet/save'",
    ] {
        check(sheet_b.contains(snippet), &format!("sheet 01_sidebar_b.js keeps: {snippet}"));
    }
    for snippet in [
        "const writes = D.pendingWrites || (D.pendingWrites = new Map());",
        "while (writes.has(id))",
        "const results = await Promise.all(writes.get(id));",
        "post(\"/api/sheet/format\", body)",
        "app.gbBeforeClose = async function ()",
        "saved = await window.saveSheet(app) === true;",
        "if (!writes.has(id) && !revisions.has(id) && !(titleInput && titleInput.dataset.modified)) return true;",
    ] {
        check(
            sheet_api.contains(snippet),
            &format!("sheet 05_sheet_api.js keeps: {snippet}"),
        );
    }
    for snippet in [
        "function isDurableSave(body)",
        "function isDeckWrite(input, init)",
        "function isSaveRequest(url)",
        "state.pending += 1;",
        "state.quiesce = state.quiesce.then(function () {",
        "while (state.pending > 0) await state.quiesce;",
        "app.gbBeforeClose = async function ()",
        "function confirmDiscard()",
        "state.fetchTracked = true;",
        "window.GBSlidesClose = {",
    ] {
        check(
            slides_close.contains(snippet),
            &format!("slides 01b_save_close.js keeps: {snippet}"),
        );
    }
    for rel in [
        "botui/ui/suite/docs/docs-view-html.js",
        "botui/ui/suite/sheet/sheet-inline/01_sidebar_a.js",
    ] {
        check(root_path(rel).exists(), &format!("loaded office module exists: {rel}"));
    }
}
