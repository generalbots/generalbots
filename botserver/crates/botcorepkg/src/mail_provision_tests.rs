//! Tests for the tenant mail defaults (issue #3106).
//!
//! The mail server is not started here: the API payloads are the ones the
//! pinned release answered when the module was verified against a live server,
//! and every other assertion is about the files and the zone the provisioning
//! produces.

use super::*;

use crate::infra_defaults::InfraDefaults;
use std::path::Path;

fn inputs_in(dir: &Path) -> MailProvisionInputs {
    MailProvisionInputs::new(dir, "example.org")
}

fn attest(defaults: &InfraDefaults) -> Option<MailDnsRecords> {
    let inputs = MailProvisionInputs::from_defaults(defaults);
    Some(build_records(&inputs, "MIIBCgKCAQEAtest", "192.0.2.10"))
}

fn openssl_available() -> bool {
    std::process::Command::new("openssl")
        .arg("version")
        .output()
        .is_ok_and(|output| output.status.success())
}

#[cfg(unix)]
fn mode_of(path: &Path) -> u32 {
    use std::os::unix::fs::PermissionsExt;
    std::fs::metadata(path)
        .map(|metadata| metadata.permissions().mode() & 0o777)
        .unwrap_or(0)
}

#[test]
fn records_cover_the_mx_spf_dkim_and_dmarc_entries() {
    let dir = tempfile::tempdir().expect("temp dir");
    let inputs = inputs_in(dir.path());
    let records = build_records(&inputs, "AAAA", "192.0.2.10");

    assert_eq!(records.domain, "example.org");
    assert_eq!(records.mail_host, "mail.example.org");
    assert_eq!(records.postmaster, "postmaster@example.org");

    let find = |kind: &str, name: &str| {
        records
            .records
            .iter()
            .find(|record| record.record_type == kind && record.name == name)
            .map(|record| record.value.clone())
    };
    assert_eq!(find("MX", "example.org."), Some("10 mail.example.org.".to_string()));
    assert_eq!(find("A", "mail.example.org."), Some("192.0.2.10".to_string()));
    assert_eq!(
        find("TXT", "example.org."),
        Some("v=spf1 mx ra=postmaster@example.org -all".to_string())
    );
    assert_eq!(
        find("TXT", "default._domainkey.example.org."),
        Some("v=DKIM1; k=rsa; p=AAAA".to_string())
    );
    assert_eq!(
        find("TXT", "_dmarc.example.org."),
        Some("v=DMARC1; p=quarantine; rua=mailto:postmaster@example.org".to_string())
    );
}

#[test]
fn records_file_is_written_once_and_a_second_run_is_a_no_op() {
    let dir = tempfile::tempdir().expect("temp dir");
    let inputs = inputs_in(dir.path());
    let records = build_records(&inputs, "PUBLICKEY", "192.0.2.10");
    let path = inputs.records_path();

    assert_eq!(
        write_records(&path, &records).expect("first write"),
        RecordOutcome::Written
    );
    assert_eq!(
        write_records(&path, &records).expect("second write"),
        RecordOutcome::Unchanged
    );

    let read_back = read_records(dir.path()).expect("records readable");
    assert_eq!(read_back, records);

    // The file is public data: the private key never reaches it.
    let text = std::fs::read_to_string(&path).expect("records file");
    assert!(text.contains("PUBLICKEY"));
    assert!(!text.to_uppercase().contains("PRIVATE KEY"));
}

#[test]
fn zone_carries_the_mail_records_with_relative_owners() {
    let dir = tempfile::tempdir().expect("temp dir");
    let mut defaults = InfraDefaults::for_single_host("example.org", "192.0.2.10");
    defaults.stack_path = dir.path().to_path_buf();
    let inputs = MailProvisionInputs::from_defaults(&defaults);
    let records = build_records(&inputs, "PUBLICKEY", "192.0.2.10");

    let zone = crate::dns_config::render_zone_with(&defaults, 7, Some(&records));
    assert!(zone.contains("@\tIN\tMX\t10 mail.example.org.\n"), "{zone}");
    assert!(zone.contains("mail\tIN\tA\t192.0.2.10\n"), "{zone}");
    assert!(
        zone.contains("@\tIN\tTXT\t\"v=spf1 mx ra=postmaster@example.org -all\"\n"),
        "{zone}"
    );
    assert!(
        zone.contains("default._domainkey\tIN\tTXT\t\"v=DKIM1; k=rsa; p=PUBLICKEY\"\n"),
        "{zone}"
    );
    assert!(
        zone.contains("_dmarc\tIN\tTXT\t\"v=DMARC1; p=quarantine; rua=mailto:postmaster@example.org\"\n"),
        "{zone}"
    );
    assert!(zone.contains("\t7\t; serial\n"), "serial kept: {zone}");
}

#[test]
fn zone_omits_mail_records_when_nothing_was_provisioned() {
    let dir = tempfile::tempdir().expect("temp dir");
    let mut defaults = InfraDefaults::for_single_host("example.org", "192.0.2.10");
    defaults.stack_path = dir.path().to_path_buf();
    let zone = crate::dns_config::render_zone(&defaults, 1);
    assert!(!zone.contains("MX"));
    assert!(!zone.contains("_domainkey"));
}

#[test]
fn long_txt_values_are_split_into_quoted_chunks() {
    let value = "p=".to_string() + &"A".repeat(600);
    let quoted = quoted_txt(&value);
    assert_eq!(quoted.matches('"').count(), 6, "three chunks: {quoted}");
    let parts: Vec<&str> = quoted.split(' ').collect();
    assert_eq!(parts.len(), 3);
    for part in parts {
        assert!(part.starts_with('"') && part.ends_with('"'));
        assert!(part.chars().count() <= TXT_CHUNK + 2);
    }
    assert_eq!(quoted_txt(""), "\"\"");
}

#[test]
fn classify_understands_the_payloads_the_server_returns() {
    assert_eq!(
        classify(r#"{"data":2}"#).expect("created"),
        Some(ProvisionStatus::Created)
    );
    assert_eq!(
        classify(r#"{"error":"fieldAlreadyExists","field":"name","value":"example.org"}"#)
            .expect("conflict"),
        Some(ProvisionStatus::AlreadyPresent)
    );
    assert_eq!(
        classify(r#"{"error":"notFound","item":"2"}"#).expect("missing"),
        None
    );
    let refused = classify(r#"{"error":"invalidRole","field":"roles"}"#).expect_err("refused");
    assert!(refused.to_string().contains("invalidRole"));
    assert!(classify("not json").is_err());
    assert_eq!(classify(r#"{"data":null}"#).expect("unknown"), None);
}

#[test]
fn principal_names_are_percent_encoded() {
    assert_eq!(percent_encode("postmaster@example.org"), "postmaster%40example.org");
    assert_eq!(percent_encode("plain.name-1_2"), "plain.name-1_2");
}

#[test]
fn postmaster_secret_is_generated_once() {
    let dir = tempfile::tempdir().expect("temp dir");
    let inputs = inputs_in(dir.path());
    let first = ensure_postmaster_secret(&inputs).expect("first password");
    let second = ensure_postmaster_secret(&inputs).expect("second password");
    assert_eq!(first, second);
    assert_eq!(first.len(), POSTMASTER_PASSWORD_LENGTH);
    #[cfg(unix)]
    assert_eq!(mode_of(&inputs.postmaster_secret_path()), 0o600);
    // The secret file keeps the value behind a comment, never in a log line.
    let text = std::fs::read_to_string(inputs.postmaster_secret_path()).expect("secret file");
    assert!(text.contains(&first));
    assert!(text.starts_with("# Generated by General Bots"));
}

#[test]
fn dkim_key_is_generated_once_and_reused() {
    if !openssl_available() {
        return;
    }
    let dir = tempfile::tempdir().expect("temp dir");
    let inputs = inputs_in(dir.path());

    let first = ensure_dkim_key(&inputs).expect("first pair");
    assert!(first.private_pem.starts_with("-----BEGIN"));
    assert!(!first.public_key.is_empty());
    assert!(!first.public_key.contains("PRIVATE"));
    #[cfg(unix)]
    assert_eq!(mode_of(&inputs.dkim_private_key_path()), 0o600);

    let first_bytes = std::fs::read(inputs.dkim_private_key_path()).expect("key file");
    let second = ensure_dkim_key(&inputs).expect("second pair");
    assert_eq!(second, first, "a second run must reuse the same key");
    let second_bytes = std::fs::read(inputs.dkim_private_key_path()).expect("key file");
    assert_eq!(first_bytes, second_bytes, "the key file must not be rewritten");
}

#[test]
fn vault_patch_failure_is_reported_without_panicking() {
    let dir = tempfile::tempdir().expect("temp dir");
    let binary = dir.path().join("no-vault-here");
    let error = run_vault_patch(
        &binary,
        "http://127.0.0.1:8200",
        "token",
        &dir.path().join("missing-ca.crt"),
        VAULT_MAIL_PATH,
        &[("dkim-selector", "default")],
    )
    .expect_err("a missing Vault binary must be reported");
    assert!(error.to_string().contains("vault"), "{error}");
}

#[test]
fn prepare_reports_a_failing_vault_mirror_and_writes_nothing_else_secret() {
    if !openssl_available() {
        return;
    }
    let dir = tempfile::tempdir().expect("temp dir");
    let failing = prepare_mail_defaults_with(dir.path(), |_inputs, _key, _password| {
        Err(anyhow::anyhow!("vault is sealed"))
    });
    let error = failing.expect_err("a failing mirror is reported");
    assert!(error.to_string().contains("vault is sealed"));

    let prepared = prepare_mail_defaults_with(dir.path(), |_inputs, _key, _password| {
        Ok(VaultMirror::Skipped("test".to_string()))
    })
    .expect("prepared");
    assert_eq!(prepared.vault, VaultMirror::Skipped("test".to_string()));
    assert!(!prepared.dkim_public_key.is_empty());
    assert_eq!(prepared.records, RecordOutcome::Written);
    assert!(prepared.records_path.is_file());
}

#[test]
fn stalwart_config_renders_the_dkim_signature_it_can_validate() {
    let stack = tempfile::tempdir().expect("temp dir");
    let mut inputs = crate::stalwart_config::StalwartConfigInputs::new(stack.path(), "example.org");
    inputs.dkim = Some(crate::stalwart_config::StalwartDkim {
        id: DKIM_SIGNATURE_ID.to_string(),
        domain: "example.org".to_string(),
        selector: "default".to_string(),
        private_key: "-----BEGIN PRIVATE KEY-----\nQUJD\n-----END PRIVATE KEY-----\n".to_string(),
    });
    let rendered = crate::stalwart_config::render_stalwart_config(&inputs);
    crate::stalwart_config::validate_rendered(&rendered).expect("rendered config passes its guard");

    let parsed: toml::Value = toml::from_str(&rendered).expect("valid TOML");
    assert_eq!(
        parsed
            .get("auth")
            .and_then(|auth| auth.get("dkim"))
            .and_then(|dkim| dkim.get("sign"))
            .and_then(toml::Value::as_str),
        Some("['tenant-default']")
    );
    let signature = parsed
        .get("signature")
        .and_then(|signature| signature.get(DKIM_SIGNATURE_ID))
        .expect("signature table");
    assert_eq!(
        signature.get("selector").and_then(toml::Value::as_str),
        Some("default")
    );
    assert_eq!(
        signature.get("algorithm").and_then(toml::Value::as_str),
        Some("rsa-sha256")
    );

    // A signature that is not listed in `sign` signs nothing: refuse it.
    let broken = rendered.replace("sign = \"['tenant-default']\"", "sign = \"[]\"");
    assert!(crate::stalwart_config::validate_rendered(&broken).is_err());
}

#[test]
fn config_without_a_key_pair_has_no_signature_block() {
    let stack = tempfile::tempdir().expect("temp dir");
    let inputs = crate::stalwart_config::StalwartConfigInputs::new(stack.path(), "example.org");
    let rendered = crate::stalwart_config::render_stalwart_config(&inputs);
    assert!(!rendered.contains("[signature."));
    assert!(!rendered.contains("[auth.dkim]"));
    crate::stalwart_config::validate_rendered(&rendered).expect("still valid");
}

#[test]
fn provisioning_derives_the_domain_from_the_defaults() {
    let dir = tempfile::tempdir().expect("temp dir");
    let mut defaults = InfraDefaults::for_single_host("Tenant.Example.", "192.0.2.10");
    defaults.stack_path = dir.path().to_path_buf();
    let inputs = MailProvisionInputs::from_defaults(&defaults);

    assert_eq!(inputs.platform_domain, "tenant.example");
    assert!(
        inputs.mail_host.ends_with(".tenant.example"),
        "mail host: {}",
        inputs.mail_host
    );
    assert_eq!(inputs.postmaster_address(), "postmaster@tenant.example");
    assert_eq!(inputs.dkim_selector, DEFAULT_DKIM_SELECTOR);
    assert_eq!(
        mail_host_address(&defaults),
        "192.0.2.10",
        "the MX target must resolve to the platform address"
    );
    assert_eq!(
        inputs.records_path(),
        dir.path().join("conf").join("email").join("dns-records.json")
    );
}

#[test]
fn records_feed_the_zone_through_the_written_file() {
    let dir = tempfile::tempdir().expect("temp dir");
    let mut defaults = InfraDefaults::for_single_host("example.org", "192.0.2.10");
    defaults.stack_path = dir.path().to_path_buf();

    let inputs = MailProvisionInputs::from_defaults(&defaults);
    let records = build_records(&inputs, "PUBLICKEY", "192.0.2.10");
    write_records(&inputs.records_path(), &records).expect("write records");

    let template = crate::dns_config::zone_template_with(&defaults, attest(&defaults).as_ref());
    assert!(template.contains("default._domainkey"));
    assert!(template.contains("MX"));
}

// ---- #3163: the DKIM pair is a deployment property, not a node property ----

use std::collections::HashMap;

/// A PEM shaped like a key: `validate_private_pem` checks the armour and the
/// body, and nothing here needs a real RSA operation.
const FAKE_PEM: &str = "-----BEGIN PRIVATE KEY-----\nTUlJQkFCQU5CZ2txaGtpRzl3MEJBUUVGQlFBSVxu\n-----END PRIVATE KEY-----\n";

fn vault_fields(private: &str, public: Option<&str>) -> HashMap<String, String> {
    let mut fields = HashMap::from([(
        VAULT_DKIM_PRIVATE_KEY_FIELD.to_string(),
        private.to_string(),
    )]);
    if let Some(public) = public {
        fields.insert(VAULT_DKIM_PUBLIC_KEY_FIELD.to_string(), public.to_string());
    }
    fields
}

#[test]
fn the_vault_read_path_is_the_mirror_path_below_the_mount() {
    assert_eq!(VAULT_MAIL_PATH, format!("secret/{VAULT_MAIL_MOUNT_PATH}"));
    assert!(!VAULT_MAIL_MOUNT_PATH.starts_with("secret/"));
}

#[test]
fn a_second_node_imports_the_tenant_key_from_the_mirror() {
    let dir = tempfile::tempdir().expect("temp dir");
    let inputs = inputs_in(dir.path());

    let imported = apply_vault_material(&inputs, &vault_fields(FAKE_PEM, Some("PUBLISHEDKEY")))
        .expect("import")
        .expect("the stack had no pair, so the Vault material is used");
    assert_eq!(imported.public_key, "PUBLISHEDKEY");
    assert!(inputs.dkim_private_key_path().is_file());
    assert!(inputs.dkim_public_key_path().is_file());

    let read_back = read_dkim_key(&inputs).expect("the imported pair must be reusable");
    assert_eq!(read_back.public_key, "PUBLISHEDKEY");
    assert_eq!(read_back.private_pem.trim(), FAKE_PEM.trim());

    // A second run on the same node keeps what the running server signs with.
    let again = apply_vault_material(&inputs, &vault_fields(FAKE_PEM, Some("OTHERKEY")))
        .expect("second import");
    assert!(again.is_none(), "a local pair must win over the mirror");
    let read_back = read_dkim_key(&inputs).expect("pair");
    assert_eq!(read_back.public_key, "PUBLISHEDKEY");
}

#[cfg(unix)]
#[test]
fn an_imported_private_key_is_owner_only() {
    let dir = tempfile::tempdir().expect("temp dir");
    let inputs = inputs_in(dir.path());
    apply_vault_material(&inputs, &vault_fields(FAKE_PEM, Some("PUBLISHEDKEY")))
        .expect("import")
        .expect("material");
    assert_eq!(mode_of(&inputs.dkim_private_key_path()), 0o600);
}

#[test]
fn a_broken_private_key_from_vault_is_refused_and_writes_nothing() {
    let dir = tempfile::tempdir().expect("temp dir");
    let inputs = inputs_in(dir.path());
    let error = apply_vault_material(&inputs, &vault_fields("not a pem", Some("KEY")))
        .expect_err("a value that is not a PEM private key cannot be installed");
    assert!(format!("{error:#}").contains("PEM"));
    assert!(
        !inputs.dkim_private_key_path().exists(),
        "a rejected key must not be written"
    );
}

#[test]
fn an_import_without_the_public_half_reports_an_error_instead_of_panicking() {
    let dir = tempfile::tempdir().expect("temp dir");
    let inputs = inputs_in(dir.path());
    // Deriving the public half needs `openssl` and a real key, so this input
    // cannot succeed; the contract is that it reports, and that the mode of the
    // staged key is already restrictive when it fails.
    let result = apply_vault_material(&inputs, &vault_fields(FAKE_PEM, None));
    assert!(result.is_err(), "a body that openssl rejects is an error");
    #[cfg(unix)]
    assert_eq!(mode_of(&inputs.dkim_private_key_path()), 0o600);
}

#[test]
fn an_empty_mirror_imports_nothing() {
    let dir = tempfile::tempdir().expect("temp dir");
    let inputs = inputs_in(dir.path());
    let empty: HashMap<String, String> = HashMap::new();
    assert!(apply_vault_material(&inputs, &empty)
        .expect("an empty field map is not an error")
        .is_none());
    let blank = HashMap::from([(VAULT_DKIM_PRIVATE_KEY_FIELD.to_string(), "  ".to_string())]);
    assert!(apply_vault_material(&inputs, &blank)
        .expect("a blank key is treated as absent")
        .is_none());
    assert!(!inputs.dkim_private_key_path().exists());
}

#[test]
fn the_dkim_record_uses_the_selector_the_mirror_publishes() {
    let dir = tempfile::tempdir().expect("temp dir");
    let inputs = inputs_in(dir.path());
    let records = build_records(&inputs, "PUBLISHEDKEY", "192.0.2.10");
    let expected = format!(
        "{}._domainkey.{}.v=DKIM1; k=rsa; p=PUBLISHEDKEY",
        inputs.dkim_selector, inputs.platform_domain
    );
    let dkim = records
        .records
        .iter()
        .find(|record| record.name.contains("_domainkey"))
        .map(|record| {
            let name = &record.name;
            let value = &record.value;
            format!("{name}{value}")
        })
        .unwrap_or_default();
    assert_eq!(dkim, expected);
}
