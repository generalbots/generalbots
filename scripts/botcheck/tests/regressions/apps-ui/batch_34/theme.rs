use crate::apps_ui::batch_34::folder_root::support::require;
use serde_json::Value;
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

const THEMES: [(&str, &str); 32] = [
    ("default", "Default"), ("mindfulness", "Mindfulness"), ("aurora", "Aurora"),
    ("mica", "Mica"), ("sonoma", "Sonoma"), ("nord", "Nord"), ("carbon", "Carbon"),
    ("high-contrast", "High contrast"), ("paper", "Paper"), ("light", "Light"),
    ("minimal-organico", "Minimal Organic"), ("glass-premium", "Glass Premium"),
    ("dark-glass", "Dark+Glass"), ("neon-futurista", "Neon Futurist"), ("orange", "Orange"),
    ("cyberpunk", "Cyberpunk"), ("retrowave", "Retrowave"), ("vapordream", "Vapor Dream"),
    ("y2kglow", "Y2K"), ("3dbevel", "3D Bevel"), ("arcadeflash", "Arcade"),
    ("discofever", "Disco"), ("grungeera", "Grunge"), ("jazzage", "Jazz"),
    ("mellowgold", "Mellow"), ("midcenturymod", "Mid Century"),
    ("polaroidmemories", "Polaroid"), ("saturdaycartoons", "Cartoons"),
    ("seasidepostcard", "Seaside"), ("typewriter", "Typewriter"), ("xeroxui", "Xerox"),
    ("xtreegold", "XTree"),
];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ThemeChoice {
    pub scheme: String,
    pub accent: String,
    pub custom: Option<String>,
}

#[derive(Clone, Debug)]
pub enum ChoiceInput {
    Name(String),
    Choice(ThemeChoice),
}

pub fn named(name: &str) -> ChoiceInput {
    ChoiceInput::Name(name.to_string())
}

pub fn object(scheme: &str, accent: &str) -> ChoiceInput {
    ChoiceInput::Choice(ThemeChoice {
        scheme: scheme.to_string(),
        accent: accent.to_string(),
        custom: None,
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Op {
    Pending,
    Null,
    True,
    False,
}

impl Op {
    fn from_option(ok: Option<bool>) -> Self {
        match ok {
            None => Op::Null,
            Some(true) => Op::True,
            Some(false) => Op::False,
        }
    }
}

pub struct Pending {
    cell: Rc<RefCell<Op>>,
}

impl Pending {
    fn new() -> Self {
        Self { cell: Rc::new(RefCell::new(Op::Pending)) }
    }
    pub fn get(&self) -> Op {
        *self.cell.borrow()
    }
}

fn store_op(cell: &Rc<RefCell<Op>>, ok: Option<bool>) {
    *cell.borrow_mut() = Op::from_option(ok);
}

#[derive(Clone, Debug)]
pub struct Toast {
    pub title: String,
    pub body: String,
    pub kind: String,
    retry_input: ChoiceInput,
}

struct Resolved {
    choice: ThemeChoice,
    resolved_scheme: String,
}

struct Link {
    id: String,
    theme_id: Option<String>,
    media: String,
    href: String,
    alive: bool,
}

struct PendingSheet {
    link_id: usize,
    old_link: Option<usize>,
    done: Box<dyn FnOnce(&mut ThemeRun, Option<bool>)>,
}

pub struct ThemeRun {
    links: Vec<Link>,
    live_links: Vec<usize>,
    pending_sheet: Option<PendingSheet>,
    storage: BTreeMap<String, String>,
    writes: usize,
    document_writes: usize,
    boot_document_writes: usize,
    attrs: BTreeMap<String, String>,
    color_scheme: String,
    active: Resolved,
    saved: ThemeChoice,
    draft: Option<ThemeChoice>,
    draft_id: Option<u64>,
    next_draft_id: u64,
    revision: u64,
    events: Vec<String>,
    changes: Vec<String>,
    toasts: Vec<Toast>,
    translations: Vec<String>,
    errors: Vec<String>,
}

fn valid_custom(value: Option<&str>) -> Option<String> {
    let text = value?;
    if text.len() == 7 && text.starts_with('#') && text[1..].chars().all(|ch| ch.is_ascii_hexdigit()) {
        Some(text.to_ascii_uppercase())
    } else {
        None
    }
}

fn normalize(input: ChoiceInput) -> ThemeChoice {
    let choice = match input {
        ChoiceInput::Name(raw) => {
            let mut id = raw.trim().to_ascii_lowercase();
            if id.starts_with('{') {
                id = serde_json::from_str::<Value>(&id)
                    .ok()
                    .and_then(|value| value.get("theme_base").and_then(|v| v.as_str()).map(|s| s.to_ascii_lowercase()))
                    .unwrap_or_default();
            }
            if id == "dark" {
                Some(ThemeChoice { scheme: "dark".into(), accent: "carbon".into(), custom: None })
            } else if id == "system" {
                Some(ThemeChoice { scheme: "system".into(), accent: "default".into(), custom: None })
            } else if THEMES.iter().any(|entry| entry.0 == id.as_str()) {
                Some(ThemeChoice { scheme: "light".into(), accent: id, custom: None })
            } else {
                None
            }
        }
        ChoiceInput::Choice(choice) => Some(choice),
    };
    let custom = valid_custom(choice.as_ref().and_then(|c| c.custom.as_deref()));
    let is_custom = choice.as_ref().map(|c| c.accent == "custom").unwrap_or(false) && custom.is_some();
    let scheme = match choice.as_ref().map(|c| c.scheme.as_str()) {
        Some("light") | Some("dark") | Some("system") => choice.as_ref().map(|c| c.scheme.clone()).unwrap_or_else(|| "light".into()),
        _ => "light".into(),
    };
    let accent = match choice.as_ref().map(|c| c.accent.as_str()) {
        Some("custom") if is_custom => "custom".to_string(),
        Some(accent) if THEMES.iter().any(|entry| entry.0 == accent) => accent.to_string(),
        _ => "default".to_string(),
    };
    ThemeChoice { scheme, accent, custom: if is_custom { custom } else { None } }
}

fn same_choice(a: &ThemeChoice, b: &ThemeChoice) -> bool {
    a.scheme == b.scheme && a.accent == b.accent && a.custom == b.custom
}

fn resolve_choice(choice: ThemeChoice, os_dark: bool) -> Resolved {
    let normalized = normalize(ChoiceInput::Choice(choice));
    let resolved_scheme = if normalized.scheme == "system" {
        if os_dark { "dark".into() } else { "light".into() }
    } else {
        normalized.scheme.clone()
    };
    Resolved { choice: normalized, resolved_scheme }
}

fn has_sheet(accent: &str) -> bool {
    accent != "default" && THEMES.iter().any(|entry| entry.0 == accent)
}

fn theme_href(accent: &str) -> String {
    format!("/suite/public/themes/{accent}.css?v={}", if accent == "default" { "4" } else { "3" })
}

impl ThemeRun {
    pub fn boot(accent: &str) -> Self {
        let mut storage = BTreeMap::new();
        let raw = format!(r#"{{"version":1,"scheme":"dark","accent":"{accent}"}}"#);
        storage.insert("gb-appearance".to_string(), raw.clone());
        let saved = normalize(ChoiceInput::Name(format!(
            r#"{{"theme_base":"{accent}"}}"#
        )));
        let saved = if saved.accent == "default" && accent != "default" {
            normalize(ChoiceInput::Name(accent.to_string()))
        } else {
            saved
        };
        let saved = normalize(ChoiceInput::Choice(ThemeChoice {
            scheme: "dark".into(),
            accent: if accent == "default" { "default".into() } else { saved.accent },
            custom: None,
        }));
        let active = resolve_choice(saved.clone(), false);
        let mut run = Self {
            links: Vec::new(),
            live_links: Vec::new(),
            pending_sheet: None,
            storage,
            writes: 0,
            document_writes: 0,
            boot_document_writes: 0,
            attrs: BTreeMap::new(),
            color_scheme: String::new(),
            active,
            saved,
            draft: None,
            draft_id: None,
            next_draft_id: 0,
            revision: 0,
            events: Vec::new(),
            changes: Vec::new(),
            toasts: Vec::new(),
            translations: Vec::new(),
            errors: Vec::new(),
        };
        run.apply_attributes();
        if has_sheet(&run.active.choice.accent) {
            let accent = run.active.choice.accent.clone();
            let href = theme_href(&accent);
            let id = run.links.len();
            run.links.push(Link {
                id: "theme-css".into(),
                theme_id: Some(accent),
                media: String::new(),
                href,
                alive: true,
            });
            run.live_links.push(id);
            run.document_writes += 1;
        }
        run.boot_document_writes = run.document_writes;
        run
    }

    pub fn active_link(&self) -> Option<usize> {
        self.live_links.iter().copied().find(|&id| self.links[id].alive && self.links[id].id == "theme-css")
    }

    pub fn links(&self) -> Vec<usize> {
        self.live_links.clone()
    }

    pub fn writes(&self) -> usize {
        self.writes
    }

    pub fn document_writes(&self) -> usize {
        self.document_writes
    }

    pub fn events(&self) -> &[String] {
        &self.events
    }

    pub fn changes(&self) -> &[String] {
        &self.changes
    }

    pub fn toasts(&self) -> &[Toast] {
        &self.toasts
    }

    pub fn translations(&self) -> &[String] {
        &self.translations
    }

    pub fn current_theme(&self) -> String {
        self.active.choice.accent.clone()
    }

    pub fn current_scheme(&self) -> String {
        self.active.resolved_scheme.clone()
    }

    pub fn state_get(&self) -> ThemeChoice {
        self.draft.clone().unwrap_or_else(|| self.saved.clone())
    }

    pub fn saved_json(&self) -> Result<Value, String> {
        let raw = self.storage.get("gb-appearance").ok_or_else(|| "missing gb-appearance".to_string())?;
        serde_json::from_str(raw).map_err(|error| format!("saved theme JSON: {error}"))
    }

    pub fn link_media(&self, link: usize) -> Option<String> {
        self.links.get(link).map(|item| item.media.clone())
    }

    pub fn staged(&self, theme_id: &str) -> Result<usize, String> {
        self.live_links
            .iter()
            .copied()
            .find(|&id| self.links[id].alive && self.links[id].theme_id.as_deref() == Some(theme_id) && self.links[id].id != "theme-css")
            .ok_or_else(|| format!("{theme_id} has a staged sheet"))
    }

    pub fn visible(&self, theme_id: &str, scheme: &str) -> Result<(), String> {
        require(self.attrs.get("data-theme").map(|v| v.as_str()) == Some(theme_id), format!("data-theme {theme_id}"))?;
        require(self.attrs.get("data-color-scheme").map(|v| v.as_str()) == Some(scheme), format!("data-color-scheme {scheme}"))?;
        require(self.color_scheme == scheme, format!("colorScheme {scheme}"))?;
        require(self.current_theme() == theme_id, format!("current theme {theme_id}"))?;
        require(self.current_scheme() == scheme, format!("current scheme {scheme}"))?;
        Ok(())
    }

    pub fn still(&self) -> Result<(), String> {
        require(self.errors.is_empty(), format!("theme model invariants: {}", self.errors.join("; ")))?;
        require(self.document_writes == self.boot_document_writes, "switches never write the document again")?;
        require(!self.events.iter().any(|event| event == "gb-theme-changed"), "no legacy duplicate announcement")?;
        require(
            self.events.iter().all(|event| event == "gb:themechange" || event == "gb:appearance-saved"),
            "only canonical events leave the resolver",
        )?;
        let theme_changes = self.events.iter().filter(|event| *event == "gb:themechange").count();
        require(theme_changes == self.changes.len(), "every change announced once")?;
        Ok(())
    }

}

include!("theme_ops.rs");

