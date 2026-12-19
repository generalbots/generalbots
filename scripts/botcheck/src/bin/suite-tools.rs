//! Ports of suite audit, desktop, ISO 27001, Vault and HTML guard tools.
//! Subcommands are named after each Python script stem.

#[path = "suite_tools/app_404.rs"]
mod app_404;
#[path = "suite_tools/build_novnc.rs"]
mod build_novnc;
#[path = "suite_tools/cdp.rs"]
mod cdp;
#[path = "suite_tools/chat_vm_pdf.rs"]
mod chat_vm_pdf;
#[path = "suite_tools/dead_button.rs"]
mod dead_button;
#[path = "suite_tools/explorer_browser.rs"]
mod explorer_browser;
#[path = "suite_tools/iso.rs"]
mod iso;
#[path = "suite_tools/recovered_content.rs"]
mod recovered_content;
#[path = "suite_tools/smoke.rs"]
mod smoke;
#[path = "suite_tools/suite_data_scope.rs"]
mod suite_data_scope;
#[path = "suite_tools/suite_html_guard.rs"]
mod suite_html_guard;
#[path = "suite_tools/vault_import.rs"]
mod vault_import;

#[cfg(test)]
#[path = "suite_tools/html_tests.rs"]
mod html_tests;
#[cfg(test)]
#[path = "suite_tools/vault_tests.rs"]
mod vault_tests;
#[cfg(test)]
#[path = "suite_tools/goals_4217_tests.rs"]
mod goals_4217_tests;
#[cfg(test)]
#[path = "suite_tools/goals_4294_tests.rs"]
mod goals_4294_tests;
#[cfg(test)]
#[path = "suite_tools/qa_4357_4361_tests.rs"]
mod qa_4357_4361_tests;
#[cfg(test)]
#[path = "suite_tools/issue_4433_preview_isolation_tests.rs"]
mod issue_4433_preview_isolation_tests;

use std::env;
use std::process::ExitCode;

fn usage() {
    println!(
        "Usage: suite-tools <subcommand> [args]\n\
         Subcommands: app-404-smoke, cdp_client, dead-button-audit, smoke_events, \
         build-novnc, chat-vm-pdf-uat, issue_3728_explorer_browser, index_rules, \
         publication_rules, self_test, import_credentials, \
         test_vault_import_credentials, test_check_recovered_content, \
         test_suite_html_guard, suite_html_guard, suite_data_scope_check, __init__"
    );
}

fn dispatch(command: &str, args: &[String]) -> i32 {
    match command {
        "app-404-smoke" | "app_404_smoke" => app_404::run(args),
        "cdp_client" | "cdp-client" => cdp::run(args),
        "dead-button-audit" | "dead_button_audit" => dead_button::run(args),
        "smoke_events" | "smoke-events" => smoke::run(args),
        "build-novnc" | "build_novnc" => build_novnc::run(args),
        "chat-vm-pdf-uat" | "chat_vm_pdf_uat" => chat_vm_pdf::run(args),
        "issue_3728_explorer_browser" | "issue-3728-explorer-browser" => {
            explorer_browser::run(args)
        }
        "__init__" | "iso27001_init" => 0,
        "index_rules" | "index-rules" => iso::run_index_rules(args),
        "publication_rules" | "publication-rules" => iso::run_publication_rules(args),
        "self_test" | "iso27001_self_test" | "self-test" => iso::run_self_test(),
        "check_iso27001_assurance" | "check-iso27001-assurance" => iso::run_cli(args),
        "import_credentials" | "import-credentials" => vault_import::run_command(args),
        "test_vault_import_credentials" | "test-vault-import-credentials" => {
            vault_import::run_test_mode()
        }
        "test_check_recovered_content" | "test-check-recovered-content" => {
            recovered_content::run_cli(&["--self-test".to_string()])
        }
        "test_suite_html_guard" | "test-suite-html-guard" => {
            suite_html_guard::run_test_mode()
        }
        "suite_html_guard" | "suite-html-guard" => suite_html_guard::run(args),
        "suite_data_scope_check" | "suite-data-scope-check" => suite_data_scope::run(args),
        _ => {
            eprintln!("suite-tools: unknown subcommand '{command}'");
            usage();
            2
        }
    }
}

fn main() -> ExitCode {
    let mut raw = env::args().skip(1);
    let Some(command) = raw.next() else {
        usage();
        return ExitCode::from(2);
    };
    if command == "-h" || command == "--help" {
        usage();
        return ExitCode::SUCCESS;
    }
    let args: Vec<String> = raw.collect();
    let code = dispatch(&command, &args);
    ExitCode::from(u8::try_from(code).unwrap_or(1))
}
