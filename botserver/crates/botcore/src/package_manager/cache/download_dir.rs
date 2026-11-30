//! Where the download cache writes.
//!
//! The installers directory can be read-only: a packaged desktop install
//! points `BOTSERVER_INSTALLERS_PATH` at the bundled archives under the
//! program folder. Archives found there are still used, but a download is
//! written to a user-writable folder under the stack instead, so a component
//! that is not bundled no longer fails with "access denied".

use std::fs;
use std::path::{Path, PathBuf};

/// The folder under the stack that receives downloads when the installers
/// directory cannot be written.
pub(super) fn stack_download_dir() -> PathBuf {
    PathBuf::from(crate::shared::utils::get_stack_path())
        .join("cache")
        .join("downloads")
}

/// `dir` exists (or could be created) and a file can be written in it.
pub(super) fn is_writable(dir: &Path) -> bool {
    if !dir.exists() && fs::create_dir_all(dir).is_err() {
        return false;
    }
    let probe = dir.join(format!(".write-probe-{}", std::process::id()));
    match fs::write(&probe, b"") {
        Ok(()) => {
            if let Err(e) = fs::remove_file(&probe) {
                log::debug!("cannot remove cache write probe {}: {e}", probe.display());
            }
            true
        }
        Err(_) => false,
    }
}

/// The folder downloads go to: the installers directory itself when it can
/// be written, `fallback` otherwise.
pub(super) fn choose(read_dir: &Path, read_dir_writable: bool, fallback: PathBuf) -> PathBuf {
    if read_dir_writable {
        read_dir.to_path_buf()
    } else {
        fallback
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_writable_installers_dir_also_receives_downloads() {
        let dir = tempfile::tempdir().expect("temp dir");
        assert!(is_writable(dir.path()));
        assert_eq!(choose(dir.path(), true, dir.path().join("other")), dir.path());
    }

    #[test]
    fn a_read_only_installers_dir_sends_downloads_elsewhere() {
        let dir = tempfile::tempdir().expect("temp dir");
        // A path under a regular file can be neither created nor written,
        // as a program folder is for a standard user.
        let blocker = dir.path().join("file");
        fs::write(&blocker, b"x").expect("blocker file");
        let read_only = blocker.join("installers");
        assert!(!is_writable(&read_only));
        let fallback = dir.path().join("stack").join("cache").join("downloads");
        assert_eq!(choose(&read_only, false, fallback.clone()), fallback);
    }
}
