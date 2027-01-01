use super::command_allowlist::ALLOWED_COMMANDS;
#[cfg(windows)]
use super::command_allowlist::WINDOWS_ONLY_COMMANDS;
pub use super::command_validation::CommandGuardError;
use super::command_validation::{
    find_forbidden_script_char, normalise_command_name, validate_argument, validate_path,
};
use super::utils::get_stack_path;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::process::{Child, Output};

pub struct SafeCommand {
    command: String,
    args: Vec<String>,
    raw_args: HashSet<usize>,
    working_dir: Option<PathBuf>,
    allowed_paths: Vec<PathBuf>,
    envs: HashMap<String, String>,
    stdout: Option<std::process::Stdio>,
    stderr: Option<std::process::Stdio>,
}

impl SafeCommand {
    pub fn new(command: &str) -> Result<Self, CommandGuardError> {
        let normalised = normalise_command_name(command);
        let allowed = ALLOWED_COMMANDS.contains(normalised.as_str());
        #[cfg(windows)]
        let allowed = allowed || WINDOWS_ONLY_COMMANDS.contains(normalised.as_str());
        if !allowed {
            return Err(CommandGuardError::CommandNotAllowed(command.to_string()));
        }

        Ok(Self {
            command: command.to_string(),
            args: Vec::new(),
            raw_args: HashSet::new(),
            working_dir: None,
            allowed_paths: vec![
                PathBuf::from("/tmp"),
                PathBuf::from("/var/tmp"),
                dirs::home_dir().unwrap_or_else(|| PathBuf::from("/")),
                std::env::current_dir().unwrap_or_else(|_| PathBuf::from("/")),
            ],
            envs: HashMap::new(),
            stdout: None,
            stderr: None,
        })
    }

    pub fn arg<S: AsRef<str>>(mut self, arg: S) -> Result<Self, CommandGuardError> {
        let arg_ref = arg.as_ref();
        validate_argument(arg_ref)?;
        self.args.push(arg_ref.to_string());
        Ok(self)
    }

    pub fn trusted_arg(mut self, arg: &str) -> Result<Self, CommandGuardError> {
        if arg.is_empty() {
            return Err(CommandGuardError::InvalidArgument(
                "Empty argument".to_string(),
            ));
        }
        if arg.len() > 4096 {
            return Err(CommandGuardError::InvalidArgument(
                "Argument too long".to_string(),
            ));
        }
        let dangerous_patterns = ["$(", "`", "&&", "||", ">>", "<<", ".."];
        for pattern in dangerous_patterns {
            if arg.contains(pattern) {
                return Err(CommandGuardError::ShellInjectionAttempt(format!(
                    "Dangerous pattern '{}' detected",
                    pattern
                )));
            }
        }
        self.args.push(arg.to_string());
        Ok(self)
    }

    pub fn shell_script_arg(mut self, script: &str) -> Result<Self, CommandGuardError> {
        // By name, not path: on Windows the agent's Incus is a wrapper given
        // as a full path (`AGENT_INCUS_BIN=C:\...\incus.exe`).
        let name = normalise_command_name(&self.command);
        let is_unix_shell = matches!(name.as_str(), "bash" | "sh" | "incus");
        let is_windows_cmd = name == "cmd";
        if !is_unix_shell && !is_windows_cmd {
            return Err(CommandGuardError::InvalidArgument(
                "shell_script_arg only allowed for bash/sh/cmd commands".to_string(),
            ));
        }
        let valid_flag = if is_unix_shell {
            self.args.last().is_some_and(|a| a == "-c")
        } else {
            self.args.last().is_some_and(|a| a == "/C" || a == "/c")
        };
        if !valid_flag {
            return Err(CommandGuardError::InvalidArgument(
                "shell_script_arg requires -c (unix) or /C (windows) flag to be set first"
                    .to_string(),
            ));
        }
        if script.is_empty() {
            return Err(CommandGuardError::InvalidArgument(
                "Empty script".to_string(),
            ));
        }
        if script.len() > 8192 {
            return Err(CommandGuardError::InvalidArgument(
                "Script too long".to_string(),
            ));
        }
        // #2621 — the untrusted shell path must reject the full metacharacter
        // set, not just command substitution and traversal. A caller-supplied
        // argument that reaches `sh -c` with any of these can change the
        // command structure or inject a new line of shell script. Control
        // characters (including NUL) are covered by `find_forbidden_script_char`.
        if let Some(c) = find_forbidden_script_char(script) {
            return Err(CommandGuardError::ShellInjectionAttempt(format!(
                "Forbidden character '{}' in shell script",
                c.escape_default()
            )));
        }
        if script.contains("..") {
            return Err(CommandGuardError::ShellInjectionAttempt(
                "Dangerous pattern '..' in shell script".to_string(),
            ));
        }
        self.args.push(script.to_string());
        Ok(self)
    }

    pub fn trusted_shell_script_arg(self, script: &str) -> Result<Self, CommandGuardError> {
        self.shell_script_arg_internal(script, true)
    }

    /// Same as [`trusted_shell_script_arg`], but the script argument is passed
    /// verbatim to the shell without Rust's Windows quoting/escaping. Required
    /// for `cmd /C` scripts that contain embedded quotes (e.g. `"C:\path\prog"`),
    /// which Rust's default argument encoding would otherwise escape as `\"`.
    pub fn raw_shell_script_arg(self, script: &str) -> Result<Self, CommandGuardError> {
        self.shell_script_arg_internal(script, true)?
            .mark_last_arg_raw()
    }

    fn shell_script_arg_internal(
        mut self,
        script: &str,
        trusted: bool,
    ) -> Result<Self, CommandGuardError> {
        // By name, not path: on Windows the agent's Incus is a wrapper given
        // as a full path (`AGENT_INCUS_BIN=C:\...\incus.exe`).
        let name = normalise_command_name(&self.command);
        let is_unix_shell = matches!(name.as_str(), "bash" | "sh" | "incus");
        let is_windows_cmd = name == "cmd";
        if !is_unix_shell && !is_windows_cmd {
            return Err(CommandGuardError::InvalidArgument(
                "shell_script_arg only allowed for bash/sh/cmd commands".to_string(),
            ));
        }
        let valid_flag = if is_unix_shell {
            self.args.last().is_some_and(|a| a == "-c")
        } else {
            self.args.last().is_some_and(|a| a == "/C" || a == "/c")
        };
        if !valid_flag {
            return Err(CommandGuardError::InvalidArgument(
                "shell_script_arg requires -c (unix) or /C (windows) flag to be set first"
                    .to_string(),
            ));
        }
        if script.is_empty() {
            return Err(CommandGuardError::InvalidArgument(
                "Empty script".to_string(),
            ));
        }
        // #2621 — NUL truncates argv at the OS boundary even for trusted
        // script strings; reject it unconditionally.
        if script.contains('\0') {
            return Err(CommandGuardError::InvalidArgument(
                "NUL byte in script".to_string(),
            ));
        }
        let limit = if trusted { 16384 } else { 8192 };
        if script.len() > limit {
            return Err(CommandGuardError::InvalidArgument(
                "Script too long".to_string(),
            ));
        }
        if !trusted {
            // #2621 — full metacharacter rejection on the untrusted path.
            // `&&` is tolerated by `find_forbidden_script_char` because shipped
            // installer scripts (`cd <dir> && ./install.sh`) are constructed
            // server-side; a bare `&` is still rejected. Traversal is checked
            // separately because `..` is not a single shell metacharacter.
            if let Some(c) = find_forbidden_script_char(script) {
                return Err(CommandGuardError::ShellInjectionAttempt(format!(
                    "Forbidden character '{}' in shell script",
                    c.escape_default()
                )));
            }
            if script.contains("..") {
                return Err(CommandGuardError::ShellInjectionAttempt(
                    "Dangerous pattern '..' in shell script".to_string(),
                ));
            }
        }
        self.args.push(script.to_string());
        Ok(self)
    }

    fn append_args(&self, cmd: &mut std::process::Command) {
        #[cfg(target_os = "windows")]
        for (idx, arg) in self.args.iter().enumerate() {
            use std::os::windows::process::CommandExt;
            if self.raw_args.contains(&idx) {
                cmd.raw_arg(arg);
                continue;
            }
            cmd.arg(arg);
        }
        #[cfg(not(target_os = "windows"))]
        for arg in self.args.iter() {
            cmd.arg(arg);
        }
    }

    fn mark_last_arg_raw(mut self) -> Result<Self, CommandGuardError> {
        let idx = self
            .args
            .len()
            .checked_sub(1)
            .ok_or(CommandGuardError::InvalidArgument("No args".to_string()))?;
        self.raw_args.insert(idx);
        Ok(self)
    }

    pub fn args(mut self, args: &[&str]) -> Result<Self, CommandGuardError> {
        for arg in args {
            validate_argument(arg)?;
            self.args.push((*arg).to_string());
        }
        Ok(self)
    }

    pub fn path_arg(mut self, path: &std::path::Path) -> Result<Self, CommandGuardError> {
        let validated_path = validate_path(path, &self.allowed_paths)?;
        self.args.push(validated_path.to_string_lossy().to_string());
        Ok(self)
    }

    pub fn working_dir(mut self, dir: &std::path::Path) -> Result<Self, CommandGuardError> {
        let validated = validate_path(dir, &self.allowed_paths)?;
        self.working_dir = Some(validated);
        Ok(self)
    }

    pub fn allow_path(mut self, path: PathBuf) -> Self {
        self.allowed_paths.push(path);
        self
    }

    pub fn env(mut self, key: &str, value: &str) -> Result<Self, CommandGuardError> {
        validate_argument(key)?;
        validate_argument(value)?;
        self.envs.insert(key.to_string(), value.to_string());
        Ok(self)
    }

    /// Pass an environment variable whose value was produced by trusted code
    /// (e.g. a base64-encoded credential for an ephemeral `http.extraHeader`).
    ///
    /// Unlike [`Self::env`], the value is not run through `validate_argument`:
    /// base64 legitimately contains `//` (and `+`/`=`), which that validation
    /// rejects as a "dangerous pattern". The key is still validated, and the
    /// value is bounded and checked for NUL so it cannot corrupt the child's
    /// environment.
    pub fn trusted_env(mut self, key: &str, value: &str) -> Result<Self, CommandGuardError> {
        validate_argument(key)?;
        if value.contains('\0') {
            return Err(CommandGuardError::InvalidArgument(
                "NUL byte in environment value".to_string(),
            ));
        }
        if value.len() > 8192 {
            return Err(CommandGuardError::InvalidArgument(
                "Environment value too long".to_string(),
            ));
        }
        self.envs.insert(key.to_string(), value.to_string());
        Ok(self)
    }

    pub fn stdout(mut self, stdout: std::process::Stdio) -> Self {
        self.stdout = Some(stdout);
        self
    }

    pub fn stderr(mut self, stderr: std::process::Stdio) -> Self {
        self.stderr = Some(stderr);
        self
    }

    fn build_path_env(&self) -> String {
        #[cfg(target_os = "windows")]
        let separator = ";";
        #[cfg(not(target_os = "windows"))]
        let separator = ":";

        #[cfg(target_os = "windows")]
        let mut path_entries: Vec<String> = vec![std::env::var("PATH").unwrap_or_default()];

        #[cfg(not(target_os = "windows"))]
        let mut path_entries = vec![
            "/snap/bin".to_string(),
            "/usr/local/bin".to_string(),
            "/usr/bin".to_string(),
            "/bin".to_string(),
            "/usr/sbin".to_string(),
            "/sbin".to_string(),
        ];

        let stack_path = get_stack_path();
        #[cfg(not(target_os = "windows"))]
        let shared_bin = format!("{}/bin/shared", stack_path);
        #[cfg(target_os = "windows")]
        let shared_bin = format!("{}\\bin\\shared", stack_path);
        if std::path::Path::new(&shared_bin).exists() {
            path_entries.insert(0, shared_bin);
        }

        let component_bins = [
            format!("{}/bin/cache/bin", stack_path),
            format!("{}/bin/tables/bin", stack_path),
            format!("{}/bin/vault", stack_path),
            format!("{}/bin/drive", stack_path),
            format!("{}/bin/directory", stack_path),
        ];
        for bin_dir in component_bins {
            let normalised = bin_dir.replace('/', std::path::MAIN_SEPARATOR_STR);
            if std::path::Path::new(&normalised).exists() {
                path_entries.insert(0, normalised);
            }
        }

        path_entries.join(separator)
    }

    fn apply_common_env(&self, cmd: &mut std::process::Command) {
        cmd.env_clear();
        cmd.env("PATH", self.build_path_env());

        #[cfg(target_os = "windows")]
        {
            use std::os::windows::process::CommandExt;
            // Background services must not share the launching console's
            // Ctrl-C lifetime. In particular a killed PostgreSQL backend can
            // leave an unusable cluster with a listening socket.
            cmd.creation_flags(0x08000000); // CREATE_NO_WINDOW
            cmd.env(
                "USERPROFILE",
                dirs::home_dir()
                    .unwrap_or_else(|| PathBuf::from("C:\\Users\\Default"))
                    .to_string_lossy()
                    .to_string(),
            );
            cmd.env(
                "SYSTEMROOT",
                std::env::var("SYSTEMROOT").unwrap_or_else(|_| "C:\\Windows".into()),
            );

            // Essential non-secret env vars (prevents `%SystemDrive%` dirs).
            for var in [
                "SystemDrive",
                "ProgramData",
                "ProgramFiles",
                "TEMP",
                "TMP",
                "APPDATA",
                "LOCALAPPDATA",
                "COMSPEC",
                "PATHEXT",
                "windir",
                "NUMBER_OF_PROCESSORS",
                "PROCESSOR_ARCHITECTURE",
                "CUDA_PATH",
            ] {
                if let Ok(val) = std::env::var(var) {
                    cmd.env(var, val);
                }
            }
        }

        #[cfg(not(target_os = "windows"))]
        {
            cmd.env(
                "HOME",
                dirs::home_dir()
                    .unwrap_or_else(|| PathBuf::from("/tmp"))
                    .to_string_lossy()
                    .to_string(),
            );
            cmd.env("LANG", "C.UTF-8");
        }

        crate::security::incus_socket::apply_incus_socket_env(cmd, &self.command);

        for (key, value) in &self.envs {
            cmd.env(key, value);
        }
    }
}

mod execute_async;

#[cfg(test)]
#[path = "command_guard_tests.rs"]
mod tests;
