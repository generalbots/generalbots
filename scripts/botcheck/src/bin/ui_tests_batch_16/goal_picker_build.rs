//! Build/mount/event methods of the #3218 goal picker component (child module
//! so it can use the picker state without widening field visibility).

use super::super::goal_picker_model::parse_subject;
use super::{goal_t, Picker, PickerAction, NONE};

impl Picker {
    fn build_root(&mut self) -> usize {
        let sanitized: String = self
            .subject
            .chars()
            .map(|ch| {
                if ch.is_ascii_alphanumeric() || ch == '_' || ch == '-' {
                    ch
                } else {
                    '-'
                }
            })
            .collect();
        self.id = format!("gb-goal-picker-{sanitized}");
        let subject = self.subject.clone();
        let id = self.id.clone();
        let root = self.el(
            "div",
            "gb-goal-picker",
            &[("data-gb-goal-picker", ""), ("data-subject", &subject)],
        );
        let chips = self.el("ul", "gb-goal-chips", &[("role", "list")]);
        if let Some(node) = self.dom.nodes.get_mut(chips) {
            node.hidden = true;
        }
        let add = self.el(
            "button",
            "gb-goal-add",
            &[
                ("type", "button"),
                ("data-i18n", "goals-link-add"),
            ],
        );
        let add_text = goal_t("goals-link-add", "Link to objective");
        self.dom.set_text(add, &add_text);
        let popover = self.el("div", "gb-goal-popover", &[("hidden", "")]);
        let input_id = format!("{id}-input");
        let list_id = format!("{id}-list");
        let picker_label = goal_t("goals-link-picker-label", "Search objectives");
        let placeholder = goal_t("goals-link-placeholder", "Search objectives…");
        let input = self.el(
            "input",
            "gb-goal-search",
            &[
                ("type", "search"),
                ("role", "combobox"),
                ("id", &input_id),
                ("aria-expanded", "false"),
                ("aria-autocomplete", "list"),
                ("aria-controls", &list_id),
                ("aria-label", &picker_label),
                ("data-i18n-aria-label", "goals-link-picker-label"),
                ("placeholder", &placeholder),
                ("data-i18n-placeholder", "goals-link-placeholder"),
            ],
        );
        let list = self.el(
            "ul",
            "gb-goal-options",
            &[("role", "listbox"), ("id", &list_id)],
        );
        if let Some(node) = self.dom.nodes.get_mut(list) {
            node.hidden = true;
        }
        let empty_node = self.el("p", "gb-goal-empty", &[("hidden", "")]);
        let empty_text = self.el("span", "", &[]);
        let empty_action = self.el(
            "button",
            "gb-goal-create",
            &[
                ("type", "button"),
                ("data-i18n", "goals-link-empty-action"),
            ],
        );
        let empty_action_text = goal_t("goals-link-empty-action", "Create an objective");
        self.dom.set_text(empty_action, &empty_action_text);
        self.listen(empty_action, "click", PickerAction::OpenGoals);
        self.dom.append_child(empty_node, empty_text);
        self.dom.append_child(empty_node, empty_action);
        let status_node = self.el(
            "p",
            "gb-goal-status",
            &[("role", "status"), ("aria-live", "polite")],
        );
        self.dom.append_child(popover, input);
        self.dom.append_child(popover, list);
        self.dom.append_child(popover, empty_node);
        self.dom.append_child(popover, status_node);
        self.dom.append_child(root, chips);
        self.dom.append_child(root, add);
        self.dom.append_child(root, popover);

        self.root = root;
        self.chip_list = chips;
        self.popover = popover;
        self.input = input;
        self.list = list;
        self.empty_node = empty_node;
        self.empty_text = empty_text;
        self.empty_action = empty_action;
        self.status_node = status_node;
        self.add_btn = add;

        self.listen(add, "click", PickerAction::ToggleAdd);
        self.listen(input, "input", PickerAction::InputChanged);
        root
    }

    pub fn mount(&mut self, container: usize, raw_subject: &str) -> Option<usize> {
        let subject = match parse_subject(raw_subject) {
            Some(value) => value,
            None => {
                if let Some(existing) = self.dom.query_selector(container, "[data-gb-goal-picker]") {
                    self.dom.remove(existing);
                }
                return None;
            }
        };
        let existing = self.dom.query_selector(container, "[data-gb-goal-picker]");
        if let Some(node) = existing {
            if self.dom.get_attr(node, "data-subject").as_deref() == Some(subject.value.as_str()) {
                return Some(node);
            }
            self.dom.remove(node);
        }
        self.subject = subject.value;
        self.goals.clear();
        self.objectives.clear();
        self.objectives_loaded = false;
        self.query.clear();
        self.open = false;
        let root = self.build_root();
        self.dom.append_child(container, root);
        self.refresh();
        Some(root)
    }

    pub fn fire(&mut self, node: usize, event: &str) {
        let action = self
            .listeners
            .get(&(node, event.to_string()))
            .cloned();
        match action {
            Some(PickerAction::ToggleAdd) => {
                if self.open {
                    self.close_picker();
                } else {
                    self.open_picker();
                }
            }
            Some(PickerAction::AttachOption { objective_id, title }) => {
                self.attach_goal(&objective_id, &title);
            }
            Some(PickerAction::DetachGoal { objective_id }) => {
                self.detach_goal(&objective_id);
            }
            Some(PickerAction::InputChanged) => {
                let value = self.dom.value(self.input);
                self.query = value;
                self.open = true;
                self.render();
            }
            Some(PickerAction::OpenGoals) => {
                self.goals_opened += 1;
            }
            Some(PickerAction::OpenLink { link }) => {
                self.opened_links.push(link);
            }
            None => {}
        }
    }

    pub fn click(&mut self, node: usize) {
        self.fire(node, "click");
    }

    pub fn add_button(&self, root: usize) -> Option<usize> {
        self.dom
            .all(root)
            .into_iter()
            .find(|node| self.dom.nodes.get(*node).map(|n| n.class_name == "gb-goal-add").unwrap_or(false))
    }
}
