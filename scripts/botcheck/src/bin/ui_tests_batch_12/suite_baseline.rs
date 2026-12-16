use super::baseline_core::*;
use super::support::{env_map, unique_temp_dir, Checker};
use std::collections::HashMap;
use std::fs;

pub fn run() -> Checker {
    let mut c = Checker::default();
    let empty_env = HashMap::new();
    c.check(DEFAULT_TIMEOUT == 120000, "default timeout is 120 seconds");
    c.check(BROWSER_TIMEOUT == 180000, "browser timeout is 180 seconds");
    c.check(EXIT_HARNESS == 3, "harness exit code is 3");

    let defaults = parse_args(&[], &empty_env);
    c.check(defaults.only.is_none(), "only defaults to all categories");
    c.check(defaults.label.is_empty(), "label defaults empty");
    c.check(defaults.json.is_empty(), "json defaults empty");
    c.check(defaults.timeout == 0, "timeout defaults 0");
    c.check(!defaults.with_app_contract, "app-contract defaults off");
    c.check(!defaults.require_all, "require-all defaults off");
    c.check(!defaults.keep, "keep defaults off");

    let env = env_map(&[
        ("GB_SUITE_LABEL", "dev2"),
        ("GB_SUITE_REPORT", "/tmp/baseline.json"),
        ("GB_SUITE_APP_CONTRACT", "1"),
    ]);
    let from_env = parse_args(&[], &env);
    c.check(from_env.label == "dev2", "label comes from GB_SUITE_LABEL");
    c.check(
        from_env.json == "/tmp/baseline.json",
        "report path comes from GB_SUITE_REPORT",
    );
    c.check(
        from_env.with_app_contract,
        "app-contract comes from GB_SUITE_APP_CONTRACT=1",
    );

    let args: Vec<String> = [
        "--only",
        "node,browser",
        "--label",
        "x",
        "--json",
        "/tmp/r.json",
        "--timeout",
        "42",
        "--with-app-contract",
        "--require-all",
        "--keep",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect();
    let parsed = parse_args(&args, &empty_env);
    c.check(
        parsed.only == Some(vec!["node".to_string(), "browser".to_string()]),
        "--only parses a comma list",
    );
    c.check(parsed.label == "x", "--label overrides");
    c.check(parsed.json == "/tmp/r.json", "--json overrides");
    c.check(parsed.timeout == 42, "--timeout parses");
    c.check(parsed.with_app_contract, "--with-app-contract sets flag");
    c.check(parsed.require_all, "--require-all sets flag");
    c.check(parsed.keep, "--keep sets flag");
    let bad_timeout: Vec<String> = ["--timeout", "abc"].iter().map(|s| s.to_string()).collect();
    c.check(
        parse_args(&bad_timeout, &empty_env).timeout == 0,
        "invalid timeout falls back to 0",
    );
    let only_missing: Vec<String> = vec!["--only".to_string()];
    c.check(
        parse_args(&only_missing, &empty_env).only == Some(vec![]),
        "missing --only value yields an empty category list",
    );
    let help_args: Vec<String> = vec!["--help".to_string()];
    c.check(parse_args(&help_args, &empty_env).help, "--help is detected");

    c.check(
        branch_label("dev2", None) == "dev2",
        "explicit label wins over git",
    );
    c.check(
        branch_label("", Some(" dev2\n")) == "dev2",
        "branch label trims git output",
    );
    c.check(
        branch_label("", None) == "working-tree",
        "missing git falls back to working-tree",
    );

    // discover() on a small fixture tree.
    let base = unique_temp_dir("gb-suite-baseline-test");
    let tests_dir = base.join("tests");
    let suite_dir = base.join("suite-tests");
    fs::create_dir_all(&tests_dir).ok();
    fs::create_dir_all(&suite_dir).ok();
    for name in [
        "a.test.js",
        "b.test.js",
        "office_save_close.cjs",
        "run_suite_baseline.cjs",
        "notes.txt",
    ] {
        fs::write(tests_dir.join(name), "").ok();
    }
    fs::write(suite_dir.join("3379_close_all_test.js"), "").ok();
    let opts_all = Options {
        only: None,
        ..defaults.clone()
    };
    let records = discover(&tests_dir, &suite_dir, &opts_all);
    c.check(records.len() == 6, "discover finds node, browser and shared entries");
    c.check(
        records[0].category == "node" && records[0].file == "a.test.js",
        "node tests are sorted",
    );
    c.check(
        records[0].abs == tests_dir.join("a.test.js") && records[0].cwd == tests_dir,
        "records carry absolute path and working directory",
    );
    c.check(
        records[1].category == "node" && records[1].file == "b.test.js",
        "second node test follows",
    );
    c.check(
        records[2].category == "browser" && records[2].file == "office_save_close.cjs",
        "browser contracts exclude the baseline runner",
    );
    c.check(
        records.iter().any(|r| r.category == "shared-ui"
            && r.file == "3379_close_all_test.js"
            && !r.missing),
        "present shared harness is not marked missing",
    );
    c.check(
        records.iter().any(|r| r.category == "shared-ui"
            && r.file == "3422_3423_shared_ui_test.js"
            && r.missing),
        "absent shared harness is marked missing",
    );
    let opts_node = Options {
        only: Some(vec!["node".to_string()]),
        ..defaults.clone()
    };
    let node_only = discover(&tests_dir, &suite_dir, &opts_node);
    c.check(node_only.len() == 2, "--only node filters categories");
    let opts_shared = Options {
        only: Some(vec!["browser".to_string(), "shared-ui".to_string()]),
        ..defaults.clone()
    };
    c.check(
        discover(&tests_dir, &suite_dir, &opts_shared).len() == 3,
        "--only accepts multiple categories",
    );
    let opts_empty = Options {
        only: Some(vec![]),
        ..defaults.clone()
    };
    c.check(
        discover(&tests_dir, &suite_dir, &opts_empty).is_empty(),
        "an empty only list selects nothing",
    );

    // isolate() builds a fresh HOME/TMP/XDG tree per test.
    let base_env = env_map(&[("KEEP", "1"), ("HOME", "/old-home")]);
    let rec = &records[0];
    let first = isolate(rec, &base, &base_env);
    let second = isolate(rec, &base, &base_env);
    c.check(first.dir != second.dir, "each run gets its own isolated dir");
    c.check(
        first.dir.file_name().and_then(|n| n.to_str()).unwrap_or("").starts_with("a.test.js-"),
        "isolated dir carries the file slug",
    );
    for sub in ["home", "tmp", "cache", "config", "data"] {
        c.check(
            first.dir.join(sub).is_dir(),
            &format!("isolated {sub} directory exists"),
        );
    }
    c.check(
        first.env.get("HOME").map(|h| h.ends_with("/home")).unwrap_or(false),
        "HOME points at the isolated tree",
    );
    c.check(
        first.env.get("TMPDIR").map(|h| h.ends_with("/tmp")).unwrap_or(false),
        "TMPDIR points at the isolated tree",
    );
    c.check(
        first.env.get("XDG_CACHE_HOME").map(|h| h.ends_with("/cache")).unwrap_or(false),
        "XDG_CACHE_HOME points at the isolated tree",
    );
    c.check(
        first.env.get("XDG_CONFIG_HOME").map(|h| h.ends_with("/config")).unwrap_or(false),
        "XDG_CONFIG_HOME points at the isolated tree",
    );
    c.check(
        first.env.get("XDG_DATA_HOME").map(|h| h.ends_with("/data")).unwrap_or(false),
        "XDG_DATA_HOME points at the isolated tree",
    );
    c.check(
        first.env.get("GB_SUITE_ISOLATED").map(String::as_str) == Some("1"),
        "GB_SUITE_ISOLATED is set",
    );
    c.check(
        first.env.get("GB_SUITE_TEST").map(String::as_str) == Some("a.test.js"),
        "GB_SUITE_TEST names the test",
    );
    c.check(
        first.env.get("KEEP").map(String::as_str) == Some("1"),
        "base environment is preserved",
    );
    let weird = Record {
        category: "node".to_string(),
        file: "weird name@.test.js".to_string(),
        abs: tests_dir.join("x"),
        cwd: tests_dir.clone(),
        missing: false,
    };
    let isolated_weird = isolate(&weird, &base, &base_env);
    c.check(
        isolated_weird
            .dir
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("")
            .starts_with("weird-name-.test.js-"),
        "invalid slug characters collapse to one dash",
    );

    fs::remove_dir_all(&base).ok();
    c
}
