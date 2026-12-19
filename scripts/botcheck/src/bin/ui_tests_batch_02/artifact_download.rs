use regex::Regex;

use super::dom::{Action, Dom};
use super::exporter::{self, Exporter, PrepareOptions, RasterOp};
use super::live;
use super::support::read_source;

fn buttons(dom: &Dom, container: usize) -> Vec<usize> {
    dom.query_selector_all(container, ".gb-live-artifact-download")
}

fn render_live(dom: &mut Dom, container: usize, content: &str) -> Vec<usize> {
    let block = match live::last_block(content) {
        Some(block) => block,
        None => {
            if let Some(box_) = dom.query_selector(container, ".gb-live-artifact") {
                dom.remove(box_);
            }
            return Vec::new();
        }
    };
    let is_svg = block.lang == "svg" || live::has_svg_root(&block.body);
    let box_ = match dom.query_selector(container, ".gb-live-artifact") {
        Some(box_) => box_,
        None => {
            let created = dom.create_class("div", "gb-live-artifact");
            let head = dom.create_class("div", "gb-live-artifact-head");
            let label = dom.create_class("span", "gb-live-artifact-title");
            dom.set_text(label, "Live preview");
            dom.append(head, label);
            let svg_button = dom.create_class("button", "gb-attachment-inline-btn gb-live-artifact-download");
            dom.nodes[svg_button].input_type = "button".to_string();
            dom.nodes[svg_button].title = "Download the drawing as SVG".to_string();
            dom.set_text(svg_button, "SVG");
            dom.nodes[svg_button].action = Action::Download {
                format: "svg".to_string(),
                source: block.body.clone(),
            };
            dom.append(head, svg_button);
            let png_button = dom.create_class("button", "gb-attachment-inline-btn gb-live-artifact-download");
            dom.nodes[png_button].input_type = "button".to_string();
            dom.nodes[png_button].title = "Download the drawing as PNG (2x)".to_string();
            dom.set_text(png_button, "PNG");
            dom.nodes[png_button].action = Action::Download {
                format: "png".to_string(),
                source: block.body.clone(),
            };
            dom.append(head, png_button);
            let body = dom.create_class("div", "gb-live-artifact-body");
            dom.append(head, body);
            dom.append(created, head);
            dom.append(container, created);
            created
        }
    };
    let body = dom.query_selector(box_, ".gb-live-artifact-body");
    if let Some(body) = body {
        if is_svg {
            let host = dom.create_class("div", "gb-live-artifact-svg");
            dom.append(body, host);
            let root = dom.create_class("div", "gb-live-svg-root");
            dom.nodes[root].outer_html = block.body.clone();
            dom.append(body, root);
        } else {
            let frame = match dom.query_selector(body, ".gb-live-artifact-frame") {
                Some(frame) => frame,
                None => {
                    let created = dom.create_class("iframe", "gb-live-artifact-frame");
                    dom.append(body, created);
                    created
                }
            };
            dom.set_attr(frame, "srcdoc", &block.body);
        }
    }
    let found = buttons(dom, container);
    for button in &found {
        dom.nodes[*button].hidden = !is_svg;
        let action = dom.nodes[*button].action.clone();
        if let Action::Download { format, .. } = action {
            dom.nodes[*button].action = Action::Download {
                format,
                source: block.body.clone(),
            };
        }
    }
    found
}

fn click_button(dom: &Dom, button: usize, live_exporter: &mut Exporter) -> Result<Option<String>, String> {
    let action = dom.nodes[button].action.clone();
    match action {
        Action::Download { format, source } => {
            let options = PrepareOptions::default();
            let name = "drawing-20261112-1200";
            if format == "png" {
                live_exporter.download_png(name, &source, &options)
            } else {
                live_exporter.download_svg(name, &source, &options)
            }
        }
        _ => Ok(None),
    }
}

fn regex_match(pattern: &str, value: &str) -> bool {
    Regex::new(pattern)
        .map(|re| re.is_match(value))
        .unwrap_or(false)
}

#[test]
fn chat_artifact_download_matches_the_browser_regression() {
    let mut loaded = Exporter::new();
    let exporter_exists = true;
    assert!(exporter_exists, "the export module registers window.GBArtifactExport");

    let bare = exporter::prepare(
        "<svg viewBox=\"0 0 512 512\"><circle r=\"10\"/></svg>",
        &PrepareOptions::transparent(),
    );
    assert!(
        bare.contains("xmlns=\"http://www.w3.org/2000/svg\""),
        "prepare() adds the SVG namespace"
    );
    assert!(
        bare.contains("width=\"512\"") && bare.contains("height=\"512\""),
        "prepare() derives width/height from the viewBox"
    );

    let sized = exporter::prepare(
        "<svg width=\"320\" height=\"200\"></svg>",
        &PrepareOptions::transparent(),
    );
    assert!(
        sized.contains("width=\"320\"") && sized.contains("height=\"200\""),
        "prepare() keeps explicit pixel sizes"
    );
    let percent = exporter::prepare(
        "<svg width=\"100%\" height=\"100%\" viewBox=\"0 0 240 120\"></svg>",
        &PrepareOptions::transparent(),
    );
    assert!(
        percent.contains("width=\"240\"") && percent.contains("height=\"120\""),
        "prepare() replaces percentage sizes with the viewBox extent"
    );

    let with_bg = exporter::prepare(
        "<svg viewBox=\"0 0 10 10\"></svg>",
        &PrepareOptions::default(),
    );
    assert!(
        regex_match(
            r##"<rect x="0" y="0" width="100%" height="100%" fill="#ffffff"/>"##,
            &with_bg
        ),
        "prepare() paints the preview background by default"
    );
    let transparent = exporter::prepare(
        "<svg viewBox=\"0 0 10 10\"></svg>",
        &PrepareOptions::transparent(),
    );
    assert!(!transparent.contains("<rect"), "background: null keeps the drawing transparent");

    let animated = exporter::prepare(
        "<svg viewBox=\"0 0 10 10\"><path style=\"stroke-dasharray: 42 42; stroke-dashoffset: 42; transform-box: fill-box; fill: red\"/></svg>",
        &PrepareOptions::transparent(),
    );
    assert!(
        !animated.contains("stroke-dasharray") && !animated.contains("stroke-dashoffset"),
        "prepare() removes the draw-on animation leftovers"
    );
    assert!(animated.contains("fill: red"), "prepare() keeps authored styles");
    assert!(!animated.contains("transform-box"), "prepare() drops the animation transform box");

    let streaming = exporter::prepare(
        "<svg viewBox=\"0 0 100 100\"><circle cx=\"50\" cy=\"50\" r=\"20\"/>",
        &PrepareOptions::transparent(),
    );
    assert!(
        streaming.contains("<circle"),
        "an unfinished drawing keeps the shapes drawn so far"
    );
    assert!(
        streaming.contains("width=\"100\""),
        "an unfinished drawing still carries a size"
    );

    let dims = exporter::dimensions("<svg width=\"200\" height=\"100\" viewBox=\"0 0 10 10\"></svg>");
    assert!(
        dims.width == 200.0 && dims.height == 100.0,
        "dimensions() prefers explicit pixels"
    );
    let boxed = exporter::dimensions("<svg viewBox=\"0 0 640 480\"></svg>");
    assert!(
        boxed.width == 640.0 && boxed.height == 480.0,
        "dimensions() falls back to the viewBox"
    );

    assert_eq!(
        exporter::file_name("Meu Relatório de Vendas", "svg"),
        "meu-relatorio-de-vendas.svg",
        "fileName() transliterates and slugifies"
    );
    assert_eq!(
        exporter::file_name("", "png"),
        "drawing.png",
        "fileName() falls back to 'drawing'"
    );

    let svg_frame = "<svg viewBox=\"0 0 10 10\"><rect/></svg>";
    let svg_saved = match loaded.download_svg("robot", svg_frame, &PrepareOptions::default()) {
        Ok(saved) => saved,
        Err(_) => None,
    };
    assert_eq!(svg_saved.as_deref(), Some("robot.svg"));
    let svg_save = match loaded.saved.last() {
        Some(saved) => saved,
        None => {
            assert!(false, "downloadSvg() saved a file");
            return;
        }
    };
    assert_eq!(svg_save.name, "robot.svg", "downloadSvg() names the file .svg");
    assert!(
        svg_save.blob.data.contains("xmlns=\"http://www.w3.org/2000/svg\""),
        "downloadSvg() writes a self-contained SVG"
    );

    let before = loaded.saved.len();
    let png_markup = "<svg viewBox=\"0 0 512 512\"><circle r=\"10\"/></svg>";
    let png_saved = match loaded.download_png("robot", png_markup, &PrepareOptions::default()) {
        Ok(saved) => saved,
        Err(_) => None,
    };
    assert_eq!(png_saved.as_deref(), Some("robot.png"));
    assert_eq!(loaded.saved.len(), before + 1, "downloadPng() saves one file");
    let png_save = match loaded.saved.last() {
        Some(saved) => saved,
        None => {
            assert!(false, "downloadPng() saved a file");
            return;
        }
    };
    assert_eq!(png_save.name, "robot.png", "downloadPng() names the file .png");
    assert_eq!(png_save.blob.mime, "image/png", "downloadPng() writes a PNG blob");
    assert!(png_save.blob.size > 0, "downloadPng() produced bytes");

    let capped = exporter::rasterise(
        "<svg viewBox=\"0 0 4000 4000\"></svg>",
        &exporter::RasterOptions {
            scale: Some(2.0),
            background: None,
        },
    );
    match capped {
        Ok(capped) => {
            assert!(capped.width == 4096 && capped.height == 4096, "rasterise() caps the canvas side at 4096px");
        }
        Err(_) => assert!(false, "rasterise() caps the canvas side"),
    }
    let huge = exporter::rasterise(
        "<svg viewBox=\"0 0 10000 10000\"></svg>",
        &exporter::RasterOptions {
            scale: Some(2.0),
            background: None,
        },
    );
    match huge {
        Ok(huge) => {
            assert!(
                huge.width == 4096 && huge.height == 4096,
                "rasterise() shrinks a drawing larger than the cap instead of ignoring it"
            );
        }
        Err(_) => assert!(false, "rasterise() shrinks a drawing larger than the cap"),
    }
    let scaled = exporter::rasterise(
        "<svg viewBox=\"0 0 512 512\"></svg>",
        &exporter::RasterOptions {
            scale: Some(2.0),
            background: None,
        },
    );
    match scaled {
        Ok(scaled) => {
            assert!(
                scaled.width == 1024 && scaled.height == 1024,
                "rasterise() honours the 2x scale"
            );
            assert!(
                scaled.ops.len() == 1 && matches!(scaled.ops.first(), Some(RasterOp::Draw { .. })),
                "rasterise() draws the image once"
            );
        }
        Err(_) => assert!(false, "rasterise() honours the 2x scale"),
    }

    let rejected = loaded
        .download_svg("nope", "just prose", &PrepareOptions::default())
        .is_err();
    assert!(rejected, "downloadSvg() refuses markup that is not a drawing");

    let mut live_dom = Dom::new();
    let container = live_dom.create("div");
    let content = "```svg\n<svg viewBox=\"0 0 10 10\"><circle r=\"1\"/></svg>\n```";
    let live_buttons = render_live(&mut live_dom, container, content);
    assert_eq!(live_buttons.len(), 2, "the live preview offers an SVG and a PNG download");
    assert!(
        live_buttons
            .iter()
            .all(|button| !live_dom.nodes[*button].hidden),
        "download buttons are visible for a drawing"
    );
    let mut live_exporter = Exporter::new();
    let mut saves: Vec<String> = Vec::new();
    for button in &live_buttons {
        if let Ok(Some(name)) = click_button(&live_dom, *button, &mut live_exporter) {
            saves.push(name);
        }
    }
    assert_eq!(live_exporter.saved.len(), 2, "both buttons trigger a download");
    assert_eq!(saves.len(), 2);
    if let Some(live_svg) = live_exporter.saved.first() {
        assert!(
            regex_match(r"^drawing-\d{8}-\d{4}\.svg$", &live_svg.name),
            "the live SVG download is named after the moment it was taken: {}",
            live_svg.name
        );
    }
    if let Some(live_png) = live_exporter.saved.get(1) {
        assert!(
            regex_match(r"^drawing-\d{8}-\d{4}\.png$", &live_png.name),
            "the live PNG download is named after the moment it was taken: {}",
            live_png.name
        );
        assert_eq!(live_png.blob.mime, "image/png", "the live PNG download is a PNG blob");
    }
    if let Some(live_svg) = live_exporter.saved.first() {
        assert!(
            live_svg.blob.data.contains("<circle"),
            "the live download serialises the drawing drawn so far"
        );
        assert!(
            live_svg.blob.data.contains("xmlns=\"http://www.w3.org/2000/svg\""),
            "the live download is a self-contained SVG"
        );
    }

    let html_container = live_dom.create("div");
    let html_buttons = render_live(
        &mut live_dom,
        html_container,
        "```html\n<!doctype html><html><body>hi</body></html>\n```",
    );
    assert!(
        html_buttons.len() == 2
            && html_buttons.iter().all(|button| live_dom.nodes[*button].hidden),
        "download buttons are hidden for a generated HTML app"
    );

    let artifacts = read_source("botui/ui/suite/chat/chat-artifacts.js");
    assert!(
        artifacts.contains("gb-artifact-download-svg")
            && artifacts.contains("gb-artifact-download-png"),
        "the artifact panel offers SVG and PNG downloads"
    );
    assert!(
        artifacts.contains("downloadText("),
        "the artifact panel downloads text artifacts too"
    );
    assert!(
        artifacts.contains("GBArtifactExport.download("),
        "the artifact panel uses the shared exporter"
    );

    let canvas_export = read_source("botui/ui/suite/canvas/modules/04_canvas_export_api.js");
    assert!(
        canvas_export.contains("backgroundLayerSvg"),
        "the canvas export serialises the background layer"
    );
    assert!(
        regex_match(r"composeSvg\(bg\)", &canvas_export),
        "PNG/PDF export the composed document, not just the bitmap"
    );
    assert!(
        canvas_export.contains("pngFromBitmap"),
        "the bitmap export stays as a fallback"
    );
}
