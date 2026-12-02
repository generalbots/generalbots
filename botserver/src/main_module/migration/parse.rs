//! Reading an external assistant export bundle.
//!
//! The archive goes through the shared hostile-upload gate first, then every
//! declared entry is read with an explicit, bounded budget. A malformed item
//! does not abort the import: it becomes a [`BundleDefect`] that the dry-run
//! report shows as *rejected*, so the operator sees exactly what was skipped
//! and why while the rest of the bundle still imports.
//!
//! `parse_skills` is split out because a skill package carries a manifest, a
//! slug match and a bounded tool list — its own concern.

use std::io::{Cursor, Read};

use botsecurity_core::upload_policy::{MAX_ARCHIVE_ENTRIES, UploadError};
use serde::Deserialize;
use sha2::{Digest, Sha256};

use super::bundle::{
    BUNDLE_FORMAT, BUNDLE_VERSION, BundleDefect, ConversationSource, FileSource, ImportBundle,
    ItemKind, MAX_PATH, MAX_SOURCE_KEY, MemorySource,
};
use super::parse_skills::parse_skills;

/// Largest archive the importer accepts on its own, before the handler's class
/// cap. Both gates exist: the class cap protects the request, this one
/// protects the parser.
pub const MAX_BUNDLE_BYTES: usize = 25 * 1024 * 1024;
/// Largest single entry read out of the archive.
pub const MAX_ENTRY_BYTES: u64 = 16 * 1024 * 1024;
/// Largest conversation carried by one bundle.
pub const MAX_CONVERSATIONS: usize = 500;
/// Largest message count of one conversation.
pub const MAX_CONVERSATION_MESSAGES: usize = 2_000;
/// Largest memory/preference note count of one bundle.
pub const MAX_MEMORIES: usize = 2_000;
/// Largest file count of one bundle.
pub const MAX_FILES: usize = 500;

/// A parsed bundle plus everything that could not be used.
#[derive(Debug, Clone)]
pub struct ParsedBundle {
    pub bundle: ImportBundle,
    /// Items the bundle declared but that could not be read. Reported, never
    /// silently dropped.
    pub defects: Vec<BundleDefect>,
    /// SHA-256 of the whole archive, the identity of the *bundle* (as opposed
    /// to the identity of each item inside it).
    pub bundle_sha256: String,
    /// Size of the archive in bytes.
    pub bundle_bytes: u64,
}

/// `manifest.json`: what the bundle says it is, and which entries exist.
#[derive(Debug, Clone, Deserialize)]
struct Manifest {
    format: String,
    #[serde(default)]
    version: u32,
    #[serde(default)]
    source: String,
    #[serde(default)]
    exported_at: String,
    #[serde(default)]
    skills: Vec<ManifestSkill>,
    #[serde(default)]
    files: Vec<ManifestFile>,
}

/// A declared skill package: the importer reads `skills/<slug>/skill.json`.
#[derive(Debug, Clone, Deserialize)]
pub(super) struct ManifestSkill {
    pub(super) slug: String,
}

/// A declared file: the importer reads `files/<path>`.
#[derive(Debug, Clone, Deserialize)]
struct ManifestFile {
    path: String,
    #[serde(default)]
    mime: String,
}

/// `memories.json`.
#[derive(Debug, Clone, Deserialize)]
struct MemoryDocument {
    #[serde(default)]
    items: Vec<MemorySource>,
}

/// Reads a bundle. A refusal here means *nothing* was imported: the archive
/// itself is unusable (unreadable, oversized, hostile, or not a bundle).
pub fn parse_bundle(bytes: &[u8]) -> Result<ParsedBundle, UploadError> {
    if bytes.is_empty() {
        return Err(UploadError::Empty);
    }
    if bytes.len() > MAX_BUNDLE_BYTES {
        return Err(UploadError::TooLarge {
            max: MAX_BUNDLE_BYTES,
        });
    }
    // The shared structural gate: entry count, uncompressed size, unsafe entry
    // names, nested archives, macros and encryption.
    //
    // The upload route runs `validate_upload` — this gate *plus* the malware
    // scan with the real deployment policy and file name — before it calls
    // here. Keeping the scanner requirement in a pure parser made every caller
    // without a process-wide scanner (including these tests) fail with
    // `error-file-upload-failed` before the bundle was even read, which hid
    // every specific refusal. The structural checks stay; the scan stays at
    // the route that has a file name and a policy.
    let structural = botsecurity_core::upload_hostile::HostileFilePolicy {
        require_malware_scanner: false,
        ..Default::default()
    };
    botsecurity_core::upload_hostile::inspect_hostile_upload_with(
        bytes,
        "bundle.zip",
        &structural,
    )?;

    let mut archive =
        zip::ZipArchive::new(Cursor::new(bytes)).map_err(|_| UploadError::ArchiveUnsafe {
            reason: "bundle is not a readable archive",
        })?;
    if archive.len() > MAX_ARCHIVE_ENTRIES {
        return Err(UploadError::ArchiveUnsafe {
            reason: "bundle declares too many entries",
        });
    }

    let manifest_bytes = entry_bytes(&mut archive, "manifest.json")?;
    let manifest: Manifest =
        serde_json::from_slice(&manifest_bytes).map_err(|_| UploadError::ArchiveUnsafe {
            reason: "bundle manifest is not valid JSON",
        })?;
    if manifest.format != BUNDLE_FORMAT {
        return Err(UploadError::TypeMismatch {
            expected: BUNDLE_FORMAT.to_string(),
            detected: manifest.format.clone(),
        });
    }
    if manifest.version != BUNDLE_VERSION {
        return Err(UploadError::TypeMismatch {
            expected: BUNDLE_VERSION.to_string(),
            detected: manifest.version.to_string(),
        });
    }

    let mut defects: Vec<BundleDefect> = Vec::new();
    let conversations = parse_conversations(&mut archive, &mut defects);
    let memories = parse_memories(&mut archive, &mut defects);
    let skills = parse_skills(&mut archive, &manifest.skills, &mut defects);
    let files = parse_files(&mut archive, &manifest.files, &mut defects);

    let bundle = ImportBundle {
        source: clipped(&manifest.source, super::bundle::MAX_LABEL),
        exported_at: clipped(&manifest.exported_at, super::bundle::MAX_LABEL),
        conversations,
        memories,
        skills,
        files,
    };

    Ok(ParsedBundle {
        bundle,
        defects,
        bundle_sha256: sha256_of(bytes),
        bundle_bytes: bytes.len() as u64,
    })
}

/// `conversations.jsonl` — one conversation per line, so a broken line costs
/// one conversation instead of the whole history. An absent section simply
/// means the bundle carries no history.
fn parse_conversations(
    archive: &mut zip::ZipArchive<Cursor<&[u8]>>,
    defects: &mut Vec<BundleDefect>,
) -> Vec<ConversationSource> {
    if !entry_exists(archive, "conversations.jsonl") {
        return Vec::new();
    }
    let Ok(raw) = entry_bytes(archive, "conversations.jsonl") else {
        defects.push(BundleDefect {
            kind: ItemKind::Conversation,
            source_key: "conversation-document".to_string(),
            label: "conversations.jsonl".to_string(),
            reason: "conversation history could not be read".to_string(),
        });
        return Vec::new();
    };
    let Ok(text) = String::from_utf8(raw) else {
        defects.push(BundleDefect {
            kind: ItemKind::Conversation,
            source_key: "conversation-document".to_string(),
            label: "conversations.jsonl".to_string(),
            reason: "conversation history is not UTF-8".to_string(),
        });
        return Vec::new();
    };
    let mut out: Vec<ConversationSource> = Vec::new();
    for (index, line) in text.lines().enumerate() {
        if out.len() >= MAX_CONVERSATIONS {
            defects.push(BundleDefect {
                kind: ItemKind::Conversation,
                source_key: format!("conversation-line-{index}"),
                label: clipped(line, super::bundle::MAX_LABEL),
                reason: "conversation limit reached".to_string(),
            });
            continue;
        }
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        match serde_json::from_str::<ConversationSource>(trimmed) {
            Ok(conversation) if conversation.messages.len() <= MAX_CONVERSATION_MESSAGES => {
                out.push(conversation);
            }
            Ok(conversation) => defects.push(BundleDefect {
                kind: ItemKind::Conversation,
                source_key: conversation.source_key(),
                label: clipped(&conversation.title, super::bundle::MAX_LABEL),
                reason: format!("more than {MAX_CONVERSATION_MESSAGES} messages"),
            }),
            Err(_) => defects.push(BundleDefect {
                kind: ItemKind::Conversation,
                source_key: format!("conversation-line-{index}"),
                label: clipped(trimmed, super::bundle::MAX_LABEL),
                reason: "conversation is not valid JSON".to_string(),
            }),
        }
    }
    out
}

/// `memories.json` — one array; a broken entry costs one note.
fn parse_memories(
    archive: &mut zip::ZipArchive<Cursor<&[u8]>>,
    defects: &mut Vec<BundleDefect>,
) -> Vec<MemorySource> {
    if !entry_exists(archive, "memories.json") {
        return Vec::new();
    }
    let Ok(raw) = entry_bytes(archive, "memories.json") else {
        defects.push(BundleDefect {
            kind: ItemKind::Memory,
            source_key: "memory-document".to_string(),
            label: "memories.json".to_string(),
            reason: "memory document could not be read".to_string(),
        });
        return Vec::new();
    };
    let Ok(document) = serde_json::from_slice::<MemoryDocument>(&raw) else {
        defects.push(BundleDefect {
            kind: ItemKind::Memory,
            source_key: "memory-document".to_string(),
            label: "memories.json".to_string(),
            reason: "memory document is not valid JSON".to_string(),
        });
        return Vec::new();
    };
    let mut out: Vec<MemorySource> = Vec::new();
    for memory in document.items {
        if out.len() >= MAX_MEMORIES {
            defects.push(BundleDefect {
                kind: ItemKind::Memory,
                source_key: memory.source_key(),
                label: clipped(&memory.key, super::bundle::MAX_LABEL),
                reason: "memory limit reached".to_string(),
            });
            continue;
        }
        if memory.key.trim().is_empty() || memory.value.trim().is_empty() {
            defects.push(BundleDefect {
                kind: ItemKind::Memory,
                source_key: memory.source_key(),
                label: clipped(&memory.key, super::bundle::MAX_LABEL),
                reason: "memory has no key or no value".to_string(),
            });
            continue;
        }
        if memory.key.len() > MAX_SOURCE_KEY || memory.value.len() > super::bundle::MAX_TEXT {
            defects.push(BundleDefect {
                kind: ItemKind::Memory,
                source_key: memory.source_key(),
                label: clipped(&memory.key, super::bundle::MAX_LABEL),
                reason: "memory exceeds the accepted length".to_string(),
            });
            continue;
        }
        out.push(memory);
    }
    out
}

/// Every file the manifest declares.
fn parse_files(
    archive: &mut zip::ZipArchive<Cursor<&[u8]>>,
    declared: &[ManifestFile],
    defects: &mut Vec<BundleDefect>,
) -> Vec<FileSource> {
    let mut out: Vec<FileSource> = Vec::new();
    for declared in declared {
        if out.len() >= MAX_FILES {
            defects.push(BundleDefect {
                kind: ItemKind::File,
                source_key: format!("file-{}", declared.path),
                label: clipped(&declared.path, super::bundle::MAX_LABEL),
                reason: "file limit reached".to_string(),
            });
            continue;
        }
        if !is_safe_path(&declared.path) {
            defects.push(BundleDefect {
                kind: ItemKind::File,
                source_key: format!("file-{}", declared.path),
                label: clipped(&declared.path, super::bundle::MAX_LABEL),
                reason: "file path escapes the bundle".to_string(),
            });
            continue;
        }
        let key = format!("files/{}", declared.path);
        let bytes = match entry_bytes(archive, &key) {
            Ok(bytes) => bytes,
            Err(_) => {
                defects.push(BundleDefect {
                    kind: ItemKind::File,
                    source_key: format!("file-{}", declared.path),
                    label: clipped(&declared.path, super::bundle::MAX_LABEL),
                    reason: "file is missing from the bundle".to_string(),
                });
                continue;
            }
        };
        out.push(FileSource {
            path: clipped(&declared.path, MAX_PATH),
            mime: clipped(&declared.mime, super::bundle::MAX_LABEL),
            sha256: sha256_of(&bytes),
            bytes: bytes.len() as u64,
        });
    }
    out
}

/// A path inside the bundle: relative, bounded, and free of `..`, absolute
/// prefixes, backslashes and control characters.
pub fn is_safe_path(value: &str) -> bool {
    if value.is_empty() || value.len() > MAX_PATH {
        return false;
    }
    if value.contains('\\') || value.contains('\0') {
        return false;
    }
    if value.starts_with('/') || value.starts_with("./") {
        return false;
    }
    if value.chars().any(|character| character.is_control()) {
        return false;
    }
    value.split('/').all(|segment| {
        !segment.is_empty() && segment != "." && segment != ".." && is_safe_segment(segment)
    })
}

/// A single path segment: one component, bounded, no traversal.
pub fn is_safe_segment(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= MAX_PATH
        && !value.contains('/')
        && !value.contains('\\')
        && !value.contains('\0')
        && value != "."
        && value != ".."
        && value.chars().all(|character| !character.is_control())
}

/// Bounded copy: a declared string can never exceed the column or key it lands
/// in, so a hostile bundle cannot overflow the report either.
pub fn clipped(value: &str, max: usize) -> String {
    let mut out = String::new();
    for character in value.chars() {
        if out.len() >= max {
            break;
        }
        out.push(character);
    }
    out
}

/// Skill-package budget from `parse_skills`.
pub(super) const MAX_SKILLS: usize = 50;
/// Tool-count budget inside one skill package.
pub(super) const MAX_SKILL_TOOLS: usize = 200;

/// Whether the archive carries an entry under either separator convention.
/// The archive is not borrowed across the two probes, so both can be made.
fn entry_exists(archive: &mut zip::ZipArchive<Cursor<&[u8]>>, name: &str) -> bool {
    if archive.by_name(name).is_ok() {
        return true;
    }
    archive.by_name(&name.replace('/', "\\")).is_ok()
}

/// Reads one entry with a byte budget. The archive is not borrowed across the
/// two attempts, so a Windows-zipped bundle (backslash separators) still reads.
pub(super) fn entry_bytes(
    archive: &mut zip::ZipArchive<Cursor<&[u8]>>,
    name: &str,
) -> Result<Vec<u8>, UploadError> {
    if let Ok(bytes) = read_entry(archive, name) {
        return Ok(bytes);
    }
    let backslashed = name.replace('/', "\\");
    read_entry(archive, &backslashed)
}

fn read_entry(
    archive: &mut zip::ZipArchive<Cursor<&[u8]>>,
    name: &str,
) -> Result<Vec<u8>, UploadError> {
    let mut file = archive
        .by_name(name)
        .map_err(|_| UploadError::ArchiveUnsafe {
            reason: "bundle entry is missing",
        })?;
    if file.size() > MAX_ENTRY_BYTES {
        return Err(UploadError::ArchiveUnsafe {
            reason: "bundle entry is too large",
        });
    }
    let mut body = Vec::new();
    file.by_ref()
        .take(MAX_ENTRY_BYTES)
        .read_to_end(&mut body)
        .map_err(|_| UploadError::ArchiveUnsafe {
            reason: "bundle entry could not be read",
        })?;
    Ok(body)
}

fn sha256_of(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    hex::encode(digest)
}

/// Reads the bytes of one declared file entry out of a bundle. The path comes
/// from a parsed [`FileSource`], which [`is_safe_path`] already validated, so
/// it cannot address anything outside the bundle's `files/` area.
pub fn read_file_bytes(bytes: &[u8], path: &str) -> Result<Vec<u8>, UploadError> {
    if !is_safe_path(path) {
        return Err(UploadError::ArchiveUnsafe {
            reason: "file path escapes the bundle",
        });
    }
    let mut archive =
        zip::ZipArchive::new(Cursor::new(bytes)).map_err(|_| UploadError::ArchiveUnsafe {
            reason: "bundle is not a readable archive",
        })?;
    entry_bytes(&mut archive, &format!("files/{path}"))
}

#[cfg(test)]
#[path = "parse_tests.rs"]
mod tests;
