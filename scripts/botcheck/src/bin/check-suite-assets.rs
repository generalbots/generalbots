use std::io;
use std::path::Path;
use std::process::ExitCode;

#[path = "suite_assets/checks.rs"]
mod checks;
#[path = "suite_assets/tree.rs"]
mod tree;

#[path = "suite_assets/regressions.rs"]
mod regressions;

#[cfg(test)]
#[path = "suite_assets/tests.rs"]
mod tests;
#[cfg(test)]
#[path = "suite_assets/chart_contracts.rs"]
mod chart_contracts;

const ROOT: &str = "botui/ui/suite";
const USAGE: &str =
    "Usage: check-suite-assets <reduced-motion|inline-handlers|duplicate-scripts|js-size|regressions>";

fn main() -> ExitCode {
    let mut args = std::env::args_os().skip(1);
    let command = args.next();
    let command = command.as_deref().and_then(std::ffi::OsStr::to_str);
    let stdout = io::stdout();
    let stderr = io::stderr();
    let mut out = stdout.lock();
    let mut err = stderr.lock();
    let relative_root = Path::new(ROOT);
    let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let repo_root = manifest_dir.join("../..");
    let checkout_root = repo_root.join(relative_root);

    let result = match (command, args.next()) {
        (Some("reduced-motion"), None) => checks::reduced_motion(&checkout_root, &mut out),
        (Some("inline-handlers"), None) => checks::inline_handlers(&checkout_root, &mut out),
        (Some("duplicate-scripts"), None) => checks::duplicate_scripts(relative_root, &mut out),
        (Some("js-size"), None) => checks::js_size(relative_root, &mut out, &mut err),
        (Some("regressions"), None) => regressions::check(&repo_root, &mut out),
        (Some("--help" | "-h"), None) => {
            drop(out);
            println!("{USAGE}");
            return ExitCode::SUCCESS;
        }
        _ => {
            drop(err);
            eprintln!("{USAGE}");
            return ExitCode::from(2);
        }
    };

    match result {
        Ok(status) => ExitCode::from(status),
        Err(error) => {
            drop(err);
            eprintln!("ERR: {error}");
            ExitCode::from(2)
        }
    }
}
