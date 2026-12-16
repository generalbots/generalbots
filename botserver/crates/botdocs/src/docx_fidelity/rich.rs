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
    let mut bold_stack: i32 = 0;
    let mut italic_stack: i32 = 0;
    let mut underline_stack: i32 = 0;

    let current_style = |bold: i32, italic: i32, underline: i32| CharStyle {
        bold: bold > 0,
        italic: italic > 0,
        underline: underline > 0,
    };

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
                            flush_buffer(
                                &mut text_buffer,
                                current_style(bold_stack, italic_stack, underline_stack),
                                &mut chars,
                            );
                            finish_paragraph(&mut chars, &mut paragraphs);
                        }
                        "b" | "strong" => {
                            flush_buffer(
                                &mut text_buffer,
                                current_style(bold_stack, italic_stack, underline_stack),
                                &mut chars,
                            );
                            bold_stack = bold_stack.saturating_sub(1);
                        }
                        "i" | "em" => {
                            flush_buffer(
                                &mut text_buffer,
                                current_style(bold_stack, italic_stack, underline_stack),
                                &mut chars,
                            );
                            italic_stack = italic_stack.saturating_sub(1);
                        }
                        "u" => {
                            flush_buffer(
                                &mut text_buffer,
                                current_style(bold_stack, italic_stack, underline_stack),
                                &mut chars,
                            );
                            underline_stack = underline_stack.saturating_sub(1);
                        }
                        _ => {}
                    }
                } else {
                    match tag_trimmed {
                        "br" => {
                            flush_buffer(
                                &mut text_buffer,
                                current_style(bold_stack, italic_stack, underline_stack),
                                &mut chars,
                            );
                            chars.push((
                                '\n',
                                current_style(bold_stack, italic_stack, underline_stack),
                            ));
                        }
                        "p" | "div" | "h1" | "h2" | "h3" | "h4" | "h5" | "h6" | "li"
                        | "blockquote" | "pre" => {
                            flush_buffer(
                                &mut text_buffer,
                                current_style(bold_stack, italic_stack, underline_stack),
                                &mut chars,
                            );
                            bold_stack = 0;
                            italic_stack = 0;
                            underline_stack = 0;
                        }
                        "b" | "strong" => {
                            flush_buffer(
                                &mut text_buffer,
                                current_style(bold_stack, italic_stack, underline_stack),
                                &mut chars,
                            );
                            bold_stack += 1;
                        }
                        "i" | "em" => {
                            flush_buffer(
                                &mut text_buffer,
                                current_style(bold_stack, italic_stack, underline_stack),
                                &mut chars,
                            );
                            italic_stack += 1;
                        }
                        "u" => {
                            flush_buffer(
                                &mut text_buffer,
                                current_style(bold_stack, italic_stack, underline_stack),
                                &mut chars,
                            );
                            underline_stack += 1;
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

    flush_buffer(
        &mut text_buffer,
        current_style(bold_stack, italic_stack, underline_stack),
        &mut chars,
    );
    finish_paragraph(&mut chars, &mut paragraphs);
    paragraphs
}
