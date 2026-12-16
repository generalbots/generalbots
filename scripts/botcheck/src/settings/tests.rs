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
