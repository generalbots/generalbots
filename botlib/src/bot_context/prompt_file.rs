//! Safe `PROMPT.md` loading from the materialized work tree.
//!
//! Mirrors `botserver/src/core/bot/ws/prompt.rs` and
//! `botserver/src/core/bot/pipeline/tool_paths.rs` so non-chat paths resolve
//! the same `<org>.gborg/<bot>.gbai/<bot>.gbot/PROMPT.md`, reject unsafe path
//! components, and fail closed when more than one org carries the name.

use std::path::{Path, PathBuf};

/// A single safe path component (bot name, tree, file name).
#[must_use]
pub fn is_safe_component(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 255
        && !name.starts_with('.')
        && !name.contains("..")
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
}

/// Resolves `file` inside the bot's sibling tree (`gbdialog`, `gbot`, …),
/// accepting both the historical `<bot>.gborg` layout and the real
/// `<org-id>.gborg` one.
#[must_use]
pub fn resolve_bot_file_in(
    work_root: &str,
    bot_name: &str,
    tree: &str,
    file: &str,
) -> Option<PathBuf> {
    if !is_safe_component(bot_name) || !is_safe_component(tree) || !is_safe_component(file) {
        log::warn!("Refusing to resolve a bot file with an unsafe path component");
        return None;
    }
    let root = Path::new(work_root);
    let direct = root.join(format!(
        "{bot_name}.gborg/{bot_name}.gbai/{bot_name}.{tree}/{file}"
    ));
    if direct.is_file() {
        return Some(direct);
    }

    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Ok(entries) = std::fs::read_dir(root) {
        for entry in entries.flatten() {
            let dir = entry.path();
            let is_org = dir
                .file_name()
                .and_then(|name| name.to_str())
                .map(|name| name.ends_with(".gborg"))
                .unwrap_or(false);
            if !is_org || !dir.is_dir() {
                continue;
            }
            let candidate = dir.join(format!("{bot_name}.gbai/{bot_name}.{tree}/{file}"));
            if candidate.is_file() {
                candidates.push(candidate);
            }
        }
    }
    candidates.sort();
    candidates.dedup();
    match candidates.len() {
        0 => None,
        1 => candidates.into_iter().next(),
        _ => {
            log::warn!(
                "Ambiguous bot file '{file}' for bot '{bot_name}': {} candidates, refusing to choose",
                candidates.len()
            );
            None
        }
    }
}

fn read_bot_file(work_root: &str, bot_name: &str, file: &str) -> Option<String> {
    let path = resolve_bot_file_in(work_root, bot_name, "gbot", file)?;
    match std::fs::read_to_string(&path) {
        Ok(content) => Some(content),
        Err(error) => {
            if error.kind() != std::io::ErrorKind::NotFound {
                log::warn!("Could not read {}: {error}", path.display());
            }
            None
        }
    }
}

const BASE_PROMPT_FILES: [&str; 4] = ["PROMPT.md", "prompt.md", "PROMPT.txt", "prompt.txt"];

/// Loads the bot's base `PROMPT.md` from the work tree. Missing files are a
/// normal no-op (`None`).
#[must_use]
pub fn load_prompt_md(work_root: &str, bot_name: &str) -> Option<String> {
    load_prompt_md_for_channel(work_root, bot_name, None)
}

/// Loads the base `PROMPT.md`, plus `PROMPT-{CHANNEL}.md` when a channel is
/// given, in the same order as the chat pipeline (channel prompt first, then
/// the base prompt).
#[must_use]
pub fn load_prompt_md_for_channel(
    work_root: &str,
    bot_name: &str,
    channel: Option<&str>,
) -> Option<String> {
    if !is_safe_component(bot_name) {
        return None;
    }
    let channel_prompt = channel
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .and_then(|channel| {
            let upper = format!("PROMPT-{}.md", channel.to_uppercase());
            let lower = format!("PROMPT-{}.md", channel.to_lowercase());
            read_bot_file(work_root, bot_name, &upper)
                .or_else(|| read_bot_file(work_root, bot_name, &lower))
        });
    let base_prompt = BASE_PROMPT_FILES
        .iter()
        .find_map(|name| read_bot_file(work_root, bot_name, *name));
    match (channel_prompt, base_prompt) {
        (Some(channel_text), Some(base_text)) => Some(format!("{channel_text}\n\n{base_text}")),
        (Some(channel_text), None) => Some(channel_text),
        (None, Some(base_text)) => Some(base_text),
        (None, None) => None,
    }
}
