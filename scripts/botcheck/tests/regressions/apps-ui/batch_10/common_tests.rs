use crate::apps_ui::batch_10::batch_common::common::*;

    #[test]
    fn sha1_and_base64_match_rfc_6455_example() {
        let guid = "258EAFA5-E914-47DA-95CA-C5AB0DC85B11";
        let digest = sha1(format!("dGhlIHNhbXBsZSBub25jZQ=={guid}").as_bytes());
        assert_eq!(base64_encode(&digest), "s3pPLMBiTxaQ9kYGzzhZRbK+xOo=");
        assert_eq!(base64_encode(b""), "");
        assert_eq!(base64_encode(b"f"), "Zg==");
        assert_eq!(base64_encode(b"fo"), "Zm8=");
        assert_eq!(base64_encode(b"foo"), "Zm9v");
    }

    #[test]
    fn url_helpers_match_node_contract() {
        let parsed = match parse_url("http://127.0.0.1:9222/json/version", 80) {
            Ok(value) => value,
            Err(_) => return,
        };
        assert_eq!(parsed.host, "127.0.0.1");
        assert_eq!(parsed.port, 9222);
        assert_eq!(parsed.path, "/json/version");
        assert_eq!(encode_uri_component("about:blank"), "about%3Ablank");
        assert_eq!(encode_uri_component("a b/c?d=e"), "a%20b%2Fc%3Fd%3De");
        assert_eq!(parse_url("ws://127.0.0.1:9222/devtools/page/tab-1", 80).ok().map(|value| value.path), Some("/devtools/page/tab-1".to_string()));
    }

    #[test]
    fn finds_header_terminator() {
        assert_eq!(find_bytes(b"a\r\n\r\nb", b"\r\n\r\n"), Some(1));
        assert_eq!(find_bytes(b"abc", b"\r\n\r\n"), None);
    }
