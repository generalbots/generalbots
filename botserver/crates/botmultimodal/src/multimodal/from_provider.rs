use super::*;

/// Credential of the local BotModels pythonbox when Vault has none: the stack
/// ships it listening with this fixed key (`speech.py`/`config.py` default).
const DEFAULT_LOCAL_KEY: &str = "starter";

impl BotModelsConfig {
    /// Settings → Media owns the on/off switch; nothing else is a bot setting
    /// (#3238).
    ///
    /// The endpoint is the loopback service the installer provisions
    /// (`register_botmodels`, `botcore::config::botmodels_base_url`) and the
    /// credential is the installation-wide Vault secret
    /// (`gbo/system/models` field `api_key`). Before this change a bot could
    /// point a second, hand-written instance somewhere else through
    /// `config.csv`, which is exactly the drift the epic removes: one stack,
    /// one BotModels.
    pub fn from_provider(provider: &dyn ConfigProvider, bot_id: &Uuid) -> Self {
        // A missing setting means on: the installer provisions the service and
        // every other BotModels caller defaults to enabled (#1911). The switch
        // is off only when Settings → Media says so.
        let enabled = match provider.get_config(bot_id, BOTMODELS_ENABLED_KEY, None) {
            Some(value) if !value.trim().is_empty() => value.trim().eq_ignore_ascii_case("true"),
            _ => true,
        };

        let base = botcore::config::botmodels_base_url();
        let (host, port, use_https) = endpoint_parts(&base, botcore::config::botmodels_port());

        Self {
            enabled,
            host,
            port,
            api_key: vault_api_key(),
            use_https,
        }
    }

    pub fn base_url(&self) -> String {
        let protocol = if self.use_https { "https" } else { "http" };
        format!("{}://{}:{}", protocol, self.host, self.port)
    }
}

/// Split the provisioned endpoint into the parts the client builds URLs from.
///
/// Pure, so the installer format is pinned by a test: a bare `host`,
/// `host:port`, or a full URL all resolve to `(host, port, https)`.
pub(crate) fn endpoint_parts(base: &str, default_port: u16) -> (String, u16, bool) {
    let trimmed = base.trim().trim_end_matches('/');
    let parsed = match reqwest::Url::parse(trimmed) {
        Ok(parsed) => parsed,
        Err(err) => {
            log::warn!("BotModels endpoint {trimmed:?} is not a URL ({err}); using 127.0.0.1:{default_port}");
            return ("127.0.0.1".to_string(), default_port, false);
        }
    };
    if !matches!(parsed.scheme(), "http" | "https") {
        log::warn!(
            "BotModels endpoint {trimmed:?} has scheme {:?}; only http/https are used",
            parsed.scheme()
        );
    }
    let use_https = parsed.scheme().eq_ignore_ascii_case("https");
    let host = match parsed.host_str() {
        Some(host) if !host.is_empty() => host.to_string(),
        _ => "127.0.0.1".to_string(),
    };
    (host, parsed.port().unwrap_or(default_port), use_https)
}

/// The installation-wide BotModels credential (#3242): Vault only.
fn vault_api_key() -> String {
    match botcoresecrets::resolve_blocking(BOTMODELS_API_KEY) {
        Ok(key) if !key.trim().is_empty() => key,
        Ok(_) => DEFAULT_LOCAL_KEY.to_string(),
        Err(err) => {
            log::debug!("{err}");
            DEFAULT_LOCAL_KEY.to_string()
        }
    }
}

#[cfg(test)]
#[path = "from_provider_tests.rs"]
mod from_provider_tests;
