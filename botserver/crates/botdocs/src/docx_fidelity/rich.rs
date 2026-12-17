//! Rich editor paragraph model for DOCX fidelity (#4248/#4256/#4257).
//!
//! The editor HTML carries inline emphasis (`<strong>`, `<em>`, `<u>`) and the
//! exact Unicode text, including runs of spaces and non-breaking spaces. The
//! plain `html_to_paragraphs` model intentionally flattens both. This parser
//! keeps a parallel rich model aligned with the same block filter so the DOCX
//! patcher can tell a formatting-only edit from a no-op without changing the
//! public plain-text model.

use crate::math_omml::{extract_equation_spans, MATH_MARK};
use crate::storage_core::decode_html_entities;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct CharStyle {
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RichRun {
    pub text: String,
    pub style: CharStyle,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RichParagraph {
    pub text: String,
    pub runs: Vec<RichRun>,
    /// One style entry per Unicode scalar of `text`, in order.
    pub styles: Vec<CharStyle>,
}

impl RichParagraph {
    /// Style of the scalar starting at `char_index`.
    pub fn style_at(&self, char_index: usize) -> CharStyle {
        self.styles.get(char_index).copied().unwrap_or_default()
    }
}

/// Decodes HTML entities while keeping `&nbsp;`/`&#160;` as U+00A0.
pub fn decode_rich_entities(text: &str) -> String {
    let protected = text.replace("&nbsp;", "\u{00A0}");
    decode_html_entities(&protected)
}

fn tag_attribute(tag: &str, attr: &str) -> Option<String> {
    let bytes = tag.as_bytes();
    let needle = attr.as_bytes();
    let mut index = 0usize;
    while index + needle.len() <= bytes.len() {
        if &bytes[index..index + needle.len()] == needle {
            let boundary = index == 0
                || bytes
                    .get(index - 1)
                    .map(|b| b.is_ascii_whitespace())
                    .unwrap_or(false);
            let mut cursor = index + needle.len();
            while cursor < bytes.len() && bytes[cursor].is_ascii_whitespace() {
                cursor += 1;
            }
            if boundary && bytes.get(cursor) == Some(&b'=') {
                cursor += 1;
                while cursor < bytes.len() && bytes[cursor].is_ascii_whitespace() {
                    cursor += 1;
                }
                let quote = *bytes.get(cursor)?;
                if quote == b'"' || quote == b'\'' {
                    let start = cursor + 1;
                    let end = bytes[start..]
                        .iter()
                        .position(|byte| *byte == quote)
                        .map(|offset| start + offset)?;
                    return Some(tag.get(start..end).map(str::to_string)?);
                }
            }
        }
        index += 1;
    }
    None
}

fn apply_inline_css(style: &mut CharStyle, tag: &str) {
    let Some(css) = tag_attribute(tag, "style") else {
        return;
    };
    for declaration in css.split(';') {
        let Some((property, value)) = declaration.split_once(':') else {
            continue;
        };
        let property = property.trim();
        let value = value.trim();
        match property {
            "font-weight" => {
                let numeric = value.parse::<u32>().ok();
                if value == "bold"
                    || value == "bolder"
                    || numeric.map(|weight| weight >= 600).unwrap_or(false)
                {
                    style.bold = true;
                } else if value == "normal"
                    || value == "lighter"
                    || numeric.map(|weight| weight < 600).unwrap_or(false)
                {
                    style.bold = false;
                }
            }
            "font-style" => {
                if value.starts_with("italic") || value.starts_with("oblique") {
                    style.italic = true;
                } else if value == "normal" {
                    style.italic = false;
                }
            }
            "text-decoration" | "text-decoration-line" => {
                if value.contains("underline") {
                    style.underline = true;
                } else if value.contains("none") {
                    style.underline = false;
                }
            }
            _ => {}
        }
    }
}

/// Parses the editor HTML into styled paragraphs with the same block filter as
/// [`crate::storage_core::html_to_paragraphs`].
pub fn parse_editor_paragraphs(html: &str) -> Vec<RichParagraph> {
    let (clean, _) = extract_equation_spans(html);
    let mut paragraphs = Vec::new();
    let mut chars: Vec<(char, CharStyle)> = Vec::new();
    let mut in_tag = false;
    let mut tag_name = String::new();
    let mut is_closing = false;
    let mut text_buffer = String::new();
    let mut skip_tag: Option<String> = None;
    let mut skip_depth = 0usize;
    let mut current = CharStyle::default();
    // Previous style for each open inline formatting element, so closing it
    // restores the style of its parent (nested marks and CSS spans).
    let mut open_styles: Vec<(String, CharStyle)> = Vec::new();

    fn flush_buffer(
        buffer: &mut String,
        style: CharStyle,
        chars: &mut Vec<(char, CharStyle)>,
    ) {
        if buffer.is_empty() {
            return;
        }
        let decoded = decode_rich_entities(buffer);
        buffer.clear();
        for ch in decoded.chars() {
            if ch != MATH_MARK {
                chars.push((ch, style));
            }
        }
    }

    fn finish_paragraph(chars: &mut Vec<(char, CharStyle)>, paragraphs: &mut Vec<RichParagraph>) {
        if chars.is_empty() {
            return;
        }
        let text: String = chars.iter().map(|(ch, _)| *ch).collect();
        if text.trim().is_empty() {
            chars.clear();
            return;
        }
        let styles: Vec<CharStyle> = chars.iter().map(|(_, style)| *style).collect();
        let mut runs: Vec<RichRun> = Vec::new();
        for (ch, style) in chars.iter() {
            if let Some(last) = runs.last_mut() {
                if last.style == *style {
                    last.text.push(*ch);
                    continue;
                }
            }
            runs.push(RichRun {
                text: ch.to_string(),
                style: *style,
            });
        }
        paragraphs.push(RichParagraph {
            text,
            runs,
            styles,
        });
        chars.clear();
    }

    fn restore_style(open_styles: &mut Vec<(String, CharStyle)>, key: &str, current: &mut CharStyle) {
        if let Some(position) = open_styles.iter().rposition(|(name, _)| name == key) {
            *current = open_styles[position].1;
            open_styles.truncate(position);
        }
    }

    for ch in clean.chars() {
        match ch {
            '<' => {
                in_tag = true;
                tag_name.clear();
                is_closing = false;
            }
            '>' => {
                in_tag = false;
                let tag = tag_name.to_lowercase();
                let tag_trimmed = tag
                    .split_whitespace()
                    .next()
                    .unwrap_or("")
                    .trim_end_matches('/');
                let self_closing = tag.trim_end().ends_with('/');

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
                            flush_buffer(&mut text_buffer, current, &mut chars);
                            finish_paragraph(&mut chars, &mut paragraphs);
                            current = CharStyle::default();
                            open_styles.clear();
                        }
                        "b" | "strong" | "i" | "em" | "u" | "span" => {
                            flush_buffer(&mut text_buffer, current, &mut chars);
                            restore_style(&mut open_styles, tag_trimmed, &mut current);
                        }
                        _ => {}
                    }
                } else {
                    match tag_trimmed {
                        "br" => {
                            flush_buffer(&mut text_buffer, current, &mut chars);
                            chars.push(('\n', current));
                        }
                        "p" | "div" | "h1" | "h2" | "h3" | "h4" | "h5" | "h6" | "li"
                        | "blockquote" | "pre" => {
                            flush_buffer(&mut text_buffer, current, &mut chars);
                            current = CharStyle::default();
                            open_styles.clear();
                            apply_inline_css(&mut current, &tag);
                        }
                        "b" | "strong" | "i" | "em" | "u" | "span" => {
                            flush_buffer(&mut text_buffer, current, &mut chars);
                            if !self_closing {
                                open_styles.push((tag_trimmed.to_string(), current));
                                match tag_trimmed {
                                    "b" | "strong" => current.bold = true,
                                    "i" | "em" => current.italic = true,
                                    "u" => current.underline = true,
                                    _ => {}
                                }
                                apply_inline_css(&mut current, &tag);
                            }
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

    flush_buffer(&mut text_buffer, current, &mut chars);
    finish_paragraph(&mut chars, &mut paragraphs);
    paragraphs
}
