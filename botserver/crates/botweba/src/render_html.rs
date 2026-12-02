use super::*;
use crate::escape::{escape_html, safe_resource_url};

/// Renders the shell for one published app page.
///
/// Everything except `content` is user data and is escaped: the app name (which
/// alone was enough for `</title><script>…`), the description, and the
/// meta-tag names/values. `config.scripts` and `config.styles` are filtered
/// through [`safe_resource_url`], so `javascript:`/`data:` entries are dropped
/// instead of becoming executable markup.
///
/// `content` stays raw on purpose — it is the app's HTML — but it is served
/// with [`crate::csp::WEBA_CSP`], which gives the document an opaque origin and
/// refuses inline script, so raw markup can no longer act as the suite (#2124).
pub fn render_html(app: &WebApp, content: &str) -> String {
    let description = app
        .description
        .as_deref()
        .filter(|text| !text.trim().is_empty())
        .filter(|_| !app.config.meta_tags.contains_key("description"))
        .map(|text| {
            format!(
                r#"<meta name="description" content="{}">"#,
                escape_html(text)
            )
        })
        .unwrap_or_else(String::new);

    let meta_tags: String = app
        .config
        .meta_tags
        .iter()
        .map(|(name, value)| {
            format!(
                r#"<meta name="{}" content="{}">"#,
                escape_html(name),
                escape_html(value)
            )
        })
        .collect::<Vec<_>>()
        .join("\n    ");

    let scripts: String = app
        .config
        .scripts
        .iter()
        .filter_map(|script| safe_resource_url(script))
        .map(|script| format!(r#"<script src="{}"></script>"#, escape_html(&script)))
        .collect::<Vec<_>>()
        .join("\n    ");

    let styles: String = app
        .config
        .styles
        .iter()
        .filter_map(|style| safe_resource_url(style))
        .map(|style| format!(r#"<link rel="stylesheet" href="{}">"#, escape_html(&style)))
        .collect::<Vec<_>>()
        .join("\n    ");

    format!(
        r#"<!DOCTYPE html>
<html lang="en">
<head>
    <meta charset="UTF-8">
    <meta name="viewport" content="width=device-width, initial-scale=1.0">
    <title>{title}</title>
    {description}
    {meta_tags}
    {styles}
    <style>
        * {{ margin: 0; padding: 0; box-sizing: border-box; }}
        body {{ font-family: -apple-system, BlinkMacSystemFont, 'Segoe UI', Roboto, sans-serif; }}
    </style>
</head>
<body>
    {content}
    {scripts}
</body>
</html>"#,
        title = escape_html(&app.name),
    )
}
pub fn slugify(s: &str) -> String {
    s.to_lowercase()
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { '-' })
        .collect::<String>()
        .split('-')
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join("-")
}

/// Substitutes the seeded campaign placeholder with the request's campaign.
///
/// The form on a seeded page carries a hidden `campaign` input holding
/// `{{campaign}}`; a visit through `/render/{slug}?utm_campaign=…` fills it so
/// the submission can be attributed to the campaign. Without a campaign the
/// value is empty, and a page without the placeholder is returned unchanged
/// (#3078).
#[must_use]
pub fn apply_campaign(content: &str, campaign: Option<&str>) -> String {
    let value = campaign.map(escape_html).unwrap_or_default();
    content.replace(crate::site_seed::CAMPAIGN_PLACEHOLDER, &value)
}

/// Confirmation shown after the plain-HTML form redirects back to the page.
#[must_use]
pub fn submission_banner() -> &'static str {
    "<p role=\"status\" style=\"max-width:42rem;margin:1.5rem auto 0;padding:0.75rem 1rem;\
border:1px solid #9c9;border-radius:4px;font-family:system-ui,sans-serif;\">\
Thank you — we received your message.</p>"
}
pub fn init() {
    log::info!("WEBA module initialized");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fills_and_clears_the_campaign_placeholder() {
        let page = r#"<input name="campaign" value="{{campaign}}">"#;
        assert!(apply_campaign(page, Some("day-16")).contains(r#"value="day-16""#));
        assert!(apply_campaign(page, None).contains(r#"value="""#));
        assert!(apply_campaign(page, Some("<x>")).contains(r#"value="&lt;x&gt;""#));
    }

    #[test]
    fn leaves_a_page_without_the_placeholder_unchanged() {
        let page = "<p>plain</p>";
        assert_eq!(apply_campaign(page, Some("day-16")), page);
    }
}
