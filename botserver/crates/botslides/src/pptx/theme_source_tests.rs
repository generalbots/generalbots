use super::fixture_entries;
use crate::pptx::{test_support::package, MasterChain};
use botslides_core::theme::{resolve_theme_accent, ThemeAccentEdit};
use std::io::{Cursor, Read};

#[path = "theme_fixture_tests.rs"]
mod fixture_regressions;

fn edit(revision: u64) -> ThemeAccentEdit {
    ThemeAccentEdit {
        revision,
        theme_id: "ppt/theme/theme1.xml".to_string(),
        token: "accent1".to_string(),
        color: "228855".to_string(),
        clear_slide_override: None,
    }
}
fn replace(
    entries: &mut [(String, String)],
    part: &str,
    from: &str,
    to: &str,
) -> Result<(), String> {
    let (_, xml) = entries
        .iter_mut()
        .find(|(name, _)| name == part)
        .ok_or("fixture part absent")?;
    if !xml.contains(from) {
        return Err("fixture replacement absent".to_string());
    }
    *xml = xml.replace(from, to);
    Ok(())
}
fn assert_preserved(
    bytes: &[u8],
    entries: &[(String, String)],
    allowed: &[&str],
) -> Result<(), String> {
    let mut archive = zip::ZipArchive::new(Cursor::new(bytes)).map_err(|e| e.to_string())?;
    assert_eq!(
        archive.len(),
        entries.len(),
        "no duplicate artwork or package entries"
    );
    for (name, expected) in entries {
        if allowed.contains(&name.as_str()) {
            continue;
        }
        let mut actual = String::new();
        archive
            .by_name(name)
            .map_err(|e| e.to_string())?
            .read_to_string(&mut actual)
            .map_err(|e| e.to_string())?;
        assert_eq!(&actual, expected, "unrelated part {name}");
    }
    Ok(())
}

#[test]
fn layout_override_remains_effective_and_package_is_preserved() -> Result<(), String> {
    let mut entries = fixture_entries();
    // Placeholder geometry belongs to the layout; the slide has no fill of
    // its own and therefore inherits the layout's explicit RGB value.
    replace(&mut entries, "ppt/slideLayouts/slideLayout1.xml", "<p:spTree/>", "<p:spTree><p:sp><p:nvSpPr><p:nvPr><p:ph type='body' idx='1'/></p:nvPr></p:nvSpPr><p:spPr><a:solidFill><a:srgbClr val='778899'/></a:solidFill></p:spPr></p:sp></p:spTree>")?;
    replace(
        &mut entries,
        "ppt/slides/slide1.xml",
        "<a:solidFill><a:schemeClr val='accent1'/></a:solidFill>",
        "",
    )?;
    replace(
        &mut entries,
        "ppt/slides/slide1.xml",
        "<p:sp><p:spPr>",
        "<p:sp><p:nvSpPr><p:nvPr><p:ph type='body' idx='1'/></p:nvPr></p:nvSpPr><p:spPr>",
    )?;
    let bytes = package(&entries);
    let snapshot = MasterChain::theme_snapshot_from_package(&bytes, 10)?;
    let preview = resolve_theme_accent(&snapshot, &edit(10)).map_err(|e| format!("{e:?}"))?;
    assert!(preview.affected_slide_ids.is_empty());
    assert_eq!(preview.values["ppt/slides/slide1.xml"].color, "#778899");
    assert_eq!(preview.values["ppt/slides/slide1.xml"].owner, "layout");
    assert_eq!(preview.values["ppt/slides/slide2.xml"].color, "#CC0000");
    let patched = MasterChain::prepare_theme_package(&bytes, 10, &[edit(10)])?;
    assert_preserved(&patched, &entries, &["ppt/theme/theme1.xml"])?;
    for package in [&bytes, &patched] {
        let model = crate::pptx::load_pptx(package)?;
        let slide = &model.slides[0];
        assert_eq!(slide.elements[0].style.fill.as_deref(), Some("#778899"));
        assert!(crate::ui_fragments::sidebars::render_slide_scene(slide)
            .contains("background:#778899;"));
    }
    let reopened = MasterChain::theme_snapshot_from_package(&patched, 11)?;
    assert_eq!(
        reopened.layouts["ppt/slideLayouts/slideLayout1.xml"].overrides["accent1"],
        "#778899"
    );
    Ok(())
}

#[test]
fn shared_theme_discloses_both_masters_but_not_unrelated_theme() -> Result<(), String> {
    let mut entries = fixture_entries();
    entries.push((
        "ppt/slideMasters/slideMasterShared.xml".to_string(),
        "<p:sldMaster><p:cSld><p:spTree/></p:cSld></p:sldMaster>".to_string(),
    ));
    entries.push(("ppt/slideMasters/_rels/slideMasterShared.xml.rels".to_string(), "<Relationships><Relationship Id='theme' Type='http://schemas.openxmlformats.org/officeDocument/2006/relationships/theme' Target='../theme/theme1.xml'/></Relationships>".to_string()));
    let layout_xml = entries
        .iter()
        .find(|(name, _)| name == "ppt/slideLayouts/slideLayout1.xml")
        .ok_or("missing layout fixture")?
        .1
        .clone();
    entries.push((
        "ppt/slideLayouts/slideLayoutShared.xml".to_string(),
        layout_xml,
    ));
    entries.push(("ppt/slideLayouts/_rels/slideLayoutShared.xml.rels".to_string(), "<Relationships xmlns='http://schemas.openxmlformats.org/package/2006/relationships'><Relationship Id='master' Type='http://schemas.openxmlformats.org/officeDocument/2006/relationships/slideMaster' Target='../slideMasters/slideMasterShared.xml'/></Relationships>".to_string()));
    replace(
        &mut entries,
        "ppt/slides/_rels/slide2.xml.rels",
        "slideLayout1.xml",
        "slideLayoutShared.xml",
    )?;
    replace(
        &mut entries,
        "ppt/presentation.xml",
        "</p:sldMasterIdLst>",
        "<p:sldMasterId id='2147483650' r:id='shared'/></p:sldMasterIdLst>",
    )?;
    replace(&mut entries, "ppt/_rels/presentation.xml.rels", "</Relationships>", "<Relationship Id='shared' Type='http://schemas.openxmlformats.org/officeDocument/2006/relationships/slideMaster' Target='slideMasters/slideMasterShared.xml'/></Relationships>")?;
    replace(&mut entries, "[Content_Types].xml", "</Types>", "<Override PartName='/ppt/slideMasters/slideMasterShared.xml' ContentType='application/vnd.openxmlformats-officedocument.presentationml.slideMaster+xml'/><Override PartName='/ppt/slideLayouts/slideLayoutShared.xml' ContentType='application/vnd.openxmlformats-officedocument.presentationml.slideLayout+xml'/></Types>")?;
    let bytes = package(&entries);
    let snapshot = MasterChain::theme_snapshot_from_package(&bytes, 10)?;
    let preview = resolve_theme_accent(&snapshot, &edit(10)).map_err(|e| format!("{e:?}"))?;
    assert_eq!(
        preview.shared_master_ids,
        [
            "ppt/slideMasters/slideMaster1.xml",
            "ppt/slideMasters/slideMasterShared.xml"
        ]
    );
    assert_eq!(preview.affected_slide_ids, ["ppt/slides/slide1.xml"]);
    let patched = MasterChain::prepare_theme_package(&bytes, 10, &[edit(10)])?;
    assert_preserved(&patched, &entries, &["ppt/theme/theme1.xml"])
}

#[test]
fn mixed_objects_and_transforms_refuse_before_package_output() -> Result<(), String> {
    for (part, from, to, diagnostic) in [
        ("ppt/slides/slide1.xml", "<a:solidFill><a:schemeClr val='accent1'/></a:solidFill>", "<a:gradFill><a:gsLst><a:gs pos='0'><a:schemeClr val='accent1'/></a:gs><a:gs pos='100000'><a:srgbClr val='FF0000'/></a:gs></a:gsLst></a:gradFill>", "unsupported_mixed_object_overrides"),
        ("ppt/slides/slide1.xml", "<a:schemeClr val='accent1'/>", "<a:schemeClr val='accent1'><a:lumMod val='50000'/></a:schemeClr>", "unsupported_theme_transform"),
        ("ppt/theme/theme1.xml", "<a:srgbClr val='336699'/>", "<a:srgbClr val='336699'><a:gamma/></a:srgbClr>", "unsupported_theme_transform"),
    ] {
        let mut entries = fixture_entries();
        replace(&mut entries, part, from, to)?;
        let bytes = package(&entries);
        let original = bytes.clone();
        assert_eq!(MasterChain::prepare_theme_package(&bytes, 10, &[edit(10)]), Err(diagnostic.to_string()), "{part}: {to}");
        assert_eq!(bytes, original, "refusal retains the full original input");
        assert_preserved(&bytes, &entries, &[])?;
    }
    Ok(())
}

#[test]
fn stale_revision_and_missing_link_refuse_without_output() -> Result<(), String> {
    let entries = fixture_entries();
    let bytes = package(&entries);
    assert_eq!(
        MasterChain::prepare_theme_package(&bytes, 11, &[edit(10)]),
        Err("stale_revision".to_string())
    );
    assert_preserved(&bytes, &entries, &[])?;
    let mut broken = entries;
    replace(
        &mut broken,
        "ppt/slideMasters/_rels/slideMaster1.xml.rels",
        "theme1.xml",
        "missing.xml",
    )?;
    assert_eq!(
        MasterChain::prepare_theme_package(&package(&broken), 10, &[edit(10)]),
        Err("unresolved_theme_link".to_string())
    );
    Ok(())
}

#[test]
fn unused_scheme_slots_do_not_invalidate_the_slide() -> Result<(), String> {
    let mut entries = fixture_entries();
    replace(
        &mut entries,
        "ppt/theme/theme1.xml",
        "</a:clrScheme>",
        "<a:accent2><a:srgbClr val='112233'/></a:accent2></a:clrScheme>",
    )?;
    replace(
        &mut entries,
        "ppt/theme/theme2.xml",
        "</a:clrScheme>",
        "<a:accent2><a:srgbClr val='445566'/></a:accent2></a:clrScheme>",
    )?;
    let mut change = edit(10);
    change.token = "accent2".to_string();
    let bytes = package(&entries);
    let graph = MasterChain::theme_snapshot_from_package(&bytes, 10)?;
    let preview = resolve_theme_accent(&graph, &change).map_err(|e| format!("{e:?}"))?;
    assert!(preview.affected_slide_ids.is_empty());
    Ok(())
}

#[test]
fn master_logo_is_artwork_not_a_shape_override() -> Result<(), String> {
    let mut entries = fixture_entries();
    replace(&mut entries, "ppt/slideMasters/slideMaster1.xml", "<p:spTree/>", "<p:spTree><p:sp><p:nvSpPr><p:cNvPr id='99' name='Company logo'/></p:nvSpPr><p:spPr><a:solidFill><a:srgbClr val='112233'/></a:solidFill></p:spPr></p:sp></p:spTree>")?;
    let bytes = package(&entries);
    let graph = MasterChain::theme_snapshot_from_package(&bytes, 10)?;
    let preview = resolve_theme_accent(&graph, &edit(10)).map_err(|e| format!("{e:?}"))?;
    assert_eq!(preview.affected_slide_ids, ["ppt/slides/slide1.xml"]);
    let patched = MasterChain::prepare_theme_package(&bytes, 10, &[edit(10)])?;
    assert_preserved(&patched, &entries, &["ppt/theme/theme1.xml"])
}
