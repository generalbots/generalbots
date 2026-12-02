//! The deterministic identity of every bundle item, and the canonical bodies
//! whose hashes detect a change.
//!
//! Two properties the whole importer depends on:
//!
//! * **Stable** — the same bundle yields the same keys on every run and on
//!   every machine, because a key is derived only from what the bundle
//!   declared. Determinism is what makes a re-import detectable as a duplicate.
//! * **Bounded** — a declared identifier is reduced to a path-safe, bounded
//!   token, so a hostile bundle can neither escape a Drive prefix nor overflow
//!   a database column.

use sha2::{Digest, Sha256};

use super::bundle::{
    ConversationSource, FileSource, ImportBundle, ImportItem, ItemKind, MemorySource, SkillSource,
};

impl ConversationSource {
    /// The identity of this conversation inside the bundle.
    pub fn source_key(&self) -> String {
        stable_key("conversation", &self.id, &self.title)
    }

    /// Canonical body whose hash detects a changed history.
    pub fn fingerprint(&self) -> String {
        let body = self
            .messages
            .iter()
            .map(|message| format!("{}\u{1}{}", message.role, message.content))
            .collect::<Vec<String>>()
            .join("\u{2}");
        sha256_hex(&format!("{}\u{1}{}", self.title, body))
    }

    /// Bytes the importer reports for this item (the text it carries).
    pub fn bytes(&self) -> u64 {
        self.messages
            .iter()
            .map(|message| message.content.len() as u64)
            .sum()
    }
}

impl MemorySource {
    /// The identity of this note inside the bundle.
    pub fn source_key(&self) -> String {
        stable_key("memory", &self.id, &self.key)
    }

    /// Canonical body whose hash detects a changed note.
    pub fn fingerprint(&self) -> String {
        sha256_hex(&format!("{}\n{}\n{}", self.key, self.kind, self.value))
    }

    /// Bytes the importer reports for this item.
    pub fn bytes(&self) -> u64 {
        (self.key.len() + self.value.len()) as u64
    }
}

impl SkillSource {
    /// The identity of this package inside the bundle.
    pub fn source_key(&self) -> String {
        stable_key("skill", &self.id, &self.slug)
    }

    /// Canonical body whose hash detects a changed package.
    pub fn fingerprint(&self) -> String {
        let tools = self
            .tools
            .iter()
            .map(|tool| format!("{}:{}", tool.name, tool.sha256))
            .collect::<Vec<String>>()
            .join(",");
        sha256_hex(&format!("{}\n{}\n{}", self.slug, self.name, tools))
    }

    /// Bytes the importer reports for this item (the tool sources it carries).
    pub fn bytes(&self) -> u64 {
        self.tools
            .iter()
            .map(|tool| tool.source.len() as u64)
            .sum::<u64>()
            + self.description.len() as u64
    }
}

impl FileSource {
    /// The identity of this file inside the bundle (its path), kept readable:
    /// `file-reports/q1.pdf`. Anything outside a path alphabet becomes `-`, and
    /// the key is bounded like every other source key.
    pub fn source_key(&self) -> String {
        let mut slug = String::new();
        for character in self.path.trim().chars() {
            if slug.len() >= super::bundle::MAX_SOURCE_KEY {
                break;
            }
            if character.is_ascii_alphanumeric() || matches!(character, '-' | '_' | '.' | '/') {
                slug.push(character);
            } else {
                slug.push('-');
            }
        }
        if slug.is_empty() {
            slug.push('-');
        }
        format!("file-{slug}")
    }

    /// Canonical body whose hash detects a changed file. The declared content
    /// hash is authoritative; a bundle that declares none falls back to the
    /// path so the item is still addressable.
    pub fn fingerprint(&self) -> String {
        if self.sha256.is_empty() {
            sha256_hex(&self.path)
        } else {
            self.sha256.clone()
        }
    }
}

impl ImportBundle {
    /// One identity row per item, in the order the report groups them.
    pub fn items(&self) -> Vec<ImportItem> {
        let mut items = Vec::new();
        for conversation in &self.conversations {
            items.push(ImportItem {
                kind: ItemKind::Conversation,
                source_key: conversation.source_key(),
                label: conversation.title.clone(),
                fingerprint: conversation.fingerprint(),
                bytes: conversation.bytes(),
            });
        }
        for memory in &self.memories {
            items.push(ImportItem {
                kind: ItemKind::Memory,
                source_key: memory.source_key(),
                label: memory.key.clone(),
                fingerprint: memory.fingerprint(),
                bytes: memory.bytes(),
            });
        }
        for skill in &self.skills {
            items.push(ImportItem {
                kind: ItemKind::Skill,
                source_key: skill.source_key(),
                label: skill.name.clone(),
                fingerprint: skill.fingerprint(),
                bytes: skill.bytes(),
            });
        }
        for file in &self.files {
            items.push(ImportItem {
                kind: ItemKind::File,
                source_key: file.source_key(),
                label: file.path.clone(),
                fingerprint: file.fingerprint(),
                bytes: file.bytes,
            });
        }
        items
    }
}

/// SHA-256 of a text body, lowercase hex.
pub fn sha256_hex(value: &str) -> String {
    let digest = Sha256::digest(value.as_bytes());
    hex::encode(digest)
}

/// The deterministic identity of one bundle item.
///
/// The bundle's own id is used when it carries one; otherwise the label is the
/// identity. Either way the result is derived from the content the bundle
/// declared, never from the environment.
fn stable_key(kind: &str, id: &str, label: &str) -> String {
    let identity = if id.trim().is_empty() {
        sha256_hex(label.trim())
    } else {
        slug_safe(id.trim())
    };
    format!("{kind}-{identity}")
}

/// Reduces a declared identifier to a bounded, path-safe token.
fn slug_safe(value: &str) -> String {
    let mut out = String::new();
    for character in value.chars() {
        if out.len() >= super::bundle::MAX_SOURCE_KEY {
            break;
        }
        if character.is_ascii_alphanumeric() || matches!(character, '-' | '_' | '.') {
            out.push(character);
        } else {
            out.push('-');
        }
    }
    if out.is_empty() {
        out.push('-');
    }
    out
}

#[cfg(test)]
mod tests {
    use super::super::bundle::{ItemKind, ItemStatus};
    use super::*;

    fn conversation() -> ConversationSource {
        ConversationSource {
            id: String::new(),
            title: "Weekly standup".to_string(),
            messages: vec![
                super::super::bundle::MessageSource {
                    role: 1,
                    content: "hello".to_string(),
                    created_at: None,
                },
                super::super::bundle::MessageSource {
                    role: 2,
                    content: "hi there".to_string(),
                    created_at: None,
                },
            ],
        }
    }

    #[test]
    fn an_identity_is_derived_from_the_declared_id_when_present() {
        let mut item = conversation();
        item.id = "conv-42".to_string();
        assert_eq!(item.source_key(), "conversation-conv-42");
    }

    #[test]
    fn an_identity_falls_back_to_the_label_hash_and_is_stable() {
        let item = conversation();
        let first = item.source_key();
        assert_eq!(first, item.source_key(), "the identity must be stable");
        assert!(first.starts_with("conversation-"));
        assert!(first.len() > "conversation-".len() + 8);
    }

    #[test]
    fn a_changed_body_changes_the_fingerprint_but_not_the_identity() {
        let mut item = conversation();
        let identity = item.source_key();
        let fingerprint = item.fingerprint();
        item.messages[1].content = "changed".to_string();
        assert_eq!(item.source_key(), identity);
        assert_ne!(item.fingerprint(), fingerprint);
    }

    #[test]
    fn a_file_fingerprint_prefers_the_declared_content_hash() {
        let file = FileSource {
            path: "reports/q1.pdf".to_string(),
            mime: "application/pdf".to_string(),
            sha256: "abc".to_string(),
            bytes: 12,
        };
        assert_eq!(file.fingerprint(), "abc");
        assert_eq!(file.source_key(), "file-reports/q1.pdf");
    }

    #[test]
    fn a_declared_identifier_cannot_escape_the_key_shape() {
        let key = stable_key("skill", "../../etc/passwd", "");
        assert_eq!(key, "skill-..-..-etc-passwd");
        for segment in key.split('/') {
            assert_ne!(segment, "..", "no path segment may escape the key");
        }
    }

    #[test]
    fn every_status_and_kind_round_trips_through_its_stable_name() {
        for status in [
            ItemStatus::New,
            ItemStatus::Duplicate,
            ItemStatus::Rejected,
            ItemStatus::Imported,
            ItemStatus::Skipped,
            ItemStatus::Failed,
        ] {
            assert_eq!(ItemStatus::parse(status.as_str()), Some(status));
        }
        for kind in ItemKind::ALL {
            assert_eq!(ItemKind::parse(kind.as_str()), Some(kind));
        }
    }
}
