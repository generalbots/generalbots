//! #4207 — upgrade paragraph-only copies of existing DOCX documents to the
//! shared table HTML model when the stored package still matches their text.
//!
//! #4833 — the check runs on document loads, so it must stay off the hot save
//! path and must never parse the whole DOCX package when that package has no
//! table. A normal generated document has no `w:tbl`; converting it to HTML
//! just to discover there is nothing to upgrade made every load (three per
//! block-patch save) scale with the whole paragraph count.

use std::collections::HashSet;
use std::sync::{Mutex, OnceLock};

use crate::state::DocState;
use crate::storage_core::{get_user_docs_path, html_to_paragraphs};

const DOCUMENT_PART: &str = "word/document.xml";

/// #4833 — packages already proven table-free by their current bytes. Saves
/// load the document once; without this probe a plain 10k-paragraph package is
/// inflated and tag-scanned on every autosave just to discover there is still
/// no `w:tbl`. Keyed by a content hash so a replaced package is checked again.
fn table_free_packages() -> &'static Mutex<HashSet<String>> {
    static CACHE: OnceLock<Mutex<HashSet<String>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashSet::new()))
}

fn package_key(package_bytes: &[u8]) -> String {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in package_bytes {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    format!("{hash:016x}:{}", package_bytes.len())
}

/// Whether the raw `word/document.xml` carries a Word table element.
///
/// This is a single linear tag scan over one already-decompressed part, not a
/// full model conversion. Malformed/absent XML conservatively answers `false`:
/// there is nothing a table upgrade could preserve from it.
pub(crate) fn document_xml_has_table(xml: &str) -> bool {
    let mut pos = 0usize;
    while let Some(tag) = crate::math_omml_scan::next_tag(xml, pos) {
        pos = tag.end;
        if tag.local == "tbl" && tag.opening {
            return true;
        }
    }
    false
}

/// Reads the document part and answers whether it contains a table.
fn package_has_table(package_bytes: &[u8]) -> bool {
    botcore::office_zip::read_part_text(package_bytes, DOCUMENT_PART)
        .ok()
        .flatten()
        .is_some_and(|xml| document_xml_has_table(&xml))
}

fn stored_html_has_table(stored_html: &str) -> bool {
    let bytes = stored_html.as_bytes();
    let mut index = 0usize;
    while index + 6 <= bytes.len() {
        if bytes[index] == b'<'
            && bytes[index + 1..index + 6].eq_ignore_ascii_case(b"table")
        {
            return true;
        }
        index += 1;
    }
    false
}

fn upgrade_with_converter<F>(
    stored_html: &str,
    package_bytes: &[u8],
    convert: F,
) -> Option<String>
where
    F: FnOnce(&[u8]) -> Result<String, String>,
{
    if stored_html_has_table(stored_html) {
        return None;
    }
    let document_xml = botcore::office_zip::read_part_text(package_bytes, DOCUMENT_PART)
        .ok()
        .flatten()?;
    if !document_xml_has_table(&document_xml) {
        return None;
    }
    let imported = convert(package_bytes).ok()?;
    if !imported.to_ascii_lowercase().contains("<table") {
        return None;
    }
    if html_to_paragraphs(&imported) != html_to_paragraphs(stored_html) {
        return None;
    }
    Some(imported)
}

/// Replaces the old flattened paragraph HTML with the shared table model only
/// when the paragraphs still match exactly; divergent user edits are kept.
pub fn upgrade_stored_table_html(stored_html: &str, package_bytes: &[u8]) -> Option<String> {
    upgrade_with_converter(stored_html, package_bytes, crate::storage_docx::convert_docx_to_html)
}

/// Load-time upgrade hook for existing stored documents.
///
/// Runs one guarded check per load/save: a body that already carries table
/// markup skips even the package read, a package without `w:tbl` skips the
/// full DOCX -> HTML conversion, and a package already in the owner-scoped
/// cache is not fetched from Drive again (#4833).
pub async fn upgrade_loaded_content(
    state: &DocState,
    user_identifier: &str,
    doc_id: &str,
    content: &mut String,
) {
    if stored_html_has_table(content) {
        return;
    }
    let package_bytes = match crate::storage_cache_scope::get_for_owner(
        user_identifier,
        doc_id,
    )
    .await
    {
        Some(bytes) => bytes,
        None => {
            let path = format!("{}/{}.docx", get_user_docs_path(user_identifier), doc_id);
            match state.drive.get_object(&state.bucket_name, &path).await {
                Ok(bytes) => bytes,
                Err(_) => return,
            }
        }
    };
    let key = package_key(&package_bytes);
    let known_table_free = table_free_packages()
        .lock()
        .ok()
        .is_some_and(|cache| cache.contains(&key));
    if known_table_free {
        return;
    }
    if !package_has_table(&package_bytes) {
        if let Ok(mut cache) = table_free_packages().lock() {
            if cache.len() >= 4096 {
                cache.clear();
            }
            cache.insert(key);
        }
        return;
    }
    if let Some(upgraded) = upgrade_stored_table_html(content, &package_bytes) {
        *content = upgraded;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Cursor, Write};
    use zip::write::SimpleFileOptions;
    use zip::ZipWriter;

    fn package_with_document(document_xml: &str) -> Vec<u8> {
        let mut buffer = Cursor::new(Vec::new());
        {
            let mut writer = ZipWriter::new(&mut buffer);
            writer
                .start_file(
                    DOCUMENT_PART,
                    SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated),
                )
                .expect("start document part");
            writer
                .write_all(document_xml.as_bytes())
                .expect("write document part");
            writer.finish().expect("finish package");
        }
        buffer.into_inner()
    }

    #[test]
    fn table_free_package_never_invokes_full_docx_conversion() {
        let package = package_with_document(
            r#"<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body><w:p><w:r><w:t>one</w:t></w:r></w:p></w:body></w:document>"#,
        );
        let upgraded = upgrade_with_converter("<p>one</p>", &package, |_| {
            panic!("a package without w:tbl must not be converted to HTML")
        });
        assert!(upgraded.is_none());
        assert!(!package_has_table(&package));
    }

    #[test]
    fn table_package_still_runs_the_guarded_upgrade() {
        let package = package_with_document(
            r#"<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body><w:p><w:r><w:t>one</w:t></w:r></w:p><w:tbl><w:tr><w:tc><w:p><w:r><w:t>cell</w:t></w:r></w:p></w:tc></w:tr></w:tbl></w:body></w:document>"#,
        );
        assert!(package_has_table(&package));
        let upgraded = upgrade_with_converter("<p>one</p>", &package, |_| {
            Ok("<p>one</p><table><tr><td>cell</td></tr></table>".to_string())
        });
        assert_eq!(
            upgraded.as_deref(),
            Some("<p>one</p><table><tr><td>cell</td></tr></table>")
        );
    }

    #[test]
    fn stored_table_markup_skips_the_upgrade_entirely() {
        let package = package_with_document("<w:document><w:body><w:tbl/></w:body></w:document>");
        assert!(upgrade_with_converter("<table><tr/></table>", &package, |_| {
            panic!("already-upgraded HTML must not be converted again")
        })
        .is_none());
    }
}
