use chrono::{DateTime, Utc};
use once_cell::sync::Lazy;
use std::collections::HashMap;
use tokio::sync::RwLock;
use uuid::Uuid;

use crate::state::DocState;
use crate::storage_docx::convert_docx_to_html;
use crate::types::Document;

/// Document id → (bytes, last modification time) of the in-memory cache.
type DocumentCache = Lazy<RwLock<HashMap<String, (Vec<u8>, DateTime<Utc>)>>>;

static DOCUMENT_CACHE: DocumentCache = Lazy::new(|| RwLock::new(HashMap::new()));

const CACHE_TTL_SECS: i64 = 3600;

/// Normalises an owner id into a single Drive path segment.
///
/// The owner is always a server-verified id (#2135) — a directory UUID or the
/// per-install desktop id — so this only removes separators a future identity
/// source could smuggle in; it is not an authorisation check.
pub fn sanitize_owner(user_identifier: &str) -> String {
    user_identifier
        .replace(['/', '\\', ':', '*', '?', '"', '<', '>', '|'], "_")
        .to_lowercase()
}

/// Drive prefix owning every document of `user_identifier`.
///
/// Callers must pass a verified owner (`DocUser::id`); there is no default, so
/// no request can fall back to a namespace shared with other accounts.
pub fn get_user_docs_path(user_identifier: &str) -> String {
    format!("users/{}/docs", sanitize_owner(user_identifier))
}

pub fn generate_doc_id() -> String {
    Uuid::new_v4().to_string()
}

pub async fn cache_document_bytes(doc_id: &str, bytes: Vec<u8>) {
    let mut cache = DOCUMENT_CACHE.write().await;
    cache.insert(doc_id.to_string(), (bytes, Utc::now()));

    let now = Utc::now();
    cache.retain(|_, (_, modified)| (now - *modified).num_seconds() < CACHE_TTL_SECS);
}

pub async fn get_cached_document_bytes(doc_id: &str) -> Option<Vec<u8>> {
    let cache = DOCUMENT_CACHE.read().await;
    cache.get(doc_id).map(|(bytes, _)| bytes.clone())
}

pub async fn remove_from_cache(doc_id: &str) {
    let mut cache = DOCUMENT_CACHE.write().await;
    cache.remove(doc_id);
    let suffix = format!("::{doc_id}");
    cache.retain(|key, _| !key.ends_with(&suffix));
    drop(cache);
    crate::storage_cache_scope::forget_document(doc_id);
}

pub fn count_words(content: &str) -> usize {
    let plain_text = strip_html(content);
    plain_text
        .split_whitespace()
        .filter(|s| !s.is_empty())
        .count()
}

pub fn create_new_document(owner_id: &str) -> Document {
    let doc_id = generate_doc_id();
    Document {
        id: doc_id,
        title: "Untitled Document".to_string(),
        content: "<p><br></p>".to_string(),
        owner_id: owner_id.to_string(),
        storage_path: String::new(),
        created_at: Utc::now(),
        updated_at: Utc::now(),
        collaborators: Vec::new(),
        version: 1,
        track_changes: None,
        comments: None,
        footnotes: None,
        endnotes: None,
        styles: None,
        toc: None,
        track_changes_enabled: false,
        // A document created inside the app starts at the same default level
        // the Sheets enterprise policy uses. It is an explicit stored value,
        // not an implicit fallback for a package that arrived unclassified.
        classification: Some(serde_json::json!({
            "level": "internal",
            "label": "Internal",
            "exportAuthorized": true,
            "shareable": false
        })),
    }
}

/// Builds a document with the requested title and body (#2143). Kept free of
/// Drive so the shape of the created artifact is testable on its own.
pub fn create_document_with(
    owner_id: &str,
    title: Option<&str>,
    content: Option<&str>,
) -> Document {
    let mut doc = create_new_document(owner_id);
    if let Some(title) = title.map(str::trim).filter(|title| !title.is_empty()) {
        doc.title = title.to_string();
    }
    if let Some(content) = content {
        doc.content = content.to_string();
    }
    doc.updated_at = Utc::now();
    doc
}

pub use crate::html_entities::decode_html_entities;

pub fn strip_html(html: &str) -> String {
    let mut result = String::new();
    let mut in_tag = false;

    for ch in html.chars() {
        match ch {
            '<' => in_tag = true,
            '>' => in_tag = false,
            _ if !in_tag => result.push(ch),
            _ => {}
        }
    }

    result
        .replace("&nbsp;", " ")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&amp;", "&")
}

pub fn escape_html(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

pub fn paragraphs_to_html(paragraphs: &[String]) -> String {
    paragraphs
        .iter()
        .map(|p| format!("<p>{}</p>", escape_html(p)))
        .collect::<Vec<_>>()
        .join("")
}

/// Wraps already-escaped inline HTML in `<p>` blocks. Imported DOCX paragraphs
/// use this so an equation span keeps its place instead of being escaped.
pub fn paragraphs_inner_html_to_html(paragraphs: &[String]) -> String {
    paragraphs
        .iter()
        .filter(|paragraph| !paragraph.trim().is_empty())
        .map(|paragraph| format!("<p>{paragraph}</p>"))
        .collect::<Vec<_>>()
        .join("")
}

pub fn html_to_paragraphs(html: &str) -> Vec<String> {
    // An equation is a separate OMML element, not paragraph text: the patch
    // path rewrites text runs only, so both the span and its mark are removed
    // here. Math-only paragraphs disappear, keeping the paragraph index in step
    // with `docx_patch`, which only counts paragraphs that have `w:t` text.
    parse_html_with_math(html)
        .paragraphs
        .into_iter()
        .map(|paragraph| paragraph.text.replace(crate::math_omml::MATH_MARK, ""))
        .filter(|text| !text.trim().is_empty())
        .collect()
}

#[derive(Default, Clone)]
pub struct ParagraphData {
    pub text: String,
    pub style: String,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
}

/// Paragraphs plus the equations that were carved out of the HTML.
#[derive(Default, Clone)]
pub struct ParsedHtml {
    pub paragraphs: Vec<ParagraphData>,
    pub math: Vec<crate::math_omml::MathBlock>,
}

/// Parses editor HTML keeping equations as blocks. Each equation leaves a
/// [`crate::math_omml::MATH_MARK`] in its paragraph's text, so paragraph order
/// and the equation list stay aligned.
pub fn parse_html_with_math(html: &str) -> ParsedHtml {
    let (clean, math) = crate::math_omml::extract_equation_spans(html);
    ParsedHtml {
        paragraphs: parse_html_to_paragraphs(&clean),
        math,
    }
}

pub fn parse_html_to_paragraphs(html: &str) -> Vec<ParagraphData> {
    let mut paragraphs = Vec::new();
    let mut current = ParagraphData::default();
    let mut in_tag = false;
    let mut tag_name = String::new();
    let mut is_closing = false;
    let mut text_buffer = String::new();
    let mut skip_tag: Option<String> = None;
    let mut skip_depth: usize = 0;

    let mut bold_stack: i32 = 0;
    let mut italic_stack: i32 = 0;
    let mut underline_stack: i32 = 0;
    // Any formatted run inside the paragraph marks the whole paragraph, so a
    // closed `<b>` run is not lost when `</p>` arrives.
    let mut run_bold = false;
    let mut run_italic = false;
    let mut run_underline = false;

    for ch in html.chars() {
        match ch {
            '<' => {
                in_tag = true;
                tag_name.clear();
                is_closing = false;
            }
            '>' => {
                in_tag = false;
                let tag = tag_name.to_lowercase();
                let tag_trimmed = tag.split_whitespace().next().unwrap_or("");

                if let Some(active) = skip_tag.clone() {
                    if is_closing {
                        if tag_trimmed == active {
                            skip_depth = skip_depth.saturating_sub(1);
                            if skip_depth == 0 {
                                skip_tag = None;
                            }
                        }
                    } else if tag_trimmed == active {
                        skip_depth += 1;
                    }
                    tag_name.clear();
                    continue;
                }
                if !is_closing
                    && (tag_trimmed == "caption"
                        || (tag_trimmed == "div" && tag.contains("gb-docx-compat-note")))
                {
                    skip_tag = Some(tag_trimmed.to_string());
                    skip_depth = 1;
                    tag_name.clear();
                    continue;
                }

                if is_closing {
                    match tag_trimmed {
                        "p" | "div" | "h1" | "h2" | "h3" | "h4" | "h5" | "h6" | "li"
                        | "blockquote" | "pre" => {
                            if !text_buffer.is_empty() || !current.text.is_empty() {
                                current.text = format!(
                                    "{}{}",
                                    current.text,
                                    decode_html_entities(&text_buffer)
                                );
                                current.bold = current.bold || run_bold;
                                current.italic = current.italic || run_italic;
                                current.underline = current.underline || run_underline;
                                run_bold = false;
                                run_italic = false;
                                run_underline = false;
                                if !current.text.trim().is_empty() {
                                    paragraphs.push(current);
                                }
                                current = ParagraphData::default();
                                text_buffer.clear();
                            }
                        }
                        "b" | "strong" => bold_stack = bold_stack.saturating_sub(1),
                        "i" | "em" => italic_stack = italic_stack.saturating_sub(1),
                        "u" => underline_stack = underline_stack.saturating_sub(1),
                        _ => {}
                    }
                } else {
                    match tag_trimmed {
                        "br" => {
                            text_buffer.push('\n');
                        }
                        "p" | "div" => {
                            if !text_buffer.is_empty() {
                                current.text = format!(
                                    "{}{}",
                                    current.text,
                                    decode_html_entities(&text_buffer)
                                );
                                text_buffer.clear();
                            }
                            current.style = "p".to_string();
                            current.bold = bold_stack > 0;
                            current.italic = italic_stack > 0;
                            current.underline = underline_stack > 0;
                        }
                        "h1" => current.style = "h1".to_string(),
                        "h2" => current.style = "h2".to_string(),
                        "h3" => current.style = "h3".to_string(),
                        "li" => current.style = "li".to_string(),
                        "blockquote" => current.style = "blockquote".to_string(),
                        "pre" | "code" => current.style = "code".to_string(),
                        "b" | "strong" => {
                            bold_stack += 1;
                            run_bold = true;
                        }
                        "i" | "em" => {
                            italic_stack += 1;
                            run_italic = true;
                        }
                        "u" => {
                            underline_stack += 1;
                            run_underline = true;
                        }
                        _ => {}
                    }
                }
                tag_name.clear();
            }
            '/' if in_tag && tag_name.is_empty() => {
                is_closing = true;
            }
            _ if in_tag => {
                tag_name.push(ch);
            }
            _ if skip_tag.is_some() => {}
            _ => {
                text_buffer.push(ch);
            }
        }
    }

    if !text_buffer.is_empty() {
        current.text = format!("{}{}", current.text, decode_html_entities(&text_buffer));
    }
    current.bold = current.bold || run_bold;
    current.italic = current.italic || run_italic;
    current.underline = current.underline || run_underline;
    if !current.text.trim().is_empty() {
        paragraphs.push(current);
    }

    paragraphs
}

pub async fn load_docx_from_drive(
    state: &DocState,
    user_identifier: &str,
    file_path: &str,
) -> Result<Document, String> {
    let bytes = state
        .drive
        .get_object(&state.bucket_name, file_path)
        .await
        .map_err(|e| format!("Failed to load DOCX: {e}"))?;

    let doc = load_docx_from_bytes(&bytes, user_identifier, file_path).await?;
    // #2042 — a Drive-opened DOCX is persisted under the deck id so the first
    // save (and every save after a restart) patches the real package.
    if let Err(error) = crate::storage_docx_source::persist_original_docx(
        state,
        user_identifier,
        &doc.id,
        &bytes,
        &doc.content,
    )
    .await
    {
        log::warn!("docs: could not persist the opened DOCX: {error}");
        if let Err(marker_error) = crate::storage_docx_source::mark_docx_source_history(
            state,
            user_identifier,
            &doc.id,
            &doc.content,
        )
        .await
        {
            log::warn!("docs: could not persist the opened DOCX origin marker: {marker_error}");
        }
    }
    Ok(doc)
}

pub async fn load_docx_from_bytes(
    bytes: &[u8],
    user_identifier: &str,
    file_path: &str,
) -> Result<Document, String> {
    let raw_name = file_path.split('/').next_back().unwrap_or("Untitled");
    let file_name = raw_name
        .strip_suffix(".docx")
        .or_else(|| raw_name.strip_suffix(".doc"))
        .unwrap_or(raw_name);

    let doc_id = generate_doc_id();

    cache_document_bytes(&doc_id, bytes.to_vec()).await;

    let html_content = match crate::ooxml::load_docx_preserving(bytes) {
        Ok(ooxml_doc) => {
            if !ooxml_doc.html.is_empty() {
                ooxml_doc.html
            } else {
                let paragraphs: Vec<String> = ooxml_doc
                    .paragraphs
                    .iter()
                    .map(|p| p.html.clone())
                    .collect();
                paragraphs_inner_html_to_html(&paragraphs)
            }
        }
        Err(_) => convert_docx_to_html(bytes)?,
    };

    // #3718 — a DOCX that travelled with its own label keeps it. A package
    // with no custom properties stays unclassified; the export/preview gates
    // then refuse rather than inventing a level.
    let classification = botsecurity_core::artifact_classification::read_ooxml_classification(bytes)
        .ok()
        .and_then(|classification| serde_json::to_value(classification).ok());

    Ok(Document {
        id: doc_id,
        title: file_name.to_string(),
        content: html_content,
        owner_id: user_identifier.to_string(),
        storage_path: file_path.to_string(),
        created_at: Utc::now(),
        updated_at: Utc::now(),
        collaborators: Vec::new(),
        version: 1,
        track_changes: None,
        comments: None,
        footnotes: None,
        endnotes: None,
        styles: None,
        toc: None,
        track_changes_enabled: false,
        classification,
    })
}

#[cfg(test)]
#[path = "storage_core_tests.rs"]
mod tests;
