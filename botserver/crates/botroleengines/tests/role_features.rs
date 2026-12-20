//! Standalone builds must not pull the other four application engines.
#[test]
fn workers_select_only_their_own_engine() {
    for (manifest, feature) in [
        (include_str!("../../botoffice/Cargo.toml"), "office"),
        (include_str!("../../botagents/Cargo.toml"), "agents"),
        (include_str!("../../botmail/Cargo.toml"), "mail"),
        (include_str!("../../botinference/Cargo.toml"), "inference"),
        (
            include_str!("../../botintegrationworker/Cargo.toml"),
            "integrations",
        ),
    ] {
        let declaration = manifest
            .lines()
            .find(|line| line.starts_with("botroleengines ="));
        assert_eq!(
            declaration,
            Some(
                format!("botroleengines = {{ workspace = true, features = [\"{feature}\"] }}")
                    .as_str()
            ),
            "{feature} must be independently buildable"
        );
    }
}
