use super::*;

fn style() -> TextStyle {
    TextStyle::new("Helvetica", 10.0)
}

fn registry() -> FontRegistry {
    FontRegistry::pinned_defaults()
}

fn assert_close(actual: f64, expected: f64) {
    assert!(
        (actual - expected).abs() < 1.0e-9,
        "expected {expected}, got {actual}"
    );
}

#[test]
fn rtl_cursor_stops_selection_and_glyph_map_are_pinned() {
    let reg = registry();
    let text = "مرحبا";
    let shaped = shape_text(text, &style(), &reg);
    assert!(shaped.is_ok());
    if let Ok(shaped) = shaped {
        assert_eq!(shaped.clusters.len(), 5);
        assert_eq!(shaped.glyphs.len(), 5);
        let offsets: Vec<usize> = shaped
            .cursor_stops
            .iter()
            .map(|stop| stop.byte_offset)
            .collect();
        assert_eq!(offsets, vec![0, 2, 4, 6, 8, text.len()]);
        let expected = [27.5, 22.0, 16.5, 11.0, 5.5, 0.0];
        assert_eq!(shaped.cursor_stops.len(), expected.len());
        for (stop, wanted) in shaped.cursor_stops.iter().zip(expected) {
            assert_close(stop.x_css_px, wanted);
        }
        assert_eq!(shaped.glyphs.first().map(|glyph| glyph.cluster_byte_offset), Some(8));
        assert_eq!(shaped.glyphs.last().map(|glyph| glyph.cluster_byte_offset), Some(0));
        assert_eq!(
            shaped
                .cluster_for_glyph(0)
                .map(|cluster| (cluster.start_byte, cluster.end_byte, cluster.glyph_start, cluster.glyph_end)),
            Some((8, 10, 0, 1))
        );
        assert_eq!(
            shaped
                .cluster_for_glyph(4)
                .map(|cluster| (cluster.start_byte, cluster.end_byte, cluster.glyph_start, cluster.glyph_end)),
            Some((0, 2, 4, 5))
        );
        assert!(shaped.cluster_for_glyph(5).is_none());
        let first_two = shaped.selection_range(0, 4);
        assert!(first_two.is_ok());
        if let Ok(range) = first_two {
            assert_close(range.x_css_px, 16.5);
            assert_close(range.width_css_px, 11.0);
            assert!(range.is_rtl);
        }
        let middle = shaped.selection_range(4, 8);
        assert!(middle.is_ok());
        if let Ok(range) = middle {
            assert_close(range.x_css_px, 5.5);
            assert_close(range.width_css_px, 11.0);
            assert!(range.is_rtl);
        }
        let empty = shaped.selection_range(2, 2);
        assert!(empty.is_ok());
        if let Ok(range) = empty {
            assert_close(range.x_css_px, 22.0);
            assert_close(range.width_css_px, 0.0);
            assert_close(shaped.caret_x(2), 22.0);
        }
        assert_eq!(shaped.selection_range(0, 1), Err(ShapingError::InvalidRange));
    }
}

#[test]
fn mixed_rtl_digits_keep_visual_glyph_order_and_run_selection() {
    let reg = registry();
    let text = "مرحبا 123";
    let shaped = shape_text(text, &style(), &reg);
    assert!(shaped.is_ok());
    if let Ok(shaped) = shaped {
        assert_eq!(shaped.direction, TextDirection::Rtl);
        assert_eq!(shaped.glyphs.len(), 9);
        let visual_offsets: Vec<u32> = shaped
            .glyphs
            .iter()
            .map(|glyph| glyph.cluster_byte_offset)
            .collect();
        assert_eq!(visual_offsets, vec![11, 12, 13, 10, 8, 6, 4, 2, 0]);
        assert_eq!(
            shaped
                .cluster_for_glyph(0)
                .map(|cluster| (cluster.start_byte, cluster.end_byte, cluster.is_rtl)),
            Some((11, 12, false))
        );
        assert_eq!(
            shaped
                .cluster_for_glyph(3)
                .map(|cluster| (cluster.start_byte, cluster.end_byte, cluster.is_rtl)),
            Some((10, 11, true))
        );
        assert_eq!(
            shaped
                .cluster_for_glyph(8)
                .map(|cluster| (cluster.start_byte, cluster.end_byte, cluster.is_rtl)),
            Some((0, 2, true))
        );
        assert_close(shaped.advance_css_px, 44.18);
        assert_close(shaped.caret_x(0), 44.18);
        assert_close(shaped.caret_x(10), 16.68);
        assert_close(shaped.caret_x(11), 0.0);
        assert_close(shaped.caret_x(text.len()), 13.90);
        let digits = shaped.selection_range(11, text.len());
        assert!(digits.is_ok());
        if let Ok(range) = digits {
            assert_close(range.x_css_px, 0.0);
            assert_close(range.width_css_px, 13.90);
            assert!(!range.is_rtl);
        }
        let arabic = shaped.selection_range(0, 10);
        assert!(arabic.is_ok());
        if let Ok(range) = arabic {
            assert_close(range.x_css_px, 16.68);
            assert_close(range.width_css_px, 27.5);
            assert!(range.is_rtl);
        }
    }
}

#[test]
fn mixed_ltr_rtl_cursor_stops_and_selection_stay_logical() {
    let reg = registry();
    let text = "Hello مرحبا";
    let shaped = shape_text(text, &style(), &reg);
    assert!(shaped.is_ok());
    if let Ok(shaped) = shaped {
        assert_eq!(shaped.direction, TextDirection::Ltr);
        assert_eq!(shaped.glyphs.len(), 11);
        assert_eq!(shaped.glyphs.first().map(|glyph| glyph.cluster_byte_offset), Some(0));
        assert_eq!(shaped.glyphs.get(6).map(|glyph| glyph.cluster_byte_offset), Some(14));
        assert_eq!(shaped.glyphs.last().map(|glyph| glyph.cluster_byte_offset), Some(6));
        assert_close(shaped.advance_css_px, 52.51);
        assert_close(shaped.caret_x(6), 52.51);
        assert_close(shaped.caret_x(text.len()), 25.01);
        let range = shaped.selection_range(6, text.len());
        assert!(range.is_ok());
        if let Ok(range) = range {
            assert_close(range.x_css_px, 25.01);
            assert_close(range.width_css_px, 27.5);
            assert!(range.is_rtl);
        }
    }
}

#[test]
fn combining_accents_and_unknown_clusters_never_split_or_clip() {
    let reg = registry();
    let text = "e\u{0301}x";
    assert_eq!(grapheme_clusters(text).len(), 2);
    assert_eq!(line_break_opportunities(text), Vec::new());
    let shaped = shape_text(text, &style(), &reg);
    assert!(shaped.is_ok());
    if let Ok(shaped) = shaped {
        assert_eq!(shaped.clusters.len(), 2);
        assert_eq!(shaped.glyphs.len(), 3);
        assert_eq!(shaped.glyphs.get(1).map(|glyph| glyph.advance_css_px), Some(0.0));
        assert_eq!(shaped.glyphs.get(1).map(|glyph| glyph.cluster_byte_offset), Some(0));
        let offsets: Vec<usize> = shaped
            .cursor_stops
            .iter()
            .map(|stop| stop.byte_offset)
            .collect();
        assert_eq!(offsets, vec![0, 3, 4]);
        let stops: Vec<f64> = shaped.cursor_stops.iter().map(|stop| stop.x_css_px).collect();
        let expected_stops = [0.0, 5.0, 10.0];
        assert_eq!(stops.len(), expected_stops.len());
        for (actual, wanted) in stops.iter().zip(expected_stops) {
            assert_close(*actual, wanted);
        }
        let accent = shaped.selection_range(0, 3);
        assert!(accent.is_ok());
        if let Ok(range) = accent {
            assert_close(range.x_css_px, 0.0);
            assert_close(range.width_css_px, 5.0);
        }
        let tail = shaped.selection_range(3, 4);
        assert!(tail.is_ok());
        if let Ok(range) = tail {
            assert_close(range.x_css_px, 5.0);
            assert_close(range.width_css_px, 5.0);
        }
        assert_eq!(shaped.selection_range(0, 1), Err(ShapingError::InvalidRange));
        assert_eq!(shaped.selection_range(0, 2), Err(ShapingError::InvalidRange));
        assert_eq!(shaped.selection_range(1, 3), Err(ShapingError::InvalidRange));
    }
    let unknown_text = "\u{E000}\u{0301}";
    assert_eq!(grapheme_clusters(unknown_text).len(), 1);
    let unknown = shape_text(unknown_text, &style(), &reg);
    assert!(unknown.is_ok());
    if let Ok(shaped) = unknown {
        assert_eq!(shaped.clusters.len(), 1);
        assert_eq!(shaped.glyphs.len(), 2);
        assert_eq!(shaped.glyphs.first().map(|glyph| glyph.glyph_index), Some(0xFFFD));
        assert_eq!(shaped.glyphs.get(1).map(|glyph| glyph.advance_css_px), Some(0.0));
        assert_close(shaped.advance_css_px, 3.89);
        assert!(shaped.warnings.iter().any(|warning| matches!(
            warning,
            ShapingWarning::UnknownGlyph {
                cluster_byte_offset: 0,
                replacement_advance_css_px,
            } if (*replacement_advance_css_px - 3.89).abs() < 1.0e-9
        )));
        assert_eq!(
            shaped
                .cluster_for_glyph(1)
                .map(|cluster| (cluster.start_byte, cluster.end_byte, cluster.glyph_start, cluster.glyph_end)),
            Some((0, 5, 0, 2))
        );
        assert_eq!(shaped.selection_range(0, 3), Err(ShapingError::InvalidRange));
        let whole = shaped.selection_range(0, unknown_text.len());
        assert!(whole.is_ok());
        if let Ok(range) = whole {
            assert_close(range.width_css_px, 3.89);
        }
    }
}

#[test]
fn cjk_kana_combining_mark_and_emoji_modifiers_stay_one_cluster() {
    let reg = registry();
    let kana = "か\u{3099}";
    assert_eq!(grapheme_clusters(kana).len(), 1);
    assert_eq!(line_break_opportunities(kana), Vec::new());
    let shaped_kana = shape_text(kana, &style(), &reg);
    assert!(shaped_kana.is_ok());
    if let Ok(shaped) = shaped_kana {
        assert_eq!(shaped.script, Script::Cjk);
        assert_eq!(shaped.clusters.len(), 1);
        assert_eq!(shaped.glyphs.len(), 2);
        assert_eq!(shaped.glyphs.get(1).map(|glyph| glyph.advance_css_px), Some(0.0));
        assert_close(shaped.advance_css_px, 10.0);
        let offsets: Vec<usize> = shaped
            .cursor_stops
            .iter()
            .map(|stop| stop.byte_offset)
            .collect();
        assert_eq!(offsets, vec![0, kana.len()]);
        assert_eq!(shaped.selection_range(0, 3), Err(ShapingError::InvalidRange));
        let whole = shaped.selection_range(0, kana.len());
        assert!(whole.is_ok());
        if let Ok(range) = whole {
            assert_close(range.width_css_px, 10.0);
        }
    }
    for emoji in ["\u{1F44D}\u{1F3FD}", "\u{2764}\u{FE0F}"] {
        assert_eq!(grapheme_clusters(emoji).len(), 1);
        assert_eq!(line_break_opportunities(emoji), Vec::new());
        let shaped = shape_text(emoji, &style(), &reg);
        assert!(shaped.is_ok());
        if let Ok(shaped) = shaped {
            assert_eq!(shaped.script, Script::Emoji);
            assert_eq!(shaped.clusters.len(), 1);
            assert_eq!(shaped.glyphs.len(), 1);
            assert_close(shaped.advance_css_px, 10.0);
            assert_eq!(shaped.cursor_stops.len(), 2);
            assert_eq!(
                shaped.cursor_stops.get(1).map(|stop| stop.byte_offset),
                Some(emoji.len())
            );
            let whole = shaped.selection_range(0, emoji.len());
            assert!(whole.is_ok());
            if let Ok(range) = whole {
                assert_close(range.width_css_px, 10.0);
            }
        }
    }
}

#[test]
fn crlf_is_one_grapheme_and_only_cluster_boundaries_break() {
    let text = "a\r\nb";
    let clusters = grapheme_clusters(text);
    assert_eq!(clusters.len(), 3);
    assert_eq!((clusters[1].start_byte, clusters[1].end_byte), (1, 3));
    let breaks = line_break_opportunities(text);
    assert_eq!(breaks, vec![3]);
    for offset in breaks {
        assert!(clusters
            .iter()
            .any(|cluster| cluster.start_byte == offset || cluster.end_byte == offset));
    }
}

#[test]
fn unsupported_scripts_warn_and_keep_positive_replacement_advances() {
    let reg = registry();
    let text = "αβ";
    let shaped = shape_text(text, &style(), &reg);
    assert!(shaped.is_ok());
    if let Ok(shaped) = shaped {
        assert_eq!(shaped.direction, TextDirection::Ltr);
        assert_eq!(shaped.script, Script::Common);
        assert_eq!(shaped.clusters.len(), 2);
        assert_eq!(shaped.glyphs.len(), 2);
        assert!(shaped.glyphs.iter().all(|glyph| glyph.glyph_index == 0xFFFD));
        assert!(shaped.glyphs.iter().all(|glyph| glyph.advance_css_px > 0.0));
        assert_close(shaped.advance_css_px, 7.78);
        for offset in [0usize, 2usize] {
            assert!(shaped.warnings.iter().any(|warning| matches!(
                warning,
                ShapingWarning::UnknownGlyph { cluster_byte_offset, .. }
                    if *cluster_byte_offset == offset
            )));
        }
        let whole = shaped.selection_range(0, text.len());
        assert!(whole.is_ok());
        if let Ok(range) = whole {
            assert_close(range.width_css_px, 7.78);
        }
    }
}

#[test]
fn emoji_tag_sequences_stay_one_grapheme_and_never_split() {
    let reg = registry();
    let flag = "\u{1F3F4}\u{E0067}\u{E0062}\u{E0065}\u{E006E}\u{E0067}\u{E007F}";
    assert_eq!(grapheme_clusters(flag).len(), 1);
    assert_eq!(line_break_opportunities(flag), Vec::new());
    let shaped = shape_text(flag, &style(), &reg);
    assert!(shaped.is_ok());
    if let Ok(shaped) = shaped {
        assert_eq!(shaped.direction, TextDirection::Ltr);
        assert_eq!(shaped.script, Script::Emoji);
        assert_eq!(shaped.clusters.len(), 1);
        assert_eq!(shaped.glyphs.len(), 1);
        assert_close(shaped.advance_css_px, 10.0);
        let offsets: Vec<usize> = shaped
            .cursor_stops
            .iter()
            .map(|stop| stop.byte_offset)
            .collect();
        assert_eq!(offsets, vec![0, flag.len()]);
        assert_eq!(shaped.selection_range(0, 4), Err(ShapingError::InvalidRange));
        let whole = shaped.selection_range(0, flag.len());
        assert!(whole.is_ok());
        if let Ok(range) = whole {
            assert_close(range.width_css_px, 10.0);
            assert!(!range.is_rtl);
        }
    }
}

#[test]
fn fallback_metrics_and_refusals_are_stable() {
    let reg = registry();
    let missing = shape_text("abc", &TextStyle::new("Definitely Missing", 10.0), &reg);
    let regular = shape_text("abc", &style(), &reg);
    assert!(missing.is_ok());
    assert!(regular.is_ok());
    if let (Ok(missing), Ok(regular)) = (missing, regular) {
        assert_eq!(missing.font_family, "Helvetica");
        assert_close(missing.advance_css_px, regular.advance_css_px);
        assert_eq!(missing.clusters.len(), regular.clusters.len());
        assert_eq!(missing.glyphs.len(), regular.glyphs.len());
    }
    let resolved = reg.resolve("Helvetica");
    let normal = resolved.face.metrics(10.0, false);
    let bold = resolved.face.metrics(10.0, true);
    assert!(normal.is_ok());
    assert!(bold.is_ok());
    if let (Ok(normal), Ok(bold)) = (normal, bold) {
        assert_eq!(normal.metrics_version, PINNED_FONT_METRICS_VERSION);
        assert_close(normal.ascent_css_px, 9.05);
        assert_close(normal.descent_css_px, 2.12);
        assert_close(normal.line_height_css_px, 12.0);
        assert_close(normal.space_advance_css_px, 2.78);
        assert_close(bold.space_advance_css_px, 3.08);
        assert_close(bold.ascent_css_px, normal.ascent_css_px);
        assert_close(bold.line_height_css_px, normal.line_height_css_px);
    }
    for size in [-1.0, f64::INFINITY, f64::NEG_INFINITY] {
        let bad = TextStyle::new("Helvetica", size);
        assert_eq!(shape_text("x", &bad, &reg), Err(ShapingError::InvalidSize));
    }
}
