//! The inventory: what a migration import can carry, as a documented shape.
//!
//! An operator (or the model driving the desktop app) needs to know, *before*
//! preparing an export, which object types this server accepts, what each one
//! becomes in GB7 and how many of them a single bundle may carry. That answer
//! is the inventory served by `GET /api/migration/inventory`; the same numbers
//! bound the parser, so the document cannot drift from the behaviour.

use serde_json::{json, Value};

use super::bundle::{ItemKind, ReasonCode, BUNDLE_FORMAT, BUNDLE_VERSION};
use super::parse::{
    MAX_BUNDLE_BYTES, MAX_CONVERSATIONS, MAX_CONVERSATION_MESSAGES, MAX_FILES, MAX_MEMORIES,
    MAX_SKILLS,
};
use super::refusal::{CODE_UNREADABLE, CODE_UNSUPPORTED};

/// One accepted section of a bundle.
struct Section {
    kind: ItemKind,
    entry: &'static str,
    target: &'static str,
    limit: usize,
    description: &'static str,
}

/// The four object types an import can receive, with their budget and target.
const SECTIONS: [Section; 4] = [
    Section {
        kind: ItemKind::Conversation,
        entry: "conversations.jsonl",
        target: "user_sessions + message_history",
        limit: MAX_CONVERSATIONS,
        description: "one conversation per line; imported with the chat's own encryption like a native conversation",
    },
    Section {
        kind: ItemKind::Memory,
        entry: "memories.json",
        target: "bot_memories",
        limit: MAX_MEMORIES,
        description: "a memory or preference note, stored under the migration-import: key prefix so it never overwrites a native note",
    },
    Section {
        kind: ItemKind::Skill,
        entry: "skills/<slug>/skill.json",
        target: "basic_tools",
        limit: MAX_SKILLS,
        description: "a skill package whose tools are registered through the same upsert the drive compiler uses, so an imported tool is callable",
    },
    Section {
        kind: ItemKind::File,
        entry: "files/<path>",
        target: "bot Drive + drive_files",
        limit: MAX_FILES,
        description: "an attached file under the bot's migration-import/files/ area, indexed so Drive lists it like any other file",
    },
];

/// The importer inventory and the shape it accepts.
pub fn inventory() -> Value {
    let sections: Vec<Value> = SECTIONS
        .iter()
        .map(|section| {
            json!({
                "kind": section.kind.as_str(),
                "entry": section.entry,
                "target": section.target,
                "limit": section.limit,
                "description": section.description,
            })
        })
        .collect();
    json!({
        "format": BUNDLE_FORMAT,
        "version": BUNDLE_VERSION,
        "layout": [
            "manifest.json",
            "conversations.jsonl",
            "memories.json",
            "skills/<slug>/skill.json",
            "files/<path>",
        ],
        "sections": sections,
        "limits": {
            "bundle_bytes": MAX_BUNDLE_BYTES,
            "messages_per_conversation": MAX_CONVERSATION_MESSAGES,
        },
        "statuses": [
            { "status": "new", "phase": "dry-run", "meaning": "the plan will create it" },
            { "status": "duplicate", "phase": "dry-run", "meaning": "already present; the apply will skip it" },
            { "status": "rejected", "phase": "dry-run", "meaning": "the plan will not create it: invalid item, missing part or limit" },
            { "status": "imported", "phase": "apply", "meaning": "the apply created it" },
            { "status": "skipped", "phase": "apply", "meaning": "the apply found it already present" },
            { "status": "failed", "phase": "apply", "meaning": "this item failed; every other item still imported" },
        ],
        "refusals": [
            { "code": CODE_UNSUPPORTED, "when": "the archive declares another format or another schema version" },
            { "code": CODE_UNREADABLE, "when": "manifest.json is missing or is not a manifest" },
        ],
        "reasons": reason_catalog(),
        "flow": [
            "POST /api/migration/import          dry-run: counts and per-item status, nothing written",
            "POST /api/migration/import/{id}/apply  idempotent apply: one outcome per item",
            "GET  /api/migration/import/{id}/report verification report as downloadable JSON",
        ],
        "document_ingestion": document_ingestion(),
        "documents": document_ingestion(),
    })
}

/// `#4543` — legacy document ingestion contract (dry-run/apply docs, KB,
/// research, app tables, vault and restricted archive).
fn document_ingestion() -> Value {
    json!({
        "format": "gb-document-ingestion",
        "version": 1,
        "formats": ["docx", "xlsx", "xls", "xlsb", "ods", "md", "markdown"],
        "destinations": ["docs", "kb", "research", "app", "vault", "archive"],
        "flags": ["pii", "secrets", "duplicates", "blocked_from_shared", "faq_entries"],
        "redaction": {
            "rules": [
                "private_key", "secret_marker", "api_key", "aws_key", "github_token",
                "credential_assignment", "email", "cpf", "payment_card", "phone"
            ],
            "audit_never_stores_original_values": true,
            "blocked_destinations": ["vault", "archive"]
        },
        "faq": "FAQ/Q&A sheets and Q/A blocks become structured citations (sheet+row or section+line)",
        "idempotency": "manifest index stores source_path -> sha256/version; unchanged skips, changed versions",
        "endpoints": [
            "GET  /api/migration/documents/inventory?prefix=...   classify Drive prefix, counts by destination, PII/secret/duplicate flags",
            "POST /api/migration/documents/dry-run             inline files or Drive prefix -> dry-run report, nothing shared written",
            "POST /api/migration/documents/{import_id}/apply    idempotent version-aware apply",
            "POST /api/migration/documents/{import_id}/resume   resume pending items after interruption",
            "GET  /api/migration/documents/{import_id}/report   verification JSON with citations and redaction audit",
            "POST /api/migration/documents/kb/cleanup            admin cleanup: delete imported kb_documents rows matching prefix/document_ids/import_id, evict the KB index and drop manifest entries",
        ],
        "kb_search": "GET /api/docs/kb/search?q=... returns cited hits or not_found (rebuilt from persisted kb_documents on boot)",
        "research": "GET /api/research?q=... returns cited answer or not_found",
    })
}

/// Every per-item reason code, so an operator can map a report row to a cause
/// without matching prose.
fn reason_catalog() -> Vec<Value> {
    let when = |code: ReasonCode| match code {
        ReasonCode::AlreadyPresent => "the same identity is already present; the apply skips it",
        ReasonCode::LimitReached => {
            "the bundle carries more items of this kind than one import accepts"
        }
        ReasonCode::UnreadableSection => "the bundle's section or entry could not be read",
        ReasonCode::InvalidItem => {
            "the entry is present but is not the document the importer expects"
        }
        ReasonCode::MissingPart => "a part the bundle declared is absent",
        ReasonCode::UnsafePath => "a declared path, slug or name is not a safe single value",
        ReasonCode::TooLarge => "the item exceeds the accepted length or message count",
        ReasonCode::StoreFailed => "the target database refused this item",
        ReasonCode::DriveFailed => "the target Drive refused this item",
    };
    ReasonCode::ALL
        .iter()
        .map(|code| json!({ "code": code.as_str(), "when": when(*code) }))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_reason_code_is_documented() {
        let inventory = inventory();
        let reasons = inventory["reasons"].as_array().cloned().unwrap_or_default();
        assert_eq!(reasons.len(), ReasonCode::ALL.len());
        for reason in reasons {
            assert!(reason["code"].as_str().is_some_and(|code| !code.is_empty()));
            assert!(reason["when"].as_str().is_some_and(|when| !when.is_empty()));
        }
    }

    #[test]
    fn the_inventory_names_every_accepted_section() {
        let inventory = inventory();
        let sections = inventory["sections"]
            .as_array()
            .cloned()
            .unwrap_or_default();
        assert_eq!(sections.len(), ItemKind::ALL.len());
        for kind in ItemKind::ALL {
            assert!(
                sections
                    .iter()
                    .any(|section| section["kind"] == kind.as_str()),
                "the inventory must describe {}",
                kind.as_str()
            );
        }
    }

    #[test]
    fn the_inventory_documents_the_shape_and_the_refusals() {
        let inventory = inventory();
        assert_eq!(inventory["format"], BUNDLE_FORMAT);
        assert_eq!(inventory["version"], BUNDLE_VERSION);
        let refusals = inventory["refusals"]
            .as_array()
            .cloned()
            .unwrap_or_default();
        let codes: Vec<&str> = refusals
            .iter()
            .filter_map(|entry| entry["code"].as_str())
            .collect();
        assert!(codes.contains(&CODE_UNSUPPORTED));
        assert!(codes.contains(&CODE_UNREADABLE));
    }

    #[test]
    fn the_inventory_describes_legacy_document_ingestion() {
        let inventory = inventory();
        let docs = &inventory["document_ingestion"];
        assert_eq!(docs["format"], "gb-document-ingestion");
        let destinations = docs["destinations"]
            .as_array()
            .cloned()
            .unwrap_or_default();
        for expected in ["docs", "kb", "research", "app", "vault", "archive"] {
            assert!(
                destinations.iter().any(|value| value == expected),
                "missing destination {expected}"
            );
        }
        let formats = docs["formats"].as_array().cloned().unwrap_or_default();
        for expected in ["docx", "xlsx", "ods", "md"] {
            assert!(formats.iter().any(|value| value == expected));
        }
        assert!(inventory["documents"].is_object());
    }
}
