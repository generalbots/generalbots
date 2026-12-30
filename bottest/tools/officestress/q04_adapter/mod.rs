//! Real workload adapter for the Q04 Rust Office measurement harness (#4718).
//!
//! Drives the existing Docs, Sheets and Slides libraries over a fixture and
//! emits the seven numeric sample fields plus the boolean `fallback_used`
//! provenance flag the `officestress-tools q04` runner reads from
//! `{sample_file}`. `peak_rss_bytes` is measured by the harness from this
//! process; nothing here invents or declares measurements.

mod args;
mod docs;
mod metrics;
mod probe;
mod sample;
mod sheets;
mod slides;

use args::Args;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Arc;

pub(crate) fn run(argv: Vec<String>) -> ExitCode {
    match run_inner(argv) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("office_q04_adapter: {error}");
            ExitCode::from(2)
        }
    }
}

fn run_inner(argv: Vec<String>) -> Result<(), String> {
    let args = Args::parse(&argv)?;
    let fixture_path = PathBuf::from(&args.fixture);
    let bytes = fs::read(&fixture_path)
        .map_err(|error| format!("read fixture {}: {error}", fixture_path.display()))?;
    if bytes.is_empty() {
        return Err("fixture is empty".to_string());
    }
    let input = Arc::new(bytes);
    let fixture_name = fixture_path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("fixture");
    let metrics = match args.app.as_str() {
        "docs" => docs::run(&input)?,
        "sheets" => sheets::run(&input, fixture_name)?,
        "slides" => slides::run(&input)?,
        other => return Err(format!("unsupported app '{other}'")),
    };
    sample::write(Path::new(&args.sample_file), &metrics)
}
