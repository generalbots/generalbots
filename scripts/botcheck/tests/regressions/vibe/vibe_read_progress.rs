//! Offline botcheck regression for #4456: repeated unchanged file discovery
//! must be bounded with an actionable stop reason, a real intervening edit
//! must reset that progress, the write/read-back fixture must preserve the
//! exact document title/heading with one mutation and a workspace review, and
//! CI must execute the deterministic agent-loop fixtures.

#![cfg(any(
    feature = "runner",
    feature = "site",
    feature = "tools",
    feature = "audit"
))]

use std::fs;
use std::path::{Path, PathBuf};

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
}

fn read_repo(relative: &str) -> String {
    let path = repo_root().join(relative);
    fs::read_to_string(&path)
        .unwrap_or_else(|error| panic!("read {}: {error}", path.display()))
}

fn assert_contains(source: &str, needle: &str, label: &str) {
    assert!(
        source.contains(needle),
        "{label}: missing `{needle}`"
    );
}

#[test]
fn agent_loop_read_progress_is_bounded_and_actionable() {
    let progress = read_repo("botserver/crates/botvibe/src/agent_loop/read_progress.rs");
    assert_contains(&progress, "const MAX_REDUNDANT_TURNS: u8 = 3;", "repeat bound");
    assert_contains(
        &progress,
        "\"file/list\" | \"file/read\" | \"file/exists\"",
        "read-only operation set",
    );
    assert_contains(
        &progress,
        "self.redundant_turns >= MAX_REDUNDANT_TURNS",
        "bounded consecutive redundant turns",
    );
    assert_contains(
        &progress,
        "self.seen.clear();",
        "edits/tool changes reset progress",
    );

    let llm_run = read_repo("botserver/crates/botvibe/src/agent_loop/llm_run.rs");
    assert_contains(
        &llm_run,
        "read_progress.stalled(&run.tool_calls[calls_before_turn..])",
        "loop consults read progress",
    );
    assert_contains(
        &llm_run,
        "The agent stopped after three turns repeating unchanged file reads. Review the workspace and retry with the specific remaining task.",
        "actionable stop reason",
    );

    let fixture = read_repo("botserver/crates/botvibe/src/agent_loop/model_fixture.rs");
    assert_contains(
        &fixture,
        "TcpListener::bind(\"127.0.0.1:0\")",
        "loopback deterministic model fixture",
    );
    let timeout = fixture
        .lines()
        .find_map(|line| {
            line.trim()
                .strip_prefix("timeout_seconds:")
                .and_then(|value| value.trim().trim_end_matches(',').parse::<u64>().ok())
        })
        .expect("fixture timeout_seconds literal");
    assert!(
        timeout > 45,
        "fixture timeout {timeout}s must exceed LLM_REQUEST_TIMEOUT_SECS (45s)"
    );
}

#[test]
fn deterministic_agent_loop_fixtures_cover_all_acceptance_scenarios() {
    let tests = read_repo("botserver/crates/botvibe/src/agent_loop/read_progress_tests.rs");
    for name in [
        "repeated_unchanged_listing_stops_bounded_with_actionable_reason",
        "intervening_file_edit_is_observed_through_a_loop_turn",
        "write_readback_fixture_preserves_title_heading_single_change_and_review",
        "deterministic_comparison_reports_samples_median_slowest_turns_repeats_and_preview",
    ] {
        assert_contains(
            &tests,
            &format!("async fn {name}("),
            "deterministic fixture test",
        );
    }
    assert_contains(&tests, "VibeRunState::Failed", "truthful failed status");
    assert_contains(&tests, "VibeRunState::Completed", "truthful completed status");
    assert_contains(&tests, "pending_main_responses, 2", "bounded model turns");
    assert_contains(&tests, "verify_calls, 1", "workspace review still runs");
    assert_contains(&tests, "publish/project", "no silent publish assertion");
    assert_contains(&tests, "render_document", "rendered title/heading extraction");
    assert_contains(&tests, "rendered.title_count", "single exact title");
    assert_contains(&tests, "rendered.h1_count", "single exact heading");
    assert_contains(&tests, "PAGE_TITLE", "title constant asserted");
    assert_contains(&tests, "PAGE_HEADING", "heading constant asserted");
    assert_contains(&tests, "intervening edit", "real edit fixture");
    assert_contains(
        &tests,
        "simulate_prefix_unbounded",
        "before-fix comparison fixture",
    );
    assert_contains(&tests, "before_unbounded", "before-fix report field");
    assert_contains(&tests, "after_bounded", "after-fix report field");
    assert_contains(&tests, "median_preview_ms", "usable preview timing");

    let fixture = read_repo("botserver/crates/botvibe/src/agent_loop/model_fixture.rs");
    assert_contains(&fixture, "verify_response: \"VERIFIED\"", "workspace review reply");
    assert_contains(&fixture, "planner_response: \"[]\"", "empty planner plan");
    assert_contains(&fixture, "pub(super) fn render_document", "document renderer");
}

#[test]
fn ci_executes_botvibe_agent_loop_fixtures() {
    let ci = read_repo(".github/workflows/ci.yml");
    assert_contains(&ci, "\n          - botvibe\n", "workspace-tests matrix botvibe");
    assert_contains(
        &ci,
        "run: cargo test -p ${{ matrix.crate }} --lib",
        "workspace-tests execution",
    );
    let deploy = read_repo(".github/workflows/srv1-bot-deploy.yml");
    assert_contains(
        &deploy,
        "uses: ./.github/workflows/server.yml",
        "dev2 deploy runs the shared platform build",
    );
    assert_contains(
        &read_repo(".github/workflows/server.yml"),
        "cargo test --locked -p botvibe --lib agent_loop::read_progress_tests::",
        "dev2 deploy lane fixture execution",
    );
    let matrix = read_repo("workspace-test-matrix.toml");
    for block in matrix.split("[[disposition]]").skip(1) {
        assert!(
            !block.contains("\"botvibe\""),
            "botvibe must be selected by CI, not deferred"
        );
    }
}
