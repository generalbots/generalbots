//! #4445 — Banking mobile layout, statement actions and focus recovery
//! contracts. These checks read the shipped sources only.

use super::read;

#[test]
fn banking_keyboard_height_keeps_refresh_and_range_reachable() {
    let html = read("botui/ui/suite/banking/banking.html");
    let css = read("botui/ui/suite/banking/banking.css");
    let compact = css.split_once("@container banking (max-width: 768px)")
        .map(|(_, rules)| rules).unwrap_or_default();
    assert!(compact.contains(".banking-search{flex:1 1 100%;min-width:0;width:100%}"));
    assert!(compact.contains(".banking-header-right .btn-primary{flex:0 0 auto;min-height:44px}"));
    let short = css.split_once("@media (max-height: 520px)")
        .and_then(|(_, rules)| rules.split_once(".banking-header{"))
        .and_then(|(_, rules)| rules.split_once('}'))
        .map(|(header, _)| header).unwrap_or_default();
    assert!(short.contains("max-height:46%") && short.contains("overflow-y:auto"),
        "a software keyboard must leave the wrapped controls reachable");
    let order = html.find("id=\"bankingSearch\"").zip(html.find("id=\"bankingDateRange\""))
        .zip(html.find("BankingApp.refresh()"));
    assert!(matches!(order, Some(((search, range), refresh)) if search < range && range < refresh),
        "tab order must follow search, date range, refresh");
}

#[test]
fn banking_mobile_header_controls_shrink_wrap_and_localize() {
    let html = read("botui/ui/suite/banking/banking.html");
    let css = read("botui/ui/suite/banking/banking.css");
    assert!(html.contains("class=\"banking-header-right\""), "header right group exists");
    assert!(html.contains("id=\"bankingSearch\""), "query input stays addressable");
    assert!(html.contains("data-i18n-placeholder=\"banking-search-placeholder\""), "query placeholder is localized");
    assert!(html.contains("data-i18n-aria-label=\"banking-search-label\""), "query accessible name is localized");
    assert!(html.contains("data-i18n-aria-label=\"banking-account-filter-label\""), "account filter accessible name is localized");
    assert!(html.contains("data-i18n-aria-label=\"banking-date-range-label\""), "date range accessible name is localized");
    assert!(html.contains("id=\"bankingDateRange\""), "date range select stays addressable");
    assert!(html.contains("class=\"btn-primary banking-refresh\""), "refresh keeps its compact button class");
    assert!(html.contains("data-i18n=\"action-refresh\""), "refresh label is localized");
    assert!(html.contains("role=\"tablist\""), "tab strip exposes tab semantics");
    assert!(html.contains("data-i18n-aria-label=\"banking-sections-label\""), "tab strip accessible name is localized");
    assert!(html.contains("aria-controls=\"statements-view\""), "tabs keep their panel relationship");

    assert!(
        css.contains("container-type:inline-size;container-name:banking"),
        "responsive rules follow the Banking pane, not only the viewport"
    );
    assert!(
        css.contains(".banking-search{display:flex;align-items:center;gap:8px;padding:8px 12px;background:var(--id-surface-solid);border:1px solid var(--id-line);border-radius:var(--id-radius-sm);flex:1 1 200px;min-width:0;max-width:100%"),
        "search can shrink below the old 240px floor"
    );
    assert!(!css.contains("min-width:240px"), "old fixed 240px search floor is gone");
    assert!(css.contains(".banking-search input{flex:1;min-width:0;width:100%"), "input itself can shrink");
    assert!(css.contains(".banking-header-right{display:flex;align-items:center;gap:12px;flex-wrap:wrap"), "date and refresh wrap");
    assert!(css.contains(".banking-tabs{display:flex;gap:4px;flex-wrap:wrap;min-width:0;max-width:100%}"), "wrapped translated tabs stay inside the pane");
    assert!(css.contains(".banking-tab{display:inline-flex;align-items:center;justify-content:center;min-height:36px"), "tab labels can wrap without collapsing the hit area");
    assert!(css.contains("@container banking (max-width: 768px)"), "narrow suite pane gets compact header rules");
    assert!(css.contains(".banking-header-right .banking-filter-select{flex:1 1 150px;min-width:0;max-width:100%;min-height:44px}"), "date select stays readable and tappable");
    assert!(css.contains(".banking-header-right{width:100%;flex:1 1 auto;justify-content:flex-start;gap:8px}"), "right controls wrap inside compact pane");
    assert!(css.contains("@media (pointer: coarse)"), "touch targets get a coarse-pointer floor");
    assert!(css.contains("box-shadow:var(--id-focus)"), "keyboard focus uses the identity focus token");
}

#[test]
fn banking_statements_keep_actions_outside_scroll_and_dialog_fits_keyboard() {
    let html = read("botui/ui/suite/banking/banking.html");
    let css = read("botui/ui/suite/banking/banking.css");
    let statements = html.split_once("class=\"banking-statements\"")
        .and_then(|(_, pane)| pane.split_once("</table>"))
        .map(|(table, _)| table)
        .unwrap_or_default();
    assert!(statements.contains("banking-statements-table"), "statement surface owns its table");
    assert!(
        statements.find("class=\"banking-statements-head\"").zip(statements.find("class=\"banking-table-scroll\"")).map_or(false, |(head, scroll)| head < scroll),
        "statement heading and action row stay outside the data scroller"
    );
    assert!(
        statements.find("id=\"banking-new-statement\"").zip(statements.find("class=\"banking-table-scroll\"")).map_or(false, |(action, scroll)| action < scroll),
        "New statement action remains outside horizontal scrolling"
    );
    assert!(statements.contains("onclick=\"BankingApp.showNewStatement(event)\""), "trigger is passed for focus return");
    assert!(statements.contains("data-i18n=\"banking-statement-new-action\""), "statement action is localized");
    assert!(statements.contains("class=\"banking-table-scroll\" role=\"region\" tabindex=\"0\""), "data region is keyboard reachable");
    assert!(statements.contains("class=\"banking-table banking-statements-table\""), "statement table has a dedicated scroll contract");
    assert!(statements.contains("id=\"statementsError\""), "statement errors have a status region");
    assert!(statements.contains("data-i18n=\"banking-statements-title\""), "statement title is localized");
    assert!(statements.contains("data-i18n=\"banking-statement-col-period\""), "period header is localized");
    assert!(statements.contains("data-i18n=\"banking-statement-format\""), "format header is localized");
    assert!(statements.contains("data-i18n=\"banking-statement-col-actions\""), "actions header is localized");

    let modal_start = html.find("id=\"bankingStatementModal\"");
    assert!(modal_start.is_some(), "statement dialog exists");
    if let Some(start) = modal_start {
        let modal = &html[start..];
        assert!(modal.contains("class=\"banking-statement-form\""), "statement form owns the dialog flex layout");
        assert!(modal.contains("class=\"banking-modal-body\""), "statement fields scroll inside the dialog");
        assert!(modal.contains("data-i18n-aria-label=\"action-close\""), "dialog close accessible name is localized");
        assert!(modal.contains("id=\"statementFormat\""), "format is available in the dialog");
        assert!(modal.contains("value=\"txt\""), "supported text format stays the default");
        assert!(modal.contains("data-i18n=\"banking-statement-format-text\""), "format option is localized");
        assert!(modal.contains("id=\"statementAccountStatus\" class=\"banking-form-status\" role=\"status\" aria-live=\"polite\""), "dialog status stays announced");
        assert!(
            modal.find("class=\"banking-modal-body\"").zip(modal.find("class=\"banking-modal-footer\"")).map_or(false, |(body, footer)| body < footer),
            "dialog footer remains outside the scrolling field body"
        );
    }

    assert!(css.contains(".banking-statements{display:flex;flex-direction:column;gap:12px;padding:24px;min-width:0;box-sizing:border-box}"), "statement surface fills the pane without page scroll");
    assert!(css.contains(".banking-statements-head{display:flex;flex-wrap:wrap;align-items:center;justify-content:space-between;gap:8px 12px;min-width:0}"), "statement action row wraps on long labels");
    assert!(css.contains(".banking-table-scroll{max-width:100%;overflow-x:auto"), "only the data region scrolls horizontally");
    assert!(css.contains(".banking-statements-table{min-width:680px}"), "wide statement data stays inside its scroller");
    assert!(css.contains(".banking-statement-account{max-width:240px;overflow-wrap:anywhere}"), "long bank names wrap");
    assert!(css.contains(".banking-statements-table th:last-child,.banking-statements-table td:last-child{position:sticky;right:0"), "download action stays reachable while scrolling");
    assert!(css.contains(".banking-view{display:none;flex:1;min-width:0;min-height:0;overflow-y:auto;overflow-x:hidden}"), "views never create page-wide horizontal scrolling");
    assert!(css.contains(".banking-modal-dialog{background:var(--id-surface-solid);border:1px solid var(--id-line);border-radius:var(--id-radius-card);width:min(460px,100%);max-height:min(90vh, calc(100vh - 32px));max-height:min(90dvh, calc(var(--gb-vv-height, 100dvh) - 32px));display:flex;flex-direction:column;overflow:hidden"), "dialog fits the visible viewport above the keyboard");
    assert!(css.contains(".banking-modal-body{display:flex;flex-direction:column;gap:12px;padding:18px;min-width:0;min-height:0;overflow-y:auto"), "dialog fields scroll inside the modal");
    assert!(css.contains(".banking-statement-form{display:flex;flex-direction:column;flex:1 1 auto;min-height:0;min-width:0;overflow:hidden}"), "statement form keeps body and footer separated");
    assert!(css.contains(".banking-modal-footer{display:flex;justify-content:flex-end;gap:8px;flex-wrap:wrap;flex:0 0 auto"), "dialog footer stays visible");
    assert!(css.contains(".banking-form-status[data-kind=\"error\"]{color:var(--id-danger-text)}"), "denied/error state stays distinct");
    assert!(css.contains(".banking-modal{padding:8px;padding-bottom:calc(8px + var(--gb-vv-bottom,0px))}"), "compact dialog reserves the keyboard inset");
    assert!(css.contains(".banking-modal-dialog{width:100%;max-height:calc(var(--gb-vv-height,100dvh) - 16px)}"), "compact dialog cap follows visual viewport");
    assert!(css.contains(".banking-modal-footer .btn-primary,.banking-modal-footer .btn-secondary{flex:1 1 auto;min-height:44px}"), "dialog actions keep a 44px touch target");
}

#[test]
fn banking_statement_draft_focus_and_recovery_survive_rotation() {
    let core = read("botui/ui/suite/banking/modules/01_core.js");
    let statements = read("botui/ui/suite/banking/modules/04_pix_statements.js");
    assert!(core.contains("statementAccount: '', statementPeriod: '', statementFormat: 'txt'"), "statement scope lives in app state");
    assert!(core.contains("if (typeof this.bindStatementDialog === 'function') this.bindStatementDialog();"), "dialog listeners bind on boot");
    assert!(core.contains("t.setAttribute('aria-selected', 'false')"), "tab selection updates accessible state");
    assert!(core.contains("t.tabIndex = -1"), "tab keyboard order follows selection");

    assert!(statements.contains("readStatementDraft()"), "draft restoration exists");
    assert!(statements.contains("saveStatementDraft()"), "draft persistence exists");
    assert!(statements.contains("gb-banking-statement-draft"), "draft key is stable");
    assert!(statements.contains("window.addEventListener('orientationchange'"), "rotation saves the statement draft");
    assert!(statements.contains("window.visualViewport.addEventListener('resize'"), "visual viewport changes save the draft");
    assert!(statements.contains("this.restoreStatementFocus()"), "closing returns focus");
    assert!(statements.contains("const trigger = this._statementTrigger;"), "original trigger is remembered");
    assert!(statements.contains("target.focus({ preventScroll: true })"), "focus return avoids jumping the pane");
    assert!(statements.contains("this._statementLoadSeq = (this._statementLoadSeq || 0) + 1"), "stale account loads are dropped");
    assert!(statements.contains("if (loadSeq !== this._statementLoadSeq) return;"), "closed dialog cannot repaint accounts");
    assert!(statements.contains("const remembered = accounts.some(account => String(account.id) === String(this.state.statementAccount));"), "remembered account is restored when still available");
    assert!(statements.contains("if (period) period.value = this.state.statementPeriod || '';"), "period is restored");
    assert!(statements.contains("body: JSON.stringify({ account_id: accountId, period: period, format: format })"), "chosen format is submitted");
    assert!(statements.contains("status.setAttribute('data-kind', 'error')"), "failed request marks the error status");
    assert!(statements.contains("status.scrollIntoView({ block: 'nearest' })"), "failed request keeps recovery status reachable");
    assert!(statements.contains("this._statementSubmitting === seq"), "failed request clears its busy guard for retry");
    assert!(statements.contains("if (event.target === modal) this.closeStatementModal();"), "backdrop dismiss follows one close path");
    assert!(statements.contains("if (event.key !== 'Escape' || modal.style.display === 'none') return;"), "Escape dismisses the statement dialog");
    assert!(statements.contains("window.gbT('action-download', 'Download')"), "download label is localized");
    assert!(statements.contains("banking-statement-download-label"), "download accessible name is localized");
    assert!(statements.contains("banking-statements-load-failed"), "statement load error is localized");
    assert!(statements.contains("banking-statements-empty"), "statement empty state is localized");
}

#[test]
fn banking_mobile_strings_exist_in_all_ten_locale_catalogs() {
    let keys = [
        "banking-sections-label",
        "banking-search-label",
        "banking-account-filter-label",
        "banking-date-range-label",
        "banking-statements-title",
        "banking-statement-new-action",
        "banking-statement-col-period",
        "banking-statement-col-opening",
        "banking-statement-col-closing",
        "banking-statement-col-generated",
        "banking-statement-col-actions",
        "banking-statement-format",
        "banking-statement-format-text",
        "banking-statements-load-failed",
        "banking-statements-empty",
        "banking-statement-download-label",
    ];
    for locale in ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"] {
        let catalog = read(&format!("botlib/locales/{locale}/ui-app-workflows.ftl"));
        for key in keys {
            let needle = format!("\n{key} = ");
            assert!(
                catalog.contains(&needle),
                "{locale} catalog defines {key}"
            );
        }
    }
    let html = read("botui/ui/suite/banking/banking.html");
    for key in [
        "banking-sections-label",
        "banking-search-label",
        "banking-account-filter-label",
        "banking-date-range-label",
        "banking-statements-title",
        "banking-statement-new-action",
        "banking-statement-col-period",
        "banking-statement-col-opening",
        "banking-statement-col-closing",
        "banking-statement-col-generated",
        "banking-statement-col-actions",
        "banking-statement-format",
        "banking-statement-format-text",
    ] {
        assert!(html.contains(key), "banking.html wires {key}");
    }
}
