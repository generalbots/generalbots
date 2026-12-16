//! #3722 — cross-format active-content and external-reference policy.
//!
//! One classification table decides, for every Office conversion surface, what
//! happens to macros, scripts, external links, linked images, embedded
//! objects, interactive fields, calculated values and unsupported metadata.
//! The table lives in `office_active_content_policy.json` so the Rust policy
//! and the offline Node contract test read the same source of truth.
//!
//! Two boundaries consume it:
//!
//! * [`assess_office_bytes`] inspects a zip-based Office package without
//!   expanding a part into memory. Unknown part types and unknown relationship
//!   targets are **fail-closed**: the assessment is refused and the caller must
//!   not convert, index, thumbnail or export the file.
//! * [`sanitize_html_fragment`] is the last gate before an Office preview or an
//!   HTML/Markdown export is rendered. It removes scripts, event handlers,
//!   embedded objects, forms, remote images, active SVG and external links,
//!   while keeping same-document anchors and inline raster images.
//!
//! Neither boundary fetches a relationship target, executes a macro, runs a
//! script or resolves an external reference. Every removal is counted in a
//! bounded [`ConversionReceipt`]; removed names are capped so a hostile package
//! cannot turn the receipt into a second payload.

use std::sync::OnceLock;

use serde::{Deserialize, Serialize};

/// At most this many removed names are echoed in a receipt.
const MAX_REPORT_ITEMS: usize = 16;
/// Longest part/relationship name kept in a receipt.
const MAX_REPORT_NAME_CHARS: usize = 128;
/// One relationship part is small; matching the import gate's boundary.
const MAX_RELATIONSHIP_PART_BYTES: u64 = 1024 * 1024;
/// Total relationship XML read for one package.
const MAX_RELATIONSHIP_TOTAL_BYTES: u64 = 4 * 1024 * 1024;
/// Entry-count ceiling for the inventory walk.
const MAX_INVENTORY_ENTRIES: usize = 4096;

/// The four Office product families the policy covers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OfficeFamily {
    Docs,
    Sheet,
    Slides,
    Project,
}

impl OfficeFamily {
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Docs => "docs",
            Self::Sheet => "sheet",
            Self::Slides => "slides",
            Self::Project => "project",
        }
    }
}

/// A document feature whose treatment the policy fixes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ContentFeature {
    Macro,
    Script,
    ExternalLink,
    RemoteImage,
    EmbeddedObject,
    InteractiveField,
    CalculatedValue,
    UnsupportedMetadata,
    UnknownType,
}

impl ContentFeature {
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Macro => "macro",
            Self::Script => "script",
            Self::ExternalLink => "external_link",
            Self::RemoteImage => "remote_image",
            Self::EmbeddedObject => "embedded_object",
            Self::InteractiveField => "interactive_field",
            Self::CalculatedValue => "calculated_value",
            Self::UnsupportedMetadata => "unsupported_metadata",
            Self::UnknownType => "unknown_type",
        }
    }
}

/// Every place a conversion can happen, including passive viewing paths.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConversionSurface {
    Import,
    Preview,
    Export,
    Index,
    Thumbnail,
    BackgroundExport,
    OfflineReopen,
}

impl ConversionSurface {
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Import => "import",
            Self::Preview => "preview",
            Self::Export => "export",
            Self::Index => "index",
            Self::Thumbnail => "thumbnail",
            Self::BackgroundExport => "background_export",
            Self::OfflineReopen => "offline_reopen",
        }
    }
}

/// Approved treatment for one feature on one surface.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ContentAction {
    /// Cached data stays, but nothing is executed or recalculated.
    PreserveInert,
    /// Remove the feature and report it.
    Strip,
    /// Keep the inert representation (for example a link label) and drop the
    /// active part (the target).
    Neutralize,
    /// Refuse the conversion at this boundary.
    Refuse,
    /// An unknown type: never guess, refuse.
    FailClosed,
}

impl ContentAction {
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::PreserveInert => "preserve_inert",
            Self::Strip => "strip",
            Self::Neutralize => "neutralize",
            Self::Refuse => "refuse",
            Self::FailClosed => "fail_closed",
        }
    }
}

/// Result of assessing a package or fragment.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum AssessmentOutcome {
    Allowed,
    Refused,
}

/// One row of the approved policy matrix.
#[derive(Debug, Clone, Deserialize)]
pub struct PolicyRow {
    pub feature: ContentFeature,
    pub surface: ConversionSurface,
    pub action: ContentAction,
    pub message_key: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
enum MatchKind {
    Equals,
    Suffix,
    Prefix,
    Contains,
}

#[derive(Debug, Clone, Deserialize)]
struct Rule {
    feature: ContentFeature,
    #[serde(rename = "match")]
    matcher: MatchKind,
    value: String,
}

impl Rule {
    fn matches(&self, value: &str) -> bool {
        let needle = self.value.to_ascii_lowercase();
        match self.matcher {
            MatchKind::Equals => value == needle,
            MatchKind::Suffix => value.ends_with(needle.as_str()),
            MatchKind::Prefix => value.starts_with(needle.as_str()),
            MatchKind::Contains => value.contains(needle.as_str()),
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
struct SchemeTable {
    script: Vec<String>,
    local_file: Vec<String>,
    external: Vec<String>,
    inline_data: Vec<String>,
}

#[derive(Debug, Clone, Deserialize)]
struct HtmlPolicy {
    blocked_tags: Vec<String>,
    interactive_tags: Vec<String>,
    remote_media_tags: Vec<String>,
    url_attributes: Vec<String>,
    event_prefix: String,
    safe_image_prefix: String,
    script_image_prefixes: Vec<String>,
    allowed_tags: Vec<String>,
}

#[derive(Debug, Deserialize)]
struct PolicyTable {
    version: u32,
    issue: u32,
    unknown: String,
    policy: Vec<PolicyRow>,
    part_rules: Vec<Rule>,
    passive_suffixes: Vec<String>,
    passive_names: Vec<String>,
    passive_contains: Vec<String>,
    relationship_rules: Vec<Rule>,
    target_schemes: SchemeTable,
    html: HtmlPolicy,
}

static POLICY_TABLE: OnceLock<PolicyTable> = OnceLock::new();

fn policy_table() -> &'static PolicyTable {
    POLICY_TABLE.get_or_init(|| {
        let table = serde_json::from_str(include_str!("office_active_content_policy.json"))
            .unwrap_or_else(|error| {
                log::error!("office active-content policy failed to load: {error}");
                fail_closed_table()
            });
        if table.unknown != "fail_closed" {
            log::error!(
                "office active-content policy marks unknown types as '{}'; forcing fail-closed lookups",
                table.unknown
            );
        }
        log::debug!(
            "office active-content policy v{} (#{}) loaded",
            table.version,
            table.issue
        );
        table
    })
}

/// If the policy data cannot be read, every lookup is fail-closed: no part is
/// passive, no policy row exists, and `action_for` returns `FailClosed`.
fn fail_closed_table() -> PolicyTable {
    PolicyTable {
        version: 0,
        issue: 3722,
        unknown: "fail_closed".to_string(),
        policy: Vec::new(),
        part_rules: Vec::new(),
        passive_suffixes: Vec::new(),
        passive_names: Vec::new(),
        passive_contains: Vec::new(),
        relationship_rules: Vec::new(),
        target_schemes: SchemeTable {
            script: Vec::new(),
            local_file: Vec::new(),
            external: Vec::new(),
            inline_data: Vec::new(),
        },
        html: HtmlPolicy {
            blocked_tags: vec!["script".to_string()],
            interactive_tags: Vec::new(),
            remote_media_tags: Vec::new(),
            url_attributes: vec!["href".to_string(), "src".to_string()],
            event_prefix: "on".to_string(),
            safe_image_prefix: "data:image/".to_string(),
            script_image_prefixes: vec!["data:image/svg".to_string()],
            allowed_tags: Vec::new(),
        },
    }
}

/// The approved action for one feature on one surface. A missing row is
/// fail-closed, so adding a surface cannot silently allow a feature.
#[must_use]
pub fn action_for(feature: ContentFeature, surface: ConversionSurface) -> ContentAction {
    policy_table()
        .policy
        .iter()
        .find(|row| row.feature == feature && row.surface == surface)
        .map_or(ContentAction::FailClosed, |row| row.action)
}

/// The approved row, including its stable message key.
#[must_use]
pub fn policy_for(
    feature: ContentFeature,
    surface: ConversionSurface,
) -> Option<&'static PolicyRow> {
    policy_table()
        .policy
        .iter()
        .find(|row| row.feature == feature && row.surface == surface)
}

/// Maps a file extension to its product family. Project plans reuse the same
/// policy table: an OOXML package is never a project format, so an unknown
/// package part there is refused instead of guessed.
#[must_use]
pub fn family_for_extension(extension: &str) -> Option<OfficeFamily> {
    match extension
        .trim_start_matches('.')
        .to_ascii_lowercase()
        .as_str()
    {
        "docx" | "doc" | "odt" | "rtf" => Some(OfficeFamily::Docs),
        "xlsx" | "xls" | "xlsb" | "ods" => Some(OfficeFamily::Sheet),
        "pptx" | "ppt" | "odp" => Some(OfficeFamily::Slides),
        "xml" | "mpp" | "csv" | "json" => Some(OfficeFamily::Project),
        _ => None,
    }
}

/// Classification of one package part or one relationship.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PartClass {
    Passive,
    Feature(ContentFeature),
    Unknown,
}

/// Classification of a relationship target without fetching it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TargetClass {
    Internal,
    External,
    LocalFile,
    Script,
    InlineData,
    Unknown,
}

/// One relationship read from a `.rels` part.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RelationshipDescriptor {
    pub rel_type: String,
    pub target: String,
}

/// A package inventory produced without expanding XML or non-XML parts.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PackageInventory {
    pub parts: Vec<String>,
    pub relationships: Vec<RelationshipDescriptor>,
}

mod classify;
mod html;
mod receipt;

pub use classify::{
    assess_inventory, assess_office_bytes, classify_part, classify_relationship, classify_target,
    inspect_package,
};
pub use html::{sanitize_html_fragment, SanitizedFragment};
pub use receipt::{Assessment, ConversionReceipt, PolicyError, ReceiptItem};

#[cfg(test)]
mod tests;
