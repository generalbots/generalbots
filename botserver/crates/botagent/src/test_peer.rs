//! Test-only launcher for the Rust protocol peers from scripts/botcheck.
//! Build the standalone tool once before starting any timed duplex exchange.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use botlib::security::command_guard::SafeCommand;

fn helper_dir() -> &'static Path {
    static DIRECTORY: OnceLock<PathBuf> = OnceLock::new();
    DIRECTORY.get_or_init(|| {
        let test = std::env::current_exe().expect("test executable");
        let profile = test.parent().and_then(Path::parent).expect("Cargo profile");
        let name = format!("botserver-tools{}", std::env::consts::EXE_SUFFIX);
        if profile.join(&name).is_file() {
            return profile.to_owned();
        }
        let tools = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../../scripts/botcheck")
            .canonicalize()
            .expect("botcheck sources");
        // Keep this build separate from the outer Cargo target lock.
        let target = tools.join("target");
        let mut build = SafeCommand::new(env!("CARGO"))
            .and_then(|c| {
                c.args(&[
                    "build",
                    "--locked",
                    "--no-default-features",
                    "--features",
                    "tools",
                    "--bin",
                    "botserver-tools",
                    "--target-dir",
                    "target",
                ])
            })
            .and_then(|c| c.allow_path(tools.clone()).working_dir(&tools))
            .expect("guarded botcheck build");
        for key in [
            "PATH",
            "CARGO_HOME",
            "RUSTUP_HOME",
            "RUSTUP_TOOLCHAIN",
            "RUSTC",
        ] {
            if let Ok(value) = std::env::var(key) {
                build = build
                    .trusted_env(key, &value)
                    .expect("toolchain environment");
            }
        }
        let output = build.execute().expect("run botserver-tools build");
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        let debug = target.join("debug");
        assert!(debug.join(name).is_file(), "missing botserver-tools binary");
        debug
    })
}

pub(crate) fn command(peer: &str, mode: &str) -> SafeCommand {
    let dir = helper_dir();
    #[cfg(not(windows))]
    let launch = SafeCommand::new("sh")
        .and_then(|c| c.arg("-c"))
        .and_then(|c| c.trusted_shell_script_arg(r#"exec ./botserver-tools "$@""#))
        .and_then(|c| c.arg("peer"));
    #[cfg(windows)]
    let launch =
        SafeCommand::new("cmd").and_then(|c| c.args(&["/D", "/C", ".\\botserver-tools.exe"]));
    launch
        .and_then(|c| c.allow_path(dir.to_owned()).working_dir(dir))
        .and_then(|c| c.args(&[peer, mode]))
        .expect("guarded Rust peer command")
}
