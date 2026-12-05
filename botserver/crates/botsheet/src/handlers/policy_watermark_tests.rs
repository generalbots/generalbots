//! Watermark stamping and escaping (#3198).

use super::stamp_text_export;

#[test]
fn the_watermark_is_stamped_into_text_exports_only() {
    let csv = stamp_text_export("csv", b"a,b\r\n1,2\r\n".to_vec(), "SECRET");
    assert!(String::from_utf8_lossy(&csv).contains("SECRET"));
    let html = stamp_text_export("html", b"<html><body>x</body></html>".to_vec(), "SECRET");
    let html = String::from_utf8_lossy(&html).to_string();
    assert!(html.contains("<footer class=\"gb-watermark\">SECRET</footer></body>"));
    let md = stamp_text_export("markdown", b"# T\n".to_vec(), "SECRET");
    assert!(String::from_utf8_lossy(&md).contains("**SECRET**"));
    // Binary formats keep their bytes: the header carries the watermark and the
    // PDF renderer draws it.
    assert_eq!(
        stamp_text_export("xlsx", b"PK\x03\x04".to_vec(), "SECRET"),
        b"PK\x03\x04".to_vec()
    );
}

#[test]
fn a_watermark_cannot_break_the_csv_row_or_inject_html() {
    let csv = stamp_text_export("csv", b"a\r\n".to_vec(), "say \"hi\"");
    assert!(String::from_utf8_lossy(&csv).contains("\"say \"\"hi\"\"\""));
    let html = stamp_text_export("html", b"<html><body>x</body></html>".to_vec(), "<script>x</script>");
    let html = String::from_utf8_lossy(&html).to_string();
    assert!(!html.contains("<script>"), "markup was not escaped: {html}");
    assert!(html.contains("&lt;script&gt;"));
}
