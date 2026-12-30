//! Offline Rust port of the #3721/#3727 Office lifecycle, corpus and readiness tools.
//!
//! Subcommands use the Python script stem:
//!   office_key_lifecycle_3721   (also the helper-module stems)
//!   office_largefile_corpus
//!   office_readiness_3727
//!   office_readiness_ci_receipt

#[path = "office_tools/codec.rs"]
mod codec;
#[path = "office_tools/core.rs"]
mod core;
#[path = "office_tools/crypto.rs"]
mod crypto;
#[path = "office_tools/drill.rs"]
mod drill;
#[path = "office_tools/largefile.rs"]
mod largefile;
#[path = "office_tools/lifecycle.rs"]
mod lifecycle;
#[path = "office_tools/readiness.rs"]
mod readiness;
#[path = "office_tools/readiness_ci.rs"]
mod readiness_ci;
#[path = "office_tools/readiness_eval.rs"]
mod readiness_eval;
#[path = "office_tools/readiness_manifest.rs"]
mod readiness_manifest;
#[path = "office_tools/readiness_yaml.rs"]
mod readiness_yaml;
#[path = "office_tools/report.rs"]
mod report;
#[path = "office_tools/shape.rs"]
mod shape;
#[path = "office_tools/validate.rs"]
mod validate;
#[path = "office_tools/vault.rs"]
mod vault;

#[cfg(test)]
#[path = "office_tools/tests_common.rs"]
mod tests_common;
#[cfg(test)]
#[path = "office_tools/tests_lifecycle.rs"]
mod tests_lifecycle;
#[cfg(test)]
#[path = "office_tools/tests_report.rs"]
mod tests_report;
#[cfg(test)]
#[path = "office_tools/tests_readiness.rs"]
mod tests_readiness;
#[cfg(test)]
#[path = "office_tools/tests_classification.rs"]
mod tests_classification;
#[cfg(test)]
#[path = "office_tools/tests_largefile.rs"]
mod tests_largefile;
#[cfg(test)]
#[path = "office_tools/tests_shape.rs"]
mod tests_shape;

use std::env;
use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    let code = match args.first().map(String::as_str) {
        Some(
            "office_key_lifecycle_3721"
            | "office_key_lifecycle_core"
            | "office_key_lifecycle_drill"
            | "office_key_lifecycle_lifecycle"
            | "office_key_lifecycle_report"
            | "office_key_lifecycle_validate"
            | "office_key_lifecycle_vault",
        ) => report::lifecycle_cli(&args[1..]),
        Some("office_largefile_corpus") => largefile::cli(&args[1..]),
        Some("office_readiness_3727") => readiness::cli(&args[1..]),
        Some("office_readiness_ci_receipt") => readiness_ci::ci_receipt_cli(&args[1..]),
        Some("office_shape_text" | "office_text_shape") => shape::cli(&args[1..]),
        Some("test_office_key_lifecycle_3721") => {
            println!("test_office_key_lifecycle_3721 is compiled as #[cfg(test)] tests; run cargo test --bin office-tools");
            0
        }
        Some("test_office_key_lifecycle_3721_report") => {
            println!("test_office_key_lifecycle_3721_report is compiled as #[cfg(test)] tests; run cargo test --bin office-tools");
            0
        }
        Some("test_office_readiness_3727") => {
            println!("test_office_readiness_3727 is compiled as #[cfg(test)] tests; run cargo test --bin office-tools");
            0
        }
        Some("test_artifact_classification_3718") => {
            println!("test_artifact_classification_3718 is compiled as #[cfg(test)] tests; run cargo test --bin office-tools");
            0
        }
        _ => {
            eprintln!(
                "usage: office-tools <office_key_lifecycle_3721|office_largefile_corpus|office_readiness_3727|office_readiness_ci_receipt|office_shape_text> [args...]"
            );
            2
        }
    };
    ExitCode::from(code as u8)
}
