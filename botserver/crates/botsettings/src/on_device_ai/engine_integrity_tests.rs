//! Tests for the record of the installed engine files.

use super::*;

/// A folder under the system temp dir, removed when dropped.
struct Scratch(PathBuf);

impl Scratch {
    fn new() -> Self {
        let dir = std::env::temp_dir().join(format!("gb-engine-integrity-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).expect("temp dir");
        Self(dir)
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        if let Err(e) = std::fs::remove_dir_all(&self.0) {
            eprintln!("cannot remove {}: {e}", self.0.display());
        }
    }
}

fn engine() -> Scratch {
    let dir = Scratch::new();
    std::fs::write(dir.path().join("llama-server.exe"), b"server").expect("server");
    std::fs::write(dir.path().join("ggml-cuda.dll"), b"cuda").expect("dll");
    std::fs::write(dir.path().join("README.md"), b"not loaded").expect("readme");
    dir
}

#[test]
fn only_the_server_and_its_libraries_are_tracked() {
    assert!(is_tracked("llama-server.exe"));
    assert!(is_tracked("llama-server"));
    assert!(is_tracked("cublasLt64_13.dll"));
    assert!(is_tracked("libggml.so.1"));
    assert!(!is_tracked("llama-cli.exe"));
    assert!(!is_tracked(".engine-build"));
    assert!(!is_tracked("README.md"));
}

#[test]
fn an_unchanged_engine_is_intact() {
    let dir = engine();
    record(dir.path()).expect("record");
    let text = std::fs::read_to_string(dir.path().join(MANIFEST_FILE)).expect("manifest");
    assert_eq!(text.lines().count(), 2);
    std::fs::write(dir.path().join("README.md"), b"edited").expect("untracked edit");
    assert_eq!(check(dir.path()), Ok(Verdict::Intact));
}

#[test]
fn a_changed_removed_or_added_library_is_reported() {
    let dir = engine();
    record(dir.path()).expect("record");
    std::fs::write(dir.path().join("ggml-cuda.dll"), b"patched").expect("patch");
    assert_eq!(check(dir.path()), Ok(Verdict::Changed("ggml-cuda.dll".to_string())));

    let dir = engine();
    record(dir.path()).expect("record");
    std::fs::remove_file(dir.path().join("ggml-cuda.dll")).expect("remove");
    assert_eq!(check(dir.path()), Ok(Verdict::Changed("ggml-cuda.dll".to_string())));

    let dir = engine();
    record(dir.path()).expect("record");
    std::fs::write(dir.path().join("version.dll"), b"planted").expect("plant");
    assert_eq!(check(dir.path()), Ok(Verdict::Changed("version.dll".to_string())));
}

#[test]
fn an_engine_without_a_record_is_recorded_at_its_first_start() {
    let dir = engine();
    assert_eq!(check(dir.path()), Ok(Verdict::Recorded));
    assert!(dir.path().join(MANIFEST_FILE).is_file());
    assert_eq!(check(dir.path()), Ok(Verdict::Intact));
}

#[test]
fn a_changed_engine_refuses_to_start_with_the_integrity_code() {
    let dir = engine();
    record(dir.path()).expect("record");
    forget();
    std::fs::write(dir.path().join("llama-server.exe"), b"other").expect("replace");
    let reason = verify_before_start(dir.path()).expect_err("refused");
    assert!(reason.starts_with(CODE_ENGINE_INTEGRITY), "{reason}");
}

#[test]
fn a_manual_verification_ignores_the_start_cache_and_clears_the_verdict() {
    let dir = engine();
    record(dir.path()).expect("record");
    forget();
    std::fs::write(dir.path().join("ggml-cuda.dll"), b"patched").expect("patch");
    assert!(verify_before_start(dir.path()).is_err());
    assert!(damaged());

    std::fs::write(dir.path().join("ggml-cuda.dll"), b"cuda").expect("restore");
    assert_eq!(verify(dir.path()), Ok(Verdict::Intact));
    assert!(!damaged());

    let fresh = engine();
    assert_eq!(verify(fresh.path()), Ok(Verdict::Recorded));
    assert_eq!(verify(fresh.path()), Ok(Verdict::Intact));
}

#[test]
fn libraries_under_bin_are_tracked_too() {
    let dir = Scratch::new();
    std::fs::create_dir_all(dir.path().join("bin")).expect("bin");
    std::fs::write(dir.path().join("bin").join("llama-server"), b"server").expect("server");
    std::fs::write(dir.path().join("bin").join("libllama.so"), b"lib").expect("lib");
    record(dir.path()).expect("record");
    std::fs::write(dir.path().join("bin").join("libllama.so"), b"swapped").expect("swap");
    assert_eq!(check(dir.path()), Ok(Verdict::Changed("bin/libllama.so".to_string())));
}
