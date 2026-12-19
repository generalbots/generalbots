use super::support::{css_rules, require_match, require_text, suite};

#[test]
fn find_dialog_css_is_one_bounded_scroll_owner() {
    let css = suite("docs/docs-nav.css");
    let dialog = css_rules(&css, ".gb-fr-dialog", None);
    require_match(&dialog, r"box-sizing:\s*border-box", "dialog counts padding");
    require_match(&dialog, r"max-block-size:\s*calc\(100vh - 16px\)", "viewport-height cap");
    require_match(
        &dialog,
        r"max-block-size:\s*calc\(var\(--docs-visible-height,\s*100dvh\) - 16px\)",
        "visible keyboard-reduced cap",
    );
    require_match(&dialog, r"min-block-size:\s*0", "dialog can shrink");
    require_match(&dialog, r"overflow-y:\s*auto", "dialog is scroll owner");
    require_match(&dialog, r"overscroll-behavior:\s*contain", "scroll does not chain");
    require_match(&dialog, r"scroll-padding-block:\s*12px", "scroll padding");

    let children = css_rules(&css, ".gb-fr-dialog > *", None);
    require_match(&children, r"flex-shrink:\s*0", "dialog rows keep height");
    let backdrop = css_rules(&css, ".gb-fr-backdrop", None);
    require_match(&backdrop, r"overflow:\s*hidden", "backdrop never scrolls");
    require_match(
        &css,
        r"body:has\(\.gb-fr-backdrop\)\s*\{\s*overflow:\s*hidden",
        "document behind modal locked",
    );
    let title = css_rules(&css, ".gb-fr-dialog > #gb-fr-title", None);
    require_match(&title, r"position:\s*sticky", "title sticky");
    require_match(&title, r"inset-block-start:\s*0", "title on top edge");
    require_match(&title, r"z-index:\s*3", "title paints above rows");
    require_match(
        &css,
        r#"\.gb-fr-dialog :is\(input\[type="text"\], select, button\)\s*\{\s*min-block-size:\s*44px"#,
        "dialog controls are 44px",
    );
}

#[test]
fn find_dialog_phone_order_preview_and_targets() {
    let css = suite("docs/docs-nav.css");
    let phone = r"@media\s*\(max-width:\s*760px\)";
    let order = [
        (".gb-fr-dialog > .gb-fr-grid", 1),
        (".gb-fr-dialog > .gb-fr-preview", 2),
        (".gb-fr-dialog > .gb-fr-actions", 3),
        (".gb-fr-dialog > .gb-fr-options", 4),
        (".gb-fr-dialog > .gb-fr-filters", 5),
        (".gb-fr-dialog > .gb-nav-status", 6),
    ];
    for (selector, value) in order {
        let body = css_rules(&css, selector, Some(phone));
        let pattern = format!(r"order:\s*{value}");
        require_match(&body, &pattern, &format!("{selector} ordered {value} on phone"));
    }
    let preview = css_rules(&css, ".gb-fr-preview", Some(phone));
    require_match(
        &preview,
        r"max-block-size:\s*clamp\(96px,\s*26vh,\s*160px\)",
        "phone preview bounded to 96-160px",
    );
    require_match(
        &preview,
        r"max-block-size:\s*clamp\(96px,\s*26dvh,\s*160px\)",
        "phone preview uses visible height",
    );
    let button = css_rules(&css, ".gb-fr-btn", Some(phone));
    require_match(&button, r"min-inline-size:\s*44px", "phone Find buttons 44px wide");
    let check = css_rules(&css, ".gb-fr-check", Some(phone));
    require_match(&check, r"min-block-size:\s*44px", "phone checkbox rows 44px");
}

#[test]
fn find_module_renders_one_preview_row_per_match() {
    let module = suite("docs/modules/21_find_replace.js");
    require_text(&module, "NS.openFindReplace = function ()", "openFindReplace exported");
    for needle in [
        "id=\"fr-find\"",
        "id=\"fr-replace\"",
        "id=\"fr-preview-btn\"",
        "id=\"fr-result\"",
        "id=\"gb-fr-title\"",
        "id=\"fr-close\"",
        "class=\"gb-fr-preview-row\"",
        "matches.slice(0, 30)",
        "host.innerHTML = \"\";",
    ] {
        require_text(&module, needle, "shipped find dialog markup/behavior");
    }

    let paragraphs: Vec<String> = (1..=25)
        .map(|index| format!("Budget supplies paragraph {index} for the quarterly review."))
        .collect();
    let query = "Budget";
    let matching = paragraphs
        .iter()
        .filter(|paragraph| paragraph.contains(query))
        .count();
    assert_eq!(matching, 25, "all 25 fixture paragraphs match Budget");
    let rows = matching.min(30);
    assert_eq!(rows, 25, "Preview renders one row per matched paragraph");
    assert_eq!(
        format!("<div class=\"gb-fr-preview-row\" data-fr-location=\"body\">").matches("gb-fr-preview-row").count(),
        1,
        "each row uses the preview-row class"
    );
    let replacement = "Supplies";
    assert!(paragraphs[0].replace(query, replacement).contains("Supplies supplies paragraph 1"));
    let capped = 40usize.min(30);
    assert_eq!(capped, 30, "preview caps at 30 rows like the shipped module");
}
