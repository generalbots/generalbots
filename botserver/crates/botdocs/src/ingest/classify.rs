//! Destination and content-kind classifier for legacy documents.

use super::redact::{restricted_filename, secret_filename};
use super::types::{Destination, DocumentKind, QaEntry, RedactionAudit, SheetData};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Classification {
    pub kind: DocumentKind,
    pub destination: Destination,
    pub app: Option<String>,
    pub blocked_from_shared: bool,
}

/// Classify a document using filename intent, extracted structure and the
/// redaction audit. Priority: secrets → vault; restricted/PII/contract →
/// archive; FAQ → KB structured Q&A; policy/handbook → Docs (also KB-indexed);
/// procedure → skill candidate; data table → app importer; research → Research;
/// everything else → KB.
pub fn classify(
    path: &str,
    format: &str,
    sheets: &[SheetData],
    qa: &[QaEntry],
    audit: &RedactionAudit,
    text: &str,
) -> Classification {
    let lower = path.to_ascii_lowercase();
    let name = lower.rsplit('/').next().unwrap_or(&lower);

    if secret_filename(path) || audit.has_secret {
        return Classification {
            kind: DocumentKind::Secret,
            destination: Destination::Vault,
            app: Some("vault".to_string()),
            blocked_from_shared: true,
        };
    }

    if name.contains("contract") {
        return Classification {
            kind: DocumentKind::Contract,
            destination: Destination::Archive,
            app: None,
            blocked_from_shared: true,
        };
    }

    if restricted_filename(path) || audit.has_pii {
        return Classification {
            kind: DocumentKind::Archive,
            destination: Destination::Archive,
            app: None,
            blocked_from_shared: true,
        };
    }

    let faq_name = name.contains("faq") || name.contains("perguntas") || name.contains("q&a");
    let faq_content = !qa.is_empty() || has_faq_heading(text);
    if faq_name || faq_content {
        return Classification {
            kind: DocumentKind::Faq,
            destination: Destination::Kb,
            app: None,
            blocked_from_shared: false,
        };
    }

    if is_policy(name, text) {
        return Classification {
            kind: DocumentKind::Policy,
            destination: Destination::Docs,
            app: None,
            blocked_from_shared: false,
        };
    }

    if is_procedure(name, text) {
        return Classification {
            kind: DocumentKind::Procedure,
            destination: Destination::App,
            app: Some("skill".to_string()),
            blocked_from_shared: false,
        };
    }

    if matches!(format, "xlsx" | "xls" | "xlsb" | "ods") {
        let app = detect_app(name, sheets);
        return Classification {
            kind: DocumentKind::Data,
            destination: Destination::App,
            app: Some(app),
            blocked_from_shared: false,
        };
    }

    if is_research(name, text) {
        return Classification {
            kind: DocumentKind::Reference,
            destination: Destination::Research,
            app: Some("research".to_string()),
            blocked_from_shared: false,
        };
    }

    Classification {
        kind: DocumentKind::Reference,
        destination: Destination::Kb,
        app: None,
        blocked_from_shared: false,
    }
}

fn has_faq_heading(text: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    lower.starts_with("faq")
        || lower.contains(" frequently asked questions")
        || lower.contains("q: ")
        || lower.contains("question:")
}

fn is_policy(name: &str, text: &str) -> bool {
    let policy_names = ["policy", "handbook", "intranet", "manual", "code-of-conduct", "politica", "política"];
    if policy_names.iter().any(|needle| name.contains(needle)) {
        return true;
    }
    let sample: String = text.chars().take(1_500).collect::<String>().to_ascii_lowercase();
    ["policy", "handbook", "code of conduct", "compliance", "procedure", "internal rules"]
        .iter()
        .any(|needle| sample.contains(needle))
        && !sample.contains("q: ")
}

fn is_procedure(name: &str, text: &str) -> bool {
    let names = ["procedure", "howto", "how-to", "playbook", "runbook", "workflow", "step-by-step"];
    if names.iter().any(|needle| name.contains(needle)) {
        return true;
    }
    let sample: String = text.chars().take(1_000).collect::<String>().to_ascii_lowercase();
    sample.contains("step 1") && sample.contains("step 2")
}

fn is_research(name: &str, text: &str) -> bool {
    let names = ["research", "market", "competitor", "analysis", "benchmark", "study", "pesquisa"];
    if names.iter().any(|needle| name.contains(needle)) {
        return true;
    }
    let sample: String = text.chars().take(1_000).collect::<String>().to_ascii_lowercase();
    sample.contains("competitor analysis") || sample.contains("market research")
}

/// Pick the app importer for a tabular document from headers or filename.
fn detect_app(name: &str, sheets: &[SheetData]) -> String {
    let headers = sheet_headers(sheets);
    let haystack = format!("{name} {}", headers).to_ascii_lowercase();
    if ["contact", "contacts", "people", "person", "employee", "employees", "client", "clients"]
        .iter()
        .any(|needle| haystack.contains(needle))
    {
        return "people".to_string();
    }
    if ["product", "products", "sku", "price", "catalog", "catalogue", "inventory"]
        .iter()
        .any(|needle| haystack.contains(needle))
    {
        return "products".to_string();
    }
    if ["campaign", "campaigns", "marketing", "leads", "lead", "ads"]
        .iter()
        .any(|needle| haystack.contains(needle))
    {
        return "campaigns".to_string();
    }
    "xrm".to_string()
}

fn sheet_headers(sheets: &[SheetData]) -> String {
    let mut out = String::new();
    for sheet in sheets {
        if let Some(row) = sheet.rows.first() {
            out.push_str(&row.cells.join(" "));
            out.push(' ');
        }
        out.push_str(&sheet.name);
        out.push(' ');
    }
    out
}
