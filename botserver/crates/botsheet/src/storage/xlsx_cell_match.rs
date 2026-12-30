//! Namespace-aware comparison of a source cell with the model's desired value
//! (#4249). Split from `xlsx_cell_patch` to keep that module focused.

use super::xlsx_cell_build::Desired;
use super::xlsx_cell_scan::ScannedFormula;
use super::xlsx_shared_strings::SharedStrings;
use super::xlsx_xml::{is_spreadsheet_ns, plain_attr, xml_escape, xml_unescape, XmlScanner};

pub(crate) struct SourceParts {
    pub(crate) type_attr: Option<String>,
    pub(crate) value: Option<String>,
    pub(crate) is_body: Option<String>,
    pub(crate) has_formula: bool,
}

pub(crate) fn source_parts(raw: &str) -> Result<SourceParts, String> {
    let mut scanner = XmlScanner::new(raw);
    let mut parts = SourceParts {
        type_attr: None,
        value: None,
        is_body: None,
        has_formula: false,
    };
    let mut seen_cell = false;
    let mut pending_v: Option<usize> = None;
    let mut pending_is: Option<usize> = None;
    loop {
        let tag = match scanner.next_tag() {
            Ok(Some(tag)) => tag,
            Ok(None) => break,
            Err(reason) => return Err(reason),
        };
        if !seen_cell {
            if !tag.closing {
                seen_cell = true;
                parts.type_attr = tag
                    .attrs
                    .iter()
                    .find(|attr| attr.ns.is_none() && attr.local == "t")
                    .map(|attr| attr.value.clone());
            }
            continue;
        }
        if !is_spreadsheet_ns(tag.ns.as_deref()) {
            continue;
        }
        match tag.local.as_str() {
            "f" => parts.has_formula = true,
            "v" if tag.closing => {
                if let Some(start) = pending_v.take() {
                    if start <= tag.start {
                        parts.value = Some(xml_unescape(&raw[start..tag.start]));
                    }
                }
            }
            "v" if tag.self_closing => parts.value = Some(String::new()),
            "v" => pending_v = Some(tag.end),
            "is" if tag.closing => {
                if let Some(start) = pending_is.take() {
                    if start <= tag.start {
                        parts.is_body = Some(raw[start..tag.start].to_string());
                    }
                }
            }
            "is" if tag.self_closing => parts.is_body = Some(String::new()),
            "is" => pending_is = Some(tag.end),
            _ => {}
        }
    }
    Ok(parts)
}

pub(crate) fn matches_source(
    parts: &SourceParts,
    formula: Option<&ScannedFormula>,
    desired: &Desired,
    shared: &SharedStrings,
) -> bool {
    let formula_present = formula.is_some() || parts.has_formula;
    match desired {
        Desired::Formula(_) => false,
        Desired::Number(number) => {
            !formula_present
                && matches!(parts.type_attr.as_deref(), None | Some("n"))
                && parts
                    .value
                    .as_deref()
                    .and_then(|v| v.parse::<f64>().ok())
                    .is_some_and(|stored| stored == *number)
        }
        Desired::Bool(flag) => {
            !formula_present
                && parts.type_attr.as_deref() == Some("b")
                && parts.value.as_deref() == Some(if *flag { "1" } else { "0" })
        }
        Desired::Error(error) => {
            parts.type_attr.as_deref() == Some("e")
                && parts.value.as_deref() == Some(error.as_str())
        }
        Desired::Text(text) => {
            // FIN-204 writes plain string cells as `t="str"` with the decoded
            // value in `<v>` (formula-string cells use the same type). Accept
            // it only when that cached/decoded value equals the desired text,
            // so a formula cell with a mismatched cache is still rewritten.
            if parts.type_attr.as_deref() == Some("str") {
                return parts
                    .value
                    .as_deref()
                    .is_some_and(|stored| stored == text);
            }
            if formula_present {
                return false;
            }
            match parts.type_attr.as_deref() {
                Some("s") => parts
                    .value
                    .as_deref()
                    .and_then(|v| v.parse::<usize>().ok())
                    .and_then(|index| shared.text_at(index))
                    .is_some_and(|stored| stored == text),
                Some("inlineStr") => parts
                    .is_body
                    .as_deref()
                    .is_some_and(|is| inline_text_matches(is, text)),
                None => parts.value.as_deref() == Some(text.as_str()),
                Some(_) => false,
            }
        }
        Desired::Empty => {
            !formula_present
                && parts.value.as_deref().map_or(true, str::is_empty)
                && parts.is_body.is_none()
        }
    }
}

fn inline_runs(body: &str) -> Vec<String> {
    let mut runs = Vec::new();
    let mut scanner = XmlScanner::new(body);
    let mut pending: Option<usize> = None;
    while let Ok(Some(tag)) = scanner.next_tag() {
        if tag.local != "t" || !is_spreadsheet_ns(tag.ns.as_deref()) {
            continue;
        }
        if tag.closing {
            if let Some(start) = pending.take() {
                if start <= tag.start {
                    runs.push(body[start..tag.start].to_string());
                }
            }
        } else if tag.self_closing {
            continue;
        } else {
            pending = Some(tag.end);
        }
    }
    runs
}

fn inline_text_matches(body: &str, text: &str) -> bool {
    let runs: Vec<String> = inline_runs(body)
        .iter()
        .map(|run| xml_unescape(run))
        .collect();
    if runs.is_empty() {
        return text.is_empty();
    }
    for start in 0..runs.len() {
        let mut accumulated = String::new();
        for run in &runs[start..] {
            accumulated.push_str(run);
            if accumulated == text {
                return true;
            }
        }
    }
    runs.last().is_some_and(|last| last.trim() == text.trim())
}

/// Parses the shared-string index of a `t="s"` source cell. `None` means the
/// cell is not a shared-string cell; `Some(Err(()))` means it claims to be one
/// without a valid numeric index.
pub(crate) fn source_shared_index(raw: &str) -> Option<Result<usize, ()>> {
    let mut scanner = XmlScanner::new(raw);
    let tag = scanner.next_tag().ok()??;
    if plain_attr(&tag, "t") != Some("s") {
        return None;
    }
    let mut pending: Option<usize> = None;
    while let Ok(Some(tag)) = scanner.next_tag() {
        if tag.local != "v" || !is_spreadsheet_ns(tag.ns.as_deref()) {
            continue;
        }
        if tag.closing {
            if let Some(start) = pending.take() {
                if start <= tag.start {
                    let text = raw[start..tag.start].trim();
                    return Some(text.parse::<usize>().map_err(|_| ()));
                }
            }
        } else if tag.self_closing {
            return Some(Err(()));
        } else {
            pending = Some(tag.end);
        }
    }
    Some(Err(()))
}

struct InlineSingleRun {
    is_start: usize,
    is_end: usize,
    t_start: usize,
    t_open_end: usize,
    t_self_closing: bool,
    t_close_start: usize,
    t_close_end: usize,
    t_space: bool,
}

/// Describes an inline rich-text cell: `Ok(None)` is a plain string, while a
/// single run is editable (its run properties/whitespace are preserved). More
/// than one run would be flattened by a text edit and is refused.
fn parse_inline_rich(raw: &str) -> Result<Option<InlineSingleRun>, String> {
    let mut scanner = XmlScanner::new(raw);
    let mut in_is = false;
    let mut is_start = 0usize;
    let mut is_end = None;
    let mut in_run = false;
    let mut runs = 0usize;
    let mut t: Option<(usize, usize, bool, bool)> = None;
    let mut t_close: Option<(usize, usize)> = None;
    loop {
        let tag = match scanner.next_tag() {
            Ok(Some(tag)) => tag,
            Ok(None) => break,
            Err(_) => {
                return Err(
                    "inline rich text cannot be parsed; refusing to flatten formatting".to_string(),
                )
            }
        };
        if !is_spreadsheet_ns(tag.ns.as_deref()) {
            continue;
        }
        if tag.local == "is" {
            if tag.closing {
                if in_is {
                    is_end = Some(tag.end);
                    in_is = false;
                }
            } else if !tag.self_closing {
                in_is = true;
                is_start = tag.start;
            }
            continue;
        }
        if !in_is {
            continue;
        }
        if tag.local == "rPh" {
            return Err("inline phonetic markup cannot be flattened by an edit".to_string());
        }
        if tag.local == "r" {
            if tag.closing {
                in_run = false;
            } else {
                runs += 1;
                if runs > 1 {
                    return Err(
                        "inline rich-text runs cannot be preserved by an edit; refusing to flatten formatting"
                            .to_string(),
                    );
                }
                in_run = !tag.self_closing;
            }
            continue;
        }
        if tag.local != "t" || !in_run {
            continue;
        }
        if tag.closing {
            if t.is_some() && t_close.is_none() {
                t_close = Some((tag.start, tag.end));
            }
            continue;
        }
        if t.is_some() {
            return Err(
                "inline rich-text run carries multiple text segments; refusing to flatten formatting"
                    .to_string(),
            );
        }
        let space = tag.attrs.iter().any(|attr| {
            attr.local == "space"
                && (attr.prefix == "xml"
                    || attr.ns.as_deref() == Some("http://www.w3.org/XML/1998/namespace"))
                && attr.value == "preserve"
        });
        t = Some((tag.start, tag.end, tag.self_closing, space));
    }
    if runs == 0 {
        return Ok(None);
    }
    let Some(is_end) = is_end else {
        return Err(
            "inline rich-text cell has no closing string container; refusing to flatten formatting"
                .to_string(),
        );
    };
    let Some((t_start, t_open_end, t_self_closing, t_space)) = t else {
        return Err(
            "inline rich-text run has no text element; refusing to flatten formatting".to_string(),
        );
    };
    let (t_close_start, t_close_end) = if t_self_closing {
        (0, 0)
    } else {
        let Some((start, end)) = t_close else {
            return Err(
                "inline rich-text run text is unterminated; refusing to flatten formatting"
                    .to_string(),
            );
        };
        (start, end)
    };
    Ok(Some(InlineSingleRun {
        is_start,
        is_end,
        t_start,
        t_open_end,
        t_self_closing,
        t_close_start,
        t_close_end,
        t_space,
    }))
}

/// Refuses a text edit that would flatten rich-text runs or phonetic markup.
pub(crate) fn check_rich_text_edit(
    source_raw: &str,
    desired: &Desired,
    reference: &str,
    shared: &SharedStrings,
) -> Result<(), String> {
    if !matches!(desired, Desired::Text(_)) {
        return Ok(());
    }
    if let Some(Ok(index)) = source_shared_index(source_raw) {
        if shared.has_phonetic_at(index) {
            return Err(format!("cell {reference}: shared-string entry {index} carries phonetic markup that cannot be flattened by an edit"));
        }
        if shared.has_rich_text_at(index) && !shared.is_single_run_rich_at(index) {
            return Err(format!("cell {reference}: shared-string entry {index} carries rich-text runs (cross-run formatting) that cannot be preserved by an edit; refusing to flatten formatting"));
        }
        return Ok(());
    }
    match parse_inline_rich(source_raw) {
        Ok(_) => Ok(()),
        Err(reason) => Err(format!("cell {reference}: {reason}")),
    }
}

/// Builds the preserved inline body for a single-run rich cell, replacing only
/// the run text while keeping `<rPr>` and whitespace semantics.
pub(crate) fn single_run_inline_body(source: &str, text: &str) -> Option<String> {
    let single = parse_inline_rich(source).ok().flatten()?;
    let escaped = xml_escape(text, false);
    let opening = &source[single.t_start..single.t_open_end];
    let qname = if single.t_self_closing {
        opening
            .strip_prefix('<')?
            .split(|ch: char| ch.is_ascii_whitespace() || ch == '/' || ch == '>')
            .next()?
            .to_string()
    } else {
        String::new()
    };
    let cut = if single.t_self_closing { 2 } else { 1 };
    if opening.len() < cut {
        return None;
    }
    let stem = opening[..opening.len() - cut].trim_end();
    let new_open = if single.t_self_closing {
        if single.t_space || opening.contains("xml:space=") {
            format!("{stem}>")
        } else {
            format!("{stem} xml:space=\"preserve\">")
        }
    } else if single.t_space || opening.contains("xml:space=") {
        opening.to_string()
    } else {
        format!("{stem} xml:space=\"preserve\">")
    };
    let closing = if single.t_self_closing {
        format!("</{qname}>")
    } else {
        source[single.t_close_start..single.t_close_end].to_string()
    };
    let span_end = if single.t_self_closing {
        single.t_open_end
    } else {
        single.t_close_end
    };
    let mut out = String::with_capacity(single.is_end - single.is_start);
    out.push_str(&source[single.is_start..single.t_start]);
    out.push_str(&new_open);
    out.push_str(&escaped);
    out.push_str(&closing);
    out.push_str(&source[span_end..single.is_end]);
    Some(out)
}
