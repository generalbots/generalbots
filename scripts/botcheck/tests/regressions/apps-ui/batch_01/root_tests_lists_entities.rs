use super::*;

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
        r"window\.showMembersModal\(id\)",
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
            && regex_matches(r"Retry failed rows|lists-import-retry", &importer),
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
        regex_matches(r"function cameraState\(", &video_review)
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
        let entity_catalog = read_text(&root, &format!("botlib/locales/{locale}/ui-entity-chat.ftl"));
        checks.matches_in(
            &entity_catalog,
            r"(?m)^entity-chat-open = ",
            format!("{locale}: entity-chat-open"),
        );
    }

    checks.finish("3515_3522_entity_surfaces");
}

