use super::support::repo_root;

#[test]
fn bootbudget_paths_match_ui_tree() {
    let root = repo_root();
    let ui = root.join("botui/ui");
    let desktop = ui.join("suite/desktop.html");
    assert!(desktop.is_file(), "suite/desktop.html resolves under UI_DIR");
    let size = match std::fs::metadata(&desktop) {
        Ok(meta) => meta.len(),
        Err(_) => 0,
    };
    assert!(size > 0, "measured desktop.html has bytes");
}
