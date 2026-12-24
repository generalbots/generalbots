//! `w:rPr` property mutation and run XML rebuilding for DOCX fidelity
//! patches (#4682 / D04). Only the requested bold/italic/underline property
//! changes; sibling properties and their schema order are preserved.

use super::helpers::{escape_xml, needs_preserve};
use crate::docx_fidelity::fields::validate_rpr_toggles;
use crate::docx_fidelity::rich::CharStyle;
use crate::docx_fidelity::source::SourceRun;
use crate::math_omml_scan::next_tag;

pub(super) fn rebuild_run_xml(run: &SourceRun, out: &[(char, CharStyle)]) -> Option<String> {
    build_runs_xml(
        &run.open_tag,
        run.rpr.as_deref(),
        run.style,
        out,
    )
}

pub(super) fn build_runs_xml(
    open_tag: &str,
    original_rpr: Option<&str>,
    source_style: CharStyle,
    out: &[(char, CharStyle)],
) -> Option<String> {
    let mut groups: Vec<(String, CharStyle)> = Vec::new();
    for (ch, style) in out {
        if let Some(last) = groups.last_mut() {
            if last.1 == *style {
                last.0.push(*ch);
                continue;
            }
        }
        groups.push((ch.to_string(), *style));
    }
    let mut xml = String::new();
    for (text, style) in groups {
        if text.is_empty() {
            continue;
        }
        let rpr = modified_rpr(original_rpr, source_style, style).ok()?;
        xml.push_str(open_tag);
        xml.push_str(&rpr);
        if needs_preserve(&text) {
            xml.push_str("<w:t xml:space=\"preserve\">");
        } else {
            xml.push_str("<w:t>");
        }
        xml.push_str(&escape_xml(&text));
        xml.push_str("</w:t></w:r>");
    }
    Some(xml)
}

fn modified_rpr(
    original_rpr: Option<&str>,
    source: CharStyle,
    target: CharStyle,
) -> Result<String, ()> {
    let original = original_rpr.unwrap_or("");
    if !original.is_empty() {
        validate_rpr_toggles(original).map_err(|_| ())?;
    }
    if source == target {
        return Ok(original.to_string());
    }
    let mut rpr = original.to_string();
    let mut additions: Vec<(&'static str, &'static str)> = Vec::new();
    if source.bold != target.bold {
        rpr = remove_local_tag(&rpr, "w:b");
        if target.bold {
            additions.push(("w:b", "<w:b/>"));
        } else {
            // Always write an explicit off: removing an inherited property
            // would leave the shared style's bold in effect after reopening.
            additions.push(("w:b", "<w:b w:val=\"0\"/>"));
        }
    }
    if source.italic != target.italic {
        rpr = remove_local_tag(&rpr, "w:i");
        if target.italic {
            additions.push(("w:i", "<w:i/>"));
        } else {
            // Explicit off overrides italic inherited from a paragraph/character style.
            additions.push(("w:i", "<w:i w:val=\"0\"/>"));
        }
    }
    if source.underline != target.underline {
        rpr = remove_local_tag(&rpr, "w:u");
        if target.underline {
            additions.push(("w:u", "<w:u w:val=\"single\"/>"));
        } else {
            // `<w:u w:val="none"/>` is the schema-correct explicit off.
            additions.push(("w:u", "<w:u w:val=\"none\"/>"));
        }
    }
    if additions.is_empty() {
        return Ok(rpr);
    }
    if rpr.is_empty() {
        rpr = "<w:rPr></w:rPr>".to_string();
    }
    for (name, addition) in additions {
        rpr = insert_rpr_property(&rpr, name, addition);
    }
    Ok(rpr)
}

fn rpr_name(body: &str) -> &str {
    let content = body.strip_prefix('/').unwrap_or(body);
    content
        .split(|ch: char| ch.is_whitespace() || ch == '/')
        .find(|part| !part.is_empty())
        .unwrap_or("")
}

/// Schema order of the `CT_RPr` children Word accepts without repair.
fn rpr_rank(name: &str) -> u8 {
    match name {
        "w:rStyle" => 1,
        "w:rFonts" => 2,
        "w:b" => 3,
        "w:bCs" => 4,
        "w:i" => 5,
        "w:iCs" => 6,
        "w:caps" => 7,
        "w:smallCaps" => 8,
        "w:strike" => 9,
        "w:dstrike" => 10,
        "w:outline" => 11,
        "w:shadow" => 12,
        "w:emboss" => 13,
        "w:imprint" => 14,
        "w:noProof" => 15,
        "w:snapToGrid" => 16,
        "w:vanish" => 17,
        "w:webHidden" => 18,
        "w:color" => 19,
        "w:spacing" => 20,
        "w:w" => 21,
        "w:kern" => 22,
        "w:position" => 23,
        "w:sz" => 24,
        "w:szCs" => 25,
        "w:highlight" => 26,
        "w:u" => 27,
        "w:effect" => 28,
        "w:bdr" => 29,
        "w:shd" => 30,
        "w:fitText" => 31,
        "w:vertAlign" => 32,
        "w:rtl" => 33,
        "w:cs" => 34,
        "w:em" => 35,
        "w:lang" => 36,
        "w:eastAsianLayout" => 37,
        "w:specVanish" => 38,
        "w:oMath" => 39,
        _ => 100,
    }
}

/// Inserts one `w:rPr` child at its schema position, preserving every other
/// run property (`rFonts`, `sz`, `lang`, …) and their original order.
fn insert_rpr_property(rpr: &str, name: &str, addition: &str) -> String {
    let Some(close_at) = rpr.rfind("</w:rPr>") else {
        return format!("<w:rPr>{addition}</w:rPr>");
    };
    let target_rank = rpr_rank(name);
    let mut insert_at = close_at;
    let mut pos = 0usize;
    let mut seen_outer = false;
    let mut depth = 0usize;
    while let Some(tag) = next_tag(rpr, pos) {
        if tag.start >= close_at {
            break;
        }
        pos = tag.end;
        let qualified = rpr_name(tag.body);
        if !seen_outer {
            if qualified == "w:rPr" && !tag.closing {
                seen_outer = true;
            }
            continue;
        }
        if tag.closing {
            depth = depth.saturating_sub(1);
            continue;
        }
        if depth == 0 {
            if rpr_rank(qualified) > target_rank {
                insert_at = tag.start;
                break;
            }
        }
        if !tag.self_closing {
            depth += 1;
        }
    }
    format!("{}{}{}", &rpr[..insert_at], addition, &rpr[insert_at..])
}

fn remove_local_tag(xml: &str, name: &str) -> String {
    let mut out = String::with_capacity(xml.len());
    let mut pos = 0usize;
    while let Some(tag) = next_tag(xml, pos) {
        out.push_str(&xml[pos..tag.start]);
        let qualified = tag
            .body
            .strip_prefix('/')
            .unwrap_or(tag.body)
            .split(|ch: char| ch.is_whitespace() || ch == '/' || ch == '>')
            .find(|part| !part.is_empty())
            .unwrap_or("");
        if qualified == name {
            if !tag.self_closing && !tag.closing {
                if let Some(close) = find_close(xml, tag.end, name) {
                    pos = close;
                    continue;
                }
            }
            pos = tag.end;
            continue;
        }
        out.push_str(&xml[tag.start..tag.end]);
        pos = tag.end;
    }
    out.push_str(&xml[pos..]);
    out
}

fn find_close(xml: &str, from: usize, name: &str) -> Option<usize> {
    let mut pos = from;
    while let Some(tag) = next_tag(xml, pos) {
        pos = tag.end;
        let qualified = tag
            .body
            .strip_prefix('/')
            .unwrap_or(tag.body)
            .split(|ch: char| ch.is_whitespace() || ch == '/' || ch == '>')
            .find(|part| !part.is_empty())
            .unwrap_or("");
        if qualified == name && tag.closing {
            return Some(tag.end);
        }
    }
    None
}
