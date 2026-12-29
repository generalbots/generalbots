use botslides_core::{process, MAX_MESSAGE_BYTES};
use serde_json::json;

#[test]
fn preserves_request_identity_and_never_reports_saved() -> Result<(), Box<dyn std::error::Error>> {
    let request = json!({"protocol":1,"request_id":"opaque-42","session_id":"deck-a",
        "revision":7,"sequence":3,"op":"capabilities","input":null});
    let reply: serde_json::Value =
        serde_json::from_slice(&process(&serde_json::to_vec(&request)?)?)?;
    for key in [
        "protocol",
        "request_id",
        "session_id",
        "revision",
        "sequence",
    ] {
        assert_eq!(reply[key], request[key]);
    }
    assert_eq!(reply["save"], "not-saved");
    assert_eq!(
        reply["output"],
        json!(["captions", "theme", "picture", "sections", "plan_section_membership"])
    );
    Ok(())
}

#[test]
fn refuses_oversize_malformed_and_old_protocol() {
    assert_eq!(
        process(&vec![b' '; MAX_MESSAGE_BYTES + 1]),
        Err("message-too-large".into())
    );
    assert_eq!(process(b"{"), Err("invalid-request".into()));
    let old = br#"{"protocol":0,"request_id":"a","session_id":"b","revision":0,"sequence":0,"op":"capabilities","input":null}"#;
    assert_eq!(process(old), Err("unsupported-protocol".into()));
}
