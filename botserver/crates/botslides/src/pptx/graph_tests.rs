//! #4261 — executable preserve-path fixtures for native chart, embedded
//! workbook, SmartArt diagram and shared-media graphs.

use sha2::{Digest, Sha256};

use super::super::graph_parts::relationships;
use super::super::preserve::{preserve_pptx, PreservedPptx};
use super::super::test_support::{full_deck, package, raw_entry, source_of, text_box};
use super::{GraphFailure, GraphicGraphs};
use crate::ooxml::package::{read_entries, read_part_bytes};
use crate::types::PptxPatchWarning;

const CHART_REL: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships/chart";
const DIAGRAM_DATA_REL: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships/diagramData";
const DIAGRAM_LAYOUT_REL: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships/diagramLayout";
const DIAGRAM_QUICK_REL: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships/diagramQuickStyle";
const DIAGRAM_COLORS_REL: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships/diagramColors";
const DIAGRAM_DRAWING_REL: &str =
    "http://schemas.microsoft.com/office/2007/relationships/diagramDrawing";
const IMAGE_REL: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships/image";
const PACKAGE_REL: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships/package";
const CHART_STYLE_REL: &str =
    "http://schemas.microsoft.com/office/2011/relationships/chartStyle";
const CHART_COLORS_REL: &str =
    "http://schemas.microsoft.com/office/2011/relationships/chartColorStyle";

const SHARED_PICTURE: &str = concat!(
    "<p:pic><p:nvPicPr><p:cNvPr id=\"7\" name=\"Picture 6\"/>",
    "<p:cNvPicPr/><p:nvPr/></p:nvPicPr>",
    "<p:blipFill><a:blip r:embed=\"rIdShared\"/></p:blipFill>",
    "<p:spPr><a:xfrm><a:off x=\"127000\" y=\"254000\"/>",
    "<a:ext cx=\"381000\" cy=\"254000\"/></a:xfrm>",
    "<a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom></p:spPr></p:pic>"
);

const CHART_FRAME: &str = concat!(
    "<p:graphicFrame><p:xfrm><a:off x=\"635000\" y=\"317500\"/>",
    "<a:ext cx=\"3810000\" cy=\"2286000\"/></p:xfrm>",
    "<a:graphic><a:graphicData uri=\"http://schemas.openxmlformats.org/drawingml/2006/chart\">",
    "<c:chart r:id=\"rIdChart\"/></a:graphicData></a:graphic></p:graphicFrame>"
);

const DIAGRAM_FRAME: &str = concat!(
    "<p:graphicFrame><p:xfrm><a:off x=\"4572000\" y=\"317500\"/>",
    "<a:ext cx=\"3810000\" cy=\"2286000\"/></p:xfrm>",
    "<a:graphic><a:graphicData uri=\"http://schemas.openxmlformats.org/drawingml/2006/diagram\">",
    "<dgm:relIds r:dm=\"rIdData\" r:lo=\"rIdLayout\" r:qs=\"rIdQuick\" r:cs=\"rIdColors\"/>",
    "</a:graphicData></a:graphic></p:graphicFrame>"
);

const CHART_XML: &str = concat!(
    "<c:chartSpace xmlns:c=\"http://schemas.openxmlformats.org/drawingml/2006/chart\" ",
    "xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" ",
    "xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\">",
    "<c:chart><c:title><c:tx><c:rich><a:bodyPr/><a:lstStyle/>",
    "<a:p><a:r><a:t>Cached chart</a:t></a:r></a:p></c:rich></c:tx></c:title>",
    "<c:plotArea><c:barChart><c:barDir val=\"col\"/><c:grouping val=\"clustered\"/>",
    "<c:ser><c:idx val=\"0\"/><c:order val=\"0\"/><c:tx><c:v>Revenue</c:v></c:tx>",
    "<c:cat><c:strRef><c:strCache><c:ptCount val=\"1\"/>",
    "<c:pt idx=\"0\"><c:v>Q1</c:v></c:pt></c:strCache></c:strRef></c:cat>",
    "<c:val><c:numRef><c:numCache><c:formatCode>General</c:formatCode>",
    "<c:ptCount val=\"1\"/><c:pt idx=\"0\"><c:v>42</c:v></c:pt></c:numCache></c:numRef></c:val>",
    "</c:ser></c:barChart></c:plotArea>",
    "<c:externalData r:id=\"rIdWorkbook\"><c:autoUpdate val=\"0\"/></c:externalData>",
    "</c:chart><c:spPr><a:blipFill><a:blip r:embed=\"rIdFill\"/></a:blipFill></c:spPr>",
    "</c:chartSpace>"
);

const CHART_FILL_REL: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships/image";

fn rels(items: &[(&str, &str, &str)]) -> String {
    let body: String = items
        .iter()
        .map(|(id, rel_type, target)| {
            format!("<Relationship Id=\"{id}\" Type=\"{rel_type}\" Target=\"{target}\"/>")
        })
        .collect();
    format!(
        "<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">{body}</Relationships>"
    )
}

fn slide_relationships(entries: &mut Vec<(String, String)>, name: &str, xml: String) {
    entries.push((name.to_string(), xml));
}

/// A two-slide deck with a cached chart + style/colours/fill media + embedded
/// workbook on slide 1, a five-part SmartArt diagram on slide 1, and one media
/// part shared by both slides.
fn native_deck(mutate: impl FnOnce(&mut Vec<(String, String)>)) -> Vec<u8> {
    let title = text_box(10, 20, 400, 100, &["Board review 03"], true);
    let slide1 = format!("{title}{SHARED_PICTURE}{CHART_FRAME}{DIAGRAM_FRAME}");
    let slide2 = SHARED_PICTURE.to_string();
    let deck = full_deck(&[slide1.as_str(), slide2.as_str()], &[None, None]);
    let mut entries: Vec<(String, String)> = read_entries(&deck)
        .expect("deck entries")
        .into_iter()
        .map(|(name, bytes)| (name, String::from_utf8_lossy(&bytes).into_owned()))
        .collect();
    slide_relationships(
        &mut entries,
        "ppt/slides/_rels/slide1.xml.rels",
        rels(&[
            ("rIdChart", CHART_REL, "../charts/chart1.xml"),
            ("rIdData", DIAGRAM_DATA_REL, "../diagrams/data1.xml"),
            ("rIdLayout", DIAGRAM_LAYOUT_REL, "../diagrams/layout1.xml"),
            ("rIdQuick", DIAGRAM_QUICK_REL, "../diagrams/quickStyle1.xml"),
            ("rIdColors", DIAGRAM_COLORS_REL, "../diagrams/colors1.xml"),
            ("rIdDrawing", DIAGRAM_DRAWING_REL, "../diagrams/drawing1.xml"),
            ("rIdShared", IMAGE_REL, "../media/shared.png"),
        ]),
    );
    slide_relationships(
        &mut entries,
        "ppt/slides/_rels/slide2.xml.rels",
        rels(&[("rIdShared", IMAGE_REL, "../media/shared.png")]),
    );
    entries.push(("ppt/charts/chart1.xml".to_string(), CHART_XML.to_string()));
    entries.push((
        "ppt/charts/_rels/chart1.xml.rels".to_string(),
        rels(&[
            ("rIdStyle", CHART_STYLE_REL, "style1.xml"),
            ("rIdChartColors", CHART_COLORS_REL, "colors1.xml"),
            (
                "rIdWorkbook",
                PACKAGE_REL,
                "../embeddings/Microsoft_Excel_Worksheet1.xlsx",
            ),
            ("rIdFill", CHART_FILL_REL, "../media/chart-fill.png"),
        ]),
    ));
    entries.push((
        "ppt/charts/style1.xml".to_string(),
        "<c:styleSheet xmlns:c=\"http://schemas.openxmlformats.org/drawingml/2006/chart\" name=\"style\"/>".to_string(),
    ));
    entries.push((
        "ppt/charts/colors1.xml".to_string(),
        "<c:colorStyle xmlns:c=\"http://schemas.openxmlformats.org/drawingml/2006/chart\" name=\"colors\"/>".to_string(),
    ));
    entries.push((
        "ppt/embeddings/Microsoft_Excel_Worksheet1.xlsx".to_string(),
        "inert synthetic workbook bytes".to_string(),
    ));
    entries.push((
        "ppt/diagrams/data1.xml".to_string(),
        "<dgm:dataModel xmlns:dgm=\"http://schemas.openxmlformats.org/drawingml/2006/diagram\"><dgm:ptLst/></dgm:dataModel>".to_string(),
    ));
    entries.push((
        "ppt/diagrams/layout1.xml".to_string(),
        "<dgm:layoutDef xmlns:dgm=\"http://schemas.openxmlformats.org/drawingml/2006/diagram\" uniqueId=\"layout\"/>".to_string(),
    ));
    entries.push((
        "ppt/diagrams/quickStyle1.xml".to_string(),
        "<dgm:styleDef xmlns:dgm=\"http://schemas.openxmlformats.org/drawingml/2006/diagram\" uniqueId=\"quick\"/>".to_string(),
    ));
    entries.push((
        "ppt/diagrams/colors1.xml".to_string(),
        "<dgm:colorsDef xmlns:dgm=\"http://schemas.openxmlformats.org/drawingml/2006/diagram\" uniqueId=\"colors\"/>".to_string(),
    ));
    entries.push((
        "ppt/diagrams/drawing1.xml".to_string(),
        "<dsp:drawing xmlns:dsp=\"http://schemas.microsoft.com/office/drawing/2008/diagram\"/>".to_string(),
    ));
    entries.push((
        "ppt/media/shared.png".to_string(),
        "shared image bytes".to_string(),
    ));
    entries.push((
        "ppt/media/chart-fill.png".to_string(),
        "chart fill bytes".to_string(),
    ));
    mutate(&mut entries);
    package(&entries)
}

fn native_graph_parts() -> Vec<&'static str> {
    vec![
        "ppt/charts/chart1.xml",
        "ppt/charts/_rels/chart1.xml.rels",
        "ppt/charts/style1.xml",
        "ppt/charts/colors1.xml",
        "ppt/embeddings/Microsoft_Excel_Worksheet1.xlsx",
        "ppt/media/chart-fill.png",
        "ppt/diagrams/data1.xml",
        "ppt/diagrams/layout1.xml",
        "ppt/diagrams/quickStyle1.xml",
        "ppt/diagrams/colors1.xml",
        "ppt/diagrams/drawing1.xml",
        "ppt/media/shared.png",
    ]
}

fn sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    digest
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect::<Vec<String>>()
        .join("")
}

fn model_with_title(original: &[u8], title: &str) -> Vec<crate::pptx::ModelSlide> {
    let imported = crate::pptx::load_pptx(original).expect("import fixture");
    let mut slides = crate::pptx::model_slides(&imported);
    slides[0].shapes[0].paragraphs = vec![title.to_string()];
    slides
}

fn edge_summary(package: &[u8], owner: &str) -> Vec<(String, String, String)> {
    relationships(package, owner)
        .expect("relationships")
        .into_values()
        .map(|rel| {
            let target = if rel.external {
                format!("external:{}", rel.target.as_deref().unwrap_or(""))
            } else {
                rel.target.unwrap_or_default()
            };
            (rel.id, rel.rel_type, target)
        })
        .collect()
}

#[test]
fn the_same_relationship_id_on_separate_owners_resolves_per_owner() {
    let original = native_deck(|entries| {
        for (name, body) in entries.iter_mut() {
            if name == "ppt/slides/_rels/slide2.xml.rels" {
                *body = rels(&[("rIdShared", IMAGE_REL, "../media/other.png")]);
            }
        }
        entries.push((
            "ppt/media/other.png".to_string(),
            "other image bytes".to_string(),
        ));
    });
    let slide1 = edge_summary(&original, "ppt/slides/slide1.xml");
    let slide2 = edge_summary(&original, "ppt/slides/slide2.xml");
    assert!(
        slide1
            .iter()
            .any(|(id, _, target)| id == "rIdShared" && target == "ppt/media/shared.png"),
        "{slide1:?}"
    );
    assert!(
        slide2
            .iter()
            .any(|(id, _, target)| id == "rIdShared" && target == "ppt/media/other.png"),
        "{slide2:?}"
    );
    assert_ne!(slide1, slide2, "rId values are scoped by their owning part");
}

#[test]
fn preserve_path_keeps_chart_workbook_smartart_and_shared_media_byte_identical() {
    let original = native_deck(|_| {});
    let source = source_of(&original);
    let imported = crate::pptx::load_pptx(&original).expect("import fixture");
    let untouched = crate::pptx::model_slides(&imported);
    match preserve_pptx(&original, &source, &untouched).expect("preserve") {
        PreservedPptx::Unchanged(bytes, _) => assert_eq!(bytes, original),
        other => panic!("a no-edit save must keep the source bytes: {other:?}"),
    }
    let model = model_with_title(&original, "Board review 04");
    let patched = match preserve_pptx(&original, &source, &model).expect("preserve") {
        PreservedPptx::Patched(bytes, report) => {
            assert!(report.warnings.is_empty(), "unexpected refusal: {report:?}");
            assert_eq!(report.re_emitted, 1, "only the title paragraph is rewritten");
            assert_eq!(report.slides_patched, 1);
            bytes
        }
        other => panic!("an unrelated title edit must patch: {other:?}"),
    };

    let slide1 = String::from_utf8_lossy(
        &read_part_bytes(&patched, "ppt/slides/slide1.xml")
            .expect("read slide")
            .expect("slide present"),
    )
    .into_owned();
    assert!(slide1.contains("<a:t>Board review 04</a:t>"), "{slide1}");
    assert!(!slide1.contains("<a:t>Board review 03</a:t>"), "{slide1}");

    for part in native_graph_parts() {
        let before = read_part_bytes(&original, part)
            .expect("read original part")
            .unwrap_or_else(|| panic!("original lacks {part}"));
        let after = read_part_bytes(&patched, part)
            .expect("read patched part")
            .unwrap_or_else(|| panic!("patched package dropped {part}"));
        assert_eq!(
            sha256_hex(&before),
            sha256_hex(&after),
            "{part} must stay byte-identical"
        );
        assert_eq!(
            raw_entry(&original, part),
            raw_entry(&patched, part),
            "{part} must keep its compressed bytes"
        );
    }
    assert_eq!(
        raw_entry(&original, "ppt/slides/slide2.xml"),
        raw_entry(&patched, "ppt/slides/slide2.xml"),
        "the untouched slide keeps its bytes"
    );
    assert_eq!(
        raw_entry(&original, "ppt/slides/_rels/slide1.xml.rels"),
        raw_entry(&patched, "ppt/slides/_rels/slide1.xml.rels"),
        "the owner relationship part keeps its bytes"
    );
    assert_eq!(
        raw_entry(&original, "ppt/slides/_rels/slide2.xml.rels"),
        raw_entry(&patched, "ppt/slides/_rels/slide2.xml.rels"),
        "the second slide keeps the shared-media relationship"
    );
    assert_eq!(
        edge_summary(&original, "ppt/slides/slide1.xml"),
        edge_summary(&patched, "ppt/slides/slide1.xml")
    );
    assert_eq!(
        edge_summary(&original, "ppt/charts/chart1.xml"),
        edge_summary(&patched, "ppt/charts/chart1.xml")
    );
    assert_eq!(
        edge_summary(&original, "ppt/slides/slide2.xml"),
        edge_summary(&patched, "ppt/slides/slide2.xml")
    );
    let chart_edges = edge_summary(&patched, "ppt/charts/chart1.xml");
    assert!(
        chart_edges.iter().any(|(id, rel_type, target)| {
            id == "rIdWorkbook"
                && rel_type == PACKAGE_REL
                && target == "ppt/embeddings/Microsoft_Excel_Worksheet1.xlsx"
        }),
        "the embedded workbook edge must survive: {chart_edges:?}"
    );
}

#[test]
fn preserve_path_refuses_a_missing_embedded_workbook() {
    let original = native_deck(|entries| {
        entries.retain(|(name, _)| {
            name != "ppt/embeddings/Microsoft_Excel_Worksheet1.xlsx"
        });
    });
    let source = source_of(&original);
    let model = model_with_title(&original, "Board review 04");
    match preserve_pptx(&original, &source, &model).expect("preserve") {
        PreservedPptx::Refused(report) => {
            assert_eq!(report.warning_codes(), "native_graph_incomplete");
            assert!(
                matches!(
                    report.warnings.as_slice(),
                    [PptxPatchWarning::NativeGraphIncomplete { kind, .. }] if kind.as_str() == "chart"
                ),
                "{report:?}"
            );
            assert_eq!(report.slides_patched, 0);
        }
        other => panic!("a chart with a missing workbook must be refused: {other:?}"),
    }
    let chart_xml = String::from_utf8_lossy(
        &read_part_bytes(&original, "ppt/charts/chart1.xml")
            .expect("read chart")
            .expect("chart present"),
    )
    .into_owned();
    assert!(chart_xml.contains("Cached chart"), "cached chart text stays in the input");
}

#[test]
fn preserve_path_refuses_a_missing_diagram_data_relationship() {
    let original = native_deck(|entries| {
        for (name, body) in entries.iter_mut() {
            if name == "ppt/slides/_rels/slide1.xml.rels" {
                *body = body.replace(
                    &format!(
                        "<Relationship Id=\"rIdData\" Type=\"{DIAGRAM_DATA_REL}\" Target=\"../diagrams/data1.xml\"/>"
                    ),
                    "",
                );
            }
        }
    });
    let source = source_of(&original);
    let model = model_with_title(&original, "Board review 04");
    match preserve_pptx(&original, &source, &model).expect("preserve") {
        PreservedPptx::Refused(report) => {
            assert_eq!(report.warning_codes(), "native_graph_incomplete");
            assert!(
                matches!(
                    report.warnings.as_slice(),
                    [PptxPatchWarning::NativeGraphIncomplete { kind, .. }] if kind.as_str() == "diagram"
                ),
                "{report:?}"
            );
            assert_eq!(report.slides_patched, 0);
        }
        other => panic!("a diagram with a missing data edge must be refused: {other:?}"),
    }
    assert!(
        read_part_bytes(&original, "ppt/diagrams/data1.xml")
            .expect("read diagram")
            .is_some(),
        "the negative control leaves data1.xml on disk"
    );
}

#[test]
fn verify_rejects_changed_graph_part_frame_and_owner_edge() {
    let original = native_deck(|_| {});
    let slide = vec!["ppt/slides/slide1.xml".to_string()];
    let captured = GraphicGraphs::capture(&original, &slide).expect("capture");

    let changed_part = native_deck(|entries| {
        for (name, body) in entries.iter_mut() {
            if name == "ppt/charts/style1.xml" {
                *body = "<c:styleSheet name=\"tampered\"/>".to_string();
            }
        }
    });
    match captured.verify(&changed_part) {
        Err(GraphFailure::Changed { kind, detail, .. }) => {
            assert_eq!(kind, "chart");
            assert!(detail.contains("graph part ppt/charts/style1.xml changed"), "{detail}");
        }
        other => panic!("a changed chart style part must fail verification: {other:?}"),
    }

    let changed_frame = native_deck(|entries| {
        for (name, body) in entries.iter_mut() {
            if name == "ppt/slides/slide1.xml" {
                *body = body.replace(
                    "<p:xfrm><a:off x=\"635000\" y=\"317500\"/><a:ext cx=\"3810000\" cy=\"2286000\"/></p:xfrm>",
                    "<p:xfrm><a:off x=\"635000\" y=\"317500\"/><a:ext cx=\"3700000\" cy=\"2286000\"/></p:xfrm>",
                );
            }
        }
    });
    match captured.verify(&changed_frame) {
        Err(GraphFailure::Changed { kind, detail, .. }) => {
            assert_eq!(kind, "chart");
            assert!(detail.contains("native graphic frame XML changed"), "{detail}");
        }
        other => panic!("a changed chart frame must fail verification: {other:?}"),
    }

    let removed_edge = native_deck(|entries| {
        for (name, body) in entries.iter_mut() {
            if name == "ppt/slides/_rels/slide1.xml.rels" {
                *body = body.replace(
                    &format!(
                        "<Relationship Id=\"rIdDrawing\" Type=\"{DIAGRAM_DRAWING_REL}\" Target=\"../diagrams/drawing1.xml\"/>"
                    ),
                    "",
                );
            }
        }
    });
    match captured.verify(&removed_edge) {
        Err(GraphFailure::Changed { kind, detail, .. }) => {
            assert_eq!(kind, "diagram");
            assert!(detail.contains("slide relationship rIdDrawing"), "{detail}");
        }
        other => panic!("a removed diagram drawing edge must fail verification: {other:?}"),
    }
}
