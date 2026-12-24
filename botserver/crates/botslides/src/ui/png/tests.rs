    use super::*;
    use crate::utils::create_default_theme;

    fn text_element(text: &str, x: f64, y: f64, size: f64) -> SlideElement {
        crate::types::SlideElement {
            id: "t1".to_string(),
            element_type: "text".to_string(),
            x,
            y,
            width: 400.0,
            height: 60.0,
            rotation: 0.0,
            content: crate::types::ElementContent {
                text: Some(text.to_string()),
                html: None,
                src: None,
                crop: None,
                shape_type: None,
                chart_data: None,
                table_data: None,
            },
            style: crate::types::ElementStyle {
                fill: None,
                stroke: None,
                stroke_width: None,
                opacity: None,
                shadow: None,
                font_family: None,
                font_size: Some(size),
                font_weight: None,
                font_style: None,
                text_align: None,
                vertical_align: None,
                color: Some("#101820".to_string()),
                line_height: None,
                border_radius: None,
            },
            animations: vec![],
            z_index: 1,
            locked: false,
        }
    }

    #[test]
    fn the_png_starts_with_the_png_signature_and_ends_with_iend() {
        let theme = create_default_theme();
        let slide = crate::utils::create_content_slide(&theme);
        let png = export_slide_to_png(&slide, 640).expect("png");
        assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n");
        // The file ends with the IEND chunk's CRC, so look for the chunk type.
        assert!(
            png.windows(4).any(|window| window == b"IEND"),
            "the file carries the IEND chunk"
        );
    }

    #[test]
    fn the_height_follows_the_sixteen_by_nine_ratio() {
        let theme = create_default_theme();
        let slide = crate::utils::create_content_slide(&theme);
        let png = export_slide_to_png(&slide, 960).expect("png");
        // IHDR carries width and height as big-endian u32 at bytes 16..24.
        let width = u32::from_be_bytes([png[16], png[17], png[18], png[19]]);
        let height = u32::from_be_bytes([png[20], png[21], png[22], png[23]]);
        assert_eq!(width, 960);
        assert_eq!(height, 540);
    }

    #[test]
    fn a_zero_width_is_refused() {
        let theme = create_default_theme();
        let slide = crate::utils::create_content_slide(&theme);
        assert!(export_slide_to_png(&slide, 0).is_err());
    }

    #[test]
    fn every_letter_of_the_alphabet_has_a_glyph() {
        for ch in 'A'..='Z' {
            assert!(glyph(ch).iter().any(|row| row.contains('1')), "{ch}");
        }
        for ch in '0'..='9' {
            assert!(glyph(ch).iter().any(|row| row.contains('1')), "{ch}");
        }
    }

    #[test]
    fn an_unknown_character_is_a_blank_glyph() {
        assert!(!glyph('\u{2603}').iter().any(|row| row.contains('1')));
    }

    #[test]
    fn a_chart_slide_rasterises_its_bars() {
        let theme = create_default_theme();
        let chart = crate::layouts::placeholder_chart();
        let slide = crate::layouts::create_chart_slide(&theme, &chart);
        let png = export_slide_to_png(&slide, 960).expect("png");
        assert!(png.len() > 1000, "the bars add pixels: {}", png.len());
    }

    #[test]
    fn text_is_rasterised_into_the_canvas() {
        let mut slide = crate::utils::create_blank_slide(&create_default_theme());
        slide.elements.push(text_element("HELLO", 20.0, 20.0, 24.0));
        let png = export_slide_to_png(&slide, 320).expect("png");
        assert!(png.len() > 500);
    }

    #[test]
    fn the_deck_export_yields_one_png_per_slide() {
        let presentation = crate::types::Presentation {
            id: "p".to_string(),
            name: "p".to_string(),
            owner_id: "o".to_string(),
            slides: vec![
                crate::utils::create_title_slide(&create_default_theme()),
                crate::utils::create_content_slide(&create_default_theme()),
            ],
            theme: create_default_theme(),
            created_at: chrono::Utc::now(),
            updated_at: chrono::Utc::now(),
            source_bucket: None,
            source_path: None,
            slide_size: None,
            classification: None,
        };
        let pages = export_deck_to_png(&presentation, 320).expect("pages");
        assert_eq!(pages.len(), 2);
        for page in pages {
            assert_eq!(&page[..8], b"\x89PNG\r\n\x1a\n");
        }
    }

    #[test]
    fn a_poster_rasterises_on_a_tall_print_page() {
        let theme = create_default_theme();
        let slide = crate::layouts::create_poster_slide(&theme);
        let png = export_slide_to_png(&slide, 640).expect("png");
        let width = u32::from_be_bytes([png[16], png[17], png[18], png[19]]);
        let height = u32::from_be_bytes([png[20], png[21], png[22], png[23]]);
        assert_eq!(width, 640);
        assert!(
            height > width,
            "the poster page is portrait: {width}x{height}"
        );
        let ratio = f64::from(height) / f64::from(width);
        assert!(
            (ratio - crate::layouts::A_SERIES_RATIO).abs() < 0.01,
            "the poster keeps the print ratio, got {ratio}"
        );
    }
