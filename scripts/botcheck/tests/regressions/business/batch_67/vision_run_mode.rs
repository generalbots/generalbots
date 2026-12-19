//! Port of `issue_3957_vision_run_mode_offline.js`.
//!
//! The JavaScript script is a static guard over the shipped vision.js file.

use super::common::{read_text, Checks};
use regex::Regex;
use std::path::Path;

fn flatten_newlines(source: &str) -> String {
    match Regex::new(r"\n\s*") {
        Ok(re) => re.replace_all(source, " ").into_owned(),
        Err(_) => source.to_string(),
    }
}

pub fn run(root: &Path, checks: &mut Checks) {
    let source = read_text(root, "botui/ui/suite/vision/vision.js");
    let flat = flatten_newlines(&source);

    checks.matches_in(
        &flat,
        r#"function uploadHeaders\(json\).*?security\.getCsrfToken\(\).*?document\.cookie\.match.*?csrf_token=.*?headers\["X-CSRF-Token"\] = token"#,
        "standalone Vision can echo the CSRF nonce without a desktop interceptor",
    );
    for endpoint in ["analyze", "layout/parse"] {
        checks.matches_in(
            &flat,
            &format!(r#"fetch\(API_BASE \+ "/{endpoint}", \{{ method: "POST", mode: "same-origin", headers: uploadHeaders\(true\)"#),
            "JSON analysis and layout POSTs use same-origin upload headers",
        );
    }
    checks.matches_in(
        &flat,
        r#"fetch\(BARCODE_API, \{ method: "POST", mode: "same-origin", headers: uploadHeaders\(false\), body: barcodeBody"#,
        "barcode upload preserves the browser-generated multipart boundary",
    );

    checks.matches_in(
        &source,
        r"runTab:\s*null",
        "the view tracks the mode that owns the current run",
    );
    checks.matches_in(
        &source,
        r"async function analyzeImage\(file, mode\)",
        "analysis receives its mode explicitly",
    );
    checks.matches_in(
        &source,
        r"var request = \{ token: token, file: file, tab: mode \|\| state\.tab \}",
        "the request binds the mode at submit time",
    );
    checks.matches_in(
        &flat,
        r"request\.file === state\.file &&\s*state\.reviewId === null",
        "the completion guard no longer compares the live tab",
    );
    checks.matches_in(
        &source,
        r"tabLabel\(request\.tab\)",
        "the result heading names the request mode",
    );
    checks.matches_in(
        &source,
        r"state\.runTab = item\.kind",
        "a reviewed record adopts its own kind for Back",
    );
    checks.matches_in(
        &source,
        r"state\.uploadRunTab = state\.runTab",
        "reviewing keeps the upload run's own mode",
    );
    checks.matches_in(
        &source,
        r"state\.runTab = state\.uploadRunTab \|\| state\.tab",
        "Back restores the upload run's mode, not the reviewed record's",
    );
    checks.matches_in(
        &source,
        r"processQueue\(queueToken, mode, startIndex\)",
        "the queue carries one mode across files",
    );
    checks.matches_in(
        &source,
        r"enqueueFiles\(files, mode\)",
        "the batch captures its mode",
    );
    checks.matches_in(
        &source,
        r#"clearProgress\.classList\.remove\("active"\)"#,
        "Clear stops the progress bar",
    );
}
