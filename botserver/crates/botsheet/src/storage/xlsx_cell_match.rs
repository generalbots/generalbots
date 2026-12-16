//! Namespace-aware comparison of a source cell with the model's desired value
//! (#4249). Split from `xlsx_cell_patch` to keep that module focused.

use super::xlsx_cell_build::Desired;
use super::xlsx_cell_scan::ScannedFormula;
use super::xlsx_shared_strings::SharedStrings;
use super::xlsx_xml::{is_spreadsheet_ns, xml_unescape, XmlScanner};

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
