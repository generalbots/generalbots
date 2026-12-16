//! Rust ports of botserver Python fixtures and scripts.
//!
//! Subcommands:
//!   acp-peer <mode>                     test_acp_peer.py
//!   claude-selfcheck-model <port>       claude/bridge/selfcheck_model.py
//!   claude-peer <mode>                  claude/bridge/test_peer.py
//!   claude-warm-peer <mode>             claude/bridge/test_warm_peer.py
//!   codex-selfcheck-model               codex/selfcheck_model.py (port 18766)
//!   codex-app-server <mode>             codex/test_app_server.py
//!   duplex-peer <mode> [arg]            duplex/test_peer.py
//!   rootless-llama-server [options]     botllm rootless_llama_server.py
//!   migrate-bot-config-to-vault         botserver/scripts/migrate_bot_config_to_vault.py

#[path = "botserver_tools/acp_peer.rs"]
mod acp_peer;
#[path = "botserver_tools/claude_peer.rs"]
mod claude_peer;
#[path = "botserver_tools/codex_app_server.rs"]
mod codex_app_server;
#[path = "botserver_tools/duplex_peer.rs"]
mod duplex_peer;
#[path = "botserver_tools/http_server.rs"]
mod http_server;
#[path = "botserver_tools/migrate_vault.rs"]
mod migrate_vault;
#[path = "botserver_tools/rootless_llama.rs"]
mod rootless_llama;
#[path = "botserver_tools/selfcheck_models.rs"]
mod selfcheck_models;
#[path = "botserver_tools/util.rs"]
mod util;

use std::env;
use std::process::ExitCode;

const HELP: &str = "usage: botserver-tools <subcommand> [args]\n\
\n\
subcommands:\n\
  acp-peer <mode>\n\
  claude-selfcheck-model <port>\n\
  claude-peer <mode>\n\
  claude-warm-peer <mode>\n\
  codex-selfcheck-model\n\
  codex-app-server <mode>\n\
  duplex-peer <mode> [arg]\n\
  rootless-llama-server [--host HOST] [--port PORT] [--model PATH] [--alias NAME] [--ctx-size N] [--parallel N]\n\
  migrate-bot-config-to-vault\n";

fn main() -> ExitCode {
    let argv: Vec<String> = env::args().skip(1).collect();
    let Some(command) = argv.first() else {
        eprint!("{HELP}");
        return ExitCode::from(2);
    };
    let args = &argv[1..];
    let code = match command.as_str() {
        "-h" | "--help" | "help" => {
            print!("{HELP}");
            0
        }
        "__duplex-beat" => duplex_peer::beat_worker(args.first().map(String::as_str).unwrap_or("")),
        "acp-peer" | "acp_peer" | "test-acp-peer" | "test_acp_peer" => {
            acp_peer::run(args.first().map(String::as_str).unwrap_or("plain"))
        }
        "claude-selfcheck-model" | "claude_selfcheck_model" | "claude-bridge-selfcheck-model" | "claude_bridge_selfcheck_model" => match args.first() {
            Some(port) => selfcheck_models::run_claude(port),
            None => {
                eprintln!("usage: botserver-tools claude-selfcheck-model <port>");
                1
            }
        },
        "claude-peer" | "claude_peer" | "test-claude-peer" | "test_peer" => match args.first() {
            Some(mode) => claude_peer::run_peer(mode),
            None => {
                eprintln!("usage: botserver-tools claude-peer <mode>");
                1
            }
        },
        "claude-warm-peer" | "claude_warm_peer" | "test-claude-warm-peer" | "test_warm_peer" => {
            match args.first() {
                Some(mode) => claude_peer::run_warm_peer(mode),
                None => {
                    eprintln!("usage: botserver-tools claude-warm-peer <mode>");
                    1
                }
            }
        }
        "codex-selfcheck-model" | "codex_selfcheck_model" => selfcheck_models::run_codex(),
        "codex-app-server" | "codex_app_server" | "test-app-server" | "test_app_server" => {
            match args.first() {
                Some(mode) => codex_app_server::run(mode),
                None => {
                    eprintln!("usage: botserver-tools codex-app-server <mode>");
                    1
                }
            }
        }
        "duplex-peer" | "duplex_peer" | "test-duplex-peer" | "test_peer_duplex" => {
            let mode = args.first().map(String::as_str).unwrap_or("");
            if mode.is_empty() {
                eprintln!("usage: botserver-tools duplex-peer <mode> [arg]");
                1
            } else {
                let arg = args.get(1).map(String::as_str).unwrap_or("");
                duplex_peer::run(mode, arg)
            }
        }
        "rootless-llama-server" | "rootless_llama_server" | "rootless-llama" => {
            rootless_llama::run(args)
        }
        "migrate-bot-config-to-vault" | "migrate_bot_config_to_vault" => migrate_vault::run(),
        other => {
            eprintln!("error: unrecognized subcommand '{other}'");
            eprint!("{HELP}");
            2
        }
    };
    ExitCode::from(code.clamp(0, 255) as u8)
}
