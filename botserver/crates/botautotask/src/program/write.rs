//! #3224 — writing a generated program into the bot's git-owned `.gbdialog`.
//!
//! The write goes through the same repository facade the editor and the
//! event dispatcher use ([`BotSourceOps::write_sources`]): the file lands in
//! the bot's ALM repository, is committed and pushed, and `git_bot_monitor`
//! materializes it into the work layout for `DriveCompiler`. There is no
//! goals-private write path — a bot without a git project is refused with
//! [`REASON_PROGRAM_REPO_REQUIRED`] instead of silently writing to a store the
//! next sync would overwrite.
//!
//! Writes are idempotent: the target is always the flat
//! `{name}.bas`, and an unchanged program (same header, same body) is not
//! committed again, so regenerating a program never duplicates a file or adds
//! an empty commit.

use uuid::Uuid;

use super::header::{self, ProgramHeader};
use super::{ProgramName, REASON_PROGRAM_REPO_REQUIRED};
use crate::types::{AutoTaskState, BotSourceOps};

/// A program to generate. `name` is stable for a given key result, which is
/// what makes a regeneration overwrite the same file.
#[derive(Debug, Clone)]
pub struct ProgramSpec<'a> {
    pub name: &'a ProgramName,
    pub objective: &'a str,
    pub key_result: Option<&'a str>,
    pub body: &'a str,
}

/// Result of a program write.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProgramWrite {
    /// A new or changed program was committed.
    Written {
        relative_path: String,
        content_hash: String,
    },
    /// The committed program already had this exact content; nothing changed.
    Unchanged {
        relative_path: String,
        content_hash: String,
    },
}

impl ProgramWrite {
    /// Path relative to `.gbdialog`.
    #[must_use]
    pub fn relative_path(&self) -> &str {
        match self {
            Self::Written { relative_path, .. } | Self::Unchanged { relative_path, .. } => {
                relative_path
            }
        }
    }

    /// Fingerprint stored by the run at bind time.
    #[must_use]
    pub fn content_hash(&self) -> &str {
        match self {
            Self::Written { content_hash, .. } | Self::Unchanged { content_hash, .. } => {
                content_hash
            }
        }
    }

    /// True when the commit was skipped because the file was already current.
    #[must_use]
    pub fn unchanged(&self) -> bool {
        matches!(self, Self::Unchanged { .. })
    }
}

/// Why a program could not be written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProgramWriteError {
    /// The bot has no git repository; a program has no source of truth there.
    RepoRequired,
    /// The repository write failed.
    Repo(String),
}

impl ProgramWriteError {
    /// Machine code for the caller's response/ledger.
    #[must_use]
    pub fn code(&self) -> &'static str {
        match self {
            Self::RepoRequired => REASON_PROGRAM_REPO_REQUIRED,
            Self::Repo(_) => super::REASON_PROGRAM_WRITE_FAILED,
        }
    }
}

impl std::fmt::Display for ProgramWriteError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::RepoRequired => write!(f, "bot has no git repository for its .gbdialog"),
            Self::Repo(detail) => write!(f, "program write failed: {detail}"),
        }
    }
}

/// Reads and writes one repo file. Implemented over [`BotSourceOps`] by
/// [`SourceOpsWriter`]; tests use an in-memory writer.
pub trait ProgramWriter {
    /// Current committed content of `file_name`, `None` when absent.
    fn read_program(&self, file_name: &str) -> Result<Option<String>, String>;
    /// Commits `content` as `file_name`, returning the written file names.
    fn write_program(&self, file_name: &str, content: &str, message: &str) -> Result<Vec<String>, String>;
}

/// [`ProgramWriter`] over the bot's git source facade.
pub struct SourceOpsWriter<'a> {
    sources: &'a dyn BotSourceOps,
    bot_id: Uuid,
}

impl<'a> SourceOpsWriter<'a> {
    #[must_use]
    pub fn new(sources: &'a dyn BotSourceOps, bot_id: Uuid) -> Self {
        Self { sources, bot_id }
    }
}

impl ProgramWriter for SourceOpsWriter<'_> {
    fn read_program(&self, file_name: &str) -> Result<Option<String>, String> {
        self.sources
            .read_source(self.bot_id, file_name)
            .map_err(|e| e.to_string())
    }

    fn write_program(&self, file_name: &str, content: &str, message: &str) -> Result<Vec<String>, String> {
        let files = vec![(file_name.to_string(), content.to_string())];
        self.sources
            .write_sources(self.bot_id, &files, message)
            .map_err(|e| e.to_string())
    }
}

/// Writes `spec` into the bot's repository through `writer`.
pub fn write_to(writer: &dyn ProgramWriter, spec: &ProgramSpec<'_>) -> Result<ProgramWrite, ProgramWriteError> {
    let content = render(spec);
    let file_name = spec.name.file_name();
    match writer.read_program(&file_name) {
        Ok(Some(current)) if current == content => {
            return Ok(ProgramWrite::Unchanged {
                relative_path: spec.name.relative_path(),
                content_hash: super::lookup::content_hash(&content),
            });
        }
        Ok(_) => {}
        Err(error) => {
            // An unreadable checkout is not evidence that the program is
            // absent: log it and let the write surface the real failure.
            log::warn!(
                "[autotask] program {} could not be read from the repository: {error}",
                spec.name.as_str()
            );
        }
    }
    let message = commit_message(spec);
    writer
        .write_program(&file_name, &content, &message)
        .map_err(ProgramWriteError::Repo)?;
    Ok(ProgramWrite::Written {
        relative_path: spec.name.relative_path(),
        content_hash: super::lookup::content_hash(&content),
    })
}

/// Renders the committed source: generated header plus body.
#[must_use]
pub fn render(spec: &ProgramSpec<'_>) -> String {
    header::apply(spec.body, &ProgramHeader::new(spec.objective, spec.key_result))
}

/// Commit message naming the objective so the repository history is readable.
fn commit_message(spec: &ProgramSpec<'_>) -> String {
    let objective = ProgramHeader::new(spec.objective, None);
    format!(
        "autotask: program {} for objective {}",
        spec.name.as_str(),
        objective.objective()
    )
}

/// Writes `spec` into the bot's git-owned `.gbdialog`.
///
/// Returns [`ProgramWriteError::RepoRequired`] when the bot has no repository:
/// there is deliberately no fallback to a goals-private store or a database
/// blob, because neither is materialized into the runtime `.gbdialog`.
pub fn write_program(
    state: &dyn AutoTaskState,
    bot_id: Uuid,
    spec: &ProgramSpec<'_>,
) -> Result<ProgramWrite, ProgramWriteError> {
    let sources = state.source_ops().ok_or(ProgramWriteError::RepoRequired)?;
    write_to(&SourceOpsWriter::new(sources, bot_id), spec)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::collections::HashMap;

    #[derive(Default)]
    struct MemoryWriter {
        files: RefCell<HashMap<String, String>>,
        writes: RefCell<Vec<String>>,
    }

    impl ProgramWriter for MemoryWriter {
        fn read_program(&self, file_name: &str) -> Result<Option<String>, String> {
            Ok(self.files.borrow().get(file_name).cloned())
        }

        fn write_program(&self, file_name: &str, content: &str, _message: &str) -> Result<Vec<String>, String> {
            self.files
                .borrow_mut()
                .insert(file_name.to_string(), content.to_string());
            self.writes.borrow_mut().push(file_name.to_string());
            Ok(vec![file_name.to_string()])
        }
    }

    fn name(raw: &str) -> ProgramName {
        match ProgramName::parse(raw) {
            Ok(name) => name,
            Err(error) => panic!("test name {raw} is invalid: {error}"),
        }
    }

    fn spec<'a>(name: &'a ProgramName, body: &'a str) -> ProgramSpec<'a> {
        ProgramSpec {
            name,
            objective: "Grow repeat sales",
            key_result: Some("Restock low SKUs"),
            body,
        }
    }

    #[test]
    fn writes_through_to_the_gbdialog_path() {
        let writer = MemoryWriter::default();
        let restock = name("tool:restock");
        let result = write_to(&writer, &spec(&restock, "TALK \"restock\"\n"));
        assert!(matches!(&result, Ok(ProgramWrite::Written { .. })));
        assert_eq!(result.map(|w| w.relative_path().to_string()), Ok("restock.bas".to_string()));
        let files = writer.files.borrow();
        let body = files.get("restock.bas").cloned().unwrap_or_default();
        assert!(body.contains("' objective: Grow repeat sales"));
        assert!(body.contains("TALK \"restock\""));
        assert_eq!(files.len(), 1);
    }

    #[test]
    fn regenerating_the_same_program_does_not_duplicate_the_file() {
        let writer = MemoryWriter::default();
        let restock = name("tool:restock");
        let first = write_to(&writer, &spec(&restock, "TALK \"restock\"\n"));
        let second = write_to(&writer, &spec(&restock, "TALK \"restock\"\n"));
        assert!(matches!(&first, Ok(ProgramWrite::Written { .. })));
        assert!(matches!(&second, Ok(ProgramWrite::Unchanged { .. })));
        assert_eq!(writer.files.borrow().len(), 1);
        assert_eq!(writer.writes.borrow().len(), 1);
        assert_eq!(first.map(|w| w.content_hash().to_string()), second.map(|w| w.content_hash().to_string()));
    }

    #[test]
    fn a_changed_body_is_committed_over_the_same_file() {
        let writer = MemoryWriter::default();
        let restock = name("tool:restock");
        let _ = write_to(&writer, &spec(&restock, "TALK \"one\"\n"));
        let updated = write_to(&writer, &spec(&restock, "TALK \"two\"\n"));
        assert!(matches!(&updated, Ok(ProgramWrite::Written { .. })));
        assert_eq!(writer.files.borrow().len(), 1);
        assert!(writer.files.borrow().get("restock.bas").cloned().unwrap_or_default().contains("two"));
    }

    #[test]
    fn the_committed_source_carries_one_header() {
        let writer = MemoryWriter::default();
        let restock = name("tool:restock");
        let _ = write_to(&writer, &spec(&restock, "TALK \"one\"\n"));
        let _ = write_to(&writer, &spec(&restock, "TALK \"two\"\n"));
        let body = writer.files.borrow().get("restock.bas").cloned().unwrap_or_default();
        assert_eq!(body.matches(header::HEADER_MARKER).count(), 1);
    }

    #[test]
    fn a_repo_required_error_has_a_machine_code() {
        let error = ProgramWriteError::RepoRequired;
        assert_eq!(error.code(), "program_repo_required");
        assert!(error.to_string().contains("git repository"));
    }
}
