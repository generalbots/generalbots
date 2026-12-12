//! Legacy table classification and the table → target mapping document.
//!
//! Classification is deliberately conservative: a table we have never reviewed
//! is `archive_only` with a reason instead of being imported by guesswork. The
//! archive-only list is fixed here (and mirrored by the manifest), so the
//! inventory and the decommission export cannot disagree about a table.

use serde::{Deserialize, Serialize};

/// Archive-only tables of the legacy XRM. They are retained for legal/records
/// reasons and never written into a GB target app.
pub const ARCHIVE_ONLY: &[&str] = &[
    "mailing_members",
    "datasets",
    "dataset_rows",
    "dataset_columns",
    "legacy_leads",
    "contact_qa",
];

/// How one legacy table is treated by default.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TableClass {
    pub area: &'static str,
    pub archive_only: bool,
    pub reason: Option<&'static str>,
    pub natural_key: Option<&'static str>,
    pub target: Option<&'static str>,
}

/// Reviewed tables. The first column is the legacy name; the second the GB
/// target entity; the third an optional natural key used for duplicates.
const REVIEWED: &[(&str, &str, Option<&str>)] = &[
    ("contacts", "people.contacts", Some("email")),
    ("accounts", "people.companies", Some("name")),
    ("companies", "people.companies", Some("name")),
    ("leads", "campaigns.leads", Some("email")),
    ("deals", "sales.deals", Some("name")),
    ("opportunities", "sales.deals", Some("name")),
    ("pipeline_stages", "sales.pipeline_stages", Some("name")),
    ("activities", "sales.activities", None),
    ("notes", "workspace.notes", None),
    ("attachments", "drive.files", None),
    ("users", "directory.users", Some("email")),
    ("teams", "directory.groups", Some("name")),
    ("products", "inventory.products", Some("sku")),
    ("price_books", "sales.price_books", Some("name")),
    ("quotes", "sales.quotes", Some("number")),
    ("orders", "sales.orders", Some("number")),
];

const ARCHIVE_REASON: &str = "retained for records; not imported";

/// Classify one legacy table by name. Unknown tables are archive-only.
pub fn classify(table: &str) -> TableClass {
    if ARCHIVE_ONLY.contains(&table) {
        return TableClass {
            area: "archive",
            archive_only: true,
            reason: Some(ARCHIVE_REASON),
            natural_key: None,
            target: None,
        };
    }
    for (name, target, natural_key) in REVIEWED {
        if *name == table {
            return TableClass {
                area: area_of(target),
                archive_only: false,
                reason: None,
                natural_key: *natural_key,
                target: Some(target),
            };
        }
    }
    TableClass {
        area: "unreviewed",
        archive_only: true,
        reason: Some("unreviewed legacy table; archive-only until mapped"),
        natural_key: None,
        target: None,
    }
}

fn area_of(target: &str) -> &'static str {
    match target.split('.').next().unwrap_or("xrm") {
        "people" => "people",
        "campaigns" => "campaigns",
        "sales" => "sales",
        "workspace" => "workspace",
        "drive" => "drive",
        "directory" => "directory",
        "inventory" => "inventory",
        _ => "xrm",
    }
}

/// Decision for one table in the operator's map.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Decision {
    Map,
    Archive,
    Skip,
    Reject,
    /// No decision was saved for this table yet.
    Unmatched,
}

impl Decision {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Map => "map",
            Self::Archive => "archive",
            Self::Skip => "skip",
            Self::Reject => "reject",
            Self::Unmatched => "unmatched",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "map" => Some(Self::Map),
            "archive" => Some(Self::Archive),
            "skip" => Some(Self::Skip),
            "reject" => Some(Self::Reject),
            "unmatched" => Some(Self::Unmatched),
            _ => None,
        }
    }
}

/// One saved mapping row.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MapEntry {
    pub table: String,
    pub target: String,
    #[serde(default)]
    pub transform: String,
    pub archive_only: bool,
    pub decision: Decision,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub natural_key: Option<String>,
}

impl MapEntry {
    /// The default decision for a table, before an operator edits it.
    pub fn default_for(table: &str) -> Self {
        let class = classify(table);
        let decision = if class.archive_only {
            Decision::Archive
        } else {
            Decision::Map
        };
        Self {
            table: table.to_string(),
            target: class.target.unwrap_or_default().to_string(),
            transform: String::new(),
            archive_only: class.archive_only,
            decision,
            natural_key: class.natural_key.map(str::to_string),
        }
    }

    /// Complete means mapped with a target, archived, or explicitly skipped.
    pub fn is_complete(&self) -> bool {
        match self.decision {
            Decision::Map => !self.target.trim().is_empty(),
            Decision::Archive | Decision::Skip => true,
            Decision::Reject | Decision::Unmatched => false,
        }
    }
}

/// The whole map document returned by `GET`/`PUT /map`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MigrationMap {
    pub version: i32,
    pub saved_at: Option<String>,
    pub entries: Vec<MapEntry>,
}

impl MigrationMap {
    pub fn default_for_tables(tables: &[String]) -> Self {
        Self {
            version: 0,
            saved_at: None,
            entries: tables
                .iter()
                .map(|table| MapEntry::default_for(table))
                .collect(),
        }
    }

    /// Tables the inventory has but the map does not cover, or covers with a
    /// blocking decision. The cutover gate blocks while this is non-empty.
    pub fn unmatched(&self) -> Vec<String> {
        let mut out: Vec<String> = self
            .entries
            .iter()
            .filter(|entry| !entry.is_complete())
            .map(|entry| entry.table.clone())
            .collect();
        out.sort();
        out
    }

    pub fn entry(&self, table: &str) -> Option<&MapEntry> {
        self.entries.iter().find(|entry| entry.table == table)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn archive_only_tables_and_unknowns_are_archived() {
        for table in ARCHIVE_ONLY {
            let class = classify(table);
            assert!(class.archive_only, "{table} must be archive-only");
            assert!(class.reason.is_some());
        }
        let unknown = classify("some_never_seen_table");
        assert!(unknown.archive_only);
        assert_eq!(unknown.area, "unreviewed");
    }

    #[test]
    fn reviewed_tables_are_not_archive_only_and_carry_a_natural_key() {
        let class = classify("contacts");
        assert!(!class.archive_only);
        assert_eq!(class.natural_key, Some("email"));
        assert_eq!(class.target, Some("people.contacts"));
    }

    #[test]
    fn no_crm_prefixed_table_survives_the_rename() {
        for (name, target, _) in REVIEWED {
            assert!(!name.starts_with("crm_"));
            assert!(!target.contains("crm_"));
        }
    }
}
