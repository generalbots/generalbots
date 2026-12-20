//! #1633 — self-extracting desktop binary.
//!
//! The published executable is the normal `generalbots` app with a compressed
//! stack appended:
//!
//! ```text
//! [ executable ][ payload.tar.zst ][ trailer ]
//! trailer = magic(12) + offset(u64 LE) + length(u64 LE) + sha256(32)
//! ```
//!
//! First run verifies the trailer, extracts the payload into the per-user
//! stack directory and starts the same services the tarball installer uses.
//! Later runs see the `.payload-sha256` marker and skip extraction.
//!
//! `--verify`, `--extract-only` and `--version` are handled by `main` before
//! Tauri starts, so the payload can be inspected offline.

use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

use anyhow::{anyhow, Context, Result};
use sha2::{Digest, Sha256};

const MAGIC: &[u8; 12] = b"GB7PAYLOAD!!";
const TRAILER_LEN: u64 = 60;
const MARKER: &str = ".payload-sha256";

#[derive(Debug, Clone)]
pub struct Trailer {
    pub offset: u64,
    pub length: u64,
    pub sha256: [u8; 32],
}

impl Trailer {
    pub fn sha_hex(&self) -> String {
        hex::encode(self.sha256)
    }
}

pub fn stack_dir() -> PathBuf {
    if let Ok(path) = std::env::var("BOTSERVER_STACK_PATH") {
        return PathBuf::from(path);
    }
    super::data_root::default_stack(dirs::data_local_dir())
}

fn current_exe() -> Result<PathBuf> {
    std::env::current_exe().context("cannot locate the running executable")
}

/// Reads the trailer from an executable. `Ok(None)` means the file is a plain
/// development build with no payload appended.
pub fn read_trailer(path: &Path) -> Result<Option<Trailer>> {
    let mut file = File::open(path).with_context(|| format!("cannot open {}", path.display()))?;
    let len = file.metadata()?.len();
    if len < TRAILER_LEN {
        return Ok(None);
    }
    file.seek(SeekFrom::End(-(TRAILER_LEN as i64)))?;
    let mut trailer = [0u8; TRAILER_LEN as usize];
    file.read_exact(&mut trailer)?;
    if &trailer[..12] != MAGIC {
        return Ok(None);
    }
    let offset = u64::from_le_bytes(
        trailer[12..20]
            .try_into()
            .map_err(|_| anyhow!("invalid payload offset"))?,
    );
    let length = u64::from_le_bytes(
        trailer[20..28]
            .try_into()
            .map_err(|_| anyhow!("invalid payload length"))?,
    );
    let mut sha256 = [0u8; 32];
    sha256.copy_from_slice(&trailer[28..60]);
    if offset
        .checked_add(length)
        .map(|end| end > len - TRAILER_LEN)
        .unwrap_or(true)
    {
        return Err(anyhow!("payload trailer points outside the file"));
    }
    Ok(Some(Trailer {
        offset,
        length,
        sha256,
    }))
}

/// Verifies the trailer digest without extracting anything.
pub fn verify() -> Result<Trailer> {
    let exe = current_exe()?;
    let trailer = read_trailer(&exe)?.ok_or_else(|| {
        anyhow!(
            "{} has no embedded payload (development build)",
            exe.display()
        )
    })?;
    let digest = payload_digest(&exe, &trailer)?;
    if digest != trailer.sha256 {
        return Err(anyhow!(
            "payload checksum mismatch: expected {}, got {}",
            trailer.sha_hex(),
            hex::encode(digest)
        ));
    }
    Ok(trailer)
}

fn payload_digest(path: &Path, trailer: &Trailer) -> Result<[u8; 32]> {
    let mut file = File::open(path)?;
    file.seek(SeekFrom::Start(trailer.offset))?;
    let mut remaining = trailer.length;
    let mut hasher = Sha256::new();
    let mut buffer = vec![0u8; 64 * 1024];
    while remaining > 0 {
        let want = buffer.len().min(remaining as usize);
        let read = file.read(&mut buffer[..want])?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
        remaining -= read as u64;
    }
    if remaining != 0 {
        return Err(anyhow!("payload is truncated"));
    }
    Ok(hasher.finalize().into())
}

/// Extracts the embedded payload to the per-user stack directory. A plain
/// development build (no trailer) is a no-op.
pub fn extract_if_present() -> Result<Option<PathBuf>> {
    let exe = current_exe()?;
    let Some(trailer) = read_trailer(&exe)? else {
        return Ok(None);
    };
    let stack = stack_dir();
    let marker = stack.join(MARKER);
    if marker.exists() {
        if let Ok(previous) = fs::read_to_string(&marker) {
            if previous.trim() == trailer.sha_hex() {
                log::info!(
                    "payload {} already extracted into {}",
                    trailer.sha_hex(),
                    stack.display()
                );
                return Ok(Some(stack));
            }
        }
    }

    log::info!(
        "extracting embedded payload ({} bytes) into {}",
        trailer.length,
        stack.display()
    );
    let digest = payload_digest(&exe, &trailer)?;
    if digest != trailer.sha256 {
        return Err(anyhow!(
            "payload checksum mismatch: expected {}, got {}",
            trailer.sha_hex(),
            hex::encode(digest)
        ));
    }

    fs::create_dir_all(&stack).with_context(|| format!("cannot create {}", stack.display()))?;
    let mut file = File::open(&exe)?;
    file.seek(SeekFrom::Start(trailer.offset))?;
    let reader = file.take(trailer.length);
    let decoder = zstd::stream::read::Decoder::new(reader)
        .map_err(|error| anyhow!("payload is not valid zstd: {error}"))?;
    let mut archive = tar::Archive::new(decoder);
    archive
        .unpack(&stack)
        .map_err(|error| anyhow!("payload extraction failed: {error}"))?;
    fs::write(&marker, trailer.sha_hex())?;
    log::info!("payload extracted into {}", stack.display());
    Ok(Some(stack))
}

/// Whether the argument list is exactly `[exe, "--agent-runtime-remove-silent"]`.
/// Pure function so the matching rule is testable without side effects.
#[cfg(any(feature = "desktop-local", test))]
pub(crate) fn is_agent_runtime_remove_silent(args: &[String]) -> bool {
    args.len() == 2 && args[1] == "--agent-runtime-remove-silent"
}

/// Hidden uninstall switch (#4179): restore/clear only the file associations
/// this installation still owns, then exit without opening a window.
pub(crate) fn is_desktop_uninstall_clean(args: &[String]) -> bool {
    args.len() == 2 && args[1] == "--desktop-uninstall-clean"
}

/// Handles the offline inspection flags before Tauri starts. Returns the exit
/// code when one of them was used, `None` for a normal launch.
pub fn handle_cli() -> Option<i32> {
    let args: Vec<String> = std::env::args().collect();

    // The uninstaller switch must be the exact and only argument so it
    // cannot combine with --verify or other flags, and nothing else in
    // the argument list can change what it does.
    #[cfg(feature = "desktop-local")]
    if is_agent_runtime_remove_silent(&args) {
        return Some(handle_agent_runtime_remove_silent());
    }
    if is_desktop_uninstall_clean(&args) {
        let _ = crate::desktop::associations::cleanup_owned_associations();
        return Some(0);
    }

    if args.iter().any(|arg| arg == "--version") {
        println!("generalbots {}", crate::build_info::version());
        return Some(0);
    }
    if args.iter().any(|arg| arg == "--verify") {
        return Some(match verify() {
            Ok(trailer) => {
                println!(
                    "payload ok: {} bytes at offset {} (sha256 {})",
                    trailer.length,
                    trailer.offset,
                    trailer.sha_hex()
                );
                0
            }
            Err(error) => {
                eprintln!("payload verification failed: {error}");
                1
            }
        });
    }
    if args.iter().any(|arg| arg == "--extract-only") {
        return Some(match extract_if_present() {
            Ok(Some(stack)) => {
                println!("payload extracted into {}", stack.display());
                0
            }
            Ok(None) => {
                eprintln!("this executable has no embedded payload");
                1
            }
            Err(error) => {
                eprintln!("payload extraction failed: {error}");
                1
            }
        });
    }
    None
}

/// Runs the agent runtime removal silently for the NSIS uninstaller.
///
/// No window, no console flash (the exe is a GUI subsystem binary), no
/// server, no Tauri.  Resolves the stack path the same way the app does.
/// Returns 0 when there was nothing to remove or the removal worked,
/// non-zero otherwise.  Times out after 120 seconds.
#[cfg(feature = "desktop-local")]
fn handle_agent_runtime_remove_silent() -> i32 {
    use std::sync::mpsc;
    use std::time::Duration;

    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let code = run_agent_runtime_remove();
        let _ = tx.send(code);
    });

    match rx.recv_timeout(Duration::from_secs(120)) {
        Ok(code) => code,
        Err(_) => 1, // Timed out; let the uninstaller continue.
    }
}

#[cfg(feature = "desktop-local")]
fn run_agent_runtime_remove() -> i32 {
    let stack = crate::desktop::sidecar::Sidecar::stack_path();

    #[cfg(all(target_os = "windows", feature = "gblite"))]
    {
        let host = crate::desktop::agent_runtime::host::SystemHost;
        match crate::desktop::agent_runtime::remove_runtime(&host, &stack, false) {
            crate::desktop::agent_runtime::RemovalResult::Ok
            | crate::desktop::agent_runtime::RemovalResult::NotRegistered => 0,
            _ => 1,
        }
    }
    #[cfg(not(all(target_os = "windows", feature = "gblite")))]
    {
        let _ = stack;
        0 // Nothing to remove on this platform/edition.
    }
}

#[cfg(test)]
mod tests {
    use super::{read_trailer, Trailer};

    fn write_payload(path: &std::path::Path, body: &[u8]) -> Trailer {
        use sha2::{Digest, Sha256};
        let mut bytes = b"executable".to_vec();
        let offset = bytes.len() as u64;
        bytes.extend_from_slice(body);
        let length = body.len() as u64;
        bytes.extend_from_slice(b"GB7PAYLOAD!!");
        bytes.extend_from_slice(&offset.to_le_bytes());
        bytes.extend_from_slice(&length.to_le_bytes());
        let digest: [u8; 32] = Sha256::digest(body).into();
        bytes.extend_from_slice(&digest);
        std::fs::write(path, bytes).expect("write fixture");
        Trailer {
            offset,
            length,
            sha256: digest,
        }
    }

    #[test]
    fn reads_a_valid_trailer() {
        let path = std::env::temp_dir().join(format!("gb7-{}", uuid_like()));
        let expected = write_payload(&path, b"payload-bytes");
        let found = read_trailer(&path).expect("read").expect("trailer present");
        assert_eq!(found.offset, expected.offset);
        assert_eq!(found.length, expected.length);
        assert_eq!(found.sha256, expected.sha256);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn plain_binaries_have_no_trailer() {
        let path = std::env::temp_dir().join(format!("gb7-plain-{}", uuid_like()));
        std::fs::write(&path, b"not a payload").expect("write fixture");
        assert!(read_trailer(&path).expect("read").is_none());
        let _ = std::fs::remove_file(path);
    }

    fn uuid_like() -> String {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        format!("{nanos}")
    }
}

#[cfg(test)]
mod trailer_tests {
    use super::{read_trailer, Trailer, MAGIC, TRAILER_LEN};

    fn fixture(name: &str, bytes: &[u8]) -> std::path::PathBuf {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let path = std::env::temp_dir().join(format!("gb7-{name}-{nanos}"));
        std::fs::write(&path, bytes).expect("write fixture");
        path
    }

    fn trailer_bytes(offset: u64, length: u64, sha: [u8; 32]) -> Vec<u8> {
        let mut bytes = MAGIC.to_vec();
        bytes.extend_from_slice(&offset.to_le_bytes());
        bytes.extend_from_slice(&length.to_le_bytes());
        bytes.extend_from_slice(&sha);
        bytes
    }

    #[test]
    fn a_file_shorter_than_the_trailer_is_a_plain_build() {
        let path = fixture("short", b"tiny");
        assert!(read_trailer(&path).expect("read").is_none());
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn a_foreign_trailer_magic_is_ignored() {
        let mut bytes = b"executable".to_vec();
        bytes.extend_from_slice(&[0u8; TRAILER_LEN as usize]);
        let path = fixture("foreign", &bytes);
        assert!(read_trailer(&path).expect("read").is_none());
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn a_trailer_pointing_outside_the_file_is_an_error() {
        let mut bytes = b"executable".to_vec();
        // offset + length run past the trailer's own start.
        bytes.extend_from_slice(&trailer_bytes(10_000, 10_000, [0u8; 32]));
        let path = fixture("outside", &bytes);
        assert!(read_trailer(&path).is_err());
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn an_overflowing_range_is_an_error_not_a_panic() {
        let mut bytes = b"executable".to_vec();
        bytes.extend_from_slice(&trailer_bytes(u64::MAX, 2, [0u8; 32]));
        let path = fixture("overflow", &bytes);
        assert!(read_trailer(&path).is_err());
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn the_digest_is_rendered_as_lowercase_hex() {
        let mut sha = [0u8; 32];
        sha[0] = 0xab;
        sha[31] = 0x01;
        let trailer = Trailer {
            offset: 0,
            length: 0,
            sha256: sha,
        };
        let hex = trailer.sha_hex();
        assert_eq!(hex.len(), 64);
        assert!(hex.starts_with("ab"));
        assert!(hex.ends_with("01"));
        assert_eq!(hex, hex.to_lowercase());
    }
}

#[cfg(test)]
#[path = "payload_cli_tests.rs"]
mod cli_switch_tests;
