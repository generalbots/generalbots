//! The runner can invoke only read-only Git queries or itself as a bounded worker.
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

pub enum SafeCommand<'a> {
    Paths,
    Changed,
    New,
    Worker(&'a str),
}

impl SafeCommand<'_> {
    fn command(&self, root: &Path) -> Result<Command, String> {
        let mut command = match self {
            Self::Worker(id) => {
                let executable = std::env::current_exe().map_err(|e| e.to_string())?;
                let mut cmd = Command::new(executable);
                cmd.env_clear().arg("__worker").arg(id);
                cmd
            }
            _ => {
                let mut cmd = Command::new("git");
                cmd.args(["--no-pager", "-c", "core.fsmonitor=false"]);
                match self {
                    Self::Paths => cmd.args(["ls-files", "--cached", "-z"]),
                    Self::New => cmd.args(["ls-files", "--others", "--exclude-standard", "-z"]),
                    Self::Changed => cmd.args([
                        "diff",
                        "--no-ext-diff",
                        "--no-renames",
                        "--name-only",
                        "-z",
                        "HEAD",
                        "--",
                    ]),
                    Self::Worker(_) => return Err("invalid Git operation".into()),
                };
                cmd
            }
        };
        command
            .current_dir(root)
            .stdin(Stdio::null())
            .stdout(Stdio::piped());
        Ok(command)
    }

    pub fn paths(&self, root: &Path) -> Result<Vec<String>, String> {
        let output = self
            .command(root)?
            .output()
            .map_err(|e| format!("query checkout: {e}"))?;
        if !output.status.success() {
            return Err(format!("Git query failed ({})", output.status));
        }
        String::from_utf8(output.stdout)
            .map(|s| s.split_terminator('\0').map(str::to_owned).collect())
            .map_err(|_| "checkout contains a non-UTF-8 path".into())
    }
}

// Only a bounded summary goes through this pipe. Guest console output stays in the worker.
pub fn run_worker(root: &Path, id: &str) -> Result<String, String> {
    let child = SafeCommand::Worker(id)
        .command(root)?
        .stderr(Stdio::null())
        .stdout(Stdio::piped())
        .spawn()
        .map_err(|e| format!("start worker: {e}"))?;
    finish_worker(child, Duration::from_secs(12))
}

fn finish_worker(mut child: Child, timeout: Duration) -> Result<String, String> {
    let start = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) if start.elapsed() < timeout => {
                thread::sleep(Duration::from_millis(10))
            }
            status => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(match status {
                    Err(e) => format!("worker status: {e}"),
                    _ => format!("worker timed out after {}s", timeout.as_secs()),
                });
            }
        }
    }
    let output = child.wait_with_output().map_err(|e| e.to_string())?;
    let summary = String::from_utf8(output.stdout).map_err(|_| "invalid worker response")?;
    let summary = summary.trim();
    if summary.is_empty() {
        return Err(format!(
            "worker exited without a result ({})",
            output.status
        ));
    }
    if output.status.success() {
        Ok(summary.into())
    } else {
        Err(summary.into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn synthetic_worker_failure_fails_the_job() {
        let child = Command::new("sh")
            .args(["-c", "printf synthetic-failure; exit 3"])
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .expect("spawn synthetic failing worker");
        let error = finish_worker(child, Duration::from_secs(5))
            .expect_err("non-zero worker must fail");
        assert!(error.contains("synthetic-failure"));
    }

    #[test]
    fn timeout_cleans_up_its_worker() {
        let child = Command::new("sleep")
            .arg("30")
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .expect("spawn synthetic timeout worker");
        let pid = child.id();
        let started = Instant::now();
        let error = finish_worker(child, Duration::from_millis(100))
            .expect_err("stalled worker must time out");
        assert!(error.contains("timed out"));
        assert!(started.elapsed() < Duration::from_secs(5));
        #[cfg(target_os = "linux")]
        assert!(!Path::new(&format!("/proc/{pid}")).exists());
    }
}
