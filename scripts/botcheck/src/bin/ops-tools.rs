#[path = "ops_tools/util.rs"]
mod util;
#[path = "ops_tools/prod.rs"]
mod prod;
#[path = "ops_tools/prod_evidence.rs"]
mod prod_evidence;
#[path = "ops_tools/prod_receipt.rs"]
mod prod_receipt;
#[path = "ops_tools/prod_receipt_eval.rs"]
mod prod_receipt_eval;
#[path = "ops_tools/prod_summary.rs"]
mod prod_summary;
#[path = "ops_tools/prod_tests.rs"]
mod prod_tests;
#[path = "ops_tools/prod_tests_extra.rs"]
mod prod_tests_extra;
#[path = "ops_tools/capacity.rs"]
mod capacity;
#[path = "ops_tools/release_chain.rs"]
mod release_chain;
#[path = "ops_tools/verify_release.rs"]
mod verify_release;
#[path = "ops_tools/release_evidence/mod.rs"]
mod release_evidence;
#[path = "ops_tools/stage_windows.rs"]
mod stage_windows;
#[path = "ops_tools/routes.rs"]
mod routes;
#[path = "ops_tools/app_contracts.rs"]
mod app_contracts;
#[path = "ops_tools/surfaces.rs"]
mod surfaces;
#[path = "ops_tools/soak_llm.rs"]
mod soak_llm;
#[path = "ops_tools/soak_gate.rs"]
mod soak_gate;
#[path = "ops_tools/audit_report.rs"]
mod audit_report;
#[path = "ops_tools/config_audit.rs"]
mod config_audit;
#[path = "ops_tools/error_budget.rs"]
mod error_budget;
#[path = "ops_tools/identity_secrets.rs"]
mod identity_secrets;

use std::env;
use std::process::ExitCode;

fn usage() -> String {
    [
        "ops-tools: Rust ports of the repository operations tools",
        "",
        "Usage: ops-tools <subcommand> [args...]",
        "",
        "Subcommands:",
        "  prod_readiness               production-readiness gate runner",
        "  prod_readiness_gates         production-readiness gate registry",
        "  prod_readiness_receipt       write an allowlisted production-readiness receipt",
        "  capacity_envelope            vertical-capacity envelope",
        "  capacity_limits              enforced capacity limit reader",
        "  release_supply_chain         SLSA provenance / release chain verifier",
        "  stage_windows_installers     stage/check the Windows offline installer cache",
        "  verify_release_artifact      promotion gate for staged release artifacts",
        "  release_evidence             per-asset release evidence fixture validator (#4166)",
        "  readiness_route_drill        offline readiness route drill",
        "  route_contract_status        status-aware route contract self-test",
        "  smoke_app_surfaces           app surface smoke and contract check",
        "  soak_gate                    soak/smoke vertical envelope gate",
        "  soak_llm_admission           local LLM permit-leak soak",
        "  audit-report                 RustSec advisory report / deny.toml staleness",
        "  audit_config_csv_migration   config.csv fleet inventory audit",
        "  check-error-budget           error-handling debt scanner",
        "  check-identity-secrets       identity and Vault/JWT secret guard",
    ]
    .join("\n")
}

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    if args.is_empty() {
        eprintln!("{}", usage());
        return ExitCode::from(2);
    }
    let command = args[0].as_str();
    let rest: Vec<String> = args.iter().skip(1).cloned().collect();
    let code = match command {
        "prod_readiness" => prod::prod_readiness_main(rest),
        "prod_readiness_gates" => prod::prod_readiness_gates_main(rest),
        "prod_readiness_receipt" => prod::prod_readiness_receipt_main(rest),
        "capacity_envelope" => capacity::capacity_envelope_main(rest),
        "capacity_limits" => capacity::capacity_limits_main(rest),
        "release_supply_chain" => release_chain::release_supply_chain_main(rest),
        "stage_windows_installers" => stage_windows::stage_windows_installers_main(rest),
        "verify_release_artifact" => verify_release::verify_release_artifact_main(rest),
        "release_evidence" => release_evidence::release_evidence_main(rest),
        "readiness_route_drill" => routes::readiness_route_drill_main(rest),
        "route_contract_status" => routes::route_contract_status_main(rest),
        "smoke_app_surfaces" => surfaces::smoke_app_surfaces_main(rest),
        "soak_gate" => soak_gate::soak_gate_main(rest),
        "soak_llm_admission" => soak_llm::soak_llm_admission_main(rest),
        "audit-report" => audit_report::audit_report_main(rest),
        "audit_config_csv_migration" => config_audit::audit_config_csv_migration_main(rest),
        "check-error-budget" => error_budget::check_error_budget_main(rest),
        "check-identity-secrets" => identity_secrets::check_identity_secrets_main(rest),
        "-h" | "--help" | "help" => {
            println!("{}", usage());
            0
        }
        _ => {
            eprintln!("ops-tools: unknown subcommand '{}'", command);
            eprintln!("{}", usage());
            2
        }
    };
    let byte = if (0..=255).contains(&code) { code as u8 } else { 1 };
    ExitCode::from(byte)
}
