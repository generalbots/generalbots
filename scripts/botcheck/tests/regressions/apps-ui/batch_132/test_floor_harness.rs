use super::support::{
    count_matches, count_regex, crate_names, find_line, parse_exemptions, walk_rs,
};

#[test]
fn test_floor_scanners_skip_heavy_dirs_and_list_root_crates() {
    let crates = crate_names();
    assert!(crates.iter().any(|name| name == "botserver"), "botserver in crate scan");
    assert!(crates.iter().any(|name| name == "bottest"), "bottest in crate scan");
    assert!(crates.len() > 2, "workspace crates discovered: {}", crates.len());
    let files = walk_rs("bottest/tests/integration");
    assert!(!files.is_empty(), "integration sources walked");
    for rel in &files {
        assert!(rel.ends_with(".rs"), "only .rs walked: {rel}");
        assert!(!rel.contains("/target/"), "target skipped: {rel}");
        assert!(!rel.contains("/work/"), "work skipped: {rel}");
        assert!(!rel.contains("/node_modules/"), "node_modules skipped: {rel}");
    }
}

#[test]
fn test_floor_helpers_match_line_and_regex_counting() {
    let ci_line = find_line(".github/workflows/ci.yml", "cargo test -p botserver --bin botserver");
    assert!(ci_line > 0, "ci.yml --bin command found");
    let agents_line = find_line("AGENTS.md", "cargo test -p botserver --bin botserver");
    assert!(agents_line > 0, "AGENTS.md --bin documentation found");
    assert_eq!(find_line("AGENTS.md", "this marker cannot exist 132"), 0);
    assert_eq!(
        count_matches("#[test]\n#[test]\n", "#[test]"),
        2,
        "literal count matches JS indexOf counting"
    );
    assert_eq!(
        count_regex(
            "#[test]\n#[tokio::test]\n# [ test ]\n#[ignore]\n",
            r"#\s*\[\s*(?:tokio\s*::\s*)?test\b",
            "attr regex"
        ),
        3,
        "all test attribute spellings counted"
    );
}

#[test]
fn test_floor_exemption_helpers_match_current_tree() {
    let exemptions = parse_exemptions();
    assert_eq!(exemptions.len(), 8, "current exemption entries: {exemptions:?}");
    for known in [
        "botpublic",
        "botnvidia",
        "botchannels-core",
        "botcoresession",
        "bothandoff",
        "bothr",
        "botitsm",
        "botmultimodal",
    ] {
        assert!(
            exemptions.iter().any(|name| name == known),
            "exemption present for {known}"
        );
    }
    let mut sorted = exemptions.clone();
    sorted.sort();
    assert_eq!(exemptions, sorted, "exemptions are sorted");
}
