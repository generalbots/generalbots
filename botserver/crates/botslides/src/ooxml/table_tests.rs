//! Table frame scan and cell patch (#3268).

use std::io::{Cursor, Read, Write};

use super::plan::{CellEdit, SlidePatch, TablePatch};
use super::table::scan_tables;
use super::update_pptx_parts;
use zip::write::SimpleFileOptions;
use zip::CompressionMethod;

fn cell(text: &str) -> String {
    format!(
        "<a:tc><a:txBody><a:bodyPr/><a:p><a:r><a:rPr sz=\"1400\"/><a:t>{text}</a:t></a:r></a:p></a:txBody><a:tcPr/></a:tc>"
    )
}

fn table_xml(rows: &[&[&str]]) -> String {
    let grid: String = (0..rows.first().map(|row| row.len()).unwrap_or(0))
        .map(|_| "<a:gridCol w=\"127000\"/>".to_string())
        .collect();
    let body: String = rows
        .iter()
        .map(|row| {
            let cells: String = row.iter().map(|text| cell(text)).collect();
            format!("<a:tr h=\"370840\">{cells}</a:tr>")
        })
        .collect();
    format!(
        "<p:sld><p:cSld><p:spTree><p:graphicFrame>\
         <p:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"254000\" cy=\"742000\"/></p:xfrm>\
         <a:graphic><a:graphicData><a:tbl><a:tblPr firstRow=\"1\"/>\
         <a:tblGrid>{grid}</a:tblGrid>{body}</a:tbl></a:graphicData></a:graphic>\
         </p:graphicFrame></p:spTree></p:cSld></p:sld>"
    )
}

fn package(entries: &[(&str, &str)]) -> Vec<u8> {
    let mut buf = Cursor::new(Vec::new());
    {
        let mut zip = zip::ZipWriter::new(&mut buf);
        let options = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
        for (name, content) in entries {
            zip.start_file(*name, options).expect("entry");
            zip.write_all(content.as_bytes()).expect("write");
        }
        zip.finish().expect("finish");
    }
    buf.into_inner()
}

fn part(bytes: &[u8], name: &str) -> String {
    let mut archive = zip::ZipArchive::new(Cursor::new(bytes.to_vec())).expect("zip");
    let mut content = String::new();
    archive
        .by_name(name)
        .expect("part")
        .read_to_string(&mut content)
        .expect("read");
    content
}

#[test]
fn a_table_grid_is_read_row_by_row() {
    let xml = table_xml(&[&["Name", "Total"], &["Rice", "10"]]);
    let tables = scan_tables(&xml);
    assert_eq!(tables.len(), 1);
    assert_eq!(tables[0].rows.len(), 2);
    assert_eq!(tables[0].column_count(), 2);
    assert_eq!(tables[0].rows[1][0].text, "Rice");
    assert!(tables[0].rows[0][1].has_run);
    assert!(tables[0].start < tables[0].end);
}

#[test]
fn one_cell_edit_rewrites_only_that_cell() {
    let xml = table_xml(&[&["Name", "Total"], &["Rice", "10"]]);
    let original = package(&[("ppt/slides/slide1.xml", &xml)]);
    let plan = SlidePatch {
        part: "ppt/slides/slide1.xml".to_string(),
        shapes: Vec::new(),
        tables: vec![TablePatch {
            table: 0,
            cells: vec![CellEdit {
                row: 1,
                column: 1,
                text: "12".to_string(),
            }],
        }],
    };
    let patched = update_pptx_parts(&original, &[plan]).expect("patch");
    let content = part(&patched.bytes, "ppt/slides/slide1.xml");

    assert!(content.contains("<a:t>12</a:t>"), "{content}");
    assert!(content.contains("<a:t>Rice</a:t>"), "the other cells stay");
    assert!(content.contains("<a:gridCol w=\"127000\"/>"), "the grid stays");
    assert!(content.contains("<a:tblPr firstRow=\"1\"/>"), "table props stay");
}
