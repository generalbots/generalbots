//! Endpoint parsing and the loopback rule of the `llm` probe (#3165).

use super::*;

#[test]
fn a_url_is_split_into_the_endpoint_the_probe_connects_to() {
    assert_eq!(
        host_port("http://127.0.0.1:8081/v1/chat/completions", 8081),
        Some(("127.0.0.1".to_string(), 8081))
    );
    assert_eq!(
        host_port("https://api.example.test/v1", 443),
        Some(("api.example.test".to_string(), 443))
    );
    assert_eq!(
        host_port("http://user:secret@host.test:9000/x", 80),
        Some(("host.test".to_string(), 9000)),
        "credentials must never become part of the probe target"
    );
    assert_eq!(host_port("http://", 8081), None);
}

#[test]
fn only_the_engine_on_this_machine_is_probed_as_an_engine() {
    assert!(is_loopback("localhost"));
    assert!(is_loopback("127.0.0.1"));
    assert!(is_loopback("::1"));
    assert!(!is_loopback("10.1.2.3"));
    assert!(!is_loopback("models.internal"));
}
