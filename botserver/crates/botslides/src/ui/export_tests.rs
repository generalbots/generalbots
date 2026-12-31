//! Offline unit tests for the slide exporters (#2075).
//!
//! `export_to_html`, `export_to_svg`, `export_to_json` and `export_to_markdown`
//! turn the stored presentation model into files users download and open. They
//! are pure functions over the model, so every branch is pinned here: escaping,
//! heading levels, empty decks and the media/shape rendering paths.

use super::*;
use crate::types::*;
use chrono::Utc;

fn theme() -> PresentationTheme {
    PresentationTheme {
        name: "Test theme".to_string(),
        colors: ThemeColors {
            primary: "#111111".to_string(),
            secondary: "#222222".to_string(),
            accent: "#333333".to_string(),
            background: "#ffffff".to_string(),
            text: "#000000".to_string(),
            text_light: "#666666".to_string(),
        },
        fonts: ThemeFonts {
            heading: "Arial".to_string(),
            body: "Arial".to_string(),
        },
    }
}

fn presentation(name: &str, slides: Vec<Slide>) -> Presentation {
    Presentation {
        id: "p1".to_string(),
        name: name.to_string(),
        owner_id: "o1".to_string(),
        slides,
        theme: theme(),
        created_at: Utc::now(),
        updated_at: Utc::now(),
        source_bucket: None,
        source_path: None,
        slide_size: None,
        classification: None,
        sections: Vec::new(),
    }
}

fn slide(elements: Vec<SlideElement>) -> Slide {
    Slide {
        id: "s1".to_string(),
        layout: "blank".to_string(),
        elements,
        background: SlideBackground::default(),
        hidden: false,
        notes: None,
        transition: None,
        transition_config: None,
        media: None,
        diagrams: Vec::new(),
        groups: Vec::new(),
        connectors: Vec::new(),
    }
}

fn element(element_type: &str, content: ElementContent) -> SlideElement {
    SlideElement {
        id: "e1".to_string(),
        element_type: element_type.to_string(),
        x: 10.0,
        y: 20.0,
        width: 100.0,
        height: 50.0,
        rotation: 0.0,
        content,
        style: ElementStyle::default(),
        animations: Vec::new(),
        z_index: 0,
        locked: false,
    }
}

fn text(text: &str, font_size: Option<f64>) -> SlideElement {
    let mut element = element(
        "text",
        ElementContent {
            text: Some(text.to_string()),
            ..Default::default()
        },
    );
    element.style.font_size = font_size;
    element
}

fn image(src: &str) -> SlideElement {
    element(
        "image",
        ElementContent {
            src: Some(src.to_string()),
            ..Default::default()
        },
    )
}

fn cropped_image(src: &str, crop: ImageCrop) -> SlideElement {
    let mut picture = image(src);
    picture.content.crop = Some(crop);
    picture
}

#[test]
fn markdown_uses_heading_levels_from_the_font_size() {
    let deck = presentation(
        "Quarterly review",
        vec![slide(vec![
            text("Big title", Some(40.0)),
            text("Body copy", Some(18.0)),
            text("Default size", None),
        ])],
    );

    let md = export_to_markdown(&deck);
    assert!(md.starts_with("# Quarterly review\n"));
    assert!(md.contains("## Slide 1"));
    assert!(md.contains("### Big title"));
    assert!(md.contains("\nBody copy\n"));
    assert!(md.contains("\nDefault size\n"));
    // A 32pt title is still a heading; 31.9 is body text.
    let deck = presentation("t", vec![slide(vec![text("edge", Some(32.0))])]);
    assert!(export_to_markdown(&deck).contains("### edge"));
    let deck = presentation("t", vec![slide(vec![text("edge", Some(31.9))])]);
    assert!(!export_to_markdown(&deck).contains("### edge"));
}

#[test]
fn markdown_renders_images_notes_and_slide_numbers() {
    let mut first = slide(vec![image("https://example.test/a.png")]);
    first.notes = Some("remember the demo".to_string());
    let deck = presentation("Deck", vec![first, slide(Vec::new())]);

    let md = export_to_markdown(&deck);
    assert!(md.contains("## Slide 1"));
    assert!(md.contains("## Slide 2"));
    assert!(md.contains("![Image](https://example.test/a.png)"));
    assert!(md.contains("**Speaker Notes:**\nremember the demo"));
    // An image element without a src renders nothing rather than an empty tag.
    let deck = presentation("Deck", vec![slide(vec![image("")])]);
    assert!(!export_to_markdown(&deck).contains("![Image]"));
}

#[test]
fn markdown_of_an_empty_deck_is_just_the_title() {
    assert_eq!(
        export_to_markdown(&presentation("Empty", Vec::new())),
        "# Empty\n\n"
    );
}

#[test]
fn json_export_round_trips_the_model() {
    let deck = presentation("Deck", vec![slide(vec![text("hello", None)])]);
    let json = export_to_json(&deck);
    let parsed: serde_json::Value = serde_json::from_str(&json).expect("valid json");
    assert_eq!(parsed["name"], "Deck");
    assert_eq!(parsed["slides"].as_array().map(Vec::len), Some(1));
    assert_eq!(
        parsed["slides"][0]["elements"][0]["content"]["text"],
        "hello"
    );
    // Pretty-printed, so a human can diff two decks.
    assert!(json.contains("\n  \"name\""));
}

#[test]
fn svg_has_the_requested_canvas_and_default_background() {
    let svg = export_to_svg(&slide(Vec::new()), 960, 540);
    assert!(svg.starts_with("<?xml version=\"1.0\" encoding=\"UTF-8\"?>"));
    assert!(svg.contains(r#"width="960" height="540" viewBox="0 0 960 540""#));
    assert!(svg.contains(r##"<rect width="100%" height="100%" fill="#ffffff"/>"##));
    assert!(svg.trim_end().ends_with("</svg>"));
}

#[test]
fn svg_uses_the_slide_background_and_escapes_text() {
    let mut s = slide(vec![text("a < b & \"c\"", Some(24.0))]);
    s.background.color = Some("#123456".to_string());

    let svg = export_to_svg(&s, 100, 100);
    assert!(svg.contains(r##"fill="#123456""##));
    assert!(svg.contains("a &lt; b &amp; &quot;c&quot;"));
    // The text baseline is offset by the font size, not drawn on the top edge.
    assert!(svg.contains(r#"<text x="10" y="44""#));
}

#[test]
fn svg_escapes_image_sources_so_an_ampersand_query_is_valid_xml() {
    // `?a=1&b=2` is a normal image URL; unescaped it makes the SVG unparsable.
    let svg = export_to_svg(&slide(vec![image("https://x.test/a.png?a=1&b=2")]), 10, 10);
    assert!(svg.contains("href=\"https://x.test/a.png?a=1&amp;b=2\""));

    let mut with_media = slide(Vec::new());
    with_media.media = Some(vec![MediaElement {
        id: "m1".to_string(),
        media_type: "image".to_string(),
        src: "https://x.test/b.png?c=3&d=4".to_string(),
        captions: None,
        poster: None,
        autoplay: false,
        loop_playback: false,
        muted: false,
        controls: false,
        start_time: None,
        end_time: None,
        volume: None,
        x: 0.0,
        y: 0.0,
        width: 10.0,
        height: 10.0,
    }]);
    let svg = export_to_svg(&with_media, 10, 10);
    assert!(svg.contains("href=\"https://x.test/b.png?c=3&amp;d=4\""));
}

#[test]
fn svg_renders_every_shape_branch() {
    for shape in ["rectangle", "circle", "line", "triangle"] {
        let mut element = element(
            "shape",
            ElementContent {
                shape_type: Some(shape.to_string()),
                ..Default::default()
            },
        );
        element.style.fill = Some("#abcdef".to_string());
        let svg = export_to_svg(&slide(vec![element]), 10, 10);
        let expected_tag = match shape {
            "rectangle" => "<rect",
            "circle" => "<ellipse",
            "line" => "<line",
            _ => "<polygon",
        };
        assert!(
            svg.contains(expected_tag),
            "{shape} must render {expected_tag}"
        );
        assert!(svg.contains("#abcdef"), "{shape} must keep its fill");
    }

    // An unknown shape type draws nothing but still closes the document.
    let unknown = element(
        "shape",
        ElementContent {
            shape_type: Some("hexagon".to_string()),
            ..Default::default()
        },
    );
    let svg = export_to_svg(&slide(vec![unknown]), 10, 10);
    assert!(!svg.contains("<polygon"));
    assert!(svg.ends_with("</svg>"));
}

#[test]
fn svg_renders_table_rows_and_chart_values() {
    let table = element(
        "table",
        ElementContent {
            table_data: Some(TableData {
                rows: 1,
                cols: 2,
                cells: vec![vec![
                    TableCell {
                        content: "Region".to_string(),
                        ..Default::default()
                    },
                    TableCell {
                        content: "Sales".to_string(),
                        ..Default::default()
                    },
                ]],
                col_widths: Vec::new(),
                row_heights: Vec::new(),
            }),
            ..Default::default()
        },
    );
    let chart = element(
        "chart",
        ElementContent {
            text: Some("Revenue".to_string()),
            chart_data: Some(ChartData {
                chart_type: "bar".to_string(),
                labels: vec!["Q1".to_string(), "Q2".to_string()],
                datasets: vec![ChartDataset {
                    label: "2026".to_string(),
                    data: vec![10.0, 20.0],
                    color: "#3b82f6".to_string(),
                    series_type: None,
                    axis: None,
                }],
                boundary: None,
            }),
            ..Default::default()
        },
    );

    let svg = export_to_svg(&slide(vec![table, chart]), 10, 10);
    assert!(svg.contains("Region | Sales"));
    assert!(svg.contains("Revenue"));
    assert!(svg.contains("Q1: 10"));
    assert!(svg.contains("Q2: 20"));
}

#[test]
fn html_export_escapes_the_deck_name_and_table_cells() {
    let table = element(
        "table",
        ElementContent {
            table_data: Some(TableData {
                rows: 2,
                cols: 1,
                cells: vec![
                    vec![TableCell {
                        content: "Head".to_string(),
                        ..Default::default()
                    }],
                    vec![TableCell {
                        content: "<script>".to_string(),
                        ..Default::default()
                    }],
                ],
                col_widths: Vec::new(),
                row_heights: Vec::new(),
            }),
            ..Default::default()
        },
    );
    let deck = presentation("Q3 <Draft> & Co", vec![slide(vec![table])]);

    let html = export_to_html(&deck);
    assert!(html.starts_with("<!DOCTYPE html>"));
    assert!(html.contains("<title>Q3 &lt;Draft&gt; &amp; Co</title>"));
    assert!(!html.contains("<title>Q3 <Draft>"));
    // Header row uses <th>, body rows use <td>, and the payload is escaped.
    assert!(html.contains("<th style="));
    assert!(html.contains("<td style="));
    assert!(html.contains("&lt;script&gt;"));
    assert!(!html.contains("<script>"));
}

#[test]
fn html_export_renders_slide_backgrounds_elements_and_media() {
    let mut s = slide(vec![text("hello", Some(20.0))]);
    s.background.color = Some("#101010".to_string());
    s.media = Some(vec![MediaElement {
        id: "m1".to_string(),
        media_type: "image".to_string(),
        src: "https://x.test/a.png?a=1&b=2".to_string(),
        captions: None,
        poster: None,
        autoplay: false,
        loop_playback: false,
        muted: false,
        controls: false,
        start_time: None,
        end_time: None,
        volume: None,
        x: 1.0,
        y: 2.0,
        width: 3.0,
        height: 4.0,
    }]);

    let html = export_to_html(&presentation("Deck", vec![s]));
    assert!(html.contains("background-color: #101010"));
    assert!(html.contains("class=\"element element-text\""));
    assert!(html.contains("left: 10px; top: 20px; width: 100px; height: 50px;"));
    assert!(html.contains("src=\"https://x.test/a.png?a=1&amp;b=2\""));
    assert!(html.trim_end().ends_with("</html>"));
}

#[test]
fn html_export_of_an_empty_deck_is_still_a_document() {
    let html = export_to_html(&presentation("Empty", Vec::new()));
    assert!(html.contains("<body>"));
    assert!(html.contains("</html>"));
    assert!(!html.contains("class=\"slide\""));
}

// #3095 — the PNG export is a real image, not the SVG bytes under a PNG name.
#[test]
fn the_png_export_is_a_png_file() {
    let s = slide(vec![text("x", None)]);
    let png = export_slide_to_png(&s, 64).expect("png export");
    assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n");
    assert!(
        png.len() > 57,
        "a PNG carries its header and one IDAT chunk"
    );
    assert!(
        png.windows(4).any(|window| window == b"IEND"),
        "the file carries the IEND chunk"
    );
    assert_ne!(png, export_to_svg(&s, 64, 36).into_bytes());
}

// #3095 — a generated chart slide must survive the PDF export.
#[test]
fn the_pdf_export_keeps_the_chart_data() {
    let chart = crate::deckgen::parse::parse_prompt("a deck about freight: 12%, 18%, 9%");
    let spec = crate::deckgen::outline::build_outline(&chart, 6);
    let deck =
        crate::deckgen::layout::slides_from_spec(&spec, &crate::deckgen::layout::theme_of(&spec));
    let pdf = export_to_pdf(&presentation("Freight", deck)).expect("pdf");
    assert_eq!(&pdf[..5], b"%PDF-");
    let text = String::from_utf8_lossy(&pdf);
    assert!(
        text.contains("(Point 1)") && text.contains("(Point 3)"),
        "the chart categories stay selectable in the PDF"
    );
    assert!(
        text.contains("(12)") && text.contains("(9)"),
        "the first and last chart values are painted in the PDF"
    );
}

// #3095 — an ODP export is a package; a chart is flattened into readable lines
// inside its content.xml.
#[test]
fn the_odp_export_keeps_the_chart_data() {
    use std::io::{Cursor, Read};
    use zip::ZipArchive;

    let brief = crate::deckgen::parse::parse_prompt("a deck about freight: 12%, 18%, 9%");
    let spec = crate::deckgen::outline::build_outline(&brief, 6);
    let deck =
        crate::deckgen::layout::slides_from_spec(&spec, &crate::deckgen::layout::theme_of(&spec));
    let odp = crate::ui::export_to_odp(&presentation("Freight", deck)).expect("odp");
    let mut archive = ZipArchive::new(Cursor::new(odp)).expect("odp package");
    let mut content = String::new();
    archive
        .by_name("content.xml")
        .expect("content.xml")
        .read_to_string(&mut content)
        .expect("content.xml text");
    assert!(content.contains("Point 1: 12"));
    assert!(content.contains("Point 3: 9"));
}

/// The size of every page box in a PDF, in document order. The PDF writer emits
/// one `/MediaBox` per slide page, so this is also the page count.
fn pdf_page_boxes(pdf: &[u8]) -> Vec<(f32, f32)> {
    let text = String::from_utf8_lossy(pdf);
    let needle = "/MediaBox [0 0 ";
    let mut boxes = Vec::new();
    let mut rest: &str = text.as_ref();
    while let Some(start) = rest.find(needle) {
        let tail = &rest[start + needle.len()..];
        let end = match tail.find(']') {
            Some(end) => end,
            None => break,
        };
        let mut numbers = tail[..end].split_whitespace();
        let width = numbers.next().and_then(|value| value.parse::<f32>().ok());
        let height = numbers.next().and_then(|value| value.parse::<f32>().ok());
        if let (Some(width), Some(height)) = (width, height) {
            boxes.push((width, height));
        }
        rest = &tail[end..];
    }
    boxes
}

// #3095/#3744 — a poster is a single print page, not a 16:9 slide. The PDF page
// box follows the slide's layout, so the sheet keeps the 1:√2 portrait ratio
// instead of splitting the poster across several landscape pages.
#[test]
fn a_poster_exports_on_a_portrait_pdf_page() {
    let poster = crate::layouts::create_poster_slide(&theme());
    let page = crate::layouts::page_for_slide(&poster);
    let pdf = export_to_pdf(&presentation("Poster", vec![poster])).expect("pdf");
    let text = String::from_utf8_lossy(&pdf);
    assert!(
        text.contains("/MediaBox [0 0 960 1358]"),
        "the poster page is portrait: {text}"
    );
    assert!(
        !text.contains("/MediaBox [0 0 960 540]"),
        "a poster must not letterbox on a 16:9 page"
    );

    let boxes = pdf_page_boxes(&pdf);
    assert_eq!(boxes.len(), 1, "one portrait slide must stay one page");
    let (width, height) = boxes[0];
    assert!(height > width, "the poster page is portrait");
    assert!(
        (f64::from(width / height) - page.aspect_ratio()).abs() < 0.001,
        "the PDF page must keep the slide's width/height ratio"
    );
}

// #3744 — a normal deck slide is still one landscape page, and no extra break
// or page is added when the PDF writer walks the deck.
#[test]
fn a_landscape_slide_exports_as_one_landscape_page() {
    let wide = crate::utils::create_content_slide(&theme());
    let page = crate::layouts::page_for_slide(&wide);
    let pdf = export_to_pdf(&presentation("Deck", vec![wide])).expect("pdf");

    let boxes = pdf_page_boxes(&pdf);
    assert_eq!(boxes.len(), 1, "one landscape slide must stay one page");
    let (width, height) = boxes[0];
    assert!(width > height, "the deck page is landscape");
    assert!(
        (f64::from(width / height) - page.aspect_ratio()).abs() < 0.001,
        "the PDF page must keep the slide's width/height ratio"
    );
}

// #3744 — a deck may mix logical page sizes. Every slide still gets exactly one
// page, with the size/orientation of that slide rather than a fixed 16:9 box.
#[test]
fn a_mixed_deck_gets_one_page_per_slide_in_each_own_size() {
    let theme = theme();
    let slides = vec![
        crate::layouts::create_poster_slide(&theme),
        crate::utils::create_content_slide(&theme),
    ];
    let expected = slides
        .iter()
        .map(crate::layouts::page_for_slide)
        .collect::<Vec<_>>();
    let pdf = export_to_pdf(&presentation("Mixed", slides)).expect("pdf");

    let boxes = pdf_page_boxes(&pdf);
    assert_eq!(boxes.len(), expected.len(), "one page per slide");
    for (index, (box_width, box_height)) in boxes.iter().enumerate() {
        let page = expected[index];
        let portrait = page.height > page.width;
        assert_eq!(
            *box_height > *box_width,
            portrait,
            "page {index} follows its slide orientation"
        );
        assert!(
            (f64::from(*box_width / *box_height) - page.aspect_ratio()).abs() < 0.001,
            "page {index} must keep the slide's width/height ratio"
        );
    }
}

#[test]
fn html_export_paints_pictures_shapes_css_colors_and_authored_pages() {
    let mut picture = image("https://x.test/photo.png");
    picture.x = 40.0;
    picture.y = 30.0;
    picture.width = 200.0;
    picture.height = 100.0;
    let mut shape = element(
        "shape",
        ElementContent {
            shape_type: Some("circle".to_string()),
            ..Default::default()
        },
    );
    shape.style.fill = Some("336699".to_string());
    shape.style.opacity = Some(0.5);
    let mut headed = text("Hello", Some(24.0));
    headed.style.color = Some("0f3d2e".to_string());
    headed.rotation = 15.0;
    let mut s = slide(vec![picture, shape, headed]);
    s.background.color = Some("#ffffff".to_string());
    let mut deck = presentation("Fidelity", vec![s]);
    deck.slide_size = Some(SlideSize::new(720.0, 540.0));

    let html = export_to_html(&deck);
    assert!(
        html.contains("width: 720px; height: 540px;"),
        "the authored 4:3 page must be used: {html}"
    );
    assert!(
        html.contains("<img src=\"https://x.test/photo.png\""),
        "imported pictures must render as images: {html}"
    );
    assert!(
        html.contains("background: #336699"),
        "shapes must keep their fill: {html}"
    );
    assert!(html.contains("border-radius: 50%"), "circle geometry missing");
    assert!(
        html.contains("color: #0f3d2e"),
        "OOXML colour must get its CSS hash: {html}"
    );
    assert!(
        html.contains("transform: rotate(15deg)"),
        "rotation must reach the printed page: {html}"
    );
    assert!(
        !html.contains("element-image\"></div>"),
        "an imported picture must never become an empty box: {html}"
    );
}

#[test]
fn html_export_skips_merged_continuation_cells_and_paints_cell_style() {
    let merged = TableCell {
        content: "Wide".to_string(),
        colspan: 2,
        rowspan: 2,
        style: Some(ElementStyle {
            fill: Some("112233".to_string()),
            color: Some("fefefe".to_string()),
            font_size: Some(18.0),
            font_weight: Some("bold".to_string()),
            ..Default::default()
        }),
    };
    let table = element(
        "table",
        ElementContent {
            table_data: Some(TableData {
                rows: 2,
                cols: 3,
                cells: vec![
                    vec![
                        merged,
                        TableCell::default(),
                        TableCell {
                            content: "Top".to_string(),
                            ..Default::default()
                        },
                    ],
                    vec![
                        TableCell::default(),
                        TableCell::default(),
                        TableCell {
                            content: "Bottom".to_string(),
                            ..Default::default()
                        },
                    ],
                ],
                col_widths: Vec::new(),
                row_heights: Vec::new(),
            }),
            ..Default::default()
        },
    );

    let html = export_to_html(&presentation("Merged", vec![slide(vec![table])]));
    assert!(
        html.contains("colspan=\"2\"") && html.contains("rowspan=\"2\""),
        "the merged cell keeps both spans: {html}"
    );
    assert_eq!(
        html.matches("<th").count(),
        2,
        "only the two visible header cells are emitted: {html}"
    );
    assert_eq!(
        html.matches("<td").count(),
        1,
        "the continuation cells must not become extra grid cells: {html}"
    );
    assert!(html.contains("Wide"), "{html}");
    assert!(html.contains("Top") && html.contains("Bottom"), "{html}");
    assert!(
        html.contains("background:#112233;") && html.contains("color:#fefefe;"),
        "cell fill and text colour survive: {html}"
    );
    assert!(
        html.contains("font-size:18px;"),
        "cell size survives: {html}"
    );
    assert!(
        !html.contains("></td>") && !html.contains("></th>"),
        "covered slots are skipped instead of emitted empty: {html}"
    );
}

#[test]
fn html_export_clips_independent_picture_crops() {
    // #4193 — slide 6 of fixture A has two independent vertical crops. Each
    // picture must scale inside its own overflow-hidden frame instead of
    // letterboxing the full source.
    let first = cropped_image(
        "data:image/jpeg;base64,AA==",
        ImageCrop {
            top: 0.25758,
            bottom: 0.25758,
            ..Default::default()
        },
    );
    let second = cropped_image(
        "data:image/jpeg;base64,AA==",
        ImageCrop {
            top: 0.37090,
            bottom: 0.37090,
            ..Default::default()
        },
    );
    let html = export_to_html(&presentation("Crops", vec![slide(vec![first, second])]));

    assert_eq!(
        html.matches("class=\"picture-crop\"").count(),
        2,
        "both pictures keep their own crop wrapper: {html}"
    );
    assert!(
        html.contains("data-crop=\"l=0 t=0.25758 r=0 b=0.25758\""),
        "first slide-6 crop fraction is lost: {html}"
    );
    assert!(
        html.contains("data-crop=\"l=0 t=0.3709 r=0 b=0.3709\""),
        "second slide-6 crop fraction is lost: {html}"
    );
    assert!(
        html.contains("height:206.2536%") && html.contains("top:-53.1268%"),
        "first crop must scale to the visible 48.484% band: {html}"
    );
    assert!(
        html.contains("height:387.2967%") && html.contains("top:-143.6483%"),
        "second crop must scale independently to the visible 25.82% band: {html}"
    );
    assert!(
        html.contains("overflow:hidden") && html.contains("object-fit:fill"),
        "cropped pictures need clipping and stretched source: {html}"
    );
    assert!(
        !html.contains("element-image\"></div>"),
        "cropped imported pictures must never collapse to empty boxes: {html}"
    );
}

#[test]
fn svg_export_clips_cropped_picture_inside_its_frame() {
    let picture = cropped_image(
        "data:image/jpeg;base64,AA==",
        ImageCrop {
            top: 0.25758,
            bottom: 0.25758,
            ..Default::default()
        },
    );
    let svg = export_to_svg(&slide(vec![picture]), 960, 540);
    assert!(
        svg.contains("<clipPath id=\"picture-crop-0\">"),
        "cropped SVG pictures need a clip path: {svg}"
    );
    assert!(
        svg.contains("height=\"103.1268"),
        "the source is scaled beyond the frame height: {svg}"
    );
    assert!(svg.contains("clip-path=\"url(#picture-crop-0)\""));
}

#[test]
fn pdf_export_draws_shapes_and_clips_cropped_pictures() {
    use base64::Engine as _;

    // A minimal JPEG marker sequence carries the SOF dimensions the PDF
    // writer embeds as a DCTDecode image XObject.
    let jpeg: &[u8] = &[
        0xFF, 0xD8, 0xFF, 0xC0, 0x00, 0x0B, 0x08, 0x00, 0x02, 0x00, 0x03, 0x01,
        0x01, 0x11, 0x00, 0xFF, 0xD9,
    ];
    let src = format!(
        "data:image/jpeg;base64,{}",
        base64::engine::general_purpose::STANDARD.encode(jpeg)
    );
    let mut shape = element(
        "shape",
        ElementContent {
            shape_type: Some("rectangle".to_string()),
            ..Default::default()
        },
    );
    shape.style.fill = Some("#ff0000".to_string());
    let first = cropped_image(
        &src,
        ImageCrop {
            top: 0.25758,
            bottom: 0.25758,
            ..Default::default()
        },
    );
    let second = cropped_image(
        &src,
        ImageCrop {
            top: 0.37090,
            bottom: 0.37090,
            ..Default::default()
        },
    );
    let pdf = export_to_pdf(&presentation("Painted", vec![slide(vec![shape, first, second])]))
        .expect("pdf");
    let text = String::from_utf8_lossy(&pdf);

    assert!(
        text.contains("/Subtype /Image")
            && text.contains("/Filter /DCTDecode")
            && text.contains("/Width 3 /Height 2"),
        "pictures must embed as image XObjects: {text}"
    );
    assert!(
        text.contains("/Im1") && text.contains("/Im2"),
        "both independent pictures must reach the page resources: {text}"
    );
    assert!(
        text.contains("1 0 0 rg"),
        "shape fills must paint instead of staying empty: {text}"
    );
    assert_eq!(
        text.matches(" re W n ").count(),
        2,
        "each cropped picture is clipped to its own frame: {text}"
    );
    assert!(
        text.contains("100 0 0 103.127") && text.contains("100 0 0 193.648"),
        "the two slide-6 crops scale to distinct source bands: {text}"
    );
}

#[test]
fn pdf_export_embeds_rgba_png_with_soft_mask() {
    use base64::Engine as _;
    use flate2::write::ZlibEncoder;
    use flate2::Compression;
    use std::io::Write as _;

    let mut encoder = ZlibEncoder::new(Vec::new(), Compression::default());
    encoder
        .write_all(&[0, 255, 0, 0, 255])
        .expect("png filtered row");
    let idat = encoder.finish().expect("png zlib stream");
    let mut png = b"\x89PNG\r\n\x1a\n".to_vec();
    {
        let mut chunk = |kind: &[u8; 4], data: &[u8]| {
            png.extend_from_slice(&(data.len() as u32).to_be_bytes());
            png.extend_from_slice(kind);
            png.extend_from_slice(data);
            png.extend_from_slice(&[0, 0, 0, 0]);
        };
        let mut ihdr = Vec::new();
        ihdr.extend_from_slice(&1u32.to_be_bytes());
        ihdr.extend_from_slice(&1u32.to_be_bytes());
        ihdr.extend_from_slice(&[8, 6, 0, 0, 0]);
        chunk(b"IHDR", &ihdr);
        chunk(b"IDAT", &idat);
        chunk(b"IEND", &[]);
    }
    let src = format!(
        "data:image/png;base64,{}",
        base64::engine::general_purpose::STANDARD.encode(&png)
    );
    let pdf = export_to_pdf(&presentation("Alpha", vec![slide(vec![image(&src)])])).expect("pdf");
    let text = String::from_utf8_lossy(&pdf);
    assert!(
        text.contains("/ColorSpace /DeviceRGB") && text.contains("/SMask"),
        "RGBA PNG colour and alpha must both embed: {text}"
    );
    assert!(
        text.contains("/Filter /FlateDecode"),
        "PNG samples are re-compressed for PDF: {text}"
    );
}

#[test]
fn a_deck_with_a_poster_chart_and_table_exports_one_sized_page_each() {
    let theme = theme();
    let poster = crate::layouts::create_poster_slide(&theme);
    let chart = element(
        "chart",
        ElementContent {
            text: Some("Revenue".to_string()),
            chart_data: Some(ChartData {
                chart_type: "bar".to_string(),
                labels: vec!["Q1".to_string()],
                datasets: vec![ChartDataset {
                    label: "2026".to_string(),
                    data: vec![10.0],
                    color: "#3b82f6".to_string(),
                    series_type: None,
                    axis: None,
                }],
                boundary: None,
            }),
            ..Default::default()
        },
    );
    let table = element(
        "table",
        ElementContent {
            table_data: Some(TableData {
                rows: 1,
                cols: 2,
                cells: vec![vec![
                    TableCell {
                        content: "Region".to_string(),
                        ..Default::default()
                    },
                    TableCell {
                        content: "Sales".to_string(),
                        ..Default::default()
                    },
                ]],
                col_widths: Vec::new(),
                row_heights: Vec::new(),
            }),
            ..Default::default()
        },
    );
    let mut chart_slide = slide(vec![chart]);
    chart_slide.id = "s2".to_string();
    let mut table_slide = slide(vec![table]);
    table_slide.id = "s3".to_string();
    let deck = presentation("Fixture B", vec![poster, chart_slide, table_slide]);
    let pdf = export_to_pdf(&deck).expect("pdf");

    let boxes = pdf_page_boxes(&pdf);
    assert_eq!(boxes.len(), 3, "one page per slide, never a blank extra page");
    assert!(
        boxes[0].1 > boxes[0].0,
        "the poster keeps its portrait page: {:?}",
        boxes[0]
    );
    assert!(boxes[1].0 > boxes[1].1, "the chart slide is landscape");
    assert!(boxes[2].0 > boxes[2].1, "the table slide is landscape");
    let text = String::from_utf8_lossy(&pdf);
    assert!(
        text.contains("(Revenue)") && text.contains("(Q1)") && text.contains("(10)"),
        "native chart labels and values stay selectable in the PDF: {text}"
    );
    assert!(
        text.contains("(Region)") && text.contains("(Sales)"),
        "native table cells stay selectable in the PDF: {text}"
    );
    assert_eq!(
        text.matches("/Contents ").count(),
        3,
        "each page carries its own content stream"
    );
}

#[test]
fn pdf_export_paints_positioned_text_shapes_table_and_chart_series_colors() {
    let mut title = text("Quarterly results", Some(58.0));
    title.x = 36.0;
    title.y = 21.0;
    title.width = 648.0;
    title.height = 90.0;
    title.style.color = Some("#1f2937".to_string());
    title.style.text_align = Some("center".to_string());

    let mut callout = element(
        "text",
        ElementContent {
            text: Some("Sales grew".to_string()),
            ..Default::default()
        },
    );
    callout.x = 72.0;
    callout.y = 115.0;
    callout.width = 576.0;
    callout.height = 72.0;
    callout.rotation = 15.0;
    callout.style.fill = Some("#1240af".to_string());
    callout.style.color = Some("#ffffff".to_string());
    callout.style.border_radius = Some(12.0);
    callout.style.font_weight = Some("bold".to_string());

    let mut chart = element(
        "chart",
        ElementContent {
            text: Some("Sales".to_string()),
            chart_data: Some(ChartData {
                chart_type: "bar".to_string(),
                labels: vec!["Jan".to_string(), "Feb".to_string()],
                datasets: vec![
                    ChartDataset {
                        label: "Sales".to_string(),
                        data: vec![1.0, 4.0],
                        color: "#4f81bd".to_string(),
                        series_type: None,
                        axis: None,
                    },
                    ChartDataset {
                        label: "Costs".to_string(),
                        data: vec![2.0, 3.0],
                        color: "#c0504d".to_string(),
                        series_type: None,
                        axis: None,
                    },
                ],
                boundary: None,
            }),
            ..Default::default()
        },
    );
    chart.x = 72.0;
    chart.y = 216.0;
    chart.width = 288.0;
    chart.height = 216.0;

    let mut table_element = element(
        "table",
        ElementContent {
            table_data: Some(TableData {
                rows: 2,
                cols: 2,
                cells: vec![
                    vec![
                        TableCell {
                            content: "Sales".to_string(),
                            ..Default::default()
                        },
                        TableCell::default(),
                    ],
                    vec![
                        TableCell {
                            content: "4".to_string(),
                            ..Default::default()
                        },
                        TableCell::default(),
                    ],
                ],
                col_widths: vec![108.0, 108.0],
                row_heights: vec![72.0, 72.0],
            }),
            ..Default::default()
        },
    );
    table_element.x = 432.0;
    table_element.y = 216.0;
    table_element.width = 216.0;
    table_element.height = 144.0;

    let pdf = export_to_pdf(&presentation(
        "Fixture B",
        vec![slide(vec![title, callout, chart, table_element])],
    ))
    .expect("pdf");
    let text = String::from_utf8_lossy(&pdf);
    assert!(
        text.contains("0.071 0.251 0.686 rg"),
        "the callout fill #1240af must paint: {text}"
    );
    assert!(
        text.contains("0.31 0.506 0.741 rg") && text.contains("0.753 0.314 0.302 rg"),
        "both chart series must paint their own colors: {text}"
    );
    assert!(
        text.contains("0.851 0.851 0.851 RG") && text.contains("0.067 0.067 0.067 rg"),
        "the table grid and theme header fill must paint: {text}"
    );
    let title_line = text
        .lines()
        .find(|line| line.contains("(Quarterly results)"))
        .expect("title text line");
    assert!(
        title_line.contains("1 0 0 1 ") && !title_line.contains("1 0 0 1 72 "),
        "the title must stay at its authored centered position: {title_line}"
    );
    assert!(
        text.contains("(Sales grew)") && text.contains("(Jan)") && text.contains("(Feb)"),
        "shape and chart label text must remain in the PDF"
    );
}

#[test]
fn html_export_defines_nowrap_css_for_numeric_token_spans() {
    let deck = presentation(
        "Nowrap",
        vec![slide(vec![text("Revenue 125", Some(20.0))])],
    );
    let html = export_to_html(&deck);
    assert!(
        html.contains(r#"<span class="sl-nowrap">125</span>"#),
        "numeric tokens are emitted as nowrap spans: {html}"
    );
    assert!(
        html.contains(".sl-nowrap { white-space: nowrap; }"),
        "exported HTML defines the matching .sl-nowrap rule: {html}"
    );
}

#[test]
fn html_export_theme_ink_text_fill_and_line_strokes() {
    let mut body = text("Body", Some(20.0));
    body.style.color = Some("#zzzzzz".to_string());
    body.style.fill = Some("445566".to_string());
    let mut line = element(
        "shape",
        ElementContent {
            shape_type: Some("line".to_string()),
            ..Default::default()
        },
    );
    line.style.stroke = Some("aabbcc".to_string());
    line.style.stroke_width = Some(4.0);
    let mut deck = presentation("Themed", vec![slide(vec![body, line])]);
    deck.theme.colors.text = "#f0e0d0".to_string();

    let html = export_to_html(&deck);
    assert!(
        html.contains("color: #f0e0d0"),
        "an invalid text colour falls back to the deck theme ink: {html}"
    );
    assert!(
        html.contains("background: #445566"),
        "a text box keeps its authored fill: {html}"
    );
    assert!(
        html.contains("border-top: 4px solid #aabbcc"),
        "a line keeps its authored stroke and width: {html}"
    );
    assert!(
        !html.contains("border: 4px solid #aabbcc"),
        "a line must not turn into a full four-sided box border: {html}"
    );
}
