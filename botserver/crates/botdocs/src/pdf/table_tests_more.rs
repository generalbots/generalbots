//! Extended #4209 regressions: structured cell blocks, borders, row keep,
//! exact rowspan/Q1-Q2 geometry, ENDMARK order, mixed cells and orientation.

use crate::pdf::flow::Layouter;
use crate::pdf::model::{Line, Page, PageGeometry, MARGIN};
use crate::pdf::table::{CellBlockKind, Table, TableCell, TableRow};
use crate::pdf::{
    layout_pages, layout_pages_with_geometry, parse_blocks, Block, BlockKind, HeaderFooter,
};

fn tables(blocks: &[Block]) -> Vec<&Table> {
    blocks
        .iter()
        .filter_map(|block| match &block.kind {
            BlockKind::Table(table) => Some(table),
            _ => None,
        })
        .collect()
}

fn line_by_text<'a>(pages: &'a [Page], text: &str) -> Option<&'a Line> {
    pages
        .iter()
        .flat_map(|page| page.lines.iter())
        .find(|line| line.text() == text)
}

fn x_of(pages: &[Page], text: &str) -> f32 {
    match line_by_text(pages, text) {
        Some(line) => line.x,
        None => {
            assert!(false, "expected a line with text {text:?}");
            0.0
        }
    }
}

fn tokens(count: usize, prefix: &str) -> Vec<String> {
    (1..=count).map(|index| format!("{prefix}{index:04}")).collect()
}

fn assert_tokens_once_in_order(pages: &[Page], tokens: &[String], end_marker: &str) {
    let text = pages
        .iter()
        .map(Page::text)
        .collect::<Vec<_>>()
        .join("\n");
    let mut cursor = 0usize;
    for token in tokens.iter().map(|token| token.as_str()).chain([end_marker]) {
        assert_eq!(
            text.matches(token).count(),
            1,
            "token {token} must appear exactly once"
        );
        match text[cursor..].find(token) {
            Some(offset) => cursor += offset + token.len(),
            None => assert!(false, "token {token} is missing or out of order"),
        }
    }
}

fn assert_no_text_overlap(pages: &[Page]) {
    for (page_index, page) in pages.iter().enumerate() {
        for i in 0..page.lines.len() {
            for j in (i + 1)..page.lines.len() {
                let a = &page.lines[i];
                let b = &page.lines[j];
                let x_overlap = a.x < b.x + b.width - 0.1 && b.x < a.x + a.width - 0.1;
                let y_overlap = a.y < b.y + b.size - 0.1 && b.y < a.y + a.size - 0.1;
                assert!(
                    !(x_overlap && y_overlap),
                    "page {page_index}: lines {:?} and {:?} overlap",
                    a.text(),
                    b.text()
                );
            }
        }
    }
}

#[test]
fn structured_cell_blocks_preserve_paragraphs_nested_blocks_and_formatting() {
    let html = "<table><tr><td>\
        <div><p><strong>Bold</strong> para</p>\
        <p>Second <em>italic</em> <code>mono</code></p>\
        <ul><li>nested item</li></ul></div>\
        </td></tr></table>";
    let blocks = parse_blocks(html);
    let parsed = tables(&blocks);
    assert_eq!(parsed.len(), 1, "one table block");
    let Some(table) = parsed.first() else {
        return;
    };
    let cell = &table.rows[0].cells[0];
    assert_eq!(cell.blocks.len(), 3, "two paragraphs and a nested list item");
    assert_eq!(cell.blocks[0].kind, CellBlockKind::Paragraph);
    assert_eq!(cell.blocks[1].kind, CellBlockKind::Paragraph);
    assert!(
        matches!(cell.blocks[2].kind, CellBlockKind::ListItem { .. }),
        "nested list item keeps its structured block kind"
    );
    assert!(cell.blocks[0].runs.iter().any(|run| run.bold));
    assert!(cell.blocks[1].runs.iter().any(|run| run.italic));
    assert!(cell.blocks[1].runs.iter().any(|run| run.mono));
    assert!(
        !cell.text.contains("Bold paraSecond"),
        "paragraphs must not concatenate: {}",
        cell.text
    );

    let pages = layout_pages(&blocks);
    let bold_line = match line_by_text(&pages, "Bold para") {
        Some(line) => line,
        None => {
            assert!(false, "first paragraph line missing");
            return;
        }
    };
    assert!(
        bold_line
            .segments
            .iter()
            .any(|segment| segment.text.contains("Bold") && segment.bold),
        "bold formatting lost in table cell"
    );
    let second = match line_by_text(&pages, "Second italic mono") {
        Some(line) => line,
        None => {
            assert!(false, "second paragraph line missing");
            return;
        }
    };
    assert!(
        second
            .segments
            .iter()
            .any(|segment| segment.text.contains("italic") && segment.italic),
        "italic formatting lost in table cell"
    );
    assert!(
        second
            .segments
            .iter()
            .any(|segment| segment.text.contains("mono") && segment.mono),
        "monospace formatting lost in table cell"
    );
    let nested = pages
        .iter()
        .flat_map(|page| page.lines.iter())
        .any(|line| line.text().contains("nested item"));
    assert!(nested, "nested block text missing");
    assert_eq!(
        crate::pdf::table::wrap_cell("alpha beta", 100.0),
        vec!["alpha beta".to_string()]
    );
}

#[test]
fn rowspan_q1_q2_case_keeps_alignment_and_paragraph_boundaries() {
    let html = "<table><tr><td rowspan=\"2\"><p>One</p><p>Two</p></td><td>Q1</td></tr>\
                <tr><td>Q2</td></tr></table>";
    let blocks = parse_blocks(html);
    let pages = layout_pages(&blocks);
    let one = match line_by_text(&pages, "One") {
        Some(line) => line,
        None => {
            assert!(false, "One paragraph line missing");
            return;
        }
    };
    let two = match line_by_text(&pages, "Two") {
        Some(line) => line,
        None => {
            assert!(false, "Two paragraph line missing");
            return;
        }
    };
    assert!(one.y > two.y, "One and Two are separate paragraphs/lines");
    assert_eq!(one.x, two.x, "rowspan cell paragraphs share the column x");
    let q1_x = x_of(&pages, "Q1");
    let q2_x = x_of(&pages, "Q2");
    assert!((q1_x - q2_x).abs() < 0.01, "Q2 aligns with Q1 at {q1_x}");
    assert!(q1_x > one.x + 1.0, "Q1/Q2 stay in the second column");
    assert!(one.x >= MARGIN - 0.01, "rowspan cell stays inside margins");
}

#[test]
fn header_keeps_with_first_body_row_and_borders_repeat_at_page_breaks() {
    let table = Table {
        rows: vec![
            TableRow {
                header: true,
                cells: vec![TableCell::new("H"), TableCell::new("H2")],
            },
            TableRow {
                header: false,
                cells: vec![TableCell::new("B1"), TableCell::new("B2")],
            },
        ],
    };
    let intro = Block {
        kind: BlockKind::Paragraph,
        runs: vec![crate::pdf::InlineRun {
            text: "intro".to_string(),
            bold: false,
            italic: false,
            mono: false,
        }],
        anchor: None,
        link: None,
    };
    let table_block = Block {
        kind: BlockKind::Table(table),
        runs: Vec::new(),
        anchor: None,
        link: None,
    };
    let mut layouter = Layouter::new_with_bounds(50.0, 0.0);
    layouter.add_block(&intro);
    layouter.add_block(&table_block);
    let pages = layouter.finish();
    assert_eq!(pages.len(), 2, "header and first body row move together");
    assert!(!pages[0].text().contains('H'), "no header-only page left behind");
    assert!(pages[1].text().contains('H') && pages[1].text().contains("B1"));
    assert!(!pages[1].rules.is_empty(), "cell borders drawn with the table");
    for rule in &pages[1].rules {
        assert!(rule.width > 1.0 && rule.height > 1.0);
        assert!(rule.stroke > 0.0);
        assert!(
            rule.x >= 0.0
                && rule.x + rule.width <= pages[1].width + 0.01
                && rule.y >= 0.0
                && rule.y + rule.height <= pages[1].height + 0.01,
            "border escaped the page"
        );
    }

    let long: String = tokens(1000, "b")
        .into_iter()
        .collect::<Vec<_>>()
        .join(" ");
    let html = format!(
        "<table><thead><tr><th>BorderHead</th><th>Side</th></tr></thead>\
         <tbody><tr><td>{long}</td><td>note</td></tr></tbody></table>"
    );
    let pages = layout_pages(&parse_blocks(&html));
    assert!(pages.len() >= 2, "long row continues across pages");
    for page in &pages {
        if page.text().contains('b') && page.text().contains("BorderHead") {
            assert!(
                page.rules.len() >= 2,
                "continuation page redraws borders (rules={})",
                page.rules.len()
            );
            assert!(
                page.rules.iter().any(|rule| rule.height > 12.0),
                "borders span the painted slice on every page"
            );
        }
    }
}

#[test]
fn endmark_document_has_no_blank_leading_page_and_tokens_in_order() {
    let body_tokens = tokens(2000, "w");
    let long = body_tokens.join(" ");
    let html = format!(
        "<table><tr><th>Heading</th></tr>\
         <tr><td>{long} ENDMARK</td></tr></table>"
    );
    let pages = layout_pages(&parse_blocks(&html));
    assert!(pages.len() >= 3, "oversized row spans several pages");
    assert!(!pages[0].is_empty(), "first page cannot be blank");
    assert!(
        pages[0].text().contains("Heading") && pages[0].text().contains("w0001"),
        "first page must contain the heading and body, not header only"
    );
    assert_no_text_overlap(&pages);
    assert_tokens_once_in_order(&pages, &body_tokens, "ENDMARK");
}

#[test]
fn mixed_short_and_tall_cells_keep_order_and_no_overlap() {
    let tall_tokens = tokens(1200, "m");
    let long = tall_tokens.join(" ");
    let html = format!(
        "<table><thead><tr><th>Heading</th><th>Short</th></tr></thead><tbody>\
           <tr><td>{long} ENDMARK</td><td>short cell</td></tr>\
           <tr><td>after row</td><td>tail cell</td></tr>\
         </tbody></table>"
    );
    let pages = layout_pages(&parse_blocks(&html));
    assert!(pages.len() >= 2, "mixed row continues across pages");
    assert!(
        pages[0].text().contains("Heading") && pages[0].text().contains("m0001"),
        "no leading header-only page"
    );
    assert_no_text_overlap(&pages);
    assert_tokens_once_in_order(&pages, &tall_tokens, "ENDMARK");
    let all_text = pages.iter().map(Page::text).collect::<Vec<_>>().join("\n");
    assert_eq!(all_text.matches("short cell").count(), 1);
    assert_eq!(all_text.matches("after row").count(), 1);
    assert_eq!(all_text.matches("tail cell").count(), 1);
    for page in &pages {
        assert!(!page.is_empty(), "no blank page inside the table");
        for line in &page.lines {
            assert!(line.y >= MARGIN - 0.01 && line.y <= page.height - MARGIN + 0.01);
        }
    }
}

#[test]
fn portrait_and_landscape_keep_every_token_and_page_geometry() {
    let body_tokens = tokens(1000, "p");
    let long = body_tokens.join(" ");
    let html = format!(
        "<table><thead><tr><th>GeoHead</th><th>Other</th></tr></thead>\
         <tbody><tr><td>{long} ENDMARK</td><td>side</td></tr></tbody></table>"
    );
    let blocks = parse_blocks(&html);
    let portrait = PageGeometry::a4_portrait();
    let landscape = PageGeometry::a4_landscape();
    let portrait_pages =
        layout_pages_with_geometry(&blocks, &HeaderFooter::default(), portrait);
    let landscape_pages =
        layout_pages_with_geometry(&blocks, &HeaderFooter::default(), landscape);
    for page in &portrait_pages {
        assert!((page.width - portrait.width).abs() < 0.01);
        assert!((page.height - portrait.height).abs() < 0.01);
        assert!(page.width < page.height, "portrait is taller than wide");
    }
    for page in &landscape_pages {
        assert!((page.width - landscape.width).abs() < 0.01);
        assert!((page.height - landscape.height).abs() < 0.01);
        assert!(page.width > page.height, "landscape is wider than tall");
    }
    assert_no_text_overlap(&portrait_pages);
    assert_no_text_overlap(&landscape_pages);
    assert_tokens_once_in_order(&portrait_pages, &body_tokens, "ENDMARK");
    assert_tokens_once_in_order(&landscape_pages, &body_tokens, "ENDMARK");
    assert!(
        landscape_pages.len() <= portrait_pages.len(),
        "wider landscape pages cannot need more pages for the same row"
    );
    assert!(portrait_pages.iter().all(|page| !page.rules.is_empty()));
    assert!(landscape_pages.iter().all(|page| !page.rules.is_empty()));
}

#[test]
fn headers_spanning_columns_repeat_with_geometry_on_continuation() {
    let long = format!("{} ENDMARK", tokens(1000, "h").join(" "));
    let html = format!(
        "<table><thead><tr><th>L</th><th colspan=\"2\">SPANHEAD</th><th>Tail</th></tr></thead>\
         <tbody>\
           <tr><td>a</td><td>b</td><td>c</td><td>d</td></tr>\
           <tr><td>lead</td><td colspan=\"2\">{long}</td><td>tail</td></tr>\
         </tbody></table>"
    );
    let blocks = parse_blocks(&html);
    let parsed = tables(&blocks);
    let Some(table) = parsed.first() else {
        assert!(false, "table must parse");
        return;
    };
    assert_eq!(table.rows[0].cells[1].colspan, 2);
    let pages = layout_pages(&blocks);
    assert!(pages.len() >= 2, "row continues onto a second page");
    let span_x = x_of(&pages, "SPANHEAD");
    let tail_x = x_of(&pages, "Tail");
    assert!(tail_x > span_x + 1.0, "spanning header columns keep geometry");
    for page in &pages {
        let text = page.text();
        if text.contains('h') && text.contains("SPANHEAD") {
            for line in &page.lines {
                if line.text() == "SPANHEAD" {
                    assert!((line.x - span_x).abs() < 0.01);
                }
                if line.text() == "Tail" {
                    assert!((line.x - tail_x).abs() < 0.01);
                }
            }
        }
    }
    assert_tokens_once_in_order(&pages, &tokens(1000, "h"), "ENDMARK");
}

#[test]
fn row_that_fits_whole_moves_intact_to_the_next_page() {
    let table = Table {
        rows: vec![
            TableRow {
                header: false,
                cells: vec![TableCell::new("short")],
            },
            TableRow {
                header: false,
                cells: vec![TableCell::new("alpha\nbeta\ngamma")],
            },
        ],
    };
    let block = Block {
        kind: BlockKind::Table(table),
        runs: Vec::new(),
        anchor: None,
        link: None,
    };
    let mut layouter = Layouter::new_with_bounds(50.0, 0.0);
    layouter.add_block(&block);
    let pages = layouter.finish();
    assert_eq!(pages.len(), 2, "the taller row moved whole to page 2");
    assert!(pages[0].text().contains("short"));
    let first = &pages[1].text();
    for line in ["alpha", "beta", "gamma"] {
        assert!(
            first.contains(line),
            "the keep-together row must keep every line on one page: {first}"
        );
    }
    assert!(!pages[0].text().contains("beta"), "no line of the row split onto page 1");
}
