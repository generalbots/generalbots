use super::canvas_model::CanvasModel;
use super::support::{element_number, element_string};
use serde_json::{json, Value};

pub fn format_js_number(value: f64) -> String {
    if value.fract() == 0.0 {
        format!("{}", value as i64)
    } else {
        format!("{value}")
    }
}

fn escape_markup(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

pub struct ExportFile {
    pub content: String,
    pub mime: String,
    pub download: String,
}

impl CanvasModel {
    pub fn compose_svg(&self, bg: bool) -> String {
        let width = 120.0;
        let height = 80.0;
        let w = format_js_number(width);
        let h = format_js_number(height);
        let mut svg = format!(
            "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{w}\" height=\"{h}\" viewBox=\"0 0 {w} {h}\">"
        );
        if bg {
            svg.push_str("<rect width=\"100%\" height=\"100%\" fill=\"var(--id-surface-solid)\"/>");
        }
        if !self.background_svg.is_empty() {
            svg.push_str(&self.background_svg);
        }
        for el in &self.elements {
            let kind = element_string(el, "type");
            let stroke = match el.get("stroke").and_then(Value::as_str) {
                Some(text) if !text.is_empty() => text.to_string(),
                _ => self.stroke_color.clone(),
            };
            let fill = match el.get("fill").and_then(Value::as_str) {
                Some(text) if !text.is_empty() && text != "transparent" => text.to_string(),
                _ => "none".to_string(),
            };
            let sw = match el.get("strokeWidth").and_then(Value::as_f64) {
                Some(value) => value,
                None => self.stroke_width,
            };
            let x = element_number(el, "x");
            let y = element_number(el, "y");
            let ew = element_number(el, "width");
            let eh = element_number(el, "height");
            if kind == "rectangle" || kind == "frame" {
                svg.push_str(&format!(
                    "<rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" stroke=\"{}\" fill=\"{}\" stroke-width=\"{}\"/>",
                    format_js_number(x),
                    format_js_number(y),
                    format_js_number(ew),
                    format_js_number(eh),
                    stroke,
                    fill,
                    format_js_number(sw)
                ));
            } else if kind == "ellipse" {
                svg.push_str(&format!(
                    "<ellipse cx=\"{}\" cy=\"{}\" rx=\"{}\" ry=\"{}\" stroke=\"{}\" fill=\"{}\" stroke-width=\"{}\"/>",
                    format_js_number(x + ew / 2.0),
                    format_js_number(y + eh / 2.0),
                    format_js_number(ew / 2.0),
                    format_js_number(eh / 2.0),
                    stroke,
                    fill,
                    format_js_number(sw)
                ));
            } else if matches!(kind.as_str(), "line" | "arrow" | "connector") {
                let lx1 = match el.get("x1").and_then(Value::as_f64) {
                    Some(value) => value,
                    None => x,
                };
                let ly1 = match el.get("y1").and_then(Value::as_f64) {
                    Some(value) => value,
                    None => y,
                };
                let lx2 = match el.get("x2").and_then(Value::as_f64) {
                    Some(value) => value,
                    None => x + ew,
                };
                let ly2 = match el.get("y2").and_then(Value::as_f64) {
                    Some(value) => value,
                    None => y + eh,
                };
                svg.push_str(&format!(
                    "<line x1=\"{}\" y1=\"{}\" x2=\"{}\" y2=\"{}\" stroke=\"{}\" stroke-width=\"{}\"/>",
                    format_js_number(lx1),
                    format_js_number(ly1),
                    format_js_number(lx2),
                    format_js_number(ly2),
                    stroke,
                    format_js_number(sw)
                ));
            } else if kind == "text" {
                let font_size = match el.get("fontSize").and_then(Value::as_f64) {
                    Some(value) => value,
                    None => 18.0,
                };
                let text = match el.get("text").and_then(Value::as_str) {
                    Some(value) => value,
                    None => "",
                };
                svg.push_str(&format!(
                    "<text x=\"{}\" y=\"{}\" font-size=\"{}\" fill=\"{}\">{}</text>",
                    format_js_number(x),
                    format_js_number(y),
                    format_js_number(font_size),
                    stroke,
                    escape_markup(text)
                ));
            } else if kind == "image" {
                if let Some(src) = el
                    .get("img")
                    .and_then(|img| img.get("src"))
                    .and_then(Value::as_str)
                {
                    svg.push_str(&format!(
                        "<image x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" href=\"{}\"/>",
                        format_js_number(x),
                        format_js_number(y),
                        format_js_number(ew),
                        format_js_number(eh),
                        src
                    ));
                }
            }
        }
        svg.push_str("</svg>");
        svg
    }

    pub fn export_svg(&self, name: &str) -> ExportFile {
        ExportFile {
            content: self.compose_svg(false),
            mime: "image/svg+xml".to_string(),
            download: format!("{name}.svg"),
        }
    }

    pub fn export_json(&self, name: &str) -> ExportFile {
        let design = json!({
            "elements": &self.elements,
            "zoom": self.zoom,
            "panX": self.pan_x,
            "panY": self.pan_y
        });
        let content = match serde_json::to_string(&design) {
            Ok(text) => text,
            Err(_) => String::new(),
        };
        ExportFile {
            content,
            mime: "application/json".to_string(),
            download: format!("{name}.json"),
        }
    }
}
