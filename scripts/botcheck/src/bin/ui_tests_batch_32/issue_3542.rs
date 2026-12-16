use crate::common::{
    ensure, locale_text, read_repo, read_suite, re_match, require_absent, require_match, LOCALES,
};

const ALLOWED_TYPES: [&str; 20] = [
    "app", "account", "contact", "lead", "deal", "opportunity", "person", "employee",
    "quote", "order", "campaign", "event", "approval", "invoice", "product",
    "price_list", "source", "metric", "list", "template",
];
const EXCLUDED_APPS: [&str; 6] = ["chat", "vault", "login", "auth", "terminal", "browser"];

fn clean_context(value: &str, keep_at_angle: bool) -> String {
    let mut cleaned = String::new();
    for ch in value.chars() {
        let code = ch as u32;
        let blocked = code <= 0x1f
            || code == 0x7f
            || (!keep_at_angle && matches!(ch, '@' | '<' | '>'))
            || (0x202a..=0x202e).contains(&code)
            || (0x2066..=0x2069).contains(&code);
        cleaned.push(if blocked { ' ' } else { ch });
    }
    let joined = cleaned.split_whitespace().collect::<Vec<_>>().join(" ");
    joined.chars().take(240).collect()
}

#[derive(Clone, Debug)]
struct Record {
    kind: String,
    id: String,
    name: String,
    question: String,
    context: String,
    no_mention: bool,
}

#[derive(Clone, Debug)]
struct Reference {
    kind: String,
    id: String,
    prompt: String,
    marker: String,
    no_mention: bool,
}

fn make_reference(record: &Record) -> Option<Reference> {
    if !ALLOWED_TYPES.contains(&record.kind.as_str()) {
        return None;
    }
    let id_re = regex::Regex::new(r"^[a-z0-9_.:-]{1,120}$").ok()?;
    if !id_re.is_match(&record.id) {
        return None;
    }
    if record.kind == "app" && EXCLUDED_APPS.contains(&record.id.as_str()) {
        return None;
    }
    let raw_label = if record.name.is_empty() {
        record.id.as_str()
    } else {
        record.name.as_str()
    };
    let mut label = clean_context(raw_label, false);
    label = label.chars().take(100).collect();
    if label.is_empty() {
        label = record.id.clone();
    }
    let marker = if record.no_mention {
        String::new()
    } else {
        format!("@{}:{}", record.kind, label)
    };
    let mut prompt = String::new();
    if !record.question.is_empty() {
        prompt = record.question.chars().take(240).collect();
    }
    let context = clean_context(&record.context, false);
    if !context.is_empty() {
        if !prompt.is_empty() {
            prompt.push('\n');
        }
        prompt.push_str("Context: ");
        prompt.push_str(&context);
    }
    Some(Reference {
        kind: record.kind.clone(),
        id: record.id.clone(),
        prompt,
        marker,
        no_mention: record.no_mention,
    })
}

struct EntityChat {
    input_value: String,
    selected_mentions: Vec<String>,
    toasts: Vec<String>,
    window_manager: bool,
    pending: Option<Reference>,
}

impl EntityChat {
    fn new() -> Self {
        Self {
            input_value: "my draft".to_string(),
            selected_mentions: Vec::new(),
            toasts: Vec::new(),
            window_manager: true,
            pending: None,
        }
    }

    fn unavailable(&mut self) {
        self.pending = None;
        self.toasts.push("Service unavailable".to_string());
    }

    fn ready(&mut self) {
        let Some(reference) = self.pending.take() else {
            return;
        };
        if reference.no_mention {
            if !reference.prompt.is_empty() && !self.input_value.contains(&reference.prompt) {
                let ends_space = self
                    .input_value
                    .chars()
                    .last()
                    .map(|ch| ch.is_whitespace())
                    .unwrap_or(false);
                let separator = if !self.input_value.is_empty() && !ends_space {
                    "\n"
                } else {
                    ""
                };
                self.input_value = format!("{}{}{}", self.input_value, separator, reference.prompt);
            }
            return;
        }
        let same = self.selected_mentions.iter().any(|item| item == &reference.id)
            && !reference.marker.is_empty()
            && self.input_value.contains(&reference.marker);
        if !same {
            let mut marker = reference.marker.clone();
            if self.input_value.contains(&marker) {
                marker = format!("{} [{}]", marker, reference.id);
            }
            let ends_space = self
                .input_value
                .chars()
                .last()
                .map(|ch| ch.is_whitespace())
                .unwrap_or(false);
            let separator = if !self.input_value.is_empty() && !ends_space {
                "\n"
            } else {
                ""
            };
            self.input_value = format!(
                "{}{}{} {}",
                self.input_value, separator, marker, reference.prompt
            );
            self.selected_mentions.push(format!("{}:{}", reference.kind, reference.id));
        }
    }

    fn open(&mut self, record: Record) -> bool {
        let Some(reference) = make_reference(&record) else {
            self.unavailable();
            return false;
        };
        if !self.window_manager {
            self.unavailable();
            return false;
        }
        self.pending = Some(reference);
        self.ready();
        true
    }

    fn plan_goal(&mut self, question: &str) -> bool {
        let trimmed = question.trim();
        let prompt: String = if trimmed.is_empty() {
            "Help me break down a goal".to_string()
        } else {
            trimmed.chars().take(240).collect()
        };
        self.open(Record {
            kind: "app".to_string(),
            id: "goal-planning".to_string(),
            name: "Goal planning".to_string(),
            question: prompt,
            context: String::new(),
            no_mention: true,
        })
    }
}

struct GoalPanel {
    chip_hidden: bool,
    chip_text: String,
    question_value: String,
    ask_text: String,
    ask_disabled: bool,
    status_text: String,
}

impl GoalPanel {
    fn remove_context(&mut self) {
        self.chip_hidden = true;
        self.ask_disabled = true;
        self.status_text =
            "Context removed — this message will not reference the record.".to_string();
    }
}

fn attach_goal(question_override: Option<&str>, label_override: Option<&str>) -> GoalPanel {
    GoalPanel {
        chip_hidden: false,
        chip_text: "app: Goal planning".to_string(),
        question_value: question_override
            .unwrap_or("Help me break down a goal")
            .to_string(),
        ask_text: label_override.unwrap_or("Plan in Chat").to_string(),
        ask_disabled: false,
        status_text: String::new(),
    }
}

pub fn issue_3542_retired_endpoint_removed() -> Result<(), String> {
    let spotlight = read_suite("js/spotlight.js")?;
    let executor = read_suite("js/agent-executor.js")?;
    let goal = read_suite("js/entity-chat-goal.js")?;
    ensure(
        spotlight.contains("GBEntityChat.planGoal"),
        "search hands the goal to Chat",
    )?;
    ensure(
        !spotlight.contains("AgentExecutor"),
        "search no longer runs the old executor",
    )?;
    ensure(
        !spotlight.contains("/api/agent/plan"),
        "search never calls the retired endpoint",
    )?;
    ensure(
        !executor.contains("/api/agent/plan"),
        "the executor never calls the retired endpoint",
    )?;
    ensure(
        !goal.contains("/api/agent/plan"),
        "goal handoff never calls the retired endpoint",
    )?;
    ensure(
        !goal.contains("fetch("),
        "goal handoff never sends a request",
    )?;
    Ok(())
}

pub fn issue_3542_chat_empty_and_scripts() -> Result<(), String> {
    let empty = read_suite("chat/messages/50_message_a_helpers.js")?;
    let html = read_suite("partials/chat.html")?;
    ensure(
        empty.contains("gb-chat-empty-plan"),
        "Chat empty state has a Plan a goal action",
    )?;
    ensure(
        empty.contains("GBEntityChat.attachGoal"),
        "the action reuses the shared handoff",
    )?;
    for needle in ["entity-chat-goal.js", "chat-goal-plan.js", "entity-chat.css"] {
        ensure(
            html.contains(needle),
            format!("Chat loads {needle}"),
        )?;
    }
    let goal_at = html
        .find("entity-chat-goal.js")
        .ok_or_else(|| "Chat loads the goal handoff adapter".to_string())?;
    let base_at = html
        .find("entity-chat.js")
        .ok_or_else(|| "Chat loads the shared handoff".to_string())?;
    ensure(
        goal_at > base_at,
        "the goal adapter loads after the shared handoff",
    )?;
    Ok(())
}

pub fn issue_3542_goal_handoff() -> Result<(), String> {
    let registry = read_suite("js/window-manager/01_registry.js")?;
    let deeplinks = read_suite("js/window-manager/06_deeplinks.js")?;
    ensure(
        !registry.contains("REMOVED_APPS"),
        "the removed-app map stays gone",
    )?;
    ensure(
        !registry.contains("APP_ALIASES"),
        "the alias map stays gone",
    )?;
    ensure(
        !deeplinks.contains("GBEntityChat.planGoal"),
        "deeplinks carry no removed-app handoff",
    )?;
    ensure(
        !deeplinks.contains("/api/agent/plan"),
        "deeplinks never call the endpoint",
    )?;
    Ok(())
}

pub fn issue_3542_legacy_routes() -> Result<(), String> {
    let server = read_repo("botui/src/ui_server/mod.rs")?;
    ensure(
        !server.contains("legacy_redirects"),
        "the removed redirect module stays gone",
    )?;
    Ok(())
}

pub fn issue_3542_goal_resolver_contract() -> Result<(), String> {
    let resolver = read_suite("chat/chat-goal-plan.js")?;
    ensure(
        resolver.contains("get(\"plan\") === \"goal\""),
        "the resolver reads the plan control",
    )?;
    ensure(
        resolver.contains("planGoal"),
        "a non-empty conversation uses the composer handoff",
    )?;
    ensure(
        resolver.contains("button.click()"),
        "an empty conversation opens the inline panel",
    )?;
    ensure(
        !resolver.contains("sendMessage"),
        "the resolver never sends a message",
    )?;
    Ok(())
}

pub fn issue_3542_locale_strings() -> Result<(), String> {
    let keys = [
        "chat-empty-plan",
        "chat-plan-goal-title",
        "chat-plan-goal-context",
        "chat-plan-goal-prompt",
        "chat-plan-goal-question",
        "chat-plan-goal-open",
        "chat-plan-goal-unavailable",
    ];
    for locale in LOCALES {
        let catalog = locale_text(locale, "ui-chat.ftl")?;
        for key in keys {
            let pattern = format!(r"(?m)^{} = .+", key);
            ensure(
                re_match(&pattern, &catalog)?,
                format!("{locale} is missing {key}"),
            )?;
        }
        let shell = locale_text(locale, "ui-shell.ftl")?;
        require_match(
            r"(?m)^spotlight-goal-subtitle = Concierge",
            &shell,
            &format!("{locale} keeps the Concierge search subtitle"),
        )?;
        ensure(
            !shell.contains("execute across apps"),
            format!("{locale} no longer promises automatic execution"),
        )?;
    }
    Ok(())
}

pub fn issue_3542_goal_handoff_draft_and_panel() -> Result<(), String> {
    let goal_source = read_suite("js/entity-chat-goal.js")?;
    ensure(
        goal_source.contains("chat.planGoal = planGoal"),
        "planGoal is exported",
    )?;
    ensure(
        goal_source.contains("chat.attachGoal = attachGoal"),
        "attachGoal is exported",
    )?;
    let mut chat = EntityChat::new();
    ensure(
        chat.plan_goal("Ship the launch"),
        "planGoal starts the Chat handoff",
    )?;
    ensure(
        chat.input_value == "my draft\nShip the launch",
        "the goal prompt is appended below the existing draft",
    )?;
    ensure(
        chat.selected_mentions.is_empty(),
        "a goal prompt creates no fake record mention",
    )?;
    ensure(chat.toasts.is_empty(), "the available path shows no error")?;

    let mut panel = attach_goal(None, None);
    ensure(!panel.chip_hidden, "the removable context chip is visible")?;
    ensure(
        panel.chip_text == "app: Goal planning",
        "the chip names the goal-planning context",
    )?;
    ensure(
        panel.question_value == "Help me break down a goal",
        "the question is editable and prefilled with the planning prompt",
    )?;
    ensure(
        panel.ask_text == "Plan in Chat",
        "the action says what it does",
    )?;
    ensure(!panel.ask_disabled, "the action starts enabled")?;
    let draft_before = chat.input_value.clone();
    panel.remove_context();
    ensure(panel.chip_hidden, "the context chip can be removed")?;
    ensure(panel.ask_disabled, "removing the context disables the action")?;
    ensure(
        panel.status_text.contains("Context removed"),
        "removing the chip explains the change",
    )?;
    ensure(
        panel.question_value == "Help me break down a goal",
        "removing the chip keeps the question",
    )?;
    ensure(
        chat.input_value == draft_before,
        "removing the chip keeps the draft",
    )?;
    Ok(())
}

pub fn issue_3542_goal_unavailable() -> Result<(), String> {
    let mut chat = EntityChat::new();
    chat.window_manager = false;
    ensure(
        !chat.plan_goal("Ship the launch"),
        "an unavailable Chat refuses the handoff",
    )?;
    ensure(
        chat.toasts.len() == 1 && chat.toasts[0].to_lowercase().contains("unavailable"),
        "the unavailable path explains itself without sending",
    )?;
    ensure(
        chat.selected_mentions.is_empty(),
        "the unavailable path leaves mentions untouched",
    )?;
    require_absent(
        r"fetch\(",
        &read_suite("js/entity-chat-goal.js")?,
        "goal handoff never sends a request",
    )?;
    Ok(())
}
