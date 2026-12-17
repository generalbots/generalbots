use super::support::{
    element_range, matches, read_css, regex, rules, suite,
};
use std::collections::BTreeSet;

fn assert_pattern(body: &str, pattern: &str, label: &str) {
    assert!(
        matches(body, pattern),
        "{label}: missing /{pattern}/ in {body:?}"
    );
}

fn unique_ids(html: &str, label: &str) {
    let re = regex(r#"\sid="([^"]+)""#);
    let ids: Vec<String> = re
        .captures_iter(html)
        .filter_map(|captures| captures.get(1).map(|value| value.as_str().to_string()))
        .collect();
    let unique: BTreeSet<&String> = ids.iter().collect();
    assert_eq!(unique.len(), ids.len(), "{label} has no duplicate ids");
}

fn check_element_contract(html: &str, name: &str, sheet: &str, toggle: &str) {
    let needle = format!("popovertarget=\"{sheet}\"");
    assert_eq!(
        html.matches(&needle).count(),
        1,
        "{name} #{sheet} has exactly one open/close trigger"
    );
    let toggle_source = element_range(html, toggle)
        .unwrap_or_else(|| { assert!(false, "{name} #{toggle} exists"); loop {} });
    assert_pattern(
        &toggle_source,
        r#"class="[^"]*\bbtn-icon\b"#,
        &format!("{name} #{toggle} is a normal toolbar button"),
    );
    assert_pattern(
        &toggle_source,
        r"data-i18n-(aria-label|title)=",
        &format!("{name} #{toggle} is catalogued for assistive tech"),
    );
    let sheet_source = element_range(html, sheet)
        .unwrap_or_else(|| { assert!(false, "{name} #{sheet} exists"); loop {} });
    assert_pattern(
        &sheet_source,
        r"\spopover(\s|>)",
        &format!("{name} #{sheet} is a native popover"),
    );
    assert_pattern(
        &sheet_source,
        r#"role="dialog""#,
        &format!("{name} #{sheet} is a named dialog"),
    );
    assert_pattern(
        &sheet_source,
        r#"aria-label="[^"]+"|data-i18n-aria-label="[^"]+""#,
        &format!("{name} #{sheet} carries an accessible name"),
    );
}

fn check_sheet(css: &str, name: &str, scope: &str, anchor: &str) {
    let toggle = rules(css, &format!("{scope} .gb-command-sheet-toggle"));
    assert_pattern(&toggle, r"min-width:\s*44px", &format!("{name} trigger width"));
    assert_pattern(&toggle, r"min-height:\s*44px", &format!("{name} trigger height"));

    let sheet = rules(css, &format!("{scope} .gb-command-sheet:popover-open"));
    assert_pattern(&sheet, r"position:\s*fixed", &format!("{name} sheet fixed"));
    assert_pattern(
        &sheet,
        &format!(r"position-anchor:\s*{anchor}"),
        &format!("{name} sheet anchored to canvas"),
    );
    assert_pattern(
        &sheet,
        &format!(r"bottom:\s*anchor\({anchor} bottom\)"),
        &format!("{name} sheet grows from canvas bottom"),
    );
    assert_pattern(
        &sheet,
        &format!(r"width:\s*anchor-size\({anchor} width\)"),
        &format!("{name} sheet matches canvas width"),
    );
    assert!(
        !matches(&sheet, r"top:\s*calc\(anchor"),
        "{name} sheet is not a drop-down under the toolbar"
    );
    assert_pattern(
        &sheet,
        r"max-block-size:\s*min\(62cqb, calc\(var\(--gb-usable-height",
        &format!("{name} sheet bounded by usable height"),
    );
    assert_pattern(
        &sheet,
        r"max-block-size:\s*calc\(var\(--gb-usable-height, 85dvh\)",
        &format!("{name} sheet has dvh fallback"),
    );
    assert_pattern(
        &sheet,
        r"bottom:\s*0;[\s\S]*position-anchor:",
        &format!("{name} sheet keeps plain bottom fallback"),
    );
    assert_pattern(&sheet, r"overflow-y:\s*auto", &format!("{name} sheet scrolls"));
    assert_pattern(&sheet, r"border-block-end:\s*0", &format!("{name} sheet flush bottom"));
    assert_pattern(
        &sheet,
        r"border-radius:\s*var\(--id-radius-control",
        &format!("{name} sheet rounds top corners only"),
    );

    let backdrop = rules(css, &format!("{scope} .gb-command-sheet::backdrop"));
    assert_pattern(
        &backdrop,
        r"var\(--id-overlay\)",
        &format!("{name} sheet dims canvas"),
    );

    let guard_pattern = if name == "docs" {
        r"#docs-app:has\(\.gb-command-sheet:popover-open\) \.docs-content \{([^}]*)\}"
    } else {
        r"#slides-app:has\(\.gb-command-sheet:popover-open\) :is\(\.slides-content, \.sl-canvas-scroll\) \{([^}]*)\}"
    };
    let captured = regex(guard_pattern)
        .captures(css)
        .and_then(|captures| captures.get(1))
        .map(|value| value.as_str().to_string());
    let has_rule = captured.unwrap_or_else(|| { assert!(false, "{name} guards the caret while a sheet is open"); loop {} });
    assert_pattern(
        &has_rule,
        r"scroll-padding-block-end:\s*min\(62cqb",
        &format!("{name} reserves sheet height at scroll end"),
    );

    let body = rules(
        css,
        &format!("{scope} .gb-command-sheet:popover-open > .gb-command-sheet-body"),
    );
    assert_pattern(&body, r"display:\s*flex", &format!("{name} sheet body flex column"));
    assert_pattern(&body, r"min-width:\s*0", &format!("{name} sheet body shrinkable"));
}

#[test]
fn office_markup_exposes_single_popover_triggers_and_keeps_primary_controls_outside() {
    let docs_html = suite("docs/docs.html");
    let slides_html = suite("slides/slides.html");
    for (html, name, sheet, toggle) in [
        (&docs_html, "docs", "docsFormatSheet", "docsFormatToggle"),
        (&slides_html, "slides", "slidesFormatSheet", "slidesFormatToggle"),
        (&slides_html, "slides", "slidesCreateSheet", "slidesCreateToggle"),
    ] {
        check_element_contract(html, name, sheet, toggle);
    }
    unique_ids(&docs_html, "docs.html");
    unique_ids(&slides_html, "slides.html");

    let docs_sheet = element_range(&docs_html, "docsFormatSheet").unwrap_or_default();
    for id in ["fmtBold", "fmtItalic", "fmtUnderline", "fmtStrike"] {
        assert!(
            !docs_sheet.contains(&format!("id=\"{id}\"")),
            "Docs keeps #{id} outside the formatting sheet"
        );
    }
    let slides_sheet = element_range(&slides_html, "slidesFormatSheet").unwrap_or_default();
    for id in ["slBoldBtn", "slItalicBtn"] {
        assert!(
            !slides_sheet.contains(&format!("id=\"{id}\"")),
            "Slides keeps #{id} outside the formatting sheet"
        );
    }
    for id in ["fmtSuperscript", "fmtAlignLeft", "insertTableBtn", "clearFormatBtn"] {
        assert!(
            !docs_sheet.is_empty() && docs_sheet.contains(&format!("id=\"{id}\"")),
            "Docs puts #{id} in the formatting sheet"
        );
    }
    for id in ["slAlignLeftBtn", "slidesInsertBtn", "slFontFamily"] {
        assert!(
            !slides_sheet.is_empty() && slides_sheet.contains(&format!("id=\"{id}\"")),
            "Slides puts #{id} in the formatting sheet"
        );
    }

    let create = element_range(&slides_html, "slidesCreateSheet").unwrap_or_default();
    for id in [
        "slidesDeckPrompt",
        "slidesDeckPageCount",
        "slidesDeckAudience",
        "slidesDeckGenerateBtn",
        "slidesDeckRefine",
        "slidesDeckRefineBtn",
    ] {
        assert!(
            !create.is_empty() && create.contains(&format!("id=\"{id}\"")),
            "Slides puts #{id} in the creation sheet"
        );
    }
    assert!(
        !create.is_empty() && !create.contains("id=\"slidesDeckPromptStatus\""),
        "Slides shows generation progress outside the creation sheet"
    );
    assert_eq!(
        slides_html.matches("id=\"slidesDeckGenerateBtn\"").count(),
        1,
        "Slides has exactly one Generate control"
    );
    let generate = element_range(&slides_html, "slidesDeckGenerateBtn").unwrap_or_default();
    assert!(
        !generate.is_empty() && !matches(&generate, r"\sonclick="),
        "Slides Generate has no second inline submit path"
    );
    let refine = element_range(&slides_html, "slidesDeckRefineBtn").unwrap_or_default();
    assert!(
        !refine.is_empty() && !matches(&refine, r"\sonclick="),
        "Slides Apply has no second inline submit path"
    );

    assert!(
        docs_html.find("/suite/docs/docs-mobile.css").unwrap_or(0)
            > docs_html.find("/suite/css/suite.css").unwrap_or(usize::MAX),
        "docs loads compact CSS after app sheet"
    );
    assert!(
        slides_html
            .find("/suite/slides/slides-mobile.css")
            .unwrap_or(0)
            > slides_html.find("/suite/slides/slides.css").unwrap_or(usize::MAX),
        "slides loads compact CSS after app sheet"
    );
}

#[test]
fn compact_css_anchors_canvas_sheet_and_bounds_bars() {
    let docs_css = read_css("botui/ui/suite/docs/docs-mobile.css");
    let slides_css = read_css("botui/ui/suite/slides/slides-mobile.css");
    let slides_base = read_css("botui/ui/suite/slides/slides.css");
    let compact = r"@container gb-office \(max-width: 760px\) or \(max-height: 480px\)";
    assert!(matches(&docs_css, compact), "docs uses container rules");
    assert!(matches(&slides_css, compact), "slides uses container rules");

    assert_pattern(
        &rules(&slides_css, ".slides-deck-prompt-status:empty"),
        r"display:\s*none",
        "slides hides empty generation status",
    );

    let docs_main = {
        let first = rules(&docs_css, "#docs-app .docs-main");
        if first.is_empty() {
            rules(&docs_css, ".docs-main")
        } else {
            first
        }
    };
    assert_pattern(&docs_main, r"min-block-size:\s*0", "docs canvas can shrink");
    assert_pattern(&docs_main, r"flex:\s*1 1 auto", "docs canvas takes leftover height");
    assert_pattern(&docs_main, r"anchor-name:\s*--docs-canvas", "docs canvas is sheet anchor");

    let slides_main = rules(&slides_css, ".slides-main");
    assert_pattern(&slides_main, r"min-block-size:\s*0", "slides canvas can shrink");
    assert_pattern(&slides_main, r"flex:\s*1 1 auto", "slides canvas takes leftover height");
    assert_pattern(&slides_main, r"anchor-name:\s*--slides-canvas", "slides canvas is sheet anchor");

    let docs_row = rules(&docs_css, "#docs-app .docs-toolbar-row");
    assert_pattern(&docs_row, r"flex-wrap:\s*nowrap", "docs row never wraps");
    assert_pattern(&docs_row, r"overflow-x:\s*auto", "docs row scrolls x");
    assert_pattern(&docs_row, r"min-height:\s*48px", "docs identity row short strip");

    let docs_format = rules(&docs_css, "#docs-app .docs-toolbar-row.docs-toolbar-row-format");
    assert_pattern(&docs_format, r"min-height:\s*44px", "docs format band 44px");
    assert_pattern(&docs_format, r"overflow:\s*visible", "docs format not clipped");
    assert!(
        !matches(&docs_format, r"anchor-name"),
        "docs no longer anchors sheet to toolbar row"
    );

    let slides_row = rules(&slides_css, ".slides-toolbar-row");
    assert_pattern(&slides_row, r"flex-wrap:\s*nowrap", "slides row never wraps");
    assert_pattern(&slides_row, r"min-height:\s*48px", "slides row short strip");
    assert_pattern(
        &rules(&slides_base, ".slides-toolbar-row"),
        r"overflow-x:\s*auto",
        "slides toolbar row is horizontal scroller",
    );
    let slides_format_row = rules(&slides_css, ".slides-toolbar-row-format");
    assert_pattern(&slides_format_row, r"min-height:\s*44px", "slides format band 44px");
    let slides_toolbar = rules(&slides_css, ".slides-toolbar");
    assert!(
        !matches(&slides_toolbar, r"anchor-name"),
        "slides no longer anchors sheet to toolbar"
    );

    check_sheet(&docs_css, "docs", "#docs-app .docs-toolbar", "--docs-canvas");
    check_sheet(&slides_css, "slides", "#slides-app .slides-toolbar", "--slides-canvas");

    let checks = [
        (&docs_css, "#docs-app .docs-toolbar .btn-icon", r"min-height:\s*44px", "docs buttons height"),
        (&docs_css, "#docs-app .docs-toolbar .btn-icon", r"min-width:\s*44px", "docs buttons width"),
        (&docs_css, "#docs-app .docs-toolbar .gb-command-sheet-body .docs-select", r"min-height:\s*44px", "docs selects"),
        (&docs_css, "#docs-app .docs-toolbar .gb-command-sheet-body .docs-color .gb-cp-trigger", r"min-height:\s*44px", "docs colour buttons"),
        (&slides_css, ".slides-toolbar .btn-icon", r"min-height:\s*44px", "slides buttons"),
        (&slides_css, ".slides-toolbar-row-format .btn-icon", r"height:\s*44px", "slides format buttons"),
        (&slides_css, ".slides-create-sheet .slides-deck-prompt-input", r"min-height:\s*44px", "slides prompt input"),
        (&slides_css, ".slides-create-sheet .slides-deck-prompt-count", r"min-height:\s*44px", "slides page count"),
        (&slides_css, ".slides-create-sheet .btn-icon", r"min-height:\s*44px", "slides generate/apply"),
        (&slides_css, ".slides-format-sheet .sl-select", r"min-height:\s*44px", "slides selects"),
    ];
    for (css, selector, pattern, label) in checks {
        assert_pattern(&rules(css, selector), pattern, label);
    }

    for (css, name, selectors) in [
        (&docs_css, "docs", vec![".docs-toolbar", ".docs-status-bar"]),
        (&slides_css, "slides", vec![".slides-toolbar"]),
    ] {
        for selector in selectors {
            let body = rules(css, selector);
            assert!(
                !matches(&body, r"position:\s*(fixed|absolute)"),
                "{name} {selector} stays in normal flow"
            );
        }
    }
}
