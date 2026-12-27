    use super::{be_u32, validate_png, wants_front_page};

    fn png_bytes(width: u32, height: u32) -> Vec<u8> {
        let mut bytes = vec![0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a];
        bytes.extend_from_slice(&13u32.to_be_bytes());
        bytes.extend_from_slice(b"IHDR");
        bytes.extend_from_slice(&width.to_be_bytes());
        bytes.extend_from_slice(&height.to_be_bytes());
        bytes.extend_from_slice(&[8, 6, 0, 0, 0]);
        bytes.extend_from_slice(&[0, 0, 0, 0]);
        bytes
    }

    #[test]
    fn the_uat_turn_is_recognised() {
        assert!(wants_front_page(
            "Me dá as capas dos jornais brasil247 e o globo foto"
        ));
        assert!(wants_front_page("manda a capa do O Globo de hoje"));
        assert!(wants_front_page("qual a front page do Brasil 247?"));
    }

    #[test]
    fn ordinary_questions_are_not_captured() {
        for turn in [
            "Notícias do Lula",
            "o que o O Globo publicou hoje?",
            "resuma as manchetes do Estadão",
            "capa do meu relatório financeiro",
        ] {
            assert!(!wants_front_page(turn), "unexpected capture: {turn}");
        }
    }

    #[test]
    fn a_real_capture_passes_and_a_placeholder_does_not() {
        let page = png_bytes(1280, 720);
        assert!(validate_png(page).is_ok());
        // A 120x60 logo is not a front page.
        assert!(validate_png(png_bytes(120, 60)).is_err());
        // An empty or non-PNG body is never the answer.
        assert!(validate_png(Vec::new()).is_err());
        assert!(validate_png(b"<html>denied</html>".to_vec()).is_err());
    }

    #[test]
    fn short_slices_do_not_panic() {
        assert_eq!(be_u32(&[1, 2], 0), 0);
        assert_eq!(be_u32(&[0, 0, 1, 0], 0), 256);
    }
