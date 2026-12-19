//! #4442 — public careers index, closed/status pages and sitemap output.

use botcore::i18n::Locale;

use crate::recruitment_public_shell::{
    escape_html, escape_xml, head, location_display, tr, work_mode_label,
};
use crate::recruitment_store::{self as store, VacancyRow};

pub(crate) fn render_list_page(
    organization: &str,
    vacancies: &[VacancyRow],
    locale: &Locale,
    canonical: &str,
) -> String {
    let title = format!(
        "{} — {}",
        organization,
        tr(locale, "hr-careers-open-positions", "Open positions")
    );
    let description = tr(
        locale,
        "hr-careers-list-description",
        "Open positions available at this organization.",
    );
    let entries = vacancies
        .iter()
        .filter_map(|vacancy| {
            let slug = vacancy.public_slug.as_deref()?;
            let display_location = location_display(locale, vacancy);
            let meta = [
                vacancy.employer.trim().to_string(),
                display_location,
                work_mode_label(locale, &vacancy.work_mode),
            ]
            .into_iter()
            .filter(|value| !value.is_empty())
            .collect::<Vec<_>>()
            .join(" · ");
            Some(format!(
                r#"<li><a href="/careers/{}/{}">{}</a><span class="careers-list-meta">{}</span></li>"#,
                escape_html(organization),
                escape_html(slug),
                escape_html(&vacancy.position),
                escape_html(&meta)
            ))
        })
        .collect::<Vec<_>>()
        .join("\n");
    let body = if entries.is_empty() {
        format!(
            r#"<p>{}</p>"#,
            escape_html(&tr(
                locale,
                "hr-careers-no-openings",
                "No open positions right now."
            ))
        )
    } else {
        format!(r#"<ul class="careers-list">{entries}</ul>"#)
    };
    format!(
        r#"{}<body>
<main class="careers-page">
<header class="careers-header">
<h1>{}</h1>
<p class="careers-employer">{}</p>
</header>
{body}
</main>
</body>
</html>"#,
        head(locale, &title, &description, Some(canonical), false),
        escape_html(&tr(locale, "hr-careers-open-positions", "Open positions")),
        escape_html(organization),
    )
}

pub(crate) fn render_closed_page(locale: &Locale, position: Option<&str>) -> String {
    let title = tr(locale, "hr-careers-closed-title", "Vacancy closed");
    let message = tr(
        locale,
        "hr-careers-closed-message",
        "This vacancy is no longer accepting applications.",
    );
    let position_line = match position {
        Some(value) if !value.trim().is_empty() => format!(
            r#"<p class="careers-employer">{}</p>"#,
            escape_html(value.trim())
        ),
        _ => String::new(),
    };
    format!(
        r#"{}<body>
<main class="careers-page">
<header class="careers-header">
<h1>{}</h1>
{position_line}
</header>
<p>{}</p>
</main>
</body>
</html>"#,
        head(locale, &title, &message, None, true),
        escape_html(&title),
        escape_html(&message),
    )
}

pub(crate) fn render_message_page(title: &str, message: &str, locale: &Locale) -> String {
    format!(
        r#"{}<body>
<main class="careers-page">
<header class="careers-header">
<h1>{}</h1>
</header>
<p>{}</p>
</main>
</body>
</html>"#,
        head(locale, title, message, None, true),
        escape_html(title),
        escape_html(message),
    )
}

pub(crate) fn render_sitemap(urls: &[(String, String)]) -> String {
    let entries = urls
        .iter()
        .map(|(loc, lastmod)| {
            format!(
                "<url><loc>{}</loc><lastmod>{}</lastmod></url>",
                escape_xml(loc),
                escape_xml(lastmod)
            )
        })
        .collect::<Vec<_>>()
        .join("");
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?><urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9">{entries}</urlset>"#
    )
}

pub(crate) fn sitemap_entries(rows: &[VacancyRow], base_url: &str) -> Vec<(String, String)> {
    let base = base_url.trim_end_matches('/');
    rows.iter()
        .filter_map(|row| {
            let path = store::public_url(row)?;
            let lastmod = row
                .published_at
                .as_ref()
                .map(|date| date.format("%Y-%m-%d").to_string())
                .unwrap_or_else(|| row.opened_at.format("%Y-%m-%d").to_string());
            Some((format!("{base}{path}"), lastmod))
        })
        .collect()
}
