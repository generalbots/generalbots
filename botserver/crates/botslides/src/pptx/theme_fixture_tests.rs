//! Regressions for ordinary Office style noise and an opt-in external fixture.
use super::{assert_preserved, edit, fixture_entries, replace};
use crate::pptx::{test_support::package, MasterChain};
use botslides_core::theme::resolve_theme_accent;
use std::io::{Cursor, Read};

#[test]
fn unrelated_slots_transforms_objects_and_style_refs_survive_accent_edit() -> Result<(), String> {
    let mut entries = fixture_entries();
    // Unrelated sysClr and transformed slots are legal and untouched, even
    // when this implementation cannot edit those representations themselves.
    replace(&mut entries, "ppt/theme/theme1.xml", "</a:clrScheme>", "<a:dk1><a:sysClr val='windowText' lastClr='000000'/></a:dk1><a:accent2><a:srgbClr val='112233'><a:gamma/></a:srgbClr></a:accent2></a:clrScheme>")?;
    replace(&mut entries, "ppt/slides/slide1.xml", "</p:spTree>", "<p:sp><p:spPr><a:solidFill><a:schemeClr val='accent2'><a:lumMod val='50000'/></a:schemeClr></a:solidFill></p:spPr></p:sp><p:sp><p:spPr><a:solidFill><a:srgbClr val='112233'/></a:solidFill></p:spPr></p:sp></p:spTree>")?;
    // Normal python-pptx shape style is not an override of its explicit fill.
    replace(&mut entries, "ppt/slides/slide2.xml", "</p:spPr>", "</p:spPr><p:style><a:lnRef idx='1'><a:schemeClr val='accent1'><a:shade val='50000'/></a:schemeClr></a:lnRef><a:fillRef idx='3'><a:schemeClr val='accent1'/></a:fillRef><a:effectRef idx='2'><a:schemeClr val='phClr'/></a:effectRef><a:fontRef idx='minor'><a:schemeClr val='lt1'/></a:fontRef></p:style>")?;
    let bytes = package(&entries);
    let graph = MasterChain::theme_snapshot_from_package(&bytes, 10)?;
    let preview = resolve_theme_accent(&graph, &edit(10)).map_err(|e| format!("{e:?}"))?;
    assert_eq!(preview.affected_slide_ids, ["ppt/slides/slide1.xml"]);
    assert_eq!(preview.values["ppt/slides/slide2.xml"].owner, "slide");
    assert_eq!(preview.values["ppt/slides/slide2.xml"].color, "#CC0000");
    let patched = MasterChain::prepare_theme_package(&bytes, 10, &[edit(10)])?;
    assert_preserved(&patched, &entries, &["ppt/theme/theme1.xml"])?;
    let mut archive = zip::ZipArchive::new(Cursor::new(patched)).map_err(|e| e.to_string())?;
    let mut theme = String::new();
    archive
        .by_name("ppt/theme/theme1.xml")
        .map_err(|e| e.to_string())?
        .read_to_string(&mut theme)
        .map_err(|e| e.to_string())?;
    assert_eq!(
        theme,
        entries
            .iter()
            .find(|(name, _)| name == "ppt/theme/theme1.xml")
            .ok_or("missing theme")?
            .1
            .replace("336699", "228855")
    );
    Ok(())
}

#[test]
fn unrelated_mixed_direct_fills_are_explicitly_unused_not_flattened() -> Result<(), String> {
    let mut entries = fixture_entries();
    replace(&mut entries, "ppt/slides/slide2.xml", "</p:spTree>", "<p:sp><p:spPr><a:solidFill><a:srgbClr val='00FF00'/></a:solidFill></p:spPr></p:sp></p:spTree>")?;
    let bytes = package(&entries);
    let graph = MasterChain::theme_snapshot_from_package(&bytes, 10)?;
    let preview = resolve_theme_accent(&graph, &edit(10)).map_err(|e| format!("{e:?}"))?;
    assert_eq!(preview.values["ppt/slides/slide2.xml"].owner, "unused");
    assert_eq!(preview.values["ppt/slides/slide2.xml"].color, "");
    assert_eq!(preview.affected_slide_ids, ["ppt/slides/slide1.xml"]);
    let patched = MasterChain::prepare_theme_package(&bytes, 10, &[edit(10)])?;
    assert_preserved(&patched, &entries, &["ppt/theme/theme1.xml"])
}

#[test]
#[ignore = "Set GB_SLIDES_THEME_UAT_FIXTURE and run this test explicitly with --ignored"]
fn external_python_pptx_fixture_round_trip() -> Result<(), String> {
    fn imported_fills(bytes: &[u8]) -> Result<Vec<String>, String> {
        let model = crate::pptx::load_pptx(bytes)?;
        model
            .slides
            .iter()
            .enumerate()
            .map(|(index, slide)| {
                let label = format!("GB-COLLAB-SLIDES-001 — {}", index + 1);
                let fill = slide
                    .elements
                    .iter()
                    .find(|element| element.content.text.as_deref() == Some(label.as_str()))
                    .and_then(|element| element.style.fill.as_ref())
                    .ok_or_else(|| format!("missing imported fill on {}", slide.id))?;
                let canvas = crate::ui_fragments::sidebars::render_slide_scene(slide);
                assert!(
                    canvas.contains(&format!("background:{};", fill.to_ascii_lowercase())),
                    "missing fill in rendered canvas for {}",
                    slide.id
                );
                Ok(fill.to_ascii_uppercase())
            })
            .collect()
    }
    let fixture = std::env::var_os("GB_SLIDES_THEME_UAT_FIXTURE")
        .ok_or("GB_SLIDES_THEME_UAT_FIXTURE is required")?;
    let bytes = std::fs::read(fixture).map_err(|e| e.to_string())?;
    assert_eq!(
        imported_fills(&bytes)?,
        ["#336699", "#CC0000", "#AA5500"],
        "real UAT fixture imported colors before edit"
    );
    let graph = MasterChain::theme_snapshot_from_package(&bytes, 10)?;
    assert_eq!(graph.slides.len(), 3);
    let change = edit(10);
    let preview = resolve_theme_accent(&graph, &change).map_err(|e| format!("{e:?}"))?;
    assert_eq!(preview.affected_slide_ids, ["ppt/slides/slide1.xml"]);
    assert_eq!(preview.values["ppt/slides/slide2.xml"].color, "#CC0000");
    let patched = MasterChain::prepare_theme_package(&bytes, 10, &[change])?;
    assert_eq!(
        imported_fills(&patched)?,
        ["#228855", "#CC0000", "#AA5500"],
        "actual imported canvas fill colors after theme edit"
    );
    let mut original = zip::ZipArchive::new(Cursor::new(&bytes)).map_err(|e| e.to_string())?;
    let mut updated = zip::ZipArchive::new(Cursor::new(&patched)).map_err(|e| e.to_string())?;
    assert_eq!(original.len(), updated.len());
    for i in 0..original.len() {
        let mut part = original.by_index(i).map_err(|e| e.to_string())?;
        let name = part.name().map_err(|e| e.to_string())?.to_string();
        let mut before = Vec::new();
        part.read_to_end(&mut before).map_err(|e| e.to_string())?;
        let mut after = Vec::new();
        updated
            .by_name(&name)
            .map_err(|e| e.to_string())?
            .read_to_end(&mut after)
            .map_err(|e| e.to_string())?;
        if name == "ppt/theme/theme1.xml" {
            assert_eq!(
                after,
                String::from_utf8(before)
                    .map_err(|e| e.to_string())?
                    .replace("336699", "228855")
                    .into_bytes()
            );
        } else {
            assert_eq!(after, before, "unaltered UAT part {name}");
        }
    }
    let mut clear = edit(11);
    clear.clear_slide_override = Some("ppt/slides/slide2.xml".to_string());
    let cleared = MasterChain::prepare_theme_package(&patched, 11, &[clear])?;
    assert_eq!(
        imported_fills(&cleared)?,
        ["#228855", "#228855", "#AA5500"],
        "actual imported canvas fill colors after clearing override"
    );
    let reopened = MasterChain::theme_snapshot_from_package(&cleared, 12)?;
    assert!(reopened.slides["ppt/slides/slide2.xml"]
        .overrides
        .is_empty());
    Ok(())
}
