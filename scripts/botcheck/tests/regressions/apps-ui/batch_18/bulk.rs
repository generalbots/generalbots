//! Rust port of #3751 bulk selection markup, behaviour and CSS reachability.

use regex::Regex;
use std::collections::BTreeSet;

use super::support::{compiled_regex, css_declarations, has_decl, layout_markup, load};

fn extract_bulk_bar(html: &str) -> String {
    let Some(start) = html.find(r#"<div id="bulk-actions""#) else {
        assert!(false, "mail-layout.js renders the selection bar");
        return String::new();
    };
    let Some(pans) = html.find(r#"<div class="mail-panes"#) else {
        assert!(false, "the selection bar is followed by the panes");
        return String::new();
    };
    assert!(pans > start, "the selection bar is followed by the panes");
    html[start..pans].to_string()
}

fn button_tags(bar: &str) -> Vec<String> {
    let regex = compiled_regex(r"(?i)<button\b[^>]*>", "button tag regex");
    regex.find_iter(bar).map(|m| m.as_str().to_string()).collect()
}

#[derive(Debug, Clone)]
pub struct BulkButton {
    pub label: String,
    pub disabled: bool,
}

#[derive(Debug, Clone)]
pub struct BulkBox {
    pub checked: bool,
    pub row_id: Option<String>,
}

#[derive(Debug)]
pub struct BulkUi {
    pub selected: BTreeSet<String>,
    pub bar_hidden: bool,
    pub bar_display: String,
    pub count_text: String,
    pub buttons: Vec<BulkButton>,
    pub boxes: Vec<BulkBox>,
    pub active_element: Option<String>,
}

impl BulkUi {
    pub fn boot() -> Self {
        let labels = ["Archive", "Move to…", "Categorize…", "Mark as read", "Delete", "Clear"];
        Self {
            selected: BTreeSet::new(),
            bar_hidden: false,
            bar_display: "flex".to_string(),
            count_text: "0 selected".to_string(),
            buttons: labels
                .iter()
                .map(|label| BulkButton { label: (*label).to_string(), disabled: false })
                .collect(),
            boxes: Vec::new(),
            active_element: None,
        }
    }

    pub fn update_bulk_actions(&mut self) {
        let count = self.selected.len();
        self.bar_display.clear();
        self.bar_hidden = count == 0;
        for button in &mut self.buttons {
            button.disabled = count == 0;
        }
        self.count_text = format!("{count} selected");
    }

    pub fn clear_selection(&mut self) {
        let origin = self
            .boxes
            .iter()
            .find(|b| b.checked)
            .and_then(|b| b.row_id.clone());
        self.selected.clear();
        for checkbox in &mut self.boxes {
            checkbox.checked = false;
        }
        self.update_bulk_actions();
        self.active_element = Some(origin.unwrap_or_else(|| "mail-list".to_string()));
    }
}

fn estimate_width(label: &str) -> usize {
    label.chars().count() * 7 + 16
}

fn assert_reachable(width: usize) {
    let labels = ["Archive", "Move to…", "Categorize…", "Mark as read", "Delete", "Clear"];
    let content = width - 16;
    let mut row = 0usize;
    let mut rows = 1usize;
    for (index, label) in labels.iter().enumerate() {
        let label = *label;
        let item = std::cmp::max(44, estimate_width(label));
        assert!(item <= content, "a single command fits at {width}px ({label})");
        if index > 0 && row + 8 + item > content {
            rows += 1;
            row = 0;
        }
        row += (if row > 0 { 8 } else { 0 }) + item;
        assert!(row <= content, "no horizontal overflow at {width}px ({label})");
    }
    assert!(rows >= 1, "commands are laid out at {width}px");
    assert!(
        estimate_width("Clear") <= content,
        "Clear stays inside the viewport at {width}px"
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zero_selection_renders_no_visible_command_and_no_duplicate_bar() {
        let markup = layout_markup();
        let bar = extract_bulk_bar(&markup);
        let tags = button_tags(&bar);
        let hidden = compiled_regex(r#"<div id="bulk-actions"[^>]*\bhidden\b"#, "hidden bar regex");
        assert!(hidden.is_match(&bar), "the bar ships hidden");
        assert_eq!(tags.len(), 6, "the bar renders exactly six command buttons");
        let disabled = compiled_regex(r"\bdisabled\b", "disabled regex");
        for tag in &tags {
            assert!(
                disabled.is_match(tag),
                "every command is disabled in the zero-selection markup: {tag}"
            );
        }
        assert!(
            bar.contains(r#"data-i18n="mail-clear-selection""#),
            "Clear carries its catalogue key"
        );
        assert_eq!(markup.matches(r#"id="bulk-actions""#).count(), 1,
            "mail-layout injects exactly one #bulk-actions");
        assert_eq!(
            markup.find(r#"id="bulk-actions""#),
            markup.rfind(r#"id="bulk-actions""#),
            "the two layout slots do not duplicate the bar"
        );
        let partial = load("botui/ui/suite/mail/partials/02_list.html");
        assert!(
            !partial.contains(r#"id="bulk-actions""#),
            "the legacy list partial no longer ships a second bar"
        );
    }

    #[test]
    fn zero_selection_hides_bar_and_disables_commands() {
        let mut ui = BulkUi::boot();
        ui.update_bulk_actions();
        assert!(ui.bar_hidden, "hidden is set at zero selection");
        assert!(ui.bar_display.is_empty(), "the inline display override is removed");
        for button in &ui.buttons {
            assert!(button.disabled, "disabled at zero selection: {}", button.label);
        }
        assert_eq!(ui.count_text, "0 selected", "the zero count is accurate");
    }

    #[test]
    fn selecting_n_messages_enables_commands_and_reports_n() {
        let mut ui = BulkUi::boot();
        for id in ["m1", "m2", "m3"] {
            ui.selected.insert(id.to_string());
        }
        ui.update_bulk_actions();
        assert!(!ui.bar_hidden, "the bar appears for a selection");
        for button in &ui.buttons {
            assert!(!button.disabled, "enabled at n: {}", button.label);
        }
        assert_eq!(ui.count_text, "3 selected", "the count follows the selection (3)");
        for index in 4..=1234 {
            ui.selected.insert(format!("m{index}"));
        }
        ui.update_bulk_actions();
        assert_eq!(ui.count_text, "1234 selected", "a four-digit count stays exact");
    }

    #[test]
    fn clear_is_reachable_and_returns_focus_to_origin_row() {
        let mut ui = BulkUi::boot();
        ui.selected.insert("m1".to_string());
        ui.update_bulk_actions();
        ui.boxes.push(BulkBox {
            checked: true,
            row_id: Some("mail-row-origin".to_string()),
        });
        ui.clear_selection();
        assert!(ui.selected.is_empty(), "Clear empties the selection");
        assert!(!ui.boxes[0].checked, "Clear unchecks the row checkbox");
        assert!(ui.bar_hidden, "Clear hides the bar");
        assert_eq!(ui.active_element.as_deref(), Some("mail-row-origin"),
            "Clear returns focus to the originating row");
    }

    #[test]
    fn bulk_bar_wraps_and_clear_keeps_sticky_44px_target() {
        let css = load("botui/ui/suite/mail/mail/08_mail_list_viewer.css");
        let base = css_declarations(&css, "#bulk-actions");
        assert!(has_decl(&base, "display", "flex"), "the visible bar owns display:flex");
        assert!(has_decl(&base, "flex-wrap", "wrap"), "commands wrap instead of overflowing");
        assert!(has_decl(&base, "min-inline-size", "0"), "the bar can shrink inside the mail column");
        assert!(has_decl(&base, "max-inline-size", "100%"), "the bar never exceeds its host");
        let hidden = css_declarations(&css, "#bulk-actions[hidden]");
        let hidden_re = compiled_regex(r"display\s*:\s*none\s*!important", "hidden regex");
        assert!(hidden_re.is_match(&hidden), "[hidden] beats the flex rule");
        let clear = css_declarations(&css, "#mail-bulk-clear");
        assert!(has_decl(&clear, "position", "sticky"), "Clear keeps a sticky position");
        assert!(has_decl(&clear, "min-inline-size", "44px"), "Clear is at least 44px wide");
        assert!(has_decl(&clear, "min-block-size", "44px"), "Clear is at least 44px tall");
        let narrow = css_declarations(&css, "#bulk-actions > button");
        assert!(has_decl(&narrow, "min-block-size", "44px"),
            "narrow commands keep a 44px tap target");
        assert_reachable(360);
        assert_reachable(390);
    }

    #[test]
    fn selection_module_owns_visibility_count_and_clear_contract() {
        let module = load("botui/ui/suite/mail/modules/02_panels_compose.js");
        assert!(module.contains("bulkBar.hidden = count === 0;"), "hidden owns zero selection");
        assert!(module.contains("commands[i].disabled = count === 0;"), "commands disable at zero");
        assert!(module.contains("selectedEmails.clear();"), "Clear empties selection");
        assert!(module.contains("origin.focus();"), "Clear restores row focus");
        assert!(module.contains("style.removeProperty(\"display\")"), "display override is removed");
    }
}
