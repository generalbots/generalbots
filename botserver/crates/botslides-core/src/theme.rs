//! Portable theme-edit contract. Include this same source in native and WASM dispatch.
//! Snapshots must be constructed from authorized stored relationships by the host.
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ThemeAccentSnapshot {
    pub revision: u64,
    pub themes: BTreeMap<String, BTreeMap<String, String>>,
    pub masters: BTreeMap<String, ThemeAccentMaster>,
    pub layouts: BTreeMap<String, ThemeAccentLayout>,
    pub slides: BTreeMap<String, ThemeAccentSlide>,
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ThemeAccentMaster {
    pub theme_id: String,
    #[serde(default)]
    pub overrides: BTreeMap<String, String>,
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ThemeAccentLayout {
    pub master_id: String,
    #[serde(default)]
    pub overrides: BTreeMap<String, String>,
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ThemeAccentSlide {
    pub layout_id: String,
    #[serde(default)]
    pub overrides: BTreeMap<String, String>,
    /// Absent in older snapshots. Source adapters supply the tokens actually
    /// referenced by the supported slide paint, excluding unused theme slots.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub used_tokens: Option<BTreeSet<String>>,
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ThemeAccentEdit {
    pub revision: u64,
    pub theme_id: String,
    pub token: String,
    pub color: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub clear_slide_override: Option<String>,
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ThemeAccentValue {
    pub color: String,
    pub owner: String,
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ThemeAccentPreview {
    pub revision: u64,
    pub values: BTreeMap<String, ThemeAccentValue>,
    pub affected_slide_ids: Vec<String>,
    pub shared_master_ids: Vec<String>,
    /// A preview is never a write receipt.
    pub saved: bool,
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ThemeAccentError {
    StaleRevision,
    UnresolvedThemeLink,
    InvalidColor,
    UnsupportedToken,
    BudgetExceeded,
    UnsupportedColorRepresentation,
    InvalidThemeXml,
}
pub fn normalized_color(color: &str) -> Result<String, ThemeAccentError> {
    let color = color.strip_prefix('#').unwrap_or(color);
    if color.len() != 6 || !color.bytes().all(|c| c.is_ascii_hexdigit()) {
        return Err(ThemeAccentError::InvalidColor);
    }
    Ok(format!("#{}", color.to_ascii_uppercase()))
}
pub fn validate_token(token: &str) -> Result<(), ThemeAccentError> {
    if matches!(
        token,
        "dk1"
            | "lt1"
            | "dk2"
            | "lt2"
            | "accent1"
            | "accent2"
            | "accent3"
            | "accent4"
            | "accent5"
            | "accent6"
            | "hlink"
            | "folHlink"
    ) {
        Ok(())
    } else {
        Err(ThemeAccentError::UnsupportedToken)
    }
}

/// Resolve through the source relationship graph, with no JS business-rule mirror.
pub fn resolve_theme_accent(
    snapshot: &ThemeAccentSnapshot,
    edit: &ThemeAccentEdit,
) -> Result<ThemeAccentPreview, ThemeAccentError> {
    use ThemeAccentError::*;
    if snapshot.revision != edit.revision {
        return Err(StaleRevision);
    }
    validate_token(&edit.token)?;
    let color = normalized_color(&edit.color)?;
    let entries = snapshot
        .themes
        .len()
        .saturating_add(snapshot.masters.len())
        .saturating_add(snapshot.layouts.len())
        .saturating_add(snapshot.slides.len());
    if entries > 4096 {
        return Err(BudgetExceeded);
    }
    let selected = snapshot
        .themes
        .get(&edit.theme_id)
        .ok_or(UnresolvedThemeLink)?;
    if let Some(id) = &edit.clear_slide_override {
        if !snapshot
            .slides
            .get(id)
            .is_some_and(|slide| slide.overrides.contains_key(&edit.token))
        {
            return Err(UnresolvedThemeLink);
        }
    }
    let old_color = normalized_color(selected.get(&edit.token).ok_or(UnresolvedThemeLink)?)?;
    let mut preview = ThemeAccentPreview {
        revision: snapshot.revision,
        values: BTreeMap::new(),
        affected_slide_ids: Vec::new(),
        shared_master_ids: Vec::new(),
        saved: false,
    };
    let mut masters = BTreeSet::new();
    for (id, master) in &snapshot.masters {
        if master.theme_id == edit.theme_id {
            masters.insert(id.clone());
        }
    }
    preview.shared_master_ids = masters.into_iter().collect();
    for (id, slide) in &snapshot.slides {
        let layout = snapshot
            .layouts
            .get(&slide.layout_id)
            .ok_or(UnresolvedThemeLink)?;
        let master = snapshot
            .masters
            .get(&layout.master_id)
            .ok_or(UnresolvedThemeLink)?;
        let theme = snapshot
            .themes
            .get(&master.theme_id)
            .ok_or(UnresolvedThemeLink)?;
        if edit.clear_slide_override.as_ref() == Some(id) && master.theme_id != edit.theme_id {
            return Err(UnresolvedThemeLink);
        }
        let uses_token = slide
            .used_tokens
            .as_ref()
            .is_none_or(|tokens| tokens.contains(&edit.token));
        if !uses_token
            && !slide.overrides.contains_key(&edit.token)
            && !layout.overrides.contains_key(&edit.token)
            && !master.overrides.contains_key(&edit.token)
        {
            preview.values.insert(
                id.clone(),
                ThemeAccentValue {
                    color: String::new(),
                    owner: "unused".to_string(),
                },
            );
            continue;
        }
        let direct = if edit.clear_slide_override.as_ref() == Some(id) {
            None
        } else {
            slide.overrides.get(&edit.token)
        };
        let (value, owner) = if let Some(value) = direct {
            (value, "slide")
        } else if let Some(value) = layout.overrides.get(&edit.token) {
            (value, "layout")
        } else if let Some(value) = master.overrides.get(&edit.token) {
            (value, "master")
        } else {
            (theme.get(&edit.token).ok_or(UnresolvedThemeLink)?, "theme")
        };
        let before = normalized_color(value)?;
        let inherits = owner == "theme" && master.theme_id == edit.theme_id;
        let cleared = edit.clear_slide_override.as_ref() == Some(id)
            && slide.overrides.contains_key(&edit.token);
        if (inherits && uses_token && before == old_color && before != color) || cleared {
            preview.affected_slide_ids.push(id.clone());
        }
        preview.values.insert(
            id.clone(),
            ThemeAccentValue {
                color: if inherits { color.clone() } else { before },
                owner: owner.to_string(),
            },
        );
    }
    Ok(preview)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ThemeAccentRequest {
    pub snapshot: ThemeAccentSnapshot,
    pub edit: ThemeAccentEdit,
}

pub fn dispatch(input: serde_json::Value) -> Result<serde_json::Value, String> {
    let request: ThemeAccentRequest =
        serde_json::from_value(input).map_err(|_| "invalid_theme_request".to_string())?;
    let result = resolve_theme_accent(&request.snapshot, &request.edit).map_err(|error| {
        serde_json::to_value(error)
            .map(|v| v.as_str().unwrap_or("theme_error").to_string())
            .unwrap_or_else(|_| "theme_error".to_string())
    })?;
    serde_json::to_value(result).map_err(|_| "theme_response_failed".to_string())
}

#[cfg(test)]
#[path = "theme_tests.rs"]
mod tests;
