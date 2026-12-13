//! Offline tests for the signature design and JPEG bounds (#3484).

use super::*;
use crate::signature_vector::sanitize_output_html;

#[test]
fn rejects_script_and_external_resources() {
    assert!(sanitize_svg("<svg width=\"100\" height=\"40\"><script>x()</script></svg>").is_err());
    assert!(sanitize_svg(
        "<svg width=\"100\" height=\"40\"><image href=\"https://tracker.example/x.png\"/></svg>"
    )
    .is_err());
    assert!(sanitize_svg(
            "<svg width=\"100\" height=\"40\"><rect onload=\"alert(1)\" width=\"10\" height=\"10\"/></svg>"
        )
        .is_err());
}

#[test]
fn rejects_excessive_dimensions() {
    assert!(sanitize_svg("<svg width=\"99999\" height=\"40\"></svg>").is_err());
    assert!(
        sanitize_svg("<svg viewBox=\"0 0 200 80\"><rect width=\"10\" height=\"10\"/></svg>")
            .is_ok()
    );
}

#[test]
fn keeps_restricted_vector_and_text() {
    let result = sanitize_svg(
            "<svg viewBox=\"0 0 320 80\"><rect width=\"320\" height=\"80\" fill=\"#fff\"/><text x=\"8\" y=\"40\">Ana &amp; Co</text></svg>",
        );
    let Ok(vector) = result else {
        panic!("restricted vector should be accepted");
    };
    assert_eq!(vector.width, 320);
    assert_eq!(vector.height, 80);
    assert!(vector.text.contains("Ana"));
}

#[test]
fn design_links_must_be_safe() {
    let invalid =
        json!({ "name": "Ana", "links": [{ "label": "x", "href": "javascript:alert(1)" }] });
    assert!(sanitize_design(&invalid).is_err());
    let valid = json!({ "name": "Ana", "role": "Ops", "email": "ana@example.com" });
    assert!(sanitize_design(&valid).is_ok());
}

#[test]
fn output_escapes_text_and_names_the_content_id() {
    let design = json!({ "name": "<Ana>", "email": "ana@example.com" });
    let html = design_html(&design, Some("signature-1@generalbots"));
    assert!(!html.contains("<Ana>"));
    assert!(html.contains("cid:signature-1@generalbots"));
    assert!(html.contains("mailto:ana@example.com"));
}

#[test]
fn output_keeps_an_alt_fallback() {
    let design = json!({ "name": "Ana" });
    let html = design_html(&design, Some("signature-1@generalbots"));
    assert!(html.contains("alt=\"Signature\""));
}

#[test]
fn output_html_allows_navigation_but_not_resources() {
    assert!(sanitize_output_html("<p><a href=\"https://example.com\">Site</a></p>").is_ok());
    assert!(sanitize_output_html("<p><img src=\"https://tracker.example/x.png\"></p>").is_err());
    assert!(sanitize_output_html("<p><a href=\"javascript:alert(1)\">x</a></p>").is_err());
}

#[test]
fn jpeg_must_be_bounded_and_real() {
    assert!(prepare_jpeg("bm90IGEganBlZw==", "#fff", "alt", None).is_err());
    assert!(prepare_jpeg("", "#fff", "alt", None).is_err());
}

#[test]
fn a_valid_jpeg_is_reencoded_with_a_content_id() {
    let source = RgbaImage::from_pixel(64, 64, Rgba([20, 120, 220, 255]));
    let mut bytes = Vec::new();
    let encoded = JpegEncoder::new_with_quality(&mut bytes, 80).encode_image(&source);
    assert!(encoded.is_ok(), "the fixture JPEG must encode");
    let base64 = STANDARD.encode(&bytes);
    let prepared = match prepare_jpeg(&base64, "#ffffff", "Ana & Co", None) {
        Ok(prepared) => prepared,
        Err(error) => panic!("a real JPEG must be accepted: {error}"),
    };
    assert_eq!(prepared.width, 64);
    assert_eq!(prepared.height, 64);
    assert!(prepared.content_id.contains('@'));
    assert_eq!(prepared.alt, "Ana & Co");
}
