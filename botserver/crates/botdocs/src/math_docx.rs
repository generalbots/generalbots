//! #3195 — write equation blocks back into a DOCX package.
//!
//! `docx-rs` has no math builder, so export writes a text placeholder run for
//! every equation (see [`split_math_text`] / [`placeholder`]) and this module
//! replaces that run with the OMML element afterwards, inside
//! `word/document.xml`. The rest of the package is copied byte for byte, and
//! the math namespace is declared on the document root when the builder did not
//! emit it.
//!
//! If a placeholder cannot be located (hand-edited HTML, an unexpected run
//! shape), the equation is appended as its own paragraph at the end of the body
//! instead of being dropped.

use std::io::{Cursor, Read, Write};

use zip::{write::SimpleFileOptions, ZipArchive, ZipWriter};

use docx_rs::Run;

use crate::math_omml::{MathBlock, MATH_MARK, MATH_NS};

pub const PLACEHOLDER_OPEN: &str = "[[GB-EQ-";
pub const PLACEHOLDER_CLOSE: &str = "]]";

/// Text stand-in written into a DOCX run for equation `index`.
pub fn placeholder(index: usize) -> String {
    format!("{PLACEHOLDER_OPEN}{index}{PLACEHOLDER_CLOSE}")
}

/// A piece of paragraph text: literal text or an equation mark.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MathTextPart<'a> {
    Text(&'a str),
    Math,
}

/// Splits paragraph text on [`MATH_MARK`] so export can emit one run per part.
pub fn split_math_text(text: &str) -> Vec<MathTextPart<'_>> {
    let mut parts = Vec::new();
    let mut rest = text;
    let width = MATH_MARK.len_utf8();
    while let Some(position) = rest.find(MATH_MARK) {
        parts.push(MathTextPart::Text(&rest[..position]));
        parts.push(MathTextPart::Math);
        rest = &rest[position + width..];
    }
    if !rest.is_empty() {
        parts.push(MathTextPart::Text(rest));
    }
    parts
}

/// One DOCX run per text segment; an equation becomes a placeholder run that
/// [`inject_math_into_docx`] rewrites as OMML.
pub fn runs_with_math(text: &str, next: &mut usize) -> Vec<Run> {
    let mut runs = Vec::new();
    for part in split_math_text(text) {
        match part {
            MathTextPart::Text(segment) => {
                if !segment.is_empty() {
                    runs.push(Run::new().add_text(segment));
                }
            }
            MathTextPart::Math => {
                runs.push(Run::new().add_text(placeholder(*next)));
                *next += 1;
            }
        }
    }
    runs
}

fn find_run_start(xml: &str, position: usize) -> Option<usize> {
    let before = &xml[..position];
    let plain = before.rfind("<w:r>");
    let attributed = before.rfind("<w:r ");
    match (plain, attributed) {
        (Some(plain), Some(attributed)) => Some(plain.max(attributed)),
        (Some(plain), None) => Some(plain),
        (None, Some(attributed)) => Some(attributed),
        (None, None) => None,
    }
}

/// Replaces each placeholder run with the equation's OMML. Returns the patched
/// XML and which blocks were placed in order.
fn replace_placeholder_runs(xml: &str, blocks: &[MathBlock]) -> (String, Vec<bool>) {
    let mut result = xml.to_string();
    let mut placed = vec![false; blocks.len()];
    for (index, block) in blocks.iter().enumerate() {
        let token = placeholder(index);
        let math_xml = block.to_docx_xml();
        let mut search = 0usize;
        while let Some(relative) = result[search..].find(&token) {
            let position = search + relative;
            let Some(run_start) = find_run_start(&result, position) else {
                break;
            };
            let Some(run_end) = result[position..]
                .find("</w:r>")
                .map(|offset| position + offset + "</w:r>".len())
            else {
                break;
            };
            result.replace_range(run_start..run_end, &math_xml);
            placed[index] = true;
            search = run_start + math_xml.len();
        }
    }
    (result, placed)
}

/// Appends any unplaced equation as its own body paragraph, so a math block is
/// never lost even when the placeholder run could not be found.
fn append_unplaced(xml: &mut String, blocks: &[MathBlock], placed: &[bool]) {
    let mut extra = String::new();
    for (index, block) in blocks.iter().enumerate() {
        if placed.get(index).copied().unwrap_or(false) {
            continue;
        }
        extra.push_str(&format!("<w:p>{}</w:p>", block.to_docx_xml()));
    }
    if extra.is_empty() {
        return;
    }
    if let Some(position) = xml.rfind("</w:body>") {
        xml.insert_str(position, &extra);
    }
}

/// Declares the Office math namespace on the document root when missing, so
/// Word resolves `m:oMath` written by the builder.
fn ensure_math_namespace(xml: &str) -> String {
    let declaration = format!(r#"xmlns:m="{MATH_NS}""#);
    if xml.contains(&declaration) {
        return xml.to_string();
    }
    let Some(root) = xml.find("<w:document") else {
        return xml.to_string();
    };
    let Some(relative_end) = xml[root..].find('>') else {
        return xml.to_string();
    };
    let split = root + relative_end;
    let mut patched = String::with_capacity(xml.len() + declaration.len() + 1);
    patched.push_str(&xml[..split]);
    patched.push(' ');
    patched.push_str(&declaration);
    patched.push_str(&xml[split..]);
    patched
}

/// Removes any placeholder whose block never materialised, so builder markers
/// can never leak into the document as visible text.
fn remove_unplaced_tokens(xml: &mut String) {
    while let Some(start) = xml.find(PLACEHOLDER_OPEN) {
        let Some(relative_end) = xml[start..].find(PLACEHOLDER_CLOSE) else {
            break;
        };
        let end = start + relative_end + PLACEHOLDER_CLOSE.len();
        xml.replace_range(start..end, "");
    }
}

/// Injects every block into `word/document.xml` content.
pub fn inject_math_markup(document_xml: &str, blocks: &[MathBlock]) -> String {
    if blocks.is_empty() {
        return document_xml.to_string();
    }
    let (mut patched, placed) = replace_placeholder_runs(document_xml, blocks);
    append_unplaced(&mut patched, blocks, &placed);
    remove_unplaced_tokens(&mut patched);
    ensure_math_namespace(&patched)
}

/// Rewrites `word/document.xml` of a built package with the equation markup.
pub fn inject_math_into_docx(bytes: &[u8], blocks: &[MathBlock]) -> Result<Vec<u8>, String> {
    if blocks.is_empty() {
        return Ok(bytes.to_vec());
    }
    let mut archive =
        ZipArchive::new(Cursor::new(bytes)).map_err(|e| format!("Failed to open DOCX: {e}"))?;
    let mut output = Cursor::new(Vec::new());
    {
        let mut writer = ZipWriter::new(&mut output);
        let options =
            SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
        for index in 0..archive.len() {
            let mut entry = archive
                .by_index(index)
                .map_err(|e| format!("Failed to read DOCX entry: {e}"))?;
            let name = entry
                .name()
                .map(|name| name.to_string())
                .unwrap_or_default();
            if name.is_empty() {
                continue;
            }
            let mut content = Vec::new();
            entry
                .read_to_end(&mut content)
                .map_err(|e| format!("Failed to read {name}: {e}"))?;
            writer
                .start_file(&name, options)
                .map_err(|e| format!("Failed to write {name}: {e}"))?;
            if name == "word/document.xml" {
                let xml = String::from_utf8(content)
                    .map_err(|e| format!("word/document.xml is not UTF-8: {e}"))?;
                let math_xml = inject_math_markup(&xml, blocks);
                writer
                    .write_all(math_xml.as_bytes())
                    .map_err(|e| format!("Failed to write word/document.xml: {e}"))?;
            } else {
                writer
                    .write_all(&content)
                    .map_err(|e| format!("Failed to write {name}: {e}"))?;
            }
        }
        writer
            .finish()
            .map_err(|e| format!("Failed to finish DOCX: {e}"))?;
    }
    Ok(output.into_inner())
}

/// Extracts `word/document.xml` from a package (tests and callers that need the
/// raw part without a full document model).
pub fn document_xml_of(bytes: &[u8]) -> Result<String, String> {
    let mut archive =
        ZipArchive::new(Cursor::new(bytes)).map_err(|e| format!("Failed to open DOCX: {e}"))?;
    for index in 0..archive.len() {
        let mut entry = archive
            .by_index(index)
            .map_err(|e| format!("Failed to read DOCX entry: {e}"))?;
        if entry.name().map(|name| name == "word/document.xml").unwrap_or(false) {
            let mut content = String::new();
            entry
                .read_to_string(&mut content)
                .map_err(|e| format!("Failed to read word/document.xml: {e}"))?;
            return Ok(content);
        }
    }
    Err("word/document.xml not found".to_string())
}

#[cfg(test)]
#[path = "math_docx_tests.rs"]
mod tests;
