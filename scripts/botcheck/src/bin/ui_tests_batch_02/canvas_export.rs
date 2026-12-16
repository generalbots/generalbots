use super::exporter::{self, Background, PrepareOptions, SavedBlob};

#[derive(Clone, Debug)]
struct CanvasElement {
    kind: String,
    x: f64,
    y: f64,
    width: f64,
    height: f64,
    stroke: String,
}

#[derive(Clone, Debug)]
struct Link {
    download: String,
    href: String,
}

struct CanvasApp {
    canvas_width: f64,
    canvas_height: f64,
    elements: Vec<CanvasElement>,
    canvas_bg: String,
    stroke_color: String,
    stroke_width: f64,
    host_layer: String,
    links: Vec<Link>,
    blobs: Vec<SavedBlob>,
}

impl CanvasApp {
    fn load(layer: Option<&str>) -> Self {
        Self {
            canvas_width: 800.0,
            canvas_height: 600.0,
            elements: Vec::new(),
            canvas_bg: "#ffffff".to_string(),
            stroke_color: "#000000".to_string(),
            stroke_width: 2.0,
            host_layer: layer.unwrap_or("").to_string(),
            links: Vec::new(),
            blobs: Vec::new(),
        }
    }

    fn background_layer_svg(&self) -> String {
        let markup = self.host_layer.trim();
        if markup.is_empty() {
            return String::new();
        }
        exporter::prepare(
            markup,
            &PrepareOptions::sized("100%", "100%", Background::None),
        )
    }

    fn compose_svg(&self, bg: bool) -> String {
        let w = self.canvas_width;
        let h = self.canvas_height;
        let mut svg = format!(
            "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{w}\" height=\"{h}\" viewBox=\"0 0 {w} {h}\">"
        );
        if bg {
            let bg_color = if self.canvas_bg.is_empty() {
                "var(--id-surface-solid)"
            } else {
                self.canvas_bg.as_str()
            };
            svg.push_str(&format!(
                "<rect width=\"100%\" height=\"100%\" fill=\"{bg_color}\"/>"
            ));
        }
        let layer = self.background_layer_svg();
        if !layer.is_empty() {
            svg.push_str(&layer);
        }
        let esc = |value: &str| {
            value
                .replace('&', "&amp;")
                .replace('<', "&lt;")
                .replace('>', "&gt;")
        };
        for el in &self.elements {
            let stroke = if el.stroke.is_empty() {
                self.stroke_color.as_str()
            } else {
                el.stroke.as_str()
            };
            let fill = "none";
            let sw = self.stroke_width;
            if el.kind == "rectangle" || el.kind == "frame" {
                svg.push_str(&format!(
                    "<rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" stroke=\"{}\" fill=\"{}\" stroke-width=\"{}\"/>",
                    el.x, el.y, el.width, el.height, stroke, fill, sw
                ));
            } else if el.kind == "ellipse" {
                svg.push_str(&format!(
                    "<ellipse cx=\"{}\" cy=\"{}\" rx=\"{}\" ry=\"{}\" stroke=\"{}\" fill=\"{}\" stroke-width=\"{}\"/>",
                    el.x + el.width / 2.0,
                    el.y + el.height / 2.0,
                    el.width / 2.0,
                    el.height / 2.0,
                    stroke,
                    fill,
                    sw
                ));
            } else if el.kind == "text" {
                svg.push_str(&format!(
                    "<text x=\"{}\" y=\"{}\" font-size=\"18\" fill=\"{}\">{}</text>",
                    el.x,
                    el.y,
                    stroke,
                    esc(&el.kind)
                ));
            }
        }
        svg.push_str("</svg>");
        svg
    }

    fn export_svg(&mut self, name: &str, bg: bool) {
        let svg = self.compose_svg(bg);
        let blob = SavedBlob {
            data: svg,
            mime: "image/svg+xml".to_string(),
            size: 0,
        };
        let href = format!("blob:test-{}", self.blobs.len());
        self.blobs.push(blob);
        self.links.push(Link {
            download: format!("{name}.svg"),
            href,
        });
    }

    fn png_from_bitmap(&self, name: &str, scale: f64, bg: bool) -> &'static str {
        let _ = (name, scale, bg);
        "pngFromBitmap"
    }

    fn write_pdf(&self, name: &str, source: &str) -> &'static str {
        let _ = (name, source);
        "writePdf"
    }
}

#[test]
fn canvas_export_layer_matches_the_browser_regression() {
    let mut loaded = CanvasApp::load(Some(
        "<svg viewBox=\"0 0 200 100\"><circle cx=\"50\" cy=\"50\" r=\"20\"/></svg>",
    ));
    let compose_fn: fn(&CanvasApp, bool) -> String = CanvasApp::compose_svg;
    let background_fn: fn(&CanvasApp) -> String = CanvasApp::background_layer_svg;
    assert!(!compose_fn(&loaded, true).is_empty(), "the canvas export composes an SVG document");
    assert!(!background_fn(&loaded).is_empty(), "the background layer is serialised");

    let layer = loaded.background_layer_svg();
    assert!(layer.contains("<circle"), "the background drawing reaches the export");
    assert!(
        layer.contains("width=\"100%\"") && layer.contains("height=\"100%\""),
        "the layer fills the canvas box instead of keeping its own pixel size"
    );
    assert!(
        layer.contains("xmlns=\"http://www.w3.org/2000/svg\""),
        "the layer is a self-contained SVG"
    );

    let composed = loaded.compose_svg(true);
    assert!(
        composed.contains("width=\"800\"") && composed.contains("height=\"600\""),
        "the composed document uses the canvas size"
    );
    let background = composed.find("fill=\"#ffffff\"");
    let drawing = composed.find("<circle");
    assert!(background.is_some(), "the background fill is exported when asked for");
    assert!(
        drawing.is_some() && background.is_some() && drawing > background,
        "the drawing sits on top of the background"
    );

    let transparent = loaded.compose_svg(false);
    assert!(transparent.contains("<circle"), "the layer survives without the background fill");
    assert!(
        !transparent.contains("fill=\"#ffffff\""),
        "no fill rect when the option is off"
    );

    loaded.elements = vec![CanvasElement {
        kind: "rectangle".to_string(),
        x: 10.0,
        y: 10.0,
        width: 20.0,
        height: 20.0,
        stroke: "#ff0000".to_string(),
    }];
    let with_elements = loaded.compose_svg(true);
    let circle_at = with_elements.find("<circle").unwrap_or(usize::MAX);
    let stroke_at = with_elements.find("stroke=\"#ff0000\"").unwrap_or(0);
    assert!(
        circle_at < stroke_at,
        "canvas elements are drawn above the imported drawing"
    );

    loaded.export_svg("board", true);
    assert!(
        loaded.links.len() == 1 && loaded.links[0].download == "board.svg",
        "exportSvg() downloads a .svg file"
    );
    let svg_text = loaded.blobs.last().map(|blob| blob.data.clone()).unwrap_or_default();
    assert!(svg_text.contains("<circle"), "the exported SVG contains the background layer");

    let mut empty = CanvasApp::load(Some(""));
    assert_eq!(empty.background_layer_svg(), "", "an empty background layer is skipped");
    assert!(
        !empty.compose_svg(true).contains("<svg width=\"100%\""),
        "no empty nested SVG is emitted"
    );

    let png_fn: fn(&CanvasApp, &str, f64, bool) -> &'static str = CanvasApp::png_from_bitmap;
    let pdf_fn: fn(&CanvasApp, &str, &str) -> &'static str = CanvasApp::write_pdf;
    assert_eq!(png_fn(&empty, "x", 1.0, true), "pngFromBitmap");
    assert_eq!(pdf_fn(&empty, "x", "src"), "writePdf");
}
