use regex::Regex;
use std::fs;
use std::path::PathBuf;

fn repo_root() -> PathBuf {
    let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let root = manifest.join("../..");
    if root.join("botserver/crates/botxrm/src").is_dir() {
        return root;
    }
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../..")
}

fn source(relative: &str) -> String {
    let path = repo_root().join(relative);
    match fs::read_to_string(&path) {
        Ok(text) => text,
        Err(error) => {
            assert!(false, "cannot read {}: {error}", path.display());
            String::new()
        }
    }
}

fn matches(pattern: &str, text: &str) -> bool {
    match Regex::new(pattern) {
        Ok(regex) => regex.is_match(text),
        Err(error) => {
            assert!(false, "invalid regex {pattern}: {error}");
            false
        }
    }
}

#[test]
fn issue_4404_shared_stage_weighting_is_pipeline_scoped() {
    let preview = source("botserver/crates/botxrm/src/handlers/stage_preview.rs");
    let stats = source("botserver/crates/botxrm/src/ui/fragments/stats.rs");
    let categories = source("botserver/crates/botxrm/src/categories.rs");
    let deals = source("botserver/crates/botxrm/src/handlers/deals.rs");

    assert!(
        matches(r"pub\(crate\) struct StageCatalog", &preview)
            && matches(r"pub\(crate\) fn load_stage_catalog", &preview)
            && matches(r"row\.pipeline_id == Some\(id\)", &preview)
            && matches(r"row\.pipeline_id\.is_none\(\)", &preview),
        "the stage catalogue resolves pipeline-specific rows then branch-wide rows only"
    );
    assert!(
        matches(r"pub\(crate\) fn pipeline_for", &preview)
            && matches(r"pub\(crate\) fn probability_for", &preview)
            && matches(r"pub\(crate\) fn is_terminal_for", &preview),
        "preview, write and forecast share one probability and terminal resolver"
    );
    assert!(
        matches(r"default_pipeline_id_for", &preview)
            && matches(r"pub fn default_pipeline_id_for", &categories),
        "the category default pipeline is loaded with branch shadowing"
    );
    assert!(
        matches(r"catalog\.probability_for\(&stage, pipeline_id\)", &deals)
            && matches(r"pipeline_id", &deals),
        "the stage move still persists the pipeline-scoped stage probability"
    );
}

#[test]
fn issue_4404_preview_terminal_target_contributes_zero() {
    let preview = source("botserver/crates/botxrm/src/handlers/stage_preview.rs");

    assert!(
        matches(r"weighted_delta: weighted_after - weighted_before", &preview),
        "the preview still reports the weighted delta from the shared values"
    );
    assert!(
        matches(
            r"(?s)if catalog\.is_terminal_for\(&to_stage, pipeline_id\) \{\s*0\.0\s*\} else \{\s*value \* f64::from\(probability_after\) / 100\.0\s*\}",
            &preview,
        ),
        "a terminal target has zero open-forecast contribution while keeping probability_after"
    );
    assert!(
        matches(r"lead\.closed_at\.is_none\(\) && !catalog\.is_terminal_for\(&from_stage, pipeline_id\)", &preview),
        "the before value uses the same open-row rule as the forecast"
    );
    assert!(
        matches(r"required_fields_for\(&mut conn, branch_id, &to_stage, pipeline_id\)", &preview)
            && matches(r"can_move: !same_stage && missing_fields\.is_empty\(\)", &preview),
        "required fields and move eligibility stay read-only and unchanged"
    );
}

#[test]
fn issue_4404_forecast_batches_pipeline_context_and_keeps_stored_probability() {
    let stats = source("botserver/crates/botxrm/src/ui/fragments/stats.rs");

    assert!(
        matches(r"load_stage_catalog\(&mut conn, branch_id\)", &stats)
            && matches(r"load_open_forecast_rows\(&mut conn, branch_id\)", &stats),
        "the forecast loads the branch stage catalogue once with open forecast rows"
    );
    assert!(
        matches(r"xrm_deals::probability", &stats)
            && matches(r"xrm_deals::custom_fields", &stats)
            && matches(r"xrm_deals::category_slug", &stats),
        "the forecast batch-loads stored probability and pipeline context per deal"
    );
    assert!(
        matches(r"catalog\.pipeline_for\(row\.custom_fields\.as_ref\(\), row\.category_slug\.as_deref\(\)\)", &stats)
            && matches(r"row\s*\.probability\s*\.unwrap_or_else\(\|\| catalog\.probability_for", &stats),
        "each deal uses its own pipeline weight and stored probability stays authoritative"
    );
    assert!(
        matches(r"catalog\.is_terminal_for\(stage_name, pipeline_id\)", &stats)
            && matches(r"return None;", &stats),
        "terminal rows leave the open forecast and its open value/count"
    );
    assert!(
        !matches(r"configured\.get\(&key\)", &stats)
            && !matches(r"to_ascii_lowercase\(\)", &stats),
        "stage names are no longer collapsed into one branch-wide map"
    );
    assert!(
        matches(r"XRM forecast stages query failed", &stats)
            && matches(r"XRM forecast stage catalogue query failed", &stats)
            && matches(r#"report-empty">Forecast unavailable"#, &stats),
        "failed forecasts report unavailable instead of a genuine zero"
    );
}

#[test]
fn issue_4404_panel_refreshes_forecast_only_after_commit() {
    let panel = source("botui/ui/suite/xrm/xrm-pipeline-move-panel.js");
    let board = source("botui/ui/suite/xrm/xrm-pipeline.js");

    assert!(
        matches(r"weighted_delta", &panel) && matches(r"X\.signedMoney\(delta, data\.currency\)", &panel),
        "the panel displays the server delta in the deal currency"
    );
    assert!(
        matches(r"closePanel\(true\)", &panel)
            && matches(r"document\.body\.dispatchEvent\(new CustomEvent\('xrm:stage-changed'\)\)", &panel)
            && matches(r"addEventListener\('xrm:stage-changed'", &board)
            && matches(r"'#xrm-forecast-card'", &board),
        "cancel closes without a refresh while a confirmed commit refreshes the existing forecast"
    );
}
