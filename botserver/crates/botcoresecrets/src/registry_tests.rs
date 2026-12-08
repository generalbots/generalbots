//! Proof that the #3242 table is what the issue asked for, and that a value in
//! the environment cannot influence resolution for any entry.

use super::{secret_names, spec, specs_in_group, SecretGroup, SecretSpec, SECRET_SPECS};
use crate::resolve::{resolve_from, SecretError};
use std::collections::{HashMap, HashSet};

/// The 28 names, verbatim from issue #3242.
const ISSUE_NAMES: [&str; 28] = [
    "ACESTEP_API_KEY",
    "ALM_TOKEN",
    "AWS_SECRET_ACCESS_KEY",
    "AWS_ACCESS_KEY_ID",
    "BOOTSTRAP_DB_PASSWORD",
    "BOTMODELS_API_KEY",
    "EVAL_LLM_KEY",
    "FORGEJO_TOKEN",
    "GB_AGENT_JWT_SECRET",
    "GB_API_KEY_HASH_PEPPER",
    "GB_GITHUB_TOKEN",
    "GB_WIZARD_LLM_KEY",
    "INTERNAL_API_TOKEN",
    "JWT_SECRET",
    "MAIL_OAUTH_STATE_SECRET",
    "MAIL_PASS",
    "MEET_TURN_SECRET",
    "MESSAGE_ENCRYPTION_KEY",
    "OPENAI_API_KEY",
    "OTTERIO_ACCESS_KEY",
    "OTTERIO_SECRET_KEY",
    "QDRANT_API_KEY",
    "SCIM_TOKENS",
    "STRIPE_SECRET_KEY",
    "TINYFISH_API_KEY",
    "TURN_CREDENTIAL",
    "VECTORDB_API_KEY",
    "ZITADEL_CLIENT_SECRET",
];

const ALL_GROUPS: [SecretGroup; 16] = [
    SecretGroup::Tables,
    SecretGroup::Drive,
    SecretGroup::Email,
    SecretGroup::Llm,
    SecretGroup::Encryption,
    SecretGroup::Directory,
    SecretGroup::Meet,
    SecretGroup::VectorDb,
    SecretGroup::Alm,
    SecretGroup::Stripe,
    SecretGroup::Agent,
    SecretGroup::App,
    SecretGroup::Models,
    SecretGroup::Security,
    SecretGroup::Jwt,
    SecretGroup::Research,
];

/// A value shaped like a real credential, so "ignored" and "not leaked" are
/// checked with something a human would recognise as a secret.
fn secret_shaped(prefix: &str) -> String {
    format!("{prefix}0123456789abcdefghijklmnopqrstuvwxyz")
}

#[test]
fn the_table_is_exactly_the_28_names_of_the_issue() {
    let registered: HashSet<&str> = secret_names().collect();
    let expected: HashSet<&str> = ISSUE_NAMES.iter().copied().collect();
    assert_eq!(SECRET_SPECS.len(), 28, "the contract is 28 credentials");
    let missing: Vec<&&str> = expected.difference(&registered).collect();
    let extra: Vec<&&str> = registered.difference(&expected).collect();
    assert!(missing.is_empty(), "registered table lost: {missing:?}");
    assert!(extra.is_empty(), "registered table gained: {extra:?}");
}

#[test]
fn every_entry_points_at_a_secret_mount_path_and_a_key() {
    let mut names = HashSet::new();
    for spec in &SECRET_SPECS {
        assert!(names.insert(spec.name), "duplicate name: {}", spec.name);
        assert!(
            spec.vault_path.starts_with("gbo/"),
            "{}: path must be below the secret mount, got {}",
            spec.name,
            spec.vault_path
        );
        assert!(
            !spec.vault_path.starts_with("secret/"),
            "{}: the mount name is supplied by the reader, not the path",
            spec.name
        );
        assert!(
            !spec.vault_key.is_empty() && !spec.vault_key.contains(char::is_whitespace),
            "{}: invalid Vault key '{}'",
            spec.name,
            spec.vault_key
        );
        assert!(
            !spec.owner.is_empty(),
            "{}: an entry must name the crate that reads it",
            spec.name
        );
        assert!(
            !spec.missing_behaviour.is_empty(),
            "{}: the failure behaviour must be documented",
            spec.name
        );
    }
}

/// A value present in Vault is returned; the same value present only in the
/// environment is not, and the failure names the Vault location.
#[test]
fn a_vault_value_wins_and_an_environment_only_value_is_ignored() {
    for spec in &SECRET_SPECS {
        let SpecFixture {
            env_value,
            vault_value,
        } = SpecFixture::arm(spec);

        let from_vault = resolve_from(spec.name, |path| {
            let mut fields = HashMap::new();
            fields.insert(spec.vault_key.to_string(), vault_value.clone());
            assert_eq!(path, spec.vault_path, "{}: wrong path read", spec.name);
            Ok(fields)
        })
        .unwrap_or_else(|e| panic!("{} should resolve from Vault: {e}", spec.name));
        assert_eq!(from_vault, vault_value, "{}: Vault value lost", spec.name);

        let env_only = resolve_from(spec.name, |_| Ok(HashMap::new()))
            .expect_err(&format!("{} resolved without Vault", spec.name));
        assert!(
            matches!(env_only, SecretError::NotConfigured { .. }),
            "{}: expected NotConfigured, got {env_only:?}",
            spec.name
        );
        assert!(
            !env_only.to_string().contains(&env_value),
            "leaked the env value"
        );
        assert!(
            !env_only.to_string().contains(&vault_value),
            "leaked a Vault value"
        );
    }
}

/// The failure text is the operator's instruction: path + key, never a value.
#[test]
fn the_failure_names_the_path_and_the_key_but_no_value() {
    for spec in &SECRET_SPECS {
        let SpecFixture {
            env_value,
            vault_value,
        } = SpecFixture::arm(spec);
        let error = resolve_from(spec.name, |_| Ok(HashMap::new()))
            .expect_err("an empty Vault map cannot resolve a credential");
        let message = error.to_string();
        assert!(
            message.contains(spec.vault_path),
            "{}: message lost the path: {message}",
            spec.name
        );
        assert!(
            message.contains(spec.vault_key),
            "{}: message lost the key: {message}",
            spec.name
        );
        for leaked in [&env_value, &vault_value] {
            assert!(
                !message.contains(leaked.as_str()),
                "{}: message contains a value",
                spec.name
            );
        }
        assert!(
            !message.contains("sk_live_") && !message.contains("ghp_"),
            "{}: message looks like it carries a credential",
            spec.name
        );
    }
}

/// One spec, with the environment armed and a distinct Vault value ready.
struct SpecFixture {
    env_value: String,
    vault_value: String,
}

impl SpecFixture {
    fn arm(spec: &'static SecretSpec) -> Self {
        let env_value = secret_shaped("sk_live_env_");
        let vault_value = secret_shaped("ghp_vault_");
        std::env::set_var(spec.name, &env_value);
        Self {
            env_value,
            vault_value,
        }
    }
}

#[test]
fn every_group_has_an_entry_and_resolves_from_its_own_path() {
    for group in ALL_GROUPS {
        let entries: Vec<&'static SecretSpec> = specs_in_group(group).collect();
        assert!(
            !entries.is_empty(),
            "group {} owns no entry of the contract",
            group.as_str()
        );
        for spec in entries {
            assert_eq!(spec.group, group);
            let value = resolve_from(spec.name, |path| {
                assert_eq!(path, spec.vault_path);
                Ok(HashMap::from([(
                    spec.vault_key.to_string(),
                    "vault-owned".to_string(),
                )]))
            })
            .unwrap_or_else(|e| panic!("{}: {e}", spec.name));
            assert_eq!(value, "vault-owned");
        }
    }
}

#[test]
fn two_environment_aliases_of_one_credential_share_a_single_vault_home() {
    for (alias, canonical) in [
        ("FORGEJO_TOKEN", "ALM_TOKEN"),
        ("GB_AGENT_JWT_SECRET", "JWT_SECRET"),
        ("QDRANT_API_KEY", "VECTORDB_API_KEY"),
    ] {
        let alias_spec = spec(alias).unwrap_or_else(|| panic!("{alias} is registered"));
        let canonical_spec = spec(canonical).unwrap_or_else(|| panic!("{canonical} is registered"));
        assert_eq!(alias_spec.vault_path, canonical_spec.vault_path);
        assert_eq!(alias_spec.vault_key, canonical_spec.vault_key);
    }
}

#[test]
fn a_name_outside_the_contract_is_refused_rather_than_resolved() {
    let error = resolve_from("GITHUB_PAT", |_| Ok(HashMap::new()))
        .expect_err("an unregistered name must not resolve");
    assert!(matches!(error, SecretError::UnknownName { .. }));
    assert!(error.to_string().contains("GITHUB_PAT"));
}
