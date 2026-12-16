//! Navigation and Chat handoff helpers for palette rows.

use super::palette_rank::{Command, RankRow};
use super::palette_score::command_needs;
use std::collections::BTreeMap;

pub fn chat_prompt_text(command: &Command) -> String {
    if let (Some(method), Some(path)) = (&command.method, &command.path) {
        return format!("Execute {method} {path} and summarize the result.");
    }
    let name = if command.name.is_empty() {
        "command"
    } else {
        command.name.as_str()
    };
    let detail = if !command.summary.is_empty() {
        command.summary.as_str()
    } else {
        command.label.as_str()
    };
    format!("Use the {name} command to {detail}.")
}
#[derive(Clone, Debug, Default)]
pub struct DeepLink {
    pub app: String,
    pub params: BTreeMap<String, String>,
}

#[derive(Clone, Debug, Default)]
pub struct NavOutcome {
    pub consumed: bool,
    pub prompts: Vec<String>,
    pub deep_links: Vec<DeepLink>,
}

/// Mirror of `GBPaletteNav.of`: `None` means no navigation intent, `Some("")`
/// means navigation intent with an invalid/mismatched target app.
pub fn nav_of(row: &RankRow) -> Option<String> {
    let command = row.command.as_ref()?;
    if command.navigation == Some(false) {
        return None;
    }
    let template = command.deep_link.as_deref().unwrap_or("");
    if command.navigation != Some(true) && template.is_empty() {
        return None;
    }
    let declared = if template.len() >= 6 && template[..6].eq_ignore_ascii_case("app://") {
        let rest = &template[6..];
        let end = rest
            .find(|ch| matches!(ch, '/' | '?' | '#'))
            .unwrap_or(rest.len());
        if end == 0 {
            None
        } else {
            Some(rest[..end].to_string())
        }
    } else {
        None
    };
    let target = declared.unwrap_or_else(|| row.app_id.clone());
    if target == row.app_id {
        Some(target)
    } else {
        Some(String::new())
    }
}

pub fn run_nav(row: &RankRow, prompt_value: Option<&str>) -> NavOutcome {
    let Some(target) = nav_of(row) else {
        return NavOutcome::default();
    };
    let mut outcome = NavOutcome {
        consumed: true,
        ..NavOutcome::default()
    };
    if target.is_empty() {
        return outcome;
    }
    let Some(command) = row.command.as_ref() else {
        return outcome;
    };
    let required = command_needs(command);
    let mut params = BTreeMap::new();
    for key in required {
        let prompt = format!(
            "{}: {} — value for {}:",
            command.name, row.summary, key
        );
        outcome.prompts.push(prompt);
        match prompt_value {
            Some(value) if !value.trim().is_empty() => {
                params.insert(key, value.trim().to_string());
            }
            _ => return outcome,
        }
    }
    outcome.deep_links.push(DeepLink { app: target, params });
    outcome
}
