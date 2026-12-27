use super::support::{matches, regex, require_text, suite};

#[derive(Clone, Debug, PartialEq)]
struct PageRule {
    name: String,
    width: Option<f64>,
    height: Option<f64>,
}

fn format_num(value: f64) -> String {
    if value.fract() == 0.0 {
        format!("{}", value as i64)
    } else {
        format!("{value}")
    }
}

fn clean(value: f64) -> String {
    let rounded = (value * 100.0).round() / 100.0;
    format_num(rounded).replace('.', "-")
}

fn page_name(width: f64, height: f64) -> String {
    format!("gb-slide-{}x{}", clean(width), clean(height))
}

fn style_pixels(style: &str, property: &str) -> Option<f64> {
    let pattern = format!(
        r"(?i)(?:^|;)\s*{}\s*:\s*([0-9]*\.?[0-9]+)\s*px",
        regex::escape(property)
    );
    regex(&pattern)
        .captures(style)
        .and_then(|caps| caps.get(1))
        .and_then(|value| value.as_str().parse::<f64>().ok())
}

fn build_document(html: &str) -> String {
    let div_re = regex(r"(?i)<div\b([^>]*)>");
    let class_re = regex(r#"(?i)\bclass\s*=\s*["'][^"']*\bslide\b[^"']*["']"#);
    let style_re = regex(r#"(?i)\bstyle\s*=\s*["']([^"']*)["']"#);
    let mut pages: Vec<(String, f64, f64)> = Vec::new();
    let with_page = div_re
        .replace_all(html, |caps: &regex::Captures<'_>| -> String {
            let whole = caps.get(0).map(|m| m.as_str()).unwrap_or("");
            let attrs = caps.get(1).map(|m| m.as_str()).unwrap_or("");
            if !class_re.is_match(attrs) {
                return whole.to_string();
            }
            let Some(style_caps) = style_re.captures(attrs) else {
                return whole.to_string();
            };
            let style_match = style_caps.get(0).map(|m| m.as_str()).unwrap_or("");
            let style = style_caps.get(1).map(|m| m.as_str()).unwrap_or("");
            let width = style_pixels(style, "width").unwrap_or(0.0);
            let height = style_pixels(style, "height").unwrap_or(0.0);
            if !(width > 0.0) || !(height > 0.0) {
                return whole.to_string();
            }
            let name = page_name(width, height);
            if !pages.iter().any(|page| page.0 == name) {
                pages.push((name.clone(), width, height));
            }
            let trimmed = style.trim_end().trim_end_matches(';').trim_end();
            let next_style = format!("{trimmed}; page: {name};");
            let replacement = format!(r#"style="{next_style}""#);
            whole.replacen(style_match, &replacement, 1)
        })
        .to_string();

    let mut page_rules = String::new();
    for (name, width, height) in &pages {
        page_rules.push_str(&format!(
            "@page {name} {{ size: {}px {}px; margin: 0; }}",
            format_num(*width),
            format_num(*height)
        ));
    }
    if pages.len() == 1 {
        let (_, width, height) = &pages[0];
        page_rules = format!(
            "@page {{ size: {}px {}px; margin: 0; }}{page_rules}",
            format_num(*width),
            format_num(*height)
        );
    }
    let print_css = format!(
        "<style>{page_rules}html,body{{margin:0!important;padding:0!important;background:var(--id-surface-solid,#fff)!important;}}@media print{{.slide{{margin:0!important;box-shadow:none!important;break-inside:avoid;page-break-inside:avoid;overflow:hidden;}}.slide + .slide{{break-before:page;page-break-before:always;}}}}</style>"
    );
    let head_re = regex(r"(?i)</head>");
    if head_re.is_match(&with_page) {
        head_re
            .replace(&with_page, |_: &regex::Captures<'_>| {
                format!("{print_css}</head>")
            })
            .to_string()
    } else {
        format!("{print_css}{with_page}")
    }
}

fn server_html(slide_tags: &[String]) -> String {
    vec![
        "<!DOCTYPE html>".to_string(),
        "<html lang=\"en\">".to_string(),
        "<head><meta charset=\"UTF-8\"><title>Deck</title></head>".to_string(),
        "<body>".to_string(),
        slide_tags.join("\n"),
        "</body>".to_string(),
        "</html>".to_string(),
    ]
    .join("\n")
}

fn slide_tag(width: i64, height: i64, text: &str) -> String {
    format!(
        "<div class=\"slide\" style=\"background-color: #ffffff; width: {width}px; height: {height}px;\"><div class=\"element element-text\">{text}</div></div>"
    )
}

fn slides_in(html: &str) -> Vec<String> {
    regex(r#"(?i)<div\b[^>]*\bclass=["'][^"']*\bslide\b[^"']*["'][^>]*>"#)
        .find_iter(html)
        .map(|m| m.as_str().to_string())
        .collect()
}

fn page_rules_in(html: &str) -> Vec<PageRule> {
    let page_re = regex(r"@page(?:\s+([A-Za-z0-9_-]+))?\s*\{([^}]*)\}");
    let size_re = regex(r"(?i)size\s*:\s*([0-9.]+)px\s+([0-9.]+)px");
    page_re
        .captures_iter(html)
        .map(|caps| {
            let name = caps.get(1).map(|m| m.as_str().to_string()).unwrap_or_default();
            let body = caps.get(2).map(|m| m.as_str()).unwrap_or("");
            let size = size_re.captures(body);
            PageRule {
                name,
                width: size
                    .as_ref()
                    .and_then(|caps| caps.get(1))
                    .and_then(|m| m.as_str().parse::<f64>().ok()),
                height: size
                    .as_ref()
                    .and_then(|caps| caps.get(2))
                    .and_then(|m| m.as_str().parse::<f64>().ok()),
            }
        })
        .collect()
}

fn page_of(slide: &str) -> String {
    regex(r"(?i)\bpage\s*:\s*([A-Za-z0-9_-]+)")
        .captures(slide)
        .and_then(|caps| caps.get(1))
        .map(|m| m.as_str().to_string())
        .unwrap_or_default()
}

fn named_rule(html: &str, name: &str) -> Vec<PageRule> {
    page_rules_in(html)
        .into_iter()
        .filter(|rule| rule.name == name)
        .collect()
}

fn print_slides(slide_tags: &[String]) -> String {
    let source = suite("slides/modules/08_toolbar.js");
    require_text(&source, "fetch(\"/api/slides/export\"", "PDF asks server for HTML once");
    require_text(&source, "gbSlidesExportBody(deckId, \"html\", revision)", "prints HTML export");
    require_text(&source, "window.GBSlidesPrint.buildDocument(html)", "builds print document");
    require_text(&source, "gbPrintHtml(documentHtml)", "print helper receives document");
    build_document(&server_html(slide_tags))
}

#[test]
fn portrait_slide_is_one_portrait_page() {
    let width = 960.0;
    let height = 1358.0;
    let doc = print_slides(&[slide_tag(960, 1358, "START marker ... END marker")]);
    let slides = slides_in(&doc);
    assert_eq!(slides.len(), 1, "portrait poster stays one slide element");
    let name = page_of(&slides[0]);
    assert_eq!(name, "gb-slide-960x1358", "slide pinned to own page name");
    let rules = named_rule(&doc, &name);
    assert_eq!(rules.len(), 1, "portrait slide has one named page rule");
    let rule = &rules[0];
    assert_eq!(rule.width, Some(width));
    assert_eq!(rule.height, Some(height));
    assert!(rule.height.unwrap_or(0.0) > rule.width.unwrap_or(0.0), "page is portrait");
    let ratio = rule.width.unwrap_or(0.0) / rule.height.unwrap_or(1.0);
    assert!((ratio - width / height).abs() < 1e-12, "identical aspect ratio");
    assert!(!doc.contains("960px 540px"), "portrait never gets landscape page size");
    assert!(matches(&doc, r"(?i)break-inside\s*:\s*avoid"), "slide never split inside page");
    assert!(
        !doc.contains("break-after:page") && !doc.contains("page-break-after:always"),
        "no forced break after last slide"
    );
}

#[test]
fn landscape_slide_is_one_landscape_page() {
    let width = 960.0;
    let height = 540.0;
    let doc = print_slides(&[slide_tag(960, 540, "Landscape slide")]);
    let slides = slides_in(&doc);
    assert_eq!(slides.len(), 1, "landscape slide stays one slide element");
    let name = page_of(&slides[0]);
    assert_eq!(name, "gb-slide-960x540", "landscape slide pinned to own page name");
    let rules = named_rule(&doc, &name);
    assert_eq!(rules.len(), 1, "landscape slide has one named page rule");
    let rule = &rules[0];
    assert_eq!(rule.width, Some(width));
    assert_eq!(rule.height, Some(height));
    assert!(rule.width.unwrap_or(0.0) > rule.height.unwrap_or(0.0), "page is landscape");
    let ratio = rule.width.unwrap_or(0.0) / rule.height.unwrap_or(1.0);
    assert!((ratio - width / height).abs() < 1e-12, "identical aspect ratio");
    assert!(!doc.contains("960px 1358px"), "landscape never gets portrait page size");
}

#[test]
fn mixed_deck_keeps_one_page_per_slide() {
    let doc = print_slides(&[
        slide_tag(960, 1358, "Poster"),
        slide_tag(960, 540, "Wide"),
    ]);
    let slides = slides_in(&doc);
    assert_eq!(slides.len(), 2, "both slides reach print document");
    assert_eq!(page_of(&slides[0]), "gb-slide-960x1358", "portrait keeps its page");
    assert_eq!(page_of(&slides[1]), "gb-slide-960x540", "landscape keeps its page");
    assert_eq!(named_rule(&doc, "gb-slide-960x1358").len(), 1);
    assert_eq!(named_rule(&doc, "gb-slide-960x540").len(), 1);
    assert!(
        matches(
            &doc,
            r"(?i)\.slide\s*\+\s*\.slide\s*\{[^}]*break-before\s*:\s*page"
        ),
        "page break separates slides instead of splitting a slide"
    );
    assert!(
        !doc.contains("break-after:page") && !doc.contains("page-break-after:always"),
        "mixed deck does not force trailing blank page"
    );
}

#[test]
fn source_reads_logical_slide_geometry() {
    let source = suite("slides/modules/08_toolbar.js");
    assert!(!source.contains("@page{size:960px 540px"), "fixed landscape rule gone");
    require_text(&source, "GBSlidesPrint", "print document builder exposed");
    require_text(&source, r#"gbSlideStylePixels(style, "width")"#, "reads logical width");
    require_text(&source, r#"gbSlideStylePixels(style, "height")"#, "reads logical height");
    require_text(&source, "page: ", "each slide assigned named page");
}
