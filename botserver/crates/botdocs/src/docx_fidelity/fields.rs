//! Field snapshots (#4257): opaque instructions, cached results, switches, locks and nesting.
//! Instructions such as REF, PAGEREF and IF stay opaque and are never executed.

use crate::docx_fidelity::anchors::StoryLocation;
use crate::docx_fidelity::rich::CharStyle;
use crate::math_omml_scan::{next_tag, tag_attr, Tag};
use crate::storage_core::decode_html_entities;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FieldKind {
    Complex,
    Simple,
}

/// The preservation identity of a field: instruction text and whitespace,
/// split instruction runs, switches, result text, locks and nesting.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FieldStructure {
    pub kind: FieldKind,
    pub part: String,
    pub paragraph: Option<usize>,
    pub field_type: String,
    pub instruction: String,
    pub instruction_runs: Vec<String>,
    pub result_text: String,
    pub switches: Vec<String>,
    pub locked: bool,
    pub dirty: bool,
    pub has_separate: bool,
    pub nesting_depth: usize,
}

/// A field snapshot with its begin/separate/end locations.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FieldSnapshot {
    pub structure: FieldStructure,
    pub begin: StoryLocation,
    pub separate: Option<StoryLocation>,
    pub end: StoryLocation,
}

struct FieldBuilder {
    kind: FieldKind,
    part: String,
    paragraph: Option<usize>,
    nesting_depth: usize,
    instruction: String,
    instruction_runs: Vec<String>,
    result_text: String,
    locked: bool,
    dirty: bool,
    has_separate: bool,
    begin: StoryLocation,
    separate: Option<StoryLocation>,
}

impl FieldBuilder {
    fn finish(self, end: StoryLocation) -> FieldSnapshot {
        let switches = field_switches(&self.instruction);
        let field_type = self
            .instruction
            .split_whitespace()
            .next()
            .map(str::to_ascii_uppercase)
            .unwrap_or_default();
        FieldSnapshot {
            structure: FieldStructure {
                kind: self.kind,
                part: self.part,
                paragraph: self.paragraph,
                field_type,
                instruction: self.instruction,
                instruction_runs: self.instruction_runs,
                result_text: self.result_text,
                switches,
                locked: self.locked,
                dirty: self.dirty,
                has_separate: self.has_separate,
                nesting_depth: self.nesting_depth,
            },
            begin: self.begin,
            separate: self.separate,
            end,
        }
    }
}
fn qualified(body: &str) -> &str {
    let content = body.strip_prefix('/').unwrap_or(body);
    content
        .split(|ch: char| ch.is_whitespace() || ch == '/')
        .find(|part| !part.is_empty())
        .unwrap_or("")
}

/// Explicit state of one OOXML toggle property such as `<w:b>`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ToggleState {
    /// The property element is absent; the value is inherited from styles.
    #[default]
    Missing,
    /// The property is explicitly enabled (`<w:b/>`, `<w:b w:val="1"/>`).
    On,
    /// The property is explicitly disabled (`<w:b w:val="0"/>`).
    Off,
}

impl ToggleState {
    /// Parses one toggle element body, distinguishing off from a missing element.
    pub fn from_tag_body(tag_body: &str) -> Self {
        match tag_attr(tag_body, "w:val") {
            Some(value) => {
                if matches!(
                    value.trim().to_ascii_lowercase().as_str(),
                    "0" | "false" | "off" | "none"
                ) {
                    ToggleState::Off
                } else {
                    ToggleState::On
                }
            }
            None => ToggleState::On,
        }
    }

    /// Applies an explicit toggle over an inherited value.
    pub fn apply(self, inherited: bool) -> bool {
        match self {
            ToggleState::Missing => inherited,
            ToggleState::On => true,
            ToggleState::Off => false,
        }
    }
}

/// Returns the direct child toggle state of one `rPr` property, refusing
/// duplicate/conflicting property elements and unknown revision markup.
pub(crate) fn rpr_toggle_state(rpr: &str, property: &str) -> Result<ToggleState, String> {
    let local_property = property
        .rsplit_once(':')
        .map(|(_, local)| local)
        .unwrap_or(property);
    let mut state = ToggleState::Missing;
    let mut seen = false;
    let mut depth = 0usize;
    let mut pos = 0usize;
    while let Some(tag) = next_tag(rpr, pos) {
        pos = tag.end;
        if tag.closing {
            depth = depth.saturating_sub(1);
            continue;
        }
        if depth == 1 && tag.local == local_property {
            let next = ToggleState::from_tag_body(tag.body);
            if seen {
                return Err(format!("duplicate {property} property in rPr"));
            }
            seen = true;
            state = next;
        }
        if !tag.self_closing {
            depth += 1;
        }
    }
    Ok(state)
}

/// Rejects revision-history markup that a simple formatting toggle must not
/// silently rewrite (`w:rPrChange`, `w:pPrChange`, ...).
pub(crate) fn rpr_has_unsupported_revision(rpr: &str) -> bool {
    let mut pos = 0usize;
    while let Some(tag) = next_tag(rpr, pos) {
        pos = tag.end;
        if !tag.closing
            && (tag.local == "rPrChange"
                || tag.local == "pPrChange"
                || tag.local.ends_with("PrChange")
                || matches!(tag.local, "ins" | "del" | "moveFrom" | "moveTo"))
        {
            return true;
        }
    }
    false
}

/// Validates direct run properties before a formatting toggle touches them.
pub(crate) fn validate_rpr_toggles(rpr: &str) -> Result<(), String> {
    if rpr_has_unsupported_revision(rpr) {
        return Err("unsupported revision markup in rPr".to_string());
    }
    for property in ["w:b", "w:i", "w:u"] {
        rpr_toggle_state(rpr, property)?;
    }
    Ok(())
}

pub(crate) fn toggle_on(tag_body: &str) -> bool {
    ToggleState::from_tag_body(tag_body) != ToggleState::Off
}

pub(crate) fn parse_rpr_properties(rpr: &str) -> (CharStyle, bool) {
    let mut style = CharStyle::default();
    let mut hidden = false;
    let mut pos = 0usize;
    while let Some(tag) = next_tag(rpr, pos) {
        pos = tag.end;
        if tag.closing {
            continue;
        }
        let name = qualified(tag.body);
        if name == "w:rPr" {
            continue;
        }
        match name {
            "w:b" => style.bold = toggle_on(tag.body),
            "w:i" => style.italic = toggle_on(tag.body),
            "w:u" => style.underline = toggle_on(tag.body),
            "w:vanish" | "w:webHidden" | "w:specVanish" => hidden |= toggle_on(tag.body),
            _ => {}
        }
    }
    (style, hidden)
}

/// Complex field nesting depth at the start of `xml[..until]`, including fields
/// whose `begin` lives in an earlier paragraph (TOC fields).
pub(crate) fn complex_field_depth_before(xml: &str, until: usize) -> usize {
    let mut depth = 0usize;
    let mut pos = 0usize;
    while let Some(tag) = next_tag(xml, pos) {
        if tag.start >= until {
            break;
        }
        pos = tag.end;
        if qualified(tag.body) == "w:fldChar" && !tag.closing {
            match tag_attr(tag.body, "w:fldCharType").unwrap_or("") {
                "begin" => depth += 1,
                "end" => depth = depth.saturating_sub(1),
                _ => {}
            }
        }
    }
    depth
}
pub(crate) fn local_name(body: &str) -> &str {
    let name = qualified(body);
    name.rsplit_once(':').map(|(_, local)| local).unwrap_or(name)
}

pub(crate) fn attr(tag_xml: &str, name: &str) -> Option<String> {
    let body = tag_xml
        .trim_start_matches('<')
        .trim_end_matches('>')
        .trim_end_matches('/');
    tag_attr(body, name).map(str::to_string)
}
fn attr_truthy(tag_xml: &str, name: &str) -> bool {
    match attr(tag_xml, name) {
        Some(value) => !matches!(
            value.trim().to_ascii_lowercase().as_str(),
            "0" | "false" | "off" | "none"
        ),
        None => false,
    }
}

pub(crate) fn matching_close<'a>(xml: &'a str, from: usize, wanted: &str) -> Option<Tag<'a>> {
    let mut depth = 1usize;
    let mut pos = from;
    while let Some(tag) = next_tag(xml, pos) {
        pos = tag.end;
        if qualified(tag.body) != wanted {
            continue;
        }
        if tag.closing {
            depth = depth.saturating_sub(1);
            if depth == 0 {
                return Some(tag);
            }
        } else if tag.opening {
            depth += 1;
        }
    }
    None
}

fn display_offset_until(xml: &str, from: usize, until: usize) -> usize {
    let mut offset = 0usize;
    let mut pos = from;
    while let Some(tag) = next_tag(xml, pos) {
        if tag.start >= until {
            break;
        }
        pos = tag.end;
        let name = qualified(tag.body);
        if name == "w:t" && !tag.closing && !tag.self_closing {
            if let Some(close) = matching_close(xml, tag.end, "w:t") {
                if close.start >= until {
                    break;
                }
                offset += decode_html_entities(&xml[tag.end..close.start]).len();
                pos = close.end;
            }
        } else if (name == "w:br" || name == "w:tab") && !tag.closing {
            offset += if name == "w:br" { 1 } else { 8 };
        }
    }
    offset
}

fn location(
    xml: &str,
    spans: &[crate::docx_patch::ParagraphSpan],
    part: &str,
    byte_offset: usize,
) -> StoryLocation {
    let paragraph = spans
        .iter()
        .rposition(|span| span.start <= byte_offset && byte_offset < span.end);
    let depth = paragraph
        .and_then(|index| spans.get(index).map(|span| span.depth))
        .unwrap_or(0);
    let offset = paragraph
        .and_then(|index| spans.get(index).map(|span| (index, span.start)))
        .map(|(_, start)| display_offset_until(xml, start, byte_offset))
        .unwrap_or(0);
    StoryLocation {
        part: part.to_string(),
        paragraph,
        depth,
        offset,
        byte_offset,
    }
}

fn field_switches(instruction: &str) -> Vec<String> {
    let tokens: Vec<&str> = instruction.split_whitespace().collect();
    let mut switches = Vec::new();
    let mut index = 0usize;
    while index < tokens.len() {
        let token = tokens[index];
        if let Some(rest) = token.strip_prefix('\\') {
            if rest == "*" {
                if let Some(next) = tokens.get(index + 1) {
                    switches.push(format!("{token} {next}"));
                    index += 2;
                    continue;
                }
            }
            switches.push(token.to_string());
        }
        index += 1;
    }
    switches
}

fn collect_result_text(fragment: &str) -> String {
    let mut out = String::new();
    let mut pos = 0usize;
    while let Some(tag) = next_tag(fragment, pos) {
        pos = tag.end;
        if qualified(tag.body) != "w:t" || tag.closing || tag.self_closing {
            continue;
        }
        let Some(close) = matching_close(fragment, tag.end, "w:t") else {
            continue;
        };
        out.push_str(&decode_html_entities(&fragment[tag.end..close.start]));
        pos = close.end;
    }
    out
}

fn append_result_to_open_fields(stack: &mut [FieldBuilder], text: &str) {
    for field in stack.iter_mut().rev() {
        if !field.has_separate {
            break;
        }
        field.result_text.push_str(text);
    }
}

/// Parses every complex field (`fldChar` begin/separate/end) and simple field
/// (`fldSimple`) of one story part. The instructions stay opaque text.
pub fn snapshot_fields(xml: &str, part: &str) -> Result<Vec<FieldSnapshot>, String> {
    let spans = crate::docx_patch::scan_paragraphs(xml);
    let mut snapshots: Vec<FieldSnapshot> = Vec::new();
    let mut stack: Vec<FieldBuilder> = Vec::new();
    let mut pos = 0usize;

    while let Some(tag) = next_tag(xml, pos) {
        pos = tag.end;
        let name = qualified(tag.body);
        if name == "w:fldSimple" {
            if tag.closing {
                continue;
            }
            let tag_xml = xml[tag.start..tag.end].to_string();
            let close = if tag.self_closing {
                None
            } else {
                Some(
                    matching_close(xml, tag.end, "w:fldSimple")
                        .ok_or_else(|| "unclosed simple field".to_string())?,
                )
            };
            let inner_end = close.as_ref().map(|item| item.start).unwrap_or(tag.end);
            let instruction = attr(&tag_xml, "w:instr")
                .map(|value| decode_html_entities(&value))
                .unwrap_or_default();
            let result_text = collect_result_text(&xml[tag.end..inner_end]);
            let begin = location(xml, &spans, part, tag.start);
            let end_at = close.as_ref().map(|item| item.end).unwrap_or(tag.end);
            let end = location(xml, &spans, part, end_at);
            let field_type = instruction
                .split_whitespace()
                .next()
                .map(str::to_ascii_uppercase)
                .unwrap_or_default();
            let structure = FieldStructure {
                kind: FieldKind::Simple,
                part: part.to_string(),
                paragraph: begin.paragraph,
                field_type,
                instruction: instruction.clone(),
                instruction_runs: vec![instruction.clone()],
                result_text: result_text.clone(),
                switches: field_switches(&instruction),
                locked: attr_truthy(&tag_xml, "w:fldLock"),
                dirty: attr_truthy(&tag_xml, "w:dirty"),
                has_separate: true,
                nesting_depth: stack.len(),
            };
            append_result_to_open_fields(&mut stack, &result_text);
            snapshots.push(FieldSnapshot {
                structure,
                begin,
                separate: None,
                end,
            });
            pos = close.as_ref().map(|item| item.end).unwrap_or(tag.end);
            continue;
        }
        if name == "w:fldChar" && !tag.closing {
            let tag_xml = &xml[tag.start..tag.end];
            match tag_attr(tag.body, "w:fldCharType").unwrap_or("") {
                "begin" => {
                    let nesting_depth = stack.len();
                    let begin = location(xml, &spans, part, tag.start);
                    stack.push(FieldBuilder {
                        kind: FieldKind::Complex,
                        part: part.to_string(),
                        paragraph: begin.paragraph,
                        nesting_depth,
                        instruction: String::new(),
                        instruction_runs: Vec::new(),
                        result_text: String::new(),
                        locked: attr_truthy(tag_xml, "w:fldLock"),
                        dirty: attr_truthy(tag_xml, "w:dirty"),
                        has_separate: false,
                        begin,
                        separate: None,
                    });
                }
                "separate" => {
                    let field = stack
                        .last_mut()
                        .ok_or_else(|| "field separator without a matching begin".to_string())?;
                    if field.has_separate {
                        return Err("duplicate field separator in one field".to_string());
                    }
                    field.has_separate = true;
                    field.separate = Some(location(xml, &spans, part, tag.start));
                }
                "end" => {
                    let field = stack
                        .pop()
                        .ok_or_else(|| "field end without a matching begin".to_string())?;
                    snapshots.push(field.finish(location(xml, &spans, part, tag.start)));
                }
                other => return Err(format!("unsupported field character type '{other}'")),
            }
            continue;
        }
        if (name == "w:instrText" || name == "w:delInstrText")
            && !tag.closing
            && !tag.self_closing
        {
            let field = stack
                .last_mut()
                .ok_or_else(|| "field instruction outside a complex field".to_string())?;
            if field.has_separate {
                return Err("field instruction appears after its separator".to_string());
            }
            let close = matching_close(xml, tag.end, name)
                .ok_or_else(|| "unclosed field instruction".to_string())?;
            let text = decode_html_entities(&xml[tag.end..close.start]);
            field.instruction.push_str(&text);
            field.instruction_runs.push(text);
            pos = close.end;
            continue;
        }
        if name == "w:t" && !tag.closing && !tag.self_closing {
            if let Some(top) = stack.last() {
                if !top.has_separate {
                    return Err("field result text appears before the separator".to_string());
                }
            }
            let Some(relative) = xml[tag.end..].find("</w:t>") else {
                continue;
            };
            let close = tag.end + relative;
            let text = decode_html_entities(&xml[tag.end..close]);
            append_result_to_open_fields(&mut stack, &text);
            pos = close + "</w:t>".len();
            continue;
        }
    }
    if let Some(field) = stack.pop() {
        return Err(format!(
            "unclosed complex field {} (depth {})",
            field.nesting_depth,
            stack.len() + 1
        ));
    }
    snapshots.sort_by_key(|snapshot| snapshot.begin.byte_offset);
    Ok(snapshots)
}

/// Structural field identities only, split from locations so a preceding text
/// insertion cannot look like a field command change.
pub fn field_structures_in_part(xml: &str, part: &str) -> Result<Vec<FieldStructure>, String> {
    snapshot_fields(xml, part).map(|fields| {
        fields
            .into_iter()
            .map(|field| field.structure)
            .collect()
    })
}

pub fn validate_field_structure(xml: &str, part: &str) -> Result<(), String> {
    snapshot_fields(xml, part).map(|_| ())
}
