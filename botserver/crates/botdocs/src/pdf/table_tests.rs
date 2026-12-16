//! Regression tests for PDF table pagination, long cells and merged columns
//! (#4209).

use crate::pdf::{
    layout_pages, parse_blocks, BlockKind, Line, Page, MARGIN, PAGE_HEIGHT,
};

fn line_by_text<'a>(pages: &'a [Page], text: &str) -> Option<&'a Line> {
    pages
        .iter()
        .flat_map(|page| page.lines.iter())
        .find(|line| line.text() == text)
}

fn x_or_fail(pages: &[Page], text: &str) -> f32 {
    match line_by_text(pages, text) {
        Some(line) => line.x,
        None => {
            assert!(false, "expected a line with text {text:?}");
            0.0
        }
    }
}

fn page_text(pages: &[Page]) -> String {
    pages
        .iter()
        .map(Page::text)
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn oversized_row_continues_across_pages_without_dropping_text() {
    let mut long = String::new();
    let mut tokens = Vec::new();
    for index in 0..1300 {
        let token = format!("tok{index:04}");
        if index > 0 {
            long.push(' ');
        }
        long.push_str(&token);
        tokens.push(token);
    }
    let html = format!(
        "<table><thead><tr><th>Header A</th><th>Header B</th></tr></thead>\
         <tbody><tr><td>{long}</td><td>side note</td></tr></tbody></table>"
    );

    let pages = layout_pages(&parse_blocks(&html));
    assert!(
        pages.len() >= 3,
        "the oversized row must continue over several pages, got {}",
        pages.len()
    );

    let all_text = page_text(&pages);
    for token in &tokens {
        assert_eq!(
            all_text.matches(token.as_str()).count(),
            1,
            "cell token {token} must appear exactly once"
        );
    }

    let mut pages_with_body = 0usize;
    for page in &pages {
        let text = page.text();
        if text.contains("tok") {
            pages_with_body += 1;
            assert!(
                text.contains("Header A") && text.contains("Header B"),
                "continuation page must repeat the header: {text}"
            );
        }
        for line in &page.lines {
            assert!(
                line.y >= MARGIN - 0.01 && line.y <= PAGE_HEIGHT - MARGIN + 0.01,
                "line baseline {} escaped the printable area",
                line.y
            );
        }
    }
    assert!(
        pages_with_body >= 3,
        "the row text must be present on each continuation page"
    );
}

#[test]
fn merged_columns_keep_geometry_and_aligned_header_across_pages() {
    let mut long = String::new();
    let mut tokens = Vec::new();
    for index in 0..1100 {
        let token = format!("chunk{index:04}");
        if index > 0 {
            long.push(' ');
        }
        long.push_str(&token);
        tokens.push(token);
    }
    let html = format!(
        "<table>\
           <thead><tr><th>Label</th><th colspan=\"2\">MERGEDHEADER</th><th>Tail</th></tr></thead>\
           <tbody>\
             <tr><td>Alpha</td><td>Beta</td><td>Gamma</td><td>Delta</td></tr>\
             <tr><td>rowlabel</td><td colspan=\"2\">{long}</td><td>tail</td></tr>\
           </tbody>\
         </table>"
    );

    let pages = layout_pages(&parse_blocks(&html));
    assert!(
        pages.len() >= 2,
        "the merged oversized row must continue on another page"
    );

    let label_x = x_or_fail(&pages, "Label");
    let merged_x = x_or_fail(&pages, "MERGEDHEADER");
    let tail_header_x = x_or_fail(&pages, "Tail");
    let alpha_x = x_or_fail(&pages, "Alpha");
    let beta_x = x_or_fail(&pages, "Beta");
    let gamma_x = x_or_fail(&pages, "Gamma");
    let delta_x = x_or_fail(&pages, "Delta");
    let row_label_x = x_or_fail(&pages, "rowlabel");
    let tail_x = x_or_fail(&pages, "tail");

    assert!((label_x - alpha_x).abs() < 0.01, "first column stayed put");
    assert!((row_label_x - label_x).abs() < 0.01, "long row first cell aligned");
    assert!((merged_x - beta_x).abs() < 0.01, "merged cell starts at column 2");
    assert!((merged_x - tail_x).abs() > 1.0, "tail is not in the merged cell");
    assert!(beta_x < gamma_x && gamma_x < delta_x, "normal row keeps columns");
    assert!(
        (tail_x - delta_x).abs() < 0.01,
        "cell after a colspan must stay in the last column"
    );
    assert!(
        (tail_header_x - delta_x).abs() < 0.01,
        "header last column aligns with body last column"
    );

    for page in &pages {
        for line in &page.lines {
            let text = line.text();
            if text == "Label" || text == "MERGEDHEADER" || text == "Tail" {
                let expected = match text.as_str() {
                    "Label" => label_x,
                    "MERGEDHEADER" => merged_x,
                    _ => tail_header_x,
                };
                assert!(
                    (line.x - expected).abs() < 0.01,
                    "repeated header cell {text:?} shifted from {expected} to {}",
                    line.x
                );
            }
            if text.starts_with("chunk") {
                assert!(
                    (line.x - beta_x).abs() < 0.01,
                    "merged cell continuation shifted to {}",
                    line.x
                );
                assert!(
                    line.x + line.width <= delta_x + 0.01,
                    "merged cell text overflowed into the unmerged column"
                );
            }
            if text == "tail" {
                assert!(
                    (line.x - delta_x).abs() < 0.01,
                    "tail continuation shifted to {}",
                    line.x
                );
            }
        }
    }

    let all_text = page_text(&pages);
    for token in &tokens {
        assert_eq!(
            all_text.matches(token.as_str()).count(),
            1,
            "merged cell token {token} must appear exactly once"
        );
    }
}

#[test]
fn long_unbroken_cell_text_wraps_inside_its_column_without_loss() {
    let unbroken = "ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789".repeat(45);
    let html = format!(
        "<table>\
           <tr><th>First</th><th>Second</th></tr>\
           <tr><td>{unbroken}</td><td>neighbor</td></tr>\
         </table>"
    );
    let pages = layout_pages(&parse_blocks(&html));
    let first_x = x_or_fail(&pages, "First");
    let second_x = x_or_fail(&pages, "Second");

    let mut rebuilt = String::new();
    for page in &pages {
        for line in &page.lines {
            let text = line.text();
            if text == "First" || text == "Second" || text == "neighbor" {
                continue;
            }
            if (line.x - first_x).abs() < 0.01 {
                rebuilt.push_str(&text);
                assert!(
                    line.x + line.width <= second_x + 0.01,
                    "broken word overflowed its column"
                );
            } else {
                assert!(
                    (line.x - second_x).abs() < 0.01,
                    "neighbor cell shifted to {}",
                    line.x
                );
            }
        }
    }
    assert_eq!(rebuilt, unbroken, "every character of the long word is kept");
}

#[test]
fn colspan_and_rowspan_keep_later_cells_in_their_columns() {
    let html = "<table>\
                  <tr><th>H1</th><th>H2</th><th>H3</th></tr>\
                  <tr><td rowspan=\"2\">Tall</td><td colspan=\"2\">Wide</td></tr>\
                  <tr><td>B</td><td>C</td></tr>\
                </table>";
    let blocks = parse_blocks(html);
    let table = blocks.iter().find_map(|block| match &block.kind {
        BlockKind::Table(table) => Some(table),
        _ => None,
    });
    assert!(table.is_some(), "table block must parse");
    if let Some(table) = table {
        assert_eq!(table.column_count(), 3, "spans define a three-column grid");
        assert_eq!(table.rows.len(), 3);
        assert_eq!(table.rows[1].cells[0].rowspan, 2);
        assert_eq!(table.rows[1].cells[1].colspan, 2);
    }

    let pages = layout_pages(&blocks);
    let h1_x = x_or_fail(&pages, "H1");
    let h2_x = x_or_fail(&pages, "H2");
    let h3_x = x_or_fail(&pages, "H3");
    assert!((x_or_fail(&pages, "Tall") - h1_x).abs() < 0.01);
    assert!((x_or_fail(&pages, "Wide") - h2_x).abs() < 0.01);
    assert!(
        (x_or_fail(&pages, "B") - h2_x).abs() < 0.01,
        "the cell after a rowspan must skip the occupied column"
    );
    assert!(
        (x_or_fail(&pages, "C") - h3_x).abs() < 0.01,
        "columns must not shift after a rowspan and colspan"
    );
}
