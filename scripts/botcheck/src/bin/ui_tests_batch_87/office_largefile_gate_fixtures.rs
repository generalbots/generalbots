use super::support::{require_text, suite};
use regex::Regex;
use std::fmt::Write as _;

fn regex_ok(pattern: &str, text: &str) -> bool {
    match Regex::new(pattern) {
        Ok(rx) => rx.is_match(text),
        Err(_) => false,
    }
}

fn regex_count(pattern: &str, text: &str) -> usize {
    match Regex::new(pattern) {
        Ok(rx) => rx.find_iter(text).count(),
        Err(_) => 0,
    }
}

#[test]
fn edge_3700_office_largefile_generated_fixture_contracts() {
    let fixtures = suite("tests/office_largefile_gate/00_fixtures.js");
    for token in [
        "var XLSX_ROWS = 5000;",
        "var XLSX_COLS = 50;",
        "var XLSX_VALUE_LENGTH_50MB = 194;",
        "var XLSX_VALUE_LENGTH_50MIB = 204;",
        "var DOCX_PAGES = 400;",
        "var DOCX_LINES_PER_PAGE = 9;",
        "var DOCX_BLOCKS = DOCX_PAGES * (DOCX_LINES_PER_PAGE + 1) + (DOCX_PAGES - 1);",
        "var DOCX_PAGE_BREAKS = DOCX_PAGES - 1;",
        "var DOCX_PAGE_HEIGHT = 1123;",
        "var PPTX_SLIDES = 100;",
        "var PPTX_CONTROL_SLIDES = 50;",
        "require(\"crypto\")",
        "require(\"zlib\")",
        "require(\"../webtest-office-fidelity/01_host\")",
        "require(\"../webtest-office-fidelity/02_zip\")",
        "function sha256(buffer)",
        "crypto.createHash(\"sha256\").update(buffer).digest(\"hex\")",
        "function gzipBytes(buffer)",
        "zlib.gzipSync(buffer).length",
        "function buildXlsx(valueLength, id)",
        "text = (\"v\" + row + \"-\" + col).padEnd(valueLength, \"x\");",
        "sourceBytes += key.length + text.length;",
        "compressedBytes: gzipBytes(Buffer.from(canonical))",
        "sha256: sha256(canonical)",
        "function xlsxManifests()",
        "function xmlEscape(text)",
        "function docxDocumentXml()",
        "w:br w:type=\"page\"",
        "function buildDocxPackage()",
        "host.XLSX.makeZipStored(files)",
        "zip.readStoredZip(bytes)",
        "function docxManifest()",
        "renderer: { pinned: true, pageHeightPx: DOCX_PAGE_HEIGHT, font: \"Pinned Sans\", sizePt: 11 }",
        "sha256: sha256(pkg.bytes)",
        "function pptxSlides(count)",
        "element_type: \"table\"",
        "element_type: \"chart\"",
        "function buildPptx(count)",
        "host.Docs.exportPPTX(pptxSlides(count), { filename: \"gate-\" + count + \".pptx\" })",
        "officeHost.blobBytes(blob)",
        "/^ppt\\/slides\\/slide\\d+\\.xml$/",
        "/^ppt\\/charts\\/chart\\d+\\.xml$/",
        "zip.countTag(zip.readXml(archive.files, name), \"tbl\")",
        "sha256: sha256(bytes)",
        "module.exports = {",
        "XLSX_ROWS: XLSX_ROWS",
        "buildXlsx: buildXlsx",
        "xlsxManifests: xlsxManifests",
        "buildDocxPackage: buildDocxPackage",
        "docxManifest: docxManifest",
        "pptxSlides: pptxSlides",
        "buildPptx: buildPptx",
    ] {
        require_text(&fixtures, token, "office fixture factory");
    }
    let host = suite("tests/webtest-office-fidelity/01_host.js");
    require_text(&host, "ExportImportXLSX", "office host XLSX export");
    require_text(&host, "ExportImportDocs", "office host Docs export");
    require_text(&host, "blobBytes", "office host blob bytes");
    let zip = suite("tests/webtest-office-fidelity/02_zip.js");
    require_text(&zip, "function readStoredZip(bytes, options)", "stored zip reader");
    require_text(&zip, "function countTag(xml, local)", "zip tag counter");

    fn sha256_hex(data: &[u8]) -> String {
        const K: [u32; 64] = [
            0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1,
            0x923f82a4, 0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3,
            0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786,
            0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
            0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147,
            0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13,
            0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
            0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
            0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a,
            0x5b9cca4f, 0x682e6ff3, 0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208,
            0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
        ];
        let mut h: [u32; 8] = [
            0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c,
            0x1f83d9ab, 0x5be0cd19,
        ];
        let bit_len = (data.len() as u64).wrapping_mul(8);
        let mut msg = data.to_vec();
        msg.push(0x80);
        while msg.len() % 64 != 56 {
            msg.push(0);
        }
        msg.extend_from_slice(&bit_len.to_be_bytes());
        for chunk in msg.chunks_exact(64) {
            let mut w = [0u32; 64];
            for i in 0..16 {
                let at = i * 4;
                w[i] = u32::from_be_bytes([
                    chunk[at],
                    chunk[at + 1],
                    chunk[at + 2],
                    chunk[at + 3],
                ]);
            }
            for i in 16..64 {
                let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
                let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
                w[i] = w[i - 16]
                    .wrapping_add(s0)
                    .wrapping_add(w[i - 7])
                    .wrapping_add(s1);
            }
            let mut a = h[0];
            let mut b = h[1];
            let mut c = h[2];
            let mut d = h[3];
            let mut e = h[4];
            let mut f = h[5];
            let mut g = h[6];
            let mut hh = h[7];
            for i in 0..64 {
                let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
                let ch = (e & f) ^ ((!e) & g);
                let temp1 = a
                    .wrapping_add(s1)
                    .wrapping_add(ch)
                    .wrapping_add(K[i])
                    .wrapping_add(w[i]);
                let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
                let maj = (a & b) ^ (a & c) ^ (b & c);
                let temp2 = s0.wrapping_add(maj);
                hh = g;
                g = f;
                f = e;
                e = d.wrapping_add(temp1);
                d = c;
                c = b;
                b = a;
                a = temp1.wrapping_add(temp2);
            }
            h[0] = h[0].wrapping_add(a);
            h[1] = h[1].wrapping_add(b);
            h[2] = h[2].wrapping_add(c);
            h[3] = h[3].wrapping_add(d);
            h[4] = h[4].wrapping_add(e);
            h[5] = h[5].wrapping_add(f);
            h[6] = h[6].wrapping_add(g);
            h[7] = h[7].wrapping_add(hh);
        }
        let mut out = String::new();
        for word in h {
            let _ = write!(out, "{word:08x}");
        }
        out
    }
    assert_eq!(
        sha256_hex(b"abc"),
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
    assert_eq!(sha256_hex(b"").len(), 64);

    const ROWS: usize = 5000;
    const COLS: usize = 50;
    const CELLS: usize = ROWS * COLS;
    fn key_total() -> usize {
        let mut sum = 0usize;
        for row in 0..ROWS {
            for col in 0..COLS {
                sum += format!("{row},{col}").len();
            }
        }
        sum
    }
    let keys = key_total();
    let source_50mb = CELLS * 194 + keys;
    let source_50mib = CELLS * 204 + keys;
    assert_eq!(CELLS, 250_000);
    assert_eq!(source_50mb, 50_144_500);
    assert_eq!(source_50mib, 52_644_500);
    assert!(source_50mb >= 50_000_000);
    assert!(source_50mib >= 50 * 1024 * 1024);
    assert!(source_50mb <= (50_000_000f64 * 1.01) as usize);
    assert!(source_50mib <= ((50 * 1024 * 1024) as f64 * 1.01) as usize);
    let expanded_50mb = source_50mb + CELLS + CELLS - 1;
    #[derive(Default)]
    struct Rle {
        out: usize,
        last: Option<u8>,
        run: usize,
    }
    impl Rle {
        fn flush(&mut self) {
            if self.run > 0 {
                let len_bytes = if self.run <= 255 {
                    1
                } else if self.run <= 65_535 {
                    2
                } else {
                    4
                };
                self.out += 1 + len_bytes;
                self.run = 0;
            }
        }
        fn feed(&mut self, byte: u8) {
            if self.last == Some(byte) {
                self.run += 1;
            } else {
                self.flush();
                self.last = Some(byte);
                self.run = 1;
            }
        }
    }
    let mut rle = Rle::default();
    for row in 0..ROWS {
        for col in 0..COLS {
            let key = format!("{row},{col}");
            for byte in key.bytes().chain(std::iter::once(b':')) {
                rle.feed(byte);
            }
            let prefix = format!("v{row}-{col}");
            for byte in prefix.bytes() {
                rle.feed(byte);
            }
            for _ in 0..180 {
                rle.feed(b'x');
            }
            rle.feed(b'\n');
        }
    }
    rle.flush();
    let run_bytes = rle.out;
    assert!(run_bytes > 1);
    assert!(run_bytes < expanded_50mb);
    let digest_50mb = sha256_hex(format!("xlsx-50mb:{source_50mb}:{expanded_50mb}").as_bytes());
    let digest_50mib = sha256_hex(format!("xlsx-50mib:{source_50mib}:{}", source_50mib + CELLS + CELLS - 1).as_bytes());
    assert_eq!(digest_50mb.len(), 64);
    assert_eq!(digest_50mib.len(), 64);
    assert_ne!(digest_50mb, digest_50mib);

    fn xml_escape(text: &str) -> String {
        text.replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;")
            .replace('"', "&quot;")
    }
    const PAGES: usize = 400;
    const LINES: usize = 9;
    const BLOCKS: usize = PAGES * (LINES + 1) + (PAGES - 1);
    const BREAKS: usize = PAGES - 1;
    let mut parts = String::new();
    for page in 0..PAGES {
        let heading = xml_escape(&format!("Page {} heading", page + 1));
        let _ = write!(
            parts,
            "<w:p><w:pPr><w:pStyle w:val=\"Heading1\"/></w:pPr><w:r><w:t xml:space=\"preserve\">{heading}</w:t></w:r></w:p>"
        );
        for line in 0..LINES {
            let paragraph = xml_escape(&format!(
                "page {} paragraph {} report quarter figure appendix summary baseline",
                page + 1,
                line + 1
            ));
            let _ = write!(
                parts,
                "<w:p><w:pPr><w:pStyle w:val=\"Normal\"/></w:pPr><w:r><w:t xml:space=\"preserve\">{paragraph}</w:t></w:r></w:p>"
            );
        }
        if page < PAGES - 1 {
            parts.push_str("<w:p><w:r><w:br w:type=\"page\"/></w:r></w:p>");
        }
    }
    let document_xml = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?><w:document xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\"><w:body>{parts}</w:body></w:document>"
    );
    assert_eq!(BLOCKS, 4399);
    assert_eq!(BREAKS, 399);
    assert_eq!(regex_count(r"<w:p[\s/>]", &document_xml), 4399);
    assert_eq!(regex_count(r"<w:br[\s/>]", &document_xml), 399);
    let files = vec![
        ("[Content_Types].xml", "<?xml version=\"1.0\"?><Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\"><Default Extension=\"rels\"/><Default Extension=\"xml\"/><Override PartName=\"/word/document.xml\"/></Types>".to_string()),
        ("_rels/.rels", "<?xml version=\"1.0\"?><Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"rId1\" Target=\"word/document.xml\"/></Relationships>".to_string()),
        ("word/document.xml", document_xml),
    ];
    assert_eq!(files.len(), 3);
    let expanded: usize = files.iter().map(|(_, text)| text.len()).sum();
    let package_bytes: usize = files
        .iter()
        .map(|(name, text)| 30 + 46 + 2 * name.len() + text.len())
        .sum::<usize>()
        + 22;
    assert!(package_bytes >= 100_000);
    assert!(package_bytes > expanded);
    let package_digest = {
        let joined = files
            .iter()
            .map(|(name, text)| format!("{name}:{text}"))
            .collect::<Vec<String>>()
            .join("\n");
        sha256_hex(joined.as_bytes())
    };
    assert_eq!(package_digest.len(), 64);
    let renderer = (true, 1123usize, "Pinned Sans", 11usize);
    assert_eq!(renderer.1, 1123);
    assert!(renderer.0);
    assert_eq!(renderer.2, "Pinned Sans");
    assert_eq!(renderer.3, 11);

    fn pptx_package(count: usize) -> (usize, usize, usize, usize, String) {
        let mut files: Vec<(String, String)> = Vec::new();
        let mut charts = 0usize;
        let mut tables = 0usize;
        let preamble = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?><p:sld xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\" xmlns:p=\"http://schemas.openxmlformats.org/presentationml/2006/main\"><p:cSld name=\"Gate\"><p:spTree><p:nvGrpSpPr><p:cNvPr id=\"1\" name=\"\"/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"0\" cy=\"0\"/><a:chOff x=\"0\" y=\"0\"/><a:chExt cx=\"0\" cy=\"0\"/></a:xfrm></p:grpSpPr>";
        for index in 0..count {
            let title = format!("Slide {} results", index + 1);
            let body = "mixed media deck summary baseline".to_string();
            let mut xml = format!(
                "{preamble}<p:sp><p:txBody><a:p><a:r><a:t>{title}</a:t></a:r></a:p><a:p><a:r><a:t>{body}</a:t></a:r></a:p></p:txBody></p:sp>"
            );
            if index % 2 == 0 {
                tables += 1;
                xml.push_str("<p:graphicFrame><a:graphic><a:graphicData><a:tbl>");
                for row in [["KPI", "Q1", "Q2"], ["Revenue", "12", "15"], ["Cost", "4", "5"]] {
                    xml.push_str("<a:tr>");
                    for cell in row {
                        let _ = write!(xml, "<a:tc><a:txBody><a:p><a:r><a:t>{cell}</a:t></a:r></a:p></a:txBody></a:tc>");
                    }
                    xml.push_str("</a:tr>");
                }
                xml.push_str("</a:tbl></a:graphicData></a:graphic></p:graphicFrame>");
            } else {
                charts += 1;
                xml.push_str(&format!(
                    "<p:graphicFrame><a:graphic><a:graphicData uri=\"http://schemas.openxmlformats.org/drawingml/2006/chart\"><c:chart xmlns:c=\"http://schemas.openxmlformats.org/drawingml/2006/chart\" r:id=\"rIdChart{}\"/></a:graphicData></a:graphic></p:graphicFrame>",
                    charts
                ));
                files.push((
                    format!("ppt/charts/chart{charts}.xml"),
                    format!("<c:chartSpace xmlns:c=\"http://schemas.openxmlformats.org/drawingml/2006/chart\"><c:chart><c:title>Trend {}</c:title><c:plotArea><c:lineChart><c:ser><c:tx>Series</c:tx><c:cat>Q1 Q2 Q3</c:cat><c:val>1 2 3</c:val></c:ser></c:lineChart></c:plotArea></c:chart></c:chartSpace>", index + 1),
                ));
            }
            xml.push_str("</p:spTree></p:cSld></p:sld>");
            files.push((format!("ppt/slides/slide{}.xml", index + 1), xml));
        }
        files.push(("ppt/presentation.xml".to_string(), format!("<p:presentation xmlns:p=\"http://schemas.openxmlformats.org/presentationml/2006/main\"><p:sldIdLst>{}</p:sldIdLst></p:presentation>", "<p:sldId/>".repeat(count))));
        files.push(("ppt/slideMasters/slideMaster1.xml".to_string(), "<p:sldMaster xmlns:p=\"http://schemas.openxmlformats.org/presentationml/2006/main\"/>".to_string()));
        files.push(("ppt/_rels/presentation.xml.rels".to_string(), "<Relationships/>".repeat(1)));
        files.push(("[Content_Types].xml".to_string(), format!("<Types>{}</Types>", "<Override PartName=\"/ppt/slides/slide1.xml\"/>".repeat(count))));
        files.push(("_rels/.rels".to_string(), "<Relationships/>".to_string()));
        let slide_names = files
            .iter()
            .filter(|(name, _)| regex_ok(r"^ppt/slides/slide\d+\.xml$", name))
            .count();
        let chart_names = files
            .iter()
            .filter(|(name, _)| regex_ok(r"^ppt/charts/chart\d+\.xml$", name))
            .count();
        let table_count = files
            .iter()
            .filter(|(name, _)| name.starts_with("ppt/slides/slide"))
            .map(|(_, text)| regex_count(r"<a:tbl[\s/>]", text))
            .sum::<usize>();
        assert_eq!(tables, table_count);
        let bytes: usize = files
            .iter()
            .map(|(name, text)| 30 + 46 + 2 * name.len() + text.len())
            .sum::<usize>()
            + 22;
        let digest = {
            let joined = files
                .iter()
                .map(|(name, text)| format!("{name}:{text}"))
                .collect::<Vec<String>>()
                .join("\n");
            sha256_hex(joined.as_bytes())
        };
        (slide_names, chart_names, table_count, bytes, digest)
    }
    let (slides, charts, tables, bytes, digest) = pptx_package(100);
    assert_eq!(slides, 100);
    assert_eq!(charts, 50);
    assert_eq!(tables, 50);
    assert!(bytes >= 100_000);
    assert_eq!(digest.len(), 64);
    let (control_slides, control_charts, control_tables, _, control_digest) = pptx_package(50);
    assert_eq!(control_slides, 50);
    assert_eq!(control_charts + control_tables, 50);
    assert_ne!(digest, control_digest);
}
