use super::count_model::{
    find_marker, key_of, Marker, Session, Translator, ORIGIN_SUGGESTED, STATE_ACCEPTED,
    STATE_REJECTED,
};
use super::count_review::{counts, summary_text};
use super::support::html_escape;

pub fn style_for(marker: &Marker) -> String {
    format!("left:{:.2}%;top:{:.2}%", marker.x * 100.0, marker.y * 100.0)
}

fn state_label(state: &str, translator: &Translator) -> String {
    if state == STATE_ACCEPTED {
        return translator.t("vision-count-state-accepted", "Accepted", &[]);
    }
    if state == STATE_REJECTED {
        return translator.t("vision-count-state-rejected", "Rejected", &[]);
    }
    translator.t("vision-count-state-suggested", "Unreviewed", &[])
}

fn origin_label(origin: &str, translator: &Translator) -> String {
    if origin == ORIGIN_SUGGESTED {
        translator.t("vision-count-origin-suggested", "Suggested", &[])
    } else {
        translator.t("vision-count-origin-manual", "Added by you", &[])
    }
}

fn marker_label(index: usize, marker: &Marker, translator: &Translator) -> String {
    format!(
        "{} · {} · {}",
        translator.t(
            "vision-count-marker",
            "Marker {index}",
            &[("index", (index + 1).to_string())]
        ),
        state_label(&marker.state, translator),
        origin_label(&marker.origin, translator)
    )
}

fn is_duplicate(session: &Session, id: &str) -> bool {
    let summary = counts(session);
    summary
        .duplicates
        .iter()
        .chain(summary.suggested_duplicates.iter())
        .any(|ids| ids.iter().any(|entry| entry == id))
}

fn render_counts(session: &Session, translator: &Translator) -> String {
    let summary = counts(session);
    let proposed = match summary.proposed {
        Some(value) => value.to_string(),
        None => translator.t("vision-count-detector-none", "Unavailable", &[]),
    };
    let difference = match summary.difference {
        Some(value) => format!("{}{}", if value > 0 { "+" } else { "" }, value),
        None => translator.t("vision-count-not-available", "n/a", &[]),
    };
    let expected = match summary.expected {
        Some(value) => value.to_string(),
        None => translator.t("vision-count-not-set", "Not set", &[]),
    };
    let cells: Vec<(String, String, &str)> = vec![
        (
            translator.t("vision-count-proposed", "Unreviewed suggestions", &[]),
            proposed,
            "proposed",
        ),
        (
            translator.t("vision-count-accepted", "Reviewed markers", &[]),
            summary.accepted.to_string(),
            "accepted",
        ),
        (
            translator.t("vision-count-expected", "Expected quantity", &[]),
            expected,
            "expected",
        ),
        (
            translator.t("vision-count-difference", "Difference", &[]),
            difference,
            "difference",
        ),
    ];
    let mut html = r#"<div class="vision-count-counts">"#.to_string();
    for (label, value, key) in cells {
        html.push_str(&format!(
            r#"<div class="vision-count-count"><span class="vision-count-count-label">{}</span><strong data-count="{}">{}</strong></div>"#,
            html_escape(&label),
            key,
            html_escape(&value)
        ));
    }
    html.push_str("</div>");
    html
}

pub fn render_overlay(session: &Session, translator: &Translator) -> String {
    if session.markers.is_empty() {
        return format!(
            r#"<p class="vision-count-empty">{}</p>"#,
            html_escape(&translator.t("vision-count-empty", "No markers yet.", &[]))
        );
    }
    let mut html = String::new();
    for (index, marker) in session.markers.iter().enumerate() {
        let selected = session.selected_id.as_deref() == Some(marker.id.as_str());
        let duplicate = is_duplicate(session, &marker.id);
        let classes = format!(
            "vision-count-marker state-{}{}{}",
            html_escape(&marker.state),
            if selected { " selected" } else { "" },
            if duplicate { " duplicate" } else { "" }
        );
        let mut label = marker_label(index, marker, translator);
        if duplicate {
            label.push_str(" · ");
            label.push_str(&translator.t("vision-count-duplicate", "Duplicate", &[]));
        }
        html.push_str(&format!(
            r#"<button type="button" class="{}" data-marker-id="{}" style="{}" aria-pressed="{}" aria-label="{}"{}><span class="vision-count-dot" aria-hidden="true"></span></button>"#,
            classes,
            html_escape(&marker.id),
            style_for(marker),
            if selected { "true" } else { "false" },
            html_escape(&label),
            if session.annotations_visible { "" } else { " hidden" }
        ));
    }
    html
}

pub fn render_list(session: &Session, translator: &Translator) -> String {
    if session.markers.is_empty() {
        return format!(
            r#"<p class="vision-count-empty">{}</p>"#,
            html_escape(&translator.t("vision-count-empty", "No markers yet.", &[]))
        );
    }
    let mut rows = String::new();
    for (index, marker) in session.markers.iter().enumerate() {
        let selected = session.selected_id.as_deref() == Some(marker.id.as_str());
        let duplicate = is_duplicate(session, &marker.id);
        rows.push_str(&format!(
            r#"<li><button type="button" class="vision-count-row{}" data-marker-id="{}" aria-pressed="{}"{}><span class="vision-count-row-index">#{}</span><span class="vision-count-row-state state-{}">{}</span><span class="vision-count-row-origin">{}</span>{}</button></li>"#,
            if selected { " selected" } else { "" },
            html_escape(&marker.id),
            if selected { "true" } else { "false" },
            if selected { r#" aria-current="true""# } else { "" },
            index + 1,
            html_escape(&marker.state),
            html_escape(&state_label(&marker.state, translator)),
            html_escape(&origin_label(&marker.origin, translator)),
            if duplicate {
                format!(
                    r#"<span class="vision-count-row-duplicate">{}</span>"#,
                    html_escape(&translator.t("vision-count-duplicate", "Duplicate", &[]))
                )
            } else {
                String::new()
            }
        ));
    }
    format!(
        r#"<ul class="vision-count-list" aria-label="{}">{rows}</ul>"#,
        html_escape(&translator.t("vision-count-list", "Markers", &[]))
    )
}

fn toolbar_button(
    action: &str,
    key: &str,
    fallback: &str,
    disabled: bool,
    translator: &Translator,
) -> String {
    format!(
        r#"<button type="button" class="btn btn-sm vision-count-action" data-count-action="{action}"{disabled}>{label}</button>"#,
        action = action,
        disabled = if disabled { " disabled" } else { "" },
        label = html_escape(&translator.t(key, fallback, &[]))
    )
}

fn render_toolbar(session: &Session, translator: &Translator) -> String {
    let summary = counts(session);
    let has_selection = session
        .selected_id
        .as_deref()
        .map_or(false, |id| find_marker(session, id).is_some());
    let mut html = format!(
        r#"<div class="vision-count-toolbar" role="toolbar" aria-label="{}">"#,
        html_escape(&translator.t("vision-count-title", "Count items", &[]))
    );
    html.push_str(&toolbar_button("add", "vision-count-add", "Add marker", false, translator));
    html.push_str(&toolbar_button("accept", "vision-count-accept", "Accept", !has_selection, translator));
    html.push_str(&toolbar_button("reject", "vision-count-reject", "Reject", !has_selection, translator));
    html.push_str(&toolbar_button("remove", "vision-count-remove", "Remove", !has_selection, translator));
    html.push_str(&toolbar_button("accept-all", "vision-count-accept-all", "Accept all suggestions", summary.suggested == 0, translator));
    html.push_str(&toolbar_button("undo", "vision-count-undo", "Undo", session.history.is_empty(), translator));
    html.push_str(&toolbar_button("redo", "vision-count-redo", "Redo", session.redo.is_empty(), translator));
    html.push_str(&format!(
        r#"<label class="vision-count-expected"><span>{}</span><input type="number" min="0" step="1" inputmode="numeric" data-count-expected value="{}"></label>"#,
        html_escape(&translator.t("vision-count-expected", "Expected quantity", &[])),
        session.expected.map(|value| value.to_string()).unwrap_or_default()
    ));
    let toggle_label = if session.annotations_visible {
        translator.t("vision-count-hide", "Hide marks", &[])
    } else {
        translator.t("vision-count-show", "Show marks", &[])
    };
    html.push_str(&format!(
        r#"<button type="button" class="btn btn-sm vision-count-action" data-count-action="toggle">{}</button>"#,
        html_escape(&toggle_label)
    ));
    html.push_str(&toolbar_button("zoom-in", "vision-count-zoom-in", "Zoom in", false, translator));
    html.push_str(&toolbar_button("zoom-out", "vision-count-zoom-out", "Zoom out", false, translator));
    html.push_str(&toolbar_button("zoom-reset", "vision-count-zoom-reset", "Reset view", false, translator));
    html.push_str(&toolbar_button("pan-left", "vision-count-pan-left", "Pan left", false, translator));
    html.push_str(&toolbar_button("pan-right", "vision-count-pan-right", "Pan right", false, translator));
    html.push_str(&toolbar_button("pan-up", "vision-count-pan-up", "Pan up", false, translator));
    html.push_str(&toolbar_button("pan-down", "vision-count-pan-down", "Pan down", false, translator));
    html.push_str(&toolbar_button("copy", "vision-count-copy", "Copy reviewed count", false, translator));
    html.push_str("</div>");
    html
}

pub fn render_panel(session: &Session, translator: &Translator) -> String {
    let layer_style = format!(
        "transform:translate({}px,{}px) scale({}) rotate({}deg)",
        session.pan_x, session.pan_y, session.zoom, session.rotation
    );
    let image = format!(
        r#"<div class="vision-count-image-empty">{}</div>"#,
        html_escape(&translator.t(
            "vision-count-no-image",
            "Choose a delivery photo to start counting.",
            &[]
        ))
    );
    format!(
        r#"<section class="vision-count-panel" data-gb-vision-count aria-labelledby="visionCountTitle"><div class="vision-count-header"><h3 id="visionCountTitle">{title}</h3><p class="vision-count-hint">{hint}</p></div>{toolbar}<p class="vision-count-live" role="status" aria-live="polite" data-count-summary>{summary}</p><div class="vision-count-body"><div class="vision-count-stage" tabindex="0" role="group" aria-label="{region}"><div class="vision-count-frame"><div class="vision-count-layer" style="{layer}">{image}<div class="vision-count-overlay">{overlay}</div></div></div></div><div class="vision-count-side">{counts}{list}</div></div></section>"#,
        title = html_escape(&translator.t("vision-count-title", "Count items", &[])),
        hint = html_escape(&translator.t(
            "vision-count-hint",
            "Mark each carton once. Review suggested markers before trusting the count.",
            &[]
        )),
        toolbar = render_toolbar(session, translator),
        summary = html_escape(&summary_text(session, translator)),
        region = html_escape(&translator.t("vision-count-region", "Photo with markers", &[])),
        layer = html_escape(&layer_style),
        image = image,
        overlay = render_overlay(session, translator),
        counts = render_counts(session, translator),
        list = render_list(session, translator)
    )
}

pub fn key_for(marker: &Marker) -> String {
    key_of(marker)
}
