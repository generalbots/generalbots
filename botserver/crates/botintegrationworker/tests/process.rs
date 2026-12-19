use std::process::Command;

#[test]
fn process_prints_role_spec_and_rejects_foreign_role() {
    let bin = env!("CARGO_BIN_EXE_botintegrationworker");
    let help = Command::new(bin)
        .arg("--help")
        .output()
        .expect("spawn help");
    assert!(help.status.success());
    assert!(String::from_utf8_lossy(&help.stdout).contains("integrations"));

    let spec = Command::new(bin)
        .arg("--print-role-spec")
        .output()
        .expect("spawn role spec");
    assert!(spec.status.success());
    let text = String::from_utf8_lossy(&spec.stdout);
    assert!(text.contains("\"role\":\"integrations\""), "spec was: {text}");
    assert!(text.contains("\"capabilities\""));

    let mismatch = Command::new(bin)
        .args(["--role", "definitely-not-this-role", "--print-role-spec"])
        .output()
        .expect("spawn mismatch");
    assert!(!mismatch.status.success());
}
