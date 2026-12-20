//! SVG/PDF/PNG export methods for the pure-Rust canvas fixture.

use super::canvas_model::{Blob, CanvasApp, Link, RasterCall, SavedFile, JPEG_DATA_URL};

impl CanvasApp {
    pub fn set_export_fields(&mut self, format: &str, scale: &str, bg: bool, name: &str) {
        self.export_format = format.to_string();
        self.export_scale = scale.to_string();
        self.export_bg = bg;
        self.canvas_name = name.to_string();
    }

    pub fn do_export(&mut self) {
        match self.export_format.as_str() {
            "png" => {
                let svg = self.compose_svg(self.export_bg);
                let scale = match self.export_scale.parse::<i64>() {
                    Ok(value) => value,
                    Err(_) => 2,
                };
                self.raster_calls.push(RasterCall { svg, scale });
                self.blobs.push(Blob {
                    kind: "image/png".to_string(),
                    parts: vec![JPEG_DATA_URL.to_string()],
                });
                self.saved.push(SavedFile {
                    name: format!("{}.png", self.canvas_name),
                    kind: "image/png".to_string(),
                });
            }
            "svg" => {
                let name = self.canvas_name.clone();
                let bg = self.export_bg;
                self.export_svg(&name, bg);
            }
            "pdf" => {
                let name = self.canvas_name.clone();
                let bg = self.export_bg;
                self.export_pdf(&name, bg);
            }
            _ => {}
        }
    }

    pub fn export_svg(&mut self, name: &str, bg: bool) {
        let svg = self.compose_svg(bg);
        self.blobs.push(Blob {
            kind: "image/svg+xml".to_string(),
            parts: vec![svg],
        });
        self.links.push(Link {
            download: format!("{name}.svg"),
        });
    }

    pub fn export_pdf(&mut self, name: &str, bg: bool) {
        let svg = self.compose_svg(bg);
        self.raster_calls.push(RasterCall { svg, scale: 1 });
        let width = self.canvas_width;
        let height = self.canvas_height;
        self.write_pdf(name, width, height, JPEG_DATA_URL);
    }

    fn write_pdf(&mut self, name: &str, width: f64, height: f64, jpeg_url: &str) {
        let mut parts: Vec<String> = Vec::new();
        parts.push("%PDF-1.3\n".to_string());
        parts.push("1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>\nendobj\n".to_string());
        parts.push("2 0 obj\n<< /Type /Pages /Kids [3 0 R] /Count 1 >>\nendobj\n".to_string());
        parts.push(format!(
            "3 0 obj\n<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {} {}] \
             /Resources << /XObject << /Im0 4 0 R >> >> /Contents 5 0 R >>\nendobj\n",
            num(width),
            num(height)
        ));
        parts.push(format!(
            "4 0 obj\n<< /Type /XObject /Subtype /Image /Width {} /Height {} \
             /ColorSpace /DeviceRGB /Filter /DCTDecode /BitsPerComponent 8 /Length {} >>\nstream\n",
            num(width),
            num(height),
            jpeg_url.len()
        ));
        parts.push(jpeg_url.to_string());
        parts.push("\nendstream\nendobj\n".to_string());
        let content = format!("q\n{} 0 0 {} 0 0 cm /Im0 Do\nQ\n", num(width), num(height));
        parts.push(format!(
            "5 0 obj\n<< /Length {} >>\nstream\n{}\nendstream\nendobj\n",
            content.len(),
            content
        ));
        parts.push("xref\n0 6\n0000000000 65535 f \n".to_string());
        parts.push("trailer\n<< /Size 6 /Root 1 0 R >>\nstartxref\n0\n%%EOF".to_string());
        self.blobs.push(Blob {
            kind: "application/pdf".to_string(),
            parts,
        });
        self.links.push(Link {
            download: format!("{name}.pdf"),
        });
    }

    pub fn compose_svg(&self, bg: bool) -> String {
        let w = self.canvas_width;
        let h = self.canvas_height;
        let mut svg = format!(
            "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{}\" height=\"{}\" viewBox=\"0 0 {} {}\">",
            num(w),
            num(h),
            num(w),
            num(h)
        );
        if bg {
            svg.push_str(&format!(
                "<rect width=\"100%\" height=\"100%\" fill=\"{}\"/>",
                self.canvas_bg
            ));
        }
        for el in &self.elements {
            let stroke = if el.stroke.is_empty() {
                self.stroke_color.clone()
            } else {
                el.stroke.clone()
            };
            let fill = if !el.fill.is_empty() && el.fill != "transparent" {
                el.fill.clone()
            } else {
                "none".to_string()
            };
            let sw = if el.stroke_width > 0.0 {
                el.stroke_width
            } else {
                self.stroke_width
            };
            match el.kind.as_str() {
                "rectangle" | "frame" => {
                    svg.push_str(&format!(
                        "<rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" stroke=\"{}\" fill=\"{}\" stroke-width=\"{}\"/>",
                        num(el.x),
                        num(el.y),
                        num(el.width),
                        num(el.height),
                        stroke,
                        fill,
                        num(sw)
                    ));
                }
                "ellipse" => {
                    svg.push_str(&format!(
                        "<ellipse cx=\"{}\" cy=\"{}\" rx=\"{}\" ry=\"{}\" stroke=\"{}\" fill=\"{}\" stroke-width=\"{}\"/>",
                        num(el.x + el.width / 2.0),
                        num(el.y + el.height / 2.0),
                        num(el.width / 2.0),
                        num(el.height / 2.0),
                        stroke,
                        fill,
                        num(sw)
                    ));
                }
                "line" | "arrow" | "connector" => {
                    let lx1 = match el.x1 {
                        Some(value) => value,
                        None => el.x,
                    };
                    let ly1 = match el.y1 {
                        Some(value) => value,
                        None => el.y,
                    };
                    let lx2 = match el.x2 {
                        Some(value) => value,
                        None => el.x + el.width,
                    };
                    let ly2 = match el.y2 {
                        Some(value) => value,
                        None => el.y + el.height,
                    };
                    svg.push_str(&format!(
                        "<line x1=\"{}\" y1=\"{}\" x2=\"{}\" y2=\"{}\" stroke=\"{}\" stroke-width=\"{}\"/>",
                        num(lx1),
                        num(ly1),
                        num(lx2),
                        num(ly2),
                        stroke,
                        num(sw)
                    ));
                }
                "text" => {
                    let font_size = if el.font_size > 0.0 {
                        el.font_size
                    } else {
                        18.0
                    };
                    svg.push_str(&format!(
                        "<text x=\"{}\" y=\"{}\" font-size=\"{}\" fill=\"{}\">{}</text>",
                        num(el.x),
                        num(el.y),
                        num(font_size),
                        stroke,
                        escape_xml(&el.text)
                    ));
                }
                _ => {}
            }
        }
        svg.push_str("</svg>");
        svg
    }
}

fn num(value: f64) -> String {
    if value == 0.0 {
        return "0".to_string();
    }
    if value.fract() == 0.0 && value.abs() < 1_000_000_000_000_000.0 {
        return format!("{}", value as i64);
    }
    format!("{value}")
}

fn escape_xml(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}
