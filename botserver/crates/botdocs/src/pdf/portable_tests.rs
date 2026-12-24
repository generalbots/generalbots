use super::{pdf_pages_to_display_list, render_pdf_display_list, PdfDisplayListError};
use crate::pdf::model::{Line, Page, PlacedImage, Rule, Segment, Tag};
use crate::pdf::text::measure;
use crate::pdf::{render_pdf, PdfOptions};
use botooxml::display_list::{
    Color, DisplayListError, PageId, PathCommand, DISPLAY_LIST_VERSION,
};
use botooxml::units::points_to_css_px;
use botooxml::SCHEMA_VERSION;

fn assert_close(actual: f64, expected: f64) {
    assert!(
        (actual - expected).abs() < 1e-4,
        "expected {expected}, got {actual}"
    );
}

fn sample_page() -> Page {
    let line_width = measure("Hi", 12.0, false, false) + measure("!", 12.0, true, false);
    Page {
        lines: vec![Line {
            x: 20.0,
            y: 250.0,
            size: 12.0,
            segments: vec![
                Segment {
                    text: "Hi".to_string(),
                    bold: false,
                    italic: false,
                    mono: false,
                },
                Segment {
                    text: "!".to_string(),
                    bold: true,
                    italic: false,
                    mono: false,
                },
            ],
            width: line_width,
            link: Some("intro".to_string()),
            tag: Some(Tag::H(1)),
            block: 7,
        }],
        images: vec![PlacedImage {
            x: 20.0,
            y: 100.0,
            width: 40.0,
            height: 30.0,
            alt: "Logo".to_string(),
            jpeg: Some(vec![0xFF, 0xD8, 0xFF]),
            block: 8,
        }],
        rules: vec![Rule {
            x: 20.0,
            y: 60.0,
            width: 60.0,
            height: 20.0,
            stroke: 0.5,
        }],
        anchors: vec![("intro".to_string(), 250.0)],
        header: "Header".to_string(),
        footer: "Footer".to_string(),
        page_no: 1,
        page_count: 1,
        width: 200.0,
        height: 300.0,
        margin: 20.0,
    }
}

#[test]
fn converts_pdf_page_lines_images_and_rules_into_validated_display_list() {
    let output = pdf_pages_to_display_list(&[sample_page()], 42).expect("page converts");
    let list = &output.display_list;

    assert_eq!(output.validate(), Ok(()));
    assert_eq!(output.source_revision, 42);
    assert_eq!(list.version, DISPLAY_LIST_VERSION);
    assert_eq!(list.version, SCHEMA_VERSION);
    assert_eq!(list.pages.len(), 1);
    assert_eq!(list.pages[0].id, PageId(1));
    assert!(list.pages[0].scale.is_some());
    assert_close(list.pages[0].bounds_css_px.width_css_px, 200.0 * 4.0 / 3.0);
    assert_close(list.pages[0].bounds_css_px.height_css_px, 300.0 * 4.0 / 3.0);
    assert_eq!(list.viewports.len(), 1);
    assert_eq!(list.viewports[0].page, PageId(1));
    assert_eq!(list.viewports[0].zoom, 1.0);
    assert!(list.viewports[0].scale.is_some());

    assert_eq!(list.text_runs.len(), 2);
    let first = &list.text_runs[0];
    let second = &list.text_runs[1];
    assert_eq!(first.text, "Hi");
    assert_eq!(first.font_family, "Helvetica");
    assert_eq!(second.text, "!");
    assert_eq!(second.font_family, "Helvetica-Bold");
    assert_close(first.font_size_css_px, 16.0);
    assert_close(first.baseline_css_px, (300.0 - 250.0) * 4.0 / 3.0);
    let expected_top = points_to_css_px(300.0 - 250.0).unwrap_or_default()
        - points_to_css_px(12.0).unwrap_or_default();
    assert_close(first.bounds_css_px.y_css_px, expected_top);
    assert_close(
        first.bounds_css_px.width_css_px + second.bounds_css_px.width_css_px,
        points_to_css_px(f64::from(measure("Hi", 12.0, false, false) + measure("!", 12.0, true, false))).unwrap_or_default(),
    );
    assert_close(
        second.bounds_css_px.x_css_px,
        first.bounds_css_px.x_css_px + first.bounds_css_px.width_css_px,
    );
    assert_eq!(first.glyphs.len(), 2);
    assert_eq!(first.glyphs[0].cluster_byte_offset, 0);
    assert_eq!(first.glyphs[1].cluster_byte_offset, 1);
    assert_eq!(second.glyphs.len(), 1);
    assert_eq!(second.glyphs[0].cluster_byte_offset, 0);

    let heading = list
        .accessibility
        .iter()
        .find(|record| record.node == first.id)
        .expect("text accessibility record");
    assert_eq!(heading.role, "H1");
    assert_eq!(heading.label, "Hi");
    assert_eq!(heading.description.as_deref(), Some("link:#intro"));

    assert_eq!(list.images.len(), 1);
    let image = &list.images[0];
    assert_eq!(image.image_id, "pdf-p1-img1");
    assert_eq!(image.alt, "Logo");
    assert_eq!(image.crop, None);
    assert_close(image.bounds_css_px.x_css_px, 20.0 * 4.0 / 3.0);
    assert_close(image.bounds_css_px.y_css_px, (300.0 - 130.0) * 4.0 / 3.0);
    assert_close(image.bounds_css_px.width_css_px, 40.0 * 4.0 / 3.0);
    assert_close(image.bounds_css_px.height_css_px, 30.0 * 4.0 / 3.0);
    assert!(list.accessibility.iter().any(|record| {
        record.node == image.id && record.role == "Figure" && record.label == "Logo"
    }));

    assert_eq!(list.paths.len(), 1);
    let path = &list.paths[0];
    assert_eq!(path.commands.len(), 5);
    assert!(matches!(path.commands[4], PathCommand::Close));
    assert_eq!(path.fill, None);
    let stroke = path.stroke.expect("rule stroke");
    assert_eq!(stroke.color, Color { r: 128, g: 128, b: 128, a: 255 });
    assert_close(stroke.width_css_px, 0.5 * 4.0 / 3.0);
    assert_close(path.bounds_css_px.x_css_px, 20.0 * 4.0 / 3.0);
    assert_close(path.bounds_css_px.y_css_px, (300.0 - 80.0) * 4.0 / 3.0);
    assert_close(path.bounds_css_px.width_css_px, 60.0 * 4.0 / 3.0);
    assert_close(path.bounds_css_px.height_css_px, 20.0 * 4.0 / 3.0);
    assert!(list.accessibility.iter().any(|record| {
        record.node == path.id && record.role == "Rule" && record.hidden
    }));

    assert_eq!(list.diagnostics.len(), 1);
    assert_eq!(list.diagnostics[0].code, "pdf-glyph-advance-approximate");
    assert!(list.diagnostics[0].approximate);
}

#[test]
fn multiple_and_empty_pages_get_stable_distinct_ids_and_viewports() {
    let first = Page::with_geometry(100.0, 50.0, 5.0);
    let mut second = Page::with_geometry(100.0, 50.0, 5.0);
    second.page_no = 2;
    second.page_count = 2;
    let output = pdf_pages_to_display_list(&[first, second], 5).expect("pages convert");
    assert_eq!(output.validate(), Ok(()));
    assert_eq!(
        output
            .display_list
            .pages
            .iter()
            .map(|page| page.id.0)
            .collect::<Vec<_>>(),
        vec![1, 2]
    );
    assert_eq!(
        output
            .display_list
            .viewports
            .iter()
            .map(|viewport| viewport.page.0)
            .collect::<Vec<_>>(),
        vec![1, 2]
    );
    assert!(output.display_list.text_runs.is_empty());
    assert!(output.display_list.images.is_empty());
    assert!(output.display_list.paths.is_empty());
    assert!(output.display_list.diagnostics.is_empty());
}

#[test]
fn font_families_match_pdf_writer_resources() {
    let mut page = Page::with_geometry(200.0, 300.0, 20.0);
    page.lines.push(Line {
        x: 20.0,
        y: 250.0,
        size: 12.0,
        segments: vec![
            Segment { text: "plain".to_string(), bold: false, italic: false, mono: false },
            Segment { text: "bold".to_string(), bold: true, italic: true, mono: false },
            Segment { text: "italic".to_string(), bold: false, italic: true, mono: false },
            Segment { text: "code".to_string(), bold: true, italic: true, mono: true },
        ],
        width: 60.0,
        link: None,
        tag: Some(Tag::Code),
        block: 1,
    });
    let output = pdf_pages_to_display_list(&[page], 1).expect("page converts");
    let fonts: Vec<&str> = output
        .display_list
        .text_runs
        .iter()
        .map(|run| run.font_family.as_str())
        .collect();
    assert_eq!(
        fonts,
        vec!["Helvetica", "Helvetica-Bold", "Helvetica-Oblique", "Courier"]
    );
    assert_eq!(output.validate(), Ok(()));
}

#[test]
fn invalid_pdf_geometry_is_rejected_before_validation_can_accept_it() {
    let mut page = sample_page();
    page.width = f32::NAN;
    assert_eq!(
        pdf_pages_to_display_list(&[page], 1).unwrap_err(),
        PdfDisplayListError::InvalidGeometry("page width")
    );

    let mut page = sample_page();
    page.lines[0].size = 0.0;
    assert_eq!(
        pdf_pages_to_display_list(&[page], 1).unwrap_err(),
        PdfDisplayListError::InvalidGeometry("line size")
    );

    let mut page = sample_page();
    page.lines[0].width = -1.0;
    assert_eq!(
        pdf_pages_to_display_list(&[page], 1).unwrap_err(),
        PdfDisplayListError::InvalidGeometry("line width")
    );

    let mut page = sample_page();
    page.images[0].width = -1.0;
    assert_eq!(
        pdf_pages_to_display_list(&[page], 1).unwrap_err(),
        PdfDisplayListError::InvalidGeometry("image width")
    );

    let mut page = sample_page();
    page.rules[0].stroke = -0.5;
    assert_eq!(
        pdf_pages_to_display_list(&[page], 1).unwrap_err(),
        PdfDisplayListError::InvalidGeometry("rule stroke width")
    );

    let mut page = sample_page();
    page.height = 0.0;
    assert_eq!(
        pdf_pages_to_display_list(&[page], 1).unwrap_err(),
        PdfDisplayListError::DisplayList(DisplayListError::EmptyGeometry("page bounds"))
    );
}

#[test]
fn render_pdf_display_list_preserves_current_pdf_bytes_and_geometry() {
    let html = "<h1 id=\"intro\">Title</h1><p><strong>Bold</strong> text</p>\
                <table><tr><td>A</td><td>B</td></tr></table>";
    let options = PdfOptions::default();
    let baseline = render_pdf(html, &options).expect("baseline PDF renders");
    let (pdf, output) =
        render_pdf_display_list(html, &options, 99).expect("portable PDF render succeeds");
    assert_eq!(pdf, baseline, "adapter must not change PDF bytes");
    assert_eq!(output.source_revision, 99);
    assert_eq!(output.validate(), Ok(()));
    assert!(!output.display_list.text_runs.is_empty());
    assert!(
        output
            .display_list
            .text_runs
            .iter()
            .any(|run| run.font_family == "Helvetica-Bold"),
        "bold runs keep their styled font family"
    );
    assert!(
        !output.display_list.paths.is_empty(),
        "table borders become ruled paths"
    );
    assert!(output
        .display_list
        .diagnostics
        .iter()
        .any(|diagnostic| diagnostic.code == "pdf-glyph-advance-approximate"
            && diagnostic.approximate));
}

#[test]
fn strict_render_refusal_is_preserved_by_display_list_renderer() {
    let html = "<p>Before</p><iframe src=\"https://example.com\"></iframe>";
    let options = PdfOptions {
        strict: true,
        ..PdfOptions::default()
    };
    let result = render_pdf_display_list(html, &options, 1);
    assert!(matches!(
        result,
        Err(PdfDisplayListError::Pdf(crate::pdf::PdfError::UnsupportedBlock { ref tag }))
            if tag.as_str() == "iframe"
    ));
}
