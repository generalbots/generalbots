//! P01 — MSPDI root/namespace classification positive and refusal cases.
use super::*;

use crate::import::{ImportFormat, ImportOptions, ProjectImportService};

const VALID_XML: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<Project xmlns="http://schemas.microsoft.com/project">
  <Name>Classify</Name>
  <Tasks>
    <Task><UID>1</UID><Name>Task</Name><WBS>1</WBS><OutlineLevel>1</OutlineLevel><Start>2026-09-01T00:00:00</Start><Finish>2026-09-01T00:00:00</Finish><Duration>PT8H</Duration></Task>
  </Tasks>
</Project>"#;

fn import(xml: &str) -> Result<crate::import::ImportResult, String> {
    ProjectImportService::new().import(
        xml.as_bytes(),
        ImportOptions {
            format: ImportFormat::MsProjectXml,
            ..ImportOptions::default()
        },
    )
}

#[test]
fn project_root_with_mspdi_namespace_is_accepted() {
    let document = validate_mspdi_document(VALID_XML).expect("valid MSPDI");
    assert_eq!(
        document.namespace.as_deref(),
        Some("http://schemas.microsoft.com/project")
    );
    let imported = import(VALID_XML).expect("fixture imports");
    assert_eq!(
        imported.project.settings.source_kind.as_deref(),
        Some("ms_project_xml")
    );
}

#[test]
fn project_root_without_namespace_and_with_comments_is_accepted() {
    let xml = "<?xml version=\"1.0\"?>\n<!-- comment before root -->\n<Project>\n<Name>Hand authored</Name>\n</Project>";
    let document = validate_mspdi_document(xml).expect("no namespace is accepted");
    assert_eq!(document.namespace, None);
    assert!(import(xml).is_ok());
}

#[test]
fn renamed_or_none_project_root_is_refused_before_import() {
    let workbook = VALID_XML.replace("<Project ", "<Workbook ").replace("</Project>", "</Workbook>");
    let error = import(&workbook).err().expect("non-MSPDI root must fail");
    assert!(error.contains("Project"), "{error}");
    assert!(error.contains("No project was created"), "{error}");
    assert!(validate_mspdi_document("<?xml version=\"1.0\"?><Spreadsheet/>").is_err());
}

#[test]
fn unrelated_namespace_is_refused_before_import() {
    let wrong = VALID_XML.replace(
        "http://schemas.microsoft.com/project",
        "http://example.com/spreadsheet",
    );
    let error = import(&wrong).err().expect("wrong namespace must fail");
    assert!(error.contains("namespace"), "{error}");
    assert!(error.contains("No project was created"), "{error}");
}

#[test]
fn malformed_or_empty_xml_is_refused() {
    assert!(validate_mspdi_document("").is_err());
    assert!(validate_mspdi_document("<Project").is_err());
    assert!(validate_mspdi_document("not xml").is_err());
}
