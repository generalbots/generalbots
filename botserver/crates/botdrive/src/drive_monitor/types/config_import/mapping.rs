//! Where every `config.csv` key lives now (#3240, epic #3233).
//!
//! `config.csv` stopped being a configuration surface: a key is either a
//! **Settings** value (Model, Knowledge, Limits, Language, Media, Agent,
//! Integrations), a **credential** owned by Vault (written through the
//! Integrations page), a **`.gbot` prompt file** or the **bot record**
//! (`bots.name` / `bots.description`, written by the bot editor) for identity,
//! or a value the **installer/engine derives** and importing would freeze at a
//! stale value.
//!
//! [`KEY_ROWS`] is the single table. The importer imports the `Settings` rows,
//! and reports every other row with its reason and owner — a key is never
//! dropped in silence. [`mapping_problems`] validates the table, and
//! `guard_tests.rs` checks that the BotBook table and this one describe the
//! same keys.

pub use super::mapping_rows::KEY_ROWS;

/// Settings screen that displays the value after the import.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingsSurface {
    Model,
    Knowledge,
    Limits,
    Language,
    Media,
    Agent,
    Integrations,
}

impl SettingsSurface {
    pub fn label(self) -> &'static str {
        match self {
            Self::Model => "Settings > Model",
            Self::Knowledge => "Settings > Knowledge",
            Self::Limits => "Settings > Limits",
            Self::Language => "Settings > Language",
            Self::Media => "Settings > Media",
            Self::Agent => "Settings > Agent",
            Self::Integrations => "Integrations",
        }
    }
}

/// Owner of a `config.csv` key once the file is retired.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyTarget {
    /// A stored setting: the importer copies the value into the settings store.
    Settings(SettingsSurface),
    /// A credential: the integrations page writes it to Vault, so the importer
    /// refuses it instead of copying a secret into the settings store.
    Credential(&'static str),
    /// A non-secret provider setting the Integrations **connection row** owns
    /// (#3235): region, sender number, page/account ids, base URLs. Nothing
    /// reads `bot_configuration` for it any more, so copying the CSV value into
    /// the settings store would be a write no runtime follows.
    Connection(&'static str),
    /// Bot identity carried by the `.gbot` prompt files (`PROMPT-{CHANNEL}.md`,
    /// `PROMPT.md`) — the same file the chat pipeline answers with (#3239).
    PromptFile,
    /// Bot identity carried by the bot record itself: `bots.name` and
    /// `bots.description`, written by the bot editor
    /// (`PUT /api/bots/config`), never by a CSV row (#3239).
    BotRecord,
    /// The installer, the selected engine or the hosting hardware derives it;
    /// importing would pin a stale value and hide the real source.
    Derived(&'static str),
}

impl KeyTarget {
    /// The surface an operator has to use for this key.
    pub fn owner_label(self) -> &'static str {
        match self {
            Self::Settings(surface) => surface.label(),
            Self::Credential(owner) => owner,
            Self::Connection(provider) => provider,
            Self::PromptFile => ".gbot prompt files",
            Self::BotRecord => "bot editor (bots.name/description)",
            Self::Derived(source) => source,
        }
    }
}

/// One row of the table: the key, its owner and why.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KeyMapping {
    pub key: &'static str,
    pub target: KeyTarget,
    /// One sentence: the reason this owner is correct.
    pub note: &'static str,
}

/// Why the table cannot be used.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MappingProblem {
    /// The same key appears twice, so one row silently wins.
    ListedTwice(String),
    /// Keys must be lower-case: the CSV lookup is case-insensitive, the docs
    /// and the settings store are not.
    NotLowercase(String),
    /// A row with no reason cannot be justified in the import log.
    MissingNote(String),
}

/// The row for `key`, case-insensitive.
pub fn key_mapping(key: &str) -> Option<&'static KeyMapping> {
    let trimmed = key.trim();
    KEY_ROWS
        .iter()
        .find(|row| row.key.eq_ignore_ascii_case(trimmed))
}

/// Check the table before it is used: no duplicate key, lower-case keys and a
/// reason on every row.
pub fn mapping_problems(rows: &[KeyMapping]) -> Result<(), MappingProblem> {
    for (index, row) in rows.iter().enumerate() {
        if row.key != row.key.to_lowercase() {
            return Err(MappingProblem::NotLowercase(row.key.to_string()));
        }
        if rows[..index].iter().any(|earlier| earlier.key == row.key) {
            return Err(MappingProblem::ListedTwice(row.key.to_string()));
        }
        if row.note.trim().is_empty() {
            return Err(MappingProblem::MissingNote(row.key.to_string()));
        }
    }
    Ok(())
}
