//! Parse a retired `config.csv` document into an import plan (#3240).
//!
//! Pure: no Drive, no database. The plan is what the operator sees in the log —
//! every row is either imported into its Settings screen or reported with a
//! typed reason, so a key can never disappear in silence.

use botsecurity_crypto::secrets::{config_csv_decision, is_security_policy_key, ConfigCsvDecision};

use super::mapping::{key_mapping, KeyTarget};

/// One `key,value` row of the file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImportEntry {
    pub key: String,
    pub value: String,
}

/// A row the shim stores: the owner is a Settings screen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlannedSetting {
    pub entry: ImportEntry,
    /// The surface that owns the key from now on.
    pub target: KeyTarget,
    /// Why that surface is correct, printed in the import log.
    pub note: &'static str,
}

/// Why a row is not imported. Typed so the log line and the tests agree.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DropReason {
    /// A credential: the Integrations page writes it to Vault, and a git file
    /// must never be the source of a secret.
    CredentialInFile,
    /// A non-secret provider setting the Integrations connection row owns
    /// (#3235): importing it would write a value no runtime reads.
    ConnectionOwned,
    /// Bot identity: the `.gbot` prompt file owns it.
    PromptFileOwned,
    /// Bot identity: `bots.name` / `bots.description` own it, written by the bot
    /// editor — a CSV row would be a second copy that nothing reads.
    BotRecordOwned,
    /// The installer, engine or hardware derives it.
    DerivedFromStack,
    /// Looks sensitive but has no pinned reason (#3234): reported, never
    /// ignored, because the key needs a rule before it can be stored.
    UnpinnedSensitiveKey,
    /// The key is not in the table: reported, never guessed.
    UnknownKey,
    /// The row carries no value, so there is nothing to import.
    EmptyValue,
}

impl DropReason {
    pub fn label(self) -> &'static str {
        match self {
            Self::CredentialInFile => "credential (Vault owns it)",
            Self::ConnectionOwned => "provider setting (the Integrations connection owns it)",
            Self::PromptFileOwned => "bot identity (.gbot owns it)",
            Self::BotRecordOwned => "bot identity (the bot editor owns it)",
            Self::DerivedFromStack => "derived (stack/engine owns it)",
            Self::UnpinnedSensitiveKey => "sensitive-looking key with no pinned rule",
            Self::UnknownKey => "unknown key (no owner in the table)",
            Self::EmptyValue => "empty value",
        }
    }
}

/// A row the shim reports instead of importing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DroppedEntry {
    pub key: String,
    pub reason: DropReason,
    /// Where the operator has to set it instead.
    pub owner: &'static str,
}

/// The whole outcome of reading one `config.csv` document.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ImportPlan {
    pub imported: Vec<PlannedSetting>,
    pub dropped: Vec<DroppedEntry>,
    /// SHA-256 of the document, recorded with the marker.
    pub digest: String,
}

impl ImportPlan {
    /// One-line summary for the import log.
    pub fn summary(&self) -> String {
        let digest: String = self.digest.chars().take(12).collect();
        format!(
            "{} key(s) imported to Settings, {} reported, digest {}",
            self.imported.len(),
            self.dropped.len(),
            digest
        )
    }
}

/// Build the plan for `content`.
pub fn plan_from_content(content: &str) -> ImportPlan {
    let mut plan = ImportPlan {
        digest: digest(content),
        ..ImportPlan::default()
    };
    for entry in parse_rows(content) {
        if entry.value.is_empty() {
            plan.dropped.push(DroppedEntry {
                key: entry.key,
                reason: DropReason::EmptyValue,
                owner: "nothing to import",
            });
            continue;
        }
        let mapping = key_mapping(&entry.key);
        let owner =
            |fallback: &'static str| mapping.map_or(fallback, |row| row.target.owner_label());
        // #4556 — security policy/auth/encryption/retention flags are never
        // imported from a package file; the authorized security settings and
        // deployment policy remain authoritative even if a legacy alias exists.
        if is_security_policy_key(&entry.key) {
            plan.dropped.push(DroppedEntry {
                key: entry.key,
                reason: DropReason::UnknownKey,
                owner: "trusted security settings or deployment policy",
            });
            continue;
        }
        // #3234 — the classification table is the single rule: a credential or
        // a sensitive-looking key without a pinned reason is reported, never
        // imported, whatever the key table says.
        match config_csv_decision(&entry.key) {
            ConfigCsvDecision::RefuseCredential => {
                plan.dropped.push(DroppedEntry {
                    key: entry.key,
                    reason: DropReason::CredentialInFile,
                    owner: owner("Vault (Integrations)"),
                });
                continue;
            }
            ConfigCsvDecision::RefuseUnpinned => {
                plan.dropped.push(DroppedEntry {
                    key: entry.key,
                    reason: DropReason::UnpinnedSensitiveKey,
                    owner: "Vault or Settings; pin the key in PINNED_CONFIG_KEYS first",
                });
                continue;
            }
            ConfigCsvDecision::Store => {}
        }
        match mapping {
            Some(mapping) => match mapping.target {
                KeyTarget::Settings(_) => plan.imported.push(PlannedSetting {
                    entry,
                    target: mapping.target,
                    note: mapping.note,
                }),
                KeyTarget::Credential(_) => plan.dropped.push(DroppedEntry {
                    key: entry.key,
                    reason: DropReason::CredentialInFile,
                    owner: mapping.target.owner_label(),
                }),
                KeyTarget::Connection(_) => plan.dropped.push(DroppedEntry {
                    key: entry.key,
                    reason: DropReason::ConnectionOwned,
                    owner: mapping.target.owner_label(),
                }),
                KeyTarget::PromptFile => plan.dropped.push(DroppedEntry {
                    key: entry.key,
                    reason: DropReason::PromptFileOwned,
                    owner: mapping.target.owner_label(),
                }),
                KeyTarget::BotRecord => plan.dropped.push(DroppedEntry {
                    key: entry.key,
                    reason: DropReason::BotRecordOwned,
                    owner: mapping.target.owner_label(),
                }),
                KeyTarget::Derived(_) => plan.dropped.push(DroppedEntry {
                    key: entry.key,
                    reason: DropReason::DerivedFromStack,
                    owner: mapping.target.owner_label(),
                }),
            },
            None => plan.dropped.push(DroppedEntry {
                key: entry.key,
                reason: DropReason::UnknownKey,
                owner: "add a Settings screen or delete the key",
            }),
        }
    }
    plan
}

/// `key,value` rows, deduplicated (last row wins, like a later spreadsheet
/// edit), with comments and the header skipped.
fn parse_rows(content: &str) -> Vec<ImportEntry> {
    let mut rows: Vec<ImportEntry> = Vec::new();
    for line in content.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let Some((raw_key, raw_value)) = line.split_once(',') else {
            continue;
        };
        let key = clean(raw_key);
        let value = clean(raw_value);
        if key.is_empty() || is_header(&key, &value) {
            continue;
        }
        match rows
            .iter()
            .position(|row| row.key.eq_ignore_ascii_case(&key))
        {
            Some(index) => rows[index] = ImportEntry { key, value },
            None => rows.push(ImportEntry { key, value }),
        }
    }
    rows
}

/// Strip surrounding whitespace and one pair of quotes (spreadsheet exports
/// quote every field).
fn clean(field: &str) -> String {
    let trimmed = field.trim();
    let unquoted = trimmed
        .strip_prefix('"')
        .and_then(|rest| rest.strip_suffix('"'))
        .unwrap_or(trimmed);
    unquoted.trim().to_string()
}

/// `key,value` and `name,value` are headers, not settings.
fn is_header(key: &str, value: &str) -> bool {
    matches!(key.to_ascii_lowercase().as_str(), "key" | "name")
        && value.eq_ignore_ascii_case("value")
}

/// SHA-256 of the document, lower-case hex.
fn digest(content: &str) -> String {
    use sha2::{Digest, Sha256};
    let mut hasher = Sha256::new();
    hasher.update(content.as_bytes());
    hex::encode(hasher.finalize())
}
