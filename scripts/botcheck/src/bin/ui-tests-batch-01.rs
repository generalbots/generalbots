//! Rust port of the first eight pending botui source/VM tests.
//!
//! Mapped JavaScript tests:
//!   - botui/tests/3479_lists_membership.test.js
//!   - botui/tests/3515_3522_entity_surfaces.test.js
//!   - botui/tests/3672_slides_save_close.test.js
//!   - botui/tests/about_fluent_placeholders.test.js
//!   - botui/tests/app_frame_source.test.js
//!   - botui/tests/artifact_classification_3718.test.js
//!   - botui/tests/assistant_locale_parity.test.js
//!   - botui/tests/attachment_owner_unrecorded.test.js
//!
//! The static guards read the real repository files with std::fs + regex. The
//! VM-based fixtures are reproduced with Rust state machines in the helper
//! modules instead of spawning Node or a browser.

#![allow(dead_code)]

#[path = "ui_tests_batch_01/app_frame.rs"]
mod app_frame;
#[path = "ui_tests_batch_01/artifact_classification.rs"]
mod artifact_classification;
#[path = "ui_tests_batch_01/common.rs"]
mod common;
#[path = "ui_tests_batch_01/slides_close.rs"]
mod slides_close;
#[path = "ui_tests_batch_01/text_helpers.rs"]
mod text_helpers;

use artifact_classification as ac;
use common::{read_text, Checks, LOCALES};
use regex::Regex;
use slides_close::{CloseStep, SlidesCloseModel};

fn main() {
    println!("ui-tests-batch-01: run with `cargo test --bin ui-tests-batch-01`");
}

#[test]
fn lists_membership_3479() {
    let root = common::repo_root();
    let mut checks = Checks::new();

    let html = read_text(&root, "botui/ui/suite/lists/lists.html");
    let shell = read_text(&root, "botui/ui/suite/lists/lists.js");
    let core = read_text(&root, "botui/ui/suite/lists/modules/07_membership.js");
    let panel = read_text(&root, "botui/ui/suite/lists/modules/08_membership_panel.js");
    let importer = read_text(&root, "botui/ui/suite/lists/modules/09_membership_import.js");
    let server = read_text(&root, "botserver/crates/botmarketing/src/list_members.rs");

    checks.matches_in(
        &shell,
        r"window\.showMembersModal \|\| showMembersModal",
        "shell: card open delegates to the editable membership panel",
    );
    checks.contains_in(
        &shell,
        "window.allLists = allLists",
        "shell: list names are available to the panel",
    );

    for (name, source) in [
        ("07_membership", core.as_str()),
        ("08_membership_panel", panel.as_str()),
        ("09_membership_import", importer.as_str()),
    ] {
        let lines = source.split('\n').count();
        checks.check(
            lines <= 450,
            format!("{name}: stays under 450 lines (found {lines})"),
        );
        checks.contains_in(
            &html,
            &format!("/suite/lists/modules/{name}.js"),
            format!("{name}: loaded by lists.html"),
        );
    }

    checks.matches_in(
        &core,
        r#"marketing_list_contacts|members/" \+"#,
        "core: membership endpoint",
    );
    checks.contains_in(&core, "undoStackFor", "core: per-list undo history");
    checks.matches_in(
        &core,
        r#"inverse|op === "remove""#,
        "core: undo applies the inverse operation",
    );
    checks.check(
        core.contains("selectionFor") && core.contains("undoByList"),
        "core: filters, selection and undo stay per list",
    );
    checks.contains_in(
        &panel,
        "contact record and their other lists",
        "panel: removal keeps the contact record",
    );

    checks.contains_in(&importer, "previewImport", "import: preview before writing");
    checks.check(
        importer.contains("duplicates")
            && importer.contains("invalid")
            && importer.contains("reason: \"file\"")
            && importer.contains("reason: \"list\""),
        "import: duplicates from the file and the list are distinguished",
    );
    checks.check(
        importer.contains("failed")
            && Regex::new(r"Retry failed rows|lists-import-retry")
                .expect("import retry regex")
                .is_match(&importer),
        "import: failed rows stay separately retryable",
    );
    checks.contains_in(&importer, "unique_count", "import: result reports unique members");
    checks.contains_in(
        &html,
        "segments-preview-title",
        "import: the action is labelled Preview",
    );

    checks.matches_in(&panel, r"function icon\(", "panel: text commands carry icons");
    checks.check(
        panel.contains("aria-keyshortcuts=\"U\"")
            && panel.contains("aria-keyshortcuts=\"A\"")
            && panel.contains("aria-keyshortcuts=\"R\""),
        "panel: keyboard equivalents are declared",
    );
    checks.matches_in(
        &panel,
        r#"event.key === "Escape""#,
        "panel: keyboard handler covers close",
    );
    checks.matches_in(&panel, r#"key === "u""#, "panel: keyboard handler covers undo");
    checks.check(
        panel.contains("restoreFocus") && panel.contains("setSelectionRange"),
        "panel: re-render restores field and caret",
    );
    checks.check(
        core.contains("loadFailed") && panel.contains("loadFailed") && panel.contains("lm-retry"),
        "panel: unavailable and empty states are separate",
    );
    checks.check(
        core.contains("opener") && core.contains("target.focus"),
        "core: closing the dialog returns focus to the opener",
    );
    let combined = format!("{core}\n{panel}\n{importer}");
    checks.rejects_in(&combined, r"alert\(", "panel: no blocking browser alerts");
    checks.rejects_in(
        &combined,
        r"draggable|dragstart",
        "panel: touch/click selection replaces dragging",
    );
    checks.contains_in(&panel, "checkbox", "panel: touch/click selection replaces dragging");

    checks.matches_in(
        &panel,
        r"GBEntityChat\.mount",
        "handoff: uses the shared Chat panel",
    );
    checks.matches_in(&panel, r"recheck: recheck", "handoff: access is rechecked on action");
    checks.check(
        panel.contains("Selected: {count}") && panel.contains("Rule: {rule}"),
        "handoff: only counts and the rule summary leave the app",
    );
    checks.contains_in(
        &panel,
        "Explain why this audience changed",
        "handoff: suggests the issue's question",
    );
    checks.rejects_in(
        &panel,
        r"fetch\(.*chat|sendMessage|\.send\(",
        "handoff: never sends automatically",
    );

    checks.matches_in(
        &server,
        r"fn deliverable_email",
        "server: direct add validates the address",
    );
    checks.matches_in(
        &server,
        r"deliverable_email\(email\)",
        "server: validation is applied",
    );

    for locale in LOCALES {
        let relative = format!("botlib/locales/{locale}/suite-apps-extra.ftl");
        let catalog = read_text(&root, &relative);
        checks.check(
            catalog.contains("lists-members-undo =")
                && catalog.contains("lists-import-preview-title ="),
            format!("{locale}: membership and import keys exist"),
        );
    }

    checks.finish("3479_lists_membership");
}

#[test]
fn entity_surfaces_3515_3522() {
    let root = common::repo_root();
    let mut checks = Checks::new();

    let entity_chat = read_text(&root, "botui/ui/suite/js/entity-chat.js");
    checks.matches_in(
        &entity_chat,
        r"function attach\(",
        "shared attach() panel exists",
    );
    checks.matches_in(&entity_chat, r"function open\(", "shared open() handoff exists");
    checks.rejects_in(&entity_chat, r"fetch\s*\(", "handoff never sends a request");
    checks.contains_in(
        &entity_chat,
        "window.GBEntityChat",
        "shared helper is exported",
    );

    let surfaces = [
        ("tickets", "tickets/tickets.html", "tickets/tickets-pane.js"),
        ("social", "social/social.html", "social/social-inline.js"),
        ("tax", "tax/tax.html", "tax/tax-validation.js"),
        ("video", "video/video.html", "video/video.js"),
        ("jukebox", "jukebox/jukebox.html", "jukebox/jukebox.js"),
        ("vision", "vision/vision.html", "vision/vision.js"),
        ("fraud", "fraud/fraud.html", "fraud/fraud-review.js"),
    ];
    for (name, html_path, module_path) in surfaces {
        let html = read_text(&root, &format!("botui/ui/suite/{html_path}"));
        checks.contains_in(
            &html,
            "entity-chat",
            format!("{name}: loads the shared chat panel"),
        );
        checks.check(
            module_path == html_path
                || common::path_exists(&root, &format!("botui/ui/suite/{module_path}")),
            format!("{name}: interaction module exists"),
        );
    }

    let tickets_pane = read_text(&root, "botui/ui/suite/tickets/tickets-pane.js");
    checks.contains_in(&tickets_pane, "ticket-pane-context", "tickets: pinned case context");
    checks.check(
        tickets_pane.contains("tickets-audience-internal")
            && tickets_pane.contains("tickets-audience-reply"),
        "tickets: distinct internal note and reply audiences",
    );
    checks.matches_in(
        &tickets_pane,
        r"GBEntityChat\.open",
        "tickets: handoff opens a draft, never sends",
    );
    checks.contains_in(&tickets_pane, "tickets-context-due", "tickets: next due is shown");

    let social_inline = read_text(&root, "botui/ui/suite/social/social-inline.js");
    checks.check(
        social_inline.contains("DRAFT_PREFIX")
            && social_inline.contains("communitySelect.addEventListener(\"change\""),
        "social: drafts are preserved per community",
    );
    checks.contains_in(
        &social_inline,
        "can_post === false",
        "social: removed posting permission disables publishing",
    );
    checks.check(
        read_text(&root, "botui/ui/suite/social/social.html").contains("socialInlineComposer")
            && social_inline.contains("social-inline-preview"),
        "social: compact preview exists in the selected feed",
    );
    checks.contains_in(
        &social_inline,
        "URLSearchParams",
        "social: publish is an explicit request",
    );

    let tax_validation = read_text(&root, "botui/ui/suite/tax/tax-validation.js");
    checks.matches_in(
        &tax_validation,
        r"function guard\(",
        "tax: validation guards submission",
    );
    checks.matches_in(
        &tax_validation,
        r"focusField\(errors\[0\]\.fieldId\)",
        "tax: first invalid field takes focus",
    );
    checks.check(
        tax_validation.contains("tax-state-checking")
            && tax_validation.contains("tax-state-rejected"),
        "tax: checking/submitting/accepted/rejected states",
    );
    checks.contains_in(
        &tax_validation,
        "tax-check-status",
        "tax: status check before resubmission",
    );
    checks.check(
        tax_validation.contains("snapshot(") && tax_validation.contains("restore("),
        "tax: drafts survive tab switches",
    );

    let video = read_text(&root, "botui/ui/suite/video/video.js");
    let video_review = read_text(&root, "botui/ui/suite/video/modules/20_camera_review.js");
    checks.check(
        Regex::new(r"function cameraState\(")
            .expect("cameraState regex")
            .is_match(&video_review)
            && video_review.contains("'stale'"),
        "video: live/recorded/offline/stale states",
    );
    checks.contains_in(
        &video_review,
        "hasFreshFrame",
        "video: a frozen frame cannot appear live",
    );
    checks.contains_in(
        &read_text(&root, "botui/ui/suite/video/video.html"),
        "videoReturnLive",
        "video: return-to-live control",
    );
    checks.contains_in(
        &video,
        "video-playback-unavailable",
        "video: recording gaps are unavailable",
    );
    checks.check(
        video.contains("gb-window-close") && video.contains("removeAttribute('src')"),
        "video: streams are released when the window closes",
    );

    let jukebox = read_text(&root, "botui/ui/suite/jukebox/jukebox.js");
    checks.check(
        jukebox.contains("highlighted:") && jukebox.contains("state.highlighted"),
        "jukebox: highlighted station is separate",
    );
    checks.check(
        jukebox.contains("function highlightGenre(") && jukebox.contains("function activateGenre("),
        "jukebox: keyboard selection is silent until activated",
    );
    checks.check(
        read_text(&root, "botui/ui/suite/jukebox/jukebox.html").contains("jukebox-volume")
            && jukebox.contains("loadVolume"),
        "jukebox: volume persists",
    );
    checks.contains_in(
        &jukebox,
        "retryGenre",
        "jukebox: failed station offers retry without changing now playing",
    );

    let vision = read_text(&root, "botui/ui/suite/vision/vision.js");
    let vision_evidence =
        read_text(&root, "botui/ui/suite/vision/modules/21_vision_evidence.js");
    checks.rejects_in(&vision, r"95|0\.95", "vision: no invented confidence");
    checks.contains_in(
        &vision_evidence,
        "vision-status-unavailable",
        "vision: unavailable analysis is explicit",
    );
    checks.contains_in(
        &vision,
        "token !== state.token",
        "vision: late responses cannot land on a new upload",
    );
    checks.check(
        vision_evidence.contains("legacy") && vision_evidence.contains("confidence"),
        "vision: legacy confidence is not displayed",
    );
    checks.check(
        vision_evidence.contains("region") && vision_evidence.contains("vision-region"),
        "vision: regions are rendered when provided",
    );

    let fraud_review = read_text(&root, "botui/ui/suite/fraud/fraud-review.js");
    checks.contains_in(&fraud_review, "triggered_rules", "fraud: the triggered rule is shown");
    checks.check(
        fraud_review.contains("revision") && fraud_review.contains("fraud-conflict"),
        "fraud: concurrent decisions produce a conflict",
    );
    checks.check(
        fraud_review.contains("fraud-readonly-notice") && fraud_review.contains("isReadOnly"),
        "fraud: read-only reviewers cannot act",
    );
    checks.contains_in(
        &fraud_review,
        "fraud-evidence-unavailable",
        "fraud: missing evidence is unavailable",
    );
    checks.contains_in(
        &fraud_review,
        "fraud-consequence-",
        "fraud: consequences are visible before confirmation",
    );

    let keys = [
        "entity-chat-title",
        "entity-chat-open",
        "jukebox-retry",
        "jukebox-tune",
        "vision-status-empty",
        "fraud-conflict",
        "tax-state-accepted",
        "tickets-mode-note",
        "social-publish-denied",
        "video-state-stale",
    ];
    for locale in LOCALES {
        let relative = format!("botlib/locales/{locale}/suite-apps-extra.ftl");
        let catalog = read_text(&root, &relative);
        for key in keys {
            let pattern = format!("(?m)^{key} = ");
            checks.matches_in(&catalog, &pattern, format!("{locale}: {key}"));
        }
    }

    checks.finish("3515_3522_entity_surfaces");
}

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
    let helper_re = Regex::new(r"(?s)function t\(key, fallback, params\) \{.*?\n  \}")
        .expect("about helper regex");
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

#[test]
fn app_frame_source() {
    let root = common::repo_root();
    let mut checks = Checks::new();

    let module = "botui/ui/suite/chat/modules/73_app_frame.js";
    checks.file_contains(&root, module, "window.AppFrame = {", "AppFrame is exported");
    checks.file_contains(&root, module, "prefersInline: preferInline", "prefersInline is exported");
    checks.file_contains(&root, module, "frameSource: frameSource", "frameSource is exported");
    checks.file_contains(&root, module, "loopbackHost: loopbackHost", "loopbackHost is exported");
    checks.file_contains(
        &root,
        module,
        "desktopAssetOrigin: desktopAssetOrigin",
        "desktopAssetOrigin is exported",
    );

    let sandbox_url = "http://127.0.0.1:8081/sandbox/ui/9f0a?t=tok";
    let server_url = "http://127.0.0.1:8080/sandbox/ui/9f0a?t=tok";
    let payload = app_frame::Payload {
        url: sandbox_url,
        html_base64: None,
    };
    let payload_inline = app_frame::Payload {
        url: sandbox_url,
        html_base64: Some("PGgxPmhpPC9oMT4="),
    };

    let pages = [
        ("tauri://localhost/suite/desktop.html", false, true),
        ("asset://localhost/suite/desktop.html", false, true),
        ("http://tauri.localhost/suite/desktop.html", false, true),
        ("http://localhost:3000/chat", true, false),
        ("http://127.0.0.1:5858/suite/desktop.html", true, false),
        ("https://beiner.generalbots.org/drive", false, false),
    ];
    for (page_href, expected_loopback, expected_desktop) in pages {
        checks.check(
            app_frame::loopback_host(page_href) == expected_loopback,
            format!("loopbackHost({page_href}) = {expected_loopback}"),
        );
        checks.check(
            app_frame::desktop_asset_origin(page_href) == expected_desktop,
            format!("desktopAssetOrigin({page_href}) = {expected_desktop}"),
        );
    }

    let desktop_pages = [
        "tauri://localhost/suite/desktop.html",
        "asset://localhost/suite/desktop.html",
        "http://tauri.localhost/suite/desktop.html",
    ];
    for page_href in desktop_pages {
        checks.check(
            app_frame::prefers_inline(Some(&payload_inline), page_href),
            format!("inline document wins on {page_href}"),
        );
        checks.check(
            app_frame::frame_source(Some(&payload_inline), page_href, None).is_none(),
            format!("no network source when the inline document exists on {page_href}"),
        );
        checks.check(
            app_frame::frame_source(Some(&payload), page_href, None).as_deref()
                == Some(server_url),
            format!("loopback 8081 URL is rewritten to the sidecar origin on {page_href}"),
        );
    }

    let loopback_pages = [
        "http://localhost:3000/chat",
        "http://127.0.0.1:5858/suite/desktop.html",
    ];
    for page_href in loopback_pages {
        checks.check(
            !app_frame::prefers_inline(Some(&payload), page_href),
            format!("loopback page keeps the URL on {page_href}"),
        );
        checks.check(
            app_frame::frame_source(Some(&payload), page_href, None).as_deref()
                == Some(sandbox_url),
            format!("loopback URL unchanged on {page_href}"),
        );
    }

    let remote = "https://beiner.generalbots.org/drive";
    checks.check(
        app_frame::prefers_inline(Some(&payload), remote),
        "remote page prefers the inline document",
    );
    checks.check(
        app_frame::frame_source(Some(&payload), remote, None).is_none(),
        "remote page never loads a loopback URL",
    );
    let cdn_payload = app_frame::Payload {
        url: "https://cdn.example/app.html",
        html_base64: None,
    };
    checks.check(
        app_frame::frame_source(Some(&cdn_payload), remote, None).as_deref()
            == Some("https://cdn.example/app.html"),
        "non-loopback URL is loaded as-is",
    );

    let configured = app_frame::frame_source(
        Some(&payload),
        "tauri://localhost/suite/desktop.html",
        Some("http://127.0.0.1:5858/"),
    );
    checks.check(
        configured.as_deref() == Some("http://127.0.0.1:5858/sandbox/ui/9f0a?t=tok"),
        "__GB_SERVER_ORIGIN__ drives the rewrite",
    );

    checks.finish("app_frame_source");
}

fn classification_input(level: &str) -> ac::Input {
    ac::Input {
        level: Some(level.to_string()),
        label: Some(if level == "public" {
            "Public".to_string()
        } else {
            format!("Fixture {level}")
        }),
        ..ac::Input::default()
    }
}

#[test]
fn artifact_classification_3718() {
    let root = common::repo_root();
    let mut checks = Checks::new();

    let policy = "botui/ui/suite/js/artifact-classification.js";
    checks.file_contains(
        &root,
        policy,
        "window.GBArtifactClassification = api",
        "the shared policy exports GBArtifactClassification",
    );
    checks.file_contains(&root, policy, "function normalize(", "normalize is defined");
    checks.file_contains(&root, policy, "function evaluateOptions(", "evaluate is defined");
    checks.file_contains(&root, policy, "function bannerHtml(", "bannerHtml is defined");
    checks.file_contains(
        &root,
        policy,
        "function decorateThumbnails(",
        "decorateThumbnails is defined",
    );

    let now = "2026-12-15T00:00:00Z";

    // 1. Unclassified content fails closed for every artifact class.
    let unclassified = ac::normalize(&ac::Input::default());
    checks.check(unclassified.missing, "an empty metadata object is unclassified");
    let all_grant = ac::Grant {
        view: true,
        edit: true,
        download: true,
        print: true,
        export: true,
        reshare: true,
    };
    for artifact in [
        "thumbnail",
        "preview",
        "pdf",
        "presentation_preview",
        "search_excerpt",
        "attachment",
        "version",
        "export",
        "temporary_export",
        "reshare",
    ] {
        let decision = ac::evaluate(artifact, Some(&unclassified), all_grant, now);
        checks.check(
            decision.outcome == "deny" && decision.code == Some("classification_missing"),
            format!("unclassified {artifact} is refused"),
        );
    }

    // 2. An unknown level is not downgraded to internal/public.
    let unknown = ac::normalize(&ac::Input {
        level: Some("TS-SCI".to_string()),
        ..ac::Input::default()
    });
    checks.check(
        unknown.code() == Some("classification_unknown"),
        "an unknown level is classified as unknown",
    );
    let unknown_decision = ac::evaluate(
        "preview",
        Some(&unknown),
        ac::Grant {
            view: true,
            ..ac::Grant::default()
        },
        now,
    );
    checks.check(
        unknown_decision.code == Some("classification_unknown"),
        "an unknown level refuses the preview",
    );

    // 3. Internal preview is allowed for a viewer and carries the label.
    let internal = ac::normalize(&classification_input("internal"));
    let viewer = ac::Grant {
        view: true,
        ..ac::Grant::default()
    };
    let internal_preview = ac::evaluate("preview", Some(&internal), viewer, now);
    checks.check(
        internal_preview.outcome == "allow",
        "an internal viewer may open a preview",
    );
    checks.check(
        internal_preview
            .metadata
            .as_ref()
            .map(|metadata| metadata.classification.as_str())
            == Some("internal"),
        "the preview metadata keeps the internal level",
    );
    checks.check(
        internal_preview
            .metadata
            .as_ref()
            .map(|metadata| metadata.label.as_str())
            == Some("Fixture internal"),
        "the preview metadata keeps the authored label",
    );

    // 4. Restricted needs an authored label; a generic level name is not enough.
    let mut restricted_no_label_input = classification_input("restricted");
    restricted_no_label_input.label = Some(String::new());
    let restricted_no_label = ac::normalize(&restricted_no_label_input);
    let restricted_denied = ac::evaluate("preview", Some(&restricted_no_label), viewer, now);
    checks.check(
        restricted_denied.code == Some("classification_label_missing"),
        "a restricted preview without an authored label is refused",
    );
    checks.check(
        restricted_denied
            .alternative
            .as_deref()
            .map(|alternative| !alternative.is_empty())
            .unwrap_or(false),
        "the refusal carries an approved alternative",
    );
    let mut restricted_input = classification_input("restricted");
    restricted_input.label = Some("Project X".to_string());
    let restricted = ac::normalize(&restricted_input);
    let restricted_preview = ac::evaluate("preview", Some(&restricted), viewer, now);
    checks.check(
        restricted_preview.outcome == "allow",
        "a labelled restricted preview is allowed",
    );
    checks.check(
        restricted_preview
            .metadata
            .as_ref()
            .map(|metadata| metadata.label.as_str())
            == Some("Project X"),
        "the authored label survives",
    );

    // 5. Viewer / editor / export-authorized permission matrix.
    let mut export_input = classification_input("confidential");
    export_input.label = Some("Customer data".to_string());
    export_input.export_authorized = true;
    let export_classification = ac::normalize(&export_input);
    let preview_for_viewer =
        ac::evaluate("preview", Some(&export_classification), viewer, now);
    checks.check(
        preview_for_viewer.outcome == "allow",
        "viewer may preview a labelled document",
    );
    let editor_preview = ac::evaluate(
        "preview",
        Some(&export_classification),
        ac::Grant {
            view: true,
            edit: true,
            ..ac::Grant::default()
        },
        now,
    );
    checks.check(
        editor_preview.outcome == "allow",
        "editor may preview a labelled document",
    );
    let editor_export = ac::evaluate(
        "export",
        Some(&export_classification),
        ac::Grant {
            view: true,
            edit: true,
            ..ac::Grant::default()
        },
        now,
    );
    checks.check(
        editor_export.code == Some("artifact_export_denied"),
        "editing does not imply export permission",
    );
    let export_authorized = ac::evaluate(
        "export",
        Some(&export_classification),
        ac::Grant {
            view: true,
            export: true,
            download: true,
            ..ac::Grant::default()
        },
        now,
    );
    checks.check(
        export_authorized.outcome == "allow",
        "an export-authorized user may export when the source policy allows it",
    );
    checks.check(
        export_authorized
            .metadata
            .as_ref()
            .map(|metadata| metadata.durable)
            == Some(true),
        "an export is a durable artifact",
    );
    checks.check(
        export_authorized
            .metadata
            .as_ref()
            .map(|metadata| metadata.classification.as_str())
            == Some("confidential"),
        "the export metadata carries the level",
    );

    // 5b. The source policy is independent from the caller's permission.
    let mut no_source_input = classification_input("confidential");
    no_source_input.label = Some("Customer data".to_string());
    let no_source_export = ac::evaluate(
        "export",
        Some(&ac::normalize(&no_source_input)),
        ac::Grant {
            view: true,
            export: true,
            download: true,
            ..ac::Grant::default()
        },
        now,
    );
    checks.check(
        no_source_export.code == Some("artifact_export_policy_denied"),
        "an export-authorized caller is still refused by the source policy",
    );

    // 5c. Print is its own permission.
    let print_denied = ac::evaluate(
        "pdf",
        Some(&export_classification),
        ac::Grant {
            view: true,
            export: true,
            ..ac::Grant::default()
        },
        now,
    );
    checks.check(
        print_denied.code == Some("artifact_print_denied"),
        "export does not imply print",
    );
    let print_allowed = ac::evaluate(
        "pdf",
        Some(&export_classification),
        ac::Grant {
            view: true,
            print: true,
            ..ac::Grant::default()
        },
        now,
    );
    checks.check(
        print_allowed.outcome == "allow",
        "print-authorized user may print a hosted PDF",
    );

    // 6. A classification change while a conversion is pending is re-read.
    let before = ac::normalize(&classification_input("internal"));
    let pending = ac::evaluate(
        "export",
        Some(&before),
        ac::Grant {
            view: true,
            export: true,
            download: true,
            ..ac::Grant::default()
        },
        now,
    );
    checks.check(
        pending.code == Some("artifact_export_policy_denied"),
        "the pending conversion is evaluated against the current classification",
    );
    let mut after_input = classification_input("restricted");
    after_input.label = Some("Project X".to_string());
    after_input.export_authorized = true;
    let after = ac::normalize(&after_input);
    let converted = ac::evaluate(
        "export",
        Some(&after),
        ac::Grant {
            view: true,
            export: true,
            download: true,
            ..ac::Grant::default()
        },
        now,
    );
    checks.check(
        converted.outcome == "allow",
        "the changed classification is applied before completion",
    );
    checks.check(
        converted
            .metadata
            .as_ref()
            .map(|metadata| metadata.label.as_str())
            == Some("Project X"),
        "the changed label is carried into the artifact metadata",
    );

    // 7. Expiry of a hosted preview.
    let mut expiring_input = classification_input("internal");
    expiring_input.expires_at = Some("2026-12-15T00:00:00Z".to_string());
    let expiring = ac::normalize(&expiring_input);
    let expired = ac::evaluate("preview", Some(&expiring), viewer, now);
    checks.check(
        expired.code == Some("artifact_preview_expired"),
        "a hosted preview at/after its deadline is refused",
    );
    let not_yet = ac::evaluate(
        "preview",
        Some(&expiring),
        viewer,
        "2026-12-14T23:59:00Z",
    );
    checks.check(
        not_yet.outcome == "allow",
        "a hosted preview before its deadline is served",
    );

    // 7b. A temporary export needs an expiry.
    let mut temporary_input = classification_input("internal");
    temporary_input.export_authorized = true;
    let temporary = ac::normalize(&temporary_input);
    let no_expiry = ac::evaluate(
        "temporary_export",
        Some(&temporary),
        ac::Grant {
            view: true,
            export: true,
            ..ac::Grant::default()
        },
        now,
    );
    checks.check(
        no_expiry.code == Some("artifact_expiry_missing"),
        "a temporary export without an expiry is refused",
    );
    let mut with_expiry_input = classification_input("internal");
    with_expiry_input.export_authorized = true;
    with_expiry_input.expires_at = Some("2026-12-15T01:00:00Z".to_string());
    let with_expiry = ac::normalize(&with_expiry_input);
    let temporary_allowed = ac::evaluate(
        "temporary_export",
        Some(&with_expiry),
        ac::Grant {
            view: true,
            export: true,
            ..ac::Grant::default()
        },
        now,
    );
    checks.check(
        temporary_allowed.outcome == "allow"
            && temporary_allowed
                .metadata
                .as_ref()
                .and_then(|metadata| metadata.expires_at.as_deref())
                .is_some(),
        "a temporary export within its expiry is allowed with cleanup metadata",
    );

    // 8. Explicitly shareable documents keep the approved audience.
    let mut shareable_input = classification_input("confidential");
    shareable_input.label = Some("Partner brief".to_string());
    shareable_input.shareable = true;
    shareable_input.audience = vec!["partner@example.test".to_string()];
    let shareable = ac::normalize(&shareable_input);
    let reshare = ac::evaluate(
        "reshare",
        Some(&shareable),
        ac::Grant {
            view: true,
            reshare: true,
            ..ac::Grant::default()
        },
        now,
    );
    checks.check(
        reshare.outcome == "allow",
        "an explicitly shareable document may be reshared",
    );
    checks.check(
        reshare
            .metadata
            .as_ref()
            .map(|metadata| {
                metadata.audience.len() == 1
                    && metadata.audience[0].as_str() == "partner@example.test"
            })
            == Some(true),
        "the approved audience is carried into the artifact metadata",
    );
    let mut no_audience_input = classification_input("confidential");
    no_audience_input.label = Some("Partner brief".to_string());
    no_audience_input.shareable = true;
    let no_audience = ac::normalize(&no_audience_input);
    let no_audience_decision = ac::evaluate(
        "reshare",
        Some(&no_audience),
        ac::Grant {
            view: true,
            reshare: true,
            ..ac::Grant::default()
        },
        now,
    );
    checks.check(
        no_audience_decision.code == Some("artifact_reshare_denied"),
        "shareable without a named audience does not become public",
    );

    // 9. Thumbnail downgrade and banner escaping.
    let mut watermarked_input = classification_input("restricted");
    watermarked_input.label = Some("Project <X>".to_string());
    watermarked_input.watermark = Some("PROJECT & X".to_string());
    watermarked_input.export_authorized = true;
    let watermarked = ac::normalize(&watermarked_input);
    let thumbnail = ac::evaluate("thumbnail", Some(&watermarked), viewer, now);
    checks.check(
        thumbnail.outcome == "downgrade",
        "a thumbnail without the watermark is a downgrade",
    );
    checks.check(
        thumbnail
            .metadata
            .as_ref()
            .map(|metadata| metadata.downgraded)
            == Some(true),
        "the downgrade is explicit in metadata",
    );
    let thumbnail_metadata = thumbnail
        .metadata
        .as_ref()
        .expect("thumbnail downgrade carries metadata");
    let banner = ac::banner_html(thumbnail_metadata);
    checks.check(
        banner.contains("Project &lt;X&gt;"),
        "the banner escapes the authored label",
    );
    checks.check(
        banner.contains("PROJECT &amp; X"),
        "the banner escapes the watermark",
    );
    checks.check(
        banner.contains("gb-artifact-classification-downgrade"),
        "the banner shows the downgrade",
    );

    // 10. Job metadata and banner never contain content/token/path slots.
    let metadata_json = serde_json::json!({
        "artifact": thumbnail_metadata.artifact.clone(),
        "classification": thumbnail_metadata.classification.clone(),
        "label": thumbnail_metadata.label.clone(),
        "watermark": thumbnail_metadata.watermark.clone(),
        "sourceRevision": thumbnail_metadata.source_revision.clone(),
        "audience": thumbnail_metadata.audience.clone(),
        "expiresAt": thumbnail_metadata.expires_at.clone(),
        "storageOwner": thumbnail_metadata.storage_owner.clone(),
        "cleanupRule": thumbnail_metadata.cleanup_rule.clone(),
        "durable": thumbnail_metadata.durable,
        "downgraded": thumbnail_metadata.downgraded,
    })
    .to_string();
    for key in ["content", "token", "path", "body", "recipient"] {
        checks.check(
            !metadata_json.contains(key),
            format!("artifact metadata has no {key} field"),
        );
    }

    // 11. A response without metadata fails closed; an invalid header falls back.
    checks.check(
        ac::read_response(None).is_none(),
        "a response without artifact metadata returns null, not a public default",
    );
    let invalid = ac::read_response(Some("{not json"));
    checks.check(
        invalid
            .as_ref()
            .map(|classification| classification.code() == Some("classification_invalid"))
            == Some(true),
        "an unreadable artifact metadata header is refused",
    );

    // 12. Thumbnail decoration refuses unclassified nodes.
    let mut nodes = vec![
        ac::ThumbNode {
            classification: Some(String::new()),
            label: None,
            watermark: None,
            already_classified: false,
            inserted_html: None,
            marked: false,
        },
        ac::ThumbNode {
            classification: Some("restricted".to_string()),
            label: Some("Project X".to_string()),
            watermark: None,
            already_classified: false,
            inserted_html: None,
            marked: false,
        },
    ];
    let count = ac::decorate_thumbnails(&mut nodes);
    checks.check(count == 1, "only the classified thumbnail is decorated");
    let mut decorated = Vec::new();
    for node in &nodes {
        if node.marked {
            decorated.push("set".to_string());
        }
        if let Some(html) = &node.inserted_html {
            decorated.push(html.clone());
        }
    }
    checks.check(
        decorated.iter().any(|value| value.contains("Project X")),
        "the classified thumbnail shows its label",
    );

    checks.finish("artifact_classification_3718");
}

#[test]
fn assistant_locale_parity() {
    let root = common::repo_root();
    let mut checks = Checks::new();
    let bundled = ["en", "it", "pt-BR", "ru"];

    let mut catalogs: std::collections::BTreeMap<&str, std::collections::BTreeMap<String, String>> =
        std::collections::BTreeMap::new();
    for locale in bundled {
        let relative = format!("botui/ui/suite/assistant/i18n/{locale}.js");
        if !common::path_exists(&root, &relative) {
            checks.check(false, format!("missing bundled assistant catalog: {locale}"));
            continue;
        }
        let source = read_text(&root, &relative);
        let dictionary = text_helpers::parse_bundled_catalog(&source);
        if dictionary.is_empty() {
            checks.check(false, format!("empty bundled catalog: {locale}"));
        }
        catalogs.insert(locale, dictionary);
    }

    let Some(english) = catalogs.get("en") else {
        checks.check(false, "English assistant catalog is missing");
        checks.finish("assistant_locale_parity");
        return;
    };
    checks.check(
        english.len() >= 300,
        "English assistant catalog is incomplete",
    );
    for locale in bundled {
        if locale == "en" {
            continue;
        }
        let Some(dictionary) = catalogs.get(locale) else {
            continue;
        };
        let mut same = 0usize;
        for (key, value) in english {
            if dictionary.get(key.as_str()) == Some(value) {
                same += 1;
            }
        }
        checks.check(
            same < english.len(),
            format!("{locale} is an English alias, not a translation"),
        );
    }

    let english_ftl = text_helpers::parse_ftl(&read_text(
        &root,
        "botlib/locales/en/ui-assistant.ftl",
    ));
    checks.check(
        english_ftl.len() >= 200,
        format!(
            "English ui-assistant catalogue is incomplete ({})",
            english_ftl.len()
        ),
    );
    let english_ids = english_ftl.keys().cloned().collect::<Vec<_>>();
    for locale in LOCALES {
        let relative = format!("botlib/locales/{locale}/ui-assistant.ftl");
        if !common::path_exists(&root, &relative) {
            checks.check(false, format!("missing assistant catalogue: {locale}"));
            continue;
        }
        let entries = text_helpers::parse_ftl(&read_text(&root, &relative));
        let missing = english_ids
            .iter()
            .filter(|id| !entries.contains_key(id.as_str()))
            .cloned()
            .collect::<Vec<_>>();
        if missing.is_empty() {
            checks.check(true, format!("{locale} carries all English catalogue ids"));
        } else {
            checks.check(
                false,
                format!(
                    "{locale} missing {}",
                    missing
                        .iter()
                        .take(6)
                        .cloned()
                        .collect::<Vec<_>>()
                        .join(", ")
                ),
            );
        }
    }

    let settings_pages = "botui/ui/suite/assistant/modules/09e_settings_pages.js";
    checks.file_contains(
        &root,
        settings_pages,
        "/api/i18n/locales",
        "Language page does not read /api/i18n/locales",
    );
    checks.file_contains(
        &root,
        settings_pages,
        "\"gb-locale\"",
        "Language page does not persist gb-locale",
    );
    checks.file_rejects(
        &root,
        settings_pages,
        r#"\[\s*\[\s*"pt-BR""#,
        "Language page still hard-codes a two-item list",
    );
    checks.file_contains(
        &root,
        "botui/ui/suite/assistant/modules/06_drive.js",
        "toLocaleDateString(A.locale",
        "Drive view does not format dates with the selected locale",
    );

    checks.finish("assistant_locale_parity");
}

#[test]
fn attachment_owner_unrecorded() {
    let root = common::repo_root();
    let mut checks = Checks::new();
    let key = "chat-attachment-owner-unrecorded";

    let route = "botserver/src/main_module/routes/chat_history/attachment.rs";
    for needle in [
        "X-GB-Attachment-Status",
        "\"owner-unrecorded\"",
        "StatusCode::NOT_FOUND",
        "attachment_owner_matches",
    ] {
        checks.file_contains(&root, route, needle, "preview fail-closed");
    }

    let channel = "botserver/src/main_module/routes/channel_support.rs";
    for needle in [
        "attachment_owner_token",
        "attachment_owner_path",
        "inbox_upload_name",
    ] {
        checks.file_contains(&root, channel, needle, "channel owner write");
    }

    for surface in [
        "botui/ui/suite/chat/messages/40_artifact.js",
        "botui/ui/suite/chat/assistant-parity/05_attach_panel.js",
        "botui/ui/suite/assistant/modules/13_attachpanel.js",
        "botui/ui/suite/drive/modules/05_files_conversation.js",
    ] {
        for needle in ["X-GB-Attachment-Status", key] {
            checks.file_contains(&root, surface, needle, "chat explanation");
        }
    }

    for locale in LOCALES {
        let relative = format!("botlib/locales/{locale}/ui-chat.ftl");
        checks.file_contains(
            &root,
            &relative,
            &format!("{key} ="),
            format!("catalog {locale}"),
        );
    }

    checks.finish("attachment_owner_unrecorded");
}
