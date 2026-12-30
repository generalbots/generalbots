//! Safe wrapper around `git -C <repo>` used by the Source Control handlers.

use botlib::security::SafeCommand;

pub fn run_git(repo: &str, args: &[&str]) -> Result<String, String> {
    run_git_with_env(repo, args, None)
}

pub fn run_git_with_env(
    repo: &str,
    args: &[&str],
    env: Option<(&str, &str)>,
) -> Result<String, String> {
    let mut cmd = SafeCommand::new("git").map_err(|e| e.to_string())?;
    cmd = cmd.arg("-C")?;
    cmd = cmd.trusted_arg(repo)?;
    for a in args {
        cmd = cmd.trusted_arg(a)?;
    }
    if let Some((key, value)) = env {
        cmd = cmd.env(key, value).map_err(|e| e.to_string())?;
    }
    let out = cmd.execute().map_err(|e| e.to_string())?;
    let stdout = String::from_utf8_lossy(&out.stdout).to_string();
    let stderr = String::from_utf8_lossy(&out.stderr).to_string();
    if !out.status.success() {
        return Err(if stderr.is_empty() { stdout } else { stderr });
    }
    Ok(stdout)
}

/// Git terminates the ref name with a newline. Review compares the name
/// exactly, while other commands (notably diff) must preserve their output.
pub(crate) fn current_branch(repo: &str) -> Option<String> {
    run_git(repo, &["rev-parse", "--abbrev-ref", "HEAD"])
        .ok()
        .map(|name| name.trim_end_matches(['\r', '\n']).to_owned())
}
