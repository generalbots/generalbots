//! The 28 credentials that used to be read from the environment (#3242).
//!
//! Each entry answers three questions for one old environment variable: which
//! Vault path owns the value, which field inside that path holds it, and which
//! part of the product reads it. [`crate::resolve`] is the only reader, so a
//! call site cannot "just" fall back to a process variable any more: the name
//! either resolves through this table or it does not resolve at all.
//!
//! The table is deliberately exhaustive and pinned. Adding a credential means
//! adding an entry here and to the provisioning story (`secret/gbo/*` seeds in
//! the installer, or an integrations connection record), never a new
//! `std::env::var` in a feature crate.
//!
//! Field names follow the Vault layout the installer already writes (see
//! `botcorepkg::installer_vault::seed_defaults`): `secret/gbo/drive::accesskey`,
//! `secret/gbo/tables::password`, `secret/gbo/encryption::master_key`, … A path
//! here is relative to the `secret/` mount, exactly like
//! [`SecretsManager::get_secret_strict`](crate::SecretsManager::get_secret_strict).

/// Which subsystem owns a credential. Used to group the per-group tests and to
/// tell an operator where a missing value belongs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SecretGroup {
    Tables,
    Drive,
    Email,
    Llm,
    Encryption,
    Directory,
    Meet,
    VectorDb,
    Alm,
    Stripe,
    Agent,
    App,
    Models,
    Security,
    Jwt,
    Research,
}

impl SecretGroup {
    /// Stable label, also used in the test report.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Tables => "tables",
            Self::Drive => "drive",
            Self::Email => "email",
            Self::Llm => "llm",
            Self::Encryption => "encryption",
            Self::Directory => "directory",
            Self::Meet => "meet",
            Self::VectorDb => "vectordb",
            Self::Alm => "alm",
            Self::Stripe => "stripe",
            Self::Agent => "agent",
            Self::App => "app",
            Self::Models => "models",
            Self::Security => "security",
            Self::Jwt => "jwt",
            Self::Research => "research",
        }
    }
}

/// One credential: the old environment name, its Vault home and its owner.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SecretSpec {
    /// Environment variable that used to carry the value; now only a label.
    pub name: &'static str,
    /// Vault path below the `secret/` mount, e.g. `gbo/encryption`.
    pub vault_path: &'static str,
    /// Field inside that path, e.g. `master_key`.
    pub vault_key: &'static str,
    pub group: SecretGroup,
    /// First-party crate that reads the value.
    pub owner: &'static str,
    /// One sentence: what breaks when the value is absent.
    pub missing_behaviour: &'static str,
}

/// The complete table. Order follows the issue text (#3242) so a reviewer can
/// diff it against the list without searching.
pub const SECRET_SPECS: [SecretSpec; 28] = [
    SecretSpec {
        name: "ACESTEP_API_KEY",
        vault_path: "gbo/system/models",
        vault_key: "acestep_api_key",
        group: SecretGroup::Models,
        owner: "botmodels",
        missing_behaviour: "ACE-Step music generation stays disabled",
    },
    SecretSpec {
        name: "ALM_TOKEN",
        vault_path: "gbo/alm",
        vault_key: "token",
        group: SecretGroup::Alm,
        owner: "botcoresecrets",
        missing_behaviour: "ALM deploys run unauthenticated and are refused",
    },
    SecretSpec {
        name: "AWS_SECRET_ACCESS_KEY",
        vault_path: "gbo/system/cloud",
        vault_key: "secret_key",
        group: SecretGroup::App,
        owner: "botchannels-core",
        missing_behaviour: "S3-compatible media upload is unavailable",
    },
    SecretSpec {
        name: "AWS_ACCESS_KEY_ID",
        vault_path: "gbo/system/cloud",
        vault_key: "access_key",
        group: SecretGroup::App,
        owner: "botchannels-core",
        missing_behaviour: "S3-compatible media upload is unavailable",
    },
    SecretSpec {
        name: "BOOTSTRAP_DB_PASSWORD",
        vault_path: "gbo/tables",
        vault_key: "password",
        group: SecretGroup::Tables,
        owner: "botcore (installer)",
        missing_behaviour: "the installer cannot create the database role",
    },
    SecretSpec {
        name: "BOTMODELS_API_KEY",
        vault_path: "gbo/system/models",
        vault_key: "api_key",
        group: SecretGroup::Models,
        owner: "botmeet",
        missing_behaviour: "transcription and media calls are refused by BotModels",
    },
    SecretSpec {
        name: "EVAL_LLM_KEY",
        vault_path: "gbo/llm",
        vault_key: "eval_key",
        group: SecretGroup::Llm,
        owner: "boteval (CI only)",
        missing_behaviour: "boteval cannot call a paid model (CI supplies it directly)",
    },
    SecretSpec {
        name: "FORGEJO_TOKEN",
        vault_path: "gbo/alm",
        vault_key: "token",
        group: SecretGroup::Alm,
        owner: "botcoresecrets",
        missing_behaviour: "ALM deploys run unauthenticated and are refused",
    },
    SecretSpec {
        name: "GB_AGENT_JWT_SECRET",
        vault_path: "gbo/jwt",
        vault_key: "secret",
        group: SecretGroup::Jwt,
        owner: "botagent",
        missing_behaviour: "agent bearer tokens are not signature-verified",
    },
    SecretSpec {
        name: "GB_API_KEY_HASH_PEPPER",
        vault_path: "gbo/agent",
        vault_key: "api_key_hash_pepper",
        group: SecretGroup::Agent,
        owner: "botagent",
        missing_behaviour: "org API-key hashes cannot be recomputed across restarts",
    },
    SecretSpec {
        name: "GB_GITHUB_TOKEN",
        vault_path: "gbo/system/app",
        vault_key: "github_token",
        group: SecretGroup::App,
        owner: "botapp (updater)",
        missing_behaviour: "the updater uses GitHub's anonymous rate limit",
    },
    SecretSpec {
        name: "GB_WIZARD_LLM_KEY",
        vault_path: "gbo/llm",
        vault_key: "openai_key",
        group: SecretGroup::Llm,
        owner: "botserver (wizard)",
        missing_behaviour: "the wizard stores an endpoint without a key",
    },
    SecretSpec {
        name: "INTERNAL_API_TOKEN",
        vault_path: "gbo/system/security",
        vault_key: "internal_token",
        group: SecretGroup::Security,
        owner: "botcoresecrets",
        missing_behaviour: "internal calls carry no X-Internal-Token and are refused",
    },
    SecretSpec {
        name: "JWT_SECRET",
        vault_path: "gbo/jwt",
        vault_key: "secret",
        group: SecretGroup::Jwt,
        owner: "botsecurity-core",
        missing_behaviour: "a random SaaS JWT secret is generated and persisted",
    },
    SecretSpec {
        name: "MAIL_OAUTH_STATE_SECRET",
        vault_path: "gbo/email",
        vault_key: "oauth_state_secret",
        group: SecretGroup::Email,
        owner: "botemail",
        missing_behaviour: "the mailbox consent flow refuses to start",
    },
    SecretSpec {
        name: "MAIL_PASS",
        vault_path: "gbo/email",
        vault_key: "smtp_password",
        group: SecretGroup::Email,
        owner: "botbasic_comms",
        missing_behaviour: "SMTP submission is unavailable",
    },
    SecretSpec {
        name: "MEET_TURN_SECRET",
        vault_path: "gbo/meet",
        vault_key: "turn_secret",
        group: SecretGroup::Meet,
        owner: "botmeet",
        missing_behaviour: "calls fall back to public STUN servers",
    },
    SecretSpec {
        name: "MESSAGE_ENCRYPTION_KEY",
        vault_path: "gbo/encryption",
        vault_key: "master_key",
        group: SecretGroup::Encryption,
        owner: "botsecurity-crypto",
        missing_behaviour:
            "an ephemeral key is used and stored messages become unreadable after a restart",
    },
    SecretSpec {
        name: "OPENAI_API_KEY",
        vault_path: "gbo/llm",
        vault_key: "openai_key",
        group: SecretGroup::Llm,
        owner: "botllm",
        missing_behaviour: "the configured provider answers 401",
    },
    SecretSpec {
        name: "OTTERIO_ACCESS_KEY",
        vault_path: "gbo/drive",
        vault_key: "accesskey",
        group: SecretGroup::Drive,
        owner: "botcore (config)",
        missing_behaviour: "Drive storage is unreachable",
    },
    SecretSpec {
        name: "OTTERIO_SECRET_KEY",
        vault_path: "gbo/drive",
        vault_key: "secret",
        group: SecretGroup::Drive,
        owner: "botcore (config)",
        missing_behaviour: "Drive storage is unreachable",
    },
    SecretSpec {
        name: "QDRANT_API_KEY",
        vault_path: "gbo/vectordb",
        vault_key: "api_key",
        group: SecretGroup::VectorDb,
        owner: "botqdrant",
        missing_behaviour: "vector search is refused by the data plane",
    },
    SecretSpec {
        name: "SCIM_TOKENS",
        vault_path: "gbo/directory",
        vault_key: "scim_tokens",
        group: SecretGroup::Directory,
        owner: "botcoredirectory",
        missing_behaviour: "SCIM provisioning requests are refused",
    },
    SecretSpec {
        name: "STRIPE_SECRET_KEY",
        vault_path: "gbo/stripe",
        vault_key: "secret_key",
        group: SecretGroup::Stripe,
        owner: "botserver (SaaS router)",
        missing_behaviour: "Stripe operations fail at runtime",
    },
    SecretSpec {
        name: "TINYFISH_API_KEY",
        vault_path: "gbo/research",
        vault_key: "tinyfish_api_key",
        group: SecretGroup::Research,
        owner: "botresearch",
        missing_behaviour: "the scraper chain runs as if TinyFish did not exist",
    },
    SecretSpec {
        name: "TURN_CREDENTIAL",
        vault_path: "gbo/meet",
        vault_key: "turn_credential",
        group: SecretGroup::Meet,
        owner: "botmeet",
        missing_behaviour: "ICE servers are advertised without a TURN credential",
    },
    SecretSpec {
        name: "VECTORDB_API_KEY",
        vault_path: "gbo/vectordb",
        vault_key: "api_key",
        group: SecretGroup::VectorDb,
        owner: "botqdrant",
        missing_behaviour: "vector search is refused by the data plane",
    },
    SecretSpec {
        name: "ZITADEL_CLIENT_SECRET",
        vault_path: "gbo/directory",
        vault_key: "client_secret",
        group: SecretGroup::Directory,
        owner: "botemail",
        missing_behaviour: "suite-backed mailboxes cannot refresh their token",
    },
];

/// The spec for an old environment name, or `None` for a name that is not a
/// credential of this contract. The `None` arm is what makes a stray
/// `GITHUB_PAT`-style read a test failure instead of a silent fallback.
pub fn spec(name: &str) -> Option<&'static SecretSpec> {
    SECRET_SPECS.iter().find(|spec| spec.name == name)
}

/// Every spec of one group, in table order.
pub fn specs_in_group(group: SecretGroup) -> impl Iterator<Item = &'static SecretSpec> {
    SECRET_SPECS.iter().filter(move |spec| spec.group == group)
}

/// The names of the contract, in table order.
pub fn secret_names() -> impl Iterator<Item = &'static str> {
    SECRET_SPECS.iter().map(|spec| spec.name)
}

#[cfg(test)]
#[path = "registry_tests.rs"]
mod tests;
