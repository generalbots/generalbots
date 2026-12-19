//! Port of webtest-office-fidelity/01_host.js.
//!
//! The original file is a Node `vm` harness that stubs Blob/DOM/Date and loads
//! the shipped office modules. Rust cannot execute those browser IIFEs here
//! (no JS engine spawning), so this port keeps the deterministic fixture
//! helpers and checks that every module exposes the global the harness reads.

use super::support::{read, require_text};

pub const MODULES: &[&str] = &[
    "js/modules-export/01_csv_json_html_pdf.js",
    "js/modules-export/02_xlsx.js",
    "js/modules-export/04_docx_pptx_md.js",
    "drive/modules/08_preview_parse.js",
    "docs/docs-sanitize.js",
];

pub const FIXED_NOW_ISO: &str = "2026-01-15T12:00:00.000Z";

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BlobPart {
    Bytes(Vec<u8>),
    Text(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FakeBlob {
    pub parts: Vec<BlobPart>,
    pub kind: String,
}

impl FakeBlob {
    pub fn new(parts: Vec<BlobPart>, kind: &str) -> Self {
        Self {
            parts,
            kind: kind.to_string(),
        }
    }

    pub fn size(&self) -> usize {
        self.parts
            .iter()
            .map(|part| match part {
                BlobPart::Bytes(bytes) => bytes.len(),
                BlobPart::Text(text) => text.chars().count(),
            })
            .sum()
    }
}

/// The first byte-array part, mirroring `blobBytes` (returns null otherwise).
pub fn blob_bytes(blob: &FakeBlob) -> Option<&[u8]> {
    for part in &blob.parts {
        if let BlobPart::Bytes(bytes) = part {
            return Some(bytes.as_slice());
        }
    }
    None
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Grid {
    pub rows: Vec<Vec<String>>,
    pub width: usize,
}

impl Grid {
    pub fn new(rows: &[&[&str]]) -> Self {
        let width = match rows.iter().map(|row| row.len()).max() {
            Some(value) => value,
            None => 0,
        };
        let rows = rows
            .iter()
            .map(|row| row.iter().map(|value| value.to_string()).collect())
            .collect();
        Self { rows, width }
    }

    pub fn cell(&self, row: usize, col: usize) -> Option<&str> {
        let index = row * self.width + col;
        let mut flat = Vec::new();
        for cells in &self.rows {
            for value in cells {
                flat.push(value.as_str());
            }
        }
        flat.get(index).copied()
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DocBlock {
    pub tag: String,
    pub text: String,
    pub href: String,
}

impl DocBlock {
    pub fn new(tag: &str, text: &str) -> Self {
        Self {
            tag: tag.to_string(),
            text: text.to_string(),
            href: String::new(),
        }
    }

    pub fn link(tag: &str, text: &str, href: &str) -> Self {
        Self {
            tag: tag.to_string(),
            text: text.to_string(),
            href: href.to_string(),
        }
    }
}

/// `makeDocElement(...).outerHTML` from the Node harness.
pub fn make_doc_element(blocks: &[DocBlock]) -> String {
    let mut out = String::from("<article>");
    for block in blocks {
        let tag = block.tag.to_lowercase();
        out.push_str(&format!("<{tag}>{}</{tag}>", block.text));
    }
    out.push_str("</article>");
    out
}

#[test]
fn host_module_list_matches_shipped_exports() {
    let markers: &[(&str, &str)] = &[
        (MODULES[0], "window.ExportImportCSV"),
        (MODULES[1], "window.ExportImportXLSX"),
        (MODULES[2], "window.ExportImportDocs"),
        (MODULES[3], "root.DrivePreviewParse"),
        (MODULES[4], "global.DocsSanitize"),
    ];
    for &(module, marker) in markers {
        let source = read(&format!("botui/ui/suite/{module}"));
        require_text(&source, marker, &format!("{module} exposes {marker}"));
    }
    let xlsx = read("botui/ui/suite/js/modules-export/02_xlsx.js");
    require_text(&xlsx, "makeZipStored", "XLSX exposes makeZipStored");
    let docs = read("botui/ui/suite/js/modules-export/04_docx_pptx_md.js");
    require_text(&docs, "exportDOCX", "Docs exposes exportDOCX");
    require_text(&docs, "exportPPTX", "Docs exposes exportPPTX");
}

#[test]
fn host_helpers_mirror_blob_grid_and_document_stubs() {
    let blob = FakeBlob::new(
        vec![
            BlobPart::Text("ab".to_string()),
            BlobPart::Bytes(vec![1, 2, 3]),
        ],
        "application/octet-stream",
    );
    assert_eq!(blob.size(), 5);
    assert_eq!(blob.kind, "application/octet-stream");
    assert_eq!(blob_bytes(&blob), Some(&[1u8, 2, 3][..]));
    let no_bytes = FakeBlob::new(vec![BlobPart::Text("xy".to_string())], "");
    assert_eq!(blob_bytes(&no_bytes), None);

    let grid = Grid::new(&[
        &["Product", "Qty", "Price"][..],
        &["Widget", "3", "9.99"][..],
        &["Gadget", "12", "4.50"][..],
    ]);
    assert_eq!(grid.width, 3);
    assert_eq!(grid.cell(0, 0), Some("Product"));
    assert_eq!(grid.cell(2, 2), Some("4.50"));
    assert_eq!(grid.cell(1, 0), Some("Widget"));

    let element = make_doc_element(&[
        DocBlock::new("h1", "Quarterly Report"),
        DocBlock::link("p", "Revenue increased year over year.", "https://example.test"),
    ]);
    assert_eq!(
        element,
        "<article><h1>Quarterly Report</h1><p>Revenue increased year over year.</p></article>"
    );
    assert_eq!(FIXED_NOW_ISO, "2026-01-15T12:00:00.000Z");
}
