//! Secrets never reach the wizard draft file (`.wizard-draft.json`).
//!
//! The page saves its whole state so an interrupted setup can resume. The
//! administrator password, the model API key and the services' client
//! secrets are blanked on every write, whatever the page sent, so an older
//! page cannot leave them on disk; a resumed page generates or asks for them
//! again, and the setup takes them from its request, never from this file.
//! The draft is deleted once the setup has completed.

use log::warn;
use serde_json::Value;

/// Key names (compared without case) whose values are secrets.
const SECRET_KEYS: &[&str] = &[
    "password",
    "api_key",
    "apikey",
    "key",
    "openai_key",
    "client_secret",
    "secret",
    "token",
    "access_token",
    "refresh_token",
];

/// Key name endings that also mark a secret (`admin_password`, ...).
const SECRET_SUFFIXES: &[&str] = &["_password", "_secret", "_token", "_api_key"];

fn is_secret_key(key: &str) -> bool {
    let lower = key.to_ascii_lowercase();
    SECRET_KEYS.contains(&lower.as_str())
        || SECRET_SUFFIXES.iter().any(|suffix| lower.ends_with(suffix))
}

/// Blanks every secret value in the draft, at any depth. The keys stay, as
/// empty strings, because the page reads them as strings on resume.
pub(crate) fn strip_secrets(value: &mut Value) {
    match value {
        Value::Object(map) => {
            for (key, entry) in map.iter_mut() {
                if is_secret_key(key) {
                    *entry = Value::String(String::new());
                } else {
                    strip_secrets(entry);
                }
            }
        }
        Value::Array(items) => items.iter_mut().for_each(strip_secrets),
        _ => {}
    }
}

/// Deletes the draft after a completed setup; a missing draft is fine.
pub(crate) fn remove_draft() {
    match std::fs::remove_file(super::draft_path()) {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => warn!("wizard: could not delete the setup draft: {e}"),
    }
}

#[cfg(test)]
mod tests {
    use super::{is_secret_key, strip_secrets};
    use serde_json::json;

    #[test]
    fn the_admin_password_model_key_and_client_secrets_are_blanked() {
        let mut draft = json!({
            "admin": { "email": "admin@localhost", "password": "S3cret!", "user_id": "u-1" },
            "model": { "mode": "own_key", "endpoint": "https://x", "model": "m", "api_key": "sk-1" },
            "services": { "google": { "client_id": "id-1", "client_secret": "cs-1" } },
            "workspace": { "path": "C:/w" },
            "network": { "mode": "offline" },
        });
        strip_secrets(&mut draft);
        assert_eq!(draft["admin"]["password"], "");
        assert_eq!(draft["model"]["api_key"], "");
        assert_eq!(draft["services"]["google"]["client_secret"], "");
        assert_eq!(draft["admin"]["email"], "admin@localhost");
        assert_eq!(draft["admin"]["user_id"], "u-1");
        assert_eq!(draft["model"]["endpoint"], "https://x");
        assert_eq!(draft["services"]["google"]["client_id"], "id-1");
        assert_eq!(draft["workspace"]["path"], "C:/w");
        assert_eq!(draft["network"]["mode"], "offline");
        assert!(!draft.to_string().contains("S3cret!"));
        assert!(!draft.to_string().contains("sk-1"));
        assert!(!draft.to_string().contains("cs-1"));
    }

    #[test]
    fn secrets_inside_arrays_and_non_string_values_are_blanked() {
        let mut draft = json!({ "list": [ { "Password": 1234 }, { "token": { "a": "b" } } ] });
        strip_secrets(&mut draft);
        assert_eq!(draft["list"][0]["Password"], "");
        assert_eq!(draft["list"][1]["token"], "");
    }

    #[test]
    fn secret_names_are_recognised_without_catching_ordinary_ones() {
        for name in ["password", "admin_password", "API_KEY", "client_secret", "refresh_token", "openai_key"] {
            assert!(is_secret_key(name), "{name} must be a secret");
        }
        for name in ["email", "client_id", "user_id", "mode", "model", "endpoint", "accent", "keyboard"] {
            assert!(!is_secret_key(name), "{name} is not a secret");
        }
    }
}
