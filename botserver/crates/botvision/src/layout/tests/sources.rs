//! Reading tests: the PDF text layer, image headers, classification and
//! rotation (#3091).

use super::{encrypted_pdf, minimal_pdf, page, png_header, word};
use crate::layout::errors::LayoutError;
use crate::layout::geometry;
use crate::layout::images;
use crate::layout::pdf;
use crate::layout::raw::{RawPage, RawWord};
use crate::layout::types::{BoundingBox, PageStatus, SourceKind};
use crate::layout::{LayoutSource, MissingEngine, ParseOptions, classify, parse_document};

#[test]
fn a_pdf_text_layer_is_read_with_boxes() {
    let pages = pdf::read_pages(&minimal_pdf("Invoice total 42.00"), 10).expect("valid PDF");
    assert_eq!(pages.len(), 1);
    let page = pages[0].normalize();
    let text = page
        .words
        .iter()
        .map(|word| word.text.clone())
        .collect::<Vec<_>>()
        .join(" ");
    assert!(text.contains("Invoice"), "unexpected text: {text}");
    assert!(text.contains("42.00"), "unexpected text: {text}");
    for word in &page.words {
        assert!(word.bbox.is_valid(), "invalid box: {:?}", word.bbox);
        assert!(word.font_ratio > 0.0, "no font size captured");
    }
}

#[test]
fn a_truncated_pdf_is_a_corrupt_file() {
    let error = pdf::read_pages(b"%PDF-1.4 and then nothing", 10)
        .expect_err("a truncated document must fail");
    assert_eq!(error, LayoutError::CorruptFile);
}

#[test]
fn an_encrypted_pdf_fails_without_leaking_a_path() {
    match pdf::read_pages(&encrypted_pdf(), 10) {
        Ok(pages) => assert!(pages.is_empty(), "an encrypted PDF must not parse"),
        Err(error) => {
            assert!(error.is_file_error(), "unexpected error: {error}");
            let message = error.message();
            assert!(!message.contains("src/"), "leaked path: {message}");
            assert!(!message.contains("panicked"), "leaked panic: {message}");
        }
    }
}

#[test]
fn payloads_are_classified_from_their_magic_bytes() {
    assert_eq!(
        classify(b"%PDF-1.7\nrest of a document", "application/octet-stream").expect("PDF magic"),
        SourceKind::Pdf
    );
    assert_eq!(
        classify(b"GIF89a and more", "application/octet-stream").expect("image magic"),
        SourceKind::Image
    );
    assert_eq!(
        classify(b"plain text without a header", "application/pdf").expect("declared PDF"),
        SourceKind::Pdf
    );
    assert_eq!(
        classify(b"plain text", "text/plain").unwrap_err(),
        LayoutError::UnsupportedMedia
    );
}

#[test]
fn image_headers_give_the_page_size() {
    let info = images::detect(&png_header(800, 600)).expect("PNG header");
    assert_eq!((info.width, info.height), (800, 600));

    let jpeg = vec![
        0xff, 0xd8, 0xff, 0xe0, 0x00, 0x10, b'J', b'F', b'I', b'F', 0x00, 0x01, 0x01, 0x00, 0x00,
        0x01, 0x00, 0x01, 0x00, 0x00, 0xff, 0xc0, 0x00, 0x11, 0x08, 0x02, 0x00, 0x01, 0x40, 0x03,
        0x01, 0x22, 0x00, 0x02, 0x11, 0x01, 0x03, 0x11, 0x01, 0xff, 0xd9,
    ];
    let info = images::detect(&jpeg).expect("JPEG header");
    assert_eq!((info.width, info.height), (320, 512));

    assert!(images::detect(b"not an image at all").is_none());
}

#[test]
fn rotation_moves_the_frame() {
    assert_eq!(geometry::visual_page_size(0, 600.0, 800.0), (600.0, 800.0));
    assert_eq!(geometry::visual_page_size(90, 600.0, 800.0), (800.0, 600.0));
    // The top-left corner of a portrait page ends up top-right when the reader
    // rotates it 90 degrees clockwise; 180 puts it bottom-right and 270 — a
    // quarter turn the other way — puts it bottom-left of the landscape frame.
    assert_eq!(
        geometry::visual_point(0.0, 0.0, 90, 600.0, 800.0),
        (800.0, 0.0)
    );
    assert_eq!(
        geometry::visual_point(0.0, 0.0, 270, 600.0, 800.0),
        (0.0, 600.0)
    );
    assert_eq!(
        geometry::visual_point(0.0, 0.0, 180, 600.0, 800.0),
        (600.0, 800.0)
    );
    let (rect, width, height) = geometry::visual_rect(0.0, 0.0, 600.0, 800.0, 90, 600.0, 800.0);
    assert_eq!((width, height), (800.0, 600.0));
    assert_eq!(rect, (0.0, 0.0, 800.0, 600.0));
}

#[test]
fn a_rotated_page_reads_left_to_right() {
    let raw = RawPage {
        page: 1,
        width: 600.0,
        height: 800.0,
        rotation_deg: 90,
        words: vec![RawWord {
            text: "corner".to_string(),
            x0: 0.0,
            y0: 0.0,
            x1: 60.0,
            y1: 40.0,
            font_size: 16.0,
            starts_line: false,
        }],
        error: None,
    };
    let rotated = raw.normalize();
    assert_eq!((rotated.width, rotated.height), (800.0, 600.0));
    let word = &rotated.words[0];
    assert!(word.bbox.x > 0.9, "unexpected x: {:?}", word.bbox);
    assert!(word.bbox.y < 0.2, "unexpected y: {:?}", word.bbox);
}

#[test]
fn boxes_are_clamped_and_overlap_measured() {
    let box_ = BoundingBox::new(-0.5, 2.0, 0.2, 0.4);
    assert_eq!(box_.x, 0.0);
    assert!(box_.height <= 0.0, "out-of-frame height must collapse");
    let wide = BoundingBox::new(0.0, 0.0, 0.5, 0.5);
    let inner = BoundingBox::new(0.0, 0.0, 0.25, 0.25);
    assert_eq!(inner.overlap_ratio(wide), 1.0);
    assert!(wide.overlap_ratio(inner) < 1.0);
    let other = BoundingBox::new(0.6, 0.6, 0.2, 0.2);
    assert_eq!(wide.overlap_ratio(other), 0.0);
}

#[test]
fn gaps_and_clusters_expose_columns() {
    let gaps = geometry::uncovered_gaps(&[(0.0, 0.4), (0.6, 1.0), (0.01, 0.39)], 0.05);
    assert_eq!(gaps, vec![(0.4, 0.6)]);
    let centres = geometry::cluster_centres(&[0.0, 0.001, 0.5, 0.501], 0.01);
    assert_eq!(centres.len(), 2);
    assert_eq!(geometry::median(&[3.0, 1.0, 2.0]), 2.0);
    assert_eq!(geometry::median(&[]), 0.0);
}

#[tokio::test]
async fn a_valid_pdf_parses_without_an_engine() {
    let source = LayoutSource::new(
        minimal_pdf("Invoice total 42.00"),
        "invoice.pdf",
        "application/pdf",
    );
    let document = parse_document(&source, &ParseOptions::default(), &MissingEngine, None)
        .await
        .expect("a born-digital PDF parses");
    assert_eq!(document.page_count, 1);
    assert_eq!(document.source, SourceKind::Pdf);
    assert!(
        document.searchable_text.contains("Invoice"),
        "searchable: {}",
        document.searchable_text
    );
    assert!(
        document.markdown.contains("Invoice"),
        "markdown: {}",
        document.markdown
    );
    assert!(
        document.warnings.is_empty(),
        "warnings: {:?}",
        document.warnings
    );
}

#[tokio::test]
async fn a_small_payload_is_refused_before_any_parsing() {
    let source = LayoutSource::new(vec![1, 2, 3], "tiny.pdf", "application/pdf");
    let error = parse_document(&source, &ParseOptions::default(), &MissingEngine, None)
        .await
        .expect_err("a three byte file is not a document");
    assert_eq!(error, LayoutError::CorruptFile);
}

#[tokio::test]
async fn an_image_without_an_engine_reports_the_page_as_failed() {
    let source = LayoutSource::new(png_header(800, 648), "receipt.png", "image/png");
    let document = parse_document(&source, &ParseOptions::default(), &MissingEngine, None)
        .await
        .expect("an image parses even without an engine");
    assert_eq!(document.page_count, 1);
    assert_eq!(document.pages[0].status, PageStatus::Failed);
    assert!(
        document
            .warnings
            .iter()
            .any(|warning| warning.contains("not configured")),
        "warnings: {:?}",
        document.warnings
    );
}
