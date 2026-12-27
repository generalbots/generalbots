use super::{
    blocks_to_constrained_document, paginate_blocks, render_pdf_with_pagination_preview,
    PaginationPreviewError, PdfPaginationPreview,
};
use botooxml::pagination::{PaginationError, PaginatedPreview, PreviewFailure, PreviewQuality};
use crate::pdf::{
    layout_pages, layout_pages_with_geometry, parse_blocks, render_pdf, Block, BlockKind,
    HeaderFooter, PageGeometry, PdfError, PdfOptions, Table, TableCell, TableRow,
};

fn two_page_html() -> &'static str {
    "<h1>Title</h1><p>Body text</p>\
     <div class=\"gb-doc-page-break\"></div><p>Second page</p>\
     <div class=\"docs-footer-zone\">Footer {{page}}/{{pages}}</div>"
}

#[test]
fn production_pdf_export_service_runs_pagination_preview_without_changing_bytes() {
    let html = two_page_html();
    let options = PdfOptions::default();
    let baseline = render_pdf(html, &options).expect("baseline PDF renders");
    let rendered = render_pdf_with_pagination_preview(html, &options).expect("service PDF renders");
    assert_eq!(rendered.pdf, baseline, "preview must not change PDF bytes");
    assert!(rendered.pagination_warning().is_none());
    let preview = match rendered.pagination {
        PdfPaginationPreview::Ready(preview) => preview,
        PdfPaginationPreview::Fallback(error) => panic!("unexpected fallback: {error}"),
    };
    assert_eq!(preview.page_count, 2);
    assert_eq!(preview.quality, PreviewQuality::Exact);
    assert_eq!(
        preview.pages.first().and_then(|page| page.lines.first()).map(|line| line.text.as_str()),
        Some("Title")
    );
    assert_eq!(
        preview.pages.get(1).and_then(|page| page.lines.first()).map(|line| line.text.as_str()),
        Some("Second page")
    );
    assert_eq!(
        preview.header_footer.first().and_then(|hf| hf.footer.as_deref()),
        Some("Footer 1/2")
    );
    assert_eq!(
        preview.header_footer.get(1).and_then(|hf| hf.footer.as_deref()),
        Some("Footer 2/2")
    );
}

#[test]
fn production_adapter_marks_unsupported_images_complex_tables_and_inline_emphasis_approximate() {
    let html = "<p>Before <em>italic</em></p>\
                <img alt=\"diagram\" src=\"data:image/png;base64,AAAA\">\
                <table><tr><td colspan=\"2\">Wide</td></tr>\
                <tr><td>A</td><td>B</td></tr></table><p>After</p>";
    let options = PdfOptions::default();
    let baseline = render_pdf(html, &options).expect("baseline PDF renders");
    let rendered = render_pdf_with_pagination_preview(html, &options).expect("service PDF renders");
    assert_eq!(rendered.pdf, baseline);
    let preview = match rendered.pagination {
        PdfPaginationPreview::Ready(preview) => preview,
        PdfPaginationPreview::Fallback(error) => panic!("unexpected fallback: {error}"),
    };
    assert_eq!(preview.quality, PreviewQuality::Approximate);
    for code in ["unresolved-float", "nested-table", "inline-emphasis-approximate"] {
        assert!(
            preview.diagnostics.iter().any(|item| item.code == code && item.approximate),
            "missing approximate diagnostic {code}"
        );
    }
    let blocks = parse_blocks(html);
    let document = blocks_to_constrained_document(
        &blocks,
        &HeaderFooter::default(),
        PageGeometry::default(),
    )
    .expect("mapping succeeds");
    assert_eq!(preview.validate_against(&document), Ok(()));
}

#[test]
fn preview_missing_paragraph_and_overflow_fail_closed() {
    let empty = Block {
        kind: BlockKind::Paragraph,
        runs: Vec::new(),
        anchor: None,
        link: None,
    };
    assert_eq!(
        paginate_blocks(&[empty], &HeaderFooter::default(), PageGeometry::default()),
        Err(PaginationPreviewError::Preview(
            PreviewFailure::MissingParagraph {
                section_index: 0,
                paragraph_index: 0,
            }
        ))
    );
    let table = Table {
        rows: vec![TableRow {
            header: false,
            cells: vec![TableCell::new("A")],
        }],
    };
    let table_block = Block {
        kind: BlockKind::Table(table),
        runs: Vec::new(),
        anchor: None,
        link: None,
    };
    let tiny = PageGeometry {
        width: 10.0,
        height: 10.0,
        margin: 1.0,
    };
    let refused = paginate_blocks(&[table_block], &HeaderFooter::default(), tiny)
        .expect_err("tiny page must overflow");
    assert!(matches!(
        refused,
        PaginationPreviewError::Pagination(PaginationError::PageOverflow { .. })
    ));
}

#[test]
fn strict_export_refusal_is_preserved_by_pagination_preview_service() {
    let html = "<p>Before</p><iframe src=\"https://example.com\"></iframe>";
    let options = PdfOptions {
        strict: true,
        ..PdfOptions::default()
    };
    let result = render_pdf_with_pagination_preview(html, &options);
    assert!(matches!(
        result,
        Err(PdfError::UnsupportedBlock { ref tag }) if tag.as_str() == "iframe"
    ));
}

#[test]
fn production_pdf_export_handler_calls_pagination_preview_service() {
    let handler = include_str!("../handlers_api/export.rs");
    assert!(handler.contains("render_pdf_with_pagination_preview"));
    assert!(handler.contains("pagination_warning"));
}

fn ready_preview(html: &str) -> PaginatedPreview {
    let options = PdfOptions::default();
    let rendered = render_pdf_with_pagination_preview(html, &options).expect("service PDF renders");
    match rendered.pagination {
        PdfPaginationPreview::Ready(preview) => preview,
        PdfPaginationPreview::Fallback(error) => panic!("unexpected fallback: {error}"),
    }
}

#[test]
fn explicit_page_breaks_collapse_identically_in_pdf_and_preview() {
    let fixtures = [
        "<div class=\"gb-doc-page-break\"></div><p>Lead</p>",
        "<p>One</p><div class=\"gb-doc-page-break\"></div><div class=\"gb-doc-page-break\"></div><p>Two</p><div class=\"gb-doc-page-break\"></div>",
        "<div class=\"gb-doc-page-break\"></div>",
        "<p>One</p><div class=\"gb-doc-page-break\"></div><p>Two</p>",
    ];
    for html in fixtures {
        let blocks = parse_blocks(html);
        let pages = layout_pages(&blocks);
        let preview = paginate_blocks(
            &blocks,
            &HeaderFooter::default(),
            PageGeometry::default(),
        )
        .expect("preview succeeds");
        assert_eq!(preview.page_count, pages.len(), "page count for {html}");
    }
    let preview = ready_preview(fixtures[1]);
    let first: Vec<&str> = preview.pages[0].lines.iter().map(|line| line.text.as_str()).collect();
    let second: Vec<&str> = preview.pages[1].lines.iter().map(|line| line.text.as_str()).collect();
    assert_eq!(first, vec!["One"]);
    assert_eq!(second, vec!["Two"]);
}

#[test]
fn heading_before_explicit_page_break_does_not_reserve_a_following_line() {
    let html = "<p>one</p><h1>Head</h1><div class=\"gb-doc-page-break\"></div><p>after</p>";
    let height_limited = PageGeometry {
        width: 595.3,
        height: 70.0,
        margin: 0.0,
    };
    let pages = layout_pages_with_geometry(
        &parse_blocks(html),
        &HeaderFooter::default(),
        height_limited,
    );
    assert_eq!(pages.len(), 2, "heading stays before the explicit break");
    assert!(pages[0].text().contains("Head"), "page 1: {}", pages[0].text());
    assert!(!pages[1].text().contains("Head"), "page 2: {}", pages[1].text());
    assert!(pages[1].text().contains("after"), "page 2: {}", pages[1].text());
    let preview = ready_preview(html);
    assert_eq!(preview.page_count, pages.len());
    assert!(preview.pages[0].lines.iter().any(|line| line.text == "Head"));
}

#[test]
fn heading_keeps_with_next_paragraph_and_last_heading_stays_without_a_blank_page() {
    let geometry = PageGeometry {
        width: 595.3,
        height: 70.0,
        margin: 0.0,
    };
    let keep_with_next = "<p>one</p><h1>Head</h1><p>after</p>";
    let pages = layout_pages_with_geometry(
        &parse_blocks(keep_with_next),
        &HeaderFooter::default(),
        geometry,
    );
    assert_eq!(pages.len(), 2);
    assert!(pages[0].text().contains("one"));
    assert!(!pages[0].text().contains("Head"));
    assert!(pages[1].text().contains("Head"));
    assert!(pages[1].text().contains("after"));

    let last_heading = "<p>one</p><h1>Head</h1>";
    let pages = layout_pages_with_geometry(
        &parse_blocks(last_heading),
        &HeaderFooter::default(),
        geometry,
    );
    assert_eq!(pages.len(), 1, "a final heading never reserves a blank page");
    let preview = ready_preview(last_heading);
    assert_eq!(preview.page_count, pages.len());
}

#[test]
fn preview_keeps_heading_with_next_paragraph_on_the_same_page_as_pdf() {
    let html = "<p>fill</p><p>fill</p><p>fill</p><p>fill</p><h1>Heading</h1><p>after</p>";
    let geometry = PageGeometry {
        width: 200.0,
        height: 100.0,
        margin: 10.0,
    };
    let pages = layout_pages_with_geometry(
        &parse_blocks(html),
        &HeaderFooter::default(),
        geometry,
    );
    assert_eq!(pages.len(), 2);
    assert!(pages[1].text().contains("Heading"));
    assert!(pages[1].text().contains("after"));

    let preview = paginate_blocks(
        &parse_blocks(html),
        &HeaderFooter::default(),
        geometry,
    )
    .expect("preview succeeds");
    assert_eq!(preview.page_count, pages.len());
    let heading_page = preview.pages.iter().find(|page| {
        page.lines.iter().any(|line| line.text == "Heading")
    }).map(|page| page.page_index);
    let next_page = preview.pages.iter().find(|page| {
        page.lines.iter().any(|line| line.text == "after")
    }).map(|page| page.page_index);
    assert_eq!(heading_page, Some(1));
    assert_eq!(heading_page, next_page);
}
