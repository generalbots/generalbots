//! Rust port of #3484 signature vector sanitiser, previews and load-order checks.

use regex::Regex;

const MAX_SOURCE_CHARS: usize = 20000;
const MAX_DIMENSION: i64 = 4096;
const ALLOWED: &[&str] = &[
    "svg", "g", "rect", "circle", "ellipse", "line", "polyline", "polygon",
    "path", "text", "tspan", "title", "desc", "defs", "lineargradient",
    "radialgradient", "stop",
];
const FORBIDDEN: &[&str] = &[
    "<script", "<foreignobject", "<iframe", "<embed", "<object", "<style",
    "<link", "<meta", "<image", "<use", "javascript:", "vbscript:", "url(",
    "@import", "data:text/html",
];

pub fn sanitize_signature(source: &str) -> Result<String, String> {
    if source.trim().is_empty() {
        return Err("signature-source-empty".to_string());
    }
    if source.len() > MAX_SOURCE_CHARS {
        return Err("signature-source-too-large".to_string());
    }
    let lower = source.to_lowercase();
    for token in FORBIDDEN {
        if lower.contains(token) {
            return Err("signature-source-active-content".to_string());
        }
    }
    let event_handler = Regex::new(r#"(?:^|[\s"'<])on[a-z]+\s*="#)
        .map_err(|error| error.to_string())?;
    if event_handler.is_match(&lower) {
        return Err("signature-source-active-content".to_string());
    }
    let mut cleaned = source.to_string();
    for tag in ["script", "foreignobject", "iframe", "object", "embed", "style", "image"] {
        let open = format!("<{tag}");
        let close = format!("</{tag}");
        loop {
            let current = cleaned.to_lowercase();
            let start = match current.find(&open) {
                Some(index) => index,
                None => break,
            };
            let end = match current[start..].find(&close) {
                Some(offset) => start + offset,
                None => {
                    cleaned.truncate(start);
                    break;
                }
            };
            let close_end = match cleaned[end..].find('>') {
                Some(offset) => end + offset + 1,
                None => cleaned.len(),
            };
            cleaned = format!("{}{}", &cleaned[..start], &cleaned[close_end..]);
        }
    }
    let tag_re = Regex::new(r"(?i)<\s*/?\s*([a-z][\w:-]*)").map_err(|error| error.to_string())?;
    for capture in tag_re.captures_iter(&cleaned) {
        let name = capture[1]
            .split(':')
            .next()
            .unwrap_or("")
            .to_lowercase();
        if !ALLOWED.contains(&name.as_str()) {
            return Err("signature-source-active-content".to_string());
        }
    }
    let viewbox = Regex::new(r#"(?i)viewbox\s*=\s*"([^"]+)""#).map_err(|error| error.to_string())?;
    if let Some(capture) = viewbox.captures(&cleaned) {
        let numbers: Vec<i64> = capture[1]
            .split(|ch: char| ch.is_whitespace() || ch == ',')
            .filter(|part| !part.is_empty())
            .map(|part| part.parse::<i64>().unwrap_or(0))
            .collect();
        if numbers.len() == 4 && (numbers[2] > MAX_DIMENSION || numbers[3] > MAX_DIMENSION) {
            return Err("signature-source-dimensions".to_string());
        }
    }
    for pattern in [
        r#"(?i)(?:^|[\s"'])width\s*=\s*"(\d+)""#,
        r#"(?i)(?:^|[\s"'])height\s*=\s*"(\d+)""#,
    ] {
        let regex = Regex::new(pattern).map_err(|error| error.to_string())?;
        if let Some(capture) = regex.captures(&cleaned) {
            if capture[1].parse::<i64>().unwrap_or(0) > MAX_DIMENSION {
                return Err("signature-source-dimensions".to_string());
            }
        }
    }
    let href = Regex::new(r#"(?i)(?:href|src)\s*=\s*"([^"]*)""#).map_err(|error| error.to_string())?;
    for capture in href.captures_iter(&cleaned) {
        let url = capture[1].trim().to_lowercase();
        if !url.is_empty()
            && !url.starts_with('#')
            && !(url.starts_with("http:")
                || url.starts_with("https:")
                || url.starts_with("mailto:")
                || url.starts_with("tel:"))
        {
            return Err("signature-source-external-resource".to_string());
        }
    }
    Ok(cleaned)
}

pub fn data_url(markup: &str) -> String {
    format!(
        "data:image/svg+xml;charset=utf-8,{}",
        super::support::encode_uri_component(markup)
    )
}

#[derive(Debug, Clone)]
pub struct DesignLink {
    pub label: String,
    pub href: String,
}

#[derive(Debug, Clone)]
pub struct Design {
    pub layout: String,
    pub accent: String,
    pub background: String,
    pub logo_alt: String,
    pub name: String,
    pub role: String,
    pub email: String,
    pub phone: String,
    pub links: Vec<DesignLink>,
}

fn choose<'a>(value: &'a str, fallback: &'a str) -> &'a str {
    if value.is_empty() { fallback } else { value }
}

pub fn preview_card(design: &Design, logo_data_url: &str) -> String {
    let escape = super::support::escape_html;
    let accent = choose(&design.accent, "#1f2937");
    let mut parts: Vec<String> = Vec::new();
    if !logo_data_url.is_empty() {
        parts.push(format!(
            r#"<img class="signature-preview-logo" alt="{}" src="{}" />"#,
            escape(&design.logo_alt),
            escape(logo_data_url)
        ));
    }
    parts.push(r#"<div class="signature-preview-lines">"#.to_string());
    if !design.name.is_empty() {
        parts.push(format!(
            r#"<strong style="color:{}">{}</strong>"#,
            escape(accent),
            escape(&design.name)
        ));
    }
    for line in [&design.role, &design.email, &design.phone] {
        if !line.is_empty() {
            parts.push(format!("<div>{}</div>", escape(line.as_str())));
        }
    }
    if !design.links.is_empty() {
        let links: Vec<String> = design
            .links
            .iter()
            .map(|link| {
                let label = choose(&link.label, &link.href);
                format!(
                    r#"<a href="{}" style="color:{}">{}</a>"#,
                    escape(&link.href),
                    escape(accent),
                    escape(label)
                )
            })
            .collect();
        parts.push(format!("<div>{}</div>", links.join(" · ")));
    }
    parts.push("</div>".to_string());
    let layout = if design.layout == "inline" { "is-inline" } else { "is-stacked" };
    format!(
        r#"<div class="signature-preview-card {layout}" style="background:{};border-color:{}">{}</div>"#,
        escape(&design.background),
        escape(accent),
        parts.join("")
    )
}

pub fn preview_plain(design: &Design) -> String {
    let escape = super::support::escape_html;
    let mut lines: Vec<String> = [&design.name, &design.role, &design.email, &design.phone]
        .iter()
        .filter(|line| !line.is_empty())
        .map(|line| line.as_str().to_string())
        .collect();
    for link in &design.links {
        if !link.label.is_empty() {
            lines.push(format!("{} <{}>", link.label, link.href));
        } else {
            lines.push(link.href.clone());
        }
    }
    format!(
        r#"<pre class="signature-preview-plain">{}</pre>"#,
        escape(&lines.join("\n"))
    )
}

#[cfg(test)]
mod tests {
    use super::super::support::load;
    use super::*;

    fn assert_rejects(source: &str, message: &str) {
        let error = sanitize_signature(source).err().unwrap_or_default();
        assert!(
            error.starts_with("signature-source-"),
            "{message}: expected signature-source-* error, got {error}"
        );
    }

    #[test]
    fn vector_sanitizer_accepts_restricted_svg_and_rejects_active_content() {
        let vector_source = load("botui/ui/suite/mail/modules/08a_signature_vector.js");
        assert!(vector_source.contains("window.GBSignatureVector"), "GBSignatureVector is exposed");
        assert!(vector_source.contains("sanitize: sanitize"), "sanitize is exposed");

        let restricted = r##"<svg viewBox="0 0 320 80"><rect width="320" height="80" fill="#fff"/><text x="8" y="40">Ana &amp; Co</text></svg>"##;
        let Ok(cleaned) = sanitize_signature(restricted) else {
            assert!(false, "restricted svg allowed");
            return;
        };
        assert!(
            cleaned.starts_with("<svg") && cleaned.contains("Ana"),
            "a restricted vector keeps its drawing and text"
        );
        assert!(
            data_url(&cleaned).starts_with("data:image/svg+xml;charset=utf-8,"),
            "the preview raster source is a data URL, never a public asset"
        );

        assert_rejects(r#"<svg width="10" height="10"><script>x()</script></svg>"#, "scripting is refused");
        assert_rejects(
            r#"<svg width="10" height="10"><image href="https://tracker/x.png"/></svg>"#,
            "external resource loading is refused",
        );
        assert_rejects(
            r#"<svg width="10" height="10"><rect onload="alert(1)"/></svg>"#,
            "event handlers are refused",
        );
        assert_rejects(
            r#"<svg width="99999" height="10"></svg>"#,
            "an excessive width attribute is refused",
        );
        assert_rejects(
            r#"<svg viewBox="0 0 99999 10"></svg>"#,
            "an excessive viewBox is refused",
        );
    }

    #[test]
    fn previews_escape_design_fields_and_links() {
        let preview_source = load("botui/ui/suite/mail/modules/08b_signature_preview.js");
        assert!(
            preview_source.contains("card: card") && preview_source.contains("plain: plain"),
            "GBSignaturePreview exposes card and plain text"
        );
        let design = Design {
            layout: "stacked".to_string(),
            accent: "#1f2937".to_string(),
            background: "#ffffff".to_string(),
            logo_alt: "Ana & Co".to_string(),
            name: "<Ana>".to_string(),
            role: "Operations".to_string(),
            email: "ana@example.com".to_string(),
            phone: "+00".to_string(),
            links: vec![DesignLink {
                label: "Site".to_string(),
                href: "https://example.com".to_string(),
            }],
        };
        let card = preview_card(&design, "data:image/svg+xml,x");
        assert!(
            card.contains("&lt;Ana&gt;") && !card.contains("<Ana>"),
            "the card preview escapes text"
        );
        assert!(
            card.contains(r#"alt="Ana &amp; Co""#),
            "the card preview carries the logo description as alt text"
        );
        assert!(card.contains("is-stacked"), "the card preview honours the layout");
        let plain = preview_plain(&design);
        assert!(
            plain.contains("Site &lt;https://example.com&gt;"),
            "the plain-text preview keeps a usable link alternative"
        );
    }

    #[test]
    fn designer_placeholders_and_load_order_contract() {
        let designer = load("botui/ui/suite/mail/modules/08_signatures.js");
        assert!(
            designer.contains("buildDesign(true, false)")
                && designer.contains("buildDesign(false, true)"),
            "placeholders exist only in the preview path"
        );
        assert!(
            designer.contains("data-gb-signature"),
            "insertion marks the signature so a reply or draft reopen replaces it"
        );
        let mail = load("botui/ui/suite/mail/mail.html");
        let order = [
            "08a_signature_vector.js",
            "08b_signature_preview.js",
            "08_signatures.js",
        ];
        let positions: Vec<Option<usize>> = order.iter().map(|name| mail.find(name)).collect();
        assert!(
            positions.iter().all(|position| position.is_some()),
            "mail.html loads the vector, preview and designer modules"
        );
        let indexes: Vec<usize> = positions.into_iter().flatten().collect();
        assert!(
            indexes.len() == 3 && indexes[0] < indexes[1] && indexes[1] < indexes[2],
            "the vector and preview load before the designer"
        );
    }
}
