use super::*;

use std::fs;
use std::io::{self, Cursor, Read};
use std::path::Path;

fn dir_entries(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(dir)
        .expect("read staging dir")
        .map(|entry| {
            entry
                .expect("dir entry")
                .file_name()
                .to_string_lossy()
                .into_owned()
        })
        .collect();
    names.sort();
    names
}

struct CancellingReader {
    remaining: usize,
    delivered: usize,
    cancel_at: usize,
    cancel: CancelSignal,
}

impl Read for CancellingReader {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if self.remaining == 0 {
            return Ok(0);
        }
        let len = buf.len().min(self.remaining);
        buf[..len].fill(b'z');
        self.remaining -= len;
        self.delivered += len;
        if self.delivered >= self.cancel_at {
            self.cancel.cancel();
        }
        Ok(len)
    }
}

struct OversizeReader {
    remaining: usize,
}

impl Read for OversizeReader {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if self.remaining == 0 {
            return Ok(0);
        }
        let len = buf.len().min(self.remaining);
        buf[..len].fill(b'x');
        self.remaining -= len;
        Ok(len)
    }
}

struct FailingReader {
    first: bool,
}

impl Read for FailingReader {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if self.first && !buf.is_empty() {
            self.first = false;
            let len = buf.len().min(8);
            buf[..len].fill(b'e');
            return Ok(len);
        }
        Err(io::Error::new(io::ErrorKind::Other, "stream boom"))
    }
}

#[test]
fn cancellation_stops_staging_early_and_leaves_no_temp_files() {
    let temp = tempfile::tempdir().expect("tempdir");
    let dir = temp.path();
    fs::write(dir.join("keep.txt"), b"keep").expect("sentinel");
    let cancel = CancelSignal::new();
    let total = STAGE_CHUNK_BYTES * 16;
    let reader = CancellingReader {
        remaining: total,
        delivered: 0,
        cancel_at: STAGE_CHUNK_BYTES + 1024,
        cancel: cancel.clone(),
    };
    let outcome = scan_reader_cancellable_in(dir, reader, &cancel);
    let bytes_read = match outcome {
        CancellableScanOutcome::Cancelled { bytes_read } => bytes_read,
        other => panic!("expected a typed Cancelled outcome, got {other:?}"),
    };
    assert_eq!(bytes_read, STAGE_CHUNK_BYTES * 2);
    assert!(bytes_read < total, "cancellation must stop before EOF");
    assert_eq!(
        dir_entries(dir),
        vec!["keep.txt".to_string()],
        "cancelled staging must leave no temporary file"
    );
}

#[test]
fn oversized_stream_is_rejected_and_temp_file_is_removed() {
    let temp = tempfile::tempdir().expect("tempdir");
    let dir = temp.path();
    fs::write(dir.join("keep.txt"), b"keep").expect("sentinel");
    let total = MAX_SCAN_BYTES + STAGE_CHUNK_BYTES;
    let outcome = scan_reader_cancellable_in(
        dir,
        OversizeReader { remaining: total },
        &CancelSignal::new(),
    );
    match outcome {
        CancellableScanOutcome::Completed(ByteScanVerdict::Failed { detail }) => {
            assert!(
                detail.contains("payload exceeds"),
                "unexpected oversize detail: {detail}"
            );
        }
        other => panic!("expected typed oversize failure, got {other:?}"),
    }
    assert_eq!(
        dir_entries(dir),
        vec!["keep.txt".to_string()],
        "oversize rejection must leave no temporary file"
    );
}

#[test]
fn pre_cancelled_signal_returns_typed_cancelled_without_creating_temp_files() {
    let temp = tempfile::tempdir().expect("tempdir");
    let dir = temp.path().join("staging-not-created");
    let cancel = CancelSignal::new();
    cancel.cancel();
    let outcome = scan_reader_cancellable_in(&dir, Cursor::new(vec![b'x'; 1024]), &cancel);
    assert_eq!(outcome, CancellableScanOutcome::Cancelled { bytes_read: 0 });
    assert!(!dir.exists(), "pre-cancelled staging must not create a directory");
    assert_eq!(
        scan_bytes_cancellable(b"payload", &cancel),
        CancellableScanOutcome::Cancelled { bytes_read: 0 }
    );
}

#[test]
fn staged_payload_drop_removes_temp_file_after_success() {
    let temp = tempfile::tempdir().expect("tempdir");
    let dir = temp.path();
    let payload = b"successful staging cleanup";
    let outcome = stage_reader_in(dir, Cursor::new(payload.to_vec()), &CancelSignal::new());
    let staged = match outcome {
        StageOutcome::Staged(staged) => staged,
        other => panic!("expected staged payload, got {}", outcome_label(&other)),
    };
    assert_eq!(staged.bytes(), payload.len());
    assert_eq!(fs::read(staged.path()).expect("staged bytes"), payload);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let file_mode = fs::metadata(staged.path())
            .expect("staged metadata")
            .permissions()
            .mode()
            & 0o777;
        assert_eq!(file_mode, 0o600, "staged payload must be owner-only");
        let dir_mode = fs::metadata(dir)
            .expect("staging dir metadata")
            .permissions()
            .mode()
            & 0o777;
        assert_eq!(dir_mode, 0o700, "staging dir must be owner-only");
    }
    let path = staged.path().to_path_buf();
    drop(staged);
    assert!(!path.exists(), "drop must remove the staged payload");
    assert!(dir_entries(dir).is_empty());
}

#[test]
fn stream_read_error_fails_closed_and_removes_temp_file() {
    let temp = tempfile::tempdir().expect("tempdir");
    let dir = temp.path();
    fs::write(dir.join("keep.txt"), b"keep").expect("sentinel");
    let outcome = stage_reader_in(
        dir,
        FailingReader { first: true },
        &CancelSignal::new(),
    );
    match outcome {
        StageOutcome::Failed(detail) => {
            assert!(detail.contains("stream read"), "unexpected detail: {detail}");
        }
        other => panic!("expected typed failure, got {}", outcome_label(&other)),
    }
    assert_eq!(
        dir_entries(dir),
        vec!["keep.txt".to_string()],
        "failed staging must leave no temporary file"
    );
}

fn outcome_label(outcome: &StageOutcome) -> &'static str {
    match outcome {
        StageOutcome::Staged(_) => "staged",
        StageOutcome::Cancelled { .. } => "cancelled",
        StageOutcome::Failed(_) => "failed",
    }
}
