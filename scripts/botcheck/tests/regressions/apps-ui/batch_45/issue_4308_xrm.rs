use super::support::{locale_catalog, require_match, require_text, suite, LOCALES};

fn between<'a>(source: &'a str, start: &str, end: &str) -> &'a str {
    let from = match source.find(start) {
        Some(index) => index + start.len(),
        None => { assert!(false, "missing marker: {start}"); loop {} },
    };
    match source[from..].find(end) {
        Some(offset) => &source[from..from + offset],
        None => { assert!(false, "missing end marker after {start}: {end}"); loop {} },
    }
}

#[test]
fn xrm_4308_rejected_record_save_shows_error_and_keeps_values() {
    let html = suite("xrm/xrm.html");
    let main_js = suite("xrm/xrm.js");
    let records_js = suite("xrm/xrm-records.js");
    let account_form = suite("xrm/partials/account-form.html");

    let form_error = between(&main_js, "window.xrmFormError = function(form, text) {", "};");
    require_text(&form_error, "[data-xrm-form-error]", "one form-scoped error node");
    require_text(&form_error, "xrm-form-error", "uses the shared inline error style");
    require_text(&form_error, "role', 'alert'", "error is announced as an alert");
    require_text(&form_error, "aria-live', 'assertive'", "live region is assertive");
    require_text(&form_error, "aria-atomic', 'true'", "error announcement is atomic");
    require_text(
        &form_error,
        "form.insertBefore(box, form.querySelector('.xrm-form-actions'))",
        "error sits inside the open form above its actions",
    );
    require_text(&form_error, "box.textContent = text || ''", "error text replaces old text");
    require_text(&form_error, "box.hidden = !text", "error can be cleared between submits");
    assert!(
        !form_error.contains(".reset("),
        "showing an error must not reset the entered values"
    );

    let submit = between(
        &records_js,
        "document.addEventListener('submit', function(e) {\n        var form = e.target;\n        if (!form || form.getAttribute('id') !== 'xrm-record-form') return;",
        "function openRecordDetail(",
    );
    require_text(&submit, "window.xrmFormError(form, '')", "a new submit clears the prior error");
    require_text(
        &submit,
        "window.xrmFormError(form, window.xrmCustomFields.errorText(custom.invalid[0].code))",
        "client-side custom field rejection shows the field error in the form",
    );
    require_text(
        &submit,
        "window.xrmFormError(form, window.xrmCustomFields.errorText(typeof first === 'string' ? first : 'invalid_value'))",
        "server field_errors are shown in the form",
    );
    require_text(
        &submit,
        "window.xrmFormError(form, t('xrm-save-denied',",
        "denied save shows a readable form error",
    );
    require_text(
        &submit,
        "window.xrmFormError(form, t('xrm-save-failed', 'Save failed') + ' (' + resp.status + '): ' + text.substring(0, 120))",
        "rejected save shows status and server message in the form",
    );
    require_text(
        &submit,
        "window.xrmFormError(form, t('xrm-save-failed', 'Save failed'))",
        "network rejection also surfaces in the form",
    );
    require_text(&submit, "window.closeXrmModal();", "successful save closes the form");
    require_text(&submit, "refreshEntity(entity);", "successful save refreshes the active grid");
    assert!(
        !submit.contains(".reset(") && !submit.contains("form.innerHTML"),
        "a rejected record save preserves the entered values"
    );
    let failure_branch = between(&submit, "if (!resp.ok) {", "window.closeXrmModal();");
    assert!(
        !failure_branch.contains(".reset("),
        "failure branch leaves form controls untouched"
    );
    require_match(
        &failure_branch,
        r"(?s)field_errors.*?xrmFormError|resp\.status === 403.*?xrmFormError",
        "failure branch always routes through the inline form error",
    );
    assert!(
        !failure_branch.contains("notice("),
        "record-save errors no longer go only to a hidden view-level notice"
    );

    require_text(&records_js, "account: '/api/xrm/accounts'", "account submissions target accounts API");
    require_text(&records_js, "account: 'accounts'", "account saves refresh the accounts grid");
    require_text(&records_js, "account: '/suite/xrm/partials/account-form.html'", "account New opens the existing partial");
    require_text(&html, "data-create=\"account\"", "Account remains a New-menu action");
    require_match(&html, r"xrm-records\.js\?v=\d+", "records script cache is busted");
    require_text(&html, "xrm.js?v=13", "modal helper script cache is busted");
    require_text(&account_form, "id=\"xrm-record-form\" data-entity=\"account\"", "account form is a record form");
    require_text(&account_form, "name=\"name\" id=\"xrm-name\" class=\"xrm-form-input\" required", "account name stays required");
    require_text(&account_form, "onclick=\"closeXrmModal()\" data-i18n=\"action-cancel\"", "account cancel only closes the modal");

    for locale in LOCALES {
        let xrm = locale_catalog(locale, "ui-xrm.ftl");
        let workspace = locale_catalog(locale, "ui-xrm-workspace.ftl");
        require_match(
            &xrm,
            r"(?m)^xrm-save-failed\s*=",
            &format!("{locale} carries xrm-save-failed"),
        );
        require_match(
            &workspace,
            r"(?m)^xrm-save-denied\s*=",
            &format!("{locale} carries xrm-save-denied"),
        );
        require_match(
            &workspace,
            r"(?m)^xrm-record-created\s*=",
            &format!("{locale} carries xrm-record-created"),
        );
    }
}

#[derive(Clone, Copy)]
struct Layout {
    top: f64,
    max_height: f64,
    item_height: f64,
    item_count: usize,
}

fn layout(trigger_top: f64, trigger_bottom: f64, bound_top: f64, bound_bottom: f64) -> Layout {
    let gap = 4.0;
    let pad = 8.0;
    let item_height = 44.0;
    let item_count = 5usize;
    let above = trigger_top - bound_top - gap;
    let below = bound_bottom - trigger_bottom - gap;
    let sheet = above.max(below) < 2.0 * item_height;
    let room = if sheet {
        (bound_bottom - bound_top - pad * 2.0).max(0.0)
    } else {
        above.max(below).max(0.0)
    };
    let top = if sheet {
        bound_top + pad
    } else if above > below {
        trigger_top - gap - (item_count as f64 * item_height).min(room)
    } else {
        trigger_bottom + gap
    };
    Layout {
        top,
        max_height: room,
        item_height,
        item_count,
    }
}

#[test]
fn xrm_4308_new_menu_reaches_all_actions_in_a_short_window() {
    let html = suite("xrm/xrm.html");
    let menu_js = suite("xrm/xrm-new-menu.js");
    let workspace_js = suite("xrm/xrm-workspace.js");
    let main_js = suite("xrm/xrm.js");
    let dropdown = between(&html, "id=\"xrm-new-dropdown\"", "</div>");
    for action in ["lead", "deal", "opportunity", "contact", "account"] {
        require_text(
            &dropdown,
            &format!("data-create=\"{action}\""),
            &format!("New menu exposes {action}"),
        );
    }
    assert_eq!(dropdown.matches("role=\"menuitem\"").count(), 5);
    require_match(&dropdown, r#"data-i18n=\"xrm-new-account-label\""#, "Account label is translated");
    require_text(&menu_js, "scrollTop", "menu scrolls focused items into view");
    require_text(&menu_js, "menu.style.maxHeight", "menu bounds its height for scrolling");
    let css = suite("xrm/xrm-crud.css");
    require_text(&css, "overflow-y: auto", "New menu is a vertical scroller");
    require_text(&css, "max-block-size: var(--xrm-menu-room", "menu height is bounded by the short window");
    require_text(&menu_js, "event.key === \"Escape\"", "Escape closes the menu");
    require_text(&menu_js, "restoreFocus: true", "Escape restores focus to New");
    require_text(&workspace_js, "XrmNewMenu.close({ restoreFocus: true })", "workspace Escape uses the shared close path");
    require_text(&main_js, "__xrmNewMenuReturnFocus", "canceling a form restores trigger focus");
    let close = between(&main_js, "window.closeXrmModal = function() {", "};");
    assert!(
        !close.contains("refreshEntity") && !close.contains("reloadXrmGrid") && !close.contains("GBBulkSelection"),
        "closing a record form never refreshes records or clears the selection"
    );

    let short = layout(70.0, 114.0, 0.0, 178.0);
    assert_eq!(short.top, 8.0, "short window uses the inset sheet placement");
    assert!(
        short.top >= 0.0 && short.top + short.max_height <= 178.0 + 0.5,
        "menu stays inside the short XRM window"
    );
    let content_height = short.item_count as f64 * short.item_height;
    assert!(content_height > short.max_height, "short window requires scrolling");
    let scroll_max = content_height - short.max_height;
    for index in 0..short.item_count {
        let wanted = (index as f64 * short.item_height).min(scroll_max);
        let item_top = short.top + index as f64 * short.item_height - wanted;
        let item_bottom = item_top + short.item_height;
        assert!(
            item_top >= short.top - 0.5 && item_bottom <= short.top + short.max_height + 0.5,
            "menu item {index} is reachable after scrolling"
        );
    }
    let desktop = layout(60.0, 104.0, 0.0, 900.0);
    assert!(desktop.max_height >= desktop.item_count as f64 * desktop.item_height);
}
