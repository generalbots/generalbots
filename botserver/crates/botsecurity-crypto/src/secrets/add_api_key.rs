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
/// Matching is **whole word**, not substring: [`key_words`] splits the key on
/// every non-alphanumeric character and at camelCase boundaries, and a word must
/// equal one of the entries below. That one decision covers the spellings
/// providers use — `llm-key`, `api_key`, `APIKey`, `apiKey` — without listing
/// them, and keeps the rule narrow enough to be correct.
///
/// Substring matching is deliberately **not** used: it cannot separate a
/// credential from a quantity. `run-max-tokens` is a run budget, not a token,
/// and a substring rule makes that key permanently unsettable through
/// `config.csv` (issue #3234) while no exception list is needed at all. The
/// consequence is explicit: a plural or a compound is not the credential word —
/// `tokens`, `keyboard`, `tokenizer` are plain settings, `token`/`key` are
/// credentials. `apikey` is listed on its own because providers spell that
/// credential with no separator. Plurals that are credential *nouns* with no
/// quantity meaning (`credentials`, `authorization`) stay listed.
const SENSITIVE_KEY_WORDS: [&str; 13] = [
    "password",
    "passwd",
    "secret",
    "token",
    "apikey",
    "auth",
    "authorization",
    "credential",
    "credentials",
    "private",
    "key",
    "cert",
    "certificate",
];

/// Split `key` into lower-case words at every non-alphanumeric character and at
/// a lower-case-to-upper-case transition (`apiKey` → `api`, `key`).
///
/// The split ignores separators, so the same rule covers `api_key`, `api-key`
/// and `API_KEY`. Digits stay inside their word (`s3_key` → `s3`, `key`).
fn key_words(key: &str) -> Vec<String> {
    let mut words = Vec::new();
    let mut current = String::new();
    let mut previous_was_lower_or_digit = false;
    for character in key.chars() {
        if !character.is_alphanumeric() {
            if !current.is_empty() {
                words.push(current.to_lowercase());
                current.clear();
            }
            previous_was_lower_or_digit = false;
            continue;
        }
        if character.is_uppercase() && previous_was_lower_or_digit {
            words.push(current.to_lowercase());
            current.clear();
        }
        previous_was_lower_or_digit = character.is_lowercase() || character.is_numeric();
        current.push(character);
    }
    if !current.is_empty() {
        words.push(current.to_lowercase());
    }
    words
}

/// Does `key` contain a whole word from [`SENSITIVE_KEY_WORDS`]?
///
/// This is the single matching rule behind [`is_sensitive_key`]; the pinned
/// table in [`super::config_key_registry`] records a key's owner and reason, it
/// never adds a second vote (#3234).
pub(crate) fn matches_sensitive_word(key: &str) -> bool {
    key_words(key)
        .iter()
        .any(|word| SENSITIVE_KEY_WORDS.contains(&word.as_str()))
}

/// A configuration key whose value is a credential.
///
/// `true` routes reads/writes to Vault and makes the `config.csv` compatibility
/// shim refuse the key, because secrets must never land in the database or in a
/// versioned file. The answer comes only from the credential-word list above:
/// `run-max-tokens` needs no exception because `tokens` is not the credential
/// word `token`, and [`super::config_key_registry`] documents that key as plain
/// instead of exempting it. This is the only place the decision is made — every
/// caller (Vault routing, the pinned registry, the `config.csv` shim, the
/// integrations connection writer) asks this function.
pub fn is_sensitive_key(key: &str) -> bool {
    matches_sensitive_word(key)
}
