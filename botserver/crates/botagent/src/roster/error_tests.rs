//! The typed refusal shape shared by the API and the chat hook (#3089).

use super::error::RosterError;

#[test]
fn refusal_serializes_as_a_code_plus_detail() {
    let refusal = RosterError::UnknownAgent {
        handle: "carol".to_string(),
    };
    let encoded = match serde_json::to_value(&refusal) {
        Ok(encoded) => encoded,
        Err(error) => panic!("refusal should encode: {error}"),
    };
    assert_eq!(
        encoded.get("code").and_then(|value| value.as_str()),
        Some("unknown_agent")
    );
    assert_eq!(
        encoded.get("handle").and_then(|value| value.as_str()),
        Some("carol")
    );
    assert_eq!(refusal.handle(), Some("carol"));
    assert_eq!(refusal.http_status(), 404);
}

#[test]
fn every_refusal_maps_to_an_http_status() {
    assert_eq!(
        RosterError::AgentDisabled {
            handle: "ana".to_string()
        }
        .http_status(),
        400
    );
    assert_eq!(
        RosterError::DuplicateName {
            handle: "ana".to_string()
        }
        .http_status(),
        409
    );
    assert_eq!(RosterError::OwnerMismatch.http_status(), 403);
    assert_eq!(
        RosterError::OutOfOrder {
            expected: 1,
            got: 2
        }
        .http_status(),
        409
    );
    assert_eq!(RosterError::RosterFull { max: 64 }.code(), "roster_full");
}

#[test]
fn storage_error_maps_to_a_server_error() {
    let refusal = RosterError::Storage {
        detail: "connection refused".to_string(),
    };
    assert_eq!(refusal.http_status(), 500);
    assert_eq!(refusal.code(), "storage");
    assert!(refusal.to_string().contains("storage failed"));
}
