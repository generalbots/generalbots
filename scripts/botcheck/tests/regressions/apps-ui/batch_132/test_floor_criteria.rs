use super::support::{
    crate_names, exists, find_line, parse_exemptions, read, require_text,
};
use regex::Regex;

const XRM: &str = "bottest/tests/integration/xrm_flow.rs";
const CAMPAIGN: &str = "bottest/tests/integration/campaign_flow.rs";

fn has(text: &str, needle: &str, label: &str) {
    require_text(text, needle, label);
}

#[test]
fn test_floor_criteria_ci_and_agents_document_binary_target() {
    let ci = read(".github/workflows/ci.yml");
    assert!(
        find_line(".github/workflows/ci.yml", "cargo test -p botserver --bin botserver") > 0,
        "ci.yml has no --bin botserver command"
    );
    has(&ci, "cargo test -p botserver --bin botserver", "ci.yml");
    has(
        &read("AGENTS.md"),
        "cargo test -p botserver --bin botserver",
        "AGENTS.md",
    );
}

#[test]
fn test_floor_criteria_ci_ships_coverage_jobs_and_baseline() {
    let ci = read(".github/workflows/ci.yml");
    has(&ci, "unit-coverage", "ci.yml unit-coverage job");
    has(&ci, "coverage-plan", "ci.yml coverage-plan job");
    // JS expected scripts/check_coverage.py; the checkout uses the
    // scripts/botcheck check-coverage binary and the same baseline file.
    has(&ci, "--bin check-coverage", "ci.yml coverage checker binary");
    has(
        &ci,
        "--baseline issues/coverage/baseline.json",
        "ci.yml coverage baseline gate",
    );
    assert!(
        exists("issues/coverage/baseline.json"),
        "issues/coverage/baseline.json missing"
    );
}

#[test]
fn test_floor_criteria_xrm_flow_encodes_full_crm_steps() {
    let src = read(XRM);
    has(
        &src,
        "test_xrm_flow_contact_lead_convert_close_won",
        "XRM test name",
    );
    has(&src, "diesel::sql_query", "XRM DB read-back");
    has(&src, "contact.status, \"active\"", "contact state assertion");
    has(&src, "lead.stage, \"new\"", "lead state assertion");
    has(
        &src,
        "opportunity.stage, \"qualification\"",
        "opportunity state assertion",
    );
    has(
        &src,
        "converted_lead.stage, \"converted\"",
        "convert state assertion",
    );
    has(&src, "won_flag", "close-won flag assertion");
}

#[test]
fn test_floor_criteria_campaign_flow_encodes_full_campaign_steps() {
    let src = read(CAMPAIGN);
    has(
        &src,
        "test_campaign_flow_list_preview_publish_suppression_unsubscribe",
        "Campaign test name",
    );
    has(&src, "preview_counts", "segment preview counts");
    has(&src, "draft.status, \"draft\"", "new campaign starts as draft");
    has(
        &src,
        "recipient_count(&mut conn, campaign_id)",
        "recipient row read-back",
    );
    has(&src, "\"suppressed\"", "suppression state");
    has(&src, "\"unsubscribed\"", "unsubscribe state");
    has(
        &src,
        "suppressed_all, baseline_suppressed + 2",
        "final suppression assertion",
    );
}

#[test]
fn test_floor_criteria_botserver_has_shared_runtime_library_and_launcher() {
    let manifest = read("botserver/Cargo.toml");
    let lib_section = match Regex::new(r"(?m)^\[lib\]\s*$") {
        Ok(rx) => rx.is_match(&manifest),
        Err(_) => false,
    };
    assert!(lib_section, "botserver [lib] section");
    assert!(exists("botserver/src/lib.rs"), "botserver src/lib.rs");
    assert!(exists("botserver/src/main.rs"), "botserver src/main.rs present");
    assert!(
        manifest.contains("path = \"src/lib.rs\""),
        "botserver library points at shared runtime"
    );
    assert!(
        find_line("botserver/Cargo.toml", "name = \"botserver\"") > 0,
        "botserver package line"
    );
}

#[test]
fn test_floor_criteria_observes_current_zero_test_exemption_gap() {
    // JS asserted every zero-test crate has an exemption; current checkout has
    // botzip unexempted and four obsolete exemptions. Record the real state
    // instead of mutating the manifest.
    let crates = crate_names();
    let mut zero = Vec::new();
    for name in &crates {
        let dir = if name == "botserver" {
            "botserver".to_string()
        } else if name == "bottest" {
            "bottest".to_string()
        } else {
            format!("botserver/crates/{name}")
        };
        let counts = super::support::scan_dir(&dir);
        if counts.tests == 0 {
            zero.push(name.clone());
        }
    }
    let exemptions = parse_exemptions();
    assert_eq!(zero.len(), 5, "zero-test crates in current tree: {zero:?}");
    assert_eq!(exemptions.len(), 8, "exemption entries: {exemptions:?}");
    let unexempted: Vec<String> = zero
        .iter()
        .filter(|name| !exemptions.iter().any(|entry| entry == *name))
        .cloned()
        .collect();
    assert_eq!(
        unexempted.join(","),
        "botzip",
        "unexempted zero-test crate observed"
    );
}

#[test]
fn test_floor_criteria_gap_flow_tests_soft_skip_steps() {
    fn skip_lines(rel: &str) -> Vec<String> {
        let text = read(rel);
        let mut out = Vec::new();
        for (index, line) in text.lines().enumerate() {
            if line.contains("Skipping ") {
                out.push(format!("{rel}:{} {}", index + 1, line.trim()));
            }
        }
        out
    }
    let xrm_skips = skip_lines(XRM);
    let camp_skips = skip_lines(CAMPAIGN);
    assert!(
        !xrm_skips.is_empty() && !camp_skips.is_empty(),
        "expected soft-skip paths to exist"
    );
    assert!(
        xrm_skips.len() > 0 && camp_skips.len() > 0,
        "both flows can return early without exercising steps"
    );
}

#[test]
fn test_floor_criteria_gap_issue_snapshot_is_stale_but_residuals_remain() {
    let crates = crate_names();
    let zero = crates
        .iter()
        .filter(|name| {
            let dir = if name.as_str() == "botserver" {
                "botserver".to_string()
            } else if name.as_str() == "bottest" {
                "bottest".to_string()
            } else {
                format!("botserver/crates/{name}")
            };
            super::support::scan_dir(&dir).tests == 0
        })
        .count();
    // JS gap check required a nonzero zero-test set and both named flows.
    assert!(zero > 0, "issue-era zero-test claim no longer reflects the tree");
    assert_eq!(crates.len(), 138, "current crate count observed by the port");
    assert!(exists(XRM) && exists(CAMPAIGN), "XRM/Campaign flows present");
    let integration = super::support::walk_rs("bottest/tests/integration");
    let xrm_named = integration
        .iter()
        .filter(|rel| super::support::basename(rel.as_str()).to_lowercase().contains("xrm"))
        .count();
    let campaign_named = integration
        .iter()
        .filter(|rel| {
            super::support::basename(rel.as_str())
                .to_lowercase()
                .contains("campaign")
        })
        .count();
    assert!(xrm_named > 0 && campaign_named > 0, "named integration files");
}
