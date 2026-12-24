    use super::*;
    use serde_json::json;

    fn digest(salt: &str, password: &str) -> String {
        use sha2::{Digest, Sha256};
        let mut hasher = Sha256::new();
        hasher.update(salt.as_bytes());
        hasher.update(password.as_bytes());
        format!("{:x}", hasher.finalize())
    }

    fn legacy(salt: &str, password: &str) -> serde_json::Value {
        json!({
            "email": "admin@example.com",
            "password_salt": salt,
            "password_hash": digest(salt, password),
            "user_id": "12345",
        })
    }

    #[test]
    fn argon2id_phc_verifies_without_migration() {
        let phc = argon2_phc("correct horse").expect("hash");
        assert!(phc.starts_with("$argon2id$"));
        assert_eq!(verify_admin_hash("correct horse", "", &phc), (true, false));
        assert_eq!(verify_admin_hash("wrong", "", &phc), (false, false));
        assert_eq!(
            verify_admin_hash("correct horse", "", "$argon2id$broken"),
            (false, false)
        );
        // The wizard still writes password_salt alongside the PHC; it must be
        // ignored in favour of the salt embedded in the PHC string.
        let credentials = json!({
            "email": "Admin@Example.com",
            "password_salt": "stale-salt",
            "password_hash": phc,
            "user_id": "12345",
        });
        assert_eq!(
            credentials_authorize(&credentials, "admin@example.com", "correct horse"),
            (true, false)
        );
        assert_eq!(
            credentials_authorize(&credentials, "admin@example.com", "wrong"),
            (false, false)
        );
    }

    #[test]
    fn legacy_sha256_verifies_once_and_flags_migration() {
        let credentials = legacy("wizard-salt", "pw");
        assert_eq!(
            credentials_authorize(&credentials, "ADMIN@EXAMPLE.COM", "pw"),
            (true, true)
        );
        assert_eq!(
            credentials_authorize(&credentials, "admin@example.com", "wrong"),
            (false, true)
        );
        assert_eq!(
            credentials_authorize(&credentials, "other@example.com", "pw"),
            (false, false)
        );
    }

    #[test]
    fn plaintext_password_field_is_never_accepted() {
        let credentials = json!({
            "email": "admin@example.com",
            "password": "dev",
            "user_id": "12345",
        });
        assert_eq!(
            credentials_authorize(&credentials, "admin@example.com", "dev"),
            (false, false)
        );
        // #2759 — no hardcoded admin@localhost/dev bootstrap survives.
        let dev_bootstrap = json!({
            "email": "admin@localhost",
            "password": "dev",
            "user_id": "12345",
        });
        assert_eq!(
            credentials_authorize(&dev_bootstrap, "admin@localhost", "dev"),
            (false, false)
        );
    }

    #[test]
    fn migration_rewrites_legacy_record_as_argon2id_phc() {
        let dir = std::env::temp_dir().join(format!("gb-admin-migrate-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("temp dir");
        let path = dir.join("admin-credentials.json");
        let credentials = legacy("wizard-salt", "legacy-password");
        let raw = serde_json::to_string_pretty(&credentials).expect("json");
        std::fs::write(&path, &raw).expect("write");
        migrate_admin_credential(&path, &credentials, "legacy-password");
        let migrated: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&path).expect("read")).expect("parse");
        assert!(migrated
            .get("password_hash")
            .and_then(|v| v.as_str())
            .expect("hash")
            .starts_with("$argon2id$"));
        assert!(migrated.get("password_salt").is_none());
        assert_eq!(
            migrated.get("user_id").and_then(|v| v.as_str()),
            Some("12345")
        );
        assert!(credentials_authorize(&migrated, "admin@example.com", "legacy-password").0);
        assert!(!credentials_authorize(&migrated, "admin@example.com", "wrong").0);
        std::fs::remove_dir_all(&dir).expect("cleanup");
    }
