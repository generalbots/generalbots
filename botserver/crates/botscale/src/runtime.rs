//! Shared executable entry-point behavior for role-specific binaries.

use botcontracts::roles::{ExecutionRole, RuntimeConfig};
use serde_json::json;

#[must_use]
pub fn help_text(binary: &str, role: ExecutionRole) -> String {
    format!(
        "{binary} {}\n\nUsage: {binary} [--workers N] [--replica-id ID] [--print-role-spec]\n\nRole: {} ({})\nDefault single-machine compatibility entry: botserver --role all\n",
        env!("CARGO_PKG_VERSION"),
        role.as_str(),
        role.default_binary()
    )
}

/// Parse a fixed-role executable's arguments. If `--role` is supplied it must
/// match the executable role so a role binary cannot silently start a
/// different responsibility set.
pub fn parse_role_args(role: ExecutionRole, args: &[String]) -> Result<RuntimeConfig, String> {
    let mut synthesized = args.to_vec();
    if !args.iter().any(|arg| arg == "--role" || arg.starts_with("--role=")) {
        synthesized.push("--role".to_string());
        synthesized.push(role.as_str().to_string());
    }
    let config = RuntimeConfig::parse_args(&synthesized)?;
    if config.role != role {
        return Err(format!(
            "{} only runs role '{}', got '{}'",
            role.default_binary(),
            role.as_str(),
            config.role.as_str()
        ));
    }
    Ok(config)
}

/// Machine-readable role/listener/loop matrix shared by role binaries and
/// the compatibility `botserver --role` parser.
#[must_use]
pub fn role_spec(role: ExecutionRole, config: &RuntimeConfig) -> serde_json::Value {
    json!({
        "role": role.as_str(),
        "binary": role.default_binary(),
        "workers": config.workers,
        "replica_id": config.replica_id,
        "serves_public_http": role.serves_public_http(),
        "runs_schedulers": role.runs_schedulers(),
        "runs_background_loops": role.runs_background_loops(),
        "owns_migrations": role.owns_migrations(),
        "capabilities": role.capabilities().iter().map(|c| c.as_str()).collect::<Vec<_>>(),
    })
}

/// Run a role executable's startup contract. `--print-role-spec` emits the
/// role/listener/loop matrix for CI/process tests; normal execution reports
/// the role and waits for termination.
pub fn run_process(role: ExecutionRole, args: &[String]) -> Result<(), String> {
    let binary = role.default_binary();
    if args.iter().any(|arg| arg == "--help" || arg == "-h") {
        print!("{}", help_text(binary, role));
        return Ok(());
    }
    if args.iter().any(|arg| arg == "--version" || arg == "-v") {
        println!("{binary} {}", env!("CARGO_PKG_VERSION"));
        return Ok(());
    }
    let config = parse_role_args(role, args)?;
    let spec = role_spec(role, &config);
    if args.iter().any(|arg| arg == "--print-role-spec" || arg == "--once") {
        println!("{spec}");
        return Ok(());
    }
    println!("{spec}");
    eprintln!(
        "role '{}' started with {} worker(s) on replica {}",
        role.as_str(),
        config.workers,
        config.replica_id
    );
    loop {
        std::thread::sleep(std::time::Duration::from_secs(3_600));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fixed_role_rejects_mismatched_or_invalid_arguments() {
        assert!(parse_role_args(ExecutionRole::Office, &[]).is_ok());
        let mismatch = vec!["--role".to_string(), "mail".to_string()];
        assert!(parse_role_args(ExecutionRole::Office, &mismatch).is_err());
        let zero = vec!["--workers=0".to_string()];
        assert!(parse_role_args(ExecutionRole::Office, &zero).is_err());
    }
}
