use super::*;

#[test]
fn slides_save_close_3672() {
    let root = common::repo_root();
    let mut checks = Checks::new();

    let module = "botui/ui/suite/slides/modules/01b_save_close.js";
    checks.file_contains(&root, module, "window.GBSlidesClose", "the Slides close module exposes its API");
    checks.file_contains(
        &root,
        module,
        "app.gbBeforeClose = async function",
        "the slides app gets an async gbBeforeClose hook",
    );
    checks.file_contains(&root, module, "pending: function", "pending() is exposed");
    checks.file_contains(&root, module, "hasUnsaved: function", "hasUnsaved() is exposed");
    checks.file_contains(&root, module, "GBModal", "discard asks through GBModal");
    checks.file_contains(&root, module, "modal.confirm(", "discard uses GBModal.confirm");
    checks.file_contains(&root, module, "cancelLabel:", "the confirm offers an explicit cancel action");
    checks.file_contains(&root, module, "\"htmx:beforeRequest\"", "htmx saves are tracked before request");
    checks.file_contains(&root, module, "\"htmx:afterRequest\"", "htmx saves are tracked after request");
    checks.file_contains(&root, module, "/api/slides/save", "the title flush posts the deck save route");

    let mut model = SlidesCloseModel::new();
    model.queue_write("/api/slides/element/update", "POST", None);
    let first = model.begin_close();
    checks.check(
        first == CloseStep::Wait,
        "close waits for the pending deck write instead of dropping it",
    );
    model.finish_write(true);
    let flushed = model.begin_close();
    checks.check(
        flushed == CloseStep::Closed(true),
        "close succeeds after the write is flushed",
    );
    checks.check(model.pending() == 0, "the write queue is empty after the flush");
    checks.check(
        model.prompts.is_empty(),
        "a clean flush closes without asking the user",
    );

    model.queue_write("/api/slides/element/update", "POST", None);
    checks.check(
        model.begin_close() == CloseStep::Wait,
        "failed close still waits for the pending write",
    );
    model.finish_write(false);
    let kept = model.begin_close();
    checks.check(
        kept == CloseStep::Closed(false),
        "\"keep editing\" returns false so the window stays open",
    );
    checks.check(
        model.prompts.len() == 1,
        "a failed deck write asks through GBModal.confirm",
    );
    checks.check(
        model.prompts[0]
            .cancel_label
            .as_deref()
            .map(|label| !label.is_empty())
            .unwrap_or(false),
        "the confirm offers an explicit keep-editing action",
    );
    checks.check(
        model.has_unsaved(),
        "the unsaved state survives the cancelled close",
    );

    model.allow_discard = true;
    let closed = model.begin_close();
    checks.check(
        closed == CloseStep::Closed(true),
        "discarding clears the unsaved state and allows the close",
    );
    checks.check(
        model.prompts.len() == 2,
        "the second close asks again while the edit is still unsaved",
    );

    model.title_input("Quarterly Review");
    let after_title = model.begin_close();
    let title_requests = model
        .requests
        .iter()
        .filter(|request| request.url == "/api/slides/save")
        .collect::<Vec<_>>();
    checks.check(
        after_title == CloseStep::Closed(true),
        "a title edit is flushed before the window closes",
    );
    checks.check(
        title_requests.len() == 1
            && title_requests[0].body_name.as_deref() == Some("Quarterly Review"),
        "the flushed title carries the edited deck name",
    );
    checks.check(
        model.prompts.len() == 2,
        "the flushed title does not ask for a discard",
    );

    model.htmx_before_request("/api/slides/slide/notes");
    let htmx_wait = model.begin_close();
    checks.check(
        htmx_wait == CloseStep::Wait,
        "close waits for an in-flight htmx deck save",
    );
    model.htmx_after_request("/api/slides/slide/notes", true);
    let htmx_done = model.begin_close();
    checks.check(
        htmx_done == CloseStep::Closed(true),
        "the htmx deck save is flushed before close",
    );

    checks.finish("3672_slides_save_close");
}

#[test]
fn about_fluent_placeholders() {
    let root = common::repo_root();
    let mut checks = Checks::new();
    let files = [
        "about-inline.js",
        "about-update.js",
        "about-licenses-search.js",
    ];
    let helper_re = match Regex::new(r"(?s)function t\(key, fallback, params\) \{.*?\n  \}") {
        Ok(re) => re,
        Err(err) => {
            assert!(false, "about helper regex: {err}");
            return;
        }
    };
    for file in files {
        let relative = format!("botui/ui/suite/about/{file}");
        let source = read_text(&root, &relative);
        checks.contains_in(
            &source,
            "gbT(key, fallback, params)",
            format!("{file} forwards params to gbT"),
        );
        checks.contains_in(
            &source,
            r"\\$?",
            format!("{file} understands the Fluent \"{{ $name }}\" token shape"),
        );
        let helper = helper_re
            .find(&source)
            .map(|matched| matched.as_str().to_string());
        checks.check(
            helper.is_some(),
            format!("{file} exposes the t() helper"),
        );

        let rendered = text_helpers::about_t(
            Some("Compilada em { $date } · commit { $hash }"),
            "Built {date}",
            &[("date", "2026-12-14"), ("hash", "077ee3ea")],
        );
        checks.check(
            rendered == "Compilada em 2026-12-14 · commit 077ee3ea",
            format!("{file} removes raw Fluent placeholders ({rendered})"),
        );
        checks.check(
            !rendered.contains('{'),
            format!("{file} leaves no brace token in the output"),
        );
    }

    let fallback = text_helpers::about_t(None, "commit {hash}", &[("hash", "abc123")]);
    checks.check(
        fallback == "commit abc123",
        "fallback token is substituted without gbT",
    );

    checks.finish("about_fluent_placeholders");
}

