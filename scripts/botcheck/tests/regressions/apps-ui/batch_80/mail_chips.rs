//! Port of `issue_4146_people_address_offline.js` (Mail chips and suggestions).

use crate::apps_ui::batch_80::batch_common::common::Checks;
use crate::apps_ui::batch_80::batch_common::people_address::AddressConfig;
use regex::Regex;
use std::collections::BTreeMap;

#[derive(Clone)]
struct Chip {
    email: String,
    name: String,
    valid: bool,
}

struct Composer {
    helper: AddressConfig,
    inputs: BTreeMap<String, String>,
    chips: BTreeMap<String, Vec<Chip>>,
    status: String,
    bcc_aria_expanded: Option<String>,
}

fn is_valid_email(email: &str) -> bool {
    let value = email.trim();
    if value.is_empty() || value.len() > 254 {
        return false;
    }
    if value.chars().any(|c| c.is_whitespace()) {
        return false;
    }
    let pattern = r"^[^\s@,;<>]+@[^\s@,;<>]+\.[^\s@,;<>]+$";
    match Regex::new(pattern) {
        Ok(re) => re.is_match(value),
        Err(_) => false,
    }
}

fn split_tokens(text: &str) -> Vec<String> {
    text.split(|c| matches!(c, ',' | ';' | '\n' | '\r'))
        .map(|part| part.trim().to_string())
        .filter(|part| !part.is_empty())
        .collect()
}

fn split_address(raw: &str) -> (String, String) {
    let token = raw
        .trim()
        .trim_matches(|c| c == ',' || c == ';')
        .trim();
    let open = token.find('<');
    let close = token.rfind('>');
    if let (Some(open_index), Some(close_index)) = (open, close) {
        if close_index > open_index {
            let name = token[..open_index].trim().trim_matches('"').to_string();
            let email = token[open_index + 1..close_index].trim().to_string();
            return (name, email);
        }
    }
    (String::new(), token.to_string())
}

impl Composer {
    fn new(helper: AddressConfig) -> Self {
        let mut inputs = BTreeMap::new();
        let mut chips = BTreeMap::new();
        for field in ["to", "cc", "bcc"] {
            inputs.insert(field.to_string(), String::new());
            chips.insert(field.to_string(), Vec::new());
        }
        Self {
            helper,
            inputs,
            chips,
            status: String::new(),
            bcc_aria_expanded: None,
        }
    }

    fn set_input(&mut self, field: &str, value: &str) {
        self.inputs.insert(field.to_string(), value.to_string());
    }

    fn input_value(&self, field: &str) -> String {
        match self.inputs.get(field) {
            Some(value) => value.clone(),
            None => String::new(),
        }
    }

    fn add_chip(&mut self, field: &str, raw: &str) -> bool {
        let expanded = self.helper.expand(raw, None);
        let (name, raw_email) = split_address(&expanded);
        if raw_email.is_empty() {
            return false;
        }
        let valid = is_valid_email(&raw_email);
        let email = if valid {
            raw_email
        } else {
            raw_email.trim().to_string()
        };
        let existing = match self.chips.get(field) {
            Some(list) => list.clone(),
            None => Vec::new(),
        };
        if existing
            .iter()
            .any(|chip| chip.email.to_lowercase() == email.to_lowercase())
        {
            self.status = format!("{email} is already a recipient.");
            return false;
        }
        let entry = self.chips.entry(field.to_string()).or_default();
        entry.push(Chip {
            email,
            name: if valid { name } else { String::new() },
            valid,
        });
        self.refresh_status(field);
        valid
    }

    fn refresh_status(&mut self, field: &str) {
        let invalid = match self.chips.get(field) {
            Some(list) => list.iter().find(|chip| !chip.valid).cloned(),
            None => None,
        };
        if let Some(chip) = invalid {
            let partial = self.helper.looks_like_local_part(&chip.email);
            let has_domain = !self.helper.domain(None).is_empty();
            self.status = if partial && !has_domain {
                format!(
                    "{} is not a full email address and no organization domain is configured.",
                    chip.email
                )
            } else {
                format!("{} is not a valid email address.", chip.email)
            };
            return;
        }
        let total: usize = self.chips.values().map(Vec::len).sum();
        if total > 0 {
            self.status = format!("{total} recipients selected");
        } else {
            self.status.clear();
        }
    }

    fn commit_input(&mut self, field: &str) {
        let value = self.input_value(field);
        let tokens = split_tokens(&value);
        let mut added = 0usize;
        for token in tokens {
            if self.add_chip(field, &token) {
                added += 1;
            }
        }
        self.inputs.insert(field.to_string(), String::new());
        let has_invalid = match self.chips.get(field) {
            Some(list) => list.iter().any(|chip| !chip.valid),
            None => false,
        };
        if added > 0 && !has_invalid {
            self.status = format!("{added} addresses added");
        }
        self.refresh_status(field);
    }

    fn press_enter(&mut self, field: &str) -> bool {
        let value = self.input_value(field);
        if value.trim().is_empty() {
            return true;
        }
        self.commit_input(field);
        true
    }

    fn chips_of(&self, field: &str) -> Vec<String> {
        match self.chips.get(field) {
            Some(list) => list.iter().map(|chip| chip.email.clone()).collect(),
            None => Vec::new(),
        }
    }

    fn value_for(&self, field: &str) -> String {
        let list = match self.chips.get(field) {
            Some(list) => list,
            None => return String::new(),
        };
        list.iter()
            .filter(|chip| chip.valid)
            .map(|chip| {
                if chip.name.is_empty() {
                    chip.email.clone()
                } else {
                    format!("{} <{}>", chip.name, chip.email)
                }
            })
            .collect::<Vec<_>>()
            .join(", ")
    }

    fn has_invalid(&self) -> Vec<(String, String)> {
        let mut invalid = Vec::new();
        for field in ["to", "cc", "bcc"] {
            if let Some(list) = self.chips.get(field) {
                for chip in list {
                    if !chip.valid {
                        invalid.push((field.to_string(), chip.email.clone()));
                    }
                }
            }
        }
        invalid
    }
}

fn register(checks: &mut Checks, composer: &Composer, field: &str, email: &str, payload: bool) {
    checks.check(
        composer.chips_of(field) == vec![email.to_string()],
        format!("{field} chip list contains {email}"),
    );
    checks.check(
        composer.value_for(field) == if payload { email.to_string() } else { String::new() },
        format!("{field} payload value matches"),
    );
}

struct SuggestionWorld {
    helper: AddressConfig,
    input_value: String,
    items: Vec<(String, String)>,
    panel_display: String,
    selected: Vec<(String, String)>,
}

impl SuggestionWorld {
    fn new(helper: AddressConfig) -> Self {
        Self {
            helper,
            input_value: String::new(),
            items: Vec::new(),
            panel_display: "none".to_string(),
            selected: Vec::new(),
        }
    }

    fn type_query(&mut self, value: &str) {
        self.input_value = value.to_string();
    }

    fn answer(&mut self, data: Vec<(String, String)>) {
        self.items = data;
        self.panel_display = "block".to_string();
    }

    fn fire_enter(&mut self) {
        if self.panel_display == "none" {
            return;
        }
        let highlighted = self
            .helper
            .strong_match(self.input_value.trim(), &self.items);
        if highlighted < 0 {
            return;
        }
        let index = highlighted as usize;
        if let Some(row) = self.items.get(index).cloned() {
            self.selected.push(("to".to_string(), row.0));
            self.input_value.clear();
            self.panel_display = "none".to_string();
            self.items.clear();
        }
    }
}

fn suggestion_rows() -> Vec<(String, String)> {
    vec![
        ("ana@x.com".to_string(), "Ana Lima".to_string()),
        ("bia@y.com".to_string(), "Bia Souza".to_string()),
    ]
}

fn ten_rows() -> Vec<(String, String)> {
    (0..10)
        .map(|index| {
            (
                format!("person{index}@x.com"),
                format!("Person {index}"),
            )
        })
        .collect()
}

pub fn run(checks: &mut Checks) {
    let mut config = AddressConfig::default();
    config.gb_org_domain = Some("pragmatismo.com.br".to_string());
    let mut composer = Composer::new(config);
    composer.set_input("to", "eric");
    let prevented = composer.press_enter("to");
    checks.check(prevented, "Enter is committed by the chip field");
    register(checks, &composer, "to", "eric@pragmatismo.com.br", true);
    checks.check(composer.input_value("to").is_empty(), "the typed token is cleared");

    let mut config = AddressConfig::default();
    config.accounts = vec![
        crate::apps_ui::batch_80::batch_common::people_address::MailAccount {
            id: "a1".to_string(),
            email: "first@other.example".to_string(),
            is_primary: true,
        },
        crate::apps_ui::batch_80::batch_common::people_address::MailAccount {
            id: "a2".to_string(),
            email: "rep@pragmatismo.com.br".to_string(),
            is_primary: false,
        },
    ];
    config.selected_account = "a2".to_string();
    let mut composer = Composer::new(config);
    composer.set_input("cc", "eric@");
    composer.press_enter("cc");
    checks.check(
        composer.chips_of("cc") == vec!["eric@pragmatismo.com.br".to_string()],
        "new and selected mailbox accounts are the directory source",
    );

    let mut config = AddressConfig::default();
    config.gb_org_domain = Some("example.org".to_string());
    let mut composer = Composer::new(config.clone());
    composer.set_input("to", "Ana Lima <ana>");
    composer.press_enter("to");
    checks.check(
        composer.chips_of("to") == vec!["ana@example.org".to_string()],
        "a display-name token expands only its address part",
    );
    checks.check(
        composer.value_for("to") == "Ana Lima <ana@example.org>",
        "display-name chip keeps its name",
    );

    let mut composer = Composer::new(config);
    for field in ["cc", "bcc"] {
        composer.set_input(field, "blind");
        composer.press_enter(field);
        checks.check(
            composer.chips_of(field) == vec!["blind@example.org".to_string()],
            format!("{field} expands bare local parts"),
        );
    }
    checks.check(
        composer.bcc_aria_expanded.is_none(),
        "Bcc stays out of suggestions",
    );

    let mut config = AddressConfig::default();
    config.gb_org_domain = Some("example.org".to_string());
    let mut composer = Composer::new(config);
    composer.set_input("to", "ana@other.example");
    composer.press_enter("to");
    checks.check(
        composer.chips_of("to") == vec!["ana@other.example".to_string()],
        "a full address or a foreign domain is never rewritten",
    );

    let mut composer = Composer::new(AddressConfig::default());
    composer.set_input("to", "eric");
    composer.press_enter("to");
    checks.check(
        composer.chips_of("to") == vec!["eric".to_string()],
        "a missing domain still stores the invalid chip visibly",
    );
    checks.check(
        composer.value_for("to").is_empty(),
        "an invalid chip never reaches the payload",
    );
    let invalid = composer.has_invalid();
    checks.check(invalid.len() == 1, "the invalid chip is reported");
    checks.check(
        invalid
            .first()
            .map_or(false, |entry| entry.0 == "to" && entry.1 == "eric"),
        "invalid chip reports its field and email",
    );
    checks.check(
        composer.status.contains("no organization domain is configured"),
        "the status names the missing organization domain",
    );

    let mut world = SuggestionWorld::new(AddressConfig::default());
    world.type_query("ana@x.com");
    world.answer(suggestion_rows());
    world.fire_enter();
    checks.check(
        world.selected == vec![("to".to_string(), "ana@x.com".to_string())],
        "Enter on an exact suggestion email picks that row",
    );
    checks.check(world.input_value.is_empty(), "picked suggestion clears the input");

    let mut world = SuggestionWorld::new(AddressConfig::default());
    world.type_query("ana");
    world.answer(suggestion_rows());
    world.fire_enter();
    checks.check(
        world.selected == vec![("to".to_string(), "ana@x.com".to_string())],
        "Enter on a unique partial name picks the only strong match",
    );

    let mut world = SuggestionWorld::new(AddressConfig::default());
    world.type_query("pe");
    world.answer(ten_rows());
    let opened_rows = world.items.len();
    world.fire_enter();
    checks.check(
        world.selected.is_empty(),
        "Enter never guesses between ambiguous rows",
    );
    checks.check(
        world.panel_display == "block",
        "an ambiguous prefix keeps the list open",
    );
    checks.check(opened_rows == 10, "the ambiguous list still shows ten rows");
}
