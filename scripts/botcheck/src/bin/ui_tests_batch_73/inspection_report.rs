use super::count_model::Translator;
use super::inspection_model::{Analysis, Draft, Mark, Observation, Rect, Source};
use super::inspection_storage::{confirmed, pending};
use super::support::{html_escape, interpolate};
use regex::Regex;
use serde::Serialize;

const STAMP: &str = "2026-12-16T00:00:00.000Z";

#[derive(Clone, Debug, Serialize)]
pub struct ReportAnalysis {
    pub available: bool,
    pub status: String,
    pub engine: String,
    pub manual: bool,
}

#[derive(Clone, Debug, Serialize)]
pub struct Summary {
    pub id: String,
    pub reference: String,
    pub observations: usize,
    pub pending: usize,
    pub confirmed: usize,
    pub views: usize,
    #[serde(rename = "viewsReviewed")]
    pub views_reviewed: usize,
    pub complete: bool,
    pub analysis: ReportAnalysis,
}

#[derive(Clone, Debug, Serialize)]
pub struct ObservationView {
    pub id: String,
    pub text: String,
    pub author: String,
    pub review: String,
    pub origin: String,
    pub mark_id: Option<String>,
    pub mark_number: Option<usize>,
    pub view_id: Option<String>,
    pub view: String,
    pub view_name: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct ReportMark {
    pub id: String,
    pub number: usize,
    pub source_id: String,
    pub rect: Rect,
    pub label: String,
    pub origin: String,
    pub state: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct ReportView {
    pub id: String,
    pub name: String,
    pub role: String,
    pub role_label: String,
    pub original: String,
    pub rotation: f64,
    pub review: String,
    pub marks: Vec<ReportMark>,
}

#[derive(Clone, Debug, Serialize)]
pub struct Report {
    pub id: String,
    pub reference: String,
    pub generated_at: String,
    pub complete: bool,
    pub summary: Summary,
    pub analysis: ReportAnalysis,
    pub views: Vec<ReportView>,
    pub marks: Vec<ReportMark>,
    pub reviewed: Vec<ObservationView>,
    pub pending: Vec<ObservationView>,
}

pub struct NumberedMark {
    pub number: usize,
    pub mark: Mark,
    pub source: Source,
}

fn analysis_of(analysis: &Analysis) -> ReportAnalysis {
    let available = analysis.available;
    ReportAnalysis {
        available,
        status: if analysis.status.is_empty() {
            if available {
                "completed".to_string()
            } else {
                "unavailable".to_string()
            }
        } else {
            analysis.status.clone()
        },
        engine: if analysis.engine.is_empty() {
            "none".to_string()
        } else {
            analysis.engine.clone()
        },
        manual: !available,
    }
}

pub fn role_label(role: &str, translator: &Translator) -> String {
    if role == "front" {
        return translator.t("vision-inspect-role-front", "Front view", &[]);
    }
    if role == "side" {
        return translator.t("vision-inspect-role-side", "Side view", &[]);
    }
    translator.t("vision-inspect-role-other", "Other view", &[])
}

pub fn numbered_marks(draft: &Draft) -> Vec<NumberedMark> {
    let mut list = Vec::new();
    for source in &draft.sources {
        for mark in &draft.marks {
            if mark.source_id == source.id {
                list.push(NumberedMark {
                    number: list.len() + 1,
                    mark: mark.clone(),
                    source: source.clone(),
                });
            }
        }
    }
    list
}

pub fn summary(draft: &Draft) -> Summary {
    let pending_list = pending(draft);
    let confirmed_list = confirmed(draft);
    let reviewed_views = draft
        .sources
        .iter()
        .filter(|source| source.review == "reviewed")
        .count();
    let complete = !draft.sources.is_empty()
        && reviewed_views == draft.sources.len()
        && pending_list.is_empty();
    Summary {
        id: draft.id.clone(),
        reference: if draft.reference.is_empty() {
            draft.id.clone()
        } else {
            draft.reference.clone()
        },
        observations: draft.observations.len(),
        pending: pending_list.len(),
        confirmed: confirmed_list.len(),
        views: draft.sources.len(),
        views_reviewed: reviewed_views,
        complete,
        analysis: analysis_of(&draft.analysis),
    }
}

fn observation_view(draft: &Draft, entry: &Observation, translator: &Translator) -> ObservationView {
    let source = draft
        .sources
        .iter()
        .find(|item| item.id == entry.source_id);
    let mut number = None;
    if let Some(mark_id) = &entry.mark_id {
        for item in numbered_marks(draft) {
            if &item.mark.id == mark_id {
                number = Some(item.number);
            }
        }
    }
    ObservationView {
        id: entry.id.clone(),
        text: entry.text.clone(),
        author: entry.author.clone(),
        review: entry.review.clone(),
        origin: entry.origin.clone(),
        mark_id: entry.mark_id.clone(),
        mark_number: number,
        view_id: source.map(|value| value.id.clone()),
        view: source
            .map(|value| role_label(&value.role, translator))
            .unwrap_or_default(),
        view_name: source.map(|value| value.name.clone()).unwrap_or_default(),
    }
}

pub fn to_report(draft: &Draft, translator: &Translator) -> Report {
    let state = summary(draft);
    let number_list = numbered_marks(draft);
    let marks: Vec<ReportMark> = number_list
        .iter()
        .map(|item| ReportMark {
            id: item.mark.id.clone(),
            number: item.number,
            source_id: item.mark.source_id.clone(),
            rect: item.mark.rect.clone(),
            label: item.mark.label.clone(),
            origin: item.mark.origin.clone(),
            state: item.mark.state.clone(),
        })
        .collect();
    let views: Vec<ReportView> = draft
        .sources
        .iter()
        .map(|source| ReportView {
            id: source.id.clone(),
            name: source.name.clone(),
            role: source.role.clone(),
            role_label: role_label(&source.role, translator),
            original: source.data_url.clone(),
            rotation: source.rotation,
            review: source.review.clone(),
            marks: marks
                .iter()
                .filter(|mark| mark.source_id == source.id)
                .cloned()
                .collect(),
        })
        .collect();
    let reviewed = confirmed(draft)
        .iter()
        .map(|entry| observation_view(draft, entry, translator))
        .collect();
    let pending_list = pending(draft)
        .iter()
        .map(|entry| observation_view(draft, entry, translator))
        .collect();
    Report {
        id: draft.id.clone(),
        reference: state.reference.clone(),
        generated_at: STAMP.to_string(),
        complete: state.complete,
        summary: state,
        analysis: analysis_of(&draft.analysis),
        views,
        marks,
        reviewed,
        pending: pending_list,
    }
}

fn esc(value: &str) -> String {
    html_escape(value)
}

fn t(translator: &Translator, key: &str, fallback: &str, params: &[(&str, String)]) -> String {
    interpolate(&translator.t(key, fallback, &[]), params)
}

fn percent(value: f64) -> String {
    if !value.is_finite() {
        return "0%".to_string();
    }
    let rounded = ((value.min(1.0).max(0.0) * 1000.0).round()) / 10.0;
    format!("{}%", rounded)
}

pub fn text_of(report: &Report, translator: &Translator) -> String {
    if report.summary.complete {
        translator.t("vision-inspect-report-complete", "Every view has been reviewed.", &[])
    } else {
        translator.t("vision-inspect-report-incomplete", "Some views still need review.", &[])
    }
}

pub fn analysis_note(report: &Report, translator: &Translator) -> String {
    if !report.analysis.available {
        return translator.t(
            "vision-inspect-analysis-none",
            "No automatic analysis was used. Pending observations are not confirmed.",
            &[],
        );
    }
    translator.t(
        "vision-inspect-analysis-suggestions",
        "Automatic suggestions are proposals. Only confirmed observations count.",
        &[],
    )
}

fn origin_label(origin: &str, translator: &Translator) -> String {
    if origin == "suggestion" {
        translator.t("vision-inspect-origin-suggestion", "Proposed automatically", &[])
    } else {
        translator.t("vision-inspect-origin-human", "Marked by a person", &[])
    }
}

fn annotation_layer(view: &ReportView) -> String {
    if view.marks.is_empty() {
        return String::new();
    }
    let mut html = r#"<div class="vision-inspection-annotations" aria-hidden="true">"#.to_string();
    for mark in &view.marks {
        html.push_str(&format!(
            r#"<span class="vision-inspection-callout" style="left:{};top:{};width:{};height:{}"><span class="vision-inspection-callout-number">{}</span></span>"#,
            percent(mark.rect.x),
            percent(mark.rect.y),
            percent(mark.rect.width),
            percent(mark.rect.height),
            esc(&mark.number.to_string())
        ));
    }
    html.push_str("</div>");
    html
}

fn callout_list(view: &ReportView, id_prefix: &str, translator: &Translator) -> String {
    if view.marks.is_empty() {
        return String::new();
    }
    let mut html = format!(
        r#"<ol class="vision-inspection-callouts" id="{}-callouts">"#,
        esc(id_prefix)
    );
    for mark in &view.marks {
        let label = if mark.label.is_empty() {
            translator.t("vision-inspect-observation", "Observation", &[])
        } else {
            mark.label.clone()
        };
        let callout = t(
            translator,
            "vision-inspect-callout",
            "Mark {number}: {text}",
            &[
                ("number", mark.number.to_string()),
                ("text", label),
            ],
        );
        html.push_str(&format!(
            r#"<li value="{}"><strong>{}</strong> <span class="vision-inspection-origin">{}</span> <span class="vision-inspection-region">{} / {} · {} × {}</span></li>"#,
            esc(&mark.number.to_string()),
            esc(&callout),
            esc(&origin_label(&mark.origin, translator)),
            percent(mark.rect.x),
            percent(mark.rect.y),
            percent(mark.rect.width),
            percent(mark.rect.height)
        ));
    }
    html.push_str("</ol>");
    html
}

fn render_figure(view: &ReportView, id_prefix: &str, annotated: bool, translator: &Translator) -> String {
    let trust = "vision-inspection-annotated";
    let kind = if annotated {
        translator.t("vision-inspect-annotated", "Annotated", &[])
    } else {
        translator.t("vision-inspect-original", "Original", &[])
    };
    let alt = format!("{} · {}", view.role_label, view.name);
    format!(
        r#"<figure class="vision-inspection-figure{trust_class}"><figcaption><strong>{role}</strong> · {name} <span class="vision-inspection-figure-kind">{kind}</span></figcaption><div class="vision-inspection-stage"><img src="{original}" alt="{alt}">{layer}</div>{callouts}</figure>"#,
        trust_class = if annotated { format!(" {trust}") } else { String::new() },
        role = esc(&view.role_label),
        name = esc(&view.name),
        kind = esc(&kind),
        original = esc(&view.original),
        alt = esc(&alt),
        layer = if annotated { annotation_layer(view) } else { String::new() },
        callouts = if annotated {
            callout_list(view, id_prefix, translator)
        } else {
            String::new()
        }
    )
}

fn render_view(view: &ReportView, index: usize, translator: &Translator) -> String {
    let id_prefix = format!("vision-view-{index}");
    let mut html = format!(
        r#"<section class="vision-inspection-view" data-source-id="{}"><h4 class="vision-inspection-view-title">{} · {}</h4>{}"#,
        esc(&view.id),
        esc(&view.role_label),
        esc(&view.name),
        render_figure(view, &id_prefix, false, translator)
    );
    if !view.marks.is_empty() {
        html.push_str(&render_figure(view, &id_prefix, true, translator));
    }
    let state = if view.review == "reviewed" {
        translator.t("vision-inspect-status-confirmed", "Confirmed", &[])
    } else {
        translator.t("vision-inspect-status-pending", "Needs review", &[])
    };
    html.push_str(&format!(
        r#"<p class="vision-inspection-view-state">{}</p></section>"#,
        esc(&state)
    ));
    html
}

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
