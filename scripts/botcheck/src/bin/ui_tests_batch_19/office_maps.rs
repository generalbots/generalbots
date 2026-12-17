use super::office_outcome::{is_degraded, js_string, Outcome, PatchWarning};
use serde_json::Value;
use std::collections::BTreeMap;

pub(crate) fn title_for(state: &Outcome) -> String {
    if !state.ok {
        return "Save failed".to_string();
    }
    let degraded = is_degraded(state);
    if state.kind == "export" {
        if degraded {
            "Exported with a warning".to_string()
        } else {
            "Exported".to_string()
        }
    } else if degraded {
        "Saved with a warning".to_string()
    } else {
        "Saved".to_string()
    }
}

pub(crate) fn target_line(state: &Outcome) -> Option<String> {
    if state.kind == "export" {
        return state
            .filename
            .as_ref()
            .filter(|name| !name.is_empty())
            .map(|name| format!("File: {name}"));
    }
    if state.untouched.is_some() {
        return None;
    }
    if let Some(target) = state.target.as_ref() {
        let path = target
            .path
            .clone()
            .filter(|path| !path.is_empty())
            .or_else(|| target.bucket.clone().filter(|bucket| !bucket.is_empty()))
            .unwrap_or_default();
        if path.is_empty() {
            return None;
        }
        return Some(if target.in_place {
            format!("Written in place: {path}")
        } else {
            format!("Written as a copy: {path} (the opened file is unchanged)")
        });
    }
    if state.ok && state.fidelity.as_deref() == Some("model_only") {
        return Some(
            "Saved in General Bots only — this item has no Drive file to update.".to_string(),
        );
    }
    if state.ok && state.kind != "export" && state.message.is_none() {
        return Some("The server did not report which file was written.".to_string());
    }
    None
}

pub(crate) fn fidelity_line(state: &Outcome) -> Option<String> {
    let fidelity = state.fidelity.as_deref()?;
    match fidelity_entry(fidelity) {
        Some(entry) => Some(entry.1.to_string()),
        None => Some(format!("Fidelity: {fidelity}")),
    }
}

pub(crate) fn classification_line(state: &Outcome) -> Option<String> {
    let meta = state.classification.as_ref()?.as_object()?;
    let label = meta
        .get("label")
        .and_then(Value::as_str)
        .filter(|value| !value.is_empty())
        .or_else(|| {
            meta.get("classification")
                .and_then(Value::as_str)
                .filter(|value| !value.is_empty())
        })?;
    let downgraded = meta.get("downgraded") == Some(&Value::Bool(true));
    Some(if downgraded {
        format!("Classification: {label} — the watermark was not applied to this export.")
    } else {
        format!("Classification: {label}")
    })
}

pub(crate) fn untouched_line(state: &Outcome) -> Option<String> {
    let target = state.untouched.as_ref()?;
    let path = target
        .path
        .clone()
        .filter(|path| !path.is_empty())
        .or_else(|| target.bucket.clone().filter(|bucket| !bucket.is_empty()))?;
    Some(format!("The opened file was left untouched: {path}"))
}

pub(crate) fn patch_warning_text(warning: &PatchWarning) -> Option<String> {
    match patch_entry(&warning.code) {
        Some(entry) => Some(translate(entry.1, Some(&warning.params))),
        None => Some(format!("Warning: {}", warning.code)),
    }
}

pub(crate) fn reason_line(state: &Outcome) -> Option<String> {
    let reason = state.reason.as_deref()?;
    let mut params: Option<&BTreeMap<String, Value>> = None;
    let mut entry = reason_entry(reason);
    if entry.is_none() {
        let warning = state
            .patch
            .as_ref()
            .and_then(|patch| patch.warnings.iter().find(|item| item.code == reason));
        entry = patch_entry(reason);
        if let (Some(_), Some(warning)) = (entry, warning) {
            params = Some(&warning.params);
        }
    }
    let text = match entry {
        Some(entry) => translate(entry.1, params),
        None => format!("Warning: {reason}"),
    };
    Some(format!("Why: {text}"))
}

pub(crate) fn warning_line(state: &Outcome) -> Option<String> {
    if !state.ok {
        return None;
    }
    if state.untouched.is_some() || state.fidelity.as_deref() == Some("not_written") {
        return Some(
            "The editor content was saved, but the Drive file was not updated.".to_string(),
        );
    }
    if state.fidelity.as_deref() == Some("html") {
        if let Some(target) = state.target.as_ref() {
            if !target.in_place {
                return Some(
                    "The opened Office file was not updated; only the General Bots copy changed."
                        .to_string(),
                );
            }
        }
    }
    if is_degraded(state) {
        return Some("Some formatting from the source may be lost.".to_string());
    }
    None
}

fn translate(fallback: &str, params: Option<&BTreeMap<String, Value>>) -> String {
    let mut out = fallback.to_string();
    if let Some(map) = params {
        for (name, value) in map {
            out = out.replace(&format!("{{{name}}}"), &js_string(value));
        }
    }
    out
}

fn fidelity_entry(fidelity: &str) -> Option<(&'static str, &'static str)> {
    match fidelity {
        "preserved" => Some((
            "office-save-fidelity-preserved",
            "Fidelity: preserved — the original package was kept",
        )),
        "regenerated" => Some((
            "office-save-fidelity-regenerated",
            "Fidelity: regenerated — rebuilt from the editor model",
        )),
        "regenerated+theme" => Some((
            "office-save-fidelity-regenerated-theme",
            "Fidelity: regenerated — rebuilt, original theme kept",
        )),
        "in_place" => Some((
            "office-save-fidelity-in-place",
            "Fidelity: in place — the opened file was patched",
        )),
        "html" => Some((
            "office-save-fidelity-html",
            "Fidelity: HTML copy — no Office package",
        )),
        "model_only" => Some((
            "office-save-fidelity-model-only",
            "Fidelity: editor model only",
        )),
        "not_written" => Some((
            "office-save-fidelity-not-written",
            "Fidelity: not written to Drive",
        )),
        _ => None,
    }
}

fn reason_entry(reason: &str) -> Option<(&'static str, &'static str)> {
    match reason {
        "structural_change" => Some((
            "office-save-reason-structural-change",
            "the slide structure changed",
        )),
        "text_patch_failed" => Some((
            "office-save-reason-text-patch-failed",
            "the original package could not be patched",
        )),
        "source_unreadable" => Some((
            "office-save-reason-source-unreadable",
            "the original package could not be read",
        )),
        "no_source_package" => Some((
            "office-save-reason-no-source-package",
            "no original package was retained",
        )),
        "no_snapshot" | "no-snapshot" => Some((
            "office-save-reason-no-snapshot",
            "no source workbook was retained",
        )),
        "write_failed" => Some((
            "office-save-reason-write-failed",
            "the Drive file could not be written",
        )),
        "export_failed" => Some((
            "office-save-reason-export-failed",
            "the export could not be produced",
        )),
        "bucket_not_writable" => Some((
            "office-save-reason-bucket-not-writable",
            "the source bucket is not writable",
        )),
        "non_ooxml_source" | "non-ooxml-source" => Some((
            "office-save-reason-non-ooxml-source",
            "the source file is not an OOXML package",
        )),
        "doc_save_fidelity_refused" => Some((
            "office-save-reason-doc-save-fidelity-refused",
            "the file could not be rewritten without losing its formatting",
        )),
        "docx_patch_refused" => Some((
            "office-save-reason-package-not-refreshed",
            "the stored Word package could not be refreshed",
        )),
        "doc_save_not_representable" => Some((
            "office-save-reason-not-representable",
            "Docs can only write back .docx and .html files",
        )),
        "doc_save_regenerate_failed" => Some((
            "office-save-reason-regenerate-failed",
            "the document could not be rebuilt from the text",
        )),
        _ => None,
    }
}

pub(super) fn warning_entry(code: &str) -> Option<(&'static str, &'static str)> {
    match code {
        "rich_text_flattened" => Some((
            "office-save-warning-rich-text-flattened",
            "Rich text was flattened to plain text.",
        )),
        "formula_structure_lost" => Some((
            "office-save-warning-formula-structure-lost",
            "The formula's shared/array structure was lost.",
        )),
        "worksheet_not_patched" => Some((
            "office-save-warning-worksheet-not-patched",
            "A worksheet part was left untouched; its cells may not match the editor.",
        )),
        _ => None,
    }
}

fn patch_entry(code: &str) -> Option<(&'static str, &'static str)> {
    match code {
        "paragraph_count_drift" => Some((
            "office-save-patch-paragraph-count-drift",
            "The file has {source} paragraph(s) and the editor has {model}: matching them by position would corrupt the file.",
        )),
        "unpatchable_paragraph" => Some((
            "office-save-patch-unpatchable-paragraph",
            "Paragraph {paragraph} has no text that can be rewritten without destroying its formatting.",
        )),
        "package_unreadable" => Some((
            "office-save-patch-package-unreadable",
            "The stored package could not be read ({detail}).",
        )),
        "table_style_change" => Some((
            "office-save-patch-table-style-change",
            "Table {table} changed its style or formatting, which cannot be written back safely.",
        )),
        "table_structure_change" => Some((
            "office-save-patch-table-structure-change",
            "Table {table} changed its rows, columns, spans or cells (including empty rows), which cannot be written back safely.",
        )),
        _ => None,
    }
}
