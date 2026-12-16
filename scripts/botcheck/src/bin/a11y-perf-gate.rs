//! Audit the served suite with Lighthouse, then check its rendered main landmark.

#[path = "a11y_perf_gate/browser.rs"]
mod browser;
#[path = "a11y_perf_gate/report.rs"]
mod report;
#[cfg(test)]
#[path = "a11y_perf_gate/tests.rs"]
mod tests;

use std::env;
use std::fs;
use std::process::ExitCode;
use url::Url;

const DEFAULT_URL: &str = "http://127.0.0.1:3000/suite/desktop.html";

fn run() -> Result<bool, String> {
    let args: Vec<_> = env::args_os().skip(1).collect();
    if args.iter().any(|arg| arg == "--help" || arg == "-h") {
        println!("Usage: a11y-perf-gate [URL] [--require-desktop]");
        println!(
            "Set GB_CDP_URL (or CDP_URL) for a running Chromium, or CHROME_PATH for an installed Chromium."
        );
        return Ok(true);
    }
    let require_desktop = args.iter().any(|arg| arg == "--require-desktop");
    let url = args
        .iter()
        .find(|arg| !arg.to_string_lossy().starts_with("--"))
        .map_or(Ok(DEFAULT_URL), |arg| {
            arg.to_str().ok_or("invalid URL encoding")
        })?;
    let requested = Url::parse(url).map_err(|error| format!("invalid audit URL: {error}"))?;
    let browser = browser::Browser::discover()?;
    let files = browser::AuditFiles::new(env::var("A11Y_KEEP_REPORT").as_deref() == Ok("1"))
        .map_err(|error| format!("cannot create audit directory: {error}"))?;
    let report_path = files.report_path();
    browser.audit(url, &report_path)?;

    let file = fs::File::open(&report_path)
        .map_err(|error| format!("cannot open Lighthouse report: {error}"))?;
    let report: report::Report = serde_json::from_reader(file)
        .map_err(|error| format!("invalid Lighthouse report: {error}"))?;
    if files.keep_report() {
        println!("lighthouse report kept at {}", report_path.display());
    }

    let final_url = report.final_url()?;
    let main_landmarks = browser
        .dump_dom(final_url.as_str(), &files.dom_path())
        .and_then(|dom| report::count_main_landmarks(&dom).ok());
    let result = report.evaluate(&requested, &final_url, require_desktop, main_landmarks);
    result.print();
    Ok(result.passed())
}

fn main() -> ExitCode {
    match run() {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}
