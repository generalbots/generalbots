//! Row and body rendering for the palette mirror.

use super::palette_rank::{RankRow, RowKind};
use super::palette_score::describe_empty;

fn escape_html(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

pub fn row_aria_label(row: &RankRow) -> String {
    let mut described = row.title.clone();
    if !row.destination.is_empty() {
        described.push_str(" — ");
        described.push_str(&row.destination);
    }
    if !row.summary.is_empty() {
        described.push_str(" — ");
        described.push_str(&row.summary);
    }
    if !row.needs.is_empty() {
        described.push_str(" — Needs: ");
        described.push_str(&row.needs.join(", "));
    }
    described
}

pub fn row_html(row: &RankRow) -> String {
    let mut html = String::new();
    match row.kind {
        RowKind::App => {
            html.push_str("<span class=\"gb-palette-label\">");
            html.push_str(&escape_html(&row.title));
            html.push_str("</span><span class=\"gb-palette-kind\">App</span>");
        }
        RowKind::Local => {
            let id = row.local_id.as_deref().unwrap_or("");
            html.push_str("<span class=\"gb-palette-label\"><b>");
            html.push_str(&escape_html(&row.title));
            html.push_str("</b><span class=\"gb-palette-app\">");
            html.push_str(&escape_html(&row.app_title));
            html.push_str("</span></span><span class=\"gb-palette-kind\" data-command=\"");
            html.push_str(&escape_html(id));
            html.push_str("\">");
            html.push_str(&escape_html(id));
            html.push_str("</span>");
            if !row.shortcut.is_empty() {
                html.push_str("<kbd class=\"gb-palette-keys\">");
                html.push_str(&escape_html(&row.shortcut));
                html.push_str("</kbd>");
            }
        }
        RowKind::Command => {
            let name = row
                .command
                .as_ref()
                .map(|command| command.name.as_str())
                .unwrap_or("");
            html.push_str("<span class=\"gb-palette-label\"><b>");
            html.push_str(&escape_html(&row.title));
            html.push_str("</b><span class=\"gb-palette-app\">");
            html.push_str(&escape_html(&row.app_title));
            html.push_str("</span></span><span class=\"gb-palette-kind\">");
            html.push_str(&escape_html(name));
            html.push_str("</span>");
        }
    }
    html
}

pub fn group_label(group: &str) -> &'static str {
    match group {
        "application" => "Applications",
        "help" => "Help",
        _ => "Actions",
    }
}

pub fn body_html(rows: &[RankRow], raw_query: &str, app_filter: &str) -> String {
    if rows.is_empty() {
        let reason = describe_empty(raw_query, !app_filter.is_empty());
        return format!(
            "<div class=\"gb-palette-empty\" role=\"status\">{}</div>",
            escape_html(&reason.text)
        );
    }
    let mut html = String::new();
    let mut group = "";
    for row in rows {
        if row.group != group {
            group = row.group;
            html.push_str(&format!(
                "<div class=\"gb-palette-group\">{}</div>",
                group_label(group)
            ));
        }
        html.push_str(&row_html(row));
    }
    html
}
