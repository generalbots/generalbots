//! Port of `issue_3971_session_find_offline.js`.

use super::common::{read_text, Checks, LOCALES};
use super::session_find_model::SessionFindModel;
use std::path::Path;

const NEW_KEYS: [&str; 14] = [
    "vdi-find-label",
    "vdi-find-placeholder",
    "vdi-find-clear",
    "vdi-find-saved",
    "vdi-find-summary",
    "vdi-detail-title",
    "vdi-detail-close",
    "vdi-machine-name",
    "vdi-display-label",
    "vdi-display-label-hint",
    "vdi-save-label",
    "vdi-label-saved",
    "vdi-select-session",
    "vdi-select-connection",
];

pub fn run(root: &Path, checks: &mut Checks) {
    let mut model = SessionFindModel::new();
    let rail_html = model.session_list_html().to_string();

    checks.check(
        rail_html.matches("data-session-id=").count() == 20,
        "the rail renders all 20 mock sessions",
    );
    checks.check(
        rail_html.matches("Design review").count() >= 3,
        "duplicate titles are all rendered, not collapsed",
    );
    checks.check(
        rail_html.contains("studio-b.example") && rail_html.contains("studio-c.example"),
        "duplicate titles stay distinguishable by host in the row meta",
    );
    checks.check(
        model.find_results_hidden(),
        "the grouped find panel stays closed until the user searches",
    );
    checks.check(
        !model.sessions_section_hidden(),
        "current sessions stay in their own dashboard section without a query",
    );
    checks.check(
        !rail_html.contains("data-session-end"),
        "rails rows carry no End action; End lives only in the selected detail",
    );
    checks.check(
        rail_html.contains("data-select-session=\"s1\"")
            && rail_html.contains("aria-pressed=\"false\""),
        "each row exposes an explicit selection control",
    );

    model.set_display_label("session", "s2", "Weekly finance");
    checks.check(
        model.labels_json().contains("session:s2"),
        "the personal label is stored locally, not sent to the server",
    );
    model.set_search("weekly finance", "all");
    let labelled = model.find_current_html().to_string();
    checks.check(
        labelled.contains("Weekly finance") && labelled.contains("Design review"),
        "searching the personal label shows it while the machine name stays visible",
    );
    checks.check(
        labelled.contains("studio-b.example") && !labelled.contains("data-session-id=\"s1\""),
        "the label narrows the group to the chosen session only",
    );
    checks.check(
        !model.find_results_hidden() && !model.find_current_group_hidden(),
        "a query opens the Current sessions result group",
    );

    model.set_search("design review", "all");
    let find_html = model.find_current_html().to_string();
    checks.check(
        find_html.contains("data-session-id=\"s1\"")
            && find_html.contains("data-session-id=\"s2\"")
            && find_html.contains("data-session-id=\"s5\""),
        "all duplicate-titled current sessions match one search",
    );
    checks.check(
        model
            .find_saved_html()
            .contains("data-select-connection=\"c1\""),
        "the same query lists matching saved connections in their own group",
    );
    checks.check(
        model.find_summary() == "3 current, 1 saved",
        "the summary reports both group counts",
    );
    checks.check(
        model.find_saved_html().contains("Last used"),
        "saved results show authoritative last-used when the API supplies it",
    );

    model.set_search("", "running");
    checks.check(
        model.find_current_html().matches("data-session-id=").count() == 8,
        "the Running filter narrows to ready/connected sessions",
    );
    checks.check(
        model.find_saved_group_hidden() && model.find_saved_html().is_empty(),
        "the Running filter hides saved connections that have no running state",
    );
    checks.check(
        model.find_current_html().contains("data-state=\"ready\""),
        "running rows keep their state badge",
    );

    model.set_search("design review", "all");
    model.click_clear();
    checks.check(
        model.search_value().is_empty() && model.filter_value() == "all",
        "Clear empties the field and resets the filter",
    );
    checks.check(
        model.find_results_hidden(),
        "Clear closes the grouped results",
    );
    checks.check(
        model.resume_calls().is_empty()
            && model.end_calls().is_empty()
            && model.connect_calls().is_empty(),
        "searching and clearing never starts, resumes or ends a session",
    );

    model.set_search("studio", "all");
    checks.check(
        model.keydown_search_enter(),
        "Enter in the Find field is handled, not submitted",
    );
    checks.check(
        model.resume_calls().is_empty()
            && model.end_calls().is_empty()
            && model.connect_calls().is_empty(),
        "Enter in Find cannot auto-connect or end anything",
    );
    let selected_after_enter = model
        .selected_row()
        .map(|row| (row.kind.as_str(), row.id.as_str()));
    checks.check(
        selected_after_enter == Some(("session", "s1")),
        "Enter only selects the first result",
    );
    checks.check(
        model.find_detail_html().contains("data-session-focus")
            && model.resume_calls().is_empty()
            && model.end_calls().is_empty(),
        "Enter opens a detail with explicit Show, never an automatic resume or end",
    );

    model.click_select_session("s2");
    let selected = model
        .selected_row()
        .map(|row| (row.kind.as_str(), row.id.as_str()));
    checks.check(
        selected == Some(("session", "s2")) && model.session_detail_open(),
        "clicking a row selects it and opens its detail",
    );
    let detail = model.find_detail_html().to_string();
    checks.check(
        detail.contains("Weekly finance") && detail.contains("Design review"),
        "the detail shows the personal label and the unchanged machine name",
    );
    checks.check(
        detail.contains("Machine name") && detail.contains("data-session-end"),
        "the detail names the machine and keeps End separate from Find",
    );
    checks.check(
        !detail.contains("Last used"),
        "a session without authoritative last-used data does not invent one",
    );
    checks.check(
        model.selected_storage() == "session:s2",
        "the selected row survives a reload through session storage",
    );

    model.render_all();
    checks.check(
        model.find_current_html().contains("is-selected")
            && model.find_current_html().contains("aria-pressed=\"true\""),
        "a refresh keeps the selected row highlighted",
    );
    checks.check(
        model
            .selected_row()
            .map(|row| row.id.as_str())
            == Some("s2"),
        "a refresh keeps the selected row identity",
    );

    model.click_detail_close();
    checks.check(
        model.find_detail_hidden() && !model.session_detail_open(),
        "dismissing the detail hides it",
    );
    checks.check(
        model.active_element() == "s2",
        "focus returns to the selected row after dismissing the detail",
    );

    model.click_select_session("s2");
    model.set_label_input("Finance \"Tuesday\" <b>");
    model.click_save_label("session", "s2");
    checks.check(
        model.display_label("session", "s2") == "Finance \"Tuesday\" <b>"
            && model
                .find_detail_html()
                .contains("value=\"Finance &quot;Tuesday&quot; &lt;b&gt;\""),
        "saving the label stores it and escapes it as an attribute",
    );
    checks.check(
        model
            .toasts()
            .iter()
            .any(|entry| entry.message == "Label saved."),
        "saving the label confirms with a localized status toast",
    );
    checks.check(
        model.session_name("s2") == Some("Design review"),
        "the remote machine name is never mutated by a personal label",
    );

    checks.check(
        model.resume_calls().is_empty()
            && model.end_calls().is_empty()
            && model.connect_calls().is_empty(),
        "selection and label editing never connect, resume or end",
    );
    model.click_resume("s2");
    checks.check(
        model
            .resume_calls()
            .first()
            .map(|value| value.as_str())
            == Some("s2"),
        "Resume runs only from the explicit detail button",
    );
    checks.check(
        model.end_calls().is_empty(),
        "Resume does not end the session",
    );
    model.click_end("s2");
    checks.check(
        model
            .end_calls()
            .first()
            .map(|value| value.as_str())
            == Some("s2"),
        "End runs only from its own detail button",
    );
    checks.check(
        model.connect_calls().is_empty(),
        "ending a session does not open a saved connection",
    );

    for locale in LOCALES {
        let catalog = read_text(&root, &format!("botlib/locales/{locale}/ui-apps.ftl"));
        for key in NEW_KEYS {
            let prefix = format!("{key} = ");
            let matches = catalog
                .split('\n')
                .filter(|row| row.starts_with(&prefix))
                .collect::<Vec<_>>();
            let has_value = matches
                .first()
                .map(|row| row[prefix.len()..].trim().len() > 0)
                == Some(true);
            checks.check(
                matches.len() == 1 && has_value,
                format!("{locale} defines {key} exactly once with a value"),
            );
        }
    }
    checks.check(
        read_text(&root, "botlib/locales/en/ui-apps.ftl")
            .contains("vdi-find-label = Find a desktop"),
        "English carries the Find desktop copy",
    );
    let pt = read_text(&root, "botlib/locales/pt-BR/ui-apps.ftl");
    checks.check(
        pt.contains("vdi-find-label = Localizar um desktop")
            && pt.contains("vdi-display-label = Seu rótulo"),
        "pt-BR carries the Find desktop copy and the personal label",
    );

    let html = read_text(&root, "botui/ui/suite/desktop/vdi.html");
    checks.check(
        html.contains("data-i18n=\"vdi-find-label\"")
            && html.contains("data-i18n-placeholder=\"vdi-find-placeholder\""),
        "the Find field is declared with catalog keys",
    );
    checks.check(
        html.contains("id=\"vdi-find-current\"") && html.contains("id=\"vdi-find-saved\""),
        "markup provides separate Current and Saved result groups",
    );
    checks.check(
        html.contains("id=\"vdi-find-clear\"")
            && html.contains("data-i18n=\"vdi-find-clear\""),
        "markup provides a localized Clear control",
    );

    let find_module = read_text(root, "botui/ui/suite/desktop/vdi-modules/08_session_find.js");
    let rail_module = read_text(root, "botui/ui/suite/desktop/vdi-modules/06_session_rail.js");
    checks.check(
        rail_module.split('\n').count() < 450 && find_module.split('\n').count() < 450,
        "both session modules stay under the 450-line limit",
    );
    checks.check(
        rail_module.contains("function findActive")
            && find_module.contains("VDI.renderFind = renderFind"),
        "both modules share one limit-clamped find state",
    );

    let css = read_text(root, "botui/ui/suite/desktop/vdi-extras.css");
    checks.matches_in(
        &css,
        r"\.vdi-session-row\.is-selected\s*\{[^}]*--id-selected-bg",
        "the selected row uses the shared selected-state tokens",
    );
    checks.matches_in(
        &css,
        r"\.vdi-session-row\.is-selected \.vdi-session-name\s*\{[^}]*--id-selected-text",
        "the selected row uses the shared selected-state tokens",
    );
    checks.matches_in(
        &css,
        r"\.vdi-session-select:focus-visible\s*\{[^}]*box-shadow: var\(--id-focus\)",
        "the selection control keeps the shared focus token",
    );
    checks.matches_in(
        &css,
        r"\.vdi-session-select\s*\{[^}]*min-block-size: 44px",
        "touch targets are at least 44 px",
    );
    checks.check(
        css.contains("@media (max-width: 600px)")
            && regex_matches(
                r"\.vdi-session-body\s*\{[^}]*min-inline-size: 0",
                &css,
            ),
        "the rail collapses correctly in a 550 px window",
    );
    checks.check(
        css.contains("@media (max-width: 768px)") && css.contains("flex-wrap: wrap"),
        "rows wrap on a 390 px phone",
    );
}

fn regex_matches(pattern: &str, text: &str) -> bool {
    match regex::Regex::new(pattern) {
        Ok(re) => re.is_match(text),
        Err(_) => false,
    }
}
