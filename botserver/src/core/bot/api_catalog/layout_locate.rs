//! #3102 — `vision.layout.locate`: which section/table answers this.
//!
//! A chat turn sees the user's question and a document name, not the layout.
//! Parsing answers *what* the document contains; this verb answers *where* a
//! phrase lives inside it, which is the difference between "the fee is 18.00"
//! and "the fee is in the Fees & charges table on page 4".
//!
//! The answer is typed. [`LayoutLocation`] has four variants — `Section`,
//! `Table`, `Page`, `Document` — which are also the fallback ladder: a phrase
//! inside a table answers with the table, a phrase under a heading answers
//! with the section, a scan without headings answers with its page, and a
//! phrase only the flattened text carries answers with the whole document.
//! When nothing can be parsed the answer says `unavailable` with a sanitized
//! reason instead of failing the turn.

use super::*;

/// Headings listed in the outline of one answer.
#[cfg(feature = "vision")]
const MAX_OUTLINE_SECTIONS: usize = 40;

/// Tables listed in the outline of one answer.
#[cfg(feature = "vision")]
const MAX_OUTLINE_TABLES: usize = 10;

/// Executes `vision.layout.locate`.
pub(super) async fn execute(
    state: &Arc<AppState>,
    bot_uuid: Uuid,
    params: &Value,
) -> Result<Value, String> {
    #[cfg(feature = "vision")]
    {
        use super::layout_verbs::{param_str, parse_drive_document, ParseFailure};
        let query =
            param_str(params, "query").ok_or_else(|| "params.query is required".to_string())?;
        match parse_drive_document(state, bot_uuid, params).await {
            Ok(parsed) => Ok(answer(
                &parsed.file_name,
                &parsed.key,
                &query,
                &parsed.layout,
            )),
            Err(ParseFailure::Request(detail)) => Err(detail),
            // A corrupt or encrypted document is a page-level fact, not a
            // broken request: answer "unavailable" so the turn keeps going.
            Err(ParseFailure::Layout(detail)) => {
                let path = param_str(params, "path").unwrap_or_default();
                Ok(unavailable(&path, &query, "parse_failed", &detail))
            }
        }
    }
    #[cfg(not(feature = "vision"))]
    {
        let _ = (state, bot_uuid, params);
        Err("layout parsing requires the vision feature".to_string())
    }
}

/// The typed answer: where the phrase is, and the outline it was found in.
#[cfg(feature = "vision")]
fn answer(
    file_name: &str,
    drive_key: &str,
    query: &str,
    layout: &botvision::DocumentLayout,
) -> Value {
    let structure = botdrive::layout_structure::DocumentStructure::from_layout(layout);
    let outline = outline_of(&structure, layout);
    if layout.searchable_text.trim().is_empty() && structure.entries.is_empty() {
        return unavailable(
            file_name,
            query,
            "no_text",
            "the parser read no text from this document",
        );
    }
    match structure.locate(query) {
        Some(location) => {
            let branch = location.branch();
            let message = describe(file_name, &location);
            json!({
                "file": file_name,
                "path": drive_key,
                "query": query,
                "found": true,
                "branch": branch,
                "locator": location,
                "outline": outline,
                "message": message,
            })
        }
        None if structure.has_structure() => not_found(
            file_name,
            drive_key,
            query,
            "not_present",
            "no section, table or page carries this phrase",
            outline,
        ),
        // A document whose structure did not survive: the phrase is not in
        // the text at all, which is still a definite answer.
        None => not_found(
            file_name,
            drive_key,
            query,
            "no_structure",
            "the phrase is not in the parsed text and the document has no headings or tables to search",
            outline,
        ),
    }
}

/// The outline: section headings, table geometry and whether the document is
/// structured at all. Bounded, so a 300-page contract stays one tool result.
#[cfg(feature = "vision")]
fn outline_of(
    structure: &botdrive::layout_structure::DocumentStructure,
    layout: &botvision::DocumentLayout,
) -> Value {
    let sections: Vec<Value> = structure
        .sections()
        .iter()
        .take(MAX_OUTLINE_SECTIONS)
        .map(|entry| {
            json!({
                "heading": entry.heading,
                "page": entry.page,
                "block": entry.block_id,
            })
        })
        .collect();
    let tables: Vec<Value> = structure
        .tables()
        .iter()
        .take(MAX_OUTLINE_TABLES)
        .map(|entry| {
            let shape = entry.table.as_ref();
            json!({
                "page": entry.page,
                "block": entry.block_id,
                "rows": shape.map(|shape| shape.rows).unwrap_or(0),
                "columns": shape.map(|shape| shape.columns).unwrap_or(0),
                "header": shape.and_then(|shape| shape.header.clone()),
            })
        })
        .collect();
    json!({
        "page_count": layout.page_count,
        "has_structure": structure.has_structure(),
        "sections": sections,
        "tables": tables,
    })
}

/// One sentence the model can repeat, built from the typed locator only.
#[cfg(feature = "vision")]
fn describe(file_name: &str, location: &botdrive::layout_structure::LayoutLocation) -> String {
    use botdrive::layout_structure::LayoutLocation;
    match location {
        LayoutLocation::Section { heading, page, .. } => {
            format!("Found in section \"{heading}\" of {file_name}, page {page}.")
        }
        LayoutLocation::Table {
            page,
            rows,
            columns,
            header,
            section,
            ..
        } => match (section, header) {
            (Some(section), Some(header)) => format!(
                "Found in the {rows}x{columns} table under \"{section}\" in {file_name}, page {page} (header: {header})."
            ),
            (None, Some(header)) => format!(
                "Found in the {rows}x{columns} table of {file_name}, page {page} (header: {header})."
            ),
            _ => format!("Found in a table of {file_name}, page {page}."),
        },
        LayoutLocation::Page { page, .. } => {
            format!("Found on page {page} of {file_name}; the document has no headings or tables.")
        }
        LayoutLocation::Document { page_count, .. } => format!(
            "Found in the flattened text of {file_name} ({page_count} pages); no section or table owns it."
        ),
    }
}

#[cfg(feature = "vision")]
fn not_found(
    file_name: &str,
    drive_key: &str,
    query: &str,
    reason: &str,
    detail: &str,
    outline: Value,
) -> Value {
    json!({
        "file": file_name,
        "path": drive_key,
        "query": query,
        "found": false,
        "branch": "none",
        "reason": reason,
        "detail": detail,
        "locator": Value::Null,
        "outline": outline,
        "message": format!("The phrase \"{query}\" was not found in {file_name}."),
    })
}

#[cfg(feature = "vision")]
fn unavailable(file_name: &str, query: &str, reason: &str, detail: &str) -> Value {
    json!({
        "file": file_name,
        "query": query,
        "found": false,
        "branch": "unavailable",
        "reason": reason,
        "detail": detail,
        "locator": Value::Null,
        "outline": Value::Null,
        "message": format!("{file_name} could not be read: {detail}."),
    })
}

#[cfg(all(test, feature = "vision"))]
mod tests {
    use super::*;
    use botdrive::layout_structure::LayoutLocation;

    fn table_location() -> LayoutLocation {
        LayoutLocation::Table {
            page: 4,
            block_id: "p4-b2".to_string(),
            rows: 3,
            columns: 2,
            header: Some("Fee | Amount".to_string()),
            section: Some("Fees & charges".to_string()),
            excerpt: "Late payment | 18.00".to_string(),
        }
    }

    /// The sentence the model repeats names the table, its section and page.
    #[test]
    fn a_table_match_is_described_with_its_section_and_page() {
        let message = describe("contract.pdf", &table_location());
        assert!(message.contains("Fees & charges"), "{message}");
        assert!(message.contains("page 4"), "{message}");
        assert!(message.contains("3x2"), "{message}");
    }

    /// The unstructured fallbacks are described honestly: no invented heading.
    #[test]
    fn page_and_document_matches_say_the_structure_is_missing() {
        let page = LayoutLocation::Page {
            page: 2,
            excerpt: "Notebook 18.00".to_string(),
        };
        assert!(describe("receipt.png", &page).contains("no headings or tables"));
        let document = LayoutLocation::Document {
            page_count: 9,
            excerpt: "nomor seri 4711".to_string(),
        };
        assert!(describe("bundle.pdf", &document).contains("no section or table owns it"));
    }

    /// A corrupt file answers a typed `unavailable`, never a broken turn.
    #[test]
    fn an_unreadable_document_is_typed_not_an_error() {
        let value = unavailable(
            "broken.pdf",
            "fee",
            "parse_failed",
            "the page could not be read",
        );
        assert_eq!(value["found"], false);
        assert_eq!(value["branch"], "unavailable");
        assert_eq!(value["reason"], "parse_failed");
        assert!(value["locator"].is_null());
        assert!(value["detail"]
            .as_str()
            .is_some_and(|detail| detail.contains("page could not be read")));
    }

    /// A phrase that is simply absent keeps the outline so the model can ask a
    /// better follow-up instead of re-parsing.
    #[test]
    fn a_missing_phrase_keeps_the_outline() {
        let value = not_found(
            "contract.pdf",
            "docs/contract.pdf",
            "late fee",
            "not_present",
            "no section, table or page carries this phrase",
            json!({"page_count": 4, "sections": [], "tables": []}),
        );
        assert_eq!(value["found"], false);
        assert_eq!(value["branch"], "none");
        assert_eq!(value["outline"]["page_count"], 4);
    }
}
