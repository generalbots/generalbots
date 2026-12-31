use super::*;

fn paginate_lines(text: &str, width_css_px: f64) -> PaginatedPreview {
    let geometry = PageGeometry::new(width_css_px + 40.0, 600.0, 20.0);
    let document = ConstrainedDocument {
        sections: vec![SectionSpec {
            geometry,
            header_footer: HeaderFooterBinding::new(None, None),
            blocks: vec![DocBlock::Paragraph(Paragraph::new(text, 12.0))],
        }],
    };
    match paginate_document(&document) {
        Ok(preview) => preview,
        Err(error) => panic!("pagination failed: {error}"),
    }
}

fn line_texts(preview: &PaginatedPreview) -> Vec<&str> {
    preview
        .pages
        .iter()
        .flat_map(|page| page.lines.iter())
        .map(|line| line.text.as_str())
        .collect()
}

#[test]
fn wrapping_keeps_emoji_combining_and_ligature_clusters_atomic() {
    let keycap = "1\u{FE0F}\u{20E3}x";
    let preview = paginate_lines(keycap, 12.0);
    let lines = line_texts(&preview);
    assert_eq!(lines, vec!["1\u{FE0F}\u{20E3}", "x"]);
    assert_eq!(lines.join(""), keycap);
    assert!(preview.diagnostics.iter().any(|diagnostic| {
        diagnostic.code == "shaping-approximation" && diagnostic.label == "emoji"
    }));

    let technologist = "\u{1F469}\u{1F3FD}\u{200D}\u{1F4BB}e";
    let preview = paginate_lines(technologist, 12.0);
    let lines = line_texts(&preview);
    assert_eq!(
        lines,
        vec!["\u{1F469}\u{1F3FD}\u{200D}\u{1F4BB}", "e"]
    );
    assert_eq!(lines.join(""), technologist);

    let ligature = "office";
    let preview = paginate_lines(ligature, 20.0);
    let lines = line_texts(&preview);
    assert_eq!(lines, vec!["offi", "ce"]);
    assert_eq!(lines.join(""), ligature);
}

#[test]
fn wrapping_cjk_punctuation_and_rtl_mixed_numbers_stays_logical() {
    let cjk = "你好，世界";
    let preview = paginate_lines(cjk, 24.0);
    let lines = line_texts(&preview);
    assert_eq!(lines, vec!["你", "好，", "世界"]);
    assert_eq!(lines.join(""), cjk);
    assert!(preview.diagnostics.iter().any(|diagnostic| {
        diagnostic.code == "shaping-approximation" && diagnostic.label == "cjk"
    }));

    let rtl = "مرحبا 123.45";
    let preview = paginate_lines(rtl, 40.0);
    let lines = line_texts(&preview);
    assert_eq!(lines, vec!["مرحبا ", "123.45"]);
    assert_eq!(lines.join(""), rtl);
    assert!(preview.diagnostics.iter().any(|diagnostic| {
        diagnostic.code == "directional-approximation" && diagnostic.label == "true"
    }));
    assert!(preview.diagnostics.iter().any(|diagnostic| {
        diagnostic.code == "shaping-approximation" && diagnostic.label == "arabic"
    }));
}
