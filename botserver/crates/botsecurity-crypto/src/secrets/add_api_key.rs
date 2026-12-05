use super::*;

impl SecretsStore {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn add_api_key(&mut self, name: impl Into<String>, key: ApiKey) {
        self.api_keys.insert(name.into(), key);
    }

    pub fn get_api_key(&self, name: &str) -> Option<&ApiKey> {
        self.api_keys.get(name)
    }

    pub fn remove_api_key(&mut self, name: &str) -> Option<ApiKey> {
        self.api_keys.remove(name)
    }

    pub fn set_database_credentials(&mut self, creds: DatabaseCredentials) {
        self.database_credentials = Some(creds);
    }

    pub fn database_credentials(&self) -> Option<&DatabaseCredentials> {
        self.database_credentials.as_ref()
    }

    pub fn set_jwt_secret(&mut self, secret: JwtSecret) {
        self.jwt_secret = Some(secret);
    }

    pub fn jwt_secret(&self) -> Option<&JwtSecret> {
        self.jwt_secret.as_ref()
    }

    pub fn add_custom_secret(&mut self, name: impl Into<String>, secret: impl Into<SecretString>) {
        self.custom_secrets.insert(name.into(), secret.into());
    }

    pub fn get_custom_secret(&self, name: &str) -> Option<&SecretString> {
        self.custom_secrets.get(name)
    }

    pub fn remove_custom_secret(&mut self, name: &str) -> Option<SecretString> {
        self.custom_secrets.remove(name)
    }

    pub fn clear(&mut self) {
        self.api_keys.clear();
        self.database_credentials = None;
        self.jwt_secret = None;
        self.custom_secrets.clear();
    }
}
impl fmt::Debug for SecretsStore {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SecretsStore")
            .field("api_keys_count", &self.api_keys.len())
            .field("has_database_credentials", &self.database_credentials.is_some())
            .field("has_jwt_secret", &self.jwt_secret.is_some())
            .field("custom_secrets_count", &self.custom_secrets.len())
            .finish()
    }
}
#[inline(never)]
pub(super) fn zeroize_string(s: &mut String) {
    // Overwrite with zeros using safe code
    let len = s.len();
    s.clear();
    s.reserve(len);
    for _ in 0..len {
        s.push('\0');
    }
    s.clear();
}
#[inline(never)]
pub(super) fn zeroize_bytes(v: &mut Vec<u8>) {
    // Overwrite with zeros using safe code
    for byte in v.iter_mut() {
        *byte = 0;
    }
    v.clear();
}
pub fn redact_sensitive_data(text: &str) -> String {
    let mut result = text.to_string();
    for (re, replacement) in masking_rules() {
        result = re.replace_all(&result, *replacement).to_string();
    }
    result
}

/// The masking rules, compiled once per process instead of once per call
/// (#1493). A pattern that fails to compile (impossible for the literals
/// below) is logged and dropped rather than aborting the server (#1368).
fn masking_rules() -> &'static [(regex::Regex, &'static str)] {
    static RULES: std::sync::OnceLock<Vec<(regex::Regex, &'static str)>> =
        std::sync::OnceLock::new();

    const PATTERNS: [(&str, &str); 6] = [
        (r"(?i)password[=:]\s*\S+", "password=[REDACTED]"),
        (r"(?i)api[_-]?key[=:]\s*\S+", "api_key=[REDACTED]"),
        (r"(?i)token[=:]\s*\S+", "token=[REDACTED]"),
        (r"(?i)secret[=:]\s*\S+", "secret=[REDACTED]"),
        (r"(?i)Bearer\s+\S+", "Bearer [REDACTED]"),
        (r"(?i)Basic\s+\S+", "Basic [REDACTED]"),
    ];

    RULES.get_or_init(|| {
        PATTERNS
            .iter()
            // `cached_re!` declares a `static` inside the expansion, so calling
            // it in a loop would compile only the first pattern and reuse it for
            // every rule. These are compiled once for the whole process here.
            .filter_map(|(pattern, replacement)| {
                crate::re_cache::compile(*pattern).map(|re| (re, *replacement))
            })
            .collect()
    })
}

/// Words that make a configuration key a credential.
///
/// Substring matching is deliberate: providers spell the same credential
/// `api_key`, `apikey`, `ApiKey`. That breadth also catches names that are not
/// credentials (`run-max-tokens` is a run limit), so the exceptions are pinned
/// in [`super::config_key_registry`] instead of being special-cased inline.
const SENSITIVE_KEY_WORDS: [&str; 12] = [
    "password",
    "passwd",
    "secret",
    "token",
    "api_key",
    "apikey",
    "auth",
    "credential",
    "private",
    "key",
    "cert",
    "certificate",
];

/// Does the key contain one of [`SENSITIVE_KEY_WORDS`], ignoring the pinned
/// non-credential exceptions? Used to validate the registry itself (#3234).
pub(crate) fn matches_sensitive_word(key: &str) -> bool {
    let lower = key.to_lowercase();
    SENSITIVE_KEY_WORDS.iter().any(|kw| lower.contains(kw))
}

/// A configuration key whose value is a credential (or a pinned exception).
///
/// `true` routes reads/writes to Vault and makes the `config.csv` compatibility
/// shim refuse the key, because secrets must never land in the database or in a
/// versioned file. Keys pinned as non-credential exceptions in
/// [`super::config_key_registry`] are `false`.
pub fn is_sensitive_key(key: &str) -> bool {
    if super::config_key_registry::is_non_credential_exception(key) {
        return false;
    }
    matches_sensitive_word(key)
}
