//! #4448 — XRM compact record details and activity form regression checks.
//!
//! Offline contract for the mobile/compact customer pane:
//!   * the detail host lives inside the shared `.xrm-container.gb-panes` root
//!     so the shared compact overlay and Back control own it;
//!   * fields and activity controls reflow by pane width, not only viewport;
//!   * long identifiers wrap without hiding labels or the Close target;
//!   * list scroll/filter/trigger restoration stays inside the shared contract;
//!   * per-panel request tokens reject stale record loads without touching a
//!     second XRM pane;
//!   * rejected activities keep typed text and selected entity, accepted
//!     activities post once and re-read the same record;
//!   * all new strings exist in every locale catalog.

use super::common::{read_repo, regex, Checks};

const LOCALES: [&str; 10] = [
    "en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN",
];

const NEW_KEYS: [&str; 13] = [
    "xrm-record-details",
    "xrm-activity-type",
    "xrm-activity-timeline",
    "xrm-activity-empty",
    "xrm-activity-placeholder",
    "xrm-activity-log",
    "xrm-activity-failed",
    "xrm-deals-and-contacts",
    "xrm-no-deals-linked",
    "xrm-nothing-linked-account",
    "xrm-field-revenue",
    "xrm-lost-reason-placeholder",
    "xrm-save-reason",
];

fn matches(source: &str, pattern: &str) -> Result<bool, String> {
    Ok(regex(pattern)?.is_match(source))
}

pub fn check() -> Result<(), String> {
    let html = read_repo("botui/ui/suite/xrm/xrm.html")?;
    let crud = read_repo("botui/ui/suite/xrm/xrm-crud.css")?;
    let workspace = read_repo("botui/ui/suite/xrm/xrm-workspace.css")?;
    let contract = read_repo("botui/ui/suite/js/panes/01_contract.js")?;
    let records = read_repo("botui/ui/suite/xrm/xrm-records.js")?;
    let detail = read_repo("botui/ui/suite/xrm/xrm-detail-pane.js")?;
    let fragment = read_repo("botserver/crates/botxrm/src/ui/fragments/record_detail.rs")?;
    let mut checks = Checks::new();

    // Detail host is a descendant of the shared pane root, not a sibling.
    let container = html
        .find("class=\"xrm-container gb-app gb-panes\"")
        .ok_or_else(|| "xrm.html missing shared pane root".to_string())?;
    let panel = html
        .find("id=\"record-detail-panel\"")
        .ok_or_else(|| "xrm.html missing detail host".to_string())?;
    checks.check(panel > container, "detail host follows the XRM pane root");
    let between = &html[container..panel];
    checks.check(
        between.matches("<div").count() > between.matches("</div>").count(),
        "detail host is inside the shared .xrm-container.gb-panes root",
    );
    checks.check(
        html.contains("data-i18n-aria-label=\"xrm-record-details\""),
        "detail host has a localized accessible name",
    );
    let detail_script = html
        .find("xrm-detail-pane.js")
        .ok_or_else(|| "xrm.html missing xrm-detail-pane.js".to_string())?;
    let records_script = html
        .find("xrm-records.js")
        .ok_or_else(|| "xrm.html missing xrm-records.js".to_string())?;
    checks.check(
        detail_script < records_script,
        "detail pane module loads before record CRUD",
    );
    checks.check(
        matches(&html, r"xrm-detail-pane\.js\?v=[1-9][0-9]*")?,
        "detail pane module is cache-busted",
    );

    // XRM opts into both container names so shared gb-panes compact rules apply.
    checks.check(
        workspace.contains("container-type: inline-size;")
            && workspace.contains("container-name: xrm gb-panes;"),
        "XRM pane container keeps xrm and opts into gb-panes",
    );

    // Record fields reflow by pane width and wrap long identifiers.
    checks.check(
        crud.contains("repeat(auto-fit, minmax(min(100%, 180px), 1fr))"),
        "record fields size columns from available width",
    );
    checks.check(
        matches(
            &crud,
            r"(?s)@container\s+xrm\s+\(max-width:\s*560px\)\s*\{.*?\.record-detail-fields\s*\{[^}]*grid-template-columns:\s*minmax\(0,\s*1fr\)",
        )?,
        "narrow pane reflows record fields to one column",
    );
    checks.check(
        matches(
            &crud,
            r"(?s)\.record-detail-fields\s+\.detail-field\s*\{[^}]*min-width:\s*0",
        )?,
        "record field cells can shrink below their content",
    );
    checks.check(
        matches(
            &crud,
            r"(?s)\.record-detail-fields\s+\.detail-field\s+span\s*\{[^}]*white-space:\s*normal;[^}]*overflow-wrap:\s*anywhere;[^}]*word-break:\s*break-word",
        )?,
        "long field values wrap without losing characters",
    );
    checks.check(
        matches(
            &crud,
            r"(?s)\.record-detail-fields\s+\.detail-field\s+label\s*\{[^}]*overflow-wrap:\s*anywhere",
        )?,
        "field labels wrap instead of clipping",
    );
    checks.check(
        matches(
            &crud,
            r"(?s)\.record-detail-head\s*\{[^}]*display:\s*grid;[^}]*grid-template-columns:\s*minmax\(0,\s*1fr\)\s+auto",
        )? && matches(
            &crud,
            r"(?s)\.record-detail-close\s*\{[^}]*min-width:\s*44px;[^}]*min-height:\s*44px",
        )? && matches(
            &crud,
            r"(?s)\.record-detail-close\s*\{[^}]*grid-column:\s*2;[^}]*grid-row:\s*1",
        )?,
        "Close stays in the header grid with a 44px target",
    );
    checks.check(
        matches(
            &crud,
            r#"(?s)\.xrm-container\.gb-panes\.gb-panes-compact\[data-gb-panes-detail-mode="overlay"\]\.is-detail-open\s*>\s*\.xrm-detail-panel\s*\{[^}]*padding:\s*0;[^}]*overflow:\s*hidden"#,
        )?,
        "compact overlay makes the XRM panel a scoped flex scroller",
    );
    checks.check(
        matches(
            &crud,
            r"(?s)\.xrm-detail-panel\.open\s*>\s*\.record-detail\s*\{[^}]*flex-direction:\s*column",
        )? && matches(
            &crud,
            r"(?s)\.record-detail-body\s*\{[^}]*overflow-y:\s*auto",
        )?,
        "record body owns vertical scrolling while header stays visible",
    );

    // Activity form reflows and keeps 44px touch targets.
    checks.check(
        matches(
            &crud,
            r"(?s)\.activity-form\s*\{[^}]*display:\s*grid;[^}]*grid-template-columns:\s*minmax\(0,\s*110px\)\s+minmax\(0,\s*1fr\)\s+auto",
        )?,
        "desktop activity form keeps type, subject and Log on one row",
    );
    checks.check(
        matches(
            &crud,
            r"(?s)@container\s+xrm\s+\(max-width:\s*560px\)\s*\{.*?\.activity-form\s*\{[^}]*grid-template-columns:\s*minmax\(0,\s*1fr\)\s+auto",
        )?,
        "narrow pane reflows activity type onto its own row",
    );
    checks.check(
        matches(
            &crud,
            r"(?s)@container\s+xrm\s+\(max-width:\s*380px\)\s*\{.*?\.activity-form\s*\{[^}]*grid-template-columns:\s*minmax\(0,\s*1fr\)",
        )?,
        "very narrow pane stacks subject and Log",
    );
    checks.check(
        matches(
            &crud,
            r"(?s)\.activity-form\s+select,\s*\.activity-form\s+input\s*\{[^}]*width:\s*100%;[^}]*min-width:\s*0",
        )? && matches(
            &crud,
            r"(?s)\.activity-form\s+button\s*\{[^}]*min-width:\s*44px;[^}]*min-height:\s*44px",
        )? && matches(
            &crud,
            r"(?s)\.xrm-activity-status\s*\{[^}]*grid-column:\s*1\s*/\s*-1",
        )?,
        "activity inputs, validation status and Log target stay reachable",
    );

    checks.check(
        crud.contains(".activity-form > .gb-field-wizard-anchor { grid-area: 1 / 2 / 2 / 3; }")
            && crud.contains(".activity-form > .gb-field-wizard-anchor { grid-area: 2 / 1 / 3 / 2; }"),
        "the field wizard stays within the subject cell and leaves Log clickable",
    );

    // Shared pane contract: scoped filter restore, trigger focus, overlay rotation.
    checks.check(
        contract.contains("function filterControls(primary)")
            && contract.contains("filters: filterControls(primary)")
            && contract.contains("state.filters"),
        "shared list state captures the active view filters",
    );
    checks.check(
        contract.contains("saveState(root, primary, rows, trigger)")
            && contract.contains("trigger: trigger || null")
            && contract.contains("state.trigger && state.trigger.isConnected")
            && contract.contains("focusTarget.focus()"),
        "closing details returns focus to the originating row or trigger",
    );
    checks.check(
        contract.contains("scrollContainer(primary).scrollTop = state.scroll"),
        "closing details restores local list scroll",
    );
    checks.check(
        contract.contains(
            "mode !== \"compact\" && root.getAttribute(\"data-gb-panes-detail-mode\") !== \"overlay\"",
        ),
        "overlay detail survives rotation out of compact",
    );
    checks.check(
        contract.contains("openDetail(root, row)"),
        "row taps pass the originating row to the pane contract",
    );

    // Per-panel request race guards and activity semantics.
    checks.check(
        detail.contains("var detailRequests = new WeakMap();")
            && detail.contains("detailRequests.get(panel)")
            && detail.contains("detailRequests.set(panel, value)"),
        "record requests are tracked per detail panel",
    );
    checks.check(
        detail.contains("function nextRequest(panel)")
            && records.contains("detailPane.nextRequest(panel)")
            && records.contains("panel.dataset.requestKey !== token")
            && records.contains("detailPane.requestNumber(panel)")
            && records.contains("!panel.isConnected"),
        "a delayed first record response cannot replace the second record",
    );
    checks.check(
        records.contains("window.GBPanes.open(root, trigger || null)"),
        "opening a record uses the shared compact pane open path",
    );
    checks.check(
        records.contains("panel.querySelector('.gb-pane-back')")
            && records.contains("panel.insertBefore(back, panel.firstChild)"),
        "re-rendering a record keeps the shared Back control",
    );
    checks.check(
        detail.contains("window.GBPanes.close(root)")
            && detail.contains("panel.classList.remove('open', 'active', 'show', 'visible')"),
        "closing a record restores the shared compact pane",
    );
    checks.check(
        detail.contains("if (form.dataset.submitting === '1') return;")
            && detail.contains("form.dataset.submitting = '1';"),
        "activity form ignores duplicate submits",
    );
    let activity_error = detail
        .find("showActivityError(status, t('xrm-activity-failed'")
        .ok_or_else(|| "activity failure branch missing".to_string())?;
    let activity_reset = detail
        .find("form.reset();")
        .ok_or_else(|| "activity success reset missing".to_string())?;
    checks.check(
        activity_error < activity_reset,
        "rejected activity preserves the pending subject and type",
    );
    checks.check(
        detail.contains("if (!resp.ok) {")
            && detail.contains("form.dataset.submitting = '';")
            && detail.contains("openXrmRecordDetail(entity, id, trigger || null)"),
        "accepted activity re-reads the same record once",
    );
    checks.check(
        detail.contains("window.visualViewport")
            && detail.contains("visualViewport.addEventListener('resize'")
            && detail.contains("visualViewport.addEventListener('scroll'")
            && detail.contains("window.addEventListener('orientationchange'")
            && detail.contains("--xrm-detail-height")
            && detail.contains("--xrm-detail-top")
            && detail.contains("scrollIntoView({ block: 'nearest', inline: 'nearest' })"),
        "activity input stays reachable above the software keyboard and rotation",
    );
    checks.check(
        records.contains("window.__xrmRecordsBound") && detail.contains("window.XrmDetailPane"),
        "re-injecting the XRM app does not duplicate activity submit handlers",
    );

    // Server fragment localizes changed strings and exposes inline validation.
    checks.check(
        fragment.contains("data-i18n-aria-label=\"action-close\"")
            && fragment.contains("data-i18n-title=\"action-close\"")
            && fragment.contains("type=\"button\" class=\"record-detail-close\""),
        "detail Close control has a localized accessible name",
    );
    checks.check(
        fragment.contains("data-i18n=\"xrm-activity-timeline\"")
            && fragment.contains("data-i18n=\"xrm-activity-empty\"")
            && fragment.contains("data-i18n-placeholder=\"xrm-activity-placeholder\"")
            && fragment.contains("data-i18n=\"xrm-activity-log\"")
            && fragment.contains("data-i18n-aria-label=\"xrm-activity-type\""),
        "activity timeline labels use catalog keys",
    );
    checks.check(
        fragment.contains("data-i18n=\"contacts-activity-note\"")
            && fragment.contains("data-i18n=\"contacts-activity-call\"")
            && fragment.contains("data-i18n=\"contacts-activity-email\"")
            && fragment.contains("data-i18n=\"contacts-activity-meeting\"")
            && fragment.contains("data-i18n=\"contacts-activity-task\""),
        "activity type options are localized",
    );
    checks.check(
        fragment.contains("class=\"xrm-activity-status\" role=\"status\" aria-live=\"polite\""),
        "activity validation writes to a polite status region",
    );
    checks.check(
        fragment.contains("data-i18n=\"{key}\"")
            && fragment.contains("\"contacts-field-email\"")
            && fragment.contains("\"xrm-field-revenue\"")
            && fragment.contains("\"xrm-lost-reason\"")
            && fragment.contains("data-i18n=\"xrm-save-reason\""),
        "record detail fields use localized labels",
    );

    // Every new key exists in all ten locale catalogs.
    for locale in LOCALES {
        let catalog = read_repo(&format!("botlib/locales/{locale}/ui-xrm-workspace.ftl"))?;
        for key in NEW_KEYS {
            let prefix = format!("{key} =");
            let present = catalog.lines().any(|line| {
                let trimmed = line.trim_start();
                trimmed.starts_with(&prefix)
                    && trimmed
                        .split_once('=')
                        .map_or(false, |(_, value)| !value.trim().is_empty())
            });
            checks.check(present, format!("{locale} catalog carries {key}"));
        }
    }

    checks.finish("issue_4448_xrm_mobile")
}
