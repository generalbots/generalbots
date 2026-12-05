//! What the SharePoint surface reads and writes (#3144).
//!
//! SharePoint is two things in one provider: **libraries** (files, exactly the
//! Graph drive shape the OneDrive surface already consumes) and **lists**
//! (rows whose columns carry their own type). Both are modelled here so the
//! HTTP routes and the transfer runners share one vocabulary.
//!
//! Every type is pure data. Parsing lives in [`super::graph`], validation in
//! [`super::columns`], CSV conversion in [`super::csv_io`]; that split is what
//! lets the contract be asserted without a network or a database.

use chrono::{DateTime, Utc};
use std::collections::BTreeMap;

/// One site the account can access.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Site {
    /// Graph site id (`host,guid,guid`).
    pub id: String,
    /// Site name (last URL segment).
    pub name: String,
    /// Display title.
    pub display_name: String,
    /// Browser URL.
    pub web_url: String,
    /// Last modification reported by Graph.
    pub last_modified: Option<DateTime<Utc>>,
}

/// One document library of a site.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Library {
    /// Drive id used by the file endpoints.
    pub id: String,
    /// Library name.
    pub name: String,
    /// Browser URL.
    pub web_url: String,
    /// Graph drive type (`documentLibrary`).
    pub drive_type: String,
}

/// One list of a site, including the document libraries Graph reports as
/// lists.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ListInfo {
    /// List id (GUID).
    pub id: String,
    /// Internal name.
    pub name: String,
    /// Display title.
    pub display_name: String,
    /// Description, when present.
    pub description: Option<String>,
    /// Browser URL.
    pub web_url: Option<String>,
    /// Graph list template (`documentLibrary`, `genericList`, …).
    pub template: String,
}
impl ListInfo {
    /// True when this list is a document library (files, not rows).
    pub fn is_library(&self) -> bool {
        self.template.eq_ignore_ascii_case("documentLibrary")
    }
}

/// The type a list column accepts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ColumnKind {
    /// Free text.
    Text,
    /// Number (including currency).
    Number,
    /// Date or date-time.
    Date,
    /// Boolean.
    Boolean,
    /// Fixed set of choices.
    Choice,
    /// A person or group.
    Person,
    /// A lookup into another list.
    Lookup,
    /// Calculated by SharePoint (read-only by definition).
    Calculated,
    /// A hyperlink or picture.
    Hyperlink,
    /// A managed term.
    Term,
    /// A facet this surface does not model.
    Unknown,
}

impl ColumnKind {
    /// Stable code for the API and the mapping errors.
    pub const fn code(self) -> &'static str {
        match self {
            Self::Text => "text",
            Self::Number => "number",
            Self::Date => "date",
            Self::Boolean => "boolean",
            Self::Choice => "choice",
            Self::Person => "person",
            Self::Lookup => "lookup",
            Self::Calculated => "calculated",
            Self::Hyperlink => "hyperlink",
            Self::Term => "term",
            Self::Unknown => "unknown",
        }
    }

    /// True when a plain CSV value can be written into this column.
    pub const fn supports_write(self) -> bool {
        matches!(
            self,
            Self::Text | Self::Number | Self::Date | Self::Boolean | Self::Choice | Self::Hyperlink
        )
    }
}

/// One column of a list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ColumnInfo {
    /// Internal name — what the API writes.
    pub internal_name: String,
    /// Display name — what the operator sees.
    pub display_name: String,
    /// Type.
    pub kind: ColumnKind,
    /// Graph says a value is required.
    pub required: bool,
    /// Graph says the value is read-only (calculated/system columns).
    pub read_only: bool,
    /// Graph hides the column from the new/edit form.
    pub hidden: bool,
    /// Allowed values for a choice column.
    pub choices: Vec<String>,
}

/// One list item with its column values.
#[derive(Debug, Clone, PartialEq)]
pub struct ListRow {
    /// Provider item id (a decimal string).
    pub id: String,
    /// Version marker (`eTag`).
    pub e_tag: Option<String>,
    /// Last modification.
    pub modified_at: Option<DateTime<Utc>>,
    /// Creation time.
    pub created_at: Option<DateTime<Utc>>,
    /// Browser URL of the item.
    pub web_url: Option<String>,
    /// Column values keyed by internal name.
    pub fields: BTreeMap<String, serde_json::Value>,
}

impl ListRow {
    /// Version the conflict check compares.
    pub fn version(&self) -> Option<&str> {
        self.e_tag.as_deref()
    }
}

/// One document library item (file or folder).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LibraryItem {
    /// Drive item id.
    pub id: String,
    /// Name.
    pub name: String,
    /// Size in bytes; 0 for a folder.
    pub size_bytes: i64,
    /// True for a folder.
    pub is_folder: bool,
    /// MIME type, when Graph reports one.
    pub mime_type: Option<String>,
    /// Last modification.
    pub modified_at: Option<DateTime<Utc>>,
    /// Browser URL.
    pub web_url: Option<String>,
    /// Entity tag.
    pub e_tag: Option<String>,
}

/// One page of a Graph collection.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GraphPage<T> {
    /// Items in this page.
    pub items: Vec<T>,
    /// Opaque `$skiptoken` for the next page.
    pub next_page_token: Option<String>,
}

impl<T> Default for GraphPage<T> {
    fn default() -> Self {
        Self {
            items: Vec::new(),
            next_page_token: None,
        }
    }
}

/// What to list: continuation token and requested page size.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PageQuery {
    /// Token returned by the previous page.
    pub page_token: Option<String>,
    /// Requested page size; clamped by [`super::graph::page_limit`].
    pub page_size: u32,
}

/// Map one CSV column onto one list column.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ColumnMapping {
    /// CSV header.
    pub source: String,
    /// SharePoint internal name.
    pub target: String,
    /// True when this column identifies the row. The import fingerprint is
    /// computed over the key columns only (all mapped columns when none is
    /// marked), which is what makes a re-run update instead of duplicate.
    pub key: bool,
}

/// Why one mapping entry cannot be used.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MappingReason {
    /// The target internal name does not exist in the list.
    UnknownColumn,
    /// The target is a calculated or otherwise read-only column.
    ReadOnlyColumn,
    /// The on-premise column type has no CSV representation.
    UnsupportedType,
    /// A required column has no mapping.
    RequiredMissing,
    /// The same CSV header is mapped twice.
    DuplicateSource,
    /// Two sources target the same list column.
    DuplicateTarget,
    /// More mappings than the cap allows.
    TooManyColumns,
    /// The CSV value is not a number.
    InvalidNumber,
    /// The CSV value is not an ISO date.
    InvalidDate,
    /// The CSV value is not a boolean.
    InvalidBoolean,
    /// The CSV value is not one of the column's choices.
    InvalidChoice,
    /// A required value is empty.
    RequiredValue,
    /// The value is longer than the column cap.
    ValueTooLong,
}

impl MappingReason {
    /// Stable code returned in the 422 body and the job report.
    pub const fn code(self) -> &'static str {
        match self {
            Self::UnknownColumn => "unknown_column",
            Self::ReadOnlyColumn => "read_only_column",
            Self::UnsupportedType => "unsupported_type",
            Self::RequiredMissing => "required_missing",
            Self::DuplicateSource => "duplicate_source",
            Self::DuplicateTarget => "duplicate_target",
            Self::TooManyColumns => "too_many_columns",
            Self::InvalidNumber => "invalid_number",
            Self::InvalidDate => "invalid_date",
            Self::InvalidBoolean => "invalid_boolean",
            Self::InvalidChoice => "invalid_choice",
            Self::RequiredValue => "required_value",
            Self::ValueTooLong => "value_too_long",
        }
    }
}

/// One mapping or row failure. It names the field and the reason, never the
/// value: the report must not carry row content.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MappingError {
    /// CSV header or internal column name involved.
    pub field: String,
    /// Why it failed.
    pub reason: MappingReason,
}

impl MappingError {
    /// Build one error.
    pub fn new(field: impl AsRef<str>, reason: MappingReason) -> Self {
        Self {
            field: field.as_ref().to_string(),
            reason,
        }
    }
}

impl std::fmt::Display for MappingError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}: {}", self.field, self.reason.code())
    }
}
