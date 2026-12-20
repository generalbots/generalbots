use super::support::{
    count_regex, forbid_match, forbid_text, locale_bundle, require_match, require_text,
    suite, LOCALES,
};
use regex::Regex;
use std::collections::{BTreeMap, BTreeSet};

fn strip_comments(source: &str) -> String {
    match Regex::new(r"(?s)/\*.*?\*/") {
        Ok(rx) => rx.replace_all(source, "").to_string(),
        Err(error) => {
            assert!(false, "bad comment regex: {error}");
            source.to_string()
        }
    }
}

fn tag_with_id(source: &str, id: &str) -> String {
    let pattern = format!(r#"<[a-z][^>]*\bid="{}"[^>]*>"#, regex::escape(id));
    match Regex::new(&pattern) {
        Ok(rx) => rx
            .find(source)
            .map(|found| found.as_str().to_string())
            .unwrap_or_default(),
        Err(error) => {
            assert!(false, "bad tag regex for {id}: {error}");
            String::new()
        }
    }
}

fn element_range(source: &str, id: &str) -> Option<(usize, usize, String)> {
    let marker = format!("id=\"{id}\"");
    let at = source.find(&marker)?;
    let open_at = source[..at].rfind('<')?;
    let tail = &source[open_at..];
    let tag_rx = Regex::new(r"^<([a-zA-Z][\w-]*)").ok()?;
    let tag = tag_rx.captures(tail)?.get(1)?.as_str().to_string();
    let open_rx = Regex::new(&format!("(?i)<{}\\b", regex::escape(&tag))).ok()?;
    let close_rx = Regex::new(&format!("(?i)</{}\\s*>", regex::escape(&tag))).ok()?;
    let mut depth = 0usize;
    let mut cursor = open_at;
    while cursor < source.len() {
        let open = open_rx.find(&source[cursor..]).map(|m| (cursor + m.start(), m.end() - m.start()));
        let close = close_rx.find(&source[cursor..]).map(|m| (cursor + m.start(), m.end() - m.start()));
        let close = close?;
        if let Some((open_at_pos, open_len)) = open {
            if open_at_pos < close.0 {
                depth += 1;
                cursor = open_at_pos + open_len;
                continue;
            }
        }
        depth = depth.saturating_sub(1);
        cursor = close.0 + close.1;
        if depth == 0 {
            return Some((open_at, cursor, source[open_at..cursor].to_string()));
        }
    }
    None
}

#[test]
fn slides_workspace_shell_markup_and_responsive_commands() {
    let html = suite("slides/slides.html");
    let css = suite("slides/slides.css");
    let mobile = suite("slides/slides-mobile.css");
    let sidebar = suite("slides/slides-sidebar.css");
    let adapter = suite("slides/modules/08_toolbar_overflow.js");
    let deck_prompt = suite("slides/modules/86_deck_prompt.js");
    let shared_overflow = suite("js/toolbar-overflow.js");

    assert_eq!(
        count_regex(&html, r#"class="slides-document-bar""#, "document bar"),
        1,
        "one compact document bar"
    );
    let doc_start = html.find("<div class=\"slides-document-bar\"").unwrap_or(0);
    let row_start = html
        .find("<div class=\"slides-toolbar-row slides-toolbar-row-main\"")
        .unwrap_or(0);
    let main_start = html.find("<div class=\"slides-main\"").unwrap_or(0);
    assert!(
        doc_start > 0 && row_start > doc_start && main_start > row_start,
        "document bar precedes grouped command row and slide body"
    );
    let doc_bar = &html[doc_start..row_start];
    for id in [
        "slidesFileBtn", "presTitle", "slidesDestination", "slidesSaveState",
        "slidesCollabState", "slidesUndoBtn", "slidesRedoBtn", "shareBtn", "slidesPresentBtn",
    ] {
        require_text(doc_bar, &format!("id=\"{id}\""), &format!("document bar owns #{id}"));
    }
    assert_eq!(
        count_regex(doc_bar, r"\bbtn-primary\b", "document bar primary"),
        1,
        "only Present is a primary accent action in document bar"
    );
    assert!(
        doc_bar.contains("id=\"slidesPresentBtn\"")
            && tag_with_id(doc_bar, "slidesPresentBtn").contains("hx-post=\"/api/slides/presenter/start\""),
        "Present uses existing presenter-start contract"
    );

    let title_tag = tag_with_id(&html, "presTitle");
    assert!(title_tag.starts_with("<input"), "#presTitle is a real editable name field");
    assert!(
        title_tag.contains("class=\"slides-title-input\"")
            && title_tag.contains("data-i18n-aria-label=\"label-name\"")
            && Regex::new(r#"<label[^>]*\bfor="presTitle"[^>]*data-i18n="label-name""#)
                .map(|rx| rx.is_match(&html))
                .unwrap_or(false),
        "title has visible-label binding and accessible name"
    );
    let file_button = tag_with_id(&html, "slidesFileBtn");
    assert!(
        file_button.contains("aria-controls=\"slides-sidebar\"")
            && file_button.contains("data-i18n-aria-label=\"gb-intake-file\""),
        "File button names sidebar Files target"
    );
    let destination_tag = tag_with_id(&html, "slidesDestination");
    let save_state_tag = tag_with_id(&html, "slidesSaveState");
    let collab_tag = tag_with_id(&html, "slidesCollabState");
    require_text(
        &destination_tag,
        "data-i18n-title=\"slides-outline-local-only\"",
        "destination has catalogued state label",
    );
    assert!(
        save_state_tag.contains("role=\"status\"") && save_state_tag.contains("aria-live=\"polite\""),
        "save state is a polite live region"
    );
    for state in ["local", "saving", "saved", "offline", "failed"] {
        require_text(
            &html,
            &format!("data-state-label=\"{state}\""),
            &format!("save state renders {state} label"),
        );
    }
    assert!(
        collab_tag.contains("role=\"status\"")
            && collab_tag.contains("aria-live=\"polite\"")
            && collab_tag.contains("data-i18n-title=\"status-online\""),
        "collaboration state is a distinct polite live region"
    );

    let mut id_counts: BTreeMap<String, usize> = BTreeMap::new();
    if let Ok(rx) = Regex::new(r#"\sid="([^"]+)""#) {
        for caps in rx.captures_iter(&html) {
            if let Some(id) = caps.get(1) {
                *id_counts.entry(id.as_str().to_string()).or_insert(0) += 1;
            }
        }
    }
    let duplicates: Vec<&String> = id_counts
        .iter()
        .filter(|entry| *entry.1 > 1)
        .map(|(id, _)| id)
        .collect();
    assert!(duplicates.is_empty(), "slides.html keeps unique ids: {duplicates:?}");
    for id in [
        "presTitle", "slidesUndoBtn", "slidesRedoBtn", "newSlideBtn", "notesBtn",
        "backgroundBtn", "transitionBtn", "animationBtn", "themeBtn", "slMastersBtn",
        "exportBtn", "slidesSavePptxBtn", "presenterBtn", "slDeliveryConsoleBtn",
        "slDeliveryToolsBtn", "slAnalyticsConsoleBtn", "slAnalyticsToolsBtn", "slChartsBtn",
        "sorterBtn", "slidesCreateToggle", "slidesCreateSheet", "slidesDeckPrompt",
        "slidesDeckPageCount", "slidesDeckAudience", "slidesDeckGenerateBtn", "slidesDeckRefine",
        "slidesDeckRefineBtn", "slidesDeckPromptStatus", "slidesFormatToggle", "slidesFormatSheet",
        "slBoldBtn", "slItalicBtn", "slAlignLeftBtn", "slAlignCenterBtn", "slAlignRightBtn",
        "slFontFamily", "slFontSize", "slTextColor", "slFillColor", "rotationInput",
        "resetRotationBtn", "slidesInsertBtn", "slTableMediaBtn", "slObjectModelBtn",
        "slZoomFitBtn", "slZoomOutBtn", "slZoomPct", "slZoomInBtn", "slDeleteBtn",
        "collaborators", "followBtn", "activityBtn", "versionsBtn", "commentsBtn", "shareBtn",
        "slides-sidebar", "sidebar-thumbs", "slides-sidebar-files", "slides-content",
        "officeSaveStatus", "slides-modal-container", "slides-tools-status",
    ] {
        assert_eq!(id_counts.get(id).copied().unwrap_or(0), 1, "existing id #{id} preserved once");
    }
    forbid_text(&html, "slidesOverflowCommands", "no hidden duplicate command source");
    forbid_text(&html, "sl-canvas-scroll", "shell has no canvas host at script time");

    let left_at = html[row_start..].find("<div class=\"toolbar-left\"").map(|at| row_start + at).unwrap_or(0);
    let center_at = html[row_start..].find("<div class=\"toolbar-center\"").map(|at| row_start + at).unwrap_or(0);
    let right_at = html[row_start..].find("<div class=\"toolbar-right\"").map(|at| row_start + at).unwrap_or(0);
    assert!(
        left_at > row_start && center_at > left_at && right_at > center_at,
        "toolbar-left/center/right contracts stay in order inside main row"
    );
    assert!(
        count_regex(&html, r#"class="toolbar-group slides-command-group""#, "command groups") >= 6,
        "commands grouped into work sections"
    );
    if let Ok(group_rx) = Regex::new(r#"<div class="toolbar-group slides-command-group"[^>]*>"#) {
        let groups: Vec<&str> = group_rx.find_iter(&html).map(|m| m.as_str()).collect();
        let role_rx = Regex::new(r#"role="group""#);
        let label_rx = Regex::new(r#"data-i18n-aria-label="[^"]+""#);
        let group_id_rx = Regex::new(r#"data-group="[^"]+""#);
        let all_ok = !groups.is_empty()
            && groups.iter().all(|tag| {
                role_rx.as_ref().map(|rx| rx.is_match(tag)).unwrap_or(false)
                    && label_rx.as_ref().map(|rx| rx.is_match(tag)).unwrap_or(false)
                    && group_id_rx.as_ref().map(|rx| rx.is_match(tag)).unwrap_or(false)
            });
        assert!(all_ok, "every command group has labelled role and stable group id");
    } else {
        assert!(false, "bad command group regex");
    }
    let commands_region = &html[row_start..right_at];
    for id in [
        "newSlideBtn", "slMastersBtn", "notesBtn", "slBoldBtn", "slItalicBtn",
        "slidesFormatToggle", "themeBtn", "backgroundBtn", "transitionBtn", "animationBtn",
        "slChartsBtn", "slZoomFitBtn", "slZoomOutBtn", "slZoomInBtn", "slDeleteBtn",
        "versionsBtn", "commentsBtn", "sorterBtn", "activityBtn", "slidesSavePptxBtn",
        "exportBtn", "presenterBtn", "slDeliveryConsoleBtn", "slDeliveryToolsBtn",
        "slAnalyticsConsoleBtn", "slAnalyticsToolsBtn",
    ] {
        require_text(commands_region, &format!("id=\"{id}\""), &format!("#{id} lives in command row"));
    }
    let right_region = &html[right_at..];
    assert!(
        right_region.contains("id=\"slidesCreateToggle\"")
            && right_region.contains("id=\"collaborators\"")
            && right_region.contains("id=\"followBtn\""),
        "toolbar-right keeps creation, presence and follow controls"
    );

    for (sheet_id, toggle_id) in [
        ("slidesCreateSheet", "slidesCreateToggle"),
        ("slidesFormatSheet", "slidesFormatToggle"),
    ] {
        assert_eq!(
            count_regex(&html, &format!(r#"popovertarget="{}""#, sheet_id), sheet_id),
            1,
            "#{sheet_id} has one toggle"
        );
        if let Some((_, _, toggle_src)) = element_range(&html, toggle_id) {
            assert!(
                toggle_src.contains("btn-icon")
                    && Regex::new(r#"data-i18n-(aria-label|title)="#).map(|rx| rx.is_match(&toggle_src)).unwrap_or(false)
                    && toggle_src.contains(&format!("aria-controls=\"{sheet_id}\""))
                    && toggle_src.contains("aria-expanded=\"false\""),
                "#{toggle_id} is a 44px-capable labelled toggle with state"
            );
        } else {
            assert!(false, "#{toggle_id} element not found");
        }
        if let Some((_, _, sheet_src)) = element_range(&html, sheet_id) {
            let has_popover = Regex::new(r"\spopover(\s|>)").map(|rx| rx.is_match(&sheet_src)).unwrap_or(false);
            let has_role = sheet_src.contains("role=\"dialog\"");
            let has_name = Regex::new(r#"aria-label="[^"]+"|data-i18n-aria-label="[^"]+""#)
                .map(|rx| rx.is_match(&sheet_src))
                .unwrap_or(false);
            assert!(has_popover && has_role && has_name, "#{sheet_id} is a named native popover dialog");
        } else {
            assert!(false, "#{sheet_id} element not found");
        }
    }
    if let Some((_, _, create_sheet)) = element_range(&html, "slidesCreateSheet") {
        for id in [
            "slidesDeckPrompt", "slidesDeckPageCount", "slidesDeckAudience",
            "slidesDeckGenerateBtn", "slidesDeckRefine", "slidesDeckRefineBtn",
        ] {
            require_text(&create_sheet, &format!("id=\"{id}\""), &format!("creation sheet owns #{id}"));
        }
        assert!(
            !create_sheet.contains("id=\"slidesDeckPromptStatus\"")
                && tag_with_id(&html, "slidesDeckPromptStatus").contains("role=\"status\"")
                && tag_with_id(&html, "slidesDeckPromptStatus").contains("aria-live=\"polite\""),
            "generation status stays outside creation sheet"
        );
    }
    if let Some((_, _, format_sheet)) = element_range(&html, "slidesFormatSheet") {
        for id in [
            "slAlignLeftBtn", "slidesInsertBtn", "slFontFamily", "slFontSize",
            "slTextColor", "slFillColor", "rotationInput",
        ] {
            require_text(&format_sheet, &format!("id=\"{id}\""), &format!("format sheet owns #{id}"));
        }
        for id in ["slBoldBtn", "slItalicBtn"] {
            assert!(
                !format_sheet.contains(&format!("id=\"{id}\"")),
                "#{id} stays outside formatting sheet"
            );
        }
    }

    let base_css = strip_comments(&css);
    let mobile_css = strip_comments(&mobile);
    let sidebar_css = strip_comments(&sidebar);
    for (name, source) in [
        ("slides.css", &base_css),
        ("slides-mobile.css", &mobile_css),
        ("slides-sidebar.css", &sidebar_css),
    ] {
        forbid_match(source, r"(?i)#[0-9a-f]{3,8}\b", &format!("{name} adds no hex colours"));
        forbid_match(source, r"(?i)rgba?\(", &format!("{name} adds no rgb colours"));
    }
    require_match(&base_css, r"\.slides-document-bar\s*\{[^}]*var\(--id-surface-solid\)", "document bar identity surface");
    require_match(&base_css, r"\.slides-present-btn\s*\{[^}]*background:\s*var\(--id-accent\)", "Present accent background");
    require_match(&base_css, r"\.slides-present-btn\s*\{[^}]*color:\s*var\(--id-on-accent\)", "Present accent text");
    require_match(&base_css, r#"\.slides-save-state\[data-state="saved"\][^{]*\{[^}]*var\(--id-success-text\)"#, "saved state success token");
    require_match(&base_css, r#"\.slides-save-state\[data-state="failed"\]\s*\{[^}]*var\(--id-danger-text\)"#, "failed state danger token");
    require_match(&base_css, r"\.slides-toolbar \.gb-command-sheet-toggle\s*\{[^}]*display:\s*inline-flex", "sheet toggles visible");
    require_match(&base_css, r"#slides-app \.slides-toolbar > \.gb-command-sheet:popover-open\s*\{[^}]*position:\s*fixed", "desktop sheets fixed popovers");
    require_match(&base_css, r"#slides-app \.slides-toolbar > \.gb-command-sheet:popover-open\s*\{[^}]*var\(--id-surface-solid\)", "desktop sheets token surface");
    forbid_match(&mobile_css, r"display:\s*contents", "compact CSS no longer flattens sheets");
    forbid_match(&mobile_css, r"#slides-app \.gb-command-sheet-toggle\s*\{\s*display:\s*none", "compact CSS no longer hides toggles");
    require_match(&base_css, r"\.sl-view-header\s*,\s*\.sl-status-bar\s*\{[^}]*display:\s*none\s*!important", "duplicated server bars hidden");
    require_match(&base_css, r"\.sl-canvas-container\s*,\s*\.sl-canvas-scroll\s*\{[^}]*background:\s*var\(--id-fill\)\s*!important", "canvas stage token fill");
    require_match(&base_css, r"\.sl-canvas \.sl-om-local-badge\s*,\s*\.sl-canvas \.sl-diag-local-badge\s*\{[^}]*display:\s*none\s*!important", "local-only canvas badges hidden");
    forbid_match(&base_css, r"\.sl-om-dialog[^{]*\{[^}]*display:\s*none", "dialog badges stay visible");
    require_match(&mobile_css, r"@container gb-office \(max-width: 760px\) or \(max-height: 480px\)", "compact container contract");
    for pattern in [
        r"position-anchor:\s*--slides-canvas",
        r"bottom:\s*anchor\(--slides-canvas bottom\)",
        r"width:\s*anchor-size\(--slides-canvas width\)",
        r"scroll-padding-block-end:\s*min\(62cqb",
    ] {
        require_match(&mobile_css, pattern, "compact sheet anchor/caret rule");
    }
    require_match(&mobile_css, r"\.slides-document-bar\s*\{[^}]*min-height:\s*48px", "compact document bar height");
    require_match(&mobile_css, r"\.slides-doc-btn\s*\{[^}]*min-height:\s*44px", "compact document button target");
    require_match(&mobile_css, r"\.slides-doc-btn-label\s*,\s*\.slides-present-label\s*\{\s*display:\s*none", "compact labels hidden");
    require_match(&mobile_css, r"\.slides-toolbar \.btn-icon,\s*\.slides-toolbar \.gb-cp-trigger,\s*\.slides-toolbar-row-format \.btn-icon\s*\{[^}]*min-height:\s*44px", "compact toolbar targets");
    require_match(&mobile_css, r"\.slides-toolbar-row-format\s*\{[^}]*min-height:\s*44px", "compact format row height");
    require_match(&mobile_css, r"\.slides-toolbar-row\s*\{[^}]*min-height:\s*48px", "compact row height");
    require_match(&base_css, r"\.slides-toolbar \.toolbar-right\s*\{[^}]*overflow-y:\s*hidden", "legacy #3880 clipping regex");
    require_match(&base_css, r"\.slides-toolbar-row\s*\{[^}]*overflow-x:\s*auto", "legacy #3748 horizontal row");
    require_match(&base_css, r"\.toolbar-overflow-btn\s*\{\s*min-width:\s*44px;\s*min-height:\s*44px;", "overflow button targets");
    require_match(&base_css, r"\.toolbar-overflow-menu \.tb-overflow-item\s*\{[^}]*min-height:\s*44px;", "overflow menu item targets");
    assert!(
        base_css.contains(".slides-main.sidebar-open > .slides-sidebar { transform: translateY(0); }")
            && base_css.contains("height: min(62vh, 420px)")
            && base_css.contains("var(--gb-vv-bottom, 0px)")
            && base_css.contains(".sl-element { touch-action: none; }"),
        "legacy #2515 mobile drawer/handle contracts preserved"
    );
    require_match(&sidebar_css, r"resize:\s*horizontal", "filmstrip resizable");
    require_match(&sidebar_css, r"min-width:\s*160px", "filmstrip min width");
    require_match(&sidebar_css, r"max-width:\s*340px", "filmstrip max width");
    require_match(&sidebar_css, r"#slides-app #sidebar-thumbs \.sl-thumb\s*\{[^}]*var\(--id-surface-solid\)\s*!important", "thumb number surface token");
    require_match(&sidebar_css, r"#slides-app #sidebar-thumbs \.sl-thumb\.active\s*\{[^}]*var\(--id-accent\)\s*!important", "active thumb accent token");
    require_match(&sidebar_css, r"#slides-app #sidebar-thumbs \.sl-thumb\.is-selected\s*\{[^}]*var\(--id-focus\)", "selected thumb focus token");
    require_match(&sidebar_css, r"#slides-app #sidebar-thumbs \.sl-thumb:focus-visible\s*\{[^}]*var\(--id-focus\)", "focus-visible thumb token");
    assert!(base_css.contains("var(--id-focus)") && sidebar_css.contains("var(--id-focus)"), "shell and filmstrip expose focus rings");

    for needle in [
        "roots: \".slides-toolbar-row\"",
        "moreKey: \"slides-overflow-more\"",
        "window.slidesInitToolbarOverflow = init",
        "typeof document.getElementById === \"function\"",
        "slidesFileBtn", "openFiles", "[data-sidebar-tab=\"files\"]", "sidebar-open",
        "slidesSaveState", "deriveSaveState", "isSaveUrl", "htmx:beforeRequest",
        "htmx:afterRequest", "GBSlidesClose", "notPersisted",
        "slidesDestination", "docs-saved-to-drive", "slides-outline-local-only",
        "slidesCollabState", "GBCollab", "isConnected", "status-online", "status-offline",
        "slidesCreateToggle", "slidesFormatToggle", "isSheetOpen", ":popover-open",
        "aria-expanded", "tb-overflow-search", "filterMenu", "action-search",
    ] {
        require_text(&adapter, needle, &format!("adapter carries {needle}"));
    }
    forbid_text(
        &adapter,
        "roots: \".slides-toolbar-row, .slides-toolbar .toolbar-center\"",
        "nested toolbar center is not initialized as a duplicate overflow root",
    );
    assert!(
        shared_overflow.contains("case \"Escape\"")
            && shared_overflow.contains("closeMenu(menu, true)")
            && shared_overflow.contains("focusEntry(menu, 0)"),
        "shared overflow menu keeps keyboard navigation, Escape and focus return"
    );
    assert!(
        deck_prompt.contains("/api/slides/generate")
            && deck_prompt.contains("/api/slides/refine")
            && deck_prompt.contains("identity")
            && deck_prompt.contains("aria-busy")
            && deck_prompt.contains("\"data-state\"")
            && deck_prompt.contains("bindEnter")
            && !Regex::new(r"\sonclick=").map(|rx| rx.is_match(&deck_prompt)).unwrap_or(true),
        "deck prompt keeps transport contracts and gains busy/error/Enter handling"
    );
    let shared_at = html.find("/suite/js/toolbar-overflow.js").unwrap_or(0);
    let adapter_at = html.find("/suite/slides/modules/08_toolbar_overflow.js").unwrap_or(0);
    assert!(shared_at > 0 && adapter_at > shared_at, "shared overflow loads before Slides adapter");
    let base_css_at = html.find("/suite/slides/slides.css").unwrap_or(0);
    let mobile_css_at = html.find("/suite/slides/slides-mobile.css").unwrap_or(0);
    assert!(mobile_css_at > base_css_at, "compact styles load after base sheet");

    let mut keys: BTreeSet<String> = BTreeSet::new();
    if let Ok(rx) = Regex::new(r#"data-i18n[a-z-]*="([^"]+)""#) {
        for caps in rx.captures_iter(&html) {
            if let Some(key) = caps.get(1) {
                keys.insert(key.as_str().to_string());
            }
        }
    }
    let mut missing: Vec<String> = Vec::new();
    for locale in LOCALES {
        let catalog = locale_bundle(locale);
        for key in &keys {
            let pattern = format!("(?m)^{}\\s*=", regex::escape(key));
            let present = Regex::new(&pattern).map(|rx| rx.is_match(&catalog)).unwrap_or(false);
            if !present {
                missing.push(format!("{locale}:{key}"));
            }
        }
    }
    assert!(missing.is_empty(), "all shell catalog keys exist in every locale: {missing:?}");
}
