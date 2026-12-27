use super::*;

fn defaults() -> FontRegistry {
    FontRegistry::pinned_defaults()
}

fn style() -> TextStyle {
    TextStyle::new("Helvetica", 10.0)
}

#[test]
fn english_ligatures_have_stable_clusters_and_widths() {
    let registry = defaults();
    let shaped = shape_text("office", &style(), &registry);
    assert!(shaped.is_ok());
    if let Ok(shaped) = shaped {
        assert_eq!(shaped.direction, TextDirection::Ltr);
        assert_eq!(shaped.script, Script::Latin);
        assert_eq!(shaped.clusters.len(), 4);
        let ligature = shaped.clusters.iter().find(|cluster| cluster.start_byte == 1);
        assert!(ligature.is_some());
        if let Some(ligature) = ligature {
            assert_eq!((ligature.end_byte, ligature.glyph_end - ligature.glyph_start), (4, 1));
            let glyph = shaped.glyphs.get(ligature.glyph_start);
            assert!(glyph.is_some());
            if let Some(glyph) = glyph {
                assert_eq!(glyph.glyph_index, 0xFB03);
                assert!(glyph.advance_css_px > 0.0);
            }
        }
        assert_eq!(shaped.glyphs.len(), shaped.clusters.len());
        assert_eq!(shaped.break_opportunities, Vec::new());
        assert!(shaped.selection_range(1, 4).is_ok());
        assert_eq!(shaped.selection_range(2, 4), Err(ShapingError::InvalidRange));
    }
}

#[test]
fn arabic_resolves_rtl_script_and_approximation_warning() {
    let registry = defaults();
    let first = shape_text("مرحبا", &style(), &registry);
    let second = shape_text("مرحبا", &style(), &registry);
    assert_eq!(first, second);
    assert!(first.is_ok());
    if let Ok(shaped) = first {
        assert_eq!(shaped.direction, TextDirection::Rtl);
        assert_eq!(shaped.script, Script::Arabic);
        assert_eq!(shaped.clusters.len(), 5);
        assert!(shaped.warnings.iter().any(|warning| matches!(
            warning,
            ShapingWarning::UnsupportedShaping { script: Script::Arabic, .. }
        )));
        assert!(shaped.advance_css_px > 0.0);
        assert_eq!(shaped.cursor_stops.len(), alternate_stop_count(&shaped));
        let selection = shaped.selection_range(0, "مرحبا".len());
        assert!(selection.is_ok());
        if let Ok(selection) = selection {
            assert!(selection.is_rtl);
            assert!(selection.width_css_px > 0.0);
        }
        assert!(shaped.cluster_for_glyph(0).is_some());
    }
}

fn alternate_stop_count(shaped: &ShapedText) -> usize {
    shaped.clusters.len() + 1
}

#[test]
fn mixed_rtl_numbers_keep_number_direction_and_stable_offsets() {
    let registry = defaults();
    let text = "مرحبا 123";
    let shaped = shape_text(text, &style(), &registry);
    assert!(shaped.is_ok());
    if let Ok(shaped) = shaped {
        assert_eq!(shaped.direction, TextDirection::Rtl);
        let digits: Vec<&ClusterMap> = shaped
            .clusters
            .iter()
            .filter(|cluster| cluster.script == Script::Common && !cluster.is_rtl)
            .collect();
        assert_eq!(digits.len(), 3);
        for cluster in digits {
            assert!(!cluster.is_rtl);
            assert!(cluster.advance_css_px > 0.0);
        }
        assert!(shaped.warnings.iter().any(|warning| matches!(
            warning,
            ShapingWarning::DirectionalApproximation { .. }
        )));
        let number_start = text.find("123").unwrap_or(0);
        let selection = shaped.selection_range(number_start, text.len());
        assert!(selection.is_ok());
        if let Ok(selection) = selection {
            assert!(!selection.is_rtl);
            assert!(selection.width_css_px > 0.0);
        }
    }
}

#[test]
fn combining_accents_do_not_split_graphemes_or_cursor_stops() {
    let registry = defaults();
    let text = "e\u{0301}";
    assert_eq!(grapheme_clusters(text).len(), 1);
    assert_eq!(line_break_opportunities(text), Vec::new());
    let shaped = shape_text(text, &style(), &registry);
    assert!(shaped.is_ok());
    if let Ok(shaped) = shaped {
        assert_eq!(shaped.clusters.len(), 1);
        assert_eq!(shaped.glyphs.len(), 2);
        if let Some(mark) = shaped.glyphs.get(1) {
            assert_eq!(mark.advance_css_px, 0.0);
            assert_eq!(mark.cluster_byte_offset, 0);
        }
        let plain = shape_text("e", &style(), &registry);
        assert!(plain.is_ok());
        if let Ok(plain) = plain {
            assert_eq!(shaped.advance_css_px, plain.advance_css_px);
        }
        let offsets: Vec<usize> = shaped.cursor_stops.iter().map(|stop| stop.byte_offset).collect();
        assert_eq!(offsets, vec![0, text.len()]);
        assert_eq!(shaped.selection_range(1, text.len()), Err(ShapingError::InvalidRange));
        assert!(shaped.selection_range(0, text.len()).is_ok());
    }
}

#[test]
fn cjk_and_emoji_clusters_have_stable_full_width_advances() {
    let registry = defaults();
    let cjk = shape_text("你好", &style(), &registry);
    assert!(cjk.is_ok());
    if let Ok(shaped) = cjk {
        assert_eq!(shaped.script, Script::Cjk);
        assert_eq!(shaped.clusters.len(), 2);
        for cluster in &shaped.clusters {
            assert_eq!(cluster.advance_css_px, 10.0);
            assert_eq!(cluster.script, Script::Cjk);
        }
        assert_eq!(shaped.break_opportunities, vec![3]);
    }
    let family = "\u{1F468}\u{200D}\u{1F469}\u{200D}\u{1F467}\u{200D}\u{1F466}";
    assert_eq!(grapheme_clusters(family).len(), 1);
    let emoji = shape_text(family, &style(), &registry);
    assert!(emoji.is_ok());
    if let Ok(shaped) = emoji {
        assert_eq!(shaped.clusters.len(), 1);
        assert_eq!(shaped.glyphs.len(), 1);
        assert_eq!(shaped.advance_css_px, 10.0);
        assert_eq!(shaped.cursor_stops.len(), 2);
        assert_eq!(shaped.cursor_stops.get(1).map(|stop| stop.byte_offset), Some(family.len()));
        assert_eq!(shaped.break_opportunities, Vec::new());
    }
    let flag = "\u{1F1E7}\u{1F1F7}";
    assert_eq!(grapheme_clusters(flag).len(), 1);
    let shaped_flag = shape_text(flag, &style(), &registry);
    assert!(shaped_flag.is_ok());
    if let Ok(shaped) = shaped_flag {
        assert_eq!(shaped.advance_css_px, 10.0);
    }
}

#[test]
fn missing_font_and_unknown_glyphs_emit_explicit_warnings_without_clipping() {
    let registry = defaults();
    let missing_style = TextStyle::new("Not Installed Font", 12.0);
    let shaped = shape_text("abc", &missing_style, &registry);
    assert!(shaped.is_ok());
    if let Ok(shaped) = shaped {
        assert_eq!(shaped.font_family, "Helvetica");
        assert!(shaped.warnings.iter().any(|warning| matches!(
            warning,
            ShapingWarning::MissingFont { requested, used }
                if requested == "Not Installed Font" && used == "Helvetica"
        )));
    }
    let unknown = shape_text("\u{E000}", &style(), &registry);
    assert!(unknown.is_ok());
    if let Ok(shaped) = unknown {
        assert!(shaped.glyphs.iter().all(|glyph| glyph.advance_css_px > 0.0));
        assert!(shaped.warnings.iter().any(|warning| matches!(
            warning,
            ShapingWarning::UnknownGlyph { cluster_byte_offset: 0, replacement_advance_css_px }
                if *replacement_advance_css_px > 0.0
        )));
        assert_eq!(shaped.clusters.len(), 1);
    }
}

#[test]
fn invalid_size_and_oversized_input_are_refused() {
    let registry = defaults();
    let bad = TextStyle::new("Helvetica", f64::NAN);
    assert_eq!(shape_text("x", &bad, &registry), Err(ShapingError::InvalidSize));
    let zero = TextStyle::new("Helvetica", 0.0);
    assert_eq!(shape_text("x", &zero, &registry), Err(ShapingError::InvalidSize));
    let huge = TextStyle::new("Helvetica", MAX_FONT_SIZE_CSS_PX + 1.0);
    assert_eq!(shape_text("x", &huge, &registry), Err(ShapingError::InvalidSize));
    let oversized = "a".repeat(MAX_TEXT_BYTES + 1);
    assert_eq!(shape_text(&oversized, &style(), &registry), Err(ShapingError::TooLarge));
}

#[test]
fn selection_refusals_and_glyph_map_cover_clusters() {
    let registry = defaults();
    let ligature = shape_text("office", &style(), &registry);
    assert!(ligature.is_ok());
    if let Ok(shaped) = ligature {
        let cluster = shaped.cluster_for_glyph(1);
        assert!(cluster.is_some());
        if let Some(cluster) = cluster {
            assert_eq!((cluster.start_byte, cluster.end_byte), (1, 4));
            assert_eq!((cluster.glyph_start, cluster.glyph_end), (1, 2));
            assert_eq!(shaped.cluster_for_byte(2).map(|item| item.start_byte), Some(1));
            assert_eq!(shaped.cluster_for_glyph(0).map(|item| item.start_byte), Some(0));
            assert!(shaped.cluster_for_glyph(99).is_none());
        }
    }
    let combining_text = "a\u{0301}";
    let combining = shape_text(combining_text, &style(), &registry);
    assert!(combining.is_ok());
    if let Ok(shaped) = combining {
        let base = shaped.cluster_for_glyph(0);
        let mark = shaped.cluster_for_glyph(1);
        assert_eq!(base.map(|cluster| cluster.start_byte), Some(0));
        assert_eq!(
            mark.map(|cluster| (cluster.start_byte, cluster.end_byte)),
            Some((0, combining_text.len()))
        );
        assert!(shaped.cluster_for_glyph(2).is_none());
        assert_eq!(shaped.selection_range(0, 1), Err(ShapingError::InvalidRange));
        assert_eq!(shaped.selection_range(2, 1), Err(ShapingError::InvalidRange));
        assert_eq!(shaped.selection_range(0, 99), Err(ShapingError::InvalidRange));
        let empty = shaped.selection_range(combining_text.len(), combining_text.len());
        assert!(empty.is_ok());
        if let Ok(empty) = empty {
            assert_eq!(empty.width_css_px, 0.0);
            assert!((empty.x_css_px - shaped.advance_css_px).abs() < 1.0e-9);
        }
    }
    let unknown = shape_text("\u{E000}", &style(), &registry);
    assert!(unknown.is_ok());
    if let Ok(shaped) = unknown {
        let cluster = shaped.cluster_for_glyph(0);
        assert!(cluster.is_some());
        if let Some(cluster) = cluster {
            assert_eq!(cluster.glyph_end - cluster.glyph_start, 1);
            assert!(cluster.advance_css_px > 0.0);
        }
        assert!(shaped.cluster_for_glyph(1).is_none());
    }
}

#[test]
fn mixed_script_rtl_clusters_warn_and_keep_rtl_selection() {
    let registry = defaults();
    let text = "Hello مرحبا";
    let shaped = shape_text(text, &style(), &registry);
    assert!(shaped.is_ok());
    if let Ok(shaped) = shaped {
        assert_eq!(shaped.direction, TextDirection::Ltr);
        assert_eq!(shaped.script, Script::Latin);
        assert!(shaped.warnings.iter().any(|warning| matches!(
            warning,
            ShapingWarning::UnsupportedShaping { script: Script::Arabic, .. }
        )));
        assert!(shaped.warnings.iter().any(|warning| matches!(
            warning,
            ShapingWarning::DirectionalApproximation { mixed_rtl_numbers: false }
        )));
        let arabic_start = "Hello ".len();
        let selection = shaped.selection_range(arabic_start, text.len());
        assert!(selection.is_ok());
        if let Ok(selection) = selection {
            assert!(selection.is_rtl);
            assert!(selection.width_css_px > 0.0);
        }
        let arabic: Vec<&ClusterMap> = shaped
            .clusters
            .iter()
            .filter(|cluster| cluster.script == Script::Arabic)
            .collect();
        assert_eq!(arabic.len(), 5);
        assert!(arabic.iter().all(|cluster| cluster.is_rtl));
    }
    let hebrew_text = "Hi שלום";
    let hebrew = shape_text(hebrew_text, &style(), &registry);
    assert!(hebrew.is_ok());
    if let Ok(shaped) = hebrew {
        assert!(shaped.warnings.iter().any(|warning| matches!(
            warning,
            ShapingWarning::UnsupportedShaping { script: Script::Hebrew, .. }
        )));
        let selection = shaped.selection_range("Hi ".len(), hebrew_text.len());
        assert!(selection.is_ok());
        if let Ok(selection) = selection {
            assert!(selection.is_rtl);
        }
    }
}

#[test]
fn deterministic_widths_selection_and_cursor_stops_across_scripts() {
    let registry = defaults();
    let cases = [
        ("office", TextDirection::Ltr, Script::Latin, 4usize, 4usize),
        ("مرحبا", TextDirection::Rtl, Script::Arabic, 5, 5),
        ("مرحبا 123", TextDirection::Rtl, Script::Arabic, 9, 9),
        ("e\u{0301}", TextDirection::Ltr, Script::Latin, 1, 2),
        ("你好", TextDirection::Ltr, Script::Cjk, 2, 2),
        (
            "\u{1F468}\u{200D}\u{1F469}\u{200D}\u{1F467}\u{200D}\u{1F466}",
            TextDirection::Ltr,
            Script::Emoji,
            1,
            1,
        ),
    ];
    for (text, direction, script, cluster_count, glyph_count) in cases {
        let first = shape_text(text, &style(), &registry);
        let second = shape_text(text, &style(), &registry);
        assert_eq!(first, second);
        assert!(first.is_ok());
        if let Ok(shaped) = first {
            assert_eq!(shaped.direction, direction);
            assert_eq!(shaped.script, script);
            assert_eq!(shaped.clusters.len(), cluster_count);
            assert_eq!(shaped.glyphs.len(), glyph_count);
            assert_eq!(shaped.cursor_stops.len(), cluster_count + 1);
            assert!(shaped.advance_css_px > 0.0);
            let glyph_advance: f64 = shaped.glyphs.iter().map(|glyph| glyph.advance_css_px).sum();
            assert!((glyph_advance - shaped.advance_css_px).abs() < 1.0e-9);
            let whole = shaped.selection_range(0, text.len());
            assert!(whole.is_ok());
            if let Ok(whole) = whole {
                assert!(whole.x_css_px.abs() < 1.0e-9);
                assert!((whole.width_css_px - shaped.advance_css_px).abs() < 1.0e-9);
            }
            assert_eq!(shaped.cursor_stops.first().map(|stop| stop.byte_offset), Some(0));
            assert_eq!(shaped.cursor_stops.last().map(|stop| stop.byte_offset), Some(text.len()));
            for stop in &shaped.cursor_stops {
                assert!(shaped.is_cluster_boundary(stop.byte_offset));
            }
        }
    }
}

#[test]
fn bold_and_italic_zero_width_marks_stay_zero() {
    let face = FontFace::pinned("Helvetica");
    for ch in ['\u{0301}', '\u{200D}', '\u{FE0F}', '\u{1F3FB}', '\u{E0067}', '\u{E007F}'] {
        assert_eq!(face.advance_em(ch, true, true), 0.0);
    }
    assert!(face.advance_em('a', true, false) > face.advance_em('a', false, false));
    assert!(face.advance_em(' ', true, false) > face.advance_em(' ', false, false));
}

#[test]
fn empty_text_shapes_to_zero_width_deterministically() {
    let registry = defaults();
    let first = shape_text("", &style(), &registry);
    let second = shape_text("", &style(), &registry);
    assert_eq!(first, second);
    assert!(first.is_ok());
    if let Ok(shaped) = first {
        assert_eq!(shaped.direction, TextDirection::Ltr);
        assert_eq!(shaped.script, Script::Common);
        assert_eq!(shaped.advance_css_px, 0.0);
        assert!(shaped.glyphs.is_empty());
        assert!(shaped.clusters.is_empty());
        assert!(shaped.cursor_stops.is_empty());
        assert!(shaped.warnings.is_empty());
        let selection = shaped.selection_range(0, 0);
        assert!(selection.is_ok());
        if let Ok(selection) = selection {
            assert_eq!(selection.width_css_px, 0.0);
            assert_eq!(selection.x_css_px, 0.0);
        }
    }
}

#[test]
fn break_opportunities_never_split_a_grapheme() {
    let text = "a\u{0301} b-c";
    let clusters = grapheme_clusters(text);
    let breaks = line_break_opportunities(text);
    for &offset in &breaks {
        assert!(clusters.iter().any(|cluster| cluster.start_byte == offset));
    }
    assert!(breaks.contains(&("a\u{0301}".len() + 1)));
    let text = "a b";
    assert_eq!(line_break_opportunities(text), vec![2]);
    let text = "one-two";
    assert_eq!(line_break_opportunities(text), vec![4]);
}

#[test]
fn metrics_are_pinned_and_deterministic() {
    let registry = defaults();
    let resolved = registry.resolve("helvetica");
    assert!(resolved.warning.is_none());
    let metrics = resolved.face.metrics(10.0, false);
    assert!(metrics.is_ok());
    if let Ok(metrics) = metrics {
        assert_eq!(metrics.metrics_version, PINNED_FONT_METRICS_VERSION);
        assert!((metrics.ascent_css_px - 9.05).abs() < 1.0e-9);
        assert!((metrics.descent_css_px - 2.12).abs() < 1.0e-9);
        assert!((metrics.line_height_css_px - 12.0).abs() < 1.0e-9);
    }
}
