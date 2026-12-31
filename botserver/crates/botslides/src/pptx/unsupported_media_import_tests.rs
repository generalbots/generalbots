//! #4186 — unsupported PPTX media (video/audio/embedded object) must import
//! as an honest read-only placeholder with metadata/poster, emit a
//! compatibility warning, and never let raw MP4 bytes masquerade as an image.

use super::model::model_slides;
use super::preserve::{preserve_pptx, PreservedPptx};
use super::test_support::{full_deck, part, source_of, text_box};
use super::{export_pptx_with_original, load_pptx};
use crate::ooxml::package::read_part_bytes;
use crate::types::{ImageCrop, Presentation, PptxPatchWarning};
use base64::{engine::general_purpose::STANDARD, Engine as _};
use std::io::{Cursor, Write};

const MP4_BYTES: &[u8] = b"\x00\x00\x00\x18ftypmp42\x00\x00\x00\x00mp42isom";
const PIXEL_PNG_B64: &str =
    "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNk+A8AAQUBAScY42YAAAAASUVORK5CYII=";

fn png_bytes() -> Vec<u8> {
    STANDARD.decode(PIXEL_PNG_B64).expect("png fixture")
}

fn zip_package(entries: &[(&str, Vec<u8>)]) -> Vec<u8> {
    let mut writer = zip::ZipWriter::new(Cursor::new(Vec::new()));
    for (name, body) in entries {
        let options = zip::write::FileOptions::<()>::default()
            .compression_method(zip::CompressionMethod::Deflated);
        writer.start_file(*name, options).expect("test entry");
        writer.write_all(body).expect("test body");
    }
    writer.finish().expect("test zip").into_inner()
}

fn media_package(body: &str, slide_rels: &str, media: &[(&str, Vec<u8>)]) -> Vec<u8> {
    let slide = format!(
        "<p:sld xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" \
         xmlns:p=\"http://schemas.openxmlformats.org/presentationml/2006/main\" \
         xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\" \
         xmlns:p14=\"http://schemas.microsoft.com/office/powerpoint/2010/main\">\
         <p:cSld><p:spTree>{body}</p:spTree></p:cSld></p:sld>"
    );
    let presentation = "<p:presentation xmlns:p=\"http://schemas.openxmlformats.org/presentationml/2006/main\" \
        xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\">\
        <p:sldIdLst><p:sldId id=\"256\" r:id=\"rId1\"/></p:sldIdLst></p:presentation>";
    let pres_rels = "<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\
        <Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/slide\" Target=\"slides/slide1.xml\"/>\
        </Relationships>";
    let content_types = "<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\">\
        <Override PartName=\"/ppt/presentation.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.presentationml.presentation.main+xml\"/>\
        <Override PartName=\"/ppt/slides/slide1.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.presentationml.slide+xml\"/>\
        </Types>";
    let mut entries: Vec<(&str, Vec<u8>)> = vec![
        ("[Content_Types].xml", content_types.as_bytes().to_vec()),
        ("ppt/presentation.xml", presentation.as_bytes().to_vec()),
        (
            "ppt/_rels/presentation.xml.rels",
            pres_rels.as_bytes().to_vec(),
        ),
        ("ppt/slides/slide1.xml", slide.into_bytes()),
        (
            "ppt/slides/_rels/slide1.xml.rels",
            slide_rels.as_bytes().to_vec(),
        ),
    ];
    for (name, bytes) in media {
        entries.push((*name, bytes.clone()));
    }
    zip_package(&entries)
}

fn video_pic_xml() -> String {
    "<p:pic><p:nvPicPr><p:cNvPr id=\"3\" name=\"clip.mp4\">\
     <a:hlinkClick r:id=\"\" action=\"ppaction://media\"/></p:cNvPr>\
     <p:cNvPicPr/><p:nvPr><a:videoFile r:link=\"rId3\"/>\
     <p:extLst><p:ext uri=\"{DAA4B4D4-6D71-4841-9C94-3DE7FCFB9230}\">\
     <p14:media r:embed=\"rId2\"/></p:ext></p:extLst></p:nvPr></p:nvPicPr>\
     <p:blipFill><a:blip r:embed=\"rId4\"/><a:stretch><a:fillRect/></a:stretch></p:blipFill>\
     <p:spPr><a:xfrm><a:off x=\"914400\" y=\"1828800\"/>\
     <a:ext cx=\"3657600\" cy=\"2057400\"/></a:xfrm>\
     <a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom></p:spPr></p:pic>"
        .to_string()
}

fn video_package() -> Vec<u8> {
    let rels = "<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\
        <Relationship Id=\"rId2\" Type=\"http://schemas.microsoft.com/office/2007/relationships/media\" Target=\"../media/media1.mp4\"/>\
        <Relationship Id=\"rId3\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/video\" Target=\"../media/media1.mp4\"/>\
        <Relationship Id=\"rId4\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/image\" Target=\"../media/image1.png\"/>\
        </Relationships>";
    media_package(
        &video_pic_xml(),
        rels,
        &[
            ("ppt/media/media1.mp4", MP4_BYTES.to_vec()),
            ("ppt/media/image1.png", png_bytes()),
        ],
    )
}

#[test]
fn unsupported_video_imports_as_honest_media_placeholder_with_warning() {
    let package = video_package();
    let imported = load_pptx(&package).expect("media package must parse");
    let elements = &imported.slides[0].elements;
    let media = elements
        .iter()
        .find(|element| element.element_type == "media")
        .expect("video picture must become a media placeholder");
    assert!(media.locked, "unsupported media is read-only");
    assert_eq!(media.content.shape_type.as_deref(), Some("video"));
    assert_eq!(media.content.alt.as_deref(), Some("media1.mp4"));
    assert_eq!(
        media.content.text.as_deref(),
        Some("Video (preserved, read-only)")
    );
    for element in elements {
        if let Some(src) = element.content.src.as_deref() {
            assert!(
                !src.contains("ftyp") && !src.contains("AAAAGGZ0eXBtcDQy"),
                "mp4 bytes leaked into an element source: {src}"
            );
        }
        assert!(
            !(element.element_type == "image"
                && element
                    .content
                    .src
                    .as_deref()
                    .is_some_and(|src| src.starts_with("data:image/png;base64,AAAAGGZ0eXBtcDQy"))),
            "raw mp4 bytes must not be labelled image/png"
        );
    }
    let poster = media
        .content
        .src
        .as_deref()
        .expect("real poster image is kept");
    assert!(poster.starts_with("data:image/png;base64,"));
    let decoded = STANDARD
        .decode(poster.trim_start_matches("data:image/png;base64,"))
        .expect("poster base64");
    assert_eq!(decoded, png_bytes());
    assert!(
        !decoded.windows(4).any(|window| window == b"ftyp"),
        "poster must be the package image, not the media bytes"
    );
    let warnings = crate::import_notice::compatibility_warnings(&imported);
    assert_eq!(warnings.len(), 1);
    assert_eq!(warnings[0].code, "unsupported_media_preserved");
    assert_eq!(warnings[0].kind, "video");
    assert_eq!(warnings[0].slide, 0);
}

#[test]
fn no_edit_export_preserves_unsupported_media_package_and_warns() {
    let package = video_package();
    let imported = load_pptx(&package).expect("media package must parse");
    let exported = export_pptx_with_original(&imported, Some(&package))
        .expect("preserved export must succeed");
    assert_eq!(exported.fidelity, "preserved");
    assert!(!exported.refused, "a no-edit export is not a refusal");
    assert!(exported.in_place);
    assert_eq!(
        exported.bytes, package,
        "no-edit export must preserve the original package byte for byte"
    );
    assert_eq!(
        read_part_bytes(&exported.bytes, "ppt/media/media1.mp4").expect("read part"),
        Some(MP4_BYTES.to_vec()),
        "media bytes stay untouched"
    );
    assert_eq!(exported.patch.warning_codes(), "unsupported_media_preserved");
    assert_eq!(exported.patch.warnings.len(), 1);
}

#[test]
fn rebuilding_unsupported_media_is_refused_instead_of_emitting_placeholder_as_media() {
    let package = video_package();
    let imported = load_pptx(&package).expect("media package must parse");
    let exported =
        export_pptx_with_original(&imported, None).expect("rebuild result reports refusal");
    assert!(exported.refused, "a lossy media rebuild must be refused");
    assert_eq!(exported.reason, Some("media_rebuild_unsupported"));
    assert_eq!(exported.patch.warning_codes(), "unsupported_media_preserved");
}

#[test]
fn audio_media_is_represented_as_read_only_audio_placeholder() {
    let body = "<p:pic><p:nvPicPr><p:cNvPr id=\"4\" name=\"clip.mp3\"/>\
        <p:cNvPicPr/><p:nvPr><a:audioFile r:link=\"rId2\"/></p:nvPr></p:nvPicPr>\
        <p:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"1270000\" cy=\"635000\"/></a:xfrm>\
        <a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom></p:spPr></p:pic>";
    let rels = "<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\
        <Relationship Id=\"rId2\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/audio\" Target=\"../media/audio1.mp3\"/>\
        </Relationships>";
    let package = media_package(
        body,
        rels,
        &[("ppt/media/audio1.mp3", b"ID3\x03\x00\x00\x00\x00\x00\x00".to_vec())],
    );
    let imported = load_pptx(&package).expect("audio package must parse");
    let media = imported.slides[0]
        .elements
        .iter()
        .find(|element| element.element_type == "media")
        .expect("audio picture must become a media placeholder");
    assert_eq!(media.content.shape_type.as_deref(), Some("audio"));
    assert_eq!(
        media.content.text.as_deref(),
        Some("Audio (preserved, read-only)")
    );
    assert!(media.content.src.is_none());
    let warnings = crate::import_notice::compatibility_warnings(&imported);
    assert_eq!(warnings[0].code, "unsupported_media_preserved");
    assert_eq!(warnings[0].kind, "audio");
}

#[test]
fn mp4_bytes_named_png_are_never_encoded_as_image_png() {
    let body = "<p:pic><p:nvPicPr><p:cNvPr id=\"5\" name=\"video.png\"/>\
        <p:cNvPicPr/><p:nvPr/></p:nvPicPr>\
        <p:blipFill><a:blip r:embed=\"rId2\"/></p:blipFill>\
        <p:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"1270000\" cy=\"635000\"/></a:xfrm>\
        <a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom></p:spPr></p:pic>";
    let rels = "<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\
        <Relationship Id=\"rId2\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/image\" Target=\"../media/video.png\"/>\
        </Relationships>";
    let package = media_package(
        body,
        rels,
        &[("ppt/media/video.png", MP4_BYTES.to_vec())],
    );
    let imported = load_pptx(&package).expect("mislabeled package must parse");
    let media = imported.slides[0]
        .elements
        .iter()
        .find(|element| element.element_type == "media")
        .expect("mp4 payload must be an unsupported media placeholder");
    assert_eq!(media.content.shape_type.as_deref(), Some("video"));
    assert!(media.content.src.is_none());
    assert!(
        !imported.slides[0]
            .elements
            .iter()
            .any(|element| element.element_type == "image"),
        "mp4 bytes must never become an image element"
    );
}

fn picture_package() -> Vec<u8> {
    let body = "<p:pic><p:nvPicPr><p:cNvPr id=\"3\" name=\"Picture\" descr=\"rgb_blocks.png\"/>\
        <p:cNvPicPr/><p:nvPr/></p:nvPicPr>\
        <p:blipFill><a:blip r:embed=\"rId2\"/>\
        <a:srcRect l=\"12000\" t=\"5000\" r=\"18000\" b=\"10000\"/></p:blipFill>\
        <p:spPr><a:xfrm><a:off x=\"457200\" y=\"1188720\"/>\
        <a:ext cx=\"2743200\" cy=\"1828800\"/></a:xfrm>\
        <a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom></p:spPr></p:pic>";
    let rels = "<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\
        <Relationship Id=\"rId2\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/image\" Target=\"../media/image1.png\"/>\
        </Relationships>";
    media_package(
        body,
        rels,
        &[("ppt/media/image1.png", png_bytes())],
    )
}

fn assert_picture_refused(package: &[u8], presentation: &Presentation, expected: &str) {
    match preserve_pptx(package, &source_of(package), &model_slides(presentation))
        .expect("preserve")
    {
        PreservedPptx::Refused(report) => {
            assert_eq!(report.warning_codes(), expected);
            assert_eq!(report.slides_patched, 0);
        }
        other => panic!("expected refusal {expected}, got {other:?}"),
    }
}

fn picture_element(presentation: &mut Presentation) -> &mut crate::types::SlideElement {
    presentation.slides[0]
        .elements
        .iter_mut()
        .find(|element| element.element_type == "image")
        .expect("picture fixture element")
}

#[test]
fn ui_dom_capture_noise_round_trips_unchanged_picture_export() {
    let package = picture_package();
    let imported = load_pptx(&package).expect("picture package must parse");
    let baseline = model_slides(&imported);
    let mut captured = imported.clone();
    {
        let image = picture_element(&mut captured);
        image.content.text = Some(String::new());
        image.style.font_family = Some("Geist".to_string());
        image.style.font_size = Some(16.0);
        image.style.text_align = Some("left".to_string());
        image.style.vertical_align = Some("middle".to_string());
        image.style.color = Some("rgb(15, 23, 42)".to_string());
        image.z_index = image.z_index.saturating_add(1);
    }
    let model = model_slides(&captured);
    assert_eq!(
        model[0].picture_signatures, baseline[0].picture_signatures,
        "empty text, DOM typography and a renderer z-index shift are not picture edits"
    );
    match preserve_pptx(&package, &source_of(&package), &model).expect("preserve") {
        PreservedPptx::Unchanged(bytes, report) => {
            assert_eq!(bytes, package, "unchanged picture package stays byte-identical");
            assert!(report.warnings.is_empty(), "{report:?}");
        }
        other => panic!("UI capture noise must not refuse the package: {other:?}"),
    }
    let exported = export_pptx_with_original(&captured, Some(&package)).expect("export wrapper");
    assert!(!exported.refused, "PPTX export must not return 409 patch_refused");
    assert!(exported.in_place, "unchanged picture source must stay in place");
    assert!(exported.reason.is_none(), "{:?}", exported.reason);
    assert!(exported.patch.warnings.is_empty(), "{:?}", exported.patch.warnings);
}

#[test]
fn real_picture_edits_still_refuse_preserve_after_ui_normalisation() {
    let package = picture_package();
    let imported = load_pptx(&package).expect("picture package must parse");

    let mut cropped = imported.clone();
    picture_element(&mut cropped).content.crop = Some(ImageCrop {
        left: 0.2,
        top: 0.0,
        right: 0.0,
        bottom: 0.0,
    });
    assert_picture_refused(&package, &cropped, "picture_transform_unsupported");

    let mut replaced = imported.clone();
    picture_element(&mut replaced).content.src =
        Some("data:image/png;base64,AAAA".to_string());
    assert_picture_refused(&package, &replaced, "picture_transform_unsupported");

    let mut relabelled = imported.clone();
    picture_element(&mut relabelled).content.alt = Some("Edited alt text".to_string());
    assert_picture_refused(&package, &relabelled, "picture_transform_unsupported");

    let mut restyled = imported.clone();
    picture_element(&mut restyled).style.opacity = Some(0.5);
    assert_picture_refused(&package, &restyled, "picture_transform_unsupported");

    let mut labelled = imported.clone();
    picture_element(&mut labelled).content.text = Some("Visible label".to_string());
    assert_picture_refused(&package, &labelled, "picture_transform_unsupported");

    let mut moved = imported.clone();
    picture_element(&mut moved).x += 25.0;
    assert_picture_refused(&package, &moved, "picture_transform_unsupported");

    let mut rotated = imported.clone();
    picture_element(&mut rotated).rotation = 20.0;
    assert_picture_refused(&package, &rotated, "picture_transform_unsupported");
}

fn colored_text_package(first_color: Option<&str>, second_color: Option<&str>) -> Vec<u8> {
    let run = |color: Option<&str>| match color {
        Some(color) => format!(
            "<a:rPr sz=\"1600\"><a:solidFill><a:srgbClr val=\"{color}\"/></a:solidFill>\
             <a:latin typeface=\"Liberation Serif\"/></a:rPr>"
        ),
        None => "<a:rPr sz=\"1600\"><a:latin typeface=\"Liberation Serif\"/></a:rPr>".to_string(),
    };
    let body = text_box(10, 20, 400, 100, &["First", "Second"], true)
        .replace(
            "<a:p><a:r><a:t>First</a:t></a:r></a:p>",
            &format!("<a:p><a:r>{}<a:t>First</a:t></a:r></a:p>", run(first_color)),
        )
        .replace(
            "<a:p><a:r><a:t>Second</a:t></a:r></a:p>",
            &format!("<a:p><a:r>{}<a:t>Second</a:t></a:r></a:p>", run(second_color)),
        );
    full_deck(&[&body], &[None])
}

#[test]
fn ui_capture_css_rgb_colors_round_trip_unchanged_mixed_run_text_export() {
    let package = colored_text_package(Some("0B3D91"), Some("B71C1C"));
    let imported = load_pptx(&package).expect("text package must parse");
    let mut captured = imported.clone();
    let text = &mut captured.slides[0].elements[0];
    text.style.color = Some("rgb(11, 61, 145)".to_string());
    text.style.font_size = Some(21.3333);
    let model = model_slides(&captured);
    match preserve_pptx(&package, &source_of(&package), &model).expect("preserve") {
        PreservedPptx::Unchanged(bytes, report) => {
            assert_eq!(bytes, package, "CSS rgb text colour is not a model edit");
            assert!(report.warnings.is_empty(), "{report:?}");
        }
        other => panic!("CSS rgb colours must not refuse unchanged text: {other:?}"),
    }
    let exported = export_pptx_with_original(&captured, Some(&package)).expect("export wrapper");
    assert!(!exported.refused, "PPTX export must not return 409 patch_refused");
    assert!(exported.in_place, "unchanged text source must stay in place");
    assert!(exported.reason.is_none(), "{:?}", exported.reason);
    assert!(exported.patch.warnings.is_empty(), "{:?}", exported.patch.warnings);
}

#[test]
fn ui_renderer_default_color_does_not_refuse_inherited_mixed_run_text() {
    let package = colored_text_package(None, Some("B71C1C"));
    let imported = load_pptx(&package).expect("text package must parse");
    let mut captured = imported.clone();
    captured.slides[0].elements[0].style.color = Some("rgb(15, 23, 42)".to_string());
    let model = model_slides(&captured);
    match preserve_pptx(&package, &source_of(&package), &model).expect("preserve") {
        PreservedPptx::Unchanged(bytes, report) => {
            assert_eq!(bytes, package);
            assert!(report.warnings.is_empty(), "{report:?}");
        }
        other => panic!("renderer default ink is not a user colour edit: {other:?}"),
    }
}

#[test]
fn real_css_rgb_color_edits_still_patch_or_refuse_mixed_runs() {
    let package = colored_text_package(Some("0B3D91"), Some("0B3D91"));
    let imported = load_pptx(&package).expect("text package must parse");
    let mut edited = imported.clone();
    edited.slides[0].elements[0].style.color = Some("rgb(0, 128, 0)".to_string());
    let model = model_slides(&edited);
    match preserve_pptx(&package, &source_of(&package), &model).expect("preserve") {
        PreservedPptx::Patched(bytes, report) => {
            assert!(report.warnings.is_empty(), "{report:?}");
            let xml = part(&bytes, "ppt/slides/slide1.xml");
            assert!(xml.contains("<a:srgbClr val=\"008000\"/>"), "{xml}");
            assert!(xml.contains("<a:t>First</a:t>"), "{xml}");
            assert!(xml.contains("<a:t>Second</a:t>"), "{xml}");
        }
        other => panic!("a real uniform colour edit must patch: {other:?}"),
    }

    let mixed = colored_text_package(Some("0B3D91"), Some("B71C1C"));
    let imported = load_pptx(&mixed).expect("mixed package must parse");
    let mut refused = imported.clone();
    refused.slides[0].elements[0].style.color = Some("rgb(0, 128, 0)".to_string());
    let model = model_slides(&refused);
    match preserve_pptx(&mixed, &source_of(&mixed), &model).expect("preserve") {
        PreservedPptx::Refused(report) => {
            assert_eq!(report.warning_codes(), "formatting_unsupported");
            assert_eq!(report.slides_patched, 0);
            assert!(report.warnings.iter().any(|warning| matches!(
                warning,
                PptxPatchWarning::FormattingUnsupported { attribute, .. }
                    if attribute == "color"
            )));
        }
        other => panic!("a real mixed-run colour edit must still refuse: {other:?}"),
    }
}
