use super::*;
use super::super::count_model::Translator;
use super::super::inspection_model::{Analysis, Draft, Mark, Observation, Rect, Source};
use super::super::inspection_storage::{confirmed, pending};
use super::super::support::{html_escape, interpolate};
use regex::Regex;

fn render_entries(
    entries: &[ObservationView],
    heading: &str,
    kind: &str,
    translator: &Translator,
) -> String {
    if entries.is_empty() {
        return format!(
            r#"<section class="vision-inspection-review-section"><h4>{} <span class="vision-inspection-count">0</span></h4><p class="vision-inspection-empty">{}</p></section>"#,
            esc(heading),
            esc(&translator.t(
                "vision-inspect-no-observations",
                "No observations recorded.",
                &[]
            ))
        );
    }
    let mut html = format!(
        r#"<section class="vision-inspection-review-section vision-inspection-{kind}"><h4>{heading} <span class="vision-inspection-count">{count}</span></h4><ul>"#,
        kind = kind,
        heading = esc(heading),
        count = entries.len()
    );
    for entry in entries {
        let mut where_parts = Vec::new();
        if !entry.view.is_empty() {
            where_parts.push(entry.view.clone());
        }
        if !entry.view_name.is_empty() {
            where_parts.push(entry.view_name.clone());
        }
        let place = where_parts.join(" · ");
        let mut meta = esc(&place);
        if let Some(number) = entry.mark_number {
            let callout = t(
                translator,
                "vision-inspect-callout-number",
                "Mark {number}",
                &[("number", number.to_string())],
            );
            meta.push_str(&format!(" · {}", esc(&callout)));
        }
        if !entry.author.is_empty() {
            meta.push_str(&format!(" · {}", esc(&entry.author)));
        }
        html.push_str(&format!(
            r#"<li class="vision-inspection-observation"><p>{}</p><p class="vision-inspection-meta">{}</p></li>"#,
            esc(&entry.text),
            meta
        ));
    }
    html.push_str("</ul></section>");
    html
}

pub fn render(report: &Report, translator: &Translator) -> String {
    let views_html: String = report
        .views
        .iter()
        .enumerate()
        .map(|(index, view)| render_view(view, index, translator))
        .collect();
    let heading_pending = translator.t("vision-inspect-status-pending", "Needs review", &[]);
    let heading_confirmed = translator.t("vision-inspect-status-confirmed", "Confirmed", &[]);
    let summary_line = t(
        translator,
        "vision-inspect-summary",
        "{confirmed} confirmed · {pending} pending · {views} view(s)",
        &[
            ("confirmed", report.summary.confirmed.to_string()),
            ("pending", report.summary.pending.to_string()),
            ("views", report.summary.views.to_string()),
        ],
    );
    format!(
        r#"<div class="vision-inspection-report" data-inspection-id="{id}"><header class="vision-inspection-report-head"><h3>{title}</h3><p class="vision-inspection-reference"><span>{reference_label}</span>: <strong>{reference}</strong></p><p class="vision-inspection-report-state" role="status">{state}</p></header><p class="vision-inspection-analysis-note">{analysis}</p><div class="vision-inspection-report-views">{views}</div><div class="vision-inspection-review">{pending}{reviewed}</div><p class="vision-inspection-summary">{summary}</p><p class="vision-inspection-disclaimer">{disclaimer}</p></div>"#,
        id = esc(&report.id),
        title = esc(&translator.t("vision-inspect-report-title", "Inspection report", &[])),
        reference_label = esc(&translator.t("vision-inspect-reference", "Reference", &[])),
        reference = esc(&report.reference),
        state = esc(&text_of(report, translator)),
        analysis = esc(&analysis_note(report, translator)),
        views = views_html,
        pending = render_entries(&report.pending, &heading_pending, "pending", translator),
        reviewed = render_entries(&report.reviewed, &heading_confirmed, "confirmed", translator),
        summary = esc(&summary_line),
        disclaimer = esc(&translator.t(
            "vision-inspect-disclaimer",
            "This record describes what was observed. It does not decide liability, repair cost or a final outcome.",
            &[]
        ))
    )
}

pub fn receipt(report: &Report, translator: &Translator) -> String {
    let mut lines = vec![
        translator.t("vision-inspect-report-title", "Inspection report", &[]),
        format!(
            "{}: {}",
            translator.t("vision-inspect-reference", "Reference", &[]),
            report.reference
        ),
        text_of(report, translator),
        analysis_note(report, translator),
        String::new(),
        format!(
            "{}: {}",
            translator.t("vision-inspect-status-confirmed", "Confirmed", &[]),
            report.reviewed.len()
        ),
    ];
    for entry in &report.reviewed {
        let mut parts = Vec::new();
        if !entry.view.is_empty() {
            parts.push(entry.view.clone());
        }
        if !entry.view_name.is_empty() {
            parts.push(entry.view_name.clone());
        }
        lines.push(format!("  - {} ({})", entry.text, parts.join(" · ")));
    }
    lines.push(format!(
        "{}: {}",
        translator.t("vision-inspect-status-pending", "Needs review", &[]),
        report.pending.len()
    ));
    for entry in &report.pending {
        let mut parts = Vec::new();
        if !entry.view.is_empty() {
            parts.push(entry.view.clone());
        }
        if !entry.view_name.is_empty() {
            parts.push(entry.view_name.clone());
        }
        lines.push(format!("  - {} ({})", entry.text, parts.join(" · ")));
    }
    lines.push(String::new());
    lines.push(translator.t(
        "vision-inspect-disclaimer",
        "This record describes what was observed. It does not decide liability, repair cost or a final outcome.",
        &[],
    ));
    lines.join("\n")
}

const PRINT_CSS: &str = concat!(
    "body{font:14px/1.5 system-ui,sans-serif;color:#111;background:#fff;margin:24px}\n",
    "h3,h4{margin:0 0 8px}\n",
    ".vision-inspection-report-head{border-bottom:1px solid #999;padding-bottom:8px;margin-bottom:12px}\n",
    ".vision-inspection-report-views{display:grid;grid-template-columns:repeat(auto-fit,minmax(240px,1fr));gap:16px}\n",
    ".vision-inspection-figure{margin:0;break-inside:avoid}\n",
    ".vision-inspection-stage{position:relative;display:block;background:#f4f4f4}\n",
    ".vision-inspection-stage img{display:block;width:100%;height:auto}\n",
    ".vision-inspection-annotations{position:absolute;inset:0}\n",
    ".vision-inspection-callout{position:absolute;border:2px solid #b00020;box-sizing:border-box}\n",
    ".vision-inspection-callout-number{position:absolute;top:-10px;left:-10px;background:#b00020;color:#fff;border-radius:50%;width:20px;height:20px;text-align:center;font:12px/20px system-ui,sans-serif}\n",
    ".vision-inspection-callouts{padding-left:20px;margin:6px 0}\n",
    ".vision-inspection-view-state,.vision-inspection-meta,.vision-inspection-analysis-note{color:#444}\n",
    ".vision-inspection-review{display:grid;grid-template-columns:1fr 1fr;gap:16px;margin-top:16px}\n",
    ".vision-inspection-disclaimer{border-top:1px solid #999;padding-top:8px;margin-top:16px;font-weight:600}\n",
    "@media print{a{color:inherit;text-decoration:none}.vision-inspection-view{break-inside:avoid}}"
);

pub fn print_document(report: &Report, translator: &Translator) -> String {
    let title = format!(
        "{} · {}",
        translator.t("vision-inspect-report-title", "Inspection report", &[]),
        report.reference
    );
    format!(
        r#"<!doctype html><html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1"><title>{}</title><style>{}</style></head><body>{}</body></html>"#,
        esc(&title),
        PRINT_CSS,
        render(report, translator)
    )
}

pub fn filename(report: &Report) -> String {
    let id = regex::Regex::new(r"[^a-zA-Z0-9-]+")
        .ok()
        .map(|re| re.replace_all(&report.id, "-").into_owned())
        .unwrap_or_else(|| report.id.clone());
    let stamp: String = report.generated_at.chars().take(10).collect();
    format!("inspection-{id}-{stamp}.html")
}

pub fn deep_keys(value: &serde_json::Value, prefix: &str, out: &mut Vec<String>) {
    let object = match value.as_object() {
        Some(map) => map,
        None => return,
    };
    for (name, child) in object {
        let at = if prefix.is_empty() {
            name.clone()
        } else {
            format!("{prefix}.{name}")
        };
        out.push(at.clone());
        deep_keys(child, &at, out);
    }
}

pub fn has_forbidden_key(report: &Report) -> bool {
    let value = match serde_json::to_value(report) {
        Ok(item) => item,
        Err(_) => return true,
    };
    let mut keys = Vec::new();
    deep_keys(&value, "", &mut keys);
    let joined = keys.join(" ").to_lowercase();
    let re = match Regex::new(r"liability|repair cost|final decision|outcome amount") {
        Ok(item) => item,
        Err(_) => return true,
    };
    re.is_match(&joined)
}
