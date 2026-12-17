//! XML part builders for the synthetic mixed-template PPTX fixture (#4263).
//!
//! The package has two masters with distinct themes, background images, logos,
//! footer marks and placeholder geometry; 13 layout parts (including layouts
//! with the same display name on both masters and one unreferenced spare per
//! master); separate theme1/theme2 targets; and A/B/A slides that carry a
//! color-map override, a locally overridden text run and a slide suppressing
//! master graphics. Everything is generated in memory and never vendored.

const EMU: i64 = 12_700;

fn emu(value: i64) -> i64 {
    value * EMU
}

pub(super) fn xfrm(x: i64, y: i64, width: i64, height: i64) -> String {
    format!(
        "<a:xfrm><a:off x=\"{}\" y=\"{}\"/><a:ext cx=\"{}\" cy=\"{}\"/></a:xfrm>",
        emu(x),
        emu(y),
        emu(width),
        emu(height)
    )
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
<a:solidFill><a:schemeClr val="phClr"/></a:solidFill>
<a:solidFill><a:schemeClr val="phClr"/></a:solidFill>
<a:solidFill><a:schemeClr val="phClr"/></a:solidFill>
</a:bgFillStyleLst>
</a:fmtScheme>
</a:themeElements>
</a:theme>"##
    )
}

pub(super) fn theme_a() -> String {
    theme_xml(
        "Aurora",
        &[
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
        ],
        "Aptos Display",
        "Aptos",
    )
}

pub(super) fn theme_b() -> String {
    theme_xml(
        "Ember",
        &[
            ("dk1", "1C1917"),
            ("lt1", "FFF7ED"),
            ("dk2", "44403C"),
            ("lt2", "E7E5E4"),
            ("accent1", "DC2626"),
            ("accent2", "2563EB"),
            ("accent3", "16A34A"),
            ("accent4", "F59E0B"),
            ("accent5", "7C3AED"),
            ("accent6", "0891B2"),
            ("hlink", "DC2626"),
            ("folHlink", "7C3AED"),
        ],
        "Beta Display",
        "Beta",
    )
}

pub(super) fn rels_xml(items: &[(&str, &str, &str)]) -> String {
    let mut out = String::from(
        "<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">",
    );
    for (id, kind, target) in items {
        out.push_str(&format!(
            "<Relationship Id=\"{id}\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/{kind}\" Target=\"{target}\"/>"
        ));
    }
    out.push_str("</Relationships>");
    out
}

pub(super) fn master_xml(
    name: &str,
    mark: &str,
    logo_rid: &str,
    background_rid: &str,
    title_frame: String,
    body_frame: String,
) -> String {
    format!(
        r##"<p:sldMaster xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main">
<p:cSld name="{name}">
<p:bg><p:bgPr><a:blipFill><a:blip r:embed="{background_rid}"/><a:stretch><a:fillRect/></a:stretch></a:blipFill></p:bgPr></p:bg>
<p:spTree>
<p:nvGrpSpPr><p:cNvPr id="1" name=""/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr>
<p:grpSpPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="0" cy="0"/><a:chOff x="0" y="0"/><a:chExt cx="0" cy="0"/></a:xfrm></p:grpSpPr>
<p:pic>
  <p:nvPicPr><p:cNvPr id="2" name="{mark} Logo"/><p:cNvPicPr/><p:nvPr/></p:nvPicPr>
  <p:blipFill><a:blip r:embed="{logo_rid}"/><a:stretch><a:fillRect/></a:stretch></p:blipFill>
  <p:spPr>{logo}</p:spPr>
</p:pic>
<p:sp>
  <p:nvSpPr><p:cNvPr id="3" name="{mark} Footer"/><p:cNvSpPr/><p:nvPr/></p:nvSpPr>
  <p:spPr>{footer}<a:prstGeom prst="rect"><a:avLst/></a:prstGeom><a:solidFill><a:schemeClr val="accent1"/></a:solidFill></p:spPr>
  <p:txBody><a:bodyPr/><a:lstStyle/><a:p><a:r><a:rPr sz="1200"><a:solidFill><a:schemeClr val="accent1"/></a:solidFill><a:latin typeface="+mn-lt"/></a:rPr><a:t>{mark} footer</a:t></a:r></a:p></p:txBody>
</p:sp>
<p:sp>
  <p:nvSpPr><p:cNvPr id="4" name="{mark} Hidden" hidden="1"/><p:cNvSpPr/><p:nvPr/></p:nvSpPr>
  <p:spPr>{hidden}<a:prstGeom prst="rect"><a:avLst/></a:prstGeom><a:solidFill><a:srgbClr val="FF00FF"/></a:solidFill></p:spPr>
  <p:txBody><a:bodyPr/><a:p><a:r><a:t>SECRET</a:t></a:r></a:p></p:txBody>
</p:sp>
<p:sp>
  <p:nvSpPr><p:cNvPr id="5" name="Title Placeholder"/><p:cNvSpPr/><p:nvPr><p:ph type="title"/></p:nvPr></p:nvSpPr>
  <p:spPr>{title_frame}</p:spPr>
  <p:txBody><a:bodyPr/><a:lstStyle/><a:p/></p:txBody>
</p:sp>
<p:sp>
  <p:nvSpPr><p:cNvPr id="6" name="Body Placeholder"/><p:cNvSpPr/><p:nvPr><p:ph type="body" idx="1"/></p:nvPr></p:nvSpPr>
  <p:spPr>{body_frame}</p:spPr>
  <p:txBody><a:bodyPr anchor="ctr"/><a:lstStyle/><a:p/></p:txBody>
</p:sp>
</p:spTree>
</p:cSld>
<p:clrMap bg1="lt1" tx1="dk1" bg2="lt2" tx2="dk2" accent1="accent1" accent2="accent2" accent3="accent3" accent4="accent4" accent5="accent5" accent6="accent6" hlink="hlink" folHlink="folHlink"/>
<p:txStyles>
<p:titleStyle><a:lvl1pPr algn="l"><a:defRPr sz="3200" b="1"><a:solidFill><a:schemeClr val="tx1"/></a:solidFill><a:latin typeface="+mj-lt"/></a:defRPr></a:lvl1pPr></p:titleStyle>
<p:bodyStyle><a:lvl1pPr><a:defRPr sz="1500"><a:solidFill><a:schemeClr val="tx1"/></a:solidFill><a:latin typeface="+mn-lt"/></a:defRPr></a:lvl1pPr></p:bodyStyle>
<p:otherStyle><a:lvl1pPr><a:defRPr sz="1200"><a:solidFill><a:schemeClr val="tx1"/></a:solidFill><a:latin typeface="+mn-lt"/></a:defRPr></a:lvl1pPr></p:otherStyle>
</p:txStyles>
</p:sldMaster>"##,
        logo = xfrm(20, 20, 80, 40),
        footer = xfrm(60, 680, 600, 30),
        hidden = xfrm(0, 0, 100, 100),
    )
}

pub(super) fn layout_xml(name: &str, title_frame: String, mark: &str, size: u32, italic: bool) -> String {
    let italic_attr = if italic { " i=\"1\"" } else { "" };
    format!(
        r##"<p:sldLayout xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main" type="title" showMasterSp="1">
<p:cSld name="{name}">
<p:spTree>
<p:nvGrpSpPr><p:cNvPr id="1" name=""/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr>
<p:grpSpPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="0" cy="0"/><a:chOff x="0" y="0"/><a:chExt cx="0" cy="0"/></a:xfrm></p:grpSpPr>
<p:sp>
  <p:nvSpPr><p:cNvPr id="2" name="Layout Title"/><p:cNvSpPr/><p:nvPr><p:ph type="title"/></p:nvPr></p:nvSpPr>
  <p:spPr>{title_frame}</p:spPr>
  <p:txBody><a:bodyPr anchor="t"/><a:lstStyle>
    <a:lvl1pPr algn="l"><a:defRPr sz="{size}" b="1"{italic_attr}><a:solidFill><a:schemeClr val="tx1"/></a:solidFill><a:latin typeface="+mj-lt"/></a:defRPr></a:lvl1pPr>
  </a:lstStyle><a:p/></p:txBody>
</p:sp>
<p:sp>
  <p:nvSpPr><p:cNvPr id="3" name="{mark} Rule"/><p:cNvSpPr/><p:nvPr/></p:nvSpPr>
  <p:spPr>{rule}<a:prstGeom prst="rect"><a:avLst/></a:prstGeom><a:solidFill><a:schemeClr val="accent1"/></a:solidFill></p:spPr>
</p:sp>
</p:spTree>
</p:cSld>
<p:clrMapOvr><a:masterClrMapping/></p:clrMapOvr>
</p:sldLayout>"##,
        rule = xfrm(80, 160, 900, 4),
    )
}

pub(super) fn slide_xml(kind: &str) -> String {
    let (root_attrs, title, extra, override_map) = match kind {
        "a_override" => (
            "",
            "A slide one with color map override",
            "",
            true,
        ),
        "b_override" => (
            "",
            "B slide with local run override",
            r##"<p:sp>
  <p:nvSpPr><p:cNvPr id="3" name="Body 1"/><p:cNvSpPr/><p:nvPr><p:ph idx="1"/></p:nvPr></p:nvSpPr>
  <p:spPr/>
  <p:txBody><a:bodyPr anchor="ctr"/><a:lstStyle/><a:p><a:r><a:rPr lang="en-US" sz="1800" b="1"><a:solidFill><a:schemeClr val="accent1"/></a:solidFill><a:latin typeface="Courier New"/></a:rPr><a:t>Local override</a:t></a:r></a:p></p:txBody>
</p:sp>"##,
            false,
        ),
        "a_hidden_masters" => (
            " showMasterSp=\"0\"",
            "A slide three hides master graphics",
            "",
            false,
        ),
        _ => (
            "",
            "Derived title",
            "",
            true,
        ),
    };
    let map = if override_map {
        r##"<p:clrMapOvr><a:overrideClrMapping bg1="lt1" tx1="accent1" bg2="lt2" tx2="dk2" accent1="accent1" accent2="accent2" accent3="accent3" accent4="accent4" accent5="accent5" accent6="accent6" hlink="hlink" folHlink="folHlink"/></p:clrMapOvr>"##
    } else {
        ""
    };
    format!(
        r##"<p:sld xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main"{root_attrs}>
<p:cSld><p:spTree>
<p:nvGrpSpPr><p:cNvPr id="1" name=""/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr>
<p:grpSpPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="0" cy="0"/><a:chOff x="0" y="0"/><a:chExt cx="0" cy="0"/></a:xfrm></p:grpSpPr>
<p:sp>
  <p:nvSpPr><p:cNvPr id="2" name="Title 1"/><p:cNvSpPr><a:spLocks noGrp="1"/></p:cNvSpPr><p:nvPr><p:ph type="title"/></p:nvPr></p:nvSpPr>
  <p:spPr/><p:txBody><a:bodyPr/><a:lstStyle/><a:p><a:r><a:t>{title}</a:t></a:r></a:p></p:txBody>
</p:sp>{extra}
</p:spTree></p:cSld>{map}
</p:sld>"##
    )
}

pub(super) fn content_types(slide_count: usize) -> String {
    let mut overrides = String::from(
        "<Override PartName=\"/ppt/presentation.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.presentationml.presentation.main+xml\"/>",
    );
    for master in 1..=2 {
        overrides.push_str(&format!(
            "<Override PartName=\"/ppt/slideMasters/slideMaster{master}.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.presentationml.slideMaster+xml\"/>"
        ));
        overrides.push_str(&format!(
            "<Override PartName=\"/ppt/theme/theme{master}.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.theme+xml\"/>"
        ));
    }
    for layout in 1..=13 {
        overrides.push_str(&format!(
            "<Override PartName=\"/ppt/slideLayouts/slideLayout{layout}.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.presentationml.slideLayout+xml\"/>"
        ));
    }
    for slide in 1..=slide_count {
        overrides.push_str(&format!(
            "<Override PartName=\"/ppt/slides/slide{slide}.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.presentationml.slide+xml\"/>"
        ));
    }
    format!(
        "<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\">\
         <Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/>\
         <Default Extension=\"xml\" ContentType=\"application/xml\"/>\
         <Default Extension=\"png\" ContentType=\"image/png\"/>{overrides}</Types>"
    )
}
