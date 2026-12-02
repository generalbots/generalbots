//! Agent runtime: detection, provisioning and removal of the product's
//! own WSL2 distro (`GeneralBotsLite`) with Incus and the workspace image.
//!
//! Compiled under `desktop-local`.  On non-Windows or non-gbgov builds
//! every command answers `unsupported`.

pub(crate) mod commands;
mod detect;
pub(crate) mod host;
mod manifest;
pub(crate) mod provision;
mod removal;
mod runtime_log;
pub(crate) mod state;
#[cfg(any(test, all(target_os = "windows", feature = "gblite")))]
mod watchdog;
mod wsl_gate;
#[cfg(any(test, windows))]
mod wsl_repair_script;

pub(crate) use commands::AgentRuntimeManager;
pub(crate) use removal::{remove as remove_runtime, RemovalResult};

pub(crate) const NSIS_UNINSTALL_HOOK: &str = removal::NSIS_HOOK;

// ── FakeHost for unit tests ─────────────────────────────────────────────

#[cfg(test)]
pub(crate) mod tests {
    use super::host::{DownloadError, RuntimeHost};
    use std::collections::HashMap;
    use std::io;
    use std::path::{Path, PathBuf};
    use std::sync::Mutex;

    pub(crate) struct FakeHost {
        env: HashMap<String, String>,
        arch: String,
        os_build: u32,
        wsl_policy_blocked: bool,
        wsl_installed: bool,
        virtualization: bool,
        wsl_reboot_pending: bool,
        distros: Mutex<HashMap<String, String>>,
        files: Mutex<HashMap<String, Vec<u8>>>,
        file_sizes: HashMap<String, u64>,
        disk_space: u64,
        command_results: Mutex<HashMap<String, Vec<(i32, String, String)>>>,
        commands: Mutex<Vec<String>>,
        elevated_calls: Mutex<Vec<String>>,
        elevated_fail: bool,
        elevated_blocks: bool,
        repair_exit: i32,
        boot_time: Option<i64>,
        download_data: Mutex<HashMap<String, Vec<u8>>>,
        download_sizes: Mutex<HashMap<String, u64>>,
        download_fail: bool,
        sha256_override: Mutex<Option<String>>,
    }

    impl FakeHost {
        pub(crate) fn new() -> Self {
            Self {
                env: HashMap::new(),
                arch: "x86_64".into(),
                os_build: 22000,
                wsl_policy_blocked: false,
                wsl_installed: false,
                virtualization: true,
                wsl_reboot_pending: false,
                distros: Mutex::new(HashMap::new()),
                files: Mutex::new(HashMap::new()),
                file_sizes: HashMap::new(),
                disk_space: 100 * 1024 * 1024 * 1024,
                command_results: Mutex::new(HashMap::new()),
                commands: Mutex::new(Vec::new()),
                elevated_calls: Mutex::new(Vec::new()),
                elevated_fail: false,
                elevated_blocks: false,
                repair_exit: 0,
                boot_time: None,
                download_data: Mutex::new(HashMap::new()),
                download_sizes: Mutex::new(HashMap::new()),
                download_fail: false,
                sha256_override: Mutex::new(None),
            }
        }

        pub(crate) fn with_env(mut self, name: &str, value: &str) -> Self {
            self.env.insert(name.into(), value.into());
            self
        }
        pub(crate) fn with_arch(mut self, arch: &str) -> Self {
            self.arch = arch.into(); self
        }
        pub(crate) fn with_os_build(mut self, build: u32) -> Self {
            self.os_build = build; self
        }
        pub(crate) fn with_wsl_policy_blocked(mut self, blocked: bool) -> Self {
            self.wsl_policy_blocked = blocked; self
        }
        pub(crate) fn with_wsl_installed(mut self, installed: bool) -> Self {
            self.wsl_installed = installed; self
        }
        pub(crate) fn with_virtualization(mut self, available: bool) -> Self {
            self.virtualization = available; self
        }
        pub(crate) fn with_wsl_reboot_pending(mut self, pending: bool) -> Self {
            self.wsl_reboot_pending = pending; self
        }
        pub(crate) fn with_distro(self, name: &str, base_path: &str) -> Self {
            self.distros.lock().expect("lock").insert(name.into(), base_path.into()); self
        }
        pub(crate) fn with_file(self, path: &str, data: Vec<u8>) -> Self {
            self.files.lock().expect("lock").insert(path.into(), data); self
        }
        /// `file_len` of `path` reports `size` (a large file faked small).
        pub(crate) fn with_file_size(mut self, path: &str, size: u64) -> Self {
            self.file_sizes.insert(path.into(), size); self
        }
        pub(crate) fn with_disk_space(mut self, bytes: u64) -> Self {
            self.disk_space = bytes; self
        }
        /// Every command whose line (program and arguments joined by spaces)
        /// contains `key` answers this; the longest matching key wins.
        pub(crate) fn with_command_result(
            self, key: &str, code: i32, stdout: &str, stderr: &str,
        ) -> Self {
            self.with_command_results(key, &[(code, stdout, stderr)])
        }
        /// Like `with_command_result`, one answer per call in order; the
        /// last answer repeats.
        pub(crate) fn with_command_results(self, key: &str, answers: &[(i32, &str, &str)]) -> Self {
            let answers = answers.iter()
                .map(|(code, out, err)| (*code, out.to_string(), err.to_string()))
                .collect();
            self.command_results.lock().expect("lock").insert(key.into(), answers);
            self
        }
        /// The arguments of every command run, joined by spaces, in order.
        pub(crate) fn commands(&self) -> Vec<String> {
            self.commands.lock().expect("lock").clone()
        }
        pub(crate) fn with_elevated_fail(mut self) -> Self {
            self.elevated_fail = true; self
        }
        /// The elevated step runs until the cancel flag is set.
        pub(crate) fn with_elevated_blocking(mut self) -> Self {
            self.elevated_blocks = true; self
        }
        pub(crate) fn with_repair_exit(mut self, code: i32) -> Self {
            self.repair_exit = code; self
        }
        /// The download of `url` reports `size` bytes (a large file faked small).
        pub(crate) fn with_download_size(self, url: &str, size: u64) -> Self {
            self.download_sizes.lock().expect("lock").insert(url.into(), size); self
        }
        fn elevated(&self, call: String, exit: i32, cancel: &dyn Fn() -> bool) -> io::Result<i32> {
            self.elevated_calls.lock().expect("lock").push(call);
            if self.elevated_fail {
                return Err(io::Error::from_raw_os_error(1223));
            }
            if self.elevated_blocks {
                for _ in 0..1_000 {
                    if cancel() {
                        return Err(io::Error::new(io::ErrorKind::Interrupted, "stopped waiting"));
                    }
                    std::thread::sleep(std::time::Duration::from_millis(5));
                }
                return Err(io::Error::new(io::ErrorKind::TimedOut, "fake wait ended"));
            }
            Ok(exit)
        }
        pub(crate) fn with_boot_time(mut self, unix_secs: i64) -> Self {
            self.boot_time = Some(unix_secs); self
        }
        pub(crate) fn with_download(self, url: &str, data: Vec<u8>) -> Self {
            self.download_data.lock().expect("lock").insert(url.into(), data); self
        }
        pub(crate) fn with_download_fail(mut self) -> Self {
            self.download_fail = true; self
        }
        pub(crate) fn with_sha256_override(self, digest: &str) -> Self {
            *self.sha256_override.lock().expect("lock") = Some(digest.into()); self
        }
        pub(crate) fn elevated_calls(&self) -> Vec<String> {
            self.elevated_calls.lock().expect("lock").clone()
        }
    }

    impl RuntimeHost for FakeHost {
        fn env(&self, name: &str) -> Option<String> { self.env.get(name).cloned() }
        fn arch(&self) -> &str { &self.arch }
        fn os_build(&self) -> u32 { self.os_build }
        fn wsl_policy_blocked(&self) -> bool { self.wsl_policy_blocked }
        fn wsl_installed(&self) -> bool { self.wsl_installed }
        fn virtualization_available(&self) -> bool { self.virtualization }
        fn wsl_reboot_pending(&self) -> bool { self.wsl_reboot_pending }
        fn boot_time_unix(&self) -> Option<i64> { self.boot_time }

        fn distro_registered(&self, name: &str) -> bool {
            self.distros.lock().expect("lock").contains_key(name)
        }
        fn distro_base_path(&self, name: &str) -> Option<PathBuf> {
            self.distros.lock().expect("lock").get(name).map(PathBuf::from)
        }
        fn file_exists(&self, path: &Path) -> bool {
            let key = path.to_string_lossy().replace('\\', "/");
            self.files.lock().expect("lock").contains_key(&key)
        }
        fn read_file(&self, path: &Path) -> io::Result<Vec<u8>> {
            let key = path.to_string_lossy().replace('\\', "/");
            self.files.lock().expect("lock").get(&key).cloned()
                .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "not found"))
        }
        fn write_file(&self, path: &Path, data: &[u8]) -> io::Result<()> {
            let key = path.to_string_lossy().replace('\\', "/");
            self.files.lock().expect("lock").insert(key, data.to_vec());
            Ok(())
        }
        fn remove_file(&self, path: &Path) -> io::Result<()> {
            let key = path.to_string_lossy().replace('\\', "/");
            self.files.lock().expect("lock").remove(&key);
            Ok(())
        }
        fn create_dir_all(&self, _path: &Path) -> io::Result<()> { Ok(()) }
        fn remove_dir_all(&self, _path: &Path) -> io::Result<()> { Ok(()) }
        fn file_len(&self, path: &Path) -> io::Result<u64> {
            let key = path.to_string_lossy().replace('\\', "/");
            let stored = self.files.lock().expect("lock").get(&key).map(|d| d.len() as u64);
            stored
                .map(|len| self.file_sizes.get(&key).copied().unwrap_or(len))
                .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "not found"))
        }
        fn available_disk_space(&self, _path: &Path) -> io::Result<u64> {
            Ok(self.disk_space)
        }
        fn sha256_file(&self, path: &Path) -> io::Result<String> {
            if let Some(ref digest) = *self.sha256_override.lock().expect("lock") {
                return Ok(digest.clone());
            }
            use sha2::{Digest, Sha256};
            let data = self.read_file(path)?;
            let mut hasher = Sha256::new();
            for chunk in data.chunks(64 * 1024) { hasher.update(chunk); }
            Ok(hex::encode(hasher.finalize()))
        }
        fn run_command(
            &self, program: &str, args: &[&str],
        ) -> io::Result<(i32, String, String)> {
            let joined = args.join(" ");
            self.commands.lock().expect("lock").push(joined.clone());
            let line = format!("{program} {joined}");
            let mut results = self.command_results.lock().expect("lock");
            let key = results.keys()
                .filter(|key| line.contains(key.as_str()))
                .max_by_key(|key| key.len())
                .cloned();
            let answers = match key {
                Some(key) => results.get_mut(&key),
                None => None,
            };
            let result = match answers {
                Some(answers) if answers.len() > 1 => answers.remove(0),
                Some(answers) => answers.first().cloned().unwrap_or_default(),
                None => (0, String::new(), String::new()),
            };
            // Unregistering deletes the distro and its disk, as wsl.exe does.
            if result.0 == 0 && args.len() == 2 && args[0] == "--unregister" {
                let base = self.distros.lock().expect("lock").remove(args[1]);
                if let Some(base) = base {
                    self.files.lock().expect("lock").remove(&format!("{base}/ext4.vhdx"));
                }
            }
            Ok(result)
        }
        fn append_file(&self, path: &Path, data: &[u8]) -> io::Result<()> {
            let key = path.to_string_lossy().replace('\\', "/");
            self.files.lock().expect("lock").entry(key).or_default().extend_from_slice(data);
            Ok(())
        }
        fn run_wsl_repair_elevated(&self, msi: &Path, cancel: &dyn Fn() -> bool) -> io::Result<i32> {
            let call = format!("repair {}", msi.to_string_lossy().replace('\\', "/"));
            self.elevated(call, self.repair_exit, cancel)
        }
        fn download(
            &self, url: &str, dest: &Path, _expected_size: u64,
            on_progress: &dyn Fn(u64, u64), _cancel: &dyn Fn() -> bool,
        ) -> Result<u64, DownloadError> {
            if self.download_fail {
                return Err(DownloadError::Network("fake network error".into()));
            }
            let data = self.download_data.lock().expect("lock")
                .get(url).cloned().unwrap_or_default();
            let len = self.download_sizes.lock().expect("lock")
                .get(url).copied().unwrap_or(data.len() as u64);
            self.write_file(dest, &data).map_err(DownloadError::Io)?;
            on_progress(len, len);
            Ok(len)
        }
        fn fetch_bytes(&self, url: &str) -> Result<Vec<u8>, DownloadError> {
            if self.download_fail {
                return Err(DownloadError::Network("fake network error".into()));
            }
            self.download_data.lock().expect("lock")
                .get(url).cloned()
                .ok_or_else(|| DownloadError::Network(format!("no fake data for {url}")))
        }
    }
}
