use crate::identity::{DEFAULT_INK, DEFAULT_SURFACE, DEFAULT_TEXT};
use crate::types::{Presentation, PresentationTheme, Slide, SlideElement, TableData};
use crate::ui_fragments::sidebars::css_color;

/// A CSS-safe font stack: keeps the authored family and adds local metric
/// fallbacks such as `Arial → Liberation Sans` (#4186).
fn css_font_family(value: &str) -> String {
    crate::identity::css_font_stack(Some(value))
}

fn push_text_style(style: &mut String, element: &SlideElement, fallback_ink: &str) {
    let color = css_color(element.style.color.as_deref(), fallback_ink);
    style.push_str(&format!(
        " color: {}; font-size: {}px;",
        color,
        element
            .style
            .font_size
            .filter(|value| value.is_finite() && *value > 0.0)
            .unwrap_or(18.0)
    ));
    if let Some(family) = element.style.font_family.as_deref() {
        if !family.trim().is_empty() {
            style.push_str(&format!(" font-family: {};", css_font_family(family)));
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
    if let Some(line_height) = element
        .style
        .line_height
        .filter(|value| value.is_finite())
    {
        style.push_str(&format!(" line-height: {};", line_height));
    }
}

fn table_html(data: &TableData, theme: &PresentationTheme) -> String {
    // The table follows the deck theme, so a generated deck exports in the same
    // colours and typeface it was designed with (#3169).
    let font = xml_escape(&css_font_family(&theme.fonts.body));
    let text_color = css_color(Some(&theme.colors.text), DEFAULT_INK);
    let background = css_color(Some(&theme.colors.background), DEFAULT_SURFACE);
    let border = css_color(Some(&theme.colors.text_light), DEFAULT_TEXT);
    let mut html = format!(
        r#"<table style="border-collapse:collapse;width:100%;height:100%;font-size:12px;font-family:{};color:{};background:{};">"#,
        font, text_color, background
    );
    let row_count = data.cells.len();
    let max_cols = data
        .cols
        .max(data.cells.iter().map(Vec::len).max().unwrap_or(0));
    let mut covered = vec![vec![false; max_cols]; row_count];
    for (row_index, row) in data.cells.iter().enumerate() {
        html.push_str("<tr>");
        for (col_index, cell) in row.iter().enumerate() {
            if col_index >= max_cols {
                break;
            }
            if covered[row_index][col_index] {
                continue;
            }
            // A merged cell is stored once with its span; the grid slots it
            // occupies still exist as continuation cells. Skip those slots so
            // the HTML table never grows an extra column per merge.
            let colspan = cell
                .colspan
                .max(1)
                .min(max_cols.saturating_sub(col_index).max(1));
            let rowspan = cell
                .rowspan
                .max(1)
                .min(row_count.saturating_sub(row_index).max(1));
            for covered_row in covered.iter_mut().skip(row_index).take(rowspan) {
                for slot in covered_row.iter_mut().skip(col_index).take(colspan) {
                    *slot = true;
                }
            }
            let tag = if row_index == 0 { "th" } else { "td" };
            let span = format!(
                "{}{}",
                if colspan > 1 {
                    format!(" colspan=\"{}\"", colspan)
                } else {
                    String::new()
                },
                if rowspan > 1 {
                    format!(" rowspan=\"{}\"", rowspan)
                } else {
                    String::new()
                }
            );
            let style = cell_style_css(cell, theme, &text_color, &border);
            html.push_str(&format!(
                r#"<{tag}{span} style="{}">{}</{tag}>"#,
                xml_escape(&style),
                xml_escape(&cell.content)
            ));
        }
        html.push_str("</tr>");
    }
    html.push_str("</table>");
    html
}

fn cell_style_css(
    cell: &crate::types::TableCell,
    theme: &PresentationTheme,
    text_color: &str,
    border: &str,
) -> String {
    let fallback_ink = css_color(Some(&theme.colors.text), DEFAULT_INK);
    let border_color = cell
        .style
        .as_ref()
        .and_then(|style| style.stroke.as_deref())
        .map(|stroke| css_color(Some(stroke), border))
        .unwrap_or_else(|| border.to_string());
    let border_width = cell
        .style
        .as_ref()
        .and_then(|style| style.stroke_width)
        .filter(|value| value.is_finite() && *value > 0.0)
        .map(|value| value.clamp(0.5, 12.0))
        .unwrap_or(1.0);
    let mut style = format!(
        "border:{border_width}px solid {border_color};padding:3px 6px;text-align:left;white-space:pre-wrap;overflow-wrap:break-word;color:{};",
        css_color(Some(text_color), &fallback_ink)
    );
    let Some(cell_style) = cell.style.as_ref() else {
        return style;
    };
    if let Some(fill) = cell_style.fill.as_deref() {
        style.push_str(&format!(
            "background:{};",
            css_color(Some(fill), "transparent")
        ));
    }
    if let Some(color) = cell_style.color.as_deref() {
        style.push_str(&format!(
            "color:{};",
            css_color(Some(color), &fallback_ink)
        ));
    }
    if let Some(size) = cell_style
        .font_size
        .filter(|value| value.is_finite() && *value > 0.0)
    {
        style.push_str(&format!("font-size:{}px;", size.clamp(1.0, 400.0)));
    }
    if let Some(family) = cell_style.font_family.as_deref() {
        if !family.trim().is_empty() {
            style.push_str(&format!(
                "font-family:{};",
                css_font_family(family)
            ));
        }
    }
    if let Some(weight) = cell_style.font_weight.as_deref() {
        if matches!(weight, "normal" | "bold" | "bolder" | "lighter")
            || weight.parse::<u16>().is_ok()
        {
            style.push_str(&format!("font-weight:{};", weight));
        }
    }
    if let Some(font_style) = cell_style.font_style.as_deref() {
        if matches!(font_style, "normal" | "italic" | "oblique") {
            style.push_str(&format!("font-style:{};", font_style));
        }
    }
    if let Some(align) = cell_style.text_align.as_deref() {
        if matches!(align, "left" | "center" | "right" | "justify") {
            style.push_str(&format!("text-align:{};", align));
        }
    }
    style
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
    let theme_background = css_color(
        Some(&presentation.theme.colors.background),
        DEFAULT_SURFACE,
    );
    let theme_text = css_color(Some(&presentation.theme.colors.text), DEFAULT_INK);
    let theme_font = css_font_family(&presentation.theme.fonts.body);
    // The body carries the deck's own typeface and background, taken from the
    // theme the deck was generated with (#3169).
    html.push_str(&format!(
        r#"</title>
<style>
* {{ margin: 0; padding: 0; box-sizing: border-box; }}
body {{ font-family: {}, background: {}; }}
.slide {{ width: 960px; height: 540px; margin: 20px auto; position: relative; overflow: hidden; box-shadow: 0 4px 20px rgba(0,0,0,0.3); }}
.element {{ position: absolute; }}
.element-text {{ white-space: pre-wrap; }}
.sl-nowrap {{ white-space: nowrap; }}
</style>
</head>
<body>
"#,
        theme_font, theme_background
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
        let slide_bg = css_color(
            slide
                .background
                .color
                .as_deref()
                .or(Some(&presentation.theme.colors.background)),
            &theme_background,
        );
        html.push_str(&format!(
            r#" <div class="slide" style="background-color: {}; background: {}; width: {}px; height: {}px;">
"#,
            xml_escape(&slide_bg),
            xml_escape(&bg_css),
            page.width,
            page.height
        ));

        for element in &slide.elements {
            let mut style = format!(
                "left: {}px; top: {}px; width: {}px; height: {}px;",
                element.x, element.y, element.width, element.height
            );
            if element.rotation.is_finite() && element.rotation != 0.0 {
                style.push_str(&format!(
                    " transform: rotate({}deg); transform-origin: center center;",
                    element.rotation
                ));
            }
            if element.z_index != 0 {
                style.push_str(&format!(" z-index: {};", element.z_index));
            }
            if let Some(opacity) = element
                .style
                .opacity
                .filter(|value| value.is_finite())
            {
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
                    .or_else(|| element.content.text.as_deref().map(xml_escape))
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
                    .or_else(|| element.content.text.as_deref().map(xml_escape))
                {
                    Some(content) => content,
                    None => String::new(),
                },
                "image" => {
                    // #4193 — imported pictures live in `content.src`; the old
                    // writer fell through to html/text and emitted an empty box.
                    match element.content.src.as_deref() {
                        Some(src) if !src.is_empty() => {
                            style.push_str(" overflow: hidden;");
                            crate::ui_fragments::sidebars::render_picture_html(
                                src,
                                element.content.crop.as_ref(),
                                false,
                                element.content.alt.as_deref(),
                            )
                        }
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
                    let width = element
                        .style
                        .stroke_width
                        .filter(|value| value.is_finite() && *value > 0.0)
                        .unwrap_or(1.0)
                        .min(1000.0);
                    let stroke_color = element
                        .style
                        .stroke
                        .as_deref()
                        .map(|stroke| css_color(Some(stroke), "transparent"));
                    match shape_type {
                        "circle" | "ellipse" | "oval" => style.push_str(" border-radius: 50%;"),
                        "rounded" | "roundrect" | "roundRect" => {
                            let radius = element
                                .style
                                .border_radius
                                .filter(|value| value.is_finite())
                                .unwrap_or(12.0);
                            style.push_str(&format!(" border-radius: {radius}px;"));
                        }
                        "triangle" => {
                            style.push_str(" clip-path: polygon(50% 0%, 0% 100%, 100% 100%);")
                        }
                        "diamond" => style.push_str(
                            " clip-path: polygon(50% 0%, 100% 50%, 50% 100%, 0% 50%);",
                        ),
                        "line" => {
                            let line_color = stroke_color.clone().unwrap_or_else(|| {
                                css_color(element.style.color.as_deref(), &theme_text)
                            });
                            style.push_str(&format!(
                                " background: transparent; border-top: {width}px solid {line_color};"
                            ));
                        }
                        _ => {
                            if let Some(radius) = element
                                .style
                                .border_radius
                                .filter(|value| value.is_finite())
                            {
                                style.push_str(&format!(" border-radius: {radius}px;"));
                            }
                        }
                    }
                    if shape_type != "line" {
                        if let Some(stroke_color) = stroke_color {
                            style.push_str(&format!(
                                " border: {width}px solid {stroke_color};"
                            ));
                        }
                    }
                    if !element.content.paragraphs.is_empty() {
                        crate::ui_fragments::sidebars::render_text_html(element)
                    } else {
                        element
                            .content
                            .text
                            .as_deref()
                            .or(element.content.html.as_deref())
                            .map(xml_escape)
                            .unwrap_or_default()
                    }
                }
                _ => {
                    push_text_style(&mut style, element, &theme_text);
                    if let Some(fill) = element.style.fill.as_deref() {
                        let fill = css_color(Some(fill), "transparent");
                        style.push_str(&format!(" background: {fill};"));
                    }
                    style.push_str(" overflow: hidden;");
                    if !element.content.paragraphs.is_empty() || element.content.text.is_some() {
                        crate::ui_fragments::sidebars::render_text_html(element)
                    } else {
                        match element.content.html.as_deref() {
                            Some(html) if !html.is_empty() => html.to_string(),
                            _ => String::new(),
                        }
                    }
                }
            };

            html.push_str(&format!(
                r#" <div class="element element-{}" style="{}">{}</div>
"#,
                xml_escape(kind),
                xml_escape(&style),
                content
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

    for (index, element) in slide.elements.iter().enumerate() {
        match element.element_type.as_str() {
            "text" => {
                let text = element.content.text.as_deref().unwrap_or("");
                let font_size = element.style.font_size.unwrap_or(18.0);
                let color = element.style.color.as_deref().unwrap_or(DEFAULT_INK);
                let font_family = xml_escape(&css_font_family(
                    element.style.font_family.as_deref().unwrap_or(""),
                ));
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
                            xml_escape(&css_font_family(
                                element.style.font_family.as_deref().unwrap_or(""),
                            )),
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
                        xml_escape(&css_font_family(
                            element.style.font_family.as_deref().unwrap_or(""),
                        )),
                        element.style.color.as_deref().unwrap_or(DEFAULT_INK),
                        xml_escape(title)
                    ));
                    let mut line_y = element.y + 36.0;
                    for (dataset_index, dataset) in data.datasets.iter().enumerate() {
                        for (index, value) in dataset.data.iter().enumerate().take(12) {
                            let label = match data.labels.get(index) {
                                Some(label) => label.clone(),
                                None => String::new(),
                            };
                            let prefix = if dataset_index == 0 || dataset.label.trim().is_empty() {
                                String::new()
                            } else {
                                format!("{} - ", dataset.label.trim())
                            };
                            svg.push_str(&format!(
                                r##" <text x="{}" y="{}" font-family="{}" font-size="12" fill="{}">{}: {}</text>
"##,
                                element.x,
                                line_y,
                                xml_escape(&css_font_family(
                                    element.style.font_family.as_deref().unwrap_or(""),
                                )),
                                element.style.color.as_deref().unwrap_or(DEFAULT_TEXT),
                                xml_escape(&format!("{prefix}{label}")),
                                value
                            ));
                            line_y += 16.0;
                        }
                    }
                }
            }
            "image" => {
                if let Some(ref src) = element.content.src {
                    if let Some(crop) = element
                        .content
                        .crop
                        .as_ref()
                        .filter(|crop| crop.is_visible() && !crop.is_identity())
                    {
                        let visible_width = crop.visible_width();
                        let visible_height = crop.visible_height();
                        let image_x = element.x - crop.left / visible_width * element.width;
                        let image_y = element.y - crop.top / visible_height * element.height;
                        let image_width = element.width / visible_width;
                        let image_height = element.height / visible_height;
                        svg.push_str(&format!(
                            r#" <defs><clipPath id="picture-crop-{index}"><rect x="{}" y="{}" width="{}" height="{}"/></clipPath></defs>
 <g clip-path="url(#picture-crop-{index})"><image x="{}" y="{}" width="{}" height="{}" href="{}"/></g>
"#,
                            element.x,
                            element.y,
                            element.width,
                            element.height,
                            image_x,
                            image_y,
                            image_width,
                            image_height,
                            xml_escape(src)
                        ));
                    } else {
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
