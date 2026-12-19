use super::support::{block_at_occurrence, matches, read};

pub(super) fn block(source: &str, selector: &str) -> String {
    block_at_occurrence(source, selector, 1).unwrap_or_default()
}

pub(super) fn block_nth(source: &str, selector: &str, occurrence: usize) -> String {
    block_at_occurrence(source, selector, occurrence).unwrap_or_default()
}

pub(super) fn assert_re(text: &str, pattern: &str, label: &str) {
    assert!(
        matches(text, pattern),
        "{label}: missing /{pattern}/ in {text:?}"
    );
}

pub(super) fn token_px(source: &str, name: &str) -> f64 {
    let pattern = format!(r"--{}\s*:\s*([^;]+);", ::regex::escape(name));
    let raw = super::support::regex(&pattern)
        .captures(source)
        .and_then(|captures| captures.get(1))
        .map(|value| value.as_str().trim().to_string())
        .unwrap_or_else(|| { assert!(false, "missing token --{name}"); loop {} });
    px_exact(&raw)
}

pub(super) fn px_exact(value: &str) -> f64 {
    let trimmed = value.trim();
    let captures = super::support::regex(r"^(-?\d+(?:\.\d+)?)px$")
        .captures(trimmed)
        .unwrap_or_else(|| { assert!(false, "not a px value: {value}"); loop {} });
    captures
        .get(1)
        .and_then(|found| found.as_str().parse::<f64>().ok())
        .unwrap_or_else(|| { assert!(false, "not a px value: {value}"); loop {} })
}

pub(super) fn catalog_value(source: &str, key: &str) -> String {
    let pattern = format!(r"(?m)^{}\s*=\s*(.+)$", ::regex::escape(key));
    super::support::regex(&pattern)
        .captures(source)
        .and_then(|captures| captures.get(1))
        .map(|value| value.as_str().trim().to_string())
        .unwrap_or_else(|| { assert!(false, "missing locale key {key}"); loop {} })
}

fn order(source: &str, first: &str, second: &str, label: &str) {
    let a = source
        .find(first)
        .unwrap_or_else(|| { assert!(false, "{label}: missing {first}"); loop {} });
    let b = source
        .find(second)
        .unwrap_or_else(|| { assert!(false, "{label}: missing {second}"); loop {} });
    assert!(a < b, "{label}: {first} must precede {second}");
}

#[test]
fn compact_forms_app_layout_and_footers_keep_one_scroll_owner() {
    let compact = read("botui/ui/suite/css/compact-forms.css");
    let tokens = read("botui/ui/suite/css/identity-tokens.css");
    let phone = block(&compact, "@media (max-width: 640px)");

    let narrow_app = block(&compact, ".gb-window-narrow :is(.gb-approvals, .gb-translation) {");
    let phone_app = block(&phone, ":is(.gb-approvals, .gb-translation) {");
    let narrow_layout = block(&compact, ".gb-window-narrow :is(.gb-appr-layout, .gb-tr-layout) {");
    let phone_layout = block(&phone, ":is(.gb-appr-layout, .gb-tr-layout) {");
    let narrow_nested = block(
        &compact,
        ".gb-window-narrow\n  :is(.gb-tr-segments, .gb-tr-checks, .gb-tr-drafts, .gb-appr-rev-diff,\n      .gb-appr-rev-preview) {",
    );
    let phone_nested = block(
        &phone,
        ":is(.gb-tr-segments, .gb-tr-checks, .gb-tr-drafts, .gb-appr-rev-diff,\n      .gb-appr-rev-preview) {",
    );
    let narrow_footer = block(
        &compact,
        ".gb-window-narrow :is(.gb-appr-form-footer, .gb-tr-start-footer) {",
    );
    let phone_footer = block(&phone, ":is(.gb-appr-form-footer, .gb-tr-start-footer) {");
    let narrow_review_footer = block(&compact, ".gb-window-narrow .gb-tr-footer {");
    let phone_review_footer = block(&phone, ".gb-tr-footer {");
    let narrow_review_head = block(&compact, ".gb-window-narrow .gb-tr-review-head {");
    let phone_review_head = block(&phone, ".gb-tr-review-head {");
    let narrow_body = block(&compact, ".gb-window-narrow .gb-appr-form-body {");
    let phone_body = block(&phone, ".gb-appr-form-body {");

    for (index, block_body) in [&narrow_app, &phone_app].iter().enumerate() {
        let block_body = block_body.as_str();
        assert_re(block_body, r"display:\s*flex", &format!("app {index} flex"));
        assert_re(block_body, r"flex-direction:\s*column", &format!("app {index} column"));
        assert_re(block_body, r"height:\s*100%", &format!("app {index} definite height"));
        assert_re(block_body, r"min-height:\s*0", &format!("app {index} shrinkable"));
        assert_re(block_body, r"overflow:\s*hidden", &format!("app {index} hidden overflow"));
        assert!(
            !matches(block_body, r"overflow-y:\s*(auto|scroll)"),
            "app {index} is not a second scroll owner"
        );
    }
    for (index, block_body) in [&narrow_layout, &phone_layout].iter().enumerate() {
        let block_body = block_body.as_str();
        assert_re(block_body, r"flex:\s*1 1 auto", &format!("layout {index} fills height"));
        assert_re(block_body, r"min-height:\s*0", &format!("layout {index} shrinkable"));
        assert_re(block_body, r"overflow-y:\s*auto", &format!("layout {index} scroll owner"));
        assert_re(block_body, r"overflow-x:\s*hidden", &format!("layout {index} no x scroll"));
        assert_re(block_body, r"overscroll-behavior:\s*contain", &format!("layout {index} overscroll"));
        assert_re(
            block_body,
            r"scroll-padding-block-end:\s*var\(--gb-compact-footer-space\)",
            &format!("layout {index} footer reserve"),
        );
    }
    let combined_app = format!("{narrow_app}{phone_app}");
    assert!(
        !matches(&combined_app, r"overflow-y:\s*(auto|scroll)"),
        "app root never competes for vertical gesture"
    );

    for (index, block_body) in [&narrow_nested, &phone_nested].iter().enumerate() {
        let block_body = block_body.as_str();
        assert_re(block_body, r"max-height:\s*none", &format!("nested {index} no max-height"));
        assert_re(block_body, r"overflow:\s*visible", &format!("nested {index} visible"));
        assert!(
            !matches(block_body, r"overflow-y:\s*(auto|scroll)"),
            "nested {index} not a second scroller"
        );
    }

    for (index, block_body) in [&narrow_footer, &phone_footer].iter().enumerate() {
        let block_body = block_body.as_str();
        assert_re(block_body, r"position:\s*sticky", &format!("footer {index} sticky"));
        assert_re(block_body, r"bottom:\s*0", &format!("footer {index} bottom"));
        assert_re(block_body, r"z-index:\s*2", &format!("footer {index} z-index"));
        assert_re(
            block_body,
            r"background:\s*var\(--id-surface-solid\)",
            &format!("footer {index} opaque"),
        );
        assert_re(block_body, r"flex:\s*0 0 auto", &format!("footer {index} natural height"));
    }
    for (index, block_body) in [&narrow_review_footer, &phone_review_footer].iter().enumerate() {
        let block_body = block_body.as_str();
        assert_re(block_body, r"position:\s*sticky", &format!("review footer {index} sticky"));
        assert_re(block_body, r"bottom:\s*0", &format!("review footer {index} bottom"));
        assert_re(
            block_body,
            r"background:\s*var\(--id-surface-solid\)",
            &format!("review footer {index} opaque"),
        );
    }
    for (index, block_body) in [&narrow_review_head, &phone_review_head].iter().enumerate() {
        let block_body = block_body.as_str();
        assert_re(block_body, r"position:\s*sticky", &format!("review head {index} sticky"));
        assert_re(block_body, r"top:\s*0", &format!("review head {index} top"));
    }
    for (index, block_body) in [&narrow_body, &phone_body].iter().enumerate() {
        let block_body = block_body.as_str();
        assert_re(
            block_body,
            r"padding-block-end:\s*var\(--gb-compact-footer-space\)",
            &format!("form body {index} footer reserve"),
        );
    }

    let footer_space = token_px(&compact, "gb-compact-footer-space");
    let action_min = token_px(&compact, "gb-compact-action-min");
    assert_eq!(footer_space, 64.0, "footer reserve is a real block size");
    assert!(
        footer_space >= action_min,
        "reserved block space is at least action target"
    );
    assert_eq!(action_min, 44.0, "compact actions use 44px touch target");

    let narrow_targets = block(
        &compact,
        ".gb-window-narrow\n  :is(.gb-approvals, .gb-translation)\n  :is(button, input:not([type=\"hidden\"]):not([type=\"checkbox\"]):not([type=\"radio\"]),\n      select, textarea, summary) {",
    );
    let phone_targets = block(
        &phone,
        ":is(.gb-approvals, .gb-translation)\n    :is(button, input:not([type=\"hidden\"]):not([type=\"checkbox\"]):not([type=\"radio\"]),\n        select, textarea, summary) {",
    );
    for (index, block_body) in [&narrow_targets, &phone_targets].iter().enumerate() {
        let block_body = block_body.as_str();
        assert_re(
            block_body,
            r"min-height:\s*var\(--gb-compact-action-min\)",
            &format!("targets {index} 44px floor"),
        );
    }
    let narrow_primary = block(
        &compact,
        ".gb-window-narrow :is(.gb-appr-form-footer, .gb-tr-start-footer) .gb-appr-btn,",
    );
    let phone_primary = block(
        &phone,
        ":is(.gb-appr-form-footer, .gb-tr-start-footer) .gb-appr-btn,",
    );
    for (index, block_body) in [&narrow_primary, &phone_primary].iter().enumerate() {
        let block_body = block_body.as_str();
        assert_re(block_body, r"width:\s*100%", &format!("primary {index} spans footer"));
        assert_re(block_body, r"flex:\s*1 1 auto", &format!("primary {index} fills row"));
    }
    assert_re(&phone, r"flex-wrap:\s*wrap", "review actions wrap");
    assert_re(&phone, r"flex:\s*1 1 128px", "review actions readable wrap width");

    // Geometry at 360x640 and 390x844.
    let id_space_3 = token_px(&tokens, "id-space-3");
    let reachable = |height: f64| -> (f64, f64, f64, f64) {
        let app_padding = id_space_3;
        let footer_bottom = height - app_padding;
        let footer_top = footer_bottom - footer_space;
        let action_top = footer_bottom - action_min;
        let scrollport = height - app_padding * 2.0 - footer_space;
        (footer_top, footer_bottom, action_top, scrollport)
    };
    let phone360 = reachable(640.0);
    let footer_top = phone360.0;
    let action_top = phone360.2;
    let scrollport = phone360.3;
    assert!(footer_top > 0.0, "360x640 sticky footer visible");
    assert!(
        action_top >= 0.0 && action_top + action_min <= 640.0,
        "360x640 Create/Start action fully inside viewport"
    );
    assert!(
        scrollport > action_min * 2.0,
        "360x640 form body keeps usable scrollport"
    );
    let phone390 = reachable(844.0);
    let footer_top = phone390.0;
    let action_top = phone390.2;
    assert!(footer_top > 0.0, "390x844 sticky footer visible");
    assert!(
        action_top >= 0.0 && action_top + action_min <= 844.0,
        "390x844 primary action fully inside viewport"
    );
}

#[test]
fn fragments_load_compact_contract_and_keep_actions_in_sticky_footers() {
    let approvals = read("botui/ui/suite/approvals/approvals.html");
    let translation = read("botui/ui/suite/translation/translation.html");
    assert_re(
        &approvals,
        r"/suite/css/compact-forms\.css\?v=2",
        "approvals loads compact contract",
    );
    assert_re(
        &translation,
        r"/suite/css/compact-forms\.css\?v=2",
        "translation loads compact contract",
    );

    let form_start = approvals.find("id=\"apprForm\"").unwrap_or(0);
    let form_end = approvals[form_start..]
        .find("</form>")
        .map(|offset| form_start + offset + "</form>".len())
        .unwrap_or(form_start);
    let appr_form = &approvals[form_start..form_end.max(form_start)];
    order(appr_form, "class=\"gb-appr-form-body\"", "class=\"gb-appr-form-footer\"", "approvals form");
    assert_re(
        appr_form,
        r#"<div class="gb-appr-form-footer">\s*<button[^>]*id="apprCreate""#,
        "approvals Create lives inside sticky footer",
    );
    assert_re(
        appr_form,
        r#"<div class="gb-appr-form-body">[\s\S]*id="apprSla"[\s\S]*</div>\s*<div class="gb-appr-form-footer">"#,
        "approvals last field belongs to scrolling body",
    );

    let compose_start = translation.find("gb-tr-compose").unwrap_or(0);
    let compose_end = translation
        .find("gb-tr-review\"")
        .unwrap_or(translation.len());
    let tr_compose = &translation[compose_start..compose_end.max(compose_start)];
    assert!(
        tr_compose.contains("class=\"gb-tr-compose-form\""),
        "translation compose fields share wrapper"
    );
    assert_re(
        tr_compose,
        r#"<div class="gb-tr-start-footer">\s*<button[^>]*id="trStart""#,
        "translation Start lives inside sticky footer",
    );
    order(tr_compose, "id=\"trGlossaryCreate\"", "class=\"gb-tr-start-footer\"", "translation compose");
    assert_re(
        tr_compose,
        r#"class="gb-tr-start-footer"[\s\S]*</div>\s*</div>\s*<h3 data-i18n="translation-drafts""#,
        "translation drafts follow compose wrapper",
    );

    let review_start = translation.find("gb-tr-review\"").unwrap_or(0);
    let tr_review = &translation[review_start..];
    assert!(
        tr_review.contains("class=\"gb-tr-review-form\""),
        "translation review fields share wrapper"
    );
    assert_re(
        tr_review,
        r#"id="trTranslate"[\s\S]*id="trCancel""#,
        "Translate and Cancel in reachable review header",
    );
    assert_re(
        tr_review,
        r#"<div class="gb-tr-footer">[\s\S]*id="trApprove"[\s\S]*id="trExportCsv"[\s\S]*id="trExportText""#,
        "Approve and exports live inside sticky review footer",
    );
    assert_re(
        tr_review,
        r#"id="trExportText"[\s\S]*</div>\s*</div>\s*<h3 data-i18n="translation-versions""#,
        "translation versions follow review wrapper",
    );
}
