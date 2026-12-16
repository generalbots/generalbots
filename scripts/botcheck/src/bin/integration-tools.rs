//! Rust port of the integration-tools cluster:
//! - botskills/integration/mcp-builder/scripts/connections.py
//! - botskills/integration/mcp-builder/scripts/evaluation.py
//! - botskills/integration/skill-creator/scripts/init_skill.py
//! - botskills/integration/skill-creator/scripts/package_skill.py
//! - botskills/integration/skill-creator/scripts/quick_validate.py
//! - scripts/tests/test_vibe5_browser_free_contracts.py
//!
//! Subcommand names follow each Python script stem.

#[path = "integration_tools/connections.rs"]
mod connections;
#[path = "integration_tools/contracts.rs"]
mod contracts;
#[path = "integration_tools/evaluation.rs"]
mod evaluation;
#[path = "integration_tools/evaluation_core.rs"]
mod evaluation_core;
#[path = "integration_tools/init_skill.rs"]
mod init_skill;
#[path = "integration_tools/package_skill.rs"]
mod package_skill;
#[path = "integration_tools/paths.rs"]
mod paths;
#[path = "integration_tools/prompts.rs"]
mod prompts;
#[path = "integration_tools/quick_validate.rs"]
mod quick_validate;
#[path = "integration_tools/templates.rs"]
mod templates;
#[cfg(test)]
#[path = "integration_tools/test_util.rs"]
mod test_util;

use std::env;
use std::path::Path;
use std::process::ExitCode;

fn print_usage() {
    println!("Usage: integration-tools <subcommand> [args...]");
    println!();
    println!("Subcommands (Python script stems):");
    println!("  connections                       Validate/describe an MCP connection config");
    println!("  evaluation [eval.xml] [options]   Evaluate MCP server answers (offline helpers)");
    println!("  init_skill <name> --path <path>   Create a skill folder from templates");
    println!("  package_skill <skill> [out-dir]   Validate and package a skill as a zip");
    println!("  quick_validate <skill-dir>        Validate SKILL.md frontmatter");
    println!("  test_vibe5_browser_free_contracts [--issue N]");
    println!("                                    Run browser-free source contracts");
}

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    let subcommand = match args.first() {
        Some(value) => value.as_str(),
        None => {
            print_usage();
            return ExitCode::from(2);
        }
    };
    let rest = &args[1..];
    match subcommand {
        "-h" | "--help" | "help" => {
            print_usage();
            ExitCode::SUCCESS
        }
        "connections" => connections::run_cli(rest),
        "evaluation" => evaluation::run_cli(rest),
        "init_skill" | "init-skill" => init_skill::run_cli(rest),
        "package_skill" | "package-skill" => package_skill::run_cli(rest),
        "quick_validate" | "quick-validate" => quick_validate::run_cli(rest),
        "test_vibe5_browser_free_contracts" | "test-vibe5-browser-free-contracts" => {
            let raw_root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
            let root = match paths::resolve_path(&raw_root) {
                Ok(value) => value,
                Err(_) => raw_root,
            };
            match contracts::run_contracts(&root, rest) {
                Ok(code) => code,
                Err(error) => {
                    eprintln!("{error}");
                    ExitCode::FAILURE
                }
            }
        }
        other => {
            eprintln!("integration-tools: unknown subcommand: {other}");
            print_usage();
            ExitCode::from(2)
        }
    }
}
