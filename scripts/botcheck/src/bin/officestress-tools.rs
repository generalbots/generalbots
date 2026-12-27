//! Rust port of `bottest/tools/officestress/*` (#2531).
//!
//! Subcommands:
//!   officestress [officestress generator flags]   — synthetic corpus generator
//!   measure [os_measure flags]                    — load-stress measurement harness
//!   q04 [--self-test|--plan|--run|--gate]         — Rust Office workload/budget contract
//!   self-test                                     — all offline self-tests

#[path = "officestress_tools/builders.rs"]
mod builders;
#[path = "officestress_tools/generator.rs"]
mod generator;
#[path = "officestress_tools/matrix.rs"]
mod matrix;
#[path = "officestress_tools/measure.rs"]
mod measure;
#[path = "officestress_tools/profiles.rs"]
mod profiles;
#[path = "officestress_tools/q04.rs"]
mod q04;
#[path = "officestress_tools/rng.rs"]
mod rng;
#[path = "officestress_tools/runner.rs"]
mod runner;
#[path = "officestress_tools/selftest.rs"]
mod selftest;
#[path = "officestress_tools/zip.rs"]
mod zip;

use std::env;
use std::process::ExitCode;

const HELP: &str = "usage: officestress-tools <subcommand> [options]\n\
\n\
subcommands:\n\
  officestress | generator | corpus   synthetic Office corpus generator (officestress.py)\n\
  measure | os-measure | stress       load-stress measurement/gate harness (os_measure.py)\n\
  q04                                 Rust Office workload/budget plan and measurement gate (#4718)\n\
  self-test                           run all offline self-tests\n";

fn run_measure(argv: &[String]) -> i32 {
    let args = match measure::parse_args(argv) {
        Ok(args) => args,
        Err(error) => {
            eprintln!("usage: officestress-tools measure [options]");
            eprintln!("error: {error}");
            return 2;
        }
    };
    let mut args = args;
    if args.soak {
        args.mode = "soak".to_string();
    }
    if args.self_test {
        let harness_code = selftest::run();
        let q04_code = q04::self_test();
        return if harness_code == 0 && q04_code == 0 { 0 } else { 1 };
    }
    if args.gate {
        return measure::gate_mode(&args, true);
    }
    measure::run_mode(&args, true)
}

fn main() -> ExitCode {
    let argv: Vec<String> = env::args().skip(1).collect();
    let Some(command) = argv.first() else {
        eprint!("{HELP}");
        return ExitCode::from(2);
    };
    let rest = &argv[1..];
    let code = match command.as_str() {
        "-h" | "--help" | "help" => {
            print!("{HELP}");
            0
        }
        "officestress" | "generator" | "generate" | "corpus" => generator::run_cli(rest),
        "measure" | "os-measure" | "stress" => run_measure(rest),
        "q04" => q04::run_cli(rest),
        "self-test" | "selftest" | "self_test" | "--self-test" => {
            let generator_code = generator::self_test();
            let harness_code = selftest::run();
            let q04_code = q04::self_test();
            if generator_code == 0 && harness_code == 0 && q04_code == 0 {
                0
            } else {
                1
            }
        }
        other if other.starts_with("--") => {
            let measure_flags = [
                "--run",
                "--gate",
                "--report",
                "--case",
                "--profile",
                "--mode",
                "--soak",
                "--cycles",
                "--timeout",
                "--workload-cmd",
                "--server-pid",
                "--no-time",
                "--observations",
                "--baseline",
                "--require-runtime",
                "--json",
            ];
            let is_measure = argv.iter().any(|arg| {
                let key = arg.split('=').next().unwrap_or("");
                measure_flags.contains(&key)
            });
            if is_measure {
                run_measure(&argv)
            } else {
                generator::run_cli(&argv)
            }
        }
        other => {
            eprintln!("error: unrecognized subcommand '{other}'");
            eprint!("{HELP}");
            2
        }
    };
    ExitCode::from(code.clamp(0, 255) as u8)
}
