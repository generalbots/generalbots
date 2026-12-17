//! Recording provider and fixture helpers for issue #4511 botcheck tests.

use crate::run_deps::{
    plan_dependencies, CommandResult, DependencyFailure, DependencyFile, DependencyPlan,
    DependencyProvider, DependencyReport,
};
use std::collections::{BTreeMap, BTreeSet};

pub(crate) const APP: &str = "/opt/vibe/app";
pub(crate) const STAMP: &str = "/opt/vibe/app/.vibe-deps-hash";

pub(crate) struct FakeProvider {
    pub(crate) node_ok: bool,
    pub(crate) npm_ok: bool,
    pub(crate) python_ok: bool,
    pub(crate) pip_ok: bool,
    pub(crate) apt_ok: bool,
    pub(crate) fail_npm_install: Option<CommandResult>,
    pub(crate) fail_pip_install: Option<CommandResult>,
    pub(crate) fail_stamp_write: bool,
    pub(crate) npm_install_creates: Vec<String>,
    pub(crate) npm_install_count: usize,
    pub(crate) pip_install_count: usize,
    pub(crate) pip_manifests: Vec<String>,
    pub(crate) dirs: BTreeSet<String>,
    pub(crate) files: BTreeMap<String, String>,
    pub(crate) commands: Vec<Vec<String>>,
}

impl FakeProvider {
    pub(crate) fn new() -> Self {
        Self {
            node_ok: true,
            npm_ok: true,
            python_ok: true,
            pip_ok: true,
            apt_ok: false,
            fail_npm_install: None,
            fail_pip_install: None,
            fail_stamp_write: false,
            npm_install_creates: Vec::new(),
            npm_install_count: 0,
            pip_install_count: 0,
            pip_manifests: Vec::new(),
            dirs: BTreeSet::new(),
            files: BTreeMap::new(),
            commands: Vec::new(),
        }
    }
}

fn ok(stdout: &str) -> CommandResult {
    CommandResult {
        exit_code: Some(0),
        stdout: stdout.to_string(),
        stderr: String::new(),
    }
}

pub(crate) fn fail(code: i32, stderr: &str) -> CommandResult {
    CommandResult {
        exit_code: Some(code),
        stdout: String::new(),
        stderr: stderr.to_string(),
    }
}

impl DependencyProvider for FakeProvider {
    fn run(
        &mut self,
        _vm: &str,
        argv: &[String],
        _env: &[String],
        _timeout_secs: u64,
    ) -> Result<CommandResult, String> {
        self.commands.push(argv.to_vec());
        let first = argv.first().map(String::as_str).unwrap_or("");
        let second = argv.get(1).map(String::as_str).unwrap_or("");
        match (first, second) {
            ("node", "--version") => {
                if self.node_ok {
                    Ok(ok("v20.0.0\n"))
                } else {
                    Ok(fail(127, "node: command not found\n"))
                }
            }
            ("node", "-e") => {
                if self.fail_stamp_write {
                    return Ok(fail(1, "write dependency stamp failed\n"));
                }
                let script = argv.get(2).map(String::as_str).unwrap_or("");
                let marker = "writeFileSync('";
                if let Some(position) = script.find(marker) {
                    let rest = &script[position + marker.len()..];
                    if let Some((path, tail)) = rest.split_once("','") {
                        let hash = tail.trim_end_matches("')").to_string();
                        self.files.insert(path.to_string(), hash);
                    }
                }
                Ok(ok(""))
            }
            ("npm", "--version") => {
                if self.npm_ok {
                    Ok(ok("10.0.0\n"))
                } else {
                    Ok(fail(127, "npm: command not found\n"))
                }
            }
            ("npm", "install") => {
                self.npm_install_count += 1;
                if let Some(result) = self.fail_npm_install.clone() {
                    return Ok(result);
                }
                for path in self.npm_install_creates.clone() {
                    self.dirs.insert(path);
                }
                Ok(ok("added 1 package\n"))
            }
            ("python3", "--version") => {
                if self.python_ok {
                    Ok(ok("Python 3.12.0\n"))
                } else {
                    Ok(fail(127, "python3: command not found\n"))
                }
            }
            ("python3", "-m") if argv.get(2).map(String::as_str) == Some("pip") => {
                let third = argv.get(3).map(String::as_str).unwrap_or("");
                if third == "--version" {
                    return if self.pip_ok {
                        Ok(ok("pip 24.0\n"))
                    } else {
                        Ok(fail(1, "No module named pip\n"))
                    };
                }
                if third == "install" {
                    self.pip_install_count += 1;
                    if let Some(result) = self.fail_pip_install.clone() {
                        return Ok(result);
                    }
                    if let Some(position) = argv.iter().position(|arg| arg == "-r") {
                        if let Some(manifest) = argv.get(position + 1) {
                            self.pip_manifests.push(manifest.clone());
                        }
                    }
                    return Ok(ok("Successfully installed\n"));
                }
                Ok(fail(2, "unsupported pip invocation\n"))
            }
            ("apt-get", _) => {
                if self.apt_ok {
                    Ok(ok(""))
                } else {
                    Ok(fail(100, "E: Unable to locate package\n"))
                }
            }
            ("cat", _) => {
                let path = argv.get(1).map(String::as_str).unwrap_or("");
                match self.files.get(path) {
                    Some(content) => Ok(ok(content)),
                    None => Ok(fail(1, &format!("cat: {path}: No such file or directory\n"))),
                }
            }
            ("rm", "-f") => {
                if let Some(path) = argv.get(2) {
                    self.files.remove(path);
                }
                Ok(ok(""))
            }
            ("test", "-d") => {
                let path = argv.get(2).map(String::as_str).unwrap_or("");
                if self.dirs.contains(path) {
                    Ok(ok(""))
                } else {
                    Ok(fail(1, ""))
                }
            }
            ("test", "-f") => {
                let path = argv.get(2).map(String::as_str).unwrap_or("");
                if self.files.contains_key(path) {
                    Ok(ok(""))
                } else {
                    Ok(fail(1, ""))
                }
            }
            _ => Ok(fail(127, &format!("unsupported command: {argv:?}\n"))),
        }
    }
}

pub(crate) fn file(path: &str, content: &str) -> DependencyFile {
    DependencyFile {
        path: path.to_string(),
        content: content.as_bytes().to_vec(),
    }
}

pub(crate) fn require_plan(
    files: &[DependencyFile],
    is_python: bool,
    entry: &str,
) -> DependencyPlan {
    match plan_dependencies(files, is_python, Some(entry)) {
        Ok(Some(plan)) => plan,
        Ok(None) => panic!("expected a dependency plan for entry {entry}"),
        Err(error) => panic!("plan failed for entry {entry}: {error}"),
    }
}

pub(crate) fn require_failure(
    result: Result<DependencyReport, DependencyFailure>,
) -> DependencyFailure {
    match result {
        Ok(_) => panic!("expected dependency phase failure"),
        Err(failure) => failure,
    }
}
