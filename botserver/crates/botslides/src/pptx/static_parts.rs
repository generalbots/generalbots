//! Static OOXML package parts for generated presentations (#2457).
//!
//! These parts are deterministic and shared by every deck. Keeping them apart
//! from the slide writer leaves room for the native table/chart writers in
//! `export.rs` without growing one file past the size limit.

use super::chart::ChartPart;
use super::export::xml_escape;
use crate::layouts::SlidePage;
use crate::types::PresentationSection;

const SECTION_LIST_NS: &str = "http://schemas.microsoft.com/office/powerpoint/2010/main";
const SECTION_LIST_EXT_URI: &str = "{521415D9-36F7-43E2-AB2F-B90AF26B5E84}";

#[derive(Debug, Clone)]
pub(super) struct ImagePart {
    pub(super) ext: String,
    pub(super) bytes: Vec<u8>,
    /// Package-unique media part name (`image{slide}_{n}.{ext}`).
    pub(super) file_name: String,
}

pub(super) fn notes_slide_xml(notes: &str) -> String {
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
         <p:notes xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\" xmlns:p=\"http://schemas.openxmlformats.org/presentationml/2006/main\">\
         <p:cSld><p:spTree><p:nvGrpSpPr><p:cNvPr id=\"1\" name=\"\"/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr>\
         <p:grpSpPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"0\" cy=\"0\"/><a:chOff x=\"0\" y=\"0\"/><a:chExt cx=\"0\" cy=\"0\"/></a:xfrm></p:grpSpPr>\
         <p:sp><p:nvSpPr><p:cNvPr id=\"2\" name=\"Notes\"/><p:cNvSpPr txBox=\"1\"/><p:nvPr/></p:nvSpPr>\
         <p:spPr><a:xfrm><a:off x=\"685800\" y=\"685800\"/><a:ext cx=\"10820400\" cy=\"5486400\"/></a:xfrm><a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom></p:spPr>\
         <p:txBody><a:bodyPr/><a:lstStyle/><a:p><a:r><a:rPr lang=\"en-US\" sz=\"1200\"/><a:t>{}</a:t></a:r></a:p></p:txBody></p:sp>\
         </p:spTree></p:cSld></p:notes>",
        xml_escape(notes)
    )
}

pub(super) fn content_types_xml(slide_count: usize, notes: &[bool], chart_count: usize) -> String {
    let mut out = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
         <Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\">\
         <Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/>\
         <Default Extension=\"xml\" ContentType=\"application/xml\"/>\
         <Default Extension=\"png\" ContentType=\"image/png\"/>\
         <Default Extension=\"jpg\" ContentType=\"image/jpeg\"/>\
         <Override PartName=\"/ppt/presentation.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.presentationml.presentation.main+xml\"/>\
         <Override PartName=\"/ppt/slideMasters/slideMaster1.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.presentationml.slideMaster+xml\"/>\
         <Override PartName=\"/ppt/slideLayouts/slideLayout1.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.presentationml.slideLayout+xml\"/>\
         <Override PartName=\"/ppt/theme/theme1.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.theme+xml\"/>",
    );
    for i in 1..=slide_count {
        out.push_str(&format!(
            "<Override PartName=\"/ppt/slides/slide{i}.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.presentationml.slide+xml\"/>"
        ));
        if notes.get(i - 1).copied().unwrap_or(false) {
            out.push_str(&format!(
                "<Override PartName=\"/ppt/notesSlides/notesSlide{i}.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.presentationml.notesSlide+xml\"/>"
            ));
        }
    }
    for i in 1..=chart_count {
        out.push_str(&format!(
            "<Override PartName=\"/ppt/charts/chart{i}.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.drawingml.chart+xml\"/>"
        ));
    }
    out.push_str("</Types>");
    out
}

pub(super) fn root_rels_xml() -> String {
    "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
     <Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\
     <Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument\" Target=\"ppt/presentation.xml\"/>\
     </Relationships>"
        .to_string()
}

pub(super) fn presentation_xml(slide_count: usize, page: SlidePage) -> String {
    presentation_xml_with_sections(slide_count, page, &[])
}

/// Presentation manifest with the named section list (#4851). The generated
/// slide ids are `1..=slide_count`, so each section writes that ids range for
/// the slides it covers; section names come from the shared section model.
pub(super) fn presentation_xml_with_sections(
    slide_count: usize,
    page: SlidePage,
    sections: &[PresentationSection],
) -> String {
    let mut sld_ids = String::new();
    for i in 1..=slide_count {
        sld_ids.push_str(&format!("<p:sldId id=\"{i}\" r:id=\"rId{}\"/>", i + 2));
    }
    let (slide_w, slide_h) = page.emu();
    let section_ext = section_list_ext_xml(slide_count, sections);
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
         <p:presentation xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\" xmlns:p=\"http://schemas.openxmlformats.org/presentationml/2006/main\">\
         <p:sldMasterIdLst><p:sldMasterId id=\"2147483648\" r:id=\"rId1\"/></p:sldMasterIdLst>\
         <p:sldIdLst>{sld_ids}</p:sldIdLst>\
         <p:sldSz cx=\"{slide_w}\" cy=\"{slide_h}\"/>\
         <p:notesSz cx=\"{slide_h}\" cy=\"{slide_w}\"/>\
         {section_ext}</p:presentation>"
    )
}

fn section_guid(id: &str, name: &str, index: usize) -> String {
    let trimmed = id.trim();
    if trimmed.len() == 38
        && trimmed.starts_with('{')
        && trimmed.ends_with('}')
        && trimmed[1..37]
            .chars()
            .all(|ch| ch.is_ascii_hexdigit() || ch == '-')
    {
        return trimmed.to_string();
    }
    let seed = format!("{}:{}:{}", trimmed, name, index);
    let hash = |salt: u64| -> u64 {
        let mut value: u64 = 0xcbf2_9ce4_8422_2325 ^ salt;
        for byte in seed.as_bytes() {
            value ^= u64::from(*byte);
            value = value.wrapping_mul(0x100_0000_01b3);
        }
        value
    };
    let high = hash(0);
    let low = hash(0x9e37_79b9_7f4a_7c15);
    let hex = format!("{high:016X}{low:016X}");
    format!(
        "{{{}-{}-{}-{}-{}}}",
        &hex[0..8],
        &hex[8..12],
        &hex[12..16],
        &hex[16..20],
        &hex[20..32]
    )
}

fn section_list_ext_xml(slide_count: usize, sections: &[PresentationSection]) -> String {
    if slide_count == 0 || sections.is_empty() {
        return String::new();
    }
    let mut starts: std::collections::BTreeMap<usize, &PresentationSection> =
        std::collections::BTreeMap::new();
    for section in sections {
        let name = section.name.trim();
        if name.is_empty() || section.start >= slide_count {
            continue;
        }
        starts.entry(section.start).or_insert(section);
    }
    if starts.is_empty() {
        return String::new();
    }
    let ordered: Vec<(usize, &PresentationSection)> = starts.into_iter().collect();
    let mut body = String::new();
    for (position, (start, section)) in ordered.iter().enumerate() {
        let end = ordered
            .get(position + 1)
            .map(|(next_start, _)| *next_start)
            .unwrap_or(slide_count);
        if end <= *start {
            continue;
        }
        let name = xml_escape(section.name.trim());
        let guid = section_guid(&section.id, &section.name, position);
        body.push_str(&format!(
            "<p14:section name=\"{name}\" id=\"{guid}\"><p14:sldIdLst>"
        ));
        for slide_index in *start..end {
            body.push_str(&format!("<p14:sldId id=\"{}\"/>", slide_index + 1));
        }
        body.push_str("</p14:sldIdLst></p14:section>");
    }
    if body.is_empty() {
        return String::new();
    }
    format!(
        "<p:extLst><p:ext uri=\"{}\"><p14:sectionLst xmlns:p14=\"{}\">{body}</p14:sectionLst></p:ext></p:extLst>",
        SECTION_LIST_EXT_URI, SECTION_LIST_NS
    )
}

pub(super) fn presentation_rels_xml(slide_count: usize, notes: &[bool]) -> String {
    let mut out = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
         <Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\
         <Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/slideMaster\" Target=\"slideMasters/slideMaster1.xml\"/>\
         <Relationship Id=\"rId2\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/theme\" Target=\"theme/theme1.xml\"/>",
    );
    for i in 1..=slide_count {
        out.push_str(&format!(
            "<Relationship Id=\"rId{}\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/slide\" Target=\"slides/slide{i}.xml\"/>",
            i + 2
        ));
    }
    for (i, has_notes) in notes.iter().enumerate() {
        if *has_notes {
            out.push_str(&format!(
                "<Relationship Id=\"rIdN{}\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/notesSlide\" Target=\"notesSlides/notesSlide{}.xml\"/>",
                i + 1,
                i + 1
            ));
        }
    }
    out.push_str("</Relationships>");
    out
}

pub(super) fn slide_rels_xml(images: &[ImagePart], charts: &[ChartPart]) -> String {
    let mut out = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
         <Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\
         <Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/slideLayout\" Target=\"../slideLayouts/slideLayout1.xml\"/>",
    );
    for (i, img) in images.iter().enumerate() {
        out.push_str(&format!(
            "<Relationship Id=\"rId{}\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/image\" Target=\"../media/{}\"/>",
            i + 2,
            img.file_name
        ));
    }
    for chart in charts {
        out.push_str(&format!(
            "<Relationship Id=\"{}\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/chart\" Target=\"../charts/{}\"/>",
            chart.rel_id, chart.file_name
        ));
    }
    out.push_str("</Relationships>");
    out
}

pub(super) fn theme_xml() -> String {
    "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
     <a:theme xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" name=\"Default\">\
     <a:themeElements><a:clrScheme name=\"Default\"><a:dk1><a:sysClr val=\"windowText\" lastClr=\"000000\"/></a:dk1>\
     <a:lt1><a:sysClr val=\"window\" lastClr=\"FFFFFF\"/></a:lt1><a:dk2><a:srgbClr val=\"1F497D\"/></a:dk2>\
     <a:lt2><a:srgbClr val=\"EEECE1\"/></a:lt2><a:accent1><a:srgbClr val=\"4F81BD\"/></a:accent1>\
     <a:accent2><a:srgbClr val=\"C0504D\"/></a:accent2><a:accent3><a:srgbClr val=\"9BBB59\"/></a:accent3>\
     <a:accent4><a:srgbClr val=\"8064A2\"/></a:accent4><a:accent5><a:srgbClr val=\"4BACC6\"/></a:accent5>\
     <a:accent6><a:srgbClr val=\"F79646\"/></a:accent6><a:hlink><a:srgbClr val=\"0000FF\"/></a:hlink>\
     <a:folHlink><a:srgbClr val=\"800080\"/></a:folHlink></a:clrScheme>\
     <a:fontScheme name=\"Default\"><a:majorFont><a:latin typeface=\"Calibri\"/></a:majorFont>\
     <a:minorFont><a:latin typeface=\"Calibri\"/></a:minorFont></a:fontScheme>\
     <a:fmtScheme name=\"Default\"><a:fillStyleLst/><a:lnStyleLst/><a:effectStyleLst/><a:bgFillStyleLst/></a:fmtScheme>\
     </a:themeElements></a:theme>"
        .to_string()
}

pub(super) fn slide_master_xml() -> String {
    "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
     <p:sldMaster xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\" xmlns:p=\"http://schemas.openxmlformats.org/presentationml/2006/main\">\
     <p:cSld><p:bg><p:bgPr><a:solidFill><a:srgbClr val=\"FFFFFF\"/></a:solidFill><a:effectLst/></p:bgPr></p:bg>\
     <p:spTree><p:nvGrpSpPr><p:cNvPr id=\"1\" name=\"\"/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr>\
     <p:grpSpPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"0\" cy=\"0\"/><a:chOff x=\"0\" y=\"0\"/><a:chExt cx=\"0\" cy=\"0\"/></a:xfrm></p:grpSpPr>\
     </p:spTree></p:cSld><p:clrMap bg1=\"lt1\" tx1=\"dk1\" bg2=\"lt2\" tx2=\"dk2\" accent1=\"accent1\" accent2=\"accent2\" accent3=\"accent3\" accent4=\"accent4\" accent5=\"accent5\" accent6=\"accent6\" hlink=\"hlink\" folHlink=\"folHlink\"/>\
     <p:sldLayoutIdLst><p:sldLayoutId id=\"2147483649\" r:id=\"rId1\"/></p:sldLayoutIdLst></p:sldMaster>"
        .to_string()
}

pub(super) fn slide_master_rels_xml() -> String {
    "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
     <Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\
     <Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/slideLayout\" Target=\"../slideLayouts/slideLayout1.xml\"/>\
     <Relationship Id=\"rId2\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/theme\" Target=\"../theme/theme1.xml\"/>\
     </Relationships>"
        .to_string()
}

pub(super) fn slide_layout_xml() -> String {
    "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
     <p:sldLayout xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\" xmlns:p=\"http://schemas.openxmlformats.org/presentationml/2006/main\" type=\"blank\" preserve=\"1\">\
     <p:cSld name=\"Blank\"><p:spTree><p:nvGrpSpPr><p:cNvPr id=\"1\" name=\"\"/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr>\
     <p:grpSpPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"0\" cy=\"0\"/><a:chOff x=\"0\" y=\"0\"/><a:chExt cx=\"0\" cy=\"0\"/></a:xfrm></p:grpSpPr>\
     </p:spTree></p:cSld><p:clrMapOvr><a:overrideClrMapping/></p:clrMapOvr></p:sldLayout>"
        .to_string()
}

pub(super) fn slide_layout_rels_xml() -> String {
    "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
     <Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\
     <Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/slideMaster\" Target=\"../slideMasters/slideMaster1.xml\"/>\
     </Relationships>"
        .to_string()
}
