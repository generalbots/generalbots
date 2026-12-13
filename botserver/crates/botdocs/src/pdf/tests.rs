//! Structural guarantees of the PDF exporter (#2250, #2251, #3196).

use super::*;
use crate::storage_docx::PAGE_BREAK_MARKER;
use base64::Engine as _;

/// Counts page objects: `/Type /Page /Parent` is emitted only for pages,
/// never for the `/Type /Pages` tree node.
fn page_count(pdf: &[u8]) -> usize {
    String::from_utf8_lossy(pdf)
        .matches("/Type /Page /Parent")
        .count()
}

fn stream_text(pdf: &[u8]) -> String {
    String::from_utf8_lossy(pdf).into_owned()
}

#[test]
fn two_page_document_exports_two_pdf_pages() {
    let html = format!(
        "<h1>Currículo</h1>\
         <h2>Experiência</h2><p>Gerente de projetos</p>\
         {PAGE_BREAK_MARKER}\
         <h2>Formação</h2><p>MBA em gestão</p>"
    );

    let pages = layout_pages(&parse_blocks(&html));
    assert_eq!(
        pages.len(),
        2,
        "the page-break marker must start a new page"
    );
    assert!(
        pages[0].text().contains("Experi"),
        "page 1 keeps its section"
    );
    assert!(
        pages[1].text().contains("Forma"),
        "page 2 starts the new section"
    );

    let pdf = html_to_pdf(&html);
    assert_eq!(page_count(&pdf), 2, "the PDF must expose two pages");
    assert!(stream_text(&pdf).contains("(Gerente de projetos) Tj"));
}

#[test]
fn editor_page_break_is_honoured_too() {
    // Ctrl+Enter in the editor emits `<hr class="gb-page-break">`.
    let pdf = html_to_pdf("<p>primeira</p><hr class=\"gb-page-break\"><p>segunda</p>");
    assert_eq!(page_count(&pdf), 2);
}

#[test]
fn numbered_clauses_keep_their_numbering_and_order() {
    let html = "<h1>Contrato de Prestação de Serviços</h1>\
                <p>Partes: Contratante e Contratada.</p>\
                <ol>\
                  <li>Objeto do contrato</li>\
                  <li>Prazo de vigência</li>\
                  <li>Valor e forma de pagamento</li>\
                </ol>";

    let pages = layout_pages(&parse_blocks(html));
    assert_eq!(pages.len(), 1);
    let text = pages[0].text();
    assert!(text.contains("1. Objeto do contrato"), "clause 1: {text}");
    assert!(text.contains("2. Prazo de vigência"), "clause 2: {text}");
    assert!(
        text.contains("3. Valor e forma de pagamento"),
        "clause 3: {text}"
    );

    let pdf = stream_text(&html_to_pdf(html));
    assert!(pdf.contains("(1. Objeto do contrato) Tj"));
    // ê = 0xEA is written as the WinAnsi octal escape \352.
    assert!(
        pdf.contains("(2. Prazo de vig\\352ncia) Tj"),
        "clause 2 keeps its number in the PDF stream"
    );
    assert!(pdf.contains("(3. Valor e forma de pagamento) Tj"));
    // The heading is a heading in the PDF stream, not body text.
    assert!(pdf.contains("/F2 18.0 Tf"), "h1 renders bold at 18pt");
}

#[test]
fn list_numbering_continues_from_the_start_attribute() {
    let pages = layout_pages(&parse_blocks(
        "<ol start=\"4\"><li>Quarta</li><li>Quinta</li></ol>",
    ));
    let text = pages[0].text();
    assert!(text.contains("4. Quarta"), "{text}");
    assert!(text.contains("5. Quinta"), "{text}");
}

#[test]
fn bold_runs_and_portuguese_accents_survive_export() {
    let pdf = stream_text(&html_to_pdf(
        "<p><strong>Prestação</strong> de serviços</p>",
    ));
    // ç = 0xE7 and ã = 0xE3 in WinAnsi, written as octal escapes.
    assert!(pdf.contains("Presta\\347\\343o"), "accents kept: {pdf}");
    assert!(pdf.contains("/F2 11.0 Tf"), "the bold run keeps its font");
    assert!(pdf.contains("/F1 11.0 Tf"), "the plain run keeps its font");
}

#[test]
fn toc_entries_become_internal_pdf_links() {
    let html = "<p class=\"gb-doc-toc-title\">Sumário</p>\
         <p class=\"gb-doc-toc-entry\"><a href=\"#sec-introducao\">Introdução</a></p>\
         <h1 id=\"sec-introducao\">Introdução</h1><p>Texto da proposta.</p>";

    let pages = layout_pages(&parse_blocks(html));
    assert!(
        pages.iter().any(|page| page
            .anchors
            .iter()
            .any(|(name, _)| name == "sec-introducao")),
        "the heading id must become a layout destination"
    );

    let pdf = stream_text(&html_to_pdf(html));
    assert!(
        pdf.contains("/Names [(sec-introducao) ["),
        "the destination name tree must expose the heading anchor: {pdf}"
    );
    assert!(
        pdf.contains("/Subtype /Link"),
        "the TOC line must carry a link annotation: {pdf}"
    );
    assert!(
        pdf.contains("/Dest (sec-introducao)"),
        "the link must target the heading destination: {pdf}"
    );
}

#[test]
fn no_line_is_laid_out_outside_the_page_margins() {
    let mut html = String::from("<h1>Relatório longo</h1>");
    for index in 0..120 {
        html.push_str(&format!(
            "<p>Parágrafo {index} com texto suficiente para ocupar uma linha inteira da página.</p>"
        ));
    }

    let pages = layout_pages(&parse_blocks(&html));
    assert!(pages.len() > 1, "a long document paginates");
    for page in &pages {
        for line in &page.lines {
            assert!(
                line.y >= layout::MARGIN && line.y <= layout::PAGE_HEIGHT - layout::MARGIN + 0.01,
                "line baseline {} is outside the printable area",
                line.y
            );
        }
    }
}

/// Filler paragraphs sized so the following short block lands right at the
/// bottom margin of the first page.
fn filled_document(tail: &str) -> String {
    let mut html = String::from("<h1>Relatório</h1>");
    for index in 0..35 {
        html.push_str(&format!("<p>Linha {index} de enchimento.</p>"));
    }
    html.push_str(tail);
    html
}

fn paragraph(text: &str) -> Block {
    Block {
        kind: BlockKind::Paragraph,
        runs: vec![InlineRun {
            text: text.to_string(),
            bold: false,
            italic: false,
            mono: false,
        }],
        anchor: None,
        link: None,
    }
}

#[test]
fn a_block_that_does_not_fit_moves_to_the_next_page() {
    // A deterministic page: one short paragraph leaves ten points of room, not
    // enough for the two-line block that follows.
    let mut layouter = flow::Layouter::new_with_bounds(30.0, 0.0);
    layouter.add_block(&paragraph("primeiro"));
    let target = "ALVO ".repeat(24);
    layouter.add_block(&paragraph(&target));
    let pages = layouter.finish();

    assert_eq!(pages.len(), 2, "the second block must start a new page");
    assert!(
        !pages[0].text().contains("ALVO"),
        "no line of the block may stay behind: {}",
        pages[0].text()
    );
    let on_second: usize = pages[1]
        .lines
        .iter()
        .filter(|line| line.text().contains("ALVO"))
        .count();
    assert!(
        on_second >= 2,
        "the whole block belongs to page 2, got {on_second} line(s)"
    );
}

#[test]
fn table_header_repeats_on_every_page_the_table_continues() {
    let mut html = String::from(
        "<table><thead><tr><th>Coluna A</th><th>Coluna B</th></tr></thead><tbody>",
    );
    for index in 0..60 {
        html.push_str(&format!(
            "<tr><td>Linha {index}</td><td>valor {index}</td></tr>"
        ));
    }
    html.push_str("</tbody></table>");

    let pages = layout_pages(&parse_blocks(&html));
    let table_pages: Vec<&Page> = pages
        .iter()
        .filter(|page| page.text().contains("Linha "))
        .collect();
    assert!(
        table_pages.len() >= 2,
        "the table must continue across pages, got {} page(s)",
        table_pages.len()
    );
    for page in &table_pages {
        assert!(
            page.text().contains("Coluna A"),
            "every continuation page repeats the header row"
        );
    }
}

#[test]
fn table_rows_keep_cells_in_reading_order() {
    let pages = layout_pages(&parse_blocks(
        "<table><tr><td>A1</td><td>B1</td></tr><tr><td>A2</td><td>B2</td></tr></table>",
    ));
    let text = pages[0].text();
    assert!(text.contains("A1"), "{text}");
    assert!(text.contains("B1"), "{text}");
    assert!(text.contains("A2"), "{text}");
    assert!(text.contains("B2"), "{text}");
    assert!(
        text.find("A1") < text.find("A2"),
        "rows stay in document order"
    );
}

#[test]
fn an_empty_document_produces_one_page() {
    let pdf = html_to_pdf("");
    assert_eq!(page_count(&pdf), 1, "an empty document is still a page");
    assert_eq!(layout_pages(&[]).len(), 1);
}

#[test]
fn the_export_is_deterministic() {
    let html = filled_document("<table><tr><th>A</th><th>B</th></tr></table>");
    assert_eq!(
        html_to_pdf(&html),
        html_to_pdf(&html),
        "the same document must render byte-identical output"
    );
}

#[test]
fn exported_pdf_is_tagged_with_structure_language_and_outline() {
    let html = "<html lang=\"pt-BR\"><head><title>Proposta Comercial</title></head>\
                <body><h1>Sumário Executivo</h1><p>Texto.</p></body></html>";
    let options = PdfOptions::default();
    let rendered = render_pdf(html, &options);
    assert!(rendered.is_ok(), "export failed: {:?}", rendered.err());
    let pdf = rendered.unwrap_or_default();
    let text = stream_text(&pdf);
    assert!(text.contains("/MarkInfo << /Marked true >>"), "{text}");
    assert!(text.contains("/Lang (pt-BR)"), "language tag missing");
    assert!(
        text.contains("/StructTreeRoot 7 0 R"),
        "structure tree missing"
    );
    assert!(
        text.contains("/Type /StructElem /S /H1"),
        "heading structure element missing"
    );
    assert!(text.contains("/Outlines"), "outline tree missing");
    assert!(text.contains("/Title (Proposta Comercial)"), "title missing");
    assert!(
        text.contains("/P <</MCID 1>> BDC") || text.contains("/P <</MCID 0>> BDC"),
        "content must carry marked-content tags"
    );

    let extracted = pdf_extract::extract_text_from_mem(&pdf);
    assert!(
        extracted.is_ok(),
        "the tagged PDF must stay readable: {:?}",
        extracted.err()
    );
    let plain = extracted.unwrap_or_default();
    assert!(plain.contains("Sumário Executivo"), "text lost: {plain}");
    assert!(plain.contains("Texto."), "body text lost: {plain}");
}

#[test]
fn strict_export_refuses_an_embedded_object_but_lenient_export_labels_it() {
    let html = "<p>Antes</p><iframe src=\"https://example.com\"></iframe><p>Depois</p>";
    let strict = PdfOptions {
        metadata: PdfMetadata::default(),
        strict: true,
    };
    let refused = render_pdf(html, &strict);
    assert!(refused.is_err(), "a strict export must refuse the iframe");
    if let Err(PdfError::UnsupportedBlock { tag }) = refused {
        assert_eq!(tag, "iframe");
    }

    let rendered = render_pdf(html, &PdfOptions::default());
    assert!(
        rendered.is_ok(),
        "the default export must never fail: {:?}",
        rendered.err()
    );
    let pdf = stream_text(&rendered.unwrap_or_default());
    assert!(
        pdf.contains("([object: iframe]) Tj"),
        "the lenient export must label the dropped object: {pdf}"
    );
}

#[test]
fn page_numbers_are_written_when_no_footer_is_configured() {
    let mut html = String::from("<h1>Relatório</h1>");
    for index in 0..120 {
        html.push_str(&format!("<p>Parágrafo {index} longo o bastante para paginar.</p>"));
    }
    let pdf = stream_text(&html_to_pdf(&html));
    assert!(pdf.contains("(1 / "), "the first page number is printed");
    assert!(pdf.contains("(2 / "), "the second page number is printed");
}

#[test]
fn a_configured_footer_wins_over_the_automatic_page_number() {
    let html = "<div class=\"docs-footer-zone\">Confidencial — {{page}}/{{pages}}</div>\
                <p>Corpo</p>";
    let pdf = stream_text(&html_to_pdf(html));
    assert!(pdf.contains("Confidencial"), "footer text missing");
    assert!(!pdf.contains("(1 / 1) Tj"), "automatic number must yield");
}

#[test]
fn a_footer_start_offset_renumbers_the_first_page() {
    let html = "<div class=\"docs-footer-zone\" data-gb-page-start=\"3\">Page {page} of {pages}</div>\
                <p>Corpo</p>";
    let pdf = stream_text(&html_to_pdf(html));
    assert!(pdf.contains("Page 3 of 3"), "first page must start at 3 and count from there: {pdf}");
}

#[test]
fn jpeg_data_uri_is_embedded_as_an_image_xobject() {
    // Minimal JPEG: SOI, APP0, SOF0 (200×100, 3 components), EOI.
    let jpeg: Vec<u8> = vec![
        0xFF, 0xD8, 0xFF, 0xE0, 0x00, 0x04, 0x00, 0x00, 0xFF, 0xC0, 0x00, 0x0B, 0x08, 0x00, 0x64,
        0x00, 0xC8, 0x03, 0x01, 0x11, 0x00, 0xFF, 0xD9,
    ];
    let encoded = base64::engine::general_purpose::STANDARD.encode(&jpeg);
    let html = format!(
        "<p>Antes</p><img src=\"data:image/jpeg;base64,{encoded}\" alt=\"foto do produto\"><p>Depois</p>"
    );
    let pdf = html_to_pdf(&html);
    let text = stream_text(&pdf);
    assert!(text.contains("/Subtype /Image"), "image XObject missing");
    assert!(text.contains("/Filter /DCTDecode"), "JPEG passthrough missing");
    assert!(text.contains("/Width 200"), "declared width missing");
    assert!(text.contains("/Height 100"), "declared height missing");
    assert!(text.contains("/Im0 Do"), "the image must be painted");
}

#[test]
fn an_unembeddable_image_keeps_its_alternative_text() {
    let pdf = stream_text(&html_to_pdf(
        "<p>x</p><img src=\"https://example.com/a.png\" alt=\"gráfico de vendas\"><p>y</p>",
    ));
    assert!(
        pdf.contains("[image: gr"),
        "the placeholder must carry the alt text: {pdf}"
    );
}
