use super::support::exists;

#[test]
fn sheet_large_repo_roots_exist() {
    assert!(
        exists("botui/ui/suite/sheet"),
        "sheet suite directory missing"
    );
    assert!(
        exists("botserver/crates/botsheet"),
        "botsheet crate missing"
    );
    assert!(
        exists("botserver/crates/botsheet-core"),
        "botsheet-core crate missing"
    );
}
