use serde_json::Value;

pub(super) const STORAGE_KEY: &str = "gb-appearance";
const ACCENTS: &[&str] = &[
    "default", "mindfulness", "aurora", "mica", "sonoma", "nord", "carbon",
    "high-contrast", "paper", "light", "minimal-organico", "glass-premium",
    "dark-glass", "neon-futurista", "orange", "cyberpunk", "retrowave",
    "vapordream", "y2kglow", "3dbevel", "arcadeflash", "discofever", "grungeera",
    "jazzage", "mellowgold", "midcenturymod", "polaroidmemories", "saturdaycartoons",
    "seasidepostcard", "typewriter", "xeroxui", "xtreegold",
];

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Choice {
    pub(super) scheme: String,
    pub(super) accent: String,
    pub(super) custom: Option<String>,
}

impl Choice {
    pub(super) fn default_choice() -> Self {
        Self {
            scheme: "light".to_string(),
            accent: "default".to_string(),
            custom: None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Resolved {
    pub(super) choice: Choice,
    pub(super) resolved_scheme: String,
}

pub(super) enum Input {
    Legacy(String),
    Choice(Choice),
}

#[derive(Clone)]
pub(super) struct Link {
    pub(super) serial: u64,
    pub(super) id: String,
    pub(super) dataset_theme_id: String,
}

pub(super) enum Continuation {
    Preview { previous: Option<Choice>, next: Choice },
    Cancel { requested: u64, previous: Option<Choice> },
    Set { requested: u64, previous: Option<Choice>, next: Choice },
}

pub(super) struct Pending {
    pub(super) serial: u64,
    pub(super) old_serial: Option<u64>,
    pub(super) continuation: Continuation,
}

pub(super) fn is_hex_colour(value: &str) -> bool {
    let bytes = value.as_bytes();
    bytes.len() == 7
        && bytes[0] == b'#'
        && bytes[1..].iter().all(|byte| byte.is_ascii_hexdigit())
}

pub(super) fn get_bot_id(pathname: &str) -> String {
    let parts: Vec<&str> = pathname.split('/').filter(|part| !part.is_empty()).collect();
    let id = if parts.first().copied() == Some("bot") {
        parts.get(1).copied()
    } else {
        parts.first().copied()
    };
    match id {
        None => "default".to_string(),
        Some(value)
            if ["suite", "desktop", "desktop.html", "assistant", "login"].contains(&value) =>
        {
            "default".to_string()
        }
        Some(value) => value.to_lowercase(),
    }
}

pub(super) fn legacy(raw: Option<&str>) -> Option<Choice> {
    let raw = raw?;
    let mut id = raw.trim().to_lowercase();
    if id.starts_with('{') {
        let parsed: Value = serde_json::from_str(&id).ok()?;
        id = parsed
            .get("theme_base")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_lowercase();
    }
    if id == "dark" {
        return Some(Choice {
            scheme: "dark".to_string(),
            accent: "carbon".to_string(),
            custom: None,
        });
    }
    if id == "system" {
        return Some(Choice {
            scheme: "system".to_string(),
            accent: "default".to_string(),
            custom: None,
        });
    }
    if ACCENTS.contains(&id.as_str()) {
        return Some(Choice {
            scheme: "light".to_string(),
            accent: id,
            custom: None,
        });
    }
    None
}

pub(super) fn normalize_parts(scheme: Option<&str>, accent: Option<&str>, custom: Option<&str>) -> Choice {
    let normalized_custom = custom
        .filter(|value| is_hex_colour(value))
        .map(str::to_uppercase);
    let accent_text = accent.unwrap_or("");
    let is_custom = accent_text == "custom" && normalized_custom.is_some();
    let scheme = match scheme {
        Some(value) if ["light", "dark", "system"].contains(&value) => value.to_string(),
        _ => "light".to_string(),
    };
    let final_accent = if is_custom || ACCENTS.contains(&accent_text) {
        accent_text.to_string()
    } else {
        "default".to_string()
    };
    Choice {
        scheme,
        accent: final_accent,
        custom: if is_custom { normalized_custom } else { None },
    }
}

pub(super) fn normalize_choice(choice: &Choice) -> Choice {
    normalize_parts(
        Some(choice.scheme.as_str()),
        Some(choice.accent.as_str()),
        choice.custom.as_deref(),
    )
}

pub(super) fn resolve(choice: &Choice, os_dark: bool) -> Resolved {
    let normalized = normalize_choice(choice);
    let resolved_scheme = if normalized.scheme == "system" {
        if os_dark { "dark" } else { "light" }
    } else {
        normalized.scheme.as_str()
    };
    Resolved {
        choice: normalized,
        resolved_scheme: resolved_scheme.to_string(),
    }
}

pub(super) fn same_choice(left: &Choice, right: &Choice) -> bool {
    left.scheme == right.scheme
        && left.accent == right.accent
        && left.custom.as_deref().unwrap_or("") == right.custom.as_deref().unwrap_or("")
}

pub(super) fn has_sheet(accent: &str) -> bool {
    accent != "default" && ACCENTS.contains(&accent)
}

pub(super) fn json_string(value: &str) -> Result<String, String> {
    serde_json::to_string(value).map_err(|error| error.to_string())
}

pub(super) fn choice_from_json(value: &Value) -> Choice {
    let scheme = value.get("scheme").and_then(Value::as_str);
    let accent = value.get("accent").and_then(Value::as_str);
    let custom = value.get("custom").and_then(Value::as_str);
    normalize_parts(scheme, accent, custom)
}

