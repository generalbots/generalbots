//! xrm-tools: Rust port of the legacy XRM importer and integrity CLIs.
//!
//! Subcommands mirror the Python entry scripts:
//!   import-campaigns, import-entities, import-finance, import-forms,
//!   import-okr, import-people, validate-integrity.

#[path = "xrm_tools/mod.rs"]
mod xrm_tools;

fn usage() {
    println!("usage: xrm-tools <command> [options]");
    println!();
    println!("commands:");
    println!("  import-campaigns   import_campaigns.py");
    println!("  import-entities    import_entities.py");
    println!("  import-finance     import_finance.py");
    println!("  import-forms       import_forms.py");
    println!("  import-okr         import_okr.py");
    println!("  import-people      import_people.py");
    println!("  validate-integrity validate_integrity.py");
}

fn main() {
    let args: Vec<String> = std::env::args_os()
        .skip(1)
        .map(|value| value.to_string_lossy().into_owned())
        .collect();
    let command = match args.first() {
        Some(value) => value.clone(),
        None => {
            usage();
            std::process::exit(2);
        }
    };
    if command == "--help" || command == "-h" || command == "help" {
        usage();
        std::process::exit(0);
    }
    let normalized = command.replace('_', "-");
    let rest = if args.len() > 1 { &args[1..] } else { &args[0..0] };
    let code = match normalized.as_str() {
        "import-campaigns" | "campaigns" => xrm_tools::import_campaigns::main_cli(rest),
        "import-entities" | "entities" => xrm_tools::import_entities::main_cli(rest),
        "import-finance" | "finance" => xrm_tools::import_finance::main_cli(rest),
        "import-forms" | "forms" => xrm_tools::import_forms::main_cli(rest),
        "import-okr" | "okr" => xrm_tools::import_okr::main_cli(rest),
        "import-people" | "people" => xrm_tools::import_people::main_cli(rest),
        "validate-integrity" | "validate" => xrm_tools::validate_integrity::main_cli(rest),
        other => {
            eprintln!("xrm-tools: error: unknown command: {other}");
            usage();
            2
        }
    };
    std::process::exit(code);
}
