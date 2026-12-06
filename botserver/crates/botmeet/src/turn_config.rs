use serde_json::{json, Value};

#[derive(Debug, Clone)]
pub struct TurnConfig {
    pub turn_url: Option<String>,
    pub turn_username: Option<String>,
    pub turn_credential: Option<String>,
    pub stun_url: Option<String>,
}

impl TurnConfig {
    /// Resolves the static TURN endpoint handed to browsers.
    ///
    /// URL, username and STUN URL are settings; the credential is a secret and
    /// comes from Vault `secret/gbo/meet` field `turn_credential` (#3242). The
    /// old `TURN_CREDENTIAL` process variable is ignored: an unconfigured
    /// deployment advertises STUN only rather than shipping an unmanaged
    /// password.
    pub fn from_env() -> Self {
        Self {
            turn_url: std::env::var("TURN_URL").ok(),
            turn_username: std::env::var("TURN_USERNAME").ok(),
            turn_credential: turn_credential_from_vault(),
            stun_url: std::env::var("STUN_URL").ok(),
        }
    }
}

/// The static TURN credential, or `None` when Vault has none.
fn turn_credential_from_vault() -> Option<String> {
    match botcoresecrets::resolve_blocking("TURN_CREDENTIAL") {
        Ok(credential) => Some(credential),
        Err(e) => {
            log::debug!("{e}");
            None
        }
    }
}

pub fn generate_ice_servers(config: &TurnConfig) -> Value {
    let mut servers: Vec<Value> = Vec::new();

    if let Some(ref turn_url) = config.turn_url {
        if let (Some(ref user), Some(ref cred)) = (&config.turn_username, &config.turn_credential) {
            servers.push(json!({
                "urls": [
                    format!("{turn_url}?transport=udp"),
                    format!("{turn_url}?transport=tcp"),
                ],
                "username": user,
                "credential": cred,
            }));
        }
    }

    let stun = config
        .stun_url
        .as_deref()
        .unwrap_or("stun:stun.l.google.com:19302");
    servers.push(json!({
        "urls": [stun],
    }));

    json!({ "iceServers": servers })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_fallback_stun_only() {
        let config = TurnConfig::from_env();
        let value = generate_ice_servers(&config);
        let servers = value["iceServers"].as_array().unwrap();
        assert!(!servers.is_empty());
        assert!(servers.last().unwrap()["urls"][0]
            .as_str()
            .unwrap()
            .contains("stun"));
    }

    #[test]
    fn test_full_turn_config() {
        let config = TurnConfig {
            turn_url: Some("turn.example.com:3478".into()),
            turn_username: Some("user".into()),
            turn_credential: Some("pass".into()),
            stun_url: Some("stun:custom.stun.server:3478".into()),
        };
        let value = generate_ice_servers(&config);
        let servers = value["iceServers"].as_array().unwrap();
        assert_eq!(servers.len(), 2);
        assert!(servers[0]["username"].as_str().is_some());
    }
}
