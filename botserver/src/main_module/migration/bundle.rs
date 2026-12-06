//! The external assistant export bundle: its document types.
//!
//! The bundle is *data*, never code. Nothing an entry declares is used as a
//! path, an identifier or a command: every item carries a stable `source_key`
//! and a content `fingerprint` (see [`super::bundle_keys`]), and the target
//! location is derived by the importer from those two values and the tenant
//! scope. That is what makes a re-import of the same bundle a no-op instead of
//! a duplicate.

use serde::{Deserialize, Serialize};

/// Format identifier every bundle must declare in `manifest.json`.
pub const BUNDLE_FORMAT: &str = "gb-migration-bundle";
/// Bundle schema version this importer understands.
pub const BUNDLE_VERSION: u32 = 1;

/// Longest accepted `source_key`, skill slug, tool name, file path and label.
/// Bounds every string that ends up in a database column or a Drive key.
pub const MAX_SOURCE_KEY: usize = 200;
pub const MAX_SLUG: usize = 80;
pub const MAX_TOOL_NAME: usize = 64;
pub const MAX_PATH: usize = 240;
pub const MAX_LABEL: usize = 240;
pub const MAX_TEXT: usize = 64 * 1024;

/// One section of the bundle, and therefore one object type GB7 can receive.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ItemKind {
    /// A chat history, mapped to a conversation plus its messages.
    Conversation,
    /// A memory or preference note, mapped to the bot memory store.
    Memory,
    /// A skill package, mapped to callable tools.
    Skill,
    /// An attached file, mapped into the bot's Drive.
    File,
}

impl ItemKind {
    /// Every kind, in the order the report groups them.
    pub const ALL: [ItemKind; 4] = [
        ItemKind::Conversation,
        ItemKind::Memory,
        ItemKind::Skill,
        ItemKind::File,
    ];

    /// Stable machine-readable name used in reports and in the audit record.
    pub fn as_str(self) -> &'static str {
        match self {
            ItemKind::Conversation => "conversation",
            ItemKind::Memory => "memory",
            ItemKind::Skill => "skill",
            ItemKind::File => "file",
        }
    }

    /// Parses the stable name back, for the audit reader.
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "conversation" => Some(ItemKind::Conversation),
            "memory" => Some(ItemKind::Memory),
            "skill" => Some(ItemKind::Skill),
            "file" => Some(ItemKind::File),
            _ => None,
        }
    }
}

/// What happened to one item, in the dry run and in the apply.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ItemStatus {
    /// The plan will create it.
    New,
    /// The same identity is already present; the apply will skip it.
    Duplicate,
    /// The plan will not create it (limit, invalid item, missing part).
    Rejected,
    /// The apply created it.
    Imported,
    /// The apply found it already present.
    Skipped,
    /// The apply failed for this item only; the rest of the import continued.
    Failed,
}

/// Why an item did not reach its target: a stable code, so a client branches on
/// the reason instead of matching prose, and a report in one locale reads the
/// same as in another.
///
/// The human sentence ([`super::plan::ItemReport::reason`]) explains the code;
/// it is authored by the importer, never copied from a driver or a store, so it
/// cannot leak an internal error string to the client.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ReasonCode {
    /// The same identity is already present; the apply skips it.
    AlreadyPresent,
    /// The bundle carries more items of this kind than one import accepts.
    LimitReached,
    /// The bundle's section or entry could not be read.
    UnreadableSection,
    /// The entry is present but is not the document the importer expects.
    InvalidItem,
    /// A part the bundle declared is absent (a missing file or package).
    MissingPart,
    /// A declared path, slug or name is not a safe single value.
    UnsafePath,
    /// The item exceeds the accepted length or message count.
    TooLarge,
    /// The target database refused this item.
    StoreFailed,
    /// The target Drive refused this item.
    DriveFailed,
}

impl ReasonCode {
    /// Stable machine-readable name used in the report and the audit record.
    pub fn as_str(self) -> &'static str {
        match self {
            ReasonCode::AlreadyPresent => "already-present",
            ReasonCode::LimitReached => "limit-reached",
            ReasonCode::UnreadableSection => "unreadable-section",
            ReasonCode::InvalidItem => "invalid-item",
            ReasonCode::MissingPart => "missing-part",
            ReasonCode::UnsafePath => "unsafe-path",
            ReasonCode::TooLarge => "too-large",
            ReasonCode::StoreFailed => "store-failed",
            ReasonCode::DriveFailed => "drive-failed",
        }
    }

    /// Every code, in the order the inventory lists them.
    pub const ALL: [ReasonCode; 9] = [
        ReasonCode::AlreadyPresent,
        ReasonCode::LimitReached,
        ReasonCode::UnreadableSection,
        ReasonCode::InvalidItem,
        ReasonCode::MissingPart,
        ReasonCode::UnsafePath,
        ReasonCode::TooLarge,
        ReasonCode::StoreFailed,
        ReasonCode::DriveFailed,
    ];
}

impl ItemStatus {
    /// Stable machine-readable name used in reports and in the audit record.
    pub fn as_str(self) -> &'static str {
        match self {
            ItemStatus::New => "new",
            ItemStatus::Duplicate => "duplicate",
            ItemStatus::Rejected => "rejected",
            ItemStatus::Imported => "imported",
            ItemStatus::Skipped => "skipped",
            ItemStatus::Failed => "failed",
        }
    }

    /// Parses the stable name back, for the report reader.
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "new" => Some(ItemStatus::New),
            "duplicate" => Some(ItemStatus::Duplicate),
            "rejected" => Some(ItemStatus::Rejected),
            "imported" => Some(ItemStatus::Imported),
            "skipped" => Some(ItemStatus::Skipped),
            "failed" => Some(ItemStatus::Failed),
            _ => None,
        }
    }

    /// Whether the item reached GB7 (created now, or already there).
    pub fn reached_target(self) -> bool {
        matches!(self, ItemStatus::Imported | ItemStatus::Skipped)
    }
}

/// The identity of one bundle item, independent of the target object.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ImportItem {
    pub kind: ItemKind,
    pub source_key: String,
    pub label: String,
    pub fingerprint: String,
    pub bytes: u64,
}

/// One message of an imported conversation. `role` is the `message_history`
/// encoding (`0` external, `1` user, `2` assistant).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct MessageSource {
    #[serde(default)]
    pub role: i32,
    pub content: String,
    #[serde(default)]
    pub created_at: Option<String>,
}

/// One chat history of the source assistant.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct ConversationSource {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub title: String,
    pub messages: Vec<MessageSource>,
}

/// One memory or preference note of the source assistant.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct MemorySource {
    #[serde(default)]
    pub id: String,
    pub key: String,
    pub value: String,
    #[serde(default)]
    pub kind: String,
}

/// One tool of a skill package: its BASIC source and the hash of that source.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct SkillToolSource {
    pub name: String,
    pub source: String,
    #[serde(default)]
    pub sha256: String,
}

/// One skill package of the source assistant.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct SkillSource {
    #[serde(default)]
    pub id: String,
    pub slug: String,
    pub name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub tools: Vec<SkillToolSource>,
}

/// One attached file of the source assistant.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct FileSource {
    pub path: String,
    #[serde(default)]
    pub mime: String,
    #[serde(default)]
    pub sha256: String,
    #[serde(default)]
    pub bytes: u64,
}

/// The whole bundle, already parsed and validated item by item.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImportBundle {
    /// Free-text label of the source assistant, for the report and the audit.
    pub source: String,
    /// Export timestamp as declared by the bundle.
    pub exported_at: String,
    pub conversations: Vec<ConversationSource>,
    pub memories: Vec<MemorySource>,
    pub skills: Vec<SkillSource>,
    pub files: Vec<FileSource>,
}

/// An item the bundle declared but that could not be read. It is carried as a
/// *rejected* item in the report, so one corrupt entry never aborts the import
/// of the others (acceptance criterion 4).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BundleDefect {
    pub kind: ItemKind,
    pub source_key: String,
    pub label: String,
    /// Stable code the report carries beside the sentence.
    pub reason_code: ReasonCode,
    /// Importer-authored sentence explaining the code.
    pub reason: String,
}
