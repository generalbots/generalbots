//! BotBook suite artwork generator and screen-atlas label merger.

#[path = "botbook_svgs/atlas.rs"]
mod atlas;
#[path = "botbook_svgs/atlas_data.rs"]
mod atlas_data;
#[path = "botbook_svgs/cli.rs"]
mod cli;
#[path = "botbook_svgs/cli_build.rs"]
mod cli_build;
#[path = "botbook_svgs/cli_checks.rs"]
mod cli_checks;
#[path = "botbook_svgs/diagrams.rs"]
mod diagrams;
#[path = "botbook_svgs/diagrams_extra.rs"]
mod diagrams_extra;
#[path = "botbook_svgs/dom.rs"]
mod dom;
#[path = "botbook_svgs/embeds.rs"]
mod embeds;
#[path = "botbook_svgs/flows.rs"]
mod flows;
#[path = "botbook_svgs/inventory.rs"]
mod inventory;
#[path = "botbook_svgs/inventory_data.rs"]
mod inventory_data;
#[path = "botbook_svgs/locales.rs"]
mod locales;
#[path = "botbook_svgs/markup.rs"]
mod markup;
#[path = "botbook_svgs/paths.rs"]
mod paths;
#[path = "botbook_svgs/registry.rs"]
mod registry;
#[path = "botbook_svgs/render.rs"]
mod render;
#[path = "botbook_svgs/render_body.rs"]
mod render_body;
#[path = "botbook_svgs/screens.rs"]
mod screens;
#[path = "botbook_svgs/tokens.rs"]
mod tokens;

use std::collections::HashSet;
use std::process::ExitCode;

const USAGE: &str = "usage: botbook-svgs --write [--only NAMES] | --check | --list | --atlas-labels";

fn main() -> ExitCode {
    let mut args = std::env::args().skip(1);
    let first = args.next();
    if matches!(
        first.as_deref(),
        Some("--atlas-labels" | "atlas-labels" | "labels" | "add-labels" | "add-botbook-atlas-labels")
    ) {
        return match atlas::run() {
            Ok(()) => ExitCode::SUCCESS,
            Err(error) => {
                eprintln!("{error}");
                ExitCode::from(1)
            }
        };
    }
    let mut write = false;
    let mut check = false;
    let mut list = false;
    let mut only = String::new();
    let mut pending = first;
    loop {
        let arg = match pending.take().or_else(|| args.next()) {
            Some(arg) => arg,
            None => break,
        };
        match arg.as_str() {
            "--write" => write = true,
            "--check" => check = true,
            "--list" => list = true,
            "--only" => match args.next() {
                Some(value) => only = value,
                None => {
                    eprintln!("{USAGE}");
                    return ExitCode::from(2);
                }
            },
            "--help" | "-h" => {
                println!("{USAGE}");
                return ExitCode::SUCCESS;
            }
            value if value.starts_with("--only=") => {
                only = value["--only=".len()..].to_owned();
            }
            _ => {
                eprintln!("{USAGE}");
                return ExitCode::from(2);
            }
        }
    }
    let modes = [write, check, list].iter().filter(|flag| **flag).count();
    if modes != 1 {
        eprintln!("{USAGE}");
        return ExitCode::from(2);
    }
    let result = if check {
        cli_checks::check()
    } else if list {
        cli::listing()
    } else {
        let names: HashSet<String> = only
            .split(',')
            .map(str::trim)
            .filter(|item| !item.is_empty())
            .map(str::to_owned)
            .collect();
        let selection = if names.is_empty() {
            None
        } else {
            Some(names)
        };
        cli::write(selection.as_ref())
    };
    match result {
        Ok(code) => ExitCode::from(code as u8),
        Err(error) => {
            eprintln!("{error}");
            ExitCode::from(1)
        }
    }
}
