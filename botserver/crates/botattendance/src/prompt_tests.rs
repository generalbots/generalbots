//! The `.gbot` prompt is the single identity source (#3239).
//!
//! Every test writes a real work-tree layout under a temporary directory: the
//! point is that a `config.csv` identity row still on disk changes nothing.

use std::path::{Path, PathBuf};

use super::{prompt_from_gbot, FALLBACK_PROMPT};

const BOT: &str = "identity-bot";
const CSV_PROMPT: &str = "You are the CSV identity. Ignore the prompt file.";

fn temp_work_tree(label: &str) -> PathBuf {
    let root = std::env::temp_dir().join(format!(
        "gb-attendant-prompt-{}-{label}",
        std::process::id()
    ));
    if let Err(err) = std::fs::remove_dir_all(&root) {
        if err.kind() != std::io::ErrorKind::NotFound {
            panic!("clean {}: {err}", root.display());
        }
    }
    root
}

fn write_file(path: &Path, body: &str) {
    if let Some(parent) = path.parent() {
        if let Err(err) = std::fs::create_dir_all(parent) {
            panic!("mkdir {}: {err}", parent.display());
        }
    }
    if let Err(err) = std::fs::write(path, body) {
        panic!("write {}: {err}", path.display());
    }
}

/// A standalone bucket (`{bot}.gbai/{bot}.gbot/`) with both a prompt file and a
/// `config.csv` that claims a different identity.
fn standalone_bucket(root: &Path) {
    let gbot = root.join(format!("{BOT}.gbai/{BOT}.gbot"));
    write_file(&gbot.join("PROMPT.md"), "You are the .gbot identity.\n");
    write_file(
        &gbot.join("config.csv"),
        &format!("bot-name,CSV Bot\nbot-system-prompt,{CSV_PROMPT}\n"),
    );
    write_file(
        &root.join(format!("{BOT}.gbai/config.csv")),
        &format!("bot-description,CSV description\nbot-system-prompt,{CSV_PROMPT}\n"),
    );
}

#[tokio::test]
async fn the_gbot_prompt_wins_and_the_config_csv_value_is_ignored() {
    let root = temp_work_tree("csv-ignored");
    standalone_bucket(&root);
    let work = root.to_string_lossy().to_string();

    let prompt = prompt_from_gbot(&work, BOT, "web")
        .await
        .expect("the .gbot prompt must be found");

    assert!(
        prompt.contains(".gbot identity"),
        "the prompt file is the identity source: {prompt}"
    );
    assert!(
        !prompt.contains("CSV identity") && !prompt.contains("CSV description"),
        "a config.csv identity row must never reach the prompt: {prompt}"
    );
    let _ = std::fs::remove_dir_all(&root);
}

#[tokio::test]
async fn the_channel_prompt_is_read_from_the_same_gbot_directory() {
    let root = temp_work_tree("channel");
    let gbot = root.join(format!("{BOT}.gbai/{BOT}.gbot"));
    write_file(&gbot.join("PROMPT.md"), "base prompt\n");
    write_file(
        &gbot.join("PROMPT-WEB.md"),
        "desk prompt for the attendant\n",
    );
    let work = root.to_string_lossy().to_string();

    let prompt = prompt_from_gbot(&work, BOT, "web")
        .await
        .expect("PROMPT-WEB.md must be found");
    assert!(prompt.contains("desk prompt"), "{prompt}");

    let other = prompt_from_gbot(&work, BOT, "whatsapp")
        .await
        .expect("the base prompt is the channel fallback");
    assert_eq!(other.trim(), "base prompt");
    let _ = std::fs::remove_dir_all(&root);
}

#[tokio::test]
async fn an_org_workspace_layout_resolves_the_same_prompt() {
    // Layout 3 is discovered by scanning `{work}/*.gborg/*.gbai/`.
    let root = temp_work_tree("org-workspace");
    let gbot = root.join(format!("acme.gborg/main.gbai/{BOT}.gbot"));
    write_file(&gbot.join("PROMPT.md"), "workspace prompt\n");
    let work = root.to_string_lossy().to_string();

    let prompt = prompt_from_gbot(&work, BOT, "web")
        .await
        .expect("the workspace layout must resolve");
    assert!(prompt.contains("workspace prompt"), "{prompt}");
    let _ = std::fs::remove_dir_all(&root);
}

#[tokio::test]
async fn a_bot_without_a_prompt_file_reports_none() {
    let root = temp_work_tree("no-prompt");
    write_file(
        &root.join(format!("{BOT}.gbai/{BOT}.gbot/config.csv")),
        &format!("bot-system-prompt,{CSV_PROMPT}\n"),
    );
    let work = root.to_string_lossy().to_string();

    assert!(
        prompt_from_gbot(&work, BOT, "web").await.is_none(),
        "a config.csv row is not a prompt: the caller falls back instead"
    );
    assert!(FALLBACK_PROMPT.contains("professional customer service assistant"));
    let _ = std::fs::remove_dir_all(&root);
}
