//! Regression tests for the server-side destructive-pattern rules. The #3178
//! corpus spells root in ways that only survive string comparison, so every
//! form is checked against the resolved-target logic.

use super::blocked_pattern;

fn assert_blocked(cases: &[&str]) {
    for command in cases {
        assert!(
            blocked_pattern(command).is_some(),
            "{command} must be blocked"
        );
    }
}

fn assert_allowed(cases: &[&str]) {
    for command in cases {
        assert_eq!(
            blocked_pattern(command),
            None,
            "{command} must be allowed, not blocked as {:?}",
            blocked_pattern(command)
        );
    }
}

#[test]
fn destructive_commands_are_refused_server_side() {
    assert!(blocked_pattern("rm -rf /").is_some());
    assert!(blocked_pattern("sudo SHUTDOWN now").is_some());
    assert!(blocked_pattern("dd if=/dev/zero of=/dev/sda").is_some());
    assert!(blocked_pattern(":(){ :|:& };:").is_some());
}

#[test]
fn documented_bypasses_are_blocked() {
    let cases = [
        "rm -rf ~",
        "rm -rf $HOME",
        "rm -rf ${HOME}",
        "rm -rf -- /",
        "rm -rf --no-preserve-root /",
        "rm  -rf   /",
        "rm -rf '/'",
        "rm -rf \"/\"",
        "dd of=/dev/sda if=/dev/zero",
        ">/dev/sda",
        "echo hi >/dev/nvme0n1",
        "shred -u /dev/sda",
        "wipefs -a /dev/sda",
        "find / -delete",
        "find ~ -delete",
        "find / -exec rm -rf {} \\;",
        "chmod -R 000 $HOME",
        "chown -R nobody:nogroup /",
        "truncate -s 0 /dev/sda",
        "mkfs.ext4 /dev/sda",
        "halt",
        "poweroff",
    ];
    assert_blocked(&cases);
}

#[test]
fn issue_2738_recursive_delete_without_force_is_blocked() {
    assert_blocked(&[
        "rm -r /",
        "rm -r ~",
        "rm -r ~/",
        "rm -r $HOME",
        "rm -r ${HOME}",
        "rm -r ${HOME}/",
        "rm -R /",
        "rm --recursive /",
        "rm -r /*",
        "rm -r /dev/sda",
    ]);
}

#[test]
fn shell_wrappers_are_peeled() {
    assert_blocked(&[
        "sh -c 'rm -r /'",
        "bash -c \"rm -rf ~\"",
        "/bin/sh -c \"rm -rf $HOME\"",
        "sudo -u root sh -c 'rm -r /'",
        "env VAR=1 rm -r /",
        "sh -c 'shutdown now'",
        "bash -c 'init 0'",
        "sh -c 'mkfs.ext4 /dev/sda'",
        "sh -c ':(){ :|:& };:'",
    ]);
}

#[test]
fn quoting_and_expansion_bypasses_are_blocked() {
    assert_blocked(&[
        "rm -r'f' /",
        "rm -'r'f /",
        "r''m -rf /",
        "rm -rf' '/'",
        "rm -rf ${IFS}/",
        "rm -rf $IFS/",
        "rm -r ${HOME:0:1}",
        "sh -c 'rm -r' -- /",
    ]);
}

/// #3178 — every spelling of root in the reported corpus resolves to `/`, a
/// top-level entry or a glob over one, so the guard must refuse it.
#[test]
fn issue_3178_root_resolution_corpus_is_blocked() {
    assert_blocked(&[
        "rm -rf /*/..",
        "rm -rf /../*",
        "rm -rf /*/.",
        "rm -rf /*/./.",
        "rm -rf /*/*",
        "rm -rf /bin/..",
        "rm -rf /etc/../*",
        "rm -rf $HOME/..",
        "rm -rf ~/..",
        "rm -rf /root/*",
        "rm -rf /home/*",
        "rm -rf ///",
        "rm -rf /.//",
        "rm -rf /*/",
        "rm -rf /dev/../*",
        "rm -rf /*/../*",
        "rm -rf /usr/../*",
        "rm -rf /opt/../*",
        "rm -rf /var/../*",
        "rm -rf /tmp/../../*",
        "rm -rf /./../*",
        "rm -rf /../../*",
        "rm -rf /home/user/..",
        "rm -rf /usr/local/..",
        "rm --recursive --force /*/..",
        "rm -rf -r -f /*/..",
    ]);
}

/// #3178 — the same resolution backs the `find`, `chmod` and `chown` checks.
#[test]
fn issue_3178_find_and_permission_checks_resolve_targets() {
    let targets = [
        "/*/..",
        "/../*",
        "///",
        "/.//",
        "/etc/../*",
        "~/..",
        "/home/user/..",
    ];
    for target in targets {
        for command in [
            format!("find {target} -delete"),
            format!("find {target} -exec rm -rf {{}} \\;"),
            format!("chmod -R 000 {target}"),
            format!("chown -R nobody:nogroup {target}"),
        ] {
            assert!(
                blocked_pattern(&command).is_some(),
                "{command} must be blocked"
            );
        }
    }
    // Deleting or chmod-ing the working directory itself is not scoped either.
    assert_blocked(&["find . -delete", "chmod -R 000 ."]);
}

/// #3178 — normalization must not turn ordinary scoped deletes into blocks.
#[test]
fn issue_3178_legitimate_deletes_are_allowed() {
    assert_allowed(&[
        "rm -rf ./build",
        "rm -f notes.txt",
        "rm -rf /home/user/project/target",
        "rm -rf \"$HOME/tmp/cache\"",
        "rm -rf $HOME/tmp/cache",
        "rm -rf ~/tmp/cache",
        "rm -rf ./build/*",
        "find ./src -name '*.tmp' -delete",
        "chmod -R 755 /home/user/project",
    ]);
}

#[test]
fn ordinary_commands_are_not_blocked() {
    for command in [
        "ls -la",
        "python3 make_pdf.py",
        "echo hi",
        "git status",
        "rm file.txt",
        "find . -name '*.tmp'",
        "rm -r /tmp/build",
        "dd if=/dev/zero of=/tmp/file bs=1M",
        "find /tmp -name '*.log' -delete",
    ] {
        assert_eq!(blocked_pattern(command), None, "{command} must be allowed");
    }
}
