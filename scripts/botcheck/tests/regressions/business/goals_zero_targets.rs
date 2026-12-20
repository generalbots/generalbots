//! Offline Rust botcheck regression for #4271 — preserve zero targets and
//! show the authoritative engineering score for lower-is-better metrics.
//!
//! Reads the shipped sources only; no browser, Node, Python, Cargo sub-builds
//! or network access.

use std::fs;
use std::path::PathBuf;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
}

fn read(rel: &str) -> String {
    let path = root().join(rel);
    fs::read_to_string(&path).unwrap_or_else(|error| panic!("read {}: {error}", path.display()))
}

fn contains(source: &str, needle: &str, label: &str) {
    assert!(source.contains(needle), "{label}: missing `{needle}`");
}

fn forbid(source: &str, needle: &str, label: &str) {
    assert!(!source.contains(needle), "{label}: forbidden `{needle}`");
}

#[test]
fn compact_form_preserves_zero_decimal_blank_and_selected_mode() {
    let crud = read("botui/ui/suite/goals/modules/05_crud.js");
    let form = read("botui/ui/suite/goals/modules/10_key_result_form.js");
    let scoring = read("botui/ui/suite/goals/modules/01b_key_result_scoring.js");

    forbid(&crud, "parseFloat(targetValue) || 100", "old target fallback removed");
    forbid(&crud, "goals-enter-target-value", "two-prompt target flow removed");
    contains(&crud, "app.openKeyResultForm(objectiveId, null)", "add key result opens compact form");
    contains(&crud, "async function createKeyResult(objectiveId, data)", "createKeyResult preserved");
    contains(&crud, "`/api/goals/objectives/${objectiveId}/key-results`", "key result POST endpoint");
    contains(&crud, "method: \"POST\",", "key result uses POST");
    contains(&crud, "body: JSON.stringify(data),", "key result serializes body");
    contains(&crud, "createKeyResult,", "createKeyResult exported");
    contains(&form, "name=\"metric_type\"", "metric type field");
    contains(&form, "name=\"scoring_type\"", "scoring mode field");
    contains(&form, "name=\"start_value\"", "baseline field");
    contains(&form, "name=\"target_value\"", "target field");
    contains(&form, "name=\"unit\"", "unit field");
    contains(&form, "name=\"weight\"", "weight field");
    contains(&form, "name=\"due_date\"", "due date field");
    contains(&form, "if (targetRaw === \"\")", "blank target distinct from zero");
    contains(&form, "app.parseDecimalInput(targetRaw)", "pt-BR/English decimal parsing");
    contains(&form, "if (values.start_value !== undefined) payload.start_value = values.start_value;", "zero baseline preserved");
    contains(&form, "metric_type: values.metric_type", "create persists metric type");
    contains(&form, "scoring_type: values.scoring_type", "create persists scoring mode");
    contains(&form, "method: \"PUT\"", "edit updates key result");
    contains(&form, "\"/api/goals/key-results/\" + encodeURIComponent(keyResultId)", "edit endpoint");
    contains(&form, "showFormError(form, t(collected.messageKey, collected.fallback), collected.field);", "validation failure keeps form open");
    contains(&form, "showFormError(form, refusalMessage(result, editing), null);", "server failure preserves input");
    contains(&scoring, "if (!text || !/^[+-]?[0-9.,]+$/.test(text)) return null;", "blank/invalid distinct from zero");
    contains(&scoring, "decimal = lastComma > lastDot ? \",\" : \".\";", "comma/dot decimal locales");
    contains(&scoring, "return Number.isFinite(value) ? value : null;", "finite validation");
    contains(&scoring, "if (value === null || value === undefined || value === \"\") return \"\";", "blank form display");
    contains(&scoring, "var score = numberOrNull(kr.score);", "display uses server score");
    forbid(&scoring, "current_value / target_value", "display never recomputes raw ratio");
}

#[test]
fn key_result_rows_use_authoritative_grade_score_bar_aria_and_contribution() {
    let objectives = read("botui/ui/suite/goals/modules/03_objectives.js");
    let views = read("botui/ui/suite/goals/modules/03b_objective_views.js");
    let html = read("botui/ui/suite/goals/goals.html");

    contains(&objectives, "function renderKeyResults(keyResults)", "renderKeyResults preserved");
    contains(&objectives, "class=\"kr-progress\"", "kr-progress class preserved");
    contains(&objectives, "humanizeText(kr.current_value) || \"0\"", "current fallback string preserved");
    contains(&objectives, "humanizeText(kr.target_value) || \"100\"", "target fallback string preserved");
    contains(&objectives, "style=\"width: ${((kr.current_value || 0) / (kr.target_value || 100)) * 100}%\"", "bar template string preserved");
    assert_eq!(
        objectives.matches("style=\"width: ${((kr.current_value || 0) / (kr.target_value || 100)) * 100}%\"").count(),
        1,
        "the legacy ratio expression lives only in the normalized bar helper"
    );
    contains(&objectives, "keyResultBarStyle({ current_value: barPercent, target_value: 100 })", "bar width uses normalized server score");
    contains(&objectives, "aria-valuenow=\"${barPercent}\"", "accessible value matches bar");
    contains(&objectives, "aria-valuetext=\"${scoreText}\"", "accessible text matches visible score");
    contains(&objectives, "aria-label=\"${escapeHtml(t(\"goals-kr-score\", \"Score\"))}\"", "progress labelled as score");
    contains(&objectives, "goals-kr-not-measured", "missing measurement labelled");
    contains(&objectives, "goals-kr-contribution", "contribution to objective shown");
    contains(&objectives, "goals-kr-weight", "weight shown");
    contains(&objectives, "goals-edit-key-result", "edit action labelled");
    contains(&objectives, "data-kr-edit=", "edit action wired");
    contains(&objectives, "fetch(`/api/goals/objectives/${encodeURIComponent(objective.id)}/grade`)", "objective grade read");
    contains(&objectives, "scoresById[String(entry.key_result_id)] = entry;", "grades indexed by key-result id");
    contains(&objectives, "score: score.score,", "authoritative score merged");
    contains(&objectives, "contribution: score.contribution,", "authoritative contribution merged");
    contains(&objectives, "scoring_type: score.scoring_type || kr.scoring_type,", "scoring mode merged");
    contains(&objectives, "if (!score) return kr;", "missing grade stays missing");
    contains(&objectives, "paintObjectiveProgress(objective);", "objective progress matches grade");
    contains(&objectives, "data-objective-progress-bar", "objective progress bar addressed");
    contains(&views, "renderListTable", "list view preserved");
    contains(&html, "01b_key_result_scoring.js", "scoring helper loaded");
    contains(&html, "03b_objective_views.js", "objective views loaded");
    contains(&html, "10_key_result_form.js", "key result form loaded");
}

#[test]
fn server_persists_mode_baseline_and_validates_finite_values() {
    let requests = read("botserver/crates/botanalytics/src/goals_types/requests.rs");
    let update = read("botserver/crates/botanalytics/src/goals/update_key_result.rs");
    let types = read("botserver/crates/botanalytics/src/goals_types/mod.rs");
    let projection = read("botserver/crates/botanalytics/src/goals_types/record_to_objective.rs");
    let scoring = read("botserver/crates/botanalytics/src/goals/scoring.rs");
    let grade = read("botserver/crates/botanalytics/src/goals/grade_handlers.rs");

    contains(&requests, "pub scoring_type: Option<ScoringType>", "create request accepts scoring mode");
    contains(&requests, "pub metric_type: Option<MetricType>", "update request accepts metric type");
    contains(&requests, "pub start_value: Option<f64>", "update request accepts baseline");
    contains(&requests, "deserialize_with = \"nullable_date\"", "due date can be cleared");
    contains(&update, "validate_create_values(&req)?;", "create validation");
    contains(&update, "validate_update_values(&req)?;", "update validation");
    contains(&update, "if req.title.trim().is_empty()", "title required");
    contains(&update, "fn validate_finite(value: Option<f64>, field: &str)", "finite helper");
    contains(&update, "fn validate_weight(value: Option<f32>)", "weight validation");
    contains(&update, "let scoring_type = req.scoring_type.unwrap_or(ScoringType::Linear);", "selected mode persisted");
    contains(&update, "scoring_type: scoring_type.as_str().to_string(),", "stored scoring mode");
    forbid(&update, "scoring_type: \"linear\".to_string(),", "hardcoded linear create removed");
    contains(&update, "kr.metric_type = metric_type.to_str().to_string();", "update metric type");
    contains(&update, "kr.start_value =", "update baseline");
    contains(&update, "kr.scoring_type = scoring_type.as_str().to_string();", "update scoring mode");
    contains(&update, "if baseline_changed || mode_changed || metric_changed || unit_changed", "commitment lock protects definition");
    contains(&types, "pub scoring_type: ScoringType,", "wire key result exposes scoring mode");
    contains(&projection, "scoring_type: ScoringType::from_label(&record.scoring_type),", "projection preserves scoring mode");
    contains(&scoring, "let direction = if input.target_value < input.start_value {", "lower binary direction");
    contains(&grade, "pub contribution: f32,", "grade exposes contribution");
    contains(&grade, "fn scoring_weight_total(key_results: &[KeyResultRecord]) -> f64", "weighted contribution helper");
    contains(&grade, "f64::from(score) * input.weight / total_weight", "contribution uses weighted score");
    contains(&grade, "key_result_grade(record, total_weight)", "contribution computed per grade read");
    contains(&scoring, "weighted += f64::from(key_result_score(input)) * input.weight;", "weighted mean keeps unrounded inputs");
    contains(&scoring, "((clamped * SCORE_SCALE).round() / SCORE_SCALE) as f32", "four-decimal score rounding");
}

#[test]
fn check_in_accepts_pt_br_and_english_decimals_and_labels_invalid_input() {
    let inline = read("botui/ui/suite/goals/goals-inline.js");
    let form = read("botserver/crates/botanalytics/src/goals/check_in_form.rs");
    let catalogs = [
        "en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN",
    ];

    contains(&inline, "window.__gbGoals.parseDecimalInput(rawValue)", "check-in uses shared parser");
    contains(&inline, "goals-check-in-invalid-number", "invalid check-in value labelled");
    contains(&inline, "restoreControls();", "invalid check-in restores controls");
    contains(&form, "type=\"text\" inputmode=\"decimal\"", "check-in text decimal input");
    for locale in catalogs {
        let catalog = read(&format!("botlib/locales/{locale}/goals.ftl"));
        contains(&catalog, "goals-check-in-invalid-number =", "check-in locale key");
    }
}

#[test]
fn every_locale_catalogue_has_key_result_form_and_score_keys() {
    let keys = [
        "goals-key-result-form-create",
        "goals-key-result-form-edit",
        "goals-key-result-title",
        "goals-key-result-metric",
        "goals-key-result-metric-number",
        "goals-key-result-metric-percentage",
        "goals-key-result-metric-currency",
        "goals-key-result-metric-boolean",
        "goals-key-result-scoring",
        "goals-key-result-scoring-linear",
        "goals-key-result-scoring-inverse",
        "goals-key-result-scoring-percentage",
        "goals-key-result-scoring-binary",
        "goals-key-result-baseline",
        "goals-key-result-target",
        "goals-key-result-unit",
        "goals-key-result-weight",
        "goals-key-result-due",
        "goals-key-result-save",
        "goals-key-result-cancel",
        "goals-key-result-close",
        "goals-key-result-edit",
        "goals-edit-key-result",
        "goals-key-result-title-required",
        "goals-key-result-target-required",
        "goals-key-result-invalid-number",
        "goals-key-result-weight-invalid",
        "goals-key-result-updated",
        "goals-key-result-update-failed",
        "goals-kr-score",
        "goals-kr-weight",
        "goals-kr-contribution",
        "goals-kr-mode",
        "goals-kr-not-measured",
        "goals-check-in-invalid-number",
    ];
    for locale in ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"] {
        let catalog = read(&format!("botlib/locales/{locale}/goals.ftl"));
        for key in keys {
            contains(&catalog, &format!("{key} = "), &format!("{locale} locale key {key}"));
        }
    }
}
