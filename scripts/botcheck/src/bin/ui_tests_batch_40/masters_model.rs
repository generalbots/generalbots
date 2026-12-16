use serde_json::{json, Value};
use std::collections::BTreeMap;

pub const TOKEN_KEYS: &[&str] = &[
    "color.dk1",
    "color.lt1",
    "color.dk2",
    "color.lt2",
    "color.accent1",
    "color.accent2",
    "color.accent3",
    "color.accent4",
    "color.accent5",
    "color.accent6",
    "font.major",
    "font.minor",
    "effect.style",
];

pub const ROLES: &[&str] = &[
    "title", "subtitle", "body", "picture", "chart", "table", "date", "footer", "number",
];

#[derive(Clone, Debug, PartialEq)]
pub struct Geometry {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

#[derive(Clone, Debug)]
pub struct Theme {
    pub id: String,
    pub name: String,
    pub follow_identity: bool,
    pub flat: BTreeMap<String, Value>,
}

#[derive(Clone, Debug)]
pub struct Layout {
    pub id: String,
    pub name: String,
    pub background: String,
    pub footer: String,
    pub number: bool,
    pub theme_overrides: BTreeMap<String, Value>,
    pub placeholders: BTreeMap<String, Geometry>,
}

#[derive(Clone, Debug, Default)]
pub struct Slide {
    pub theme_id: Option<String>,
    pub layout_id: Option<String>,
    pub overrides: BTreeMap<String, Value>,
}

#[derive(Clone, Debug)]
pub struct Brand {
    pub fonts: Vec<String>,
    pub palette: Vec<String>,
    pub logo_url: String,
    pub locked: bool,
    pub mode: String,
}

#[derive(Clone, Debug)]
pub struct MastersState {
    pub version: u32,
    pub default_theme_id: String,
    pub themes: BTreeMap<String, Theme>,
    pub layouts: Vec<Layout>,
    pub slides: BTreeMap<String, Slide>,
    pub brand: Brand,
}

#[derive(Clone, Debug)]
pub struct Resolved {
    pub value: Value,
    pub source: &'static str,
    pub explicit: bool,
}

fn geom(x: f64, y: f64, w: f64, h: f64) -> Geometry {
    Geometry { x, y, w, h }
}

pub fn default_flat() -> BTreeMap<String, Value> {
    let mut flat = BTreeMap::new();
    for key in TOKEN_KEYS {
        flat.insert((*key).to_string(), json!(""));
    }
    flat.insert("effect.style".to_string(), json!("flat"));
    flat
}

fn layout(id: &str, name: &str, placeholders: Vec<(&str, Geometry)>) -> Layout {
    let mut map = BTreeMap::new();
    for (role, geometry) in placeholders {
        map.insert(role.to_string(), geometry);
    }
    Layout {
        id: id.to_string(),
        name: name.to_string(),
        background: String::new(),
        footer: String::new(),
        number: false,
        theme_overrides: BTreeMap::new(),
        placeholders: map,
    }
}

pub fn fresh() -> MastersState {
    let mut themes = BTreeMap::new();
    themes.insert(
        "theme_default".to_string(),
        Theme {
            id: "theme_default".to_string(),
            name: "Corporate".to_string(),
            follow_identity: true,
            flat: default_flat(),
        },
    );
    MastersState {
        version: 1,
        default_theme_id: "theme_default".to_string(),
        themes,
        layouts: vec![
            layout(
                "layout_title",
                "Title slide",
                vec![
                    ("title", geom(80.0, 180.0, 800.0, 120.0)),
                    ("subtitle", geom(80.0, 310.0, 800.0, 60.0)),
                    ("footer", geom(80.0, 500.0, 400.0, 24.0)),
                    ("number", geom(860.0, 500.0, 40.0, 24.0)),
                ],
            ),
            layout(
                "layout_body",
                "Title and content",
                vec![
                    ("title", geom(60.0, 40.0, 840.0, 80.0)),
                    ("body", geom(60.0, 140.0, 840.0, 340.0)),
                    ("footer", geom(60.0, 500.0, 400.0, 24.0)),
                    ("number", geom(860.0, 500.0, 40.0, 24.0)),
                ],
            ),
            layout(
                "layout_section",
                "Section header",
                vec![
                    ("title", geom(100.0, 220.0, 760.0, 100.0)),
                    ("body", geom(100.0, 330.0, 760.0, 80.0)),
                    ("number", geom(860.0, 500.0, 40.0, 24.0)),
                ],
            ),
        ],
        slides: BTreeMap::new(),
        brand: Brand {
            fonts: vec![String::new(), String::new()],
            palette: vec![
                String::new(),
                String::new(),
                String::new(),
                String::new(),
            ],
            logo_url: String::new(),
            locked: false,
            mode: "warn".to_string(),
        },
    }
}

pub fn add_alt_theme(state: &mut MastersState, accent: &str) {
    let mut flat = default_flat();
    flat.insert("color.accent1".to_string(), json!(accent));
    state.themes.insert(
        "theme_alt".to_string(),
        Theme {
            id: "theme_alt".to_string(),
            name: "Alternative".to_string(),
            follow_identity: true,
            flat,
        },
    );
}

pub fn track(state: &mut MastersState, index: usize, theme: Option<&str>, layout_id: Option<&str>, overrides: Vec<(&str, Value)>) {
    let mut map = BTreeMap::new();
    for (key, value) in overrides {
        map.insert(key.to_string(), value);
    }
    state.slides.insert(
        index.to_string(),
        Slide {
            theme_id: theme.map(|v| v.to_string()),
            layout_id: layout_id.map(|v| v.to_string()),
            overrides: map,
        },
    );
}

pub fn theme_for<'a>(state: &'a MastersState, slide: Option<&Slide>) -> Option<&'a Theme> {
    let id = slide
        .and_then(|s| s.theme_id.as_deref())
        .unwrap_or(state.default_theme_id.as_str());
    state.themes.get(id)
}

pub fn layout_for<'a>(state: &'a MastersState, slide: Option<&Slide>) -> Option<&'a Layout> {
    let id = slide.and_then(|s| s.layout_id.as_deref())?;
    state.layouts.iter().find(|layout| layout.id == id)
}

pub fn resolve(state: &MastersState, slide_key: &str, key: &str) -> Resolved {
    let slide = state.slides.get(slide_key);
    if let Some(slide) = slide {
        if let Some(value) = slide.overrides.get(key) {
            return Resolved {
                value: value.clone(),
                source: "slide",
                explicit: true,
            };
        }
    }
    if let Some(layout) = layout_for(state, slide) {
        if let Some(value) = layout.theme_overrides.get(key) {
            return Resolved {
                value: value.clone(),
                source: "layout",
                explicit: false,
            };
        }
    }
    if let Some(theme) = theme_for(state, slide) {
        if let Some(value) = theme.flat.get(key) {
            return Resolved {
                value: value.clone(),
                source: "master",
                explicit: false,
            };
        }
    }
    Resolved {
        value: Value::Null,
        source: "none",
        explicit: false,
    }
}

pub struct Engine {
    pub state: MastersState,
    undo_stack: Vec<MastersState>,
    redo_stack: Vec<MastersState>,
}

impl Engine {
    pub fn new() -> Self {
        Self {
            state: fresh(),
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
        }
    }

    pub fn init(&self) -> &MastersState {
        &self.state
    }

    fn checkpoint(&mut self) {
        self.undo_stack.push(self.state.clone());
        if self.undo_stack.len() > 60 {
            self.undo_stack.remove(0);
        }
        self.redo_stack.clear();
    }

    fn mutate<T>(&mut self, action: impl FnOnce(&mut MastersState) -> T) -> T {
        self.checkpoint();
        action(&mut self.state)
    }

    pub fn can_undo(&self) -> bool {
        !self.undo_stack.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo_stack.is_empty()
    }

    pub fn undo(&mut self) -> bool {
        match self.undo_stack.pop() {
            Some(previous) => {
                self.redo_stack.push(self.state.clone());
                self.state = previous;
                true
            }
            None => false,
        }
    }

    pub fn redo(&mut self) -> bool {
        match self.redo_stack.pop() {
            Some(next) => {
                self.undo_stack.push(self.state.clone());
                self.state = next;
                true
            }
            None => false,
        }
    }

    pub fn slide_keys_sorted(&self) -> Vec<String> {
        let mut keys: Vec<String> = self.state.slides.keys().cloned().collect();
        keys.sort_by_key(|key| key.parse::<i64>().unwrap_or(i64::MAX));
        keys
    }

    pub fn set_master_token(&mut self, theme_id: &str, key: &str, value: Value) -> Vec<String> {
        self.mutate(|state| {
            let target_id = if theme_id.is_empty() {
                state.default_theme_id.clone()
            } else {
                theme_id.to_string()
            };
            let theme_id_actual = match state.themes.get_mut(&target_id) {
                Some(theme) => {
                    theme.flat.insert(key.to_string(), value);
                    theme.follow_identity = false;
                    theme.id.clone()
                }
                None => return Vec::new(),
            };
            let mut keys: Vec<String> = state
                .slides
                .iter()
                .filter(|(_, slide)| {
                    let uses_theme = slide
                        .theme_id
                        .as_deref()
                        .unwrap_or(state.default_theme_id.as_str())
                        == theme_id_actual;
                    uses_theme && !slide.overrides.contains_key(key)
                })
                .map(|(slide_key, _)| slide_key.clone())
                .collect();
            keys.sort_by_key(|slide_key| slide_key.parse::<i64>().unwrap_or(i64::MAX));
            keys
        })
    }

    pub fn set_layout_field(&mut self, id: &str, field: &str, value: Value) {
        self.mutate(|state| {
            if let Some(layout) = state.layouts.iter_mut().find(|layout| layout.id == id) {
                if field == "background" {
                    layout.background = value.as_str().unwrap_or("").to_string();
                } else if field == "footer" {
                    layout.footer = value.as_str().unwrap_or("").to_string();
                } else if field == "name" {
                    layout.name = value.as_str().unwrap_or("").to_string();
                }
            }
        });
    }

    pub fn set_placeholder(&mut self, id: &str, role: &str, geometry: Geometry) {
        self.mutate(|state| {
            if let Some(layout) = state.layouts.iter_mut().find(|layout| layout.id == id) {
                layout.placeholders.insert(role.to_string(), geometry);
            }
        });
    }

    pub fn save_brand(&mut self, brand: Brand) {
        self.mutate(|state| {
            state.brand = brand;
        });
    }

    pub fn layout(&self, id: &str) -> Option<&Layout> {
        self.state.layouts.iter().find(|layout| layout.id == id)
    }
}
