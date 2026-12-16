//! CLI entry point for botskills/integration/mcp-builder/scripts/evaluation.py.

use crate::connections::{create_connection, MCPConnection};
use crate::evaluation_core::{parse_env_vars, parse_headers};
use std::path::PathBuf;
use std::process::ExitCode;

fn take_multi(args: &[String], index: &mut usize) -> Vec<String> {
    let mut values = Vec::new();
    while *index < args.len() && !args[*index].starts_with('-') {
        values.push(args[*index].clone());
        *index += 1;
    }
    values
}

fn option_value(args: &[String], index: &mut usize) -> Option<String> {
    *index += 1;
    args.get(*index).cloned()
}

fn cli_error() -> ExitCode {
    ExitCode::from(2)
}

pub fn run_cli(args: &[String]) -> ExitCode {
    let _ = crate::evaluation_core::run_evaluation_with_client;
    let mut eval_file: Option<PathBuf> = None;
    let mut transport = "stdio".to_string();
    let mut model = "claude-3-7-sonnet-20250219".to_string();
    let mut command: Option<String> = None;
    let mut command_args: Option<Vec<String>> = None;
    let mut env_args: Option<Vec<String>> = None;
    let mut url: Option<String> = None;
    let mut header_args: Option<Vec<String>> = None;
    let mut output: Option<PathBuf> = None;
    let mut index = 0;
    while index < args.len() {
        match args[index].as_str() {
            "-t" | "--transport" => match option_value(args, &mut index) {
                Some(value) if ["stdio", "sse", "http"].contains(&value.as_str()) => {
                    transport = value;
                }
                _ => return cli_error(),
            },
            "-m" | "--model" => match option_value(args, &mut index) {
                Some(value) => model = value,
                None => return cli_error(),
            },
            "-c" | "--command" => match option_value(args, &mut index) {
                Some(value) => command = Some(value),
                None => return cli_error(),
            },
            "-u" | "--url" => match option_value(args, &mut index) {
                Some(value) => url = Some(value),
                None => return cli_error(),
            },
            "-o" | "--output" => match option_value(args, &mut index) {
                Some(value) => output = Some(PathBuf::from(value)),
                None => return cli_error(),
            },
            "-a" | "--args" => {
                index += 1;
                let values = take_multi(args, &mut index);
                if values.is_empty() {
                    return cli_error();
                }
                command_args = Some(values);
                continue;
            }
            "-e" | "--env" => {
                index += 1;
                let values = take_multi(args, &mut index);
                if values.is_empty() {
                    return cli_error();
                }
                env_args = Some(values);
                continue;
            }
            "-H" | "--header" => {
                index += 1;
                let values = take_multi(args, &mut index);
                if values.is_empty() {
                    return cli_error();
                }
                header_args = Some(values);
                continue;
            }
            other if other.starts_with('-') => return cli_error(),
            other => {
                if eval_file.is_some() {
                    return cli_error();
                }
                eval_file = Some(PathBuf::from(other));
            }
        }
        index += 1;
    }
    let eval_file = match eval_file {
        Some(path) => path,
        None => return cli_error(),
    };
    if !eval_file.exists() {
        println!("Error: Evaluation file not found: {}", eval_file.display());
        return ExitCode::FAILURE;
    }
    let headers = header_args.as_ref().map(|values| parse_headers(values));
    let env_vars = env_args.as_ref().map(|values| parse_env_vars(values));
    let connection: MCPConnection = match create_connection(
        &transport,
        command.as_deref(),
        command_args,
        env_vars,
        url.as_deref(),
        headers,
    ) {
        Ok(value) => value,
        Err(error) => {
            println!("Error: {error}");
            return ExitCode::FAILURE;
        }
    };
    println!("🔗 Connecting to MCP server via {transport}...");
    println!("   Configuration: {}", connection.transport_name());
    println!("Error: live MCP/Anthropic evaluation is unavailable in this Rust port");
    let output_label = match &output {
        Some(path) => path.display().to_string(),
        None => "stdout".to_string(),
    };
    println!("       model={model}, output={output_label}");
    ExitCode::FAILURE
}
