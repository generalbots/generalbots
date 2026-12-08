//! #3224 — an AutoTask program is a bot source, never a goals-private store.
//!
//! Programs live in the bot's **git-owned** `.gbdialog` (reform #1501/#1505):
//! `git_bot_monitor` materializes that directory and `DriveCompiler` turns
//! `{name}.bas` into `{name}.ast`. A goal run addresses a program as
//! `tool:<name>` (or `{bot}/<name>`), and the reference always resolves to
//! `{bot}.gbdialog/{name}.bas` — flat, because materialization copies only the
//! `.gbdialog` root and the compiler names the tool after the last path
//! segment. A reference that points at any other location is a private-store
//! reference: it is refused with [`REASON_PROGRAM_NOT_IN_REPO`] and never
//! executed.
//!
//! The generated program carries a header naming the objective and key result
//! ([`header`]), is written through the repository facade ([`write`]) so the
//! same program is overwritten instead of duplicated, and is only removed when
//! no other run references it ([`removal`]).

pub mod authoring;
pub mod header;
pub mod lookup;
pub mod references_sql;
pub mod removal;
pub mod write;

// Checkpoint runners use the same fingerprint implementation as authoring and
// repository lookup; keeping one exported gate prevents hash drift.
pub use lookup::{content_hash, is_stale};

/// Machine code: the run referenced a program that is not in the repository.
pub const REASON_PROGRAM_MISSING: &str = "program_missing";
/// Machine code: the reference names a private store, not a repo tool.
pub const REASON_PROGRAM_NOT_IN_REPO: &str = "program_not_in_repo";
/// Machine code: the reference could not be parsed into a tool name.
pub const REASON_PROGRAM_REF_INVALID: &str = "program_ref_invalid";
/// Machine code: a write was requested for a bot with no git repository.
pub const REASON_PROGRAM_REPO_REQUIRED: &str = "program_repo_required";
/// Machine code: the repository refused a program write (#3228).
pub const REASON_PROGRAM_WRITE_FAILED: &str = "program_write_failed";

/// Longest accepted program (tool) name.
pub const MAX_NAME_CHARS: usize = 64;

/// Stems that name special bot files and can never become a program: `start`
/// runs on every session, `tables` is parsed at compile time, and the compiler
/// regenerates `config`/prompt manifests next to each tool.
pub const RESERVED_STEMS: [&str; 4] = ["start", "tables", "config", "prompt"];

/// A validated program tool name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProgramName {
    name: String,
}

/// Why a program reference is unusable.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProgramNameError {
    /// The reference is empty.
    Empty,
    /// The reference names a store that is not the bot's `.gbdialog`
    /// (a scheme such as `file:`/`db:`, another bot, or a nested path).
    NotInRepo { location: String },
    /// A tool name the flat `.gbdialog` cannot carry.
    Invalid,
}

impl ProgramNameError {
    /// Machine code for the run ledger / API error payload.
    #[must_use]
    pub fn code(&self) -> &'static str {
        match self {
            Self::Empty | Self::Invalid => REASON_PROGRAM_REF_INVALID,
            Self::NotInRepo { .. } => REASON_PROGRAM_NOT_IN_REPO,
        }
    }
}

impl std::fmt::Display for ProgramNameError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Empty => write!(f, "empty program reference"),
            Self::NotInRepo { location } => {
                write!(f, "program reference '{location}' is not in the bot repository")
            }
            Self::Invalid => write!(f, "invalid program tool name"),
        }
    }
}

impl ProgramName {
    /// Parses a reference without a bot context. The `{bot}/{name}` form is
    /// accepted only through [`Self::parse_for_bot`], where the bot segment can
    /// be verified; here it is a foreign location.
    pub fn parse(raw: &str) -> Result<Self, ProgramNameError> {
        Self::parse_for_bot(raw, "")
    }

    /// Parses `tool:<name>`, a bare `<name>`, or `{bot}/<name>` when the bot
    /// segment matches `bot_name`. Everything else is a private store.
    pub fn parse_for_bot(raw: &str, bot_name: &str) -> Result<Self, ProgramNameError> {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            return Err(ProgramNameError::Empty);
        }
        if let Some(rest) = trimmed.strip_prefix("tool:") {
            return Self::from_stem(rest);
        }
        if trimmed.contains(':') {
            return Err(ProgramNameError::NotInRepo {
                location: trimmed.to_string(),
            });
        }
        if trimmed.contains('/') {
            let mut parts = trimmed.split('/');
            let (Some(owner), Some(stem), None) = (parts.next(), parts.next(), parts.next()) else {
                return Err(ProgramNameError::NotInRepo {
                    location: trimmed.to_string(),
                });
            };
            if owner != bot_name || bot_name.is_empty() {
                return Err(ProgramNameError::NotInRepo {
                    location: trimmed.to_string(),
                });
            }
            return Self::from_stem(stem);
        }
        Self::from_stem(trimmed)
    }

    fn from_stem(raw: &str) -> Result<Self, ProgramNameError> {
        let stem = raw.trim().trim_end_matches(".bas").trim();
        if stem.is_empty() || stem.chars().count() > MAX_NAME_CHARS {
            return Err(ProgramNameError::Invalid);
        }
        if stem == "." || stem == ".." {
            return Err(ProgramNameError::Invalid);
        }
        let valid = stem
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-');
        if !valid {
            return Err(ProgramNameError::Invalid);
        }
        if RESERVED_STEMS
            .iter()
            .any(|reserved| reserved.eq_ignore_ascii_case(stem))
        {
            return Err(ProgramNameError::Invalid);
        }
        Ok(Self {
            name: stem.to_string(),
        })
    }

    /// The bare tool name, without `.bas`.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.name
    }

    /// File name inside `.gbdialog` (`{name}.bas`).
    #[must_use]
    pub fn file_name(&self) -> String {
        format!("{}.bas", self.name)
    }

    /// Path relative to the `.gbdialog` root — always flat.
    #[must_use]
    pub fn relative_path(&self) -> String {
        self.file_name()
    }

    /// Canonical reference stored in `goal_runs.program_ref`.
    #[must_use]
    pub fn program_ref(&self) -> String {
        format!("tool:{}", self.name)
    }

    /// A tool-name stem from free text (for example a key-result title): the
    /// same input always yields the same stem, which is what makes regenerating
    /// a program overwrite its file instead of creating a second one.
    #[must_use]
    pub fn slug(text: &str) -> Option<String> {
        let mut stem = String::new();
        let mut last_dash = false;
        for c in text.trim().to_lowercase().chars() {
            if c.is_ascii_alphanumeric() {
                stem.push(c);
                last_dash = false;
            } else if !last_dash && !stem.is_empty() {
                stem.push('-');
                last_dash = true;
            }
            if stem.chars().count() >= MAX_NAME_CHARS {
                break;
            }
        }
        let stem = stem.trim_end_matches('-').to_string();
        if stem.is_empty() {
            None
        } else {
            Some(stem)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{ProgramName, ProgramNameError};

    #[test]
    fn parses_the_canonical_tool_reference() {
        let name = ProgramName::parse(" tool:restock_low ");
        assert_eq!(name.ok().map(|n| n.as_str().to_string()), Some("restock_low".to_string()));
    }

    #[test]
    fn accepts_a_bare_stem_and_a_bas_suffix() {
        assert_eq!(ProgramName::parse("restock.bas").ok().map(|n| n.file_name()), Some("restock.bas".to_string()));
        assert_eq!(ProgramName::parse("restock").ok().map(|n| n.relative_path()), Some("restock.bas".to_string()));
    }

    #[test]
    fn accepts_the_bot_scoped_form_only_for_the_same_bot() {
        let ok = ProgramName::parse_for_bot("beiner/restock", "beiner");
        assert_eq!(ok.ok().map(|n| n.program_ref()), Some("tool:restock".to_string()));
        assert_eq!(
            ProgramName::parse_for_bot("other/restock", "beiner"),
            Err(ProgramNameError::NotInRepo { location: "other/restock".to_string() })
        );
    }

    #[test]
    fn a_foreign_scheme_is_a_private_store_reference() {
        for raw in ["file:/etc/passwd", "db:7d1c", "goals-private:42"] {
            let error = ProgramName::parse(raw).err().unwrap_or(ProgramNameError::Invalid);
            assert_eq!(error.code(), "program_not_in_repo", "{raw}");
        }
    }

    #[test]
    fn a_nested_path_is_not_a_flat_tool() {
        assert_eq!(
            ProgramName::parse_for_bot("goals/restock", "beiner").err().map(|e| e.code()),
            Some("program_not_in_repo")
        );
        assert_eq!(
            ProgramName::parse("a/b/c").err().map(|e| e.code()),
            Some("program_not_in_repo")
        );
    }

    #[test]
    fn rejects_path_traversal_and_reserved_stems() {
        assert_eq!(ProgramName::parse("tool:../escape").err().map(|e| e.code()), Some("program_ref_invalid"));
        assert_eq!(ProgramName::parse("start").err().map(|e| e.code()), Some("program_ref_invalid"));
        assert_eq!(ProgramName::parse("tables").err().map(|e| e.code()), Some("program_ref_invalid"));
    }

    #[test]
    fn empty_reference_is_invalid() {
        assert_eq!(ProgramName::parse("   "), Err(ProgramNameError::Empty));
    }

    #[test]
    fn slug_is_stable_for_the_same_title() {
        assert_eq!(ProgramName::slug("Restock low SKUs!"), Some("restock-low-skus".to_string()));
        assert_eq!(ProgramName::slug("Restock low SKUs!"), ProgramName::slug("  restock   LOW skus "));
        assert_eq!(ProgramName::slug("..."), None);
    }
}
