//! #4198 — master/layout/theme inheritance tests for imported decks.
//!
//! Fixtures are generated in-memory: a presentation with a dark master, a
//! layout that overrides the title geometry/typography, a master logo, a
//! footer, a hidden master shape, and slides with inherited backgrounds.

use super::test_support::package;
use super::{
    apply_inherited_text_style, contrast_ratio, legible_ink_for, model_slides, preserve_pptx,
    resolve_text_color, BackgroundFill, InheritedElementKind, MasterChain, PartKind,
    PreservedPptx, ResolvedTextStyle, SourceTexts,
};
use crate::types::ElementStyle;

const EMU: i64 = 12_700;

fn emu(value: i64) -> i64 {
    value * EMU
}

fn xfrm(x: i64, y: i64, width: i64, height: i64) -> String {
    format!(
        "<a:xfrm><a:off x=\"{}\" y=\"{}\"/><a:ext cx=\"{}\" cy=\"{}\"/></a:xfrm>",
        emu(x),
        emu(y),
        emu(width),
        emu(height)
    )
}

fn entries(items: Vec<(&str, String)>) -> Vec<u8> {
    let owned: Vec<(String, String)> = items
        .into_iter()
        .map(|(name, content)| (name.to_string(), content))
        .collect();
    package(&owned)
}

fn theme_xml(name: &str, colors: &[(&str, &str)], major: &str, minor: &str) -> String {
    let mut scheme = String::new();
    for (slot, value) in colors {
        scheme.push_str(&format!(
            "<a:{slot}><a:srgbClr val=\"{value}\"/></a:{slot}>"
        ));
    }
    format!(
        r##"<a:theme xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" name="{name}">
<a:themeElements>
<a:clrScheme name="{name}">{scheme}</a:clrScheme>
<a:fontScheme name="{name}">
<a:majorFont><a:latin typeface="{major}"/></a:majorFont>
<a:minorFont><a:latin typeface="{minor}"/></a:minorFont>
</a:fontScheme>
<a:fmtScheme name="{name}">
<a:fillStyleLst>
<a:solidFill><a:schemeClr val="phClr"/></a:solidFill>
<a:solidFill><a:schemeClr val="phClr"/></a:solidFill>
<a:solidFill><a:schemeClr val="phClr"/></a:solidFill>
</a:fillStyleLst>
<a:lnStyleLst/><a:effectStyleLst/>
<a:bgFillStyleLst>
<a:gradFill><a:gsLst>
<a:gs pos="0"><a:schemeClr val="phClr"/></a:gs>
<a:gs pos="100000"><a:schemeClr val="phClr"><a:shade val="40000"/></a:schemeClr></a:gs>
</a:gsLst><a:lin ang="5400000" scaled="1"/></a:gradFill>
<a:solidFill><a:schemeClr val="phClr"/></a:solidFill>
<a:solidFill><a:schemeClr val="phClr"/></a:solidFill>
</a:bgFillStyleLst>
</a:fmtScheme>
</a:themeElements>
</a:theme>"##
    )
}

fn default_palette() -> Vec<(&'static str, &'static str)> {
    vec![
        ("dk1", "101820"),
        ("lt1", "FAFBFD"),
        ("dk2", "334155"),
        ("lt2", "E2E8F0"),
        ("accent1", "2563EB"),
        ("accent2", "DC2626"),
        ("accent3", "16A34A"),
        ("accent4", "F59E0B"),
        ("accent5", "7C3AED"),
        ("accent6", "0891B2"),
        ("hlink", "2563EB"),
        ("folHlink", "7C3AED"),
    ]
}

fn presentation_xml(slide_count: usize, master_count: usize) -> String {
    let mut masters = String::new();
    for index in 0..master_count {
        masters.push_str(&format!(
            "<p:sldMasterId id=\"{}\" r:id=\"rId{}\"/>",
            2_147_483_648u64 + index as u64,
            1 + index
        ));
    }
    let mut slides = String::new();
    for index in 0..slide_count {
        slides.push_str(&format!(
            "<p:sldId id=\"{}\" r:id=\"rId{}\"/>",
            256 + index,
            1 + master_count + index
        ));
    }
    format!(
        r##"<p:presentation xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main">
<p:sldMasterIdLst>{masters}</p:sldMasterIdLst>
<p:sldIdLst>{slides}</p:sldIdLst>
<p:sldSz cx="12192000" cy="6858000"/><p:notesSz cx="6858000" cy="12192000"/>
</p:presentation>"##
    )
}

fn rels_xml(items: &[(&str, &str, &str)]) -> String {
    let mut out = String::from("<Relationships>");
    for (id, rel_type, target) in items {
        out.push_str(&format!(
            "<Relationship Id=\"{id}\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/{rel_type}\" Target=\"{target}\"/>"
        ));
    }
    out.push_str("</Relationships>");
    out
}

/// Fixture A: dark master background, master logo/footer/hidden decoration,
/// layout title geometry + typography, master body fallback, layout accent.
fn fixture_a() -> (Vec<u8>, String) {
    let theme = theme_xml(
        "Aurora",
        &default_palette(),
        "Aptos Display",
        "Aptos",
    );
    let master = format!(
        r##"<p:sldMaster xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main">
<p:cSld name="Aurora Master">
<p:bg><p:bgPr><a:solidFill><a:srgbClr val="0B1220"/></a:solidFill></p:bgPr></p:bg>
<p:spTree>
<p:nvGrpSpPr><p:cNvPr id="1" name=""/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr>
<p:grpSpPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="0" cy="0"/><a:chOff x="0" y="0"/><a:chExt cx="0" cy="0"/></a:xfrm></p:grpSpPr>
<p:pic>
  <p:nvPicPr><p:cNvPr id="2" name="Master Logo"/><p:cNvPicPr/><p:nvPr/></p:nvPicPr>
  <p:blipFill><a:blip r:embed="rId3"/><a:stretch><a:fillRect/></a:stretch></p:blipFill>
  <p:spPr>{logo}</p:spPr>
</p:pic>
<p:sp>
  <p:nvSpPr><p:cNvPr id="3" name="Footer"/><p:cNvSpPr/><p:nvPr/></p:nvSpPr>
  <p:spPr>{footer_frame}<a:prstGeom prst="rect"><a:avLst/></a:prstGeom></p:spPr>
  <p:txBody><a:bodyPr/><a:lstStyle/><a:p><a:r><a:rPr sz="1200"><a:solidFill><a:schemeClr val="lt1"/></a:solidFill><a:latin typeface="+mn-lt"/></a:rPr><a:t>Confidential footer</a:t></a:r></a:p></p:txBody>
</p:sp>
<p:sp>
  <p:nvSpPr><p:cNvPr id="4" name="Hidden Decoration" hidden="1"/><p:cNvSpPr/><p:nvPr/></p:nvSpPr>
  <p:spPr>{hidden_frame}<a:prstGeom prst="rect"><a:avLst/></a:prstGeom><a:solidFill><a:srgbClr val="FF00FF"/></a:solidFill></p:spPr>
  <p:txBody><a:bodyPr/><a:p><a:r><a:t>SECRET</a:t></a:r></a:p></p:txBody>
</p:sp>
<p:sp>
  <p:nvSpPr><p:cNvPr id="5" name="Title Placeholder"/><p:cNvSpPr/><p:nvPr><p:ph type="title"/></p:nvPr></p:nvSpPr>
  <p:spPr>{title_master_frame}</p:spPr>
  <p:txBody><a:bodyPr/><a:lstStyle/><a:p/></p:txBody>
</p:sp>
<p:sp>
  <p:nvSpPr><p:cNvPr id="6" name="Body Placeholder"/><p:cNvSpPr/><p:nvPr><p:ph type="body" idx="1"/></p:nvPr></p:nvSpPr>
  <p:spPr>{body_master_frame}</p:spPr>
  <p:txBody><a:bodyPr anchor="ctr"/><a:lstStyle/><a:p/></p:txBody>
</p:sp>
</p:spTree>
</p:cSld>
<p:clrMap bg1="lt1" tx1="dk1" bg2="lt2" tx2="dk2" accent1="accent1" accent2="accent2" accent3="accent3" accent4="accent4" accent5="accent5" accent6="accent6" hlink="hlink" folHlink="folHlink"/>
<p:txStyles>
<p:titleStyle><a:lvl1pPr algn="l"><a:defRPr sz="3000" b="1"><a:solidFill><a:schemeClr val="lt1"/></a:solidFill><a:latin typeface="+mj-lt"/></a:defRPr></a:lvl1pPr></p:titleStyle>
<p:bodyStyle>
<a:lvl1pPr><a:defRPr sz="1500"><a:solidFill><a:schemeClr val="tx1"/></a:solidFill><a:latin typeface="+mn-lt"/></a:defRPr></a:lvl1pPr>
<a:lvl2pPr><a:defRPr sz="1200"><a:solidFill><a:srgbClr val="94A3B8"/></a:solidFill><a:latin typeface="+mn-lt"/></a:defRPr></a:lvl2pPr>
</p:bodyStyle>
<p:otherStyle><a:lvl1pPr><a:defRPr sz="1200"><a:solidFill><a:schemeClr val="tx1"/></a:solidFill><a:latin typeface="+mn-lt"/></a:defRPr></a:lvl1pPr></p:otherStyle>
</p:txStyles>
</p:sldMaster>"##,
        logo = xfrm(20, 20, 80, 40),
        footer_frame = xfrm(60, 680, 600, 30),
        hidden_frame = xfrm(0, 0, 100, 100),
        title_master_frame = xfrm(60, 40, 800, 100),
        body_master_frame = xfrm(60, 180, 500, 300),
    );
    let layout = format!(
        r##"<p:sldLayout xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main" type="title" showMasterSp="1">
<p:cSld name="Dark Title">
<p:spTree>
<p:nvGrpSpPr><p:cNvPr id="1" name=""/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr>
<p:grpSpPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="0" cy="0"/><a:chOff x="0" y="0"/><a:chExt cx="0" cy="0"/></a:xfrm></p:grpSpPr>
<p:sp>
  <p:nvSpPr><p:cNvPr id="2" name="Layout Title"/><p:cNvSpPr/><p:nvPr><p:ph type="title"/></p:nvPr></p:nvSpPr>
  <p:spPr>{layout_title_frame}</p:spPr>
  <p:txBody><a:bodyPr anchor="t"/><a:lstStyle>
    <a:lvl1pPr algn="ctr"><a:defRPr sz="4000" b="1"><a:solidFill><a:schemeClr val="lt1"/></a:solidFill><a:latin typeface="+mj-lt"/></a:defRPr></a:lvl1pPr>
  </a:lstStyle><a:p/></p:txBody>
</p:sp>
<p:sp>
  <p:nvSpPr><p:cNvPr id="3" name="Layout Rule"/><p:cNvSpPr/><p:nvPr/></p:nvSpPr>
  <p:spPr>{layout_rule_frame}<a:prstGeom prst="rect"><a:avLst/></a:prstGeom><a:solidFill><a:schemeClr val="accent1"/></a:solidFill></p:spPr>
</p:sp>
</p:spTree>
</p:cSld>
<p:clrMapOvr><a:masterClrMapping/></p:clrMapOvr>
</p:sldLayout>"##,
        layout_title_frame = xfrm(80, 50, 900, 120),
        layout_rule_frame = xfrm(80, 160, 900, 4),
    );
    let slide = r##"<p:sld xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main">
<p:cSld><p:spTree>
<p:nvGrpSpPr><p:cNvPr id="1" name=""/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr>
<p:grpSpPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="0" cy="0"/><a:chOff x="0" y="0"/><a:chExt cx="0" cy="0"/></a:xfrm></p:grpSpPr>
<p:sp>
  <p:nvSpPr><p:cNvPr id="2" name="Title"/><p:cNvSpPr/><p:nvPr><p:ph type="title"/></p:nvPr></p:nvSpPr>
  <p:spPr/><p:txBody><a:bodyPr/><a:lstStyle/><a:p><a:r><a:t>Inherited title</a:t></a:r></a:p></p:txBody>
</p:sp>
<p:sp>
  <p:nvSpPr><p:cNvPr id="3" name="Body"/><p:cNvSpPr/><p:nvPr><p:ph idx="1"/></p:nvPr></p:nvSpPr>
  <p:spPr/><p:txBody><a:bodyPr/><a:lstStyle/><a:p><a:r><a:t>Body copy</a:t></a:r></a:p></p:txBody>
</p:sp>
</p:spTree></p:cSld>
</p:sld>"##.to_string();

    let presentation_rels = rels_xml(&[
        ("rId1", "slideMaster", "slideMasters/slideMaster1.xml"),
        ("rId2", "slide", "slides/slide1.xml"),
        ("rId3", "theme", "theme/theme1.xml"),
    ]);
    let master_rels = rels_xml(&[
        ("rId1", "slideLayout", "../slideLayouts/slideLayout1.xml"),
        ("rId2", "theme", "../theme/theme1.xml"),
        ("rId3", "image", "../media/logo.png"),
    ]);
    let layout_rels = rels_xml(&[("rId1", "slideMaster", "../slideMasters/slideMaster1.xml")]);
    let slide_rels = rels_xml(&[("rId1", "slideLayout", "../slideLayouts/slideLayout1.xml")]);
    let bytes = entries(vec![
        ("ppt/presentation.xml", presentation_xml(1, 1)),
        ("ppt/_rels/presentation.xml.rels", presentation_rels),
        ("ppt/slideMasters/slideMaster1.xml", master),
        ("ppt/slideMasters/_rels/slideMaster1.xml.rels", master_rels),
        ("ppt/slideLayouts/slideLayout1.xml", layout),
        ("ppt/slideLayouts/_rels/slideLayout1.xml.rels", layout_rels),
        ("ppt/slides/slide1.xml", slide.clone()),
        ("ppt/slides/_rels/slide1.xml.rels", slide_rels),
        (
            "ppt/theme/theme1.xml",
            theme,
        ),
        ("ppt/media/logo.png", "PNGDATA".to_string()),
    ]);
    (bytes, slide)
}

#[test]
fn nested_layout_and_master_placeholders_resolve_geometry_and_level_styles() {
    let (bytes, slide) = fixture_a();
    let chain = MasterChain::load(&bytes).expect("load inheritance chain");
    let resolved = chain.resolve_slide("ppt/slides/slide1.xml", &slide);

    assert_eq!(resolved.layout_part.as_deref(), Some("ppt/slideLayouts/slideLayout1.xml"));
    assert_eq!(resolved.master_part.as_deref(), Some("ppt/slideMasters/slideMaster1.xml"));
    assert_eq!(resolved.theme_part.as_deref(), Some("ppt/theme/theme1.xml"));
    assert_eq!(resolved.theme_name, "Aurora");
    assert_eq!(resolved.background.source, PartKind::Master);
    assert_eq!(resolved.background.fill, BackgroundFill::Solid("#0b1220".to_string()));

    assert_eq!(resolved.placeholders.len(), 2);
    let title = resolved
        .placeholder_for_shape_xml(
            "<p:sp><p:nvSpPr><p:cNvPr id=\"2\" name=\"Title\"/><p:cNvSpPr/><p:nvPr><p:ph type=\"title\"/></p:nvPr></p:nvSpPr><p:spPr/><p:txBody><a:p><a:r><a:t>t</a:t></a:r></a:p></p:txBody></p:sp>",
        )
        .expect("title placeholder resolves");
    assert_eq!(title.ph_type, "title");
    assert_eq!(title.frame_source, Some(PartKind::Layout));
    let frame = title.frame.expect("layout geometry is inherited");
    assert!((frame.x - 80.0).abs() < 0.01);
    assert!((frame.y - 50.0).abs() < 0.01);
    assert!((frame.width - 900.0).abs() < 0.01);
    assert!((frame.height - 120.0).abs() < 0.01);

    let title_style = title.style_for_level(1).expect("level 1");
    assert!((title_style.font_size.unwrap() - 4000.0 / 75.0).abs() < 0.001);
    assert_eq!(title_style.bold, Some(true));
    assert_eq!(title_style.color.as_deref(), Some("#fafbfd"));
    assert_eq!(title_style.font_family.as_deref(), Some("Aptos Display"));
    assert_eq!(title_style.align.as_deref(), Some("center"));
    assert!(!title_style.color_approximated);
    assert_eq!(title.body.anchor, "top");

    let body = resolved
        .placeholder_for_shape_xml(
            "<p:sp><p:nvSpPr><p:cNvPr id=\"3\" name=\"Body\"/><p:cNvSpPr/><p:nvPr><p:ph idx=\"1\"/></p:nvPr></p:nvSpPr><p:spPr/><p:txBody><a:p><a:r><a:t>b</a:t></a:r></a:p></p:txBody></p:sp>",
        )
        .expect("body placeholder falls back to master");
    assert_eq!(body.ph_type, "body");
    assert_eq!(body.frame_source, Some(PartKind::Master));
    let body_frame = body.frame.expect("master geometry is inherited");
    assert!((body_frame.x - 60.0).abs() < 0.01);
    assert!((body_frame.y - 180.0).abs() < 0.01);
    assert!((body_frame.width - 500.0).abs() < 0.01);
    assert!((body_frame.height - 300.0).abs() < 0.01);
    assert_eq!(body.body.anchor, "middle");

    let body_level_1 = body.style_for_level(1).expect("body level 1");
    assert!((body_level_1.font_size.unwrap() - 20.0).abs() < 0.001);
    assert_eq!(body_level_1.color.as_deref(), Some("#101820"));
    assert_eq!(body_level_1.font_family.as_deref(), Some("Aptos"));
    let body_level_2 = body.style_for_level(2).expect("body level 2");
    assert!((body_level_2.font_size.unwrap() - 16.0).abs() < 0.001);
    assert_eq!(body_level_2.color.as_deref(), Some("#94a3b8"));
    assert_eq!(body_level_2.font_family.as_deref(), Some("Aptos"));

    // The title's authored/inherited light ink stays untouched on the dark
    // master background rather than being replaced by a fallback.
    let mut style = title.style_for_level_on_background(1, &resolved.background.effective_color()).expect("style");
    assert_eq!(style.color.as_deref(), Some("#fafbfd"));
    assert!(!style.color_for_background("#ffffff"));
}

#[test]
fn master_artwork_logo_footer_and_hidden_shapes_are_resolved() {
    let (bytes, slide) = fixture_a();
    let chain = MasterChain::load(&bytes).expect("load inheritance chain");
    let resolved = chain.resolve_slide("ppt/slides/slide1.xml", &slide);

    let names: Vec<&str> = resolved
        .inherited_elements
        .iter()
        .filter_map(|element| element.name.as_deref())
        .collect();
    assert_eq!(names, vec!["Master Logo", "Footer", "Layout Rule"]);
    assert!(!resolved
        .inherited_elements
        .iter()
        .any(|element| element.name.as_deref() == Some("Hidden Decoration")));
    assert!(!resolved
        .inherited_elements
        .iter()
        .any(|element| element.text.as_deref() == Some("SECRET")));

    let logo = &resolved.inherited_elements[0];
    assert_eq!(logo.origin, PartKind::Master);
    assert_eq!(logo.kind, InheritedElementKind::Picture);
    assert_eq!(logo.media_part.as_deref(), Some("ppt/media/logo.png"));
    assert!(logo.image_src.as_deref().unwrap_or("").starts_with("data:image/png;base64,"));
    assert!((logo.frame.width - 80.0).abs() < 0.01);

    let footer = &resolved.inherited_elements[1];
    assert_eq!(footer.origin, PartKind::Master);
    assert_eq!(footer.kind, InheritedElementKind::Shape);
    assert_eq!(footer.text.as_deref(), Some("Confidential footer"));
    assert_eq!(footer.style.color.as_deref(), Some("#fafbfd"));
    assert!((footer.style.font_size.unwrap() - 16.0).abs() < 0.001);
    assert_eq!(footer.style.font_family.as_deref(), Some("Aptos"));

    let rule = &resolved.inherited_elements[2];
    assert_eq!(rule.origin, PartKind::Layout);
    assert_eq!(rule.part, "ppt/slideLayouts/slideLayout1.xml");
    assert_eq!(rule.fill.as_deref(), Some("#2563eb"));
    assert!((rule.frame.height - 4.0).abs() < 0.01);

    // Layout/master placeholder templates are resolved into the slide
    // placeholder, never composed as extra duplicate artwork.
    assert!(resolved
        .inherited_elements
        .iter()
        .all(|element| element.name.as_deref() != Some("Title Placeholder")
            && element.name.as_deref() != Some("Body Placeholder")
            && element.name.as_deref() != Some("Layout Title")));
}

#[test]
fn imported_master_art_is_carried_as_read_only_background_and_rendered() {
    let (bytes, _) = fixture_a();
    let presentation = super::load_pptx(&bytes).expect("import inherited artwork fixture");
    let slide = presentation.slides.first().expect("imported slide");
    let inherited = &slide.background.inherited_elements;
    assert_eq!(
        inherited.iter().filter_map(|item| item.name.as_deref()).collect::<Vec<_>>(),
        vec!["Master Logo", "Footer", "Layout Rule"]
    );
    assert!(
        slide.elements.iter().all(|element| element.id != "Master Logo"),
        "source master content stays outside editable/exported slide elements"
    );

    let stored = serde_json::to_vec(&presentation).expect("serialize imported presentation");
    let reopened: crate::types::Presentation =
        serde_json::from_slice(&stored).expect("deserialize imported presentation");
    assert_eq!(reopened.slides[0].background.inherited_elements, *inherited);

    let html = crate::ui_fragments::sidebars::render_presentation_view(&reopened, 0);
    let logo = html.find("data-source-id=\"4\"").expect("master logo layer rendered");
    let footer = html.find("Confidential footer").expect("master footer rendered");
    let rule = html.find("data-origin=\"layout\"").expect("layout artwork rendered");
    let editable = html.find("class=\"sl-element\"").expect("editable slide element rendered");
    assert!(logo < editable && footer < editable && rule < editable);
    assert!(!html.contains("SECRET"), "hidden master decoration stays suppressed");
}

#[test]
fn master_editor_summaries_preserve_theme_palette_fonts_and_counts() {
    let (bytes, _) = fixture_a();
    let chain = MasterChain::load(&bytes).expect("load inheritance chain");
    let theme = chain.presentation_theme().expect("source theme");
    assert_eq!(theme.name, "Aurora");
    assert_eq!(theme.colors.primary, "#2563eb");
    assert_eq!(theme.colors.background, "#fafbfd");
    assert_eq!(theme.colors.text, "#101820");
    assert_eq!(theme.fonts.heading, "Aptos Display");
    assert_eq!(theme.fonts.body, "Aptos");

    let masters = chain.masters();
    assert_eq!(masters.len(), 1);
    let master = &masters[0];
    assert_eq!(master.name, "Aurora Master");
    assert_eq!(master.theme_name, "Aurora");
    assert_eq!(master.palette.get("accent1").map(String::as_str), Some("#2563eb"));
    assert_eq!(master.major_font.as_deref(), Some("Aptos Display"));
    assert_eq!(master.minor_font.as_deref(), Some("Aptos"));
    assert_eq!(master.slide_count, 1);
    assert_eq!(master.background, BackgroundFill::Solid("#0b1220".to_string()));
    assert_eq!(master.layouts.len(), 1);
    let layout = &master.layouts[0];
    assert_eq!(layout.name, "Dark Title");
    assert_eq!(layout.master_part.as_deref(), Some("ppt/slideMasters/slideMaster1.xml"));
    assert_eq!(layout.slide_count, 1);
    assert_eq!(layout.placeholder_types, vec!["title".to_string()]);
}

#[test]
fn background_override_gradient_and_master_picture() {
    let theme = theme_xml("Backdrops", &default_palette(), "Aptos Display", "Aptos");
    let master = r##"<p:sldMaster xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main">
<p:cSld name="Picture Master">
<p:bg><p:bgPr><a:blipFill><a:blip r:embed="rIdBg"/><a:stretch><a:fillRect/></a:stretch></a:blipFill></p:bgPr></p:bg>
<p:spTree><p:nvGrpSpPr><p:cNvPr id="1" name=""/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr/></p:spTree>
</p:cSld>
<p:clrMap bg1="lt1" tx1="dk1" bg2="lt2" tx2="dk2" accent1="accent1" accent2="accent2" accent3="accent3" accent4="accent4" accent5="accent5" accent6="accent6" hlink="hlink" folHlink="folHlink"/>
</p:sldMaster>"##.to_string();
    let layout_plain = r##"<p:sldLayout xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main">
<p:cSld name="Inherit Master"><p:spTree/></p:cSld>
</p:sldLayout>"##
        .to_string();
    let layout_gradient = r##"<p:sldLayout xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main">
<p:cSld name="Gradient Layout">
<p:bg><p:bgPr><a:gradFill><a:gsLst><a:gs pos="0"><a:srgbClr val="112233"/></a:gs><a:gs pos="100000"><a:srgbClr val="445566"/></a:gs></a:gsLst><a:lin ang="5400000" scaled="1"/></a:gradFill></p:bgPr></p:bg>
<p:spTree/>
</p:cSld>
</p:sldLayout>"##
        .to_string();
    let slide_plain = r##"<p:sld xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main"><p:cSld><p:spTree/></p:cSld></p:sld>"##.to_string();
    let slide_override = r##"<p:sld xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main"><p:cSld><p:bg><p:bgPr><a:solidFill><a:srgbClr val="ABCDEF"/></a:solidFill></p:bgPr></p:bg><p:spTree/></p:cSld></p:sld>"##.to_string();
    let bytes = entries(vec![
        ("ppt/presentation.xml", presentation_xml(3, 1)),
        (
            "ppt/_rels/presentation.xml.rels",
            rels_xml(&[
                ("rId1", "slideMaster", "slideMasters/slideMaster1.xml"),
                ("rId2", "slide", "slides/slide1.xml"),
                ("rId3", "slide", "slides/slide2.xml"),
                ("rId4", "slide", "slides/slide3.xml"),
                ("rId5", "theme", "theme/theme1.xml"),
            ]),
        ),
        ("ppt/theme/theme1.xml", theme),
        ("ppt/slideMasters/slideMaster1.xml", master),
        (
            "ppt/slideMasters/_rels/slideMaster1.xml.rels",
            rels_xml(&[
                ("rIdBg", "image", "../media/background.png"),
                ("rIdTheme", "theme", "../theme/theme1.xml"),
                ("rIdL1", "slideLayout", "../slideLayouts/slideLayout1.xml"),
                ("rIdL2", "slideLayout", "../slideLayouts/slideLayout2.xml"),
            ]),
        ),
        ("ppt/slideLayouts/slideLayout1.xml", layout_plain),
        (
            "ppt/slideLayouts/_rels/slideLayout1.xml.rels",
            rels_xml(&[("rId1", "slideMaster", "../slideMasters/slideMaster1.xml")]),
        ),
        ("ppt/slideLayouts/slideLayout2.xml", layout_gradient),
        (
            "ppt/slideLayouts/_rels/slideLayout2.xml.rels",
            rels_xml(&[("rId1", "slideMaster", "../slideMasters/slideMaster1.xml")]),
        ),
        ("ppt/slides/slide1.xml", slide_plain.clone()),
        (
            "ppt/slides/_rels/slide1.xml.rels",
            rels_xml(&[("rId1", "slideLayout", "../slideLayouts/slideLayout1.xml")]),
        ),
        ("ppt/slides/slide2.xml", slide_plain.clone()),
        (
            "ppt/slides/_rels/slide2.xml.rels",
            rels_xml(&[("rId1", "slideLayout", "../slideLayouts/slideLayout2.xml")]),
        ),
        ("ppt/slides/slide3.xml", slide_override.clone()),
        (
            "ppt/slides/_rels/slide3.xml.rels",
            rels_xml(&[("rId1", "slideLayout", "../slideLayouts/slideLayout2.xml")]),
        ),
        ("ppt/media/background.png", "BGDATA".to_string()),
    ]);
    let chain = MasterChain::load(&bytes).expect("load inheritance chain");

    // Slide 1 has no background of its own: the master's picture wins.
    let slide1 = chain.resolve_slide("ppt/slides/slide1.xml", &slide_plain);
    assert_eq!(slide1.background.source, PartKind::Master);
    match &slide1.background.fill {
        BackgroundFill::Image { src, media_part, .. } => {
            assert_eq!(media_part, "ppt/media/background.png");
            assert!(src.starts_with("data:image/png;base64,"));
        }
        other => panic!("expected a master picture background, got {other:?}"),
    }
    let model_bg = slide1.background.to_slide_background();
    assert_eq!(model_bg.bg_type, "image");
    assert!(model_bg.image_url.is_some());

    // Slide 2's layout overrides the master with a gradient.
    let slide2 = chain.resolve_slide("ppt/slides/slide2.xml", &slide_plain);
    assert_eq!(slide2.background.source, PartKind::Layout);
    match &slide2.background.fill {
        BackgroundFill::Gradient {
            gradient_type,
            angle,
            stops,
        } => {
            assert_eq!(gradient_type, "linear");
            assert!((*angle - 90.0).abs() < 0.01);
            assert_eq!(stops.len(), 2);
            assert_eq!(stops[0].color, "#112233");
            assert!((stops[0].position - 0.0).abs() < 0.001);
            assert_eq!(stops[1].color, "#445566");
            assert!((stops[1].position - 1.0).abs() < 0.001);
        }
        other => panic!("expected a gradient background, got {other:?}"),
    }
    let model_bg = slide2.background.to_slide_background();
    assert_eq!(model_bg.bg_type, "gradient");
    let gradient = model_bg.gradient.expect("gradient style");
    assert_eq!(gradient.stops.len(), 2);
    assert!((gradient.angle - 90.0).abs() < 0.01);

    // Slide 3 overrides the layout with its own solid background.
    let slide3 = chain.resolve_slide("ppt/slides/slide3.xml", &slide_override);
    assert_eq!(slide3.background.source, PartKind::Slide);
    assert_eq!(
        slide3.background.fill,
        BackgroundFill::Solid("#abcdef".to_string())
    );
    assert_eq!(slide3.background.effective_color(), "#abcdef");
}

#[test]
fn theme_color_map_overrides_flow_through_master_layout_and_slide() {
    let theme = theme_xml(
        "Mapped",
        &[
            ("dk1", "111111"),
            ("lt1", "FDFDFD"),
            ("dk2", "333333"),
            ("lt2", "E5E5E5"),
            ("accent1", "2563EB"),
            ("accent2", "DC2626"),
            ("accent3", "16A34A"),
            ("accent4", "F59E0B"),
            ("accent5", "7C3AED"),
            ("accent6", "0891B2"),
            ("hlink", "2563EB"),
            ("folHlink", "7C3AED"),
        ],
        "Aptos Display",
        "Aptos",
    );
    let master = r##"<p:sldMaster xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main">
<p:cSld name="Mapped Master">
<p:spTree>
<p:nvGrpSpPr><p:cNvPr id="1" name=""/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr>
<p:grpSpPr/>
<p:sp>
  <p:nvSpPr><p:cNvPr id="2" name="Title"/><p:cNvSpPr/><p:nvPr><p:ph type="title"/></p:nvPr></p:nvSpPr>
  <p:spPr><a:xfrm><a:off x="635000" y="381000"/><a:ext cx="10160000" cy="1270000"/></a:xfrm></p:spPr>
  <p:txBody><a:bodyPr/><a:lstStyle/><a:p/></p:txBody>
</p:sp>
</p:spTree>
</p:cSld>
<p:clrMap bg1="lt1" tx1="dk1" bg2="lt2" tx2="dk2" accent1="accent1" accent2="accent2" accent3="accent3" accent4="accent4" accent5="accent5" accent6="accent6" hlink="hlink" folHlink="folHlink"/>
<p:txStyles>
<p:titleStyle><a:lvl1pPr><a:defRPr sz="3000" b="1"><a:solidFill><a:schemeClr val="tx1"/></a:solidFill><a:latin typeface="+mj-lt"/></a:defRPr></a:lvl1pPr></p:titleStyle>
<p:bodyStyle/><p:otherStyle/>
</p:txStyles>
</p:sldMaster>"##
        .to_string();
    let layout = r##"<p:sldLayout xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main">
<p:cSld name="Override Layout">
<p:spTree>
<p:nvGrpSpPr><p:cNvPr id="1" name=""/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr>
<p:grpSpPr/>
<p:sp>
  <p:nvSpPr><p:cNvPr id="2" name="Title"/><p:cNvSpPr/><p:nvPr><p:ph type="title"/></p:nvPr></p:nvSpPr>
  <p:spPr/>
  <p:txBody><a:bodyPr/><a:lstStyle/><a:p/></p:txBody>
</p:sp>
</p:spTree>
</p:cSld>
<p:clrMapOvr><a:overrideClrMapping bg1="lt1" tx1="lt1" bg2="lt2" tx2="dk2" accent1="accent1" accent2="accent2" accent3="accent3" accent4="accent4" accent5="accent5" accent6="accent6" hlink="hlink" folHlink="folHlink"/></p:clrMapOvr>
</p:sldLayout>"##
        .to_string();
    let slide_plain = r##"<p:sld xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main">
<p:cSld><p:spTree>
<p:nvGrpSpPr><p:cNvPr id="1" name=""/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr/>
<p:sp><p:nvSpPr><p:cNvPr id="2" name="Title"/><p:cNvSpPr/><p:nvPr><p:ph type="title"/></p:nvPr></p:nvSpPr><p:spPr/><p:txBody><a:bodyPr/><a:lstStyle/><a:p><a:r><a:t>Title</a:t></a:r></a:p></p:txBody></p:sp>
</p:spTree></p:cSld>
</p:sld>"##
        .to_string();
    let slide_override = r##"<p:sld xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main">
<p:cSld><p:spTree>
<p:nvGrpSpPr><p:cNvPr id="1" name=""/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr/>
<p:sp><p:nvSpPr><p:cNvPr id="2" name="Title"/><p:cNvSpPr/><p:nvPr><p:ph type="title"/></p:nvPr></p:nvSpPr><p:spPr/><p:txBody><a:bodyPr/><a:lstStyle/><a:p><a:r><a:t>Title</a:t></a:r></a:p></p:txBody></p:sp>
</p:spTree></p:cSld>
<p:clrMapOvr><a:overrideClrMapping bg1="dk1" tx1="accent1"/></p:clrMapOvr>
</p:sld>"##
        .to_string();
    let bytes = entries(vec![
        ("ppt/presentation.xml", presentation_xml(2, 1)),
        (
            "ppt/_rels/presentation.xml.rels",
            rels_xml(&[
                ("rId1", "slideMaster", "slideMasters/slideMaster1.xml"),
                ("rId2", "slide", "slides/slide1.xml"),
                ("rId3", "slide", "slides/slide2.xml"),
                ("rId4", "theme", "theme/theme1.xml"),
            ]),
        ),
        ("ppt/theme/theme1.xml", theme),
        ("ppt/slideMasters/slideMaster1.xml", master),
        (
            "ppt/slideMasters/_rels/slideMaster1.xml.rels",
            rels_xml(&[
                ("rId1", "slideLayout", "../slideLayouts/slideLayout1.xml"),
                ("rId2", "theme", "../theme/theme1.xml"),
            ]),
        ),
        ("ppt/slideLayouts/slideLayout1.xml", layout),
        (
            "ppt/slideLayouts/_rels/slideLayout1.xml.rels",
            rels_xml(&[("rId1", "slideMaster", "../slideMasters/slideMaster1.xml")]),
        ),
        ("ppt/slides/slide1.xml", slide_plain.clone()),
        (
            "ppt/slides/_rels/slide1.xml.rels",
            rels_xml(&[("rId1", "slideLayout", "../slideLayouts/slideLayout1.xml")]),
        ),
        ("ppt/slides/slide2.xml", slide_override.clone()),
        (
            "ppt/slides/_rels/slide2.xml.rels",
            rels_xml(&[("rId1", "slideLayout", "../slideLayouts/slideLayout1.xml")]),
        ),
    ]);
    let chain = MasterChain::load(&bytes).expect("load inheritance chain");

    // Layout override maps tx1→lt1: the title inherited master's tx1 style and
    // resolves to the light theme slot; theme bg1→lt1 is the effective page.
    let slide1 = chain.resolve_slide("ppt/slides/slide1.xml", &slide_plain);
    let title1 = slide1
        .placeholders
        .first()
        .expect("title placeholder resolves through layout/master");
    assert_eq!(title1.style_for_level(1).unwrap().color.as_deref(), Some("#fdfdfd"));
    assert_eq!(slide1.background.source, PartKind::Theme);
    assert_eq!(slide1.background.fill, BackgroundFill::Solid("#fdfdfd".to_string()));
    // Layout placeholder has no xfrm, so the master title geometry wins.
    assert_eq!(title1.frame_source, Some(PartKind::Master));
    assert!((title1.frame.unwrap().x - 50.0).abs() < 0.01);

    // Slide override wins over the layout: tx1→accent1 (aliases through the
    // colour map) and bg1→dk1 for a dark page.
    let slide2 = chain.resolve_slide("ppt/slides/slide2.xml", &slide_override);
    let title2 = slide2
        .placeholders
        .first()
        .expect("title placeholder resolves through layout/master");
    assert_eq!(title2.style_for_level(1).unwrap().color.as_deref(), Some("#2563eb"));
    assert_eq!(slide2.background.source, PartKind::Theme);
    assert_eq!(slide2.background.fill, BackgroundFill::Solid("#111111".to_string()));

    // Alias chain: a slide override can map a slot to another alias.
    assert_eq!(slide2.color_map.resolve_slot("tx1"), "accent1");
}

#[test]
fn unresolved_text_colour_falls_back_legibly_on_dark_and_light_pages() {
    let (dark_color, dark_approx) = resolve_text_color(None, "#0b1220");
    assert!(dark_approx);
    assert!(contrast_ratio(&dark_color, "#0b1220") >= 4.5);
    assert_eq!(dark_color, "#f8fafc");

    let (light_color, light_approx) = resolve_text_color(None, "#ffffff");
    assert!(light_approx);
    assert!(contrast_ratio(&light_color, "#ffffff") >= 4.5);
    assert_eq!(light_color, "#0f172a");

    // Intentionally authored colours are respected even when low contrast.
    let (authored, approx) = resolve_text_color(Some("#f8fafc"), "#ffffff");
    assert!(!approx);
    assert_eq!(authored, "#f8fafc");
    let (authored_css, approx) = resolve_text_color(Some("rgb(248, 250, 252)"), "#ffffff");
    assert!(!approx);
    assert_eq!(authored_css, "rgb(248, 250, 252)");
    // Invalid values are treated as unresolved and flagged.
    let (invalid_color, invalid_approx) = resolve_text_color(Some("not-a-colour"), "#ffffff");
    assert!(invalid_approx);
    assert_eq!(invalid_color, "#0f172a");

    assert_eq!(legible_ink_for("#000000"), "#f8fafc");
    assert_eq!(legible_ink_for("#ffffff"), "#0f172a");

    // A resolved placeholder style with no authored colour uses the effective
    // page background for its fallback and flags the approximation.
    let mut style = ResolvedTextStyle::default();
    assert!(style.color_for_background("#0b1220"));
    assert_eq!(style.color.as_deref(), Some("#f8fafc"));
    assert!(style.color_approximated);
    assert!(!style.color_for_background("#ffffff"));
    assert_eq!(style.color.as_deref(), Some("#f8fafc"));

    let mut dark_style = ResolvedTextStyle::default();
    let mut local = ElementStyle::default();
    let approx = apply_inherited_text_style(&dark_style, &mut local, "#ffffff");
    assert!(approx);
    assert_eq!(local.color.as_deref(), Some("#0f172a"));

    // An authored local colour is never overridden by the fallback.
    let mut authored_local = ElementStyle {
        color: Some("#f8fafc".to_string()),
        ..ElementStyle::default()
    };
    let approx = apply_inherited_text_style(&dark_style, &mut authored_local, "#ffffff");
    assert!(!approx);
    assert_eq!(authored_local.color.as_deref(), Some("#f8fafc"));
    dark_style.color = Some("#123456".to_string());
    let mut inherited_local = ElementStyle::default();
    apply_inherited_text_style(&dark_style, &mut inherited_local, "#ffffff");
    assert_eq!(inherited_local.color.as_deref(), Some("#123456"));
}

#[test]
fn master_color_map_drives_presentation_theme_and_missing_theme_falls_back() {
    let theme = theme_xml("Mapped", &default_palette(), "Aptos Display", "Aptos");
    let master = r##"<p:sldMaster xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main">
<p:cSld name="Dark Master"><p:spTree/></p:cSld>
<p:clrMap bg1="dk1" tx1="lt1" bg2="lt2" tx2="dk2" accent1="accent1" accent2="accent2" accent3="accent3" accent4="accent4" accent5="accent5" accent6="accent6" hlink="hlink" folHlink="folHlink"/>
</p:sldMaster>"##
        .to_string();
    let bytes = entries(vec![
        ("ppt/presentation.xml", presentation_xml(0, 1)),
        (
            "ppt/_rels/presentation.xml.rels",
            rels_xml(&[
                ("rId1", "slideMaster", "slideMasters/slideMaster1.xml"),
                ("rId2", "theme", "theme/theme1.xml"),
            ]),
        ),
        ("ppt/theme/theme1.xml", theme.clone()),
        ("ppt/slideMasters/slideMaster1.xml", master.clone()),
        (
            "ppt/slideMasters/_rels/slideMaster1.xml.rels",
            rels_xml(&[("rId1", "theme", "../theme/theme1.xml")]),
        ),
    ]);
    let chain = MasterChain::load(&bytes).expect("load");
    let mapped = chain.presentation_theme().expect("mapped theme");
    assert_eq!(mapped.colors.background, "#101820");
    assert_eq!(mapped.colors.text, "#fafbfd");

    // A dangling presentation theme relationship must not hide the master theme.
    let dangling = entries(vec![
        ("ppt/presentation.xml", presentation_xml(0, 1)),
        (
            "ppt/_rels/presentation.xml.rels",
            rels_xml(&[
                ("rId1", "slideMaster", "slideMasters/slideMaster1.xml"),
                ("rId2", "theme", "theme/missing.xml"),
            ]),
        ),
        ("ppt/theme/theme1.xml", theme),
        ("ppt/slideMasters/slideMaster1.xml", master),
        (
            "ppt/slideMasters/_rels/slideMaster1.xml.rels",
            rels_xml(&[("rId1", "theme", "../theme/theme1.xml")]),
        ),
    ]);
    let chain = MasterChain::load(&dangling).expect("load");
    let fallback = chain.presentation_theme().expect("master theme fallback");
    assert_eq!(fallback.name, "Mapped");
}

#[test]
fn master_placeholder_lookup_prefers_the_matching_index() {
    let theme = theme_xml("Indexed", &default_palette(), "Aptos Display", "Aptos");
    let master = format!(
        r##"<p:sldMaster xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main">
<p:cSld name="Indexed Master"><p:spTree>
<p:nvGrpSpPr><p:cNvPr id="1" name=""/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr/>
<p:sp><p:nvSpPr><p:cNvPr id="2" name="Body One"/><p:cNvSpPr/><p:nvPr><p:ph type="body" idx="1"/></p:nvPr></p:nvSpPr><p:spPr>{one}</p:spPr><p:txBody><a:bodyPr/><a:lstStyle/><a:p/></p:txBody></p:sp>
<p:sp><p:nvSpPr><p:cNvPr id="3" name="Body Two"/><p:cNvSpPr/><p:nvPr><p:ph type="body" idx="7"/></p:nvPr></p:nvSpPr><p:spPr>{two}</p:spPr><p:txBody><a:bodyPr/><a:lstStyle/><a:p/></p:txBody></p:sp>
</p:spTree></p:cSld>
<p:clrMap bg1="lt1" tx1="dk1" bg2="lt2" tx2="dk2" accent1="accent1" accent2="accent2" accent3="accent3" accent4="accent4" accent5="accent5" accent6="accent6" hlink="hlink" folHlink="folHlink"/>
</p:sldMaster>"##,
        one = xfrm(60, 180, 500, 300),
        two = xfrm(70, 200, 400, 250),
    );
    let slide = r##"<p:sld xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main">
<p:cSld><p:spTree>
<p:nvGrpSpPr><p:cNvPr id="1" name=""/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr/>
<p:sp><p:nvSpPr><p:cNvPr id="2" name="Body"/><p:cNvSpPr/><p:nvPr><p:ph type="body" idx="7"/></p:nvPr></p:nvSpPr><p:spPr/><p:txBody><a:bodyPr/><a:lstStyle/><a:p/></p:txBody></p:sp>
</p:spTree></p:cSld></p:sld>"##
        .to_string();
    let bytes = entries(vec![
        ("ppt/presentation.xml", presentation_xml(1, 1)),
        (
            "ppt/_rels/presentation.xml.rels",
            rels_xml(&[
                ("rId1", "slideMaster", "slideMasters/slideMaster1.xml"),
                ("rId2", "slide", "slides/slide1.xml"),
                ("rId3", "theme", "theme/theme1.xml"),
            ]),
        ),
        ("ppt/theme/theme1.xml", theme),
        ("ppt/slideMasters/slideMaster1.xml", master),
        (
            "ppt/slideMasters/_rels/slideMaster1.xml.rels",
            rels_xml(&[("rId1", "theme", "../theme/theme1.xml")]),
        ),
        ("ppt/slides/slide1.xml", slide.clone()),
        (
            "ppt/slides/_rels/slide1.xml.rels",
            rels_xml(&[("rId1", "slideLayout", "../slideLayouts/slideLayout1.xml")]),
        ),
    ]);
    let chain = MasterChain::load(&bytes).expect("load");
    let resolved = chain.resolve_slide("ppt/slides/slide1.xml", &slide);
    let body = resolved.placeholders.first().expect("body placeholder");
    assert_eq!(body.frame_source, Some(PartKind::Master));
    let frame = body.frame.expect("master frame");
    assert!((frame.x - 70.0).abs() < 0.01);
    assert!((frame.y - 200.0).abs() < 0.01);
    assert!((frame.width - 400.0).abs() < 0.01);
    assert!((frame.height - 250.0).abs() < 0.01);
}

#[test]
fn explicit_no_fill_on_master_artwork_is_not_replaced_by_style_fill() {
    let theme = theme_xml("NoFill", &default_palette(), "Aptos Display", "Aptos");
    let master = format!(
        r##"<p:sldMaster xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main">
<p:cSld name="NoFill Master"><p:spTree>
<p:nvGrpSpPr><p:cNvPr id="1" name=""/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr/>
<p:sp><p:nvSpPr><p:cNvPr id="2" name="Hollow"/><p:cNvSpPr/><p:nvPr/></p:nvSpPr><p:spPr>{frame}<a:prstGeom prst="rect"><a:avLst/></a:prstGeom><a:noFill/></p:spPr><p:style><a:fillRef idx="1"><a:schemeClr val="accent1"/></a:fillRef></p:style></p:sp>
<p:sp><p:nvSpPr><p:cNvPr id="3" name="Filled"/><p:cNvSpPr/><p:nvPr/></p:nvSpPr><p:spPr>{frame}<a:prstGeom prst="rect"><a:avLst/></a:prstGeom></p:spPr><p:style><a:fillRef idx="1"><a:schemeClr val="accent1"/></a:fillRef></p:style></p:sp>
</p:spTree></p:cSld>
<p:clrMap bg1="lt1" tx1="dk1" bg2="lt2" tx2="dk2" accent1="accent1" accent2="accent2" accent3="accent3" accent4="accent4" accent5="accent5" accent6="accent6" hlink="hlink" folHlink="folHlink"/>
</p:sldMaster>"##,
        frame = xfrm(10, 10, 100, 40),
    );
    let slide = r##"<p:sld xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main"><p:cSld><p:spTree/></p:cSld></p:sld>"##.to_string();
    let bytes = entries(vec![
        ("ppt/presentation.xml", presentation_xml(1, 1)),
        (
            "ppt/_rels/presentation.xml.rels",
            rels_xml(&[
                ("rId1", "slideMaster", "slideMasters/slideMaster1.xml"),
                ("rId2", "slide", "slides/slide1.xml"),
                ("rId3", "theme", "theme/theme1.xml"),
            ]),
        ),
        ("ppt/theme/theme1.xml", theme),
        ("ppt/slideMasters/slideMaster1.xml", master),
        (
            "ppt/slideMasters/_rels/slideMaster1.xml.rels",
            rels_xml(&[("rId1", "theme", "../theme/theme1.xml")]),
        ),
        ("ppt/slides/slide1.xml", slide.clone()),
        (
            "ppt/slides/_rels/slide1.xml.rels",
            rels_xml(&[("rId1", "slideLayout", "../slideLayouts/slideLayout1.xml")]),
        ),
    ]);
    let chain = MasterChain::load(&bytes).expect("load");
    let resolved = chain.resolve_slide("ppt/slides/slide1.xml", &slide);
    let hollow = resolved
        .inherited_elements
        .iter()
        .find(|element| element.name.as_deref() == Some("Hollow"))
        .expect("hollow artwork");
    let filled = resolved
        .inherited_elements
        .iter()
        .find(|element| element.name.as_deref() == Some("Filled"))
        .expect("filled artwork");
    assert_eq!(hollow.fill, None);
    assert_eq!(filled.fill.as_deref(), Some("#2563eb"));
}

#[test]
fn invalid_authored_colour_is_replaced_while_css_colours_survive() {
    let (broken, broken_approx) = resolve_text_color(Some("rgb(broken"), "#ffffff");
    assert!(broken_approx);
    assert_eq!(broken, "#0f172a");

    let mut style = ElementStyle {
        color: Some("not-a-colour".to_string()),
        ..ElementStyle::default()
    };
    let approximated = apply_inherited_text_style(&ResolvedTextStyle::default(), &mut style, "#0b1220");
    assert!(approximated);
    assert_eq!(style.color.as_deref(), Some("#f8fafc"));

    let mut css = ElementStyle {
        color: Some("hsl(200, 50%, 40%)".to_string()),
        ..ElementStyle::default()
    };
    let approximated = apply_inherited_text_style(&ResolvedTextStyle::default(), &mut css, "#0b1220");
    assert!(!approximated);
    assert_eq!(css.color.as_deref(), Some("hsl(200, 50%, 40%)"));

    let base = ResolvedTextStyle {
        color: Some("#123456".to_string()),
        ..ResolvedTextStyle::default()
    };
    let mut inherited = ElementStyle {
        color: Some("bogus".to_string()),
        ..ElementStyle::default()
    };
    apply_inherited_text_style(&base, &mut inherited, "#ffffff");
    assert_eq!(inherited.color.as_deref(), Some("#123456"));
}

#[test]
fn untouched_inherited_placeholders_keep_the_original_package() {
    let (bytes, _) = fixture_a();
    let imported = super::load_pptx(&bytes).expect("import fixture");
    let title = imported.slides[0]
        .elements
        .iter()
        .find(|element| element.element_type == "text")
        .expect("title element");
    assert_eq!(title.style.color.as_deref(), Some("#fafbfd"));
    assert_eq!(title.style.font_weight.as_deref(), Some("bold"));
    assert!((title.width - 900.0).abs() < 0.01);

    let parsed = crate::ooxml::load_pptx_preserving(&bytes).expect("preserve scan");
    let source = SourceTexts::of(&parsed);
    let model = model_slides(&imported);
    match preserve_pptx(&bytes, &source, &model).expect("preserve") {
        PreservedPptx::Unchanged(output, report) => {
            assert_eq!(output, bytes);
            assert!(report.warnings.is_empty(), "{:?}", report.warnings);
        }
        other => panic!("an untouched inherited deck must stay byte-identical: {other:?}"),
    }
}
