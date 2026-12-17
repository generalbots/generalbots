use docx_rs::{Docx, Footer, Header, NumPages, PageNum, PageNumType, Paragraph, Run};

use crate::storage_core::strip_html;

/// Extract `.docs-header-zone` / `.docs-footer-zone` text from editor HTML and
/// return body HTML without those zones plus their plain text (#2155 DOC-08).
///
/// This single-zone model is only for generated packages. Imported DOCX
/// packages are patched in place (#4258), so their per-section header/footer
/// parts, inheritance and even/first variants stay intact.
pub fn extract_header_footer_zones(html: &str) -> (String, Option<String>, Option<String>) {
    use crate::math_omml_scan::next_tag;

    fn matching_div_end(fragment: &str, from: usize) -> Option<(usize, usize)> {
        let mut depth = 1usize;
        let mut pos = from;
        while let Some(tag) = next_tag(fragment, pos) {
            pos = tag.end;
            if !tag.local.eq_ignore_ascii_case("div") {
                continue;
            }
            if tag.closing {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    return Some((tag.start, tag.end));
                }
            } else if tag.opening {
                depth += 1;
            }
        }
        None
    }

    let mut out = String::with_capacity(html.len());
    let mut header: Option<String> = None;
    let mut footer: Option<String> = None;
    let mut rest = html;
    while let Some(start) = rest.find("<div") {
        out.push_str(&rest[..start]);
        let after = &rest[start..];
        let Some(end_tag) = after.find('>') else {
            out.push_str(after);
            return (out, header, footer);
        };
        let tag = &after[..=end_tag];
        let kind = if tag.contains("docs-header-zone") {
            Some("header")
        } else if tag.contains("docs-footer-zone") {
            Some("footer")
        } else {
            None
        };
        if let Some(kind) = kind {
            if let Some((close_start, close_end)) = matching_div_end(after, end_tag + 1) {
                let inner = &after[end_tag + 1..close_start];
                let text = strip_html(inner).trim().to_string();
                if !text.is_empty() {
                    match kind {
                        "header" => header = Some(text),
                        "footer" => footer = Some(text),
                        _ => {}
                    }
                }
                rest = &after[close_end..];
                continue;
            }
        }
        out.push_str(tag);
        rest = &after[end_tag + 1..];
    }
    out.push_str(rest);
    (out, header, footer)
}

pub fn build_hf_paragraph(text: &str) -> Paragraph {
    let mut para = Paragraph::new();
    let mut buf = String::new();
    let mut chars = text.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '{' {
            let token = if chars.peek() == Some(&'{') {
                chars.next();
                read_token(&mut chars, true)
            } else {
                read_token(&mut chars, false)
            };
            match token.as_deref() {
                Some("page") => {
                    flush_text(&mut para, &mut buf);
                    para = para.add_page_num(PageNum::new());
                    continue;
                }
                Some("pages") | Some("numpages") => {
                    flush_text(&mut para, &mut buf);
                    para = para.add_num_pages(NumPages::new());
                    continue;
                }
                Some(t) => {
                    buf.push('{');
                    if text.contains("{{") {
                        buf.push('{');
                        buf.push_str(t);
                        buf.push_str("}}");
                    } else {
                        buf.push_str(t);
                        buf.push('}');
                    }
                    continue;
                }
                None => buf.push('{'),
            }
        } else {
            buf.push(ch);
        }
    }
    if !buf.is_empty() || text.is_empty() {
        para = para.add_run(Run::new().add_text(if buf.is_empty() { " " } else { &buf }));
    }
    para
}

fn flush_text(para: &mut Paragraph, buf: &mut String) {
    if !buf.is_empty() {
        let text = std::mem::take(buf);
        *para = para.clone().add_run(Run::new().add_text(text));
    }
}

fn read_token(
    chars: &mut std::iter::Peekable<std::str::Chars<'_>>,
    double: bool,
) -> Option<String> {
    let mut name = String::new();
    while let Some(&c) = chars.peek() {
        if c == '}' {
            chars.next();
            if double && chars.peek() == Some(&'}') {
                chars.next();
            }
            return Some(name.trim().to_ascii_lowercase());
        }
        name.push(c);
        chars.next();
        if name.len() > 32 {
            return None;
        }
    }
    None
}

/// Reads `data-gb-page-start="N"` from a header/footer zone. The editor uses
/// it to print "Page 3" as the first page; DOCX gets the same start through
/// the section's `w:pgNumType`.
pub fn extract_page_start(html: &str) -> Option<u32> {
    let marker = "data-gb-page-start=\"";
    let start = html.find(marker)? + marker.len();
    let rest = &html[start..];
    let end = rest.find('"')?;
    rest[..end]
        .trim()
        .parse::<u32>()
        .ok()
        .filter(|value| *value > 1)
}

pub fn apply_docx_header_footer(
    docx: Docx,
    header: Option<String>,
    footer: Option<String>,
    page_start: Option<u32>,
) -> Docx {
    let mut out = docx;
    if let Some(text) = header {
        out = out.header(Header::new().add_paragraph(build_hf_paragraph(&text)));
    }
    if let Some(text) = footer {
        out = out.footer(Footer::new().add_paragraph(build_hf_paragraph(&text)));
    }
    if let Some(start) = page_start.filter(|value| *value > 1) {
        out = out.page_num_type(PageNumType::new().start(start));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::{extract_header_footer_zones, extract_page_start};

    #[test]
    fn header_footer_zone_extraction_handles_nested_markup_without_global_rewrite() {
        let html = concat!(
            "<p>Lead</p>",
            r#"<div class="docs-header-zone"><div class="inner"><span>Header <b>bold</b></span></div></div>"#,
            r#"<div class="body-card"><div>Body card</div></div>"#,
            r#"<div class="docs-footer-zone"><p>Footer <i>nested</i></p></div>"#,
            "<p>Tail</p>"
        );
        let (body, header, footer) = extract_header_footer_zones(html);
        assert_eq!(header.as_deref(), Some("Header bold"));
        assert_eq!(footer.as_deref(), Some("Footer nested"));
        assert!(body.contains("<p>Lead</p>"));
        assert!(
            body.contains(r#"<div class="body-card"><div>Body card</div></div>"#),
            "body HTML without those zones must keep nested body markup: {body}"
        );
        assert!(body.contains("<p>Tail</p>"));
        assert!(!body.contains("docs-header-zone"));
        assert!(!body.contains("docs-footer-zone"));
        assert!(!body.contains("Header bold"));
        assert!(!body.contains("Footer nested"));
    }

    #[test]
    fn page_start_is_read_from_the_footer_zone() {
        let html = r#"<div class="docs-footer-zone" data-gb-page-start="3">Page {page}</div>"#;
        assert_eq!(extract_page_start(html), Some(3));
    }

    #[test]
    fn page_start_ignores_missing_or_first_page_markers() {
        assert_eq!(extract_page_start("<p>Page {page}</p>"), None);
        assert_eq!(
            extract_page_start(r#"<div data-gb-page-start="1">Page {page}</div>"#),
            None
        );
    }
}
