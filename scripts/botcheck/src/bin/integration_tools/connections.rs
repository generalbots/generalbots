//! Port of botskills/integration/mcp-builder/scripts/connections.py.
//!
//! The Python module describes MCP transport configuration; the Rust port keeps
//! the same factory/validation surface. Live MCP transports are not implemented
//! (no MCP SDK dependency is available to botcheck).

use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::process::ExitCode;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MCPConnection {
    Stdio {
        command: String,
        args: Vec<String>,
        env: Option<BTreeMap<String, String>>,
    },
    Sse {
        url: String,
        headers: BTreeMap<String, String>,
    },
    Http {
        url: String,
        headers: BTreeMap<String, String>,
    },
}

impl MCPConnection {
    pub fn transport_name(&self) -> &'static str {
        match self {
            Self::Stdio { .. } => "stdio",
            Self::Sse { .. } => "sse",
            Self::Http { .. } => "http",
        }
    }

    pub fn to_json(&self) -> Value {
        match self {
            Self::Stdio { command, args, env } => {
                let env_value: Value = match env {
                    Some(values) => json!(values),
                    None => Value::Null,
                };
                json!({"transport": "stdio", "command": command, "args": args, "env": env_value})
            }
            Self::Sse { url, headers } => {
                json!({"transport": "sse", "url": url, "headers": headers})
            }
            Self::Http { url, headers } => {
                json!({"transport": "http", "url": url, "headers": headers})
            }
        }
    }
}

/// Factory matching `connections.create_connection` validation and defaults.
pub fn create_connection(
    transport: &str,
    command: Option<&str>,
    args: Option<Vec<String>>,
    env: Option<BTreeMap<String, String>>,
    url: Option<&str>,
    headers: Option<BTreeMap<String, String>>,
) -> Result<MCPConnection, String> {
    let transport = transport.to_lowercase();
    match transport.as_str() {
        "stdio" => {
            let command = match command.filter(|value| !value.is_empty()) {
                Some(value) => value.to_string(),
                None => return Err("Command is required for stdio transport".to_string()),
            };
            Ok(MCPConnection::Stdio {
                command,
                args: args.unwrap_or_default(),
                env,
            })
        }
        "sse" => {
            let url = match url.filter(|value| !value.is_empty()) {
                Some(value) => value.to_string(),
                None => return Err("URL is required for sse transport".to_string()),
            };
            Ok(MCPConnection::Sse {
                url,
                headers: headers.unwrap_or_default(),
            })
        }
        "http" | "streamable_http" | "streamable-http" => {
            let url = match url.filter(|value| !value.is_empty()) {
                Some(value) => value.to_string(),
                None => return Err("URL is required for http transport".to_string()),
            };
            Ok(MCPConnection::Http {
                url,
                headers: headers.unwrap_or_default(),
            })
        }
        _ => Err(format!(
            "Unsupported transport type: {transport}. Use 'stdio', 'sse', or 'http'"
        )),
    }
}

fn take_multi(args: &[String], index: &mut usize) -> Vec<String> {
    let mut values = Vec::new();
    while *index < args.len() && !args[*index].starts_with('-') {
        values.push(args[*index].clone());
        *index += 1;
    }
    values
}

fn parse_map_pairs(
    values: &[String],
    separator: char,
    label: &str,
) -> BTreeMap<String, String> {
    let mut mapped = BTreeMap::new();
    for value in values {
        if let Some((key, val)) = value.split_once(separator) {
            mapped.insert(key.trim().to_string(), val.trim().to_string());
        } else {
            println!("Warning: Ignoring malformed {label}: {value}");
        }
    }
    mapped
}

pub fn run_cli(args: &[String]) -> ExitCode {
    if args.is_empty() {
        println!("Usage: integration-tools connections [--transport stdio|sse|http] [options]");
        println!("  -t, --transport <type>  Transport type (default: stdio)");
        println!("  -c, --command <cmd>     Command to run (stdio only)");
        println!("  -a, --args <args...>    Arguments for the command (stdio only)");
        println!("  -e, --env <K=V...>      Environment variables (stdio only)");
        println!("  -u, --url <url>         MCP server URL (sse/http only)");
        println!("  -H, --header <K: V...>  HTTP headers (sse/http only)");
        return ExitCode::SUCCESS;
    }
    let mut transport = "stdio".to_string();
    let mut command: Option<String> = None;
    let mut raw_args: Option<Vec<String>> = None;
    let mut raw_env: Option<Vec<String>> = None;
    let mut url: Option<String> = None;
    let mut raw_headers: Option<Vec<String>> = None;
    let mut index = 0;
    while index < args.len() {
        match args[index].as_str() {
            "-t" | "--transport" => {
                index += 1;
                match args.get(index) {
                    Some(value) => transport = value.clone(),
                    None => {
                        println!("Error: --transport requires a value");
                        return ExitCode::FAILURE;
                    }
                }
            }
            "-c" | "--command" => {
                index += 1;
                match args.get(index) {
                    Some(value) => command = Some(value.clone()),
                    None => {
                        println!("Error: --command requires a value");
                        return ExitCode::FAILURE;
                    }
                }
            }
            "-a" | "--args" => {
                index += 1;
                raw_args = Some(take_multi(args, &mut index));
                continue;
            }
            "-e" | "--env" => {
                index += 1;
                raw_env = Some(take_multi(args, &mut index));
                continue;
            }
            "-u" | "--url" => {
                index += 1;
                match args.get(index) {
                    Some(value) => url = Some(value.clone()),
                    None => {
                        println!("Error: --url requires a value");
                        return ExitCode::FAILURE;
                    }
                }
            }
            "-H" | "--header" => {
                index += 1;
                raw_headers = Some(take_multi(args, &mut index));
                continue;
            }
            other => {
                println!("Error: unrecognized argument: {other}");
                return ExitCode::FAILURE;
            }
        }
        index += 1;
    }
    let env = raw_env.map(|values| parse_map_pairs(&values, '=', "environment variable"));
    let headers = raw_headers.map(|values| parse_map_pairs(&values, ':', "header"));
    match create_connection(
        &transport,
        command.as_deref(),
        raw_args,
        env,
        url.as_deref(),
        headers,
    ) {
        Ok(connection) => match serde_json::to_string_pretty(&connection.to_json()) {
            Ok(rendered) => {
                println!("{rendered}");
                ExitCode::SUCCESS
            }
            Err(error) => {
                println!("Error: {error}");
                ExitCode::FAILURE
            }
        },
        Err(error) => {
            println!("Error: {error}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stdio_requires_command_and_defaults_args() -> Result<(), String> {
        let connection = create_connection("STDIO", Some("python"), None, None, None, None)?;
        match connection {
            MCPConnection::Stdio { command, args, env } => {
                assert_eq!(command, "python");
                assert!(args.is_empty());
                assert!(env.is_none());
            }
            _ => return Err("expected stdio".to_string()),
        }
        assert_eq!(
            create_connection("stdio", None, None, None, None, None),
            Err("Command is required for stdio transport".to_string())
        );
        assert_eq!(
            create_connection("stdio", Some(""), None, None, None, None),
            Err("Command is required for stdio transport".to_string())
        );
        Ok(())
    }

    #[test]
    fn sse_and_http_accept_aliases_and_validate_url() -> Result<(), String> {
        let mut headers = BTreeMap::new();
        headers.insert("Authorization".to_string(), "Bearer token".to_string());
        let sse = create_connection(
            "sse",
            None,
            None,
            None,
            Some("https://example.com/mcp"),
            Some(headers.clone()),
        )?;
        assert_eq!(sse.transport_name(), "sse");
        for alias in ["http", "streamable_http", "streamable-http", "HTTP"] {
            let http = create_connection(alias, None, None, None, Some("https://example.com"), None)?;
            assert_eq!(http.transport_name(), "http");
        }
        assert_eq!(
            create_connection("sse", None, None, None, Some(""), None),
            Err("URL is required for sse transport".to_string())
        );
        assert_eq!(
            create_connection("http", None, None, None, None, None),
            Err("URL is required for http transport".to_string())
        );
        Ok(())
    }

    #[test]
    fn unsupported_transport_reports_lowercased_name() {
        assert_eq!(
            create_connection("GRPC", None, None, None, None, None),
            Err("Unsupported transport type: grpc. Use 'stdio', 'sse', or 'http'".to_string())
        );
    }
}
