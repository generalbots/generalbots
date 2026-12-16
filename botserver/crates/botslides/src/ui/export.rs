use crate::identity::{first_family, DEFAULT_INK, DEFAULT_SURFACE, DEFAULT_TEXT};
use crate::types::{Presentation, PresentationTheme, Slide, TableData};
use crate::ui_fragments::sidebars::css_color;

fn table_html(data: &TableData, theme: &PresentationTheme) -> String {
    // The table follows the deck theme, so a generated deck exports in the same
    // colours and typeface it was designed with (#3169).
    let mut html = format!(
        r#"<table style="border-collapse:collapse;width:100%;height:100%;font-size:12px;font-family:{};color:{};background:{};">"#,
        first_family(&theme.fonts.body),
        theme.colors.text,
        theme.colors.background
    );
    for (row_index, row) in data.cells.iter().enumerate() {
        html.push_str("<tr>");
        for cell in row {
            let tag = if row_index == 0 { "th" } else { "td" };
            let span = format!(
                "{}{}",
                if cell.colspan > 1 {
                    format!(" colspan=\"{}\"", cell.colspan)
                } else {
                    String::new()
                },
                if cell.rowspan > 1 {
                    format!(" rowspan=\"{}\"", cell.rowspan)
                } else {
                    String::new()
                }
            );
            html.push_str(&format!(
                r#"<{tag}{span} style="border:1px solid {};padding:3px 6px;text-align:left;">{}</{tag}>"#,
                theme.colors.text_light,
                xml_escape(&cell.content)
            ));
        }
        html.push_str("</tr>");
    }
    html.push_str("</table>");
    html
}

pub fn export_to_html(presentation: &Presentation) -> String {
    let mut html = String::from(
        r#"<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="UTF-8">
<meta name="viewport" content="width=device-width, initial-scale=1.0">
<title>"#,
    );
    html.push_str(&xml_escape(&presentation.name));
    // The body carries the deck's own typeface and background, taken from the
    // theme the deck was generated with (#3169).
    html.push_str(&format!(
        r#"</title>
<style>
* {{ margin: 0; padding: 0; box-sizing: border-box; }}
body {{ font-family: {}, sans-serif; background: {}; }}
.slide {{ width: 960px; height: 540px; margin: 20px auto; position: relative; overflow: hidden; box-shadow: 0 4px 20px rgba(0,0,0,0.3); }}
.element {{ position: absolute; }}
.element-text {{ white-space: pre-wrap; }}
</style>
</head>
<body>
"#,
        first_family(&presentation.theme.fonts.body),
        presentation.theme.colors.background
    ));

    for slide in &presentation.slides {
        let bg_css = crate::ui_fragments::sidebars::slide_background_css(
            slide,
            &presentation.theme.colors.background,
        );
        // A poster page is a print sheet; the exported page carries its own size
        // so the printed sheet keeps the 1:√2 aspect ratio (#3095). Imported
        // decks keep their authored PowerPoint page size (#4192).
        let page = crate::layouts::page_for_slide_in(presentation, slide);
        html.push_str(&format!(
            r#" <div class="slide" style="background-color: {}; background: {}; width: {}px; height: {}px;">
"#,
            xml_escape(slide.background.color.as_deref().unwrap_or(&presentation.theme.colors.background)),
            xml_escape(&bg_css),
            page.width,
            page.height
        ));

        for element in &slide.elements {
            let mut style = format!(
                "left: {}px; top: {}px; width: {}px; height: {}px;",
                element.x, element.y, element.width, element.height
            );
            if element.rotation != 0.0 {
                style.push_str(&format!(
                    " transform: rotate({}deg); transform-origin: center center;",
                    element.rotation
                ));
            }
            if element.z_index != 0 {
                style.push_str(&format!(" z-index: {};", element.z_index));
            }
            if let Some(opacity) = element.style.opacity {
                style.push_str(&format!(" opacity: {};", opacity.clamp(0.0, 1.0)));
            }
            let kind = element.element_type.as_str();
            let content = match kind {
                "table" => match element
                    .content
                    .table_data
                    .as_ref()
                    .map(|data| table_html(data, &presentation.theme))
                    .or_else(|| element.content.html.clone())
                    .or_else(|| element.content.text.clone())
                {
                    Some(content) => content,
                    None => String::new(),
                },
                "chart" => match element
                    .content
                    .chart_data
                    .as_ref()
                    .map(|data| {
                        crate::ui_fragments::sidebars::render_chart_html(
                            element.content.text.as_deref().unwrap_or(""),
                            data,
                        )
                    })
                    .or_else(|| element.content.html.clone())
                    .or_else(|| element.content.text.clone())
                {
                    Some(content) => content,
                    None => String::new(),
                },
                "image" => {
                    // #4193 — imported pictures live in `content.src`; the old
                    // writer fell through to html/text and emitted an empty box.
                    match element.content.src.as_deref() {
                        Some(src) if !src.is_empty() => format!(
                            r#"<img src="{}" alt="" style="width:100%;height:100%;object-fit:contain;display:block;"/>"#,
                            xml_escape(src)
                        ),
                        _ => String::new(),
                    }
                }
                "shape" => {
                    let shape_type = element
                        .content
                        .shape_type
                        .as_deref()
                        .unwrap_or("rectangle");
                    let fill = css_color(element.style.fill.as_deref(), "transparent");
                    style.push_str(&format!(" background: {fill};"));
                    if let Some(stroke) = element.style.stroke.as_deref() {
                        let width = element.style.stroke_width.unwrap_or(1.0);
                        let stroke_color = css_color(Some(stroke), "transparent");
                        style.push_str(&format!(" border: {width}px solid {stroke_color};"));
                    }
                    match shape_type {
                        "circle" | "ellipse" | "oval" => style.push_str(" border-radius: 50%;"),
                        "rounded" | "roundrect" | "roundRect" => {
                            let radius = element.style.border_radius.unwrap_or(12.0);
                            style.push_str(&format!(" border-radius: {radius}px;"));
                        }
                        "triangle" => {
                            style.push_str(" clip-path: polygon(50% 0%, 0% 100%, 100% 100%);")
                        }
                        "diamond" => style.push_str(
                            " clip-path: polygon(50% 0%, 100% 50%, 50% 100%, 0% 50%);",
                        ),
                        "line" => {
                            style.push_str(" background: transparent; border-top: 1px solid currentColor;")
                        }
                        _ => {
                            if let Some(radius) = element.style.border_radius {
                                style.push_str(&format!(" border-radius: {radius}px;"));
                            }
                        }
                    }
                    element
                        .content
                        .text
                        .as_deref()
                        .map(xml_escape)
                        .unwrap_or_default()
                }
                _ => {
                    let color =
                        css_color(element.style.color.as_deref(), DEFAULT_INK);
                    style.push_str(&format!(
                        " color: {}; font-size: {}px;",
                        color,
                        element.style.font_size.unwrap_or(18.0)
                    ));
                    if let Some(family) = element.style.font_family.as_deref() {
                        if !family.trim().is_empty() {
                            style.push_str(&format!(" font-family: {};", family));
                        }
                    }
                    if let Some(weight) = element.style.font_weight.as_deref() {
                        if !weight.is_empty() {
                            style.push_str(&format!(" font-weight: {};", weight));
                        }
                    }
                    if let Some(font_style) = element.style.font_style.as_deref() {
                        if !font_style.is_empty() {
                            style.push_str(&format!(" font-style: {};", font_style));
                        }
                    }
                    if let Some(align) = element.style.text_align.as_deref() {
                        if !align.is_empty() {
                            style.push_str(&format!(" text-align: {};", align));
                        }
                    }
                    if let Some(line_height) = element.style.line_height {
                        style.push_str(&format!(" line-height: {};", line_height));
                    }
                    style.push_str(" white-space: pre-wrap; overflow: hidden;");
                    match element.content.html.as_deref() {
                        Some(html) if !html.is_empty() => html.to_string(),
                        _ => element
                            .content
                            .text
                            .as_deref()
                            .map(xml_escape)
                            .unwrap_or_default(),
                    }
                }
            };

            html.push_str(&format!(
                r#" <div class="element element-{}" style="{}">{}</div>
"#,
                kind, style, content
            ));
        }

        if let Some(media) = &slide.media {
            for item in media {
                if item.media_type != "image" {
                    continue;
                }
                html.push_str(&format!(
                    r#" <img class="element" src="{}" alt="" style="left:{}px;top:{}px;width:{}px;height:{}px;object-fit:contain;"/>
"#,
                    xml_escape(&item.src), item.x, item.y, item.width, item.height
                ));
            }
        }

        html.push_str(" </div>\n");
    }

    html.push_str("</body>\n</html>");
    html
}

pub fn export_to_svg(slide: &Slide, width: u32, height: u32) -> String {
    let mut svg = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<svg xmlns="http://www.w3.org/2000/svg" width="{}" height="{}" viewBox="0 0 {} {}">
"#,
        width, height, width, height
    );

    let bg_color = slide.background.color.as_deref().unwrap_or(DEFAULT_SURFACE);
    svg.push_str(&format!(
        r#" <rect width="100%" height="100%" fill="{}"/>
"#,
        bg_color
    ));

    for element in &slide.elements {
        match element.element_type.as_str() {
            "text" => {
                let text = element.content.text.as_deref().unwrap_or("");
                let font_size = element.style.font_size.unwrap_or(18.0);
                let color = element.style.color.as_deref().unwrap_or(DEFAULT_INK);
                let font_family = crate::identity::ppt_font(element.style.font_family.as_deref());
                let font_weight = element.style.font_weight.as_deref().unwrap_or("normal");

                svg.push_str(&format!(
                    r#" <text x="{}" y="{}" font-family="{}" font-size="{}" font-weight="{}" fill="{}">{}</text>
"#,
                    element.x,
                    element.y + font_size,
                    font_family,
                    font_size,
                    font_weight,
                    color,
                    xml_escape(text)
                ));
            }
            "shape" => {
                let shape_type = element.content.shape_type.as_deref().unwrap_or("rectangle");
                let fill = element.style.fill.as_deref().unwrap_or("#cccccc");
                let stroke = element.style.stroke.as_deref().unwrap_or("none");
                let stroke_width = element.style.stroke_width.unwrap_or(1.0);

                match shape_type {
                    "rectangle" | "rect" => {
                        let rx = element.style.border_radius.unwrap_or(0.0);
                        svg.push_str(&format!(
                            r#" <rect x="{}" y="{}" width="{}" height="{}" rx="{}" fill="{}" stroke="{}" stroke-width="{}"/>
"#,
                            element.x, element.y, element.width, element.height, rx, fill, stroke, stroke_width
                        ));
                    }
                    "circle" | "ellipse" => {
                        let cx = element.x + element.width / 2.0;
                        let cy = element.y + element.height / 2.0;
                        let rx = element.width / 2.0;
                        let ry = element.height / 2.0;
                        svg.push_str(&format!(
                            r#" <ellipse cx="{}" cy="{}" rx="{}" ry="{}" fill="{}" stroke="{}" stroke-width="{}"/>
"#,
                            cx, cy, rx, ry, fill, stroke, stroke_width
                        ));
                    }
                    "line" => {
                        svg.push_str(&format!(
                            r#" <line x1="{}" y1="{}" x2="{}" y2="{}" fill="{}" stroke="{}" stroke-width="{}"/>
"#,
                            element.x, element.y, element.x + element.width, element.y + element.height, fill, stroke, stroke_width
                        ));
                    }
                    "triangle" => {
                        let x1 = element.x + element.width / 2.0;
                        let y1 = element.y;
                        let x2 = element.x;
                        let y2 = element.y + element.height;
                        let x3 = element.x + element.width;
                        let y3 = element.y + element.height;
                        svg.push_str(&format!(
                            r#" <polygon points="{},{} {},{} {},{}" fill="{}" stroke="{}" stroke-width="{}"/>
"#,
                            x1, y1, x2, y2, x3, y3, fill, stroke, stroke_width
                        ));
                    }
                    _ => {}
                }
            }
            "table" => {
                if let Some(data) = &element.content.table_data {
                    let mut line_y = element.y + 16.0;
                    for row in data.cells.iter().take(24) {
                        let line = row
                            .iter()
                            .map(|cell| cell.content.clone())
                            .collect::<Vec<_>>()
                            .join(" | ");
                        svg.push_str(&format!(
                            r##" <text x="{}" y="{}" font-family="{}" font-size="12" fill="{}">{}</text>
"##,
                            element.x,
                            line_y,
                            crate::identity::ppt_font(element.style.font_family.as_deref()),
                            element.style.color.as_deref().unwrap_or(DEFAULT_TEXT),
                            xml_escape(&line)
                        ));
                        line_y += 16.0;
                    }
                }
            }
            "chart" => {
                if let Some(data) = &element.content.chart_data {
                    let title = element.content.text.as_deref().unwrap_or("");
                    svg.push_str(&format!(
                        r##" <text x="{}" y="{}" font-family="{}" font-size="14" font-weight="bold" fill="{}">{}</text>
"##,
                        element.x,
                        element.y + 16.0,
                        crate::identity::ppt_font(element.style.font_family.as_deref()),
                        element.style.color.as_deref().unwrap_or(DEFAULT_INK),
                        xml_escape(title)
                    ));
                    let values = match data.datasets.first() {
                        Some(dataset) => dataset.data.clone(),
                        None => Vec::new(),
                    };
                    let mut line_y = element.y + 36.0;
                    for (index, value) in values.iter().enumerate().take(12) {
                        let label = match data.labels.get(index) {
                            Some(label) => label.clone(),
                            None => String::new(),
                        };
                        svg.push_str(&format!(
                            r##" <text x="{}" y="{}" font-family="{}" font-size="12" fill="{}">{}: {}</text>
"##,
                            element.x,
                            line_y,
                            crate::identity::ppt_font(element.style.font_family.as_deref()),
                            element.style.color.as_deref().unwrap_or(DEFAULT_TEXT),
                            xml_escape(&label),
                            value
                        ));
                        line_y += 16.0;
                    }
                }
            }
            "image" => {
                if let Some(ref src) = element.content.src {
                    svg.push_str(&format!(
                        r#" <image x="{}" y="{}" width="{}" height="{}" href="{}"/>
"#,
                        element.x,
                        element.y,
                        element.width,
                        element.height,
                        xml_escape(src)
                    ));
                }
            }
            _ => {}
        }
    }

    if let Some(media) = &slide.media {
        for item in media {
            if item.media_type == "image" {
                svg.push_str(&format!(
                    r#" <image x="{}" y="{}" width="{}" height="{}" href="{}"/>
"#,
                    item.x,
                    item.y,
                    item.width,
                    item.height,
                    xml_escape(&item.src)
                ));
            }
        }
    }

    svg.push_str("</svg>");
    svg
}

pub(super) fn xml_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

/// A slide rasterised as a real PNG (see [`crate::ui::png`]).
///
/// This used to return the SVG bytes under a PNG name; the rasteriser keeps the
/// exported file openable as an image (#3095).
pub use super::png::export_slide_to_png;

pub fn export_to_json(presentation: &Presentation) -> String {
    match serde_json::to_string_pretty(presentation) {
        Ok(json) => json,
        Err(e) => {
            log::warn!("slides JSON export failed: {e}");
            String::new()
        }
    }
}

pub fn export_to_markdown(presentation: &Presentation) -> String {
    let mut md = format!("# {}\n\n", presentation.name);

    for (idx, slide) in presentation.slides.iter().enumerate() {
        md.push_str(&format!("---\n\n## Slide {}\n\n", idx + 1));

        for element in &slide.elements {
            if element.element_type == "text" {
                if let Some(ref text) = element.content.text {
                    let font_size = element.style.font_size.unwrap_or(18.0);
                    if font_size >= 32.0 {
                        md.push_str(&format!("### {}\n\n", text));
                    } else {
                        md.push_str(&format!("{}\n\n", text));
                    }
                }
            } else if element.element_type == "image" {
                if let Some(ref src) = element.content.src {
                    if !src.is_empty() {
                        md.push_str(&format!("![Image]({})\n\n", src));
                    }
                }
            }
        }

        if let Some(ref notes) = slide.notes {
            md.push_str(&format!("**Speaker Notes:**\n{}\n\n", notes));
        }
    }

    md
}

#[path = "export_pdf.rs"]
mod export_pdf;
pub use export_pdf::export_to_pdf;

#[cfg(test)]
#[path = "export_tests.rs"]
mod export_tests;
