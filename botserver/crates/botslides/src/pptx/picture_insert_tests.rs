use super::*;
use crate::ooxml::package::read_part_bytes;
use crate::pptx::{export::picture_png, test_support};
use crate::types::{ElementContent, ElementStyle};

fn fixture() -> Result<(Vec<u8>, Presentation, Vec<u8>), String> {
    let png = picture_png::tests::fixture()?;
    let pic = "<p:pic><p:nvPicPr><p:cNvPr id=\"7\" name=\"Original\"/></p:nvPicPr><p:blipFill><a:blip r:embed=\"rId2\"/><a:srcRect l=\"10000\"/></p:blipFill><p:spPr><a:xfrm><a:off x=\"127000\" y=\"127000\"/><a:ext cx=\"2540000\" cy=\"1270000\"/></a:xfrm></p:spPr></p:pic>";
    let original =
        test_support::full_deck_with_notes_master(&[pic, ""], &[None, Some("Private notes")]);
    let mut edits = PackageEdits::new();
    edits.add("ppt/media/image1.png", png.clone());
    edits.add("ppt/media/image3.png", png.clone());
    edits.add("ppt/slides/_rels/slide1.xml.rels", br#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/image" Target="../media/image1.png"/></Relationships>"#.to_vec());
    let original = rewrite_package_editing(&original, &edits)?;
    let mut deck = crate::pptx::load_pptx(&original)?;
    deck.slides[1].elements.push(SlideElement {
        id: "transparent-insertion".into(),
        element_type: "image".into(),
        x: 100.0,
        y: 100.0,
        width: 200.0,
        height: 100.0,
        rotation: 0.0,
        content: ElementContent {
            src: Some(format!("data:image/png;base64,{}", STANDARD.encode(&png))),
            ..Default::default()
        },
        style: ElementStyle::default(),
        animations: Vec::new(),
        z_index: 0,
        locked: false,
    });
    // Serialize to avoid coupling to the shared type edit landing concurrently.
    let mut value = serde_json::to_value(&deck).map_err(|e| e.to_string())?;
    value["slides"][1]["elements"][0]["content"]["alt"] = "Transparent <PNG> & logo".into();
    deck = serde_json::from_value(value).map_err(|e| e.to_string())?;
    Ok((original, deck, png))
}

#[test]
fn sparse_names_insert_once_and_preserve_untouched_parts() -> Result<(), String> {
    let (original, deck, png) = fixture()?;
    let types = read(&original, "[Content_Types].xml")?;
    let types = append(
        &types,
        "Types",
        r#"<Default Extension="png" ContentType="image/png"/>"#,
    )?;
    let mut types_edit = PackageEdits::new();
    types_edit.put("[Content_Types].xml", types.into_bytes());
    let original = rewrite_package_editing(&original, &types_edit)?;
    let staged = stage_picture_insertions(&original, &deck)?;
    assert_eq!(read_part_bytes(&staged, "ppt/media/image2.png")?, Some(png));
    for name in part_names(&original)? {
        if name != "ppt/slides/slide2.xml" && name != "ppt/slides/_rels/slide2.xml.rels" {
            assert_eq!(
                read_part_bytes(&original, &name)?,
                read_part_bytes(&staged, &name)?,
                "{name}"
            );
        }
    }
    let xml = read(&staged, "ppt/slides/slide2.xml")?;
    assert_eq!(xml.matches("<p:pic ").count(), 1);
    assert!(xml.contains("descr=\"Transparent &lt;PNG&gt; &amp; logo\""));
    let rels = read(&staged, "ppt/slides/_rels/slide2.xml.rels")?;
    assert_eq!(rels.matches("../media/image2.png").count(), 1);
    let reopened = crate::pptx::load_pptx(&staged)?;
    let inserted = reopened.slides[1]
        .elements
        .iter()
        .find(|e| e.element_type == "image")
        .ok_or("picture missing after reopen")?;
    assert_eq!(inserted.id, "transparent-insertion");
    assert_eq!(
        inserted.content.alt.as_deref(),
        Some("Transparent <PNG> & logo")
    );
    assert_eq!(
        reopened.slides[1]
            .elements
            .iter()
            .filter(|e| e.element_type == "image")
            .count(),
        1
    );
    assert_eq!(stage_picture_insertions(&staged, &reopened)?, staged);
    let saved = crate::pptx::export_pptx_with_original(&deck, Some(&original))?;
    assert!(!saved.refused);
    assert!(saved.in_place);
    assert_eq!(
        read_part_bytes(&saved.bytes, "ppt/media/image2.png")?,
        read_part_bytes(&staged, "ppt/media/image2.png")?
    );
    let source = SourceTexts::of(&crate::ooxml::load_pptx_preserving(&staged)?);
    assert!(!matches!(
        crate::pptx::preserve_pptx(&staged, &source, &model_slides(&deck))?,
        crate::pptx::PreservedPptx::Refused(_)
    ));
    Ok(())
}

#[test]
fn invalid_content_remote_sources_and_extra_inserts_refuse() -> Result<(), String> {
    let (original, mut deck, _) = fixture()?;
    deck.slides[1].elements[0].content.src = Some("https://example.invalid/a.png".into());
    assert_eq!(stage_picture_insertions(&original, &deck)?, original);
    let legacy = crate::pptx::export_pptx_with_original(&deck, Some(&original))?;
    assert!(legacy.refused);
    assert_eq!(legacy.reason, Some("patch_refused"));
    deck.slides[1].elements[0].content.src = Some("data:image/png;base64,YmFk".into());
    assert_eq!(
        stage_picture_insertions(&original, &deck),
        Err("picture_invalid_png".into())
    );
    let extra = deck.slides[1].elements[0].clone();
    deck.slides[1].elements.push(extra);
    assert_eq!(
        stage_picture_insertions(&original, &deck),
        Err("picture_insert_budget".into())
    );
    Ok(())
}

#[test]
fn no_png_addition_does_not_intercept_alignment_or_source_diagnostics() -> Result<(), String> {
    let (original, mut deck, _) = fixture()?;
    deck.slides[1].elements.clear();
    // Duplicate identities would be ambiguous to the insertion planner. It
    // must not run for a text/notes-only edit, including ordinary reordering.
    deck.slides[1].id = deck.slides[0].id.clone();
    deck.slides[1].notes = Some("Edited notes".into());
    assert_eq!(stage_picture_insertions(&original, &deck)?, original);
    let corrupt = b"not a source package";
    assert_eq!(stage_picture_insertions(corrupt, &deck)?, corrupt);
    let exported = crate::pptx::export_pptx_with_original(&deck, Some(corrupt))?;
    assert_eq!(exported.reason, Some("source_unreadable"));
    assert!(exported.refused);
    Ok(())
}
