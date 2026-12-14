use super::*;

/// #1489 — the allowlist is a list of binary names, so an explicit absolute
/// path is admitted when its final component is an allowed name. The `..`
/// rejection in `validate_program` still applies to the whole path, and a path
/// such as `/usr/local/bin/docker` is refused exactly like a bare `docker`.
pub(super) fn program_is_allowed(program: &str) -> bool {
    if ALLOWED_COMMANDS.contains(program) {
        return true;
    }
    match Path::new(program).file_name().and_then(|n| n.to_str()) {
        Some(basename) => ALLOWED_COMMANDS.contains(basename),
        None => false,
    }
}

/// Validate a single argument: no shell metacharacters, bounded length this
/// shell-char check mirrors `command_guard` semantics without needing the
/// botcore crate.
pub(super) fn validate_arg(arg: &str) -> Result<(), GuardError> {
    if arg.is_empty() {
        return Err(GuardError::InvalidArgument("empty argument".into()));
    }
    if arg.chars().count() > 4096 {
        return Err(GuardError::InvalidArgument("argument too long".into()));
    }
    for ch in arg.chars() {
        if FORBIDDEN_SHELL_CHARS.contains(&ch) {
            return Err(GuardError::ShellInjection(format!(
                "forbidden character '{ch}' in argument"
            )));
        }
    }
    // Control characters can alter argument parsing semantics even without
    // shell metacharacters — reject anything non-printable (#1297).
    if arg
        .chars()
        .any(|ch| ch.is_control() || char::is_whitespace(ch) && (ch != ' ' && ch != '\t'))
    {
        return Err(GuardError::InvalidArgument(
            "argument contains control characters".into(),
        ));
    }
    Ok(())
}

/// #GHSA-hw47-fqcr-xc6x — a few allowlisted programs stay dangerous through
/// flags alone. `find -exec`/`-execdir`/`-ok`/`-okdir` run an allowlisted
/// binary (e.g. `rm`) against any path, and `-delete` removes it, all without
/// a shell metacharacter. `git -c alias.x='!cmd'` (or a joined `-c...=`)
/// executes an arbitrary command through the alias machinery, and
/// `--exec-path` points git at an attacker-controlled directory. Only these
/// values are denied, so ordinary use of every allowlisted program keeps
/// working; git's inert identity keys stay available (see
/// `GIT_SAFE_CONFIG_KEYS`).
const FIND_EXEC_FLAGS: [&str; 9] = [
    "-exec",
    "-execdir",
    "-ok",
    "-okdir",
    "-delete",
    "-fprint",
    "-fprint0",
    "-fprintf",
    "-fls",
];

/// Per-program argument denylist, applied after [`validate_arg`].
pub(super) fn validate_program_args(program: &str, args: &[String]) -> Result<(), GuardError> {
    let name = Path::new(program)
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or(program);
    match name {
        "find" => validate_find_args(args),
        "git" => validate_git_args(args),
        _ => Ok(()),
    }
}

fn validate_find_args(args: &[String]) -> Result<(), GuardError> {
    match args
        .iter()
        .find(|arg| FIND_EXEC_FLAGS.contains(&arg.as_str()))
    {
        Some(flag) => Err(GuardError::InvalidArgument(format!(
            "find flag '{flag}' can execute commands or delete files"
        ))),
        None => Ok(()),
    }
}

/// The only `git -c` keys the harness itself needs: the commit and rebase
/// tools set the committer identity this way because `env_clear()` leaves git
/// without one. Every other key — `alias.*`, `core.sshCommand`, `core.pager`,
/// `core.hooksPath`, `credential.helper`, `filter.*`, … — can execute code, so
/// only these inert identity keys are admitted.
const GIT_SAFE_CONFIG_KEYS: [&str; 2] = ["user.name", "user.email"];

fn validate_git_args(args: &[String]) -> Result<(), GuardError> {
    // `git config alias.x '!cmd'` persists a shell escape that a later
    // `git x` executes. The harness never needs the `config` subcommand (its
    // own tools pass inert `-c user.name/user.email`), so refuse it outright.
    let mut remaining = args.iter();
    while let Some(arg) = remaining.next() {
        if arg == "-c" {
            // Skip the config assignment that follows `-c`.
            remaining.next();
            continue;
        }
        if arg.starts_with('-') {
            continue;
        }
        if arg == "config" {
            return Err(GuardError::InvalidArgument(
                "git config can persist aliases or hooks that execute commands".to_string(),
            ));
        }
        break;
    }
    for (index, arg) in args.iter().enumerate() {
        // `-c name=value` before the subcommand is git's config injection.
        // A bare `-c` after the subcommand (e.g. `git commit -c HEAD`) is a
        // subcommand flag and must keep working.
        if let Some(key) = git_config_key(arg, args.get(index + 1)) {
            if !GIT_SAFE_CONFIG_KEYS.contains(&key) {
                return Err(GuardError::InvalidArgument(format!(
                    "git flag '{arg}' can execute arbitrary commands via config"
                )));
            }
        }
        if is_git_exec_path_flag(arg) {
            return Err(GuardError::InvalidArgument(format!(
                "git flag '{arg}' can redirect git's exec path"
            )));
        }
    }
    Ok(())
}

/// Extract the config key from either `-c name=value` or the joined
/// `-cname=value` form. Returns `None` for flags that are not a config
/// assignment (e.g. `git commit -c <commit>`).
fn git_config_key<'a>(arg: &'a str, next: Option<&'a String>) -> Option<&'a str> {
    let assignment = if arg == "-c" {
        next?.as_str()
    } else {
        arg.strip_prefix("-c").filter(|rest| !rest.is_empty())?
    };
    assignment.split_once('=').map(|(key, _)| key)
}

/// `--exec-path`, its `=value` form and every unambiguous prefix git's option
/// parser accepts for it (`--e`, `--ex`, `--exec-p`, …). `--config` and
/// `--config-env` are rejected too because they share the `-c` injection path.
fn is_git_exec_path_flag(arg: &str) -> bool {
    let name = arg.split_once('=').map_or(arg, |(name, _)| name);
    if name.starts_with("--config") {
        return true;
    }
    name.len() > 2 && name.starts_with("--") && "--exec-path".starts_with(name)
}

/// The program name itself must be a plain executable name or absolute path
/// with no traversal or metacharacters (#1297).
pub(super) fn validate_program(program: &str) -> Result<(), GuardError> {
    if program.is_empty() {
        return Err(GuardError::InvalidArgument("empty program".into()));
    }
    if program
        .chars()
        .any(|ch| FORBIDDEN_SHELL_CHARS.contains(&ch))
    {
        return Err(GuardError::ShellInjection(format!(
            "forbidden character in program name '{program}'"
        )));
    }
    if program.contains("..") {
        return Err(GuardError::InvalidArgument(
            "program path must not contain traversal sequences".into(),
        ));
    }
    Ok(())
}
