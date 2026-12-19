use std::io::Cursor;

pub struct OoxmlDocument {
    pub original_bytes: Vec<u8>,
    pub paragraphs: Vec<ParagraphInfo>,
    /// Full editor HTML, including tables rendered by the shared import model.
    pub html: String,
}

pub struct ParagraphInfo {
    pub text: String,
    /// Inline HTML of the paragraph: escaped `w:t` text with a `span.docs-eq`
    /// at each OMML equation's position (#3195).
    pub html: String,
    pub index: usize,
}

/// `word/document.xml` of a package as text.
///
/// #3195 — the raw part is preferred over the SDK round-trip: reserialising the
/// document model can reorder attributes or drop elements it does not model,
/// and an equation must be extracted byte for byte so its export is exact. The
/// SDK path remains the fallback for packages whose main part is unusual.
pub fn main_document_xml(bytes: &[u8]) -> Result<String, String> {
    match raw_document_xml(bytes) {
        Ok(xml) => Ok(xml),
        Err(raw_error) => sdk_document_xml(bytes)
            .map_err(|sdk_error| format!("{raw_error}; SDK fallback also failed: {sdk_error}")),
    }
}

fn raw_document_xml(bytes: &[u8]) -> Result<String, String> {
    use std::io::Read;

    let mut archive = zip::ZipArchive::new(Cursor::new(bytes))
        .map_err(|e| format!("Failed to open DOCX archive: {e}"))?;
    let mut entry = archive
        .by_name(crate::docx_patch::DOCUMENT_PART)
        .map_err(|e| format!("word/document.xml not found: {e}"))?;
    let mut xml = String::new();
    entry
        .read_to_string(&mut xml)
        .map_err(|e| format!("Failed to read word/document.xml: {e}"))?;
    Ok(xml)
}

fn sdk_document_xml(bytes: &[u8]) -> Result<String, String> {
    use ooxmlsdk::parts::wordprocessing_document::WordprocessingDocument;
    use ooxmlsdk::sdk::SdkType;

    let reader = Cursor::new(bytes);
    let docx =
        WordprocessingDocument::new(reader).map_err(|e| format!("Failed to parse DOCX: {e}"))?;
    docx.main_document_part()
        .map_err(|e| format!("Failed to read the main document part: {e}"))?
        .root_element(&docx)
        .map_err(|e| format!("Failed to read the document root: {e}"))?
        .to_xml()
        .map_err(|e| format!("Failed to serialize the document root: {e}"))
}

pub fn load_docx_preserving(bytes: &[u8]) -> Result<OoxmlDocument, String> {
    let xml_str = main_document_xml(bytes).unwrap_or_else(|_| String::new());
    let paragraphs = extract_paragraphs(&xml_str);
    let html = crate::storage_docx::convert_docx_to_html(bytes).unwrap_or_else(|_| {
        let inline: Vec<String> = paragraphs
            .iter()
            .map(|paragraph| paragraph.html.clone())
            .collect();
        crate::storage_core::paragraphs_inner_html_to_html(&inline)
    });

    Ok(OoxmlDocument {
        original_bytes: bytes.to_vec(),
        paragraphs,
        html,
    })
}

/// Body paragraphs in document order.
///
/// #3263 — paragraphs are found through `docx_patch::scan_paragraphs` so a
/// paragraph nested in a textbox is its own entry instead of being merged
/// into (or swallowing the close of) its host paragraph. Textbox text then
/// round-trips as an editable paragraph, and a save can still patch the body
/// paragraph by index without the textbox shifting it.
fn extract_paragraphs(xml: &str) -> Vec<ParagraphInfo> {
    let spans = crate::docx_patch::scan_paragraphs(xml);
    let mut paragraphs = Vec::new();

    for index in 0..spans.len() {
        let own = crate::docx_patch::own_content(xml, &spans, index);
        let html = crate::math_omml::paragraph_inline_html(&own);
        let text = crate::storage_core::decode_html_entities(&crate::storage_core::strip_html(
            &html,
        ));
        let keeps = !text.trim().is_empty() || html.contains(crate::math_omml::EQ_CLASS);
        if keeps {
            paragraphs.push(ParagraphInfo { text, html, index });
        }
    }

    paragraphs
}
