use std::process::Command;

const FIXTURE: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/tests/fixtures/sheet_report_job.json"
);

#[test]
fn sheet_report_fixture_runs_with_permission_and_duplicate_contract() {
    let bin = env!("CARGO_BIN_EXE_botscheduler");
    let run = Command::new(bin)
        .args(["--sheet-report", &format!("@{FIXTURE}")])
        .output()
        .expect("spawn scheduler sheet report");
    assert!(
        run.status.success(),
        "scheduler failed: {}",
        String::from_utf8_lossy(&run.stderr)
    );
    let output = String::from_utf8_lossy(&run.stdout);
    assert!(
        output.trim().starts_with("sheet-report://t1/sheet-1/policy-1/"),
        "unexpected output: {output}"
    );
    assert!(output.trim().ends_with(".pdf"));

    let denied_fixture = std::fs::read_to_string(FIXTURE)
        .expect("read fixture")
        .replace("\"u-owner\",\n  \"actor_name\"", "\"u-viewer\",\n  \"actor_name\"");
    let denied = Command::new(bin)
        .args(["--sheet-report", &denied_fixture])
        .output()
        .expect("spawn denied scheduler sheet report");
    assert!(!denied.status.success());
    assert!(String::from_utf8_lossy(&denied.stderr).contains("forbidden:"));
}
