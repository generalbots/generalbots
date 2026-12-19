//! Rust port of the CI tool scripts:
//! ci_run_status.py, mock_llm.py, ci-mock-zitadel.py, ci-suite-account.py,
//! gate_selftests.py.

#[path = "ci_tools/ci_mock_zitadel.rs"]
mod ci_mock_zitadel;
#[path = "ci_tools/ci_run_status.rs"]
mod ci_run_status;
#[path = "ci_tools/ci_suite_account.rs"]
mod ci_suite_account;
#[path = "ci_tools/gate_selftests.rs"]
mod gate_selftests;
#[path = "ci_tools/http_server.rs"]
mod http_server;
#[path = "ci_tools/mock_llm.rs"]
mod mock_llm;
#[path = "ci_tools/util.rs"]
mod util;

use std::env;
use std::process::ExitCode;

fn usage() {
    eprintln!(
        "usage: ci-tools <command> [args...]\n\ncommands:\n  ci_run_status\n  mock_llm\n  ci-mock-zitadel\n  ci-suite-account\n  gate_selftests"
    );
}

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    let Some(command) = args.first() else {
        usage();
        return ExitCode::from(2);
    };
    let rest = &args[1..];
    match command.as_str() {
        "ci_run_status" | "ci-run-status" => ci_run_status::main(rest),
        "mock_llm" | "mock-llm" => mock_llm::main(rest),
        "ci-mock-zitadel" | "ci_mock_zitadel" => ci_mock_zitadel::main(),
        "ci-suite-account" | "ci_suite_account" => ci_suite_account::main(rest),
        "gate_selftests" | "gate-selftests" => gate_selftests::main(rest),
        "-h" | "--help" => {
            usage();
            ExitCode::SUCCESS
        }
        other => {
            usage();
            eprintln!("ci-tools: unknown command `{other}`");
            ExitCode::from(2)
        }
    }
}
