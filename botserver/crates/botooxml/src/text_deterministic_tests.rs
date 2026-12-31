use super::*;

fn defaults() -> FontRegistry {
    FontRegistry::pinned_defaults()
}

fn style() -> TextStyle {
    TextStyle::new("Helvetica", 10.0)
}

fn assert_close(actual: f64, expected: f64) {
    assert!(
        (actual - expected).abs() < 1.0e-9,
        "expected {expected}, got {actual}"
    );
}

#[test]
fn emoji_keycap_skin_tone_and_zwj_combining_sequences_are_atomic() {
    let registry = defaults();
    let keycap = "1\u{FE0F}\u{20E3}";
    assert_eq!(grapheme_clusters(keycap).len(), 1);
    assert_eq!(line_break_opportunities(keycap), Vec::new());
    let shaped_keycap = shape_text(keycap, &style(), &registry);
    assert!(shaped_keycap.is_ok());
    if let Ok(shaped) = shaped_keycap {
        assert_eq!(shaped.direction, TextDirection::Ltr);
        assert_eq!(shaped.script, Script::Emoji);
        assert_eq!(shaped.clusters.len(), 1);
        assert_eq!(shaped.glyphs.len(), 1);
        assert_close(shaped.advance_css_px, 10.0);
        assert_eq!(
            shaped
                .cursor_stops
                .iter()
                .map(|stop| stop.byte_offset)
                .collect::<Vec<_>>(),
            vec![0, keycap.len()]
        );
        assert_eq!(shaped.selection_range(0, 1), Err(ShapingError::InvalidRange));
        let whole = shaped.selection_range(0, keycap.len());
        assert!(whole.is_ok());
        if let Ok(range) = whole {
            assert_close(range.width_css_px, 10.0);
            assert!(!range.is_rtl);
        }
        assert!(shaped.warnings.iter().any(|warning| matches!(
            warning,
            ShapingWarning::UnsupportedShaping { script: Script::Emoji, .. }
        )));
    }

    let technologist = "\u{1F469}\u{1F3FD}\u{200D}\u{1F4BB}";
    assert_eq!(grapheme_clusters(technologist).len(), 1);
    let shaped_zwj = shape_text(technologist, &style(), &registry);
    assert!(shaped_zwj.is_ok());
    if let Ok(shaped) = shaped_zwj {
        assert_eq!(shaped.script, Script::Emoji);
        assert_eq!(shaped.clusters.len(), 1);
        assert_eq!(shaped.glyphs.len(), 1);
        assert_close(shaped.advance_css_px, 10.0);
        assert_eq!(shaped.selection_range(0, 4), Err(ShapingError::InvalidRange));
    }

    let combining = shape_text("e\u{0301}", &style(), &registry);
    assert!(combining.is_ok());
    if let Ok(shaped) = combining {
        assert!(shaped.warnings.iter().any(|warning| matches!(
            warning,
            ShapingWarning::UnsupportedShaping { approximation, .. }
                if approximation.contains("combining-mark")
        )));
    }
}

#[test]
fn rtl_mixed_numbers_and_arabic_indic_digits_form_contiguous_ltr_runs() {
    let registry = defaults();
    let text = "مرحبا 123.45";
    let shaped = shape_text(text, &style(), &registry);
    assert!(shaped.is_ok());
    if let Ok(shaped) = shaped {
        assert_eq!(shaped.direction, TextDirection::Rtl);
        assert_eq!(shaped.script, Script::Arabic);
        let number_start = text.find("123.45").unwrap_or(0);
        let number_end = number_start + "123.45".len();
        let numeric: Vec<&ClusterMap> = shaped
            .clusters
            .iter()
            .filter(|cluster| {
                cluster.start_byte >= number_start && cluster.end_byte <= number_end
            })
            .collect();
        assert_eq!(numeric.len(), 6);
        assert!(numeric.iter().all(|cluster| !cluster.is_rtl));
        assert!(numeric
            .iter()
            .all(|cluster| cluster.script == Script::Common && cluster.advance_css_px > 0.0));
        for window in numeric.windows(2) {
            assert_close(
                window[0].x_css_px + window[0].advance_css_px,
                window[1].x_css_px,
            );
        }
        let selection = shaped.selection_range(number_start, number_end);
        assert!(selection.is_ok());
        if let Ok(range) = selection {
            assert!(!range.is_rtl);
            assert!(range.width_css_px > 0.0);
        }
        assert!(shaped.warnings.iter().any(|warning| matches!(
            warning,
            ShapingWarning::DirectionalApproximation { mixed_rtl_numbers: true }
        )));
    }

    let arabic_digits = "مرحبا ١٢٣";
    let shaped_arabic = shape_text(arabic_digits, &style(), &registry);
    assert!(shaped_arabic.is_ok());
    if let Ok(shaped) = shaped_arabic {
        assert_eq!(shaped.direction, TextDirection::Rtl);
        let number_start = "مرحبا ".len();
        let digits: Vec<&ClusterMap> = shaped
            .clusters
            .iter()
            .filter(|cluster| cluster.start_byte >= number_start)
            .collect();
        assert_eq!(digits.len(), 3);
        assert!(digits
            .iter()
            .all(|cluster| !cluster.is_rtl && cluster.script == Script::Common));
        let selection = shaped.selection_range(number_start, arabic_digits.len());
        assert!(selection.is_ok());
        if let Ok(range) = selection {
            assert!(!range.is_rtl);
            assert!(range.width_css_px > 0.0);
        }
        assert!(shaped.warnings.iter().any(|warning| matches!(
            warning,
            ShapingWarning::DirectionalApproximation { mixed_rtl_numbers: true }
        )));
    }

    let pure_digits = "١٢٣";
    let shaped_pure = shape_text(pure_digits, &style(), &registry);
    assert!(shaped_pure.is_ok());
    if let Ok(shaped) = shaped_pure {
        assert_eq!(shaped.direction, TextDirection::Ltr);
        assert_eq!(shaped.script, Script::Common);
        assert_eq!(shaped.clusters.len(), 3);
        assert!(shaped.clusters.iter().all(|cluster| !cluster.is_rtl));
        assert!(!shaped.warnings.iter().any(|warning| matches!(
            warning,
            ShapingWarning::DirectionalApproximation { .. }
        )));
    }
}

#[test]
fn cjk_punctuation_and_combining_clusters_break_only_at_safe_boundaries() {
    let registry = defaults();
    let text = "你好，世界";
    assert_eq!(line_break_opportunities(text), vec![3, 9, 12]);
    let shaped = shape_text(text, &style(), &registry);
    assert!(shaped.is_ok());
    if let Ok(shaped) = shaped {
        assert_eq!(shaped.script, Script::Cjk);
        assert_eq!(shaped.clusters.len(), 5);
        assert_eq!(shaped.break_opportunities, vec![3, 9, 12]);
        assert!(shaped.warnings.iter().any(|warning| matches!(
            warning,
            ShapingWarning::UnsupportedShaping { script: Script::Cjk, .. }
        )));
    }
    let brackets = "「你好」";
    assert_eq!(line_break_opportunities(brackets), vec![6]);
    let kana = "か\u{3099}";
    assert_eq!(grapheme_clusters(kana).len(), 1);
    let shaped_kana = shape_text(kana, &style(), &registry);
    assert!(shaped_kana.is_ok());
    if let Ok(shaped) = shaped_kana {
        assert_eq!(shaped.clusters.len(), 1);
        assert_close(shaped.advance_css_px, 10.0);
        assert_eq!(shaped.selection_range(0, 2), Err(ShapingError::InvalidRange));
    }
}

#[test]
fn hangul_jamo_combines_into_one_atomic_cjk_cluster() {
    let registry = defaults();
    let jamo = "\u{1100}\u{1161}\u{11A8}";
    assert_eq!(grapheme_clusters(jamo).len(), 1);
    let shaped = shape_text(jamo, &style(), &registry);
    assert!(shaped.is_ok());
    if let Ok(shaped) = shaped {
        assert_eq!(shaped.script, Script::Cjk);
        assert_eq!(shaped.clusters.len(), 1);
        assert_eq!(shaped.glyphs.len(), 1);
        assert_close(shaped.advance_css_px, 10.0);
    }
}

#[test]
fn directional_warning_covers_bidi_controls_and_rtl_mirroring() {
    let registry = defaults();
    let mirrored = shape_text("مرحبا (سلام)", &style(), &registry);
    assert!(mirrored.is_ok());
    if let Ok(shaped) = mirrored {
        assert!(shaped.warnings.iter().any(|warning| matches!(
            warning,
            ShapingWarning::DirectionalApproximation { mixed_rtl_numbers: false }
        )));
    }
    let controlled = shape_text("abc\u{202E}xyz", &style(), &registry);
    assert!(controlled.is_ok());
    if let Ok(shaped) = controlled {
        assert!(shaped.warnings.iter().any(|warning| matches!(
            warning,
            ShapingWarning::DirectionalApproximation { mixed_rtl_numbers: false }
        )));
    }
}
