pub use crate::storage_core::{
    cache_document_bytes, count_words, create_document_with, create_new_document,
    decode_html_entities, escape_html, generate_doc_id, get_cached_document_bytes,
    get_user_docs_path, html_to_paragraphs, load_docx_from_drive, paragraphs_to_html,
    parse_html_to_paragraphs, remove_from_cache, sanitize_owner, strip_html,
};
pub use crate::storage_docx::{convert_docx_to_html, convert_html_to_docx};
pub use crate::storage_docx_source::{
    docx_bytes_with_fidelity, persist_original_docx, DocxBytes, DocxFidelity, DocxPackage,
    DocxRegenerate, DocxSourceError,
};
pub use crate::storage_drive::{
    delete_document_from_drive, list_documents_from_drive, load_document_from_drive, save_document,
    save_document_to_drive, save_document_with_report,
    save_document_with_report_and_policy, set_document_classification, DriveSaveReport,
};
pub use crate::storage_drive_package::save_document_as_docx;
pub use crate::storage_save_back::{
    save_with_write_back, SaveBackOutcome, SaveBackRequest, SaveFidelity, SourceBinding,
};
pub use crate::storage_save_back_error::SaveBackError;
