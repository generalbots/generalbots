//! #4186 — unsupported PPTX media (video/audio/embedded object) must import
//! as an honest read-only placeholder with metadata/poster, emit a
//! compatibility warning, and never let raw MP4 bytes masquerade as an image.

use super::{export_pptx_with_original, load_pptx};
use crate::ooxml::package::read_part_bytes;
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
