use super::docs_html::{ARTICLE, CELL_A, CELL_B};
use super::docs_model::Model;
use super::support::{read, require_absent, require_match};

#[test]
fn docs_table_cell_paragraphs_survive_render_virtualize_sanitize_and_edit() {
    let model_src_rel = "botui/ui/suite/docs/modules/94_virtual_model.js";
    let dom_rel = "botui/ui/suite/docs/modules/95_virtual_dom.js";
    let sanitize_rel = "botui/ui/suite/docs/docs-sanitize.js";
    let view_html_rel = "botui/ui/suite/docs/docs-view-html.js";
    let import_rel = "botserver/crates/botdocs/src/storage_docx.rs";
    let tables_rel = "botserver/crates/botdocs/src/storage_docx_tables.rs";
    let open_rel = "botserver/crates/botdocs/src/ooxml.rs";
    let scan_rel = "botserver/crates/botdocs/src/math_omml_scan.rs";
    let editor_rel = "botui/ui/suite/docs/modules/95_virtual_editor.js";
    let selection_rel = "botui/ui/suite/docs/modules/95b_virtual_selection.js";
    assert!(!read(model_src_rel).is_empty());

    let table = format!("<table style=\"border-collapse:collapse;width:100%\"><tbody><tr>{CELL_A}</tr><tr>{CELL_B}</tr></tbody></table>");
    let article = format!("<h1>ALEX RIVERA</h1>{table}<p>Education</p>");
    assert_eq!(article, ARTICLE);

    let model = Model::build(&article);
    assert_eq!(model.blocks.len(), 3, "one top-level block per element");
    assert_eq!(model.blocks[1].kind, "table", "the resume table is one block");
    assert_eq!(
        model.blocks[1].html.matches("<p>").count(),
        5,
        "table block keeps all five cell paragraphs"
    );
    assert!(
        model.blocks[1].html.find("Principal AI Architect").unwrap_or_else(|| { assert!(false, "title"); unreachable!() })
            < model.blocks[1].html.find("HELIX DYNAMICS").unwrap_or_else(|| { assert!(false, "dates"); unreachable!() }),
        "cell paragraphs stay in document order"
    );
    assert_eq!(model.serialize(), ARTICLE, "serializing hands article back unchanged");
    for block in &model.blocks {
        if block.html.contains("<td") {
            let trimmed = block.html.trim();
            assert!(
                trimmed.starts_with("<table") && trimmed.ends_with("</table>"),
                "block starts inside a cell"
            );
        }
    }

    let (start, end) = model.window_for(0.0, 400.0, Some(0.0));
    assert!(start <= 1 && end > 1, "page window mounts table as one whole block");
    assert_eq!(
        model
            .blocks
            .iter()
            .filter(|block| block.html.contains("HELIX DYNAMICS"))
            .count(),
        1,
        "dates paragraph lives in exactly one block"
    );

    let dom = read(dom_rel);
    require_match(&dom, r"function childNodes[\s\S]*?article\.childNodes \|\| article\.children", "virtual DOM top-level children");
    assert!(
        !dom.contains("querySelectorAll(\"p\")") && !dom.contains("querySelectorAll('p')"),
        "virtual DOM never re-splits paragraphs inside a cell"
    );
    require_match(&dom, r"htmlForNode[\s\S]*?node\.outerHTML", "mounted block outerHTML");

    let sanitize = read(sanitize_rel);
    assert!(
        !sanitize.contains("\"td\"") && !sanitize.contains("'td'"),
        "sanitizer does not drop table cells"
    );
    assert!(
        sanitize.contains("BLOCKED_TAGS") && !sanitize.contains("\"table\""),
        "tables are not in blocked tag list"
    );
    assert!(sanitize.contains("return doc.body.innerHTML"), "sanitizer returns parsed body");
    assert!(read(view_html_rel).contains("DocsSanitize"), "Docs view uses shared sanitizer");

    let imported = read(import_rel);
    let tables = read(tables_rel);
    require_match(
        &tables,
        r#"TableCellContent::Paragraph\(para\) => \{\s*html\.push_str\(&crate::storage_docx::paragraph_block_html\(\s*para, images, ""\s*,?\s*\)\);"#,
        "converter renders one block per cell paragraph",
    );
    require_match(
        &tables,
        r#"fn push_table_html[\s\S]*?TableCellContent::Paragraph\(para\) =>[\s\S]*?paragraph_block_html\([\s\S]*?para, images, ""[\s\S]*?html\.push_str\("</"\);"#,
        "cell loop emits a block per paragraph and closes the cell itself",
    );
    require_match(&imported, r"storage_docx_tables::.*push_table_html", "table renderer wired into docx storage");
    require_match(&read(open_rel), r"scan_paragraphs\(xml\)", "open path enumerates w:p");
    assert!(
        read(scan_rel).contains("Piece::Text(wrap(\"<br>\".to_string(), format))"),
        "w:br inside cell paragraph becomes explicit line break"
    );

    let table_block = &model.blocks[1];
    let cell_shapes: Vec<usize> = table_block
        .html
        .split("<td")
        .skip(1)
        .map(|cell| {
            let body = cell.split("</td>").next().unwrap_or("");
            body.matches("<p>").count()
        })
        .collect();
    assert_eq!(cell_shapes, vec![3, 2], "table block keeps resume shape 3/2");

    let cell_text_offset = table_block.text.find("HELIX DYNAMICS").unwrap_or_else(|| { assert!(false, "cell text"); unreachable!() });
    let (caret_index, caret_offset) = model.offset_to_block(table_block.text_start + cell_text_offset);
    assert_eq!(caret_index, 1, "caret inside cell resolves to table block");
    assert_eq!(caret_offset, cell_text_offset, "caret offset inside table block");

    let edited_table_html = table_block
        .html
        .replace("HELIX DYNAMICS 2021 - PRESENT", "HELIX DYNAMICS 2021 - PRESENT (edited)");
    let edited_block = Model::build(&edited_table_html);
    assert_ne!(edited_table_html, table_block.html);
    assert_eq!(edited_block.blocks.len(), 1);
    assert_eq!(edited_block.blocks[0].kind, "table");
    assert_eq!(edited_block.blocks[0].html.matches("<p>").count(), 5);

    let edit_model = Model::build(&format!(
        "{}{}{}",
        model.blocks[0].html, edited_table_html, model.blocks[2].html
    ));
    let edited_article = edit_model.serialize();
    assert_eq!(
        edited_article,
        ARTICLE.replace(
            "HELIX DYNAMICS 2021 - PRESENT",
            "HELIX DYNAMICS 2021 - PRESENT (edited)"
        ),
        "edit changes only one paragraph inside cell"
    );
    let undo_model = Model::build(&format!(
        "{}{}{}",
        edit_model.blocks[0].html, table_block.html, edit_model.blocks[2].html
    ));
    assert_eq!(undo_model.serialize(), ARTICLE, "undo restores article byte for byte");

    let editor = read(editor_rel);
    require_match(
        &editor,
        r"function applyBlockHtml[\s\S]*?M\.build\(html\)\.blocks\[0\]",
        "input edit rebuilds caret block",
    );
    let selection = read(selection_rel);
    require_match(selection.as_str(), r#"blockFor[\s\S]*?closest\("\[data-vblock\]"\)"#, "caret resolves to mounted block");
    require_match(
        &selection,
        r"function ensureMount[\s\S]*?ctrl\.mountWindow\(M\.windowFor",
        "saved caret in unmounted cell remounts around block",
    );
    require_absent(&dom, r#"querySelectorAll\("p"\)"#, "no paragraph re-splitting");
}
