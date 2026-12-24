    use super::CollabMessage;

    /// #3012 — the exact frame `collab.js::send` emits (epoch-millis
    /// `timestamp`) must deserialize, or the server drops every
    /// cursor/selection/typing/edit message without a word.
    #[test]
    fn the_browser_collab_frame_deserializes() {
        let frame = r##"{"msg_type":"cursor","doc_id":"d9816ebc","user_id":"u-1",
            "user_name":"Eric","user_color":"#F7DC6F","timestamp":1796125408089,
            "position":12,"length":0}"##;
        let msg: CollabMessage = match serde_json::from_str(frame) {
            Ok(msg) => msg,
            Err(error) => panic!("the browser frame must deserialize: {error}"),
        };
        assert_eq!(msg.msg_type, "cursor");
        assert_eq!(msg.doc_id, "d9816ebc");
        assert_eq!(msg.position, Some(12));
        assert_eq!(msg.timestamp.timestamp_millis(), 1796125408089);
    }

    #[test]
    fn a_legacy_rfc3339_frame_still_deserializes() {
        let frame = r##"{"msg_type":"hello","doc_id":"d-1","user_id":"u",
            "user_name":"n","user_color":"#fff","timestamp":"2026-11-29T12:00:00Z"}"##;
        let msg: CollabMessage = match serde_json::from_str(frame) {
            Ok(msg) => msg,
            Err(error) => panic!("the legacy frame must deserialize: {error}"),
        };
        assert_eq!(msg.timestamp.to_rfc3339(), "2026-11-29T12:00:00+00:00");
    }
