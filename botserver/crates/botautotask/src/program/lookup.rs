//! #3224 — resolving a program reference against the bot's repository.
//!
//! A reference resolves to `{bot}.gbdialog/{name}.bas`. Three outcomes are
//! possible, each a typed refusal the run ledger records verbatim:
//!
//! * [`ProgramLookup::InRepo`] — the committed source, its relative path and a
//!   content fingerprint the run stores at bind time;
//! * [`ProgramLookup::Missing`] — a valid repo tool that is not committed
//!   ([`REASON_PROGRAM_MISSING`]); deleting the file pauses the run instead of
//!   silently skipping a checkpoint;
//! * [`ProgramLookup::NotInRepo`] — the reference denotes a private store
//!   ([`REASON_PROGRAM_NOT_IN_REPO`]); the source is never read and the program
//!   is never executed.

use uuid::Uuid;

use super::{ProgramName, ProgramNameError, REASON_PROGRAM_MISSING, REASON_PROGRAM_NOT_IN_REPO, REASON_PROGRAM_REF_INVALID};
use crate::types::BotSourceOps;

/// A program found in the bot's `.gbdialog`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RepoProgram {
    /// Path relative to the `.gbdialog` root (`{name}.bas`).
    pub relative_path: String,
    /// Committed BASIC source.
    pub source: String,
    /// Bind-time fingerprint of the source (`fnv1a64:<hex>`).
    pub content_hash: String,
}

/// Outcome of resolving a program reference.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProgramLookup {
    /// The program is committed in the bot's repository.
    InRepo(RepoProgram),
    /// The reference is a valid repo tool with no committed source.
    Missing { name: String, relative_path: String },
    /// The reference names something that is not a repo tool.
    NotInRepo { location: String },
    /// The reference cannot be parsed at all.
    InvalidRef { detail: String },
}

impl ProgramLookup {
    /// Machine code recorded when the lookup is not usable, `None` when found.
    #[must_use]
    pub fn refusal_code(&self) -> Option<&'static str> {
        match self {
            Self::InRepo(_) => None,
            Self::Missing { .. } => Some(REASON_PROGRAM_MISSING),
            Self::NotInRepo { .. } => Some(REASON_PROGRAM_NOT_IN_REPO),
            Self::InvalidRef { .. } => Some(REASON_PROGRAM_REF_INVALID),
        }
    }
}

/// Reads one repo source by bare file name. Implemented over
/// [`BotSourceOps`] by [`SourceOpsReader`]; tests use an in-memory reader.
pub trait ProgramReader {
    /// Committed content of `file_name` inside `.gbdialog`, `None` when absent.
    fn read_program_source(&self, file_name: &str) -> Result<Option<String>, String>;
}

/// [`ProgramReader`] over the bot's git source facade.
pub struct SourceOpsReader<'a> {
    sources: &'a dyn BotSourceOps,
    bot_id: Uuid,
}

impl<'a> SourceOpsReader<'a> {
    #[must_use]
    pub fn new(sources: &'a dyn BotSourceOps, bot_id: Uuid) -> Self {
        Self { sources, bot_id }
    }
}

impl ProgramReader for SourceOpsReader<'_> {
    fn read_program_source(&self, file_name: &str) -> Result<Option<String>, String> {
        self.sources
            .read_source(self.bot_id, file_name)
            .map_err(|e| e.to_string())
    }
}

/// Resolves `raw` for `bot_name` through `reader`.
#[must_use]
pub fn resolve(reader: &dyn ProgramReader, bot_name: &str, raw: &str) -> ProgramLookup {
    let name = match ProgramName::parse_for_bot(raw, bot_name) {
        Ok(name) => name,
        Err(error) => return from_name_error(error),
    };
    let file_name = name.file_name();
    match reader.read_program_source(&file_name) {
        Ok(Some(source)) => ProgramLookup::InRepo(RepoProgram {
            relative_path: name.relative_path(),
            content_hash: content_hash(&source),
            source,
        }),
        Ok(None) | Err(_) => ProgramLookup::Missing {
            name: name.as_str().to_string(),
            relative_path: name.relative_path(),
        },
    }
}

/// Resolves a reference already validated into a [`ProgramName`].
#[must_use]
pub fn resolve_name(reader: &dyn ProgramReader, name: &ProgramName) -> ProgramLookup {
    let file_name = name.file_name();
    match reader.read_program_source(&file_name) {
        Ok(Some(source)) => ProgramLookup::InRepo(RepoProgram {
            relative_path: name.relative_path(),
            content_hash: content_hash(&source),
            source,
        }),
        Ok(None) | Err(_) => ProgramLookup::Missing {
            name: name.as_str().to_string(),
            relative_path: name.relative_path(),
        },
    }
}

fn from_name_error(error: ProgramNameError) -> ProgramLookup {
    match error {
        ProgramNameError::NotInRepo { location } => ProgramLookup::NotInRepo { location },
        other => ProgramLookup::InvalidRef {
            detail: other.to_string(),
        },
    }
}

/// Fingerprint of a program at bind time. Two revisions of the same file hash
/// differently, which is what marks a run stale after an edit; it is not a
/// cryptographic digest and never guards a secret.
#[must_use]
pub fn content_hash(source: &str) -> String {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in source.as_bytes() {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    format!("fnv1a64:{hash:016x}")
}

/// Returns whether a bound program may still execute.
///
/// A run is bound to the source fingerprint it was approved against. Any
/// missing or empty fingerprint is treated as stale so legacy/incomplete rows
/// cannot silently execute a repository program. This is deliberately kept as
/// a small pure gate so checkpoint runners can apply the same rule before
/// invoking the Rhai sandbox.
#[must_use]
pub fn is_stale(bound_hash: Option<&str>, current_hash: Option<&str>) -> bool {
    match (bound_hash.map(str::trim), current_hash.map(str::trim)) {
        (Some(bound), Some(current)) if !bound.is_empty() && !current.is_empty() => {
            bound != current
        }
        _ => true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    struct MemoryReader {
        files: HashMap<String, String>,
    }

    impl MemoryReader {
        fn with(files: &[(&str, &str)]) -> Self {
            Self {
                files: files
                    .iter()
                    .map(|(name, body)| ((*name).to_string(), (*body).to_string()))
                    .collect(),
            }
        }
    }

    impl ProgramReader for MemoryReader {
        fn read_program_source(&self, file_name: &str) -> Result<Option<String>, String> {
            Ok(self.files.get(file_name).cloned())
        }
    }

    #[test]
    fn resolves_the_source_of_truth_path() {
        let reader = MemoryReader::with(&[("restock.bas", "TALK \"ok\"\n")]);
        let lookup = resolve(&reader, "beiner", "tool:restock");
        match lookup {
            ProgramLookup::InRepo(program) => {
                assert_eq!(program.relative_path, "restock.bas");
                assert_eq!(program.source, "TALK \"ok\"\n");
                assert!(program.content_hash.starts_with("fnv1a64:"));
            }
            other => assert!(false, "expected a repo program, got {other:?}"),
        }
    }

    #[test]
    fn a_removed_program_is_a_typed_missing_refusal() {
        let reader = MemoryReader::with(&[]);
        let lookup = resolve(&reader, "beiner", "tool:restock");
        assert_eq!(lookup.refusal_code(), Some(REASON_PROGRAM_MISSING));
        assert_eq!(
            lookup,
            ProgramLookup::Missing {
                name: "restock".to_string(),
                relative_path: "restock.bas".to_string(),
            }
        );
    }

    #[test]
    fn a_private_store_reference_is_refused_and_never_read() {
        let reader = MemoryReader::with(&[("restock.bas", "TALK \"private\"")]);
        for raw in ["file:/tmp/restock.bas", "db:42", "goals/restock", "other/restock"] {
            let lookup = resolve(&reader, "beiner", raw);
            assert_eq!(
                lookup.refusal_code(),
                Some(REASON_PROGRAM_NOT_IN_REPO),
                "{raw} resolved to {lookup:?}"
            );
        }
    }

    #[test]
    fn the_same_source_hashes_the_same_and_an_edit_does_not() {
        assert_eq!(content_hash("TALK \"a\"\n"), content_hash("TALK \"a\"\n"));
        assert_ne!(content_hash("TALK \"a\"\n"), content_hash("TALK \"b\"\n"));
    }

    #[test]
    fn an_edited_or_missing_fingerprint_is_stale() {
        let original = content_hash("TALK \"a\"\n");
        let edited = content_hash("TALK \"b\"\n");
        assert!(!is_stale(Some(&original), Some(&original)));
        assert!(is_stale(Some(&original), Some(&edited)));
        assert!(is_stale(Some(&original), None));
        assert!(is_stale(None, Some(&original)));
        assert!(is_stale(Some("  "), Some(&original)));
    }

    #[test]
    fn resolve_name_reuses_a_validated_name() {
        let reader = MemoryReader::with(&[("restock.bas", "RETURN 1")]);
        let name = ProgramName::parse("tool:restock").ok();
        let lookup = name.map(|name| resolve_name(&reader, &name));
        assert!(matches!(lookup, Some(ProgramLookup::InRepo(_))));
    }
}
