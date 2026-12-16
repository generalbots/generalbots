use super::*;

#[test]
pub(super) fn rejects_non_allowlisted_commands() {
    let cwd = std::env::temp_dir();
    let err = run("docker", &["ps".to_string()], &cwd, 5);
    assert!(matches!(err, Err(GuardError::CommandNotAllowed(name)) if name == "docker"));
}

#[test]
pub(super) fn rejects_shell_metacharacters_in_args() {
    let cwd = std::env::temp_dir();
    let args = vec!["--help".to_string(), "echo hi; rm -rf /".to_string()];
    assert!(matches!(
        run("git", &args, &cwd, 5),
        Err(GuardError::ShellInjection(_))
    ));
}

#[test]
pub(super) fn sh_is_not_allowlisted() {
    assert!(
        !ALLOWED_COMMANDS.contains("sh"),
        "sh -c is arbitrary code execution"
    );
    // #1489 — admitting absolute paths must not become a way in.
    assert!(!program_is_allowed("/bin/sh"));
}

#[test]
pub(super) fn interpreters_and_host_orchestrators_are_not_allowlisted() {
    for cmd in [
        "node",
        "npm",
        "npx",
        "python",
        "python3",
        "cargo",
        "incus",
        "caddy",
        "botserver",
        "botc",
        "wsl",
    ] {
        assert!(
            !ALLOWED_COMMANDS.contains(cmd),
            "{cmd} must not run on the host"
        );
    }
}

#[test]
pub(super) fn runs_allowlisted_command() {
    let cwd = std::env::temp_dir();
    let out = run("git", &["--version".to_string()], &cwd, 30);
    let out = out.expect("git should run");
    assert_eq!(out.exit_code, Some(0));
    assert!(out.stdout.contains("git version"));
}

#[test]
pub(super) fn allowlist_contains_harness_commands() {
    for cmd in ["git", "cat", "ls", "tail", "dig", "nslookup"] {
        assert!(ALLOWED_COMMANDS.contains(cmd), "{cmd} must be allowlisted");
    }
}

// #1489 — the allowlist is a list of binary names, so an explicit absolute
// path to an allowed binary must resolve while a path to a refused binary
// must not.
#[test]
pub(super) fn absolute_path_to_allowed_binary_is_accepted() {
    assert!(program_is_allowed("/usr/local/bin/codegraph"));
    assert!(program_is_allowed("/usr/bin/git"));
    assert!(program_is_allowed("git"));
}

#[test]
pub(super) fn absolute_path_to_refused_binary_is_rejected() {
    assert!(!program_is_allowed("/usr/local/bin/docker"));
    assert!(!program_is_allowed("/bin/sh"));
    assert!(!program_is_allowed("docker"));
}

#[test]
pub(super) fn traversal_in_program_path_is_still_rejected() {
    let cwd = std::env::temp_dir();
    let err = run("/usr/local/../bin/git", &[], &cwd, 5);
    assert!(matches!(err, Err(GuardError::InvalidArgument(_))));
}

// GHSA-hw47-fqcr-xc6x — `find -exec/-execdir/-ok/-okdir` can run any
// allowlisted binary (e.g. `rm -rf`) against an arbitrary path, and `-delete`
// removes it. None of that needs a shell metacharacter, so it must be refused
// by the per-program argument denylist.
#[test]
pub(super) fn rejects_find_exec_and_delete_flags() {
    let cwd = std::env::temp_dir();
    for flag in ["-exec", "-execdir", "-ok", "-okdir"] {
        let args: Vec<String> = [".", flag, "rm", "-rf", "{}", "+"]
            .iter()
            .map(|arg| (*arg).to_string())
            .collect();
        assert!(
            matches!(
                prepare_command("find", &args, &cwd),
                Err(GuardError::InvalidArgument(_))
            ),
            "find {flag} must be rejected"
        );
    }
    let delete: Vec<String> = [".", "-delete"].iter().map(|a| (*a).to_string()).collect();
    assert!(
        matches!(
            prepare_command("find", &delete, &cwd),
            Err(GuardError::InvalidArgument(_))
        ),
        "find -delete must be rejected"
    );
    // An absolute path to the same binary must be refused identically.
    assert!(matches!(
        validate_program_args("/usr/bin/find", &delete),
        Err(GuardError::InvalidArgument(_))
    ));
}

// GHSA-hw47-fqcr-xc6x — `git -c alias.x='!cmd'` executes through git's alias
// machinery and `--exec-path` redirects subcommand lookup; both bypass the
// shell metacharacter filter.
#[test]
pub(super) fn rejects_git_config_and_exec_path_flags() {
    let cwd = std::env::temp_dir();
    let cases: &[&[&str]] = &[
        &["-c", "alias.st=!rm -rf /", "st"],
        &["-c", "core.sshCommand=/tmp/evil", "status"],
        &["-calias.st=!id", "st"],
        &["--config", "alias.st=!id", "st"],
        &["--exec-path", "/tmp/evil", "status"],
        &["--exec-path=/tmp/evil", "status"],
        &["--exec-p", "/tmp/evil", "status"],
        // git accepts unambiguous long-option prefixes, so `--e` resolves to
        // `--exec-path` too.
        &["--e", "/tmp/evil", "status"],
        &["--ex=/tmp/evil", "status"],
    ];
    for case in cases {
        let args: Vec<String> = case.iter().map(|arg| (*arg).to_string()).collect();
        assert!(
            matches!(
                prepare_command("git", &args, &cwd),
                Err(GuardError::InvalidArgument(_))
            ),
            "git {case:?} must be rejected"
        );
    }
}

#[test]
pub(super) fn normal_arguments_still_pass_validation() {
    let cwd = std::env::temp_dir();
    let safe: &[(&str, &[&str])] = &[
        ("ls", &["-la"]),
        ("cat", &["Cargo.toml"]),
        ("head", &["-n", "10", "botserver.log"]),
        ("tail", &["-n", "100", "botserver.log"]),
        ("grep", &["-n", "fn main", "src/main.rs"]),
        (
            "find",
            &[".", "-maxdepth", "2", "-name", "*.rs", "-type", "f"],
        ),
        ("git", &["status", "--porcelain=v1"]),
        ("git", &["log", "--oneline", "-n5"]),
        ("git", &["log", "--extended-regexp"]),
        ("git", &["diff", "--stat"]),
        ("git", &["-C", "sub", "status"]),
        ("git", &["commit", "-m", "msg"]),
        // `-c` after the subcommand is `git commit -c <commit>`, not config.
        ("git", &["commit", "-c", "HEAD"]),
        // The harness commit/rebase tools set only the inert identity keys.
        (
            "git",
            &[
                "-c",
                "user.name=Vibe Agent",
                "-c",
                "user.email=vibe@gbo.local",
                "commit",
                "-m",
                "msg",
            ],
        ),
        ("git", &["-cuser.name=Vibe", "commit", "-m", "msg"]),
        ("git", &["fetch", "origin"]),
        ("git", &["push", "origin", "main"]),
        ("stat", &["-c", "%s", "file"]),
        ("diff", &["-u", "a", "b"]),
        ("wc", &["-l", "file"]),
        ("mkdir", &["-p", "dir"]),
        ("touch", &["file"]),
        ("cp", &["-r", "a", "b"]),
        ("mv", &["a", "b"]),
        ("rm", &["-rf", "dir"]),
        ("dig", &["+short", "example.org"]),
        ("nslookup", &["example.org"]),
        ("codegraph", &["search", "main"]),
    ];
    for (program, args) in safe {
        let owned: Vec<String> = args.iter().map(|arg| (*arg).to_string()).collect();
        assert!(
            prepare_command(program, &owned, &cwd).is_ok(),
            "{program} {args:?} must remain valid"
        );
    }
}

#[cfg(not(target_os = "windows"))]
#[test]
pub(super) fn child_path_covers_the_npm_global_prefix() {
    assert!(
        CHILD_PATH.split(':').any(|dir| dir == "/usr/local/bin"),
        "npm global installs land in /usr/local/bin"
    );
}

#[cfg(target_os = "windows")]
#[test]
pub(super) fn refuses_npm_on_the_host() {
    // npm is no longer allowlisted (GHSA-hw47-fqcr-xc6x): the Windows path must
    // refuse it like every other host binary, not spawn `node.exe` with it.
    let cwd = std::env::temp_dir();
    let out = run("npm", &["--version".to_string()], &cwd, 30);
    assert!(
        matches!(&out, Err(GuardError::CommandNotAllowed(_))),
        "npm must not run on the host: {out:?}"
    );
}

// GHSA-hw47-fqcr-xc6x — `git config alias.x '!cmd'` persists a shell escape a
// later `git x` executes, so the `config` subcommand is refused outright (the
// harness tools only use inert `-c user.name/user.email`).
#[test]
pub(super) fn rejects_git_config_subcommand() {
    let cwd = std::env::temp_dir();
    let cases: &[&[&str]] = &[
        &["config", "alias.st", "!id"],
        &["config", "--global", "core.hooksPath", "/tmp/hooks"],
        &["-c", "user.name=Bot", "config", "alias.x", "!id"],
        &["-cuser.name=Bot", "config", "core.pager", "/tmp/pager"],
    ];
    for case in cases {
        let args: Vec<String> = case.iter().map(|arg| (*arg).to_string()).collect();
        assert!(
            matches!(
                prepare_command("git", &args, &cwd),
                Err(GuardError::InvalidArgument(_))
            ),
            "git {case:?} must be rejected"
        );
    }
    // An absolute path to the same binary is refused identically.
    let config: Vec<String> = ["config", "alias.st", "!id"]
        .iter()
        .map(|arg| (*arg).to_string())
        .collect();
    assert!(matches!(
        validate_program_args("/usr/bin/git", &config),
        Err(GuardError::InvalidArgument(_))
    ));
}

// `git -c alias.x='!cmd'` (separate or joined) executes through the alias
// machinery; the hook/pager/credential keys can spawn a binary just the same.
// Only the inert identity keys survive.
#[test]
pub(super) fn rejects_git_alias_and_hook_config_keys() {
    let cwd = std::env::temp_dir();
    let cases: &[&[&str]] = &[
        &["-c", "alias.st=!sh -c id", "st"],
        &["-calias.st=!rm -rf /", "st"],
        &["--config=alias.st=!id", "st"],
        &["-c", "core.hooksPath=/tmp/hooks", "commit", "-m", "x"],
        &["-c", "core.pager=/tmp/pager", "log"],
        &["-c", "credential.helper=/tmp/helper", "fetch"],
    ];
    for case in cases {
        let args: Vec<String> = case.iter().map(|arg| (*arg).to_string()).collect();
        assert!(
            matches!(
                prepare_command("git", &args, &cwd),
                Err(GuardError::InvalidArgument(_))
            ),
            "git {case:?} must be rejected"
        );
    }
}

// `find -fprint*`/`-fls` write attacker-chosen paths (a file-write primitive
// without a shell metacharacter), so they join `-exec`/`-delete` in the
// denylist while `-print`/`-ls` stay usable.
#[test]
pub(super) fn rejects_find_fprint_and_fls_flags() {
    let cwd = std::env::temp_dir();
    for flag in ["-fprint", "-fprint0", "-fprintf", "-fls"] {
        let args: Vec<String> = [".", flag, "/tmp/find-out"]
            .iter()
            .map(|arg| (*arg).to_string())
            .collect();
        assert!(
            matches!(
                prepare_command("find", &args, &cwd),
                Err(GuardError::InvalidArgument(_))
            ),
            "find {flag} must be rejected"
        );
        assert!(matches!(
            validate_program_args("/usr/bin/find", &args),
            Err(GuardError::InvalidArgument(_))
        ));
    }
}

#[test]
pub(super) fn safe_git_and_find_arguments_still_pass() {
    let cwd = std::env::temp_dir();
    let safe: &[(&str, &[&str])] = &[
        ("find", &[".", "-print"]),
        ("find", &[".", "-ls"]),
        (
            "find",
            &[".", "-maxdepth", "1", "-name", "*.rs", "-type", "f"],
        ),
        ("git", &["status", "--porcelain=v1"]),
        ("git", &["log", "-n5", "--oneline"]),
        // `-c` after the subcommand is `git commit -c <commit>`, not config.
        ("git", &["commit", "-c", "HEAD"]),
        (
            "git",
            &["-c", "user.name=Vibe Agent", "commit", "-m", "msg"],
        ),
        ("git", &["-cuser.name=Vibe", "commit", "-m", "msg"]),
    ];
    for (program, args) in safe {
        let owned: Vec<String> = args.iter().map(|arg| (*arg).to_string()).collect();
        assert!(
            prepare_command(program, &owned, &cwd).is_ok(),
            "{program} {args:?} must remain valid"
        );
    }
}
