//! Server-rendered "Related" panel — the single HTMX fragment every detail
//! view mounts. One component, no per-app fork: an app only declares the
//! subject (`contact:<id>`, `goal:<id>`, …) and this fragment renders the
//! typed rows the resolver answered.

use super::grammar::LinkKind;
use super::model::RelatedPanel;

/// Escapes text for element content and attribute values. Titles are user
/// data (a contact name, a ticket subject), so the fragment never interpolates
/// them raw.
pub fn escape_html(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for ch in value.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            other => out.push(other),
        }
    }
    out
}

/// Renders the panel for one subject. A subject that could not be read (or
/// does not exist) still renders a stable, labelled empty state: the caller
/// typed the link and must not get a broken window or an error page.
pub fn render_panel(panel: &RelatedPanel) -> String {
    let subject = escape_html(&panel.subject);
    let mut html = open_section(Some(&subject));
    html.push_str(
        "<h3 class=\"gb-related-title\" data-i18n=\"links-related-title\">Related</h3>",
    );
    if let Some(title) = panel.title.as_deref().filter(|title| !title.trim().is_empty()) {
        html.push_str(&format!(
            "<p class=\"gb-related-subject\">{}</p>",
            escape_html(title)
        ));
    }

    if !panel.found || panel.rows.is_empty() {
        html.push_str(EMPTY_STATE);
        html.push_str("</section>");
        return html;
    }

    let total = panel.rows.len();
    html.push_str("<p class=\"gb-related-summary\">");
    html.push_str(&format!(
        "<span class=\"gb-related-total\" data-gb-total=\"{total}\">{total}</span>"
    ));
    html.push_str(" <span data-i18n=\"links-related-items\">linked records</span></p>");
    // Per-kind count badges ("3 goals · 2 contacts"): translated app labels,
    // so the empty plural of a kind never has to be authored per locale.
    html.push_str("<p class=\"gb-related-counts\">");
    for (kind, count) in &panel.counts {
        let Some(parsed) = LinkKind::from_name(kind) else {
            continue;
        };
        let label = parsed.title_key();
        html.push_str(&format!(
            "<span class=\"gb-related-count\" data-gb-kind=\"{kind}\">\
             <span data-i18n=\"{label}\">{app}</span> <b>{count}</b></span>",
            kind = escape_html(kind),
            label = escape_html(label),
            app = escape_html(parsed.app()),
            count = count
        ));
    }
    html.push_str("</p>");
    html.push_str("<ul class=\"gb-related-list\" role=\"list\">");
    for row in &panel.rows {
        html.push_str("<li class=\"gb-related-item\">");
        html.push_str(&format!(
            "<button type=\"button\" class=\"gb-related-chip\" data-gb-link=\"{link}\" \
             data-gb-app=\"{app}\" data-gb-kind=\"{kind}\" title=\"{title}\">",
            link = escape_html(&row.link),
            app = escape_html(row.app),
            kind = escape_html(row.kind),
            title = escape_html(&row.title),
        ));
        html.push_str(&format!(
            "<span class=\"gb-related-chip-title\">{}</span>",
            escape_html(&row.title)
        ));
        html.push_str(&format!(
            "<span class=\"gb-related-chip-app\" data-i18n=\"{}\">{}</span>",
            escape_html(row.app_title_key),
            escape_html(row.app)
        ));
        html.push_str("</button></li>");
    }
    html.push_str("</ul></section>");
    html
}

const EMPTY_STATE: &str = "<p class=\"gb-related-empty\" data-i18n=\"links-related-empty\">\
                           Nothing linked yet.</p>";

fn open_section(subject: Option<&str>) -> String {
    match subject {
        Some(subject) => format!(
            "<section class=\"gb-related\" role=\"region\" aria-live=\"polite\" \
             aria-atomic=\"true\" data-gb-related-panel data-subject=\"{subject}\">"
        ),
        None => "<section class=\"gb-related\" role=\"region\" aria-live=\"polite\" \
                 aria-atomic=\"true\" data-gb-related-panel>"
            .to_string(),
    }
}

/// The empty state used when there is no parsable subject at all.
pub fn render_placeholder() -> String {
    let mut html = open_section(None);
    html.push_str("<h3 class=\"gb-related-title\" data-i18n=\"links-related-title\">Related</h3>");
    html.push_str(EMPTY_STATE);
    html.push_str("</section>");
    html
}

#[cfg(test)]
#[path = "html_tests.rs"]
mod html_tests;
