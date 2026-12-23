//! Synthetic KEY02-like mixed-template PPTX fixture for #4263.
//!
//! The package has two masters with distinct themes, background images, logos,
//! footer marks and placeholder geometry; 13 layout parts (including layouts
//! with the same display name on both masters and one unreferenced spare per
//! master); separate theme1/theme2 targets; and A/B/A slides that carry a
//! color-map override, a locally overridden text run and a slide suppressing
//! master graphics. Everything is generated in memory and never vendored.

use super::mixed_template_parts::{
    content_types, layout_xml, master_xml, rels_xml, slide_xml, theme_a, theme_b, xfrm,
};
use super::test_support::package;

/// Builds the mixed deck. `single_slide` is the KEY02-like one-slide seed; the
/// seed always carries a derived title in its title placeholder because the
/// native KEY02 slide has no independent editable text.
pub(super) fn mixed_template_deck(single_slide: bool) -> Vec<u8> {
    let slide_count = if single_slide { 1 } else { 3 };
    let slide_refs = if single_slide {
        vec![("slide1.xml", "derived_override")]
    } else {
        vec![
            ("slide1.xml", "a_override"),
            ("slide2.xml", "b_override"),
            ("slide3.xml", "a_hidden_masters"),
        ]
    };
    let layout_targets = if single_slide {
        vec!["../slideLayouts/slideLayout1.xml"]
    } else {
        vec![
            "../slideLayouts/slideLayout1.xml",
            "../slideLayouts/slideLayout7.xml",
            "../slideLayouts/slideLayout2.xml",
        ]
    };

    let mut slide_ids = String::new();
    let mut presentation_rels: Vec<(String, String, String)> = vec![
        (
            "rId1".to_string(),
            "slideMaster".to_string(),
            "slideMasters/slideMaster1.xml".to_string(),
        ),
        (
            "rId2".to_string(),
            "slideMaster".to_string(),
            "slideMasters/slideMaster2.xml".to_string(),
        ),
    ];
    for (index, (part, _)) in slide_refs.iter().enumerate() {
        let rid = format!("rId{}", index + 3);
        slide_ids.push_str(&format!(
            "<p:sldId id=\"{}\" r:id=\"{rid}\"/>",
            256 + index
        ));
        presentation_rels.push((
            rid,
            "slide".to_string(),
            format!("slides/{part}"),
        ));
    }
    let presentation_rels_refs: Vec<(&str, &str, &str)> = presentation_rels
        .iter()
        .map(|(id, kind, target)| (id.as_str(), kind.as_str(), target.as_str()))
        .collect();

    let presentation = format!(
        r##"<p:presentation xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main">
<p:sldMasterIdLst><p:sldMasterId id="2147483648" r:id="rId1"/><p:sldMasterId id="2147483649" r:id="rId2"/></p:sldMasterIdLst>
<p:sldIdLst>{slide_ids}</p:sldIdLst>
<p:sldSz cx="12192000" cy="6858000"/><p:notesSz cx="6858000" cy="12192000"/>
</p:presentation>"##
    );

    let mut entries: Vec<(String, String)> = vec![
        ("[Content_Types].xml".to_string(), content_types(slide_count)),
        (
            "_rels/.rels".to_string(),
            rels_xml(&[("rId1", "officeDocument", "ppt/presentation.xml")]),
        ),
        ("ppt/presentation.xml".to_string(), presentation),
        (
            "ppt/_rels/presentation.xml.rels".to_string(),
            rels_xml(&presentation_rels_refs),
        ),
        (
            "ppt/slideMasters/slideMaster1.xml".to_string(),
            master_xml(
                "A Master",
                "A",
                "rId1",
                "rId2",
                xfrm(60, 40, 800, 100),
                xfrm(60, 180, 500, 300),
            ),
        ),
        (
            "ppt/slideMasters/_rels/slideMaster1.xml.rels".to_string(),
            rels_xml(&[
                ("rId1", "image", "../media/logoA.png"),
                ("rId2", "image", "../media/backgroundA.png"),
                ("rId3", "theme", "../theme/theme1.xml"),
                ("rId4", "slideLayout", "../slideLayouts/slideLayout1.xml"),
                ("rId5", "slideLayout", "../slideLayouts/slideLayout2.xml"),
                ("rId6", "slideLayout", "../slideLayouts/slideLayout3.xml"),
                ("rId7", "slideLayout", "../slideLayouts/slideLayout4.xml"),
                ("rId8", "slideLayout", "../slideLayouts/slideLayout5.xml"),
                ("rId9", "slideLayout", "../slideLayouts/slideLayout6.xml"),
            ]),
        ),
        (
            "ppt/slideMasters/slideMaster2.xml".to_string(),
            master_xml(
                "B Master",
                "B",
                "rId1",
                "rId2",
                xfrm(120, 60, 700, 140),
                xfrm(100, 200, 460, 280),
            ),
        ),
        (
            "ppt/slideMasters/_rels/slideMaster2.xml.rels".to_string(),
            rels_xml(&[
                ("rId1", "image", "../media/logoB.png"),
                ("rId2", "image", "../media/backgroundB.png"),
                ("rId3", "theme", "../theme/theme2.xml"),
                ("rId4", "slideLayout", "../slideLayouts/slideLayout7.xml"),
                ("rId5", "slideLayout", "../slideLayouts/slideLayout8.xml"),
                ("rId6", "slideLayout", "../slideLayouts/slideLayout9.xml"),
                ("rId7", "slideLayout", "../slideLayouts/slideLayout10.xml"),
                ("rId8", "slideLayout", "../slideLayouts/slideLayout11.xml"),
                ("rId9", "slideLayout", "../slideLayouts/slideLayout12.xml"),
                ("rId10", "slideLayout", "../slideLayouts/slideLayout13.xml"),
            ]),
        ),
        ("ppt/theme/theme1.xml".to_string(), theme_a()),
        ("ppt/theme/theme2.xml".to_string(), theme_b()),
        ("ppt/media/logoA.png".to_string(), "LOGO-A".to_string()),
        (
            "ppt/media/backgroundA.png".to_string(),
            "BACKGROUND-A".to_string(),
        ),
        ("ppt/media/logoB.png".to_string(), "LOGO-B".to_string()),
        (
            "ppt/media/backgroundB.png".to_string(),
            "BACKGROUND-B".to_string(),
        ),
    ];

    let names_a = [
        "Title Only",
        "Section Header",
        "Title and Content",
        "Two Content",
        "Blank",
        "Spare Design A",
    ];
    let names_b = [
        "Title Only",
        "Section Header",
        "Title and Content",
        "Two Content",
        "Blank",
        "Picture with Caption",
        "Spare Design B",
    ];
    for layout in 1..=13usize {
        let (name, mark, size, italic, x, y, width, height) = if layout <= 6 {
            let index = layout - 1;
            (
                names_a[index],
                "A",
                4000,
                false,
                80 + (index as i64) * 5,
                50,
                900,
                120,
            )
        } else {
            let index = layout - 7;
            (
                names_b[index],
                "B",
                3600,
                true,
                140 + (index as i64) * 5,
                70,
                640,
                120,
            )
        };
        entries.push((
            format!("ppt/slideLayouts/slideLayout{layout}.xml"),
            layout_xml(
                name,
                xfrm(x, y, width, height),
                &format!("{mark} Layout {layout}"),
                size,
                italic,
            ),
        ));
        // Layout 7 intentionally relies on the master-side slideLayout
        // relationship (some producers omit the layout → master part).
        if layout != 7 {
            let master = if layout <= 6 { 1 } else { 2 };
            let target = format!("../slideMasters/slideMaster{master}.xml");
            entries.push((
                format!("ppt/slideLayouts/_rels/slideLayout{layout}.xml.rels"),
                rels_xml(&[("rId1", "slideMaster", target.as_str())]),
            ));
        }
    }

    for (index, (part, kind)) in slide_refs.iter().enumerate() {
        entries.push((
            format!("ppt/slides/{part}"),
            slide_xml(kind),
        ));
        entries.push((
            format!("ppt/slides/_rels/{part}.rels"),
            rels_xml(&[("rId1", "slideLayout", layout_targets[index])]),
        ));
    }

    package(&entries)
}
