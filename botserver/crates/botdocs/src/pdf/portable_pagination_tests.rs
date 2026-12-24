use super::{
    blocks_to_constrained_document, paginate_blocks, render_pdf_with_pagination_preview,
    PaginationPreviewError, PdfPaginationPreview,
};
use botooxml::pagination::{PaginationError, PreviewFailure, PreviewQuality};
use crate::pdf::{
    parse_blocks, render_pdf, Block, BlockKind, HeaderFooter, PageGeometry, PdfError, PdfOptions,
    Table, TableCell, TableRow,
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
    let handler = include_str!("../../handlers_api/export.rs");
    assert!(handler.contains("render_pdf_with_pagination_preview"));
    assert!(handler.contains("pagination_warning"));
}
