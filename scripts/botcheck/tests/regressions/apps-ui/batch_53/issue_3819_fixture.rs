use super::support::{parse_addresses, ChipModel};
use std::collections::BTreeMap;

#[derive(Clone, Debug)]
pub struct MenuOption {
    pub field: String,
    pub disabled: bool,
    pub min_height: f64,
    pub min_width: f64,
    pub rect: Option<Rect>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect {
    pub left: f64,
    pub top: f64,
    pub right: f64,
    pub bottom: f64,
}

impl Rect {
    pub fn new(left: f64, top: f64, right: f64, bottom: f64) -> Self {
        Self {
            left,
            top,
            right,
            bottom,
        }
    }

    pub fn width(&self) -> f64 {
        self.right - self.left
    }

    pub fn height(&self) -> f64 {
        self.bottom - self.top
    }

    pub fn contains(&self, x: f64, y: f64) -> bool {
        x >= self.left && x <= self.right && y >= self.top && y <= self.bottom
    }

    pub fn centre(&self) -> (f64, f64) {
        ((self.left + self.right) / 2.0, (self.top + self.bottom) / 2.0)
    }
}

#[derive(Clone, Debug)]
pub struct Menu {
    pub owner_is_dialog: bool,
    pub heading: String,
    pub z_index: f64,
    pub isolation: String,
    pub pointer_events: String,
    pub options: Vec<MenuOption>,
    pub rect: Rect,
}

#[derive(Clone, Debug)]
pub struct MoveWorld {
    pub width: f64,
    pub height: f64,
    pub chips: ChipModel,
    pub modal: Rect,
    pub subject: Rect,
    pub anchor: Rect,
    pub menu: Option<Menu>,
    pub focus: String,
    pub expanded_anchor: bool,
    pub escape_cancel_pending: bool,
    pub selected_input: String,
    pub context_field: String,
    pub context_email: String,
}

pub fn clamp(value: f64, min: f64, max: f64) -> f64 {
    value.min(max).max(min).min(min.max(max))
}

/// Mirrors `position(anchor)` of `06c_recipient_move.js` with a 200px default
/// menu width and the heading + three 44px options height.
pub fn position_menu(width: f64, height: f64, anchor: Rect) -> Rect {
    let margin = 8.0;
    let available_width = 44.0f64.max(width - margin * 2.0);
    let menu_width = clamp(200.0, 44.0, available_width);
    let menu_height: f64 = 4.0 * 44.0 + 24.0;
    let max_height = 44.0f64.max(height - margin * 2.0);
    let menu_height = menu_height.min(max_height);
    let left = clamp(
        anchor.left,
        margin,
        width - menu_width - margin,
    );
    let below = anchor.bottom + 4.0;
    let above = anchor.top - menu_height - 4.0;
    let mut top = below;
    if below + menu_height > height - margin && above >= margin {
        top = above;
    }
    top = clamp(top, margin, height - menu_height - margin);
    Rect::new(left, top, left + menu_width, top + menu_height)
}

impl MoveWorld {
    pub fn new(width: f64) -> Self {
        let anchor = Rect::new(210.0, 700.0, 231.0, 716.0);
        let mut world = Self {
            width,
            height: 844.0,
            chips: ChipModel::new(),
            modal: Rect::new(0.0, 0.0, width, 844.0),
            subject: Rect::new(0.0, 450.0, width, 720.0),
            anchor,
            menu: None,
            focus: String::new(),
            expanded_anchor: false,
            escape_cancel_pending: false,
            selected_input: String::new(),
            context_field: String::new(),
            context_email: String::new(),
        };
        world.chips.move_focus = 0;
        world
    }

    pub fn set_only(&mut self, field: &str, email: &str) {
        self.chips.set_values(
            if field == "to" { email } else { "" },
            if field == "cc" { email } else { "" },
            if field == "bcc" { email } else { "" },
        );
    }

    pub fn open_menu(&mut self, field: &str, email: &str) -> &Menu {
        assert!(
            self.chips.chips(field).iter().any(|item| item == email),
            "{field} has a chip for {email}"
        );
        let rect = position_menu(self.width, self.height, self.anchor);
        let fields = ["to", "cc", "bcc"];
        let mut options = Vec::new();
        let mut option_rects = Vec::new();
        for (index, target) in fields.iter().enumerate() {
            let option = MenuOption {
                field: (*target).to_string(),
                disabled: *target == field,
                min_height: 44.0,
                min_width: 44.0,
                rect: None,
            };
            options.push(option);
            let top = rect.top + 28.0 + index as f64 * 44.0;
            option_rects.push(Rect::new(
                rect.left + 4.0,
                top,
                rect.right - 4.0,
                top + 44.0,
            ));
        }
        for (option, rect) in options.iter_mut().zip(option_rects.iter()) {
            option.rect = Some(*rect);
        }
        let first_enabled = options
            .iter()
            .position(|option| !option.disabled)
            .unwrap_or(0);
        self.focus = format!("option-{first_enabled}");
        self.expanded_anchor = true;
        self.escape_cancel_pending = false;
        self.context_field = field.to_string();
        self.context_email = email.to_string();
        let menu = Menu {
            owner_is_dialog: true,
            heading: format!("Move {email} to…"),
            z_index: 2147483000.0,
            isolation: "isolate".to_string(),
            pointer_events: "auto".to_string(),
            options,
            rect,
        };
        self.menu = Some(menu);
        self.menu.as_ref().unwrap_or_else(|| { assert!(false, "menu just rendered"); unreachable!() })
    }

    pub fn move_to(&mut self, from: &str, to: &str, email: &str) {
        self.open_menu(from, email);
        let target_index = match to {
            "to" => 0,
            "cc" => 1,
            _ => 2,
        };
        assert!(
            !self.menu.as_ref().unwrap_or_else(|| { assert!(false, "menu"); unreachable!() }).options[target_index].disabled,
            "destination option enabled"
        );
        if from != to {
            self.chips.move_chip(from, to, email);
            self.selected_input = format!("compose-{to}");
        }
        self.menu = None;
        self.expanded_anchor = false;
    }

    pub fn hit_id(&self, x: f64, y: f64) -> String {
        if let Some(menu) = &self.menu {
            for (index, option) in menu.options.iter().enumerate() {
                if let Some(rect) = option.rect {
                    if rect.contains(x, y) {
                        return format!("option-{index}");
                    }
                }
            }
        }
        if self.subject.contains(x, y) {
            return "subject".to_string();
        }
        "none".to_string()
    }

    pub fn choose_option(&mut self, index: usize) {
        let Some(menu) = self.menu.clone() else {
            return;
        };
        let Some(option) = menu.options.get(index) else {
            return;
        };
        if option.disabled {
            return;
        }
        let source_field = self.context_field.clone();
        let source = self.context_email.clone();
        let target = option.field.clone();
        if source_field != target {
            self.chips.move_chip(&source_field, &target, &source);
            self.selected_input = format!("compose-{target}");
        }
        self.menu = None;
        self.expanded_anchor = false;
    }

    pub fn arrow_key(&mut self, key: &str) {
        let Some(menu) = &self.menu else {
            return;
        };
        let enabled: Vec<usize> = menu
            .options
            .iter()
            .enumerate()
            .filter(|(_, option)| !option.disabled)
            .map(|(index, _)| index)
            .collect();
        if enabled.is_empty() {
            return;
        }
        let current = self
            .focus
            .strip_prefix("option-")
            .and_then(|value| value.parse::<usize>().ok())
            .and_then(|value| enabled.iter().position(|index| *index == value))
            .unwrap_or(0);
        let next = match key {
            "ArrowDown" => (current + 1) % enabled.len(),
            "ArrowUp" => (current + enabled.len() - 1) % enabled.len(),
            "Home" => 0,
            "End" => enabled.len() - 1,
            _ => return,
        };
        self.focus = format!("option-{}", enabled[next]);
    }

    pub fn press_escape(&mut self) -> bool {
        if self.menu.is_none() {
            return false;
        }
        self.menu = None;
        self.expanded_anchor = false;
        self.focus = "move-button".to_string();
        self.escape_cancel_pending = true;
        true
    }

    pub fn dialog_cancel(&mut self) -> bool {
        if self.escape_cancel_pending {
            self.escape_cancel_pending = false;
            return true;
        }
        if self.menu.is_some() {
            self.menu = None;
            self.expanded_anchor = false;
            self.focus = "move-button".to_string();
            return true;
        }
        false
    }

    pub fn outside_press(&mut self) -> bool {
        if self.menu.is_some() {
            self.menu = None;
            self.expanded_anchor = false;
            return true;
        }
        false
    }

    pub fn payload(&self) -> BTreeMap<String, String> {
        self.chips.payload()
    }

    pub fn assert_payload_matches(&self, label: &str) {
        let data = self.payload();
        for field in ["to", "cc", "bcc"] {
            let visible = self.chips.visible_chips(field);
            assert_eq!(
                parse_addresses(data.get(field).map(String::as_str)),
                visible,
                "{label}: the {field} payload equals the visible chips"
            );
            assert_eq!(
                parse_addresses(Some(&self.chips.value_for(field))),
                visible,
                "{label}: valueFor({field}) equals the visible chips"
            );
        }
    }
}
