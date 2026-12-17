use super::{execute, run, Inputs, MODULES, TEST};
use std::path::{Path, PathBuf};

fn repository() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

#[test]
fn shipped_settings_webtest_passes() -> Result<(), String> {
    assert_eq!(
        run(&repository())?,
        "Settings model/key webtest: 48 assertions passed"
    );
    Ok(())
}

#[test]
fn redirected_key_save_fails_the_same_webtest() -> Result<(), String> {
    let mut inputs = Inputs::load(&repository())?;
    let source = inputs.source(MODULES[0])?;
    let put = "\"/api/llm/config\", { method: \"PUT\"";
    assert!(
        source.contains(put),
        "the fixture must replace the shipped PUT target"
    );
    let changed = source.replacen(put, "\"/api/bots/config\", { method: \"PUT\"", 1);
    inputs.files.insert(MODULES[0].to_owned(), changed);

    let error = execute(&inputs).err().ok_or("redirected key save passed")?;
    assert_eq!(
        error,
        "Settings model/key webtest: 5 of 48 assertions failed"
    );
    Ok(())
}

#[test]
fn incorrect_request_body_fails_the_same_webtest() -> Result<(), String> {
    let mut inputs = Inputs::load(&repository())?;
    let source = inputs.source(MODULES[0])?;
    let body = "var body = { mode: \"own_key\", endpoint: endpoint, model: model };";
    assert!(
        source.contains(body),
        "the fixture must replace the shipped save body"
    );
    let changed = source.replacen(
        body,
        "var body = { mode: \"own_key\", endpoint_url: endpoint, model: model };",
        1,
    );
    inputs.files.insert(MODULES[0].to_owned(), changed);

    let error = execute(&inputs)
        .err()
        .ok_or("incorrect request body passed the webtest")?;
    assert_eq!(error, "Settings model/key webtest: 1 of 48 assertions failed");
    Ok(())
}

#[test]
fn legacy_and_botcheck_comparison_fixture_matches_runs() -> Result<(), String> {
    let root = repository();
    let bytes = std::fs::read(root.join("scripts/botcheck/src/settings/comparison.json"))
        .map_err(|error| error.to_string())?;
    let fixture: serde_json::Value =
        serde_json::from_slice(&bytes).map_err(|error| error.to_string())?;
    let names = fixture["legacy"]["case_names"]
        .as_array()
        .ok_or("comparison fixture has no legacy case names")?;
    assert_eq!(names.len(), 48);
    let unique: std::collections::BTreeSet<&str> = names
        .iter()
        .filter_map(|name| name.as_str())
        .filter(|text| !text.is_empty())
        .collect();
    assert_eq!(unique.len(), 48);
    assert_eq!(
        fixture["legacy"]["source"].as_str(),
        Some("botui/ui/suite/tests/webtest-settings-model-key.js")
    );
    assert_eq!(fixture["legacy"]["exit_pass"].as_u64(), Some(0));
    assert_eq!(fixture["legacy"]["exit_fail"].as_u64(), Some(1));
    assert_eq!(
        fixture["botcheck"]["pass_assertions"].as_u64(),
        Some(48)
    );
    assert_eq!(
        fixture["botcheck"]["redirected_endpoint_failed_assertions"].as_u64(),
        Some(5)
    );
    assert_eq!(
        fixture["botcheck"]["incorrect_body_failed_assertions"].as_u64(),
        Some(1)
    );
    assert_eq!(
        run(&root)?,
        "Settings model/key webtest: 48 assertions passed"
    );
    let text = String::from_utf8(bytes).map_err(|error| error.to_string())?;
    assert!(!text.contains("sk-unit-test-3236-not-a-real-key"));
    assert!(text.contains("never logged"));
    Ok(())
}

#[test]
fn crashes_and_incomplete_reports_fail_without_exposing_diagnostics() -> Result<(), String> {
    let mut inputs = Inputs::load(&repository())?;
    for (fixture, expected) in [
        (
            "throw new Error('private diagnostic');",
            "Settings crashed while starting the webtest",
        ),
        (
            "console.log('[PASS] one assertion');",
            "Settings webtest did not report completion",
        ),
        (
            "console.log('TOTAL: 0 | PASS: 0 | FAIL: 0'); process.exitCode = 0;",
            "Settings webtest ran no assertions",
        ),
        (
            "Promise.reject(new Error('private diagnostic'));",
            "Settings left an unhandled Promise rejection",
        ),
    ] {
        inputs.files.insert(TEST.to_owned(), fixture.to_owned());
        assert_eq!(execute(&inputs), Err(expected.to_owned()));
    }
    Ok(())
}
