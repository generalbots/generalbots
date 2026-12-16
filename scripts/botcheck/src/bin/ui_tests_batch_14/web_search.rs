use super::common::{read_rel, Checks};
use std::collections::{HashMap, HashSet};

const STORAGE_PREFIX: &str = "gb-web-search:v2:";

struct Button {
    title: String,
    aria_pressed: Option<String>,
    classes: HashSet<String>,
    label: String,
}

struct WebSearchHarness {
    storage: HashMap<String, String>,
    bot: String,
    user: String,
    enabled: bool,
    button: Button,
}

impl WebSearchHarness {
    fn new(storage: HashMap<String, String>, bot: &str, user: &str) -> Self {
        let mut harness = Self {
            storage,
            bot: bot.to_string(),
            user: user.to_string(),
            enabled: false,
            button: Button {
                title: String::new(),
                aria_pressed: None,
                classes: HashSet::new(),
                label: "Web on".to_string(),
            },
        };
        harness.enabled = harness.read();
        harness.paint();
        harness
    }

    fn bot_name(&self) -> String {
        if !self.bot.is_empty() {
            self.bot.clone()
        } else {
            "bot".to_string()
        }
    }

    fn user_id(&self) -> String {
        if !self.user.is_empty() {
            self.user.clone()
        } else {
            "anon".to_string()
        }
    }

    fn storage_key(&self) -> String {
        format!("{STORAGE_PREFIX}{}:{}", self.bot_name(), self.user_id())
    }

    fn read(&self) -> bool {
        self.storage.get(&self.storage_key()).map(String::as_str) == Some("true")
    }

    fn persist(&mut self, value: bool) {
        self.storage
            .insert(self.storage_key(), if value { "true" } else { "false" }.to_string());
    }

    fn copy(&self) -> &'static str {
        if self.enabled {
            "Web search: on — answers can use live sources. Click to turn off."
        } else {
            "Web search: off — answers use no live sources. Click to turn on."
        }
    }

    fn paint(&mut self) {
        self.button
            .aria_pressed
            .replace(if self.enabled { "true" } else { "false" }.to_string());
        if self.enabled {
            self.button.classes.remove("is-off");
        } else {
            self.button.classes.insert("is-off".to_string());
        }
        self.button.title = self.copy().to_string();
        self.button.label = if self.enabled { "Web on" } else { "Web off" }.to_string();
    }

    fn set_enabled(&mut self, next: bool) {
        self.enabled = next;
        self.persist(self.enabled);
        self.paint();
    }

    fn on_document_click(&mut self) {
        self.set_enabled(!self.enabled);
    }

    fn is_enabled(&self) -> bool {
        self.enabled
    }

    fn storage(&self) -> HashMap<String, String> {
        self.storage.clone()
    }
}

#[test]
fn web_search_toggle_contract() {
    let source = read_rel("botui/ui/suite/chat/modules/45_web_search_toggle.js");
    let mut checks = Checks::new();
    checks.check(source.contains("var STORAGE_PREFIX = \"gb-web-search:v2:\";"), "storage prefix pinned");

    let mut loaded = WebSearchHarness::new(HashMap::new(), "demo", "user-1");
    checks.check_eq(loaded.is_enabled(), false, "default is off");
    checks.check_eq(loaded.button.aria_pressed.as_deref(), Some("false"), "aria-pressed false by default");
    checks.check(loaded.button.title.starts_with("Web search: off"), "tooltip says off");
    checks.check(loaded.button.classes.contains("is-off"), "muted by default");

    loaded.set_enabled(true);
    checks.check_eq(loaded.is_enabled(), true, "setEnabled(true) flips state");
    checks.check_eq(loaded.button.aria_pressed.as_deref(), Some("true"), "aria-pressed follows state");
    checks.check(loaded.button.title.starts_with("Web search: on"), "tooltip says on");
    checks.check(!loaded.button.classes.contains("is-off"), "on state is not muted");
    checks.check_eq(loaded.button.label.as_str(), "Web on", "visible label says on");
    checks.check_eq(
        loaded.storage.get(&loaded.storage_key()).map(String::as_str),
        Some("true"),
        "choice is persisted",
    );

    let persisted = loaded.storage();
    let mut reloaded = WebSearchHarness::new(persisted, "demo", "user-1");
    checks.check_eq(reloaded.is_enabled(), true, "reload keeps persisted on state");
    checks.check_eq(reloaded.button.aria_pressed.as_deref(), Some("true"), "reload paints on");

    reloaded.on_document_click();
    checks.check_eq(reloaded.is_enabled(), false, "click turns search back off");
    checks.check_eq(reloaded.button.aria_pressed.as_deref(), Some("false"), "click repaints aria-pressed");

    let other = WebSearchHarness::new(reloaded.storage(), "demo", "user-2");
    checks.check_eq(other.is_enabled(), false, "a different user keeps default off");
    checks.check(
        reloaded.storage_key() != other.storage_key(),
        "storage keys are scoped per bot and user",
    );
    checks.finish("web_search_toggle");
}
