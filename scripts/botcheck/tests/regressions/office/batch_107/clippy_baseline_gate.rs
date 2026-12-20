use super::support::{
    between, count_matches, forbid_text, ordered, read, require_text, slice_from,
};

const BASELINE: &str = "botserver/clippy-baseline.toml";
const CLIPPY_SCRIPT: &str = "scripts/botcheck/src/bin/check-clippy-baseline.rs";
const RATCHET_SCRIPT: &str = "scripts/botcheck/src/bin/check-rust-error-ratchet.rs";
const CI: &str = ".github/workflows/ci.yml";

#[test]
fn clippy_baseline_documents_table_with_zero_ceilings() {
    let baseline = read(BASELINE);

    require_text(&baseline, "issue = 2543", "ratchet baseline file ships");
    require_text(&baseline, "[rules]", "textual [rules] table ships");
    require_text(&baseline, "[clippy]", "blocking [clippy] table ships");

    let header = between(
        &baseline,
        "# Blocking clippy baseline (issue #2543).",
        "[clippy]",
        "clippy baseline header",
    );
    require_text(
        &header,
        "Blocking clippy baseline (issue #2543).",
        "clippy header names #2543",
    );
    require_text(
        &header,
        "cargo clippy --message-format=json",
        "header documents the real diagnostic source",
    );
    require_text(
        &header,
        "not textual proxies",
        "header distinguishes clippy from [rules] proxies",
    );
    require_text(
        &header,
        "non-test production files under `botserver/src` and",
        "header scopes to production files",
    );
    require_text(
        &header,
        "Shrink-only: lower a number after fixing sites; never raise one by hand.",
        "header documents the shrink-only rule",
    );

    let clippy = slice_from(&baseline, "[clippy]", "clippy table");
    require_text(&clippy, "unwrap_used = 0", "unwrap_used ceiling is zero");
    require_text(&clippy, "expect_used = 0", "expect_used ceiling is zero");
    require_text(&clippy, "panic = 0", "panic ceiling is zero");
    assert_eq!(
        count_matches(&clippy, "unwrap_used"),
        1,
        "unwrap_used declared exactly once in [clippy]"
    );
    assert_eq!(
        count_matches(&clippy, "expect_used"),
        1,
        "expect_used declared exactly once in [clippy]"
    );
    assert_eq!(
        count_matches(&clippy, "panic"),
        1,
        "panic declared exactly once in [clippy]"
    );
    forbid_text(
        &clippy,
        "unwrap_used = 1",
        "unwrap_used must never be raised by hand",
    );
    forbid_text(
        &clippy,
        "expect_used = 1",
        "expect_used must never be raised by hand",
    );
}

#[test]
fn baseline_writer_preserves_unknown_sections_and_double_regeneration_self_test_is_wired() {
    // Legacy JS asserted these helpers in scripts/check_rust_error_ratchet.py
    // and scripts/check_clippy_baseline.py. #2543 migrated both guards into
    // scripts/botcheck Rust binaries; check the current equivalents.
    let ratchet = read(RATCHET_SCRIPT);
    let clippy = read(CLIPPY_SCRIPT);

    require_text(
        &ratchet,
        "fn extract_unknown_sections(raw: &str)",
        "section extractor ships",
    );
    require_text(
        &ratchet,
        "fn self_test_preservation(checker: &mut Checker)",
        "preservation self-test helper ships",
    );
    require_text(&ratchet, "fn write_baseline(", "ratchet write_baseline ships");
    require_text(
        &clippy,
        "fn normalize_rel(",
        "clippy checker keeps normalize_rel",
    );

    let writer = between(&ratchet, "fn write_baseline(", "fn show_top(", "write_baseline");
    require_text(
        &writer,
        "extract_unknown_sections(&raw)",
        "write_baseline extracts unknown sections",
    );
    require_text(
        &writer,
        "fs::write(path, content)",
        "write_baseline writes the regenerated content",
    );
    ordered(
        &writer,
        "extract_unknown_sections(&raw)",
        "fs::write(path, content)",
        "unknown sections must be captured before the file is rewritten",
    );

    require_text(
        &ratchet,
        "self_test_history(&mut checker);",
        "history self-test is wired into the ratchet",
    );
    require_text(
        &ratchet,
        "self_test_preservation(&mut checker);",
        "preservation self-test is wired into the ratchet self-test",
    );

    let preservation = between(
        &ratchet,
        "fn self_test_preservation(checker: &mut Checker)",
        "fn self_test(patterns: &Regexes)",
        "preservation self-test",
    );
    require_text(
        &preservation,
        "for generation in 1..=2 {",
        "preservation is tested over two regenerations",
    );
    require_text(
        &preservation,
        "write_baseline(&path, &totals, &per_file)",
        "self-test regenerates the baseline",
    );
    require_text(
        &preservation,
        "\\n# doc for clippy\\n[clippy]\\nunwrap_used = 0",
        "self-test appends a documented [clippy] table",
    );
    require_text(
        &preservation,
        "regeneration #{generation} preserves [clippy] and its comment",
        "each regeneration asserts [clippy] survival",
    );
    require_text(
        &preservation,
        "raw.contains(\"# doc for clippy\")",
        "each regeneration asserts the comment survives",
    );
    require_text(
        &preservation,
        "keeps [rules]",
        "each regeneration asserts generated [rules] survive",
    );
}

#[test]
fn ci_clippy_baseline_job_pipes_clippy_json_into_checker_and_runs_self_tests() {
    // Legacy JS asserted the Python checkers and the old clippy invocation.
    // #2543 moved the checkers to cargo run and dropped botdevice from the
    // workspace (it is excluded at the workspace root).
    let ci = read(CI);

    require_text(
        &ci,
        "name: Clippy error-handling baseline (#2543)",
        "clippy-baseline job ships in CI",
    );
    let job = between(&ci, "  clippy-baseline:\n", "  reindex:\n", "clippy-baseline job");

    require_text(
        &job,
        "name: Clippy error-handling baseline (#2543)",
        "job name is present in its own span",
    );
    require_text(
        &job,
        "cache-scope: clippy-baseline",
        "job uses the clippy-baseline cache scope",
    );
    require_text(
        &job,
        "cargo clippy --workspace --exclude botapp",
        "clippy runs over the workspace excluding botapp",
    );
    require_text(
        &job,
        "--message-format=json > /tmp/clippy-baseline.json 2>/tmp/clippy-baseline.err",
        "clippy JSON diagnostics are written to the baseline JSON file",
    );
    require_text(
        &job,
        "cargo run --locked --quiet --manifest-path scripts/botcheck/Cargo.toml --no-default-features --features tools --bin check-clippy-baseline -- /tmp/clippy-baseline.json",
        "the checker consumes the clippy JSON file",
    );
    ordered(
        &job,
        "--message-format=json > /tmp/clippy-baseline.json",
        "--bin check-clippy-baseline -- /tmp/clippy-baseline.json",
        "JSON must be produced before the baseline checker reads it",
    );

    require_text(
        &ci,
        "cargo run --locked --quiet --manifest-path scripts/botcheck/Cargo.toml --no-default-features --features tools --bin check-rust-error-ratchet -- --self-test",
        "ratchet self-test is wired into CI",
    );
    require_text(
        &ci,
        " --bin check-rust-error-ratchet\n",
        "ratchet production check is wired into CI",
    );
}
