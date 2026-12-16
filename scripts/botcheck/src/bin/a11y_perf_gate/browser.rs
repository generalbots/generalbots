use std::env;
use std::fs::{self, DirBuilder, File};
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::process::{self, Command, Stdio};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use url::Url;

const CHROME_PATHS: &[&str] = &[
    "/usr/bin/google-chrome",
    "/usr/bin/google-chrome-stable",
    "/usr/bin/chromium",
    "/usr/bin/chromium-browser",
    "/opt/google/chrome/chrome",
];
const CHROME_NAMES: &[&str] = &[
    "google-chrome",
    "google-chrome-stable",
    "chromium",
    "chromium-browser",
];
const HEADLESS_FLAGS: &str = "--headless --no-sandbox --disable-gpu";
const DOM_TIMEOUT: Duration = Duration::from_secs(60);
const DOM_LIMIT: u64 = 1024 * 1024;

#[derive(Debug, PartialEq, Eq)]
pub(super) struct CdpTarget {
    hostname: String,
    port: u16,
}

impl CdpTarget {
    pub(super) fn parse(endpoint: &str) -> Option<Self> {
        let url = Url::parse(endpoint).ok()?;
        if !matches!(url.scheme(), "http" | "https" | "ws" | "wss") {
            return None;
        }
        Some(Self {
            hostname: url.host_str()?.to_owned(),
            port: url.port_or_known_default()?,
        })
    }

    pub(super) fn lighthouse_flags(&self) -> Vec<String> {
        let mut flags = vec![format!("--port={}", self.port)];
        if !matches!(self.hostname.as_str(), "localhost" | "127.0.0.1" | "::1") {
            flags.push(format!("--hostname={}", self.hostname));
        }
        flags
    }
}

pub(super) struct Browser {
    chrome: Option<PathBuf>,
    cdp: Option<CdpTarget>,
}

enum SafeCommand<'a> {
    Lighthouse,
    Chromium(&'a Path),
}

impl SafeCommand<'_> {
    fn command(self) -> Result<Command, String> {
        match self {
            Self::Chromium(path) => Ok(Command::new(path)),
            Self::Lighthouse => Self::lighthouse(),
        }
    }

    #[cfg(not(windows))]
    fn lighthouse() -> Result<Command, String> {
        Ok(Command::new("npx"))
    }

    #[cfg(windows)]
    fn lighthouse() -> Result<Command, String> {
        // Launch the npm entry point with node.exe directly so URL and output-path
        // arguments never pass through the npx.cmd batch file.
        let node = on_path(&["node"]).ok_or("cannot find node.exe on PATH")?;
        let node = std::path::absolute(node)
            .map_err(|error| format!("cannot resolve node.exe: {error}"))?;
        let npx = node
            .with_file_name("node_modules")
            .join("npm/bin/npx-cli.js");
        if !npx.is_file() {
            return Err(format!(
                "cannot find the npm npx entry point at {}",
                npx.display()
            ));
        }
        let mut command = Command::new(node);
        command.arg(npx);
        Ok(command)
    }
}

impl Browser {
    pub(super) fn discover() -> Result<Self, String> {
        let chrome = env::var_os("CHROME_PATH")
            .filter(|path| !path.is_empty())
            .map(PathBuf::from)
            .filter(|path| is_executable(path))
            .or_else(|| {
                CHROME_PATHS
                    .iter()
                    .copied()
                    .map(PathBuf::from)
                    .find(|path| is_executable(path))
            })
            .or_else(|| on_path(CHROME_NAMES))
            // A relative CHROME_PATH names an executable in the caller's
            // directory, even when another executable shares its name on PATH.
            .map(std::path::absolute)
            .transpose()
            .map_err(|error| format!("cannot resolve Chrome executable: {error}"))?;
        let endpoint = env::var("GB_CDP_URL")
            .ok()
            .filter(|value| !value.is_empty())
            .or_else(|| env::var("CDP_URL").ok());
        let cdp = endpoint.as_deref().and_then(CdpTarget::parse);
        if chrome.is_none() && cdp.is_none() {
            let firefox = on_path(&["firefox"]).map_or_else(String::new, |path| {
                format!(
                    "Firefox found at {}, but Lighthouse audits Chromium only. ",
                    path.display()
                )
            });
            return Err(format!(
                "no CDP endpoint: {firefox}set GB_CDP_URL to a running Chrome DevTools endpoint \
                 (for example http://127.0.0.1:9222) or install Chrome/Chromium on PATH \
                 and set CHROME_PATH. The Playwright browser cache is never used."
            ));
        }
        Ok(Self { chrome, cdp })
    }

    pub(super) fn audit(&self, url: &str, report: &Path) -> Result<(), String> {
        let mut command = SafeCommand::Lighthouse.command()?;
        let mut output = std::ffi::OsString::from("--output-path=");
        output.push(report);
        command
            .args(["-y", "lighthouse@13", url, "--output=json"])
            .arg(output)
            .args(["--only-categories=accessibility,performance", "--quiet"]);
        if let Some(chrome) = &self.chrome {
            command.env("CHROME_PATH", chrome);
        }
        if let Some(cdp) = &self.cdp {
            command.args(cdp.lighthouse_flags());
        } else {
            command.arg(format!("--chrome-flags={HEADLESS_FLAGS}"));
        }
        let status = command
            .status()
            .map_err(|error| format!("cannot run Lighthouse: {error}"))?;
        if status.success() {
            Ok(())
        } else {
            Err(format!("Lighthouse failed with {status}"))
        }
    }

    pub(super) fn dump_dom(&self, url: &str, output: &Path) -> Option<String> {
        let chrome = self.chrome.as_ref()?;
        let mut child = SafeCommand::Chromium(chrome)
            .command()
            .ok()?
            .args(HEADLESS_FLAGS.split_ascii_whitespace())
            .args(["--virtual-time-budget=5000", "--dump-dom", url])
            .stdin(Stdio::null())
            .stdout(File::create(output).ok()?)
            .stderr(Stdio::null())
            .spawn()
            .ok()?;
        let started = Instant::now();
        loop {
            match child.try_wait() {
                Ok(Some(status)) if status.success() => break,
                Ok(Some(_)) => return None,
                Ok(None) if started.elapsed() < DOM_TIMEOUT && below_dom_limit(output) => {
                    thread::sleep(Duration::from_millis(50));
                }
                _ => {
                    let _ = child.kill();
                    let _ = child.wait();
                    return None;
                }
            }
        }
        let mut bytes = Vec::new();
        File::open(output)
            .ok()?
            .take(DOM_LIMIT + 1)
            .read_to_end(&mut bytes)
            .ok()?;
        (bytes.len() as u64 <= DOM_LIMIT).then(|| String::from_utf8_lossy(&bytes).into_owned())
    }
}

fn below_dom_limit(path: &Path) -> bool {
    path.metadata()
        .is_ok_and(|metadata| metadata.len() <= DOM_LIMIT)
}

fn on_path(names: &[&str]) -> Option<PathBuf> {
    let path = env::var_os("PATH")?;
    names.iter().find_map(|name| {
        let name = if cfg!(windows) {
            format!("{name}.exe")
        } else {
            name.to_string()
        };
        env::split_paths(&path)
            .map(|dir| dir.join(&name))
            .find(|path| is_executable(path))
    })
}

fn is_executable(path: &Path) -> bool {
    let Ok(metadata) = path.metadata() else {
        return false;
    };
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        metadata.is_file() && metadata.permissions().mode() & 0o111 != 0
    }
    #[cfg(windows)]
    {
        metadata.is_file()
            && path
                .extension()
                .is_some_and(|extension| extension.eq_ignore_ascii_case("exe"))
    }
    #[cfg(not(any(unix, windows)))]
    metadata.is_file()
}

pub(super) struct AuditFiles {
    directory: PathBuf,
    keep_report: bool,
}

impl AuditFiles {
    pub(super) fn new(keep_report: bool) -> io::Result<Self> {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let directory = env::temp_dir().join(format!("lighthouse-gate-{}-{nonce}", process::id()));
        let mut builder = DirBuilder::new();
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            builder.mode(0o700);
        }
        builder.create(&directory)?;
        Ok(Self {
            directory,
            keep_report,
        })
    }

    pub(super) fn report_path(&self) -> PathBuf {
        self.directory.join("lighthouse.json")
    }

    pub(super) fn dom_path(&self) -> PathBuf {
        self.directory.join("rendered.html")
    }

    pub(super) fn keep_report(&self) -> bool {
        self.keep_report
    }
}

impl Drop for AuditFiles {
    fn drop(&mut self) {
        if self.keep_report && self.report_path().exists() {
            let _ = fs::remove_file(self.dom_path());
        } else {
            let _ = fs::remove_dir_all(&self.directory);
        }
    }
}
