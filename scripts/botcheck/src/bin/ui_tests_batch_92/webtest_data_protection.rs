use super::support::{repo_root, require_match, require_text};
use std::env;
use std::fs;
use std::path::PathBuf;

const DEFAULT_RESTORE: &str =
    "desktop/os/data-protection/extra/usr/local/libexec/gb-data/restore.sh";

fn restore_path() -> PathBuf {
    match env::var_os("GB_RESTORE_PATH") {
        Some(path) if !path.is_empty() => PathBuf::from(path),
        _ => repo_root().join(DEFAULT_RESTORE),
    }
}

fn read_restore() -> String {
    let path = restore_path();
    match fs::read_to_string(&path) {
        Ok(text) => text,
        Err(error) => {
            assert!(false, "restore.sh readable: {}: {error}", path.display());
            String::new()
        }
    }
}

#[test]
fn restore_validates_path_arguments_and_snapshots_before_archive_write() {
    let src = read_restore();

    require_match(
        &src,
        r"validate_path_arg\(\)\s*\{",
        "validate_path_arg() function is defined",
    );
    require_match(
        &src,
        r#"validate_path_arg\s+"--snapshot""#,
        "--snapshot parsing calls validate_path_arg",
    );
    require_match(
        &src,
        r#"validate_path_arg\s+"--archive""#,
        "--archive parsing calls validate_path_arg",
    );

    let v_body = match src.find("validate_path_arg()") {
        Some(start) => {
            let tail = &src[start..];
            let end = tail.find("\n}").unwrap_or(tail.len());
            &tail[..end]
        }
        None => "",
    };
    for (label, pattern) in [
        ("single quote", r#"\*"'"\*"#),
        ("double quote", r#"\*'"'\*"#),
        ("dollar", r#"\*'\$'\*"#),
        ("backtick", r#"\*'`'\*"#),
        ("semicolon", r#"\*';'\*"#),
        ("pipe", r#"\*'\|'\*"#),
        ("ampersand", r#"\*'&'\*"#),
        ("newline", r#"\$'\\n'"#),
    ] {
        require_match(
            v_body,
            pattern,
            &format!("metacharacter list covers {label}"),
        );
    }

    // The original invokes `bash -n <target>`; spawning a shell is avoided
    // offline, so pin the shipped script's strict-mode and entry wiring here.
    require_text(&src, "#!/bin/bash", "bash shebang");
    require_text(&src, "set -euo pipefail", "strict shell mode");
    require_text(&src, "main() {", "main entrypoint defined");
    require_text(&src, "main \"$@\"", "main entrypoint invoked");

    let a_body = match src.find("restore_archive()") {
        Some(start) => {
            let tail = &src[start..];
            let end = tail.find("\nmain()").unwrap_or(tail.len());
            &tail[..end]
        }
        None => "",
    };
    let snap_at = a_body.find("btrfs subvolume snapshot");
    let gpg_re = match regex::Regex::new(r"gpg[^\n]*\|\s*tar") {
        Ok(re) => re,
        Err(error) => {
            assert!(false, "bad gpg pipeline regex: {error}");
            return;
        }
    };
    let gpg_at = gpg_re.find(a_body).map(|found| found.start());
    assert!(
        snap_at.is_some(),
        "restore_archive() takes a btrfs safety snapshot"
    );
    assert!(
        gpg_at.is_some(),
        "restore_archive() has a gpg | tar decrypt pipeline"
    );
    assert!(
        match (snap_at, gpg_at) {
            (Some(snap), Some(gpg)) => snap < gpg,
            _ => false,
        },
        "safety snapshot precedes the gpg | tar write"
    );
}
