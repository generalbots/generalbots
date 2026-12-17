//! Deterministic duplicate-title PPTX fixtures for #4259.
//!
//! Both slides render the identical visible title `Review` and are stored as
//! byte-identical slide XML; only their relationship parts bind them to
//! different persistent ids, notes pages, comments/authors, media and hyperlink
//! targets. One media part is intentionally shared between both slides.

use super::test_support::package;

const P_NS: &str = "http://schemas.openxmlformats.org/presentationml/2006/main";
const A_NS: &str = "http://schemas.openxmlformats.org/drawingml/2006/main";
const R_NS: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const PACKAGE_REL_NS: &str = "http://schemas.openxmlformats.org/package/2006/relationships";

fn relationships(body: &str) -> String {
    format!(
        "<Relationships xmlns=\"{PACKAGE_REL_NS}\">{body}</Relationships>"
    )
}

fn relationship(id: &str, kind: &str, target: &str) -> String {
    format!(
        "<Relationship Id=\"{id}\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/{kind}\" Target=\"{target}\"/>"
    )
}

fn external_relationship(id: &str, kind: &str, target: &str) -> String {
    format!(
        "<Relationship Id=\"{id}\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/{kind}\" Target=\"{target}\" TargetMode=\"External\"/>"
    )
}

fn text_shape() -> String {
    "<p:sp><p:nvSpPr><p:cNvPr id=\"2\" name=\"Title 1\"/><p:cNvSpPr txBox=\"1\"/><p:nvPr/></p:nvSpPr>\
     <p:spPr><a:xfrm><a:off x=\"12700\" y=\"12700\"/><a:ext cx=\"5080000\" cy=\"1270000\"/></a:xfrm>\
     <a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom></p:spPr>\
     <p:txBody><a:bodyPr/><a:p><a:r><a:rPr lang=\"en-US\"><a:hlinkClick r:id=\"rId4\"/></a:rPr>\
     <a:t>Review</a:t></a:r></a:p></p:txBody></p:sp>"
        .to_string()
}

fn picture_shape(id: u32, name: &str, relationship_id: &str, y: i64) -> String {
    format!(
        "<p:pic><p:nvPicPr><p:cNvPr id=\"{id}\" name=\"{name}\"/><p:cNvPicPr/><p:nvPr/></p:nvPicPr>\
         <p:blipFill><a:blip r:embed=\"{relationship_id}\"/><a:stretch><a:fillRect/></a:stretch></p:blipFill>\
         <p:spPr><a:xfrm><a:off x=\"12700\" y=\"{y}\"/><a:ext cx=\"2540000\" cy=\"1905000\"/></a:xfrm>\
         <a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom></p:spPr></p:pic>"
    )
}

fn slide_document(body: &str) -> String {
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
         <p:sld xmlns:a=\"{A_NS}\" xmlns:r=\"{R_NS}\" xmlns:p=\"{P_NS}\">\
         <p:cSld><p:spTree><p:nvGrpSpPr><p:cNvPr id=\"1\" name=\"\"/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr>\
         <p:grpSpPr/>{body}</p:spTree></p:cSld></p:sld>"
    )
}

fn notes_document(text: &str) -> String {
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
         <p:notes xmlns:a=\"{A_NS}\" xmlns:r=\"{R_NS}\" xmlns:p=\"{P_NS}\">\
         <p:cSld><p:spTree><p:nvGrpSpPr><p:cNvPr id=\"1\" name=\"\"/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr>\
         <p:grpSpPr/>\
         <p:sp><p:nvSpPr><p:cNvPr id=\"2\" name=\"Slide Image\"/><p:nvPr><p:ph type=\"sldImg\"/></p:nvPr></p:nvSpPr>\
         <p:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"12700\" cy=\"12700\"/></a:xfrm></p:spPr></p:sp>\
         <p:sp><p:nvSpPr><p:cNvPr id=\"3\" name=\"Notes\"/><p:nvPr><p:ph type=\"body\"/></p:nvPr></p:nvSpPr>\
         <p:spPr><a:xfrm><a:off x=\"685800\" y=\"685800\"/><a:ext cx=\"10820400\" cy=\"5486400\"/></a:xfrm></p:spPr>\
         <p:txBody><a:bodyPr/><a:p><a:r><a:t>{text}</a:t></a:r></a:p></p:txBody></p:sp>\
         </p:spTree></p:cSld></p:notes>"
    )
}

fn comment_document(author_id: &str, text: &str) -> String {
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
         <p:cmLst xmlns:p=\"{P_NS}\"><p:cm authorId=\"{author_id}\" dt=\"2026-01-01T00:00:00.000\" idx=\"1\">\
         <p:pos x=\"10\" y=\"10\"/><p:text>{text}</p:text></p:cm></p:cmLst>"
    )
}

fn comment_authors_document() -> String {
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
         <p:cmAuthorLst xmlns:p=\"{P_NS}\">\
         <p:cmAuthor id=\"0\" name=\"Alice\" initials=\"A\" lastIdx=\"1\" clrIdx=\"0\"/>\
         <p:cmAuthor id=\"1\" name=\"Bob\" initials=\"B\" lastIdx=\"1\" clrIdx=\"1\"/>\
         </p:cmAuthorLst>"
    )
}

fn content_types(overrides: &str) -> String {
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
         <Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\">\
         <Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/>\
         <Default Extension=\"xml\" ContentType=\"application/xml\"/>\
         <Default Extension=\"png\" ContentType=\"image/png\"/>{overrides}</Types>"
    )
}

fn slide_override(number: usize) -> String {
    format!(
        "<Override PartName=\"/ppt/slides/slide{number}.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.presentationml.slide+xml\"/>"
    )
}

/// The clean two-slide native reduction from #4259. `b_links_to_a` adds an
/// internal slide relationship from B to A so a delete that would leave an
/// orphan relationship must be refused.
pub(super) fn duplicate_title_deck() -> Vec<u8> {
    duplicate_title_deck_with(false)
}

pub(super) fn duplicate_title_deck_b_linking_to_a() -> Vec<u8> {
    duplicate_title_deck_with(true)
}

fn duplicate_title_deck_with(b_links_to_a: bool) -> Vec<u8> {
    let slide_body = format!(
        "{}{}{}",
        text_shape(),
        picture_shape(3, "Picture own", "rId3", 1_524_000),
        picture_shape(4, "Picture shared", "rId6", 3_810_000)
    );
    let slide_xml = slide_document(&slide_body);
    let presentation = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
         <p:presentation xmlns:a=\"{A_NS}\" xmlns:r=\"{R_NS}\" xmlns:p=\"{P_NS}\">\
         <p:sldMasterIdLst><p:sldMasterId id=\"2147483648\" r:id=\"rId1\"/></p:sldMasterIdLst>\
         <p:sldIdLst><p:sldId id=\"256\" r:id=\"rId2\"/><p:sldId id=\"257\" r:id=\"rId3\"/></p:sldIdLst>\
         <p:sldSz cx=\"12192000\" cy=\"6858000\"/><p:notesSz cx=\"6858000\" cy=\"12192000\"/>\
         <p:custShowLst>\
         <p:custShow id=\"0\" name=\"Review Show\"><p:sldLst><p:sld r:id=\"rId2\"/><p:sld r:id=\"rId3\"/></p:sldLst></p:custShow>\
         <p:custShow id=\"1\" name=\"B Only\"><p:sldLst><p:sld r:id=\"rId3\"/></p:sldLst></p:custShow>\
         </p:custShowLst></p:presentation>"
    );
    let presentation_rels = relationships(&format!(
        "{}{}{}{}{}",
        relationship("rId1", "slideMaster", "slideMasters/slideMaster1.xml"),
        relationship("rId2", "slide", "slides/slide1.xml"),
        relationship("rId3", "slide", "slides/slide2.xml"),
        relationship("rId4", "notesMaster", "notesMasters/notesMaster1.xml"),
        relationship("rId5", "commentAuthors", "commentAuthors.xml"),
    ));

    let mut slide1_rels_body = format!(
        "{}{}{}{}{}{}",
        relationship("rId1", "slideLayout", "../slideLayouts/slideLayout1.xml"),
        relationship("rId2", "notesSlide", "../notesSlides/notesSlide1.xml"),
        relationship("rId3", "image", "../media/imageA.png"),
        external_relationship("rId4", "hyperlink", "https://example.invalid/slide-a"),
        relationship("rId5", "comments", "../comments/comment1.xml"),
        relationship("rId6", "image", "../media/imageShared.png"),
    );
    let mut slide2_rels_body = format!(
        "{}{}{}{}{}{}{}",
        relationship("rId1", "slideLayout", "../slideLayouts/slideLayout1.xml"),
        relationship("rId2", "notesSlide", "../notesSlides/notesSlide2.xml"),
        relationship("rId3", "image", "../media/imageB.png"),
        external_relationship("rId4", "hyperlink", "https://example.invalid/slide-b"),
        relationship("rId5", "comments", "../comments/comment2.xml"),
        relationship("rId6", "image", "../media/imageShared.png"),
        // One internal slide link: B's own jump target, so deleting A keeps it
        // and deleting B removes it with B's relationship part.
        relationship("rId8", "slide", "../slides/slide2.xml"),
    );
    if b_links_to_a {
        slide1_rels_body.push_str(&relationship(
            "rId7",
            "slide",
            "../slides/slide2.xml",
        ));
        slide2_rels_body.push_str(&relationship(
            "rId7",
            "slide",
            "../slides/slide1.xml",
        ));
    }

    let notes_rels = |slide: &str| {
        let target = format!("../slides/{slide}");
        relationships(&format!(
            "{}{}",
            relationship("rId1", "notesMaster", "../notesMasters/notesMaster1.xml"),
            relationship("rId2", "slide", &target),
        ))
    };

    let overrides = format!(
        "{}{}{}{}{}{}{}{}{}{}{}",
        "<Override PartName=\"/ppt/presentation.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.presentationml.presentation.main+xml\"/>",
        "<Override PartName=\"/ppt/slideMasters/slideMaster1.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.presentationml.slideMaster+xml\"/>",
        "<Override PartName=\"/ppt/slideLayouts/slideLayout1.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.presentationml.slideLayout+xml\"/>",
        "<Override PartName=\"/ppt/notesMasters/notesMaster1.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.presentationml.notesMaster+xml\"/>",
        slide_override(1),
        slide_override(2),
        "<Override PartName=\"/ppt/notesSlides/notesSlide1.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.presentationml.notesSlide+xml\"/>",
        "<Override PartName=\"/ppt/notesSlides/notesSlide2.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.presentationml.notesSlide+xml\"/>",
        "<Override PartName=\"/ppt/comments/comment1.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.presentationml.comments+xml\"/>",
        "<Override PartName=\"/ppt/comments/comment2.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.presentationml.comments+xml\"/>",
        "<Override PartName=\"/ppt/commentAuthors.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.presentationml.commentAuthors+xml\"/>",
    );

    let entries: Vec<(String, String)> = vec![
        ("[Content_Types].xml".to_string(), content_types(&overrides)),
        (
            "_rels/.rels".to_string(),
            relationships(&relationship(
                "rId1",
                "officeDocument",
                "ppt/presentation.xml",
            )),
        ),
        ("ppt/presentation.xml".to_string(), presentation),
        (
            "ppt/_rels/presentation.xml.rels".to_string(),
            presentation_rels,
        ),
        (
            "ppt/slideMasters/slideMaster1.xml".to_string(),
            format!("<p:sldMaster xmlns:p=\"{P_NS}\"/>"),
        ),
        (
            "ppt/slideLayouts/slideLayout1.xml".to_string(),
            format!("<p:sldLayout xmlns:p=\"{P_NS}\"/>"),
        ),
        (
            "ppt/notesMasters/notesMaster1.xml".to_string(),
            format!("<p:notesMaster xmlns:p=\"{P_NS}\"/>"),
        ),
        ("ppt/commentAuthors.xml".to_string(), comment_authors_document()),
        ("ppt/slides/slide1.xml".to_string(), slide_xml.clone()),
        ("ppt/slides/slide2.xml".to_string(), slide_xml),
        (
            "ppt/slides/_rels/slide1.xml.rels".to_string(),
            relationships(&slide1_rels_body),
        ),
        (
            "ppt/slides/_rels/slide2.xml.rels".to_string(),
            relationships(&slide2_rels_body),
        ),
        (
            "ppt/notesSlides/notesSlide1.xml".to_string(),
            notes_document("A-only"),
        ),
        (
            "ppt/notesSlides/notesSlide2.xml".to_string(),
            notes_document("B-only"),
        ),
        (
            "ppt/notesSlides/_rels/notesSlide1.xml.rels".to_string(),
            notes_rels("slide1.xml"),
        ),
        (
            "ppt/notesSlides/_rels/notesSlide2.xml.rels".to_string(),
            notes_rels("slide2.xml"),
        ),
        (
            "ppt/comments/comment1.xml".to_string(),
            comment_document("0", "A comment"),
        ),
        (
            "ppt/comments/comment2.xml".to_string(),
            comment_document("1", "B comment"),
        ),
        (
            "ppt/media/imageA.png".to_string(),
            "image-a-opaque-bytes".to_string(),
        ),
        (
            "ppt/media/imageB.png".to_string(),
            "image-b-opaque-bytes".to_string(),
        ),
        (
            "ppt/media/imageShared.png".to_string(),
            "image-shared-opaque-bytes".to_string(),
        ),
    ];
    package(&entries)
}

/// Two picture-only slides with identical geometry and no visible text; the
/// second reduction required by #4259.
pub(super) fn picture_only_deck() -> Vec<u8> {
    let slide_xml = slide_document(&picture_shape(2, "Picture", "rId2", 1_524_000));
    let presentation = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
         <p:presentation xmlns:a=\"{A_NS}\" xmlns:r=\"{R_NS}\" xmlns:p=\"{P_NS}\">\
         <p:sldIdLst><p:sldId id=\"300\" r:id=\"rId1\"/><p:sldId id=\"301\" r:id=\"rId2\"/></p:sldIdLst>\
         <p:sldSz cx=\"12192000\" cy=\"6858000\"/></p:presentation>"
    );
    let presentation_rels = relationships(&format!(
        "{}{}",
        relationship("rId1", "slide", "slides/slide1.xml"),
        relationship("rId2", "slide", "slides/slide2.xml"),
    ));
    let overrides = format!("{}{}", slide_override(1), slide_override(2));
    let slide_rels = |image: &str| {
        relationships(&format!(
            "{}{}",
            relationship("rId1", "slideLayout", "../slideLayouts/slideLayout1.xml"),
            relationship("rId2", "image", image),
        ))
    };
    let entries: Vec<(String, String)> = vec![
        ("[Content_Types].xml".to_string(), content_types(&overrides)),
        (
            "_rels/.rels".to_string(),
            relationships(&relationship(
                "rId1",
                "officeDocument",
                "ppt/presentation.xml",
            )),
        ),
        ("ppt/presentation.xml".to_string(), presentation),
        (
            "ppt/_rels/presentation.xml.rels".to_string(),
            presentation_rels,
        ),
        (
            "ppt/slideLayouts/slideLayout1.xml".to_string(),
            format!("<p:sldLayout xmlns:p=\"{P_NS}\"/>"),
        ),
        ("ppt/slides/slide1.xml".to_string(), slide_xml.clone()),
        ("ppt/slides/slide2.xml".to_string(), slide_xml),
        (
            "ppt/slides/_rels/slide1.xml.rels".to_string(),
            slide_rels("../media/imageA.png"),
        ),
        (
            "ppt/slides/_rels/slide2.xml.rels".to_string(),
            slide_rels("../media/imageB.png"),
        ),
        (
            "ppt/media/imageA.png".to_string(),
            "picture-only-a-bytes".to_string(),
        ),
        (
            "ppt/media/imageB.png".to_string(),
            "picture-only-b-bytes".to_string(),
        ),
    ];
    package(&entries)
}
