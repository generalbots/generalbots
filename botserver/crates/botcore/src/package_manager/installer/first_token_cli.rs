//! The local Vault behind the first-run token step
//! (`botcorepkg::installer_vault::first_token`). The root token is passed only
//! to the CLI calls that need it and is never logged.

use super::*;
use botcorepkg::installer_vault::first_token::{classify_health, FirstTokenOps, VaultHealth};
use botcorepkg::installer_vault::secret_store as secrets;
use std::time::{Duration, Instant};

pub(super) struct FirstTokenCli<'a> {
    pub pm: &'a PackageManager,
    pub addr: &'a str,
    pub root_token: &'a str,
    pub ca_cert: &'a std::path::Path,
    pub bin: &'a std::path::Path,
    pub began: Instant,
}

/// The status code `curl -w '%{http_code}'` printed, quotes and all.
pub(super) fn parse_status(text: &str) -> Option<u16> {
    text.trim()
        .trim_matches(|c| c == '\'' || c == '"')
        .parse::<u16>()
        .ok()
        .filter(|code| *code > 0)
}

impl FirstTokenOps for FirstTokenCli<'_> {
    fn health(&self) -> VaultHealth {
        let sink = if cfg!(windows) { "NUL" } else { "/dev/null" };
        let check = format!(
            "curl -sk --connect-timeout 2 --max-time 5 -o {sink} -w '%{{http_code}}' {}/v1/sys/health",
            self.addr
        );
        let status = safe_sh_command(&check)
            .and_then(|output| parse_status(&String::from_utf8_lossy(&output.stdout)));
        classify_health(status)
    }

    fn unseal(&self) {
        if let Err(e) = self.pm.unseal_vault(self.bin, self.addr) {
            warn!("Unsealing the vault again failed: {e}");
        }
    }

    fn create_scoped(&self) -> std::result::Result<String, String> {
        secrets::create_scoped_token(self.addr, self.root_token, self.ca_cert, self.bin)
            .map_err(|e| e.to_string())
    }

    fn store(&self, token: &str) -> std::result::Result<(), String> {
        secrets::write(secrets::VAULT_TOKEN_SECRET, token)
            .map(|_| ())
            .map_err(|e| format!("storing the server token: {e}"))
    }

    fn stored(&self) -> Option<String> {
        secrets::read(secrets::VAULT_TOKEN_SECRET).ok()
    }

    fn pause(&self, duration: Duration) {
        std::thread::sleep(duration);
    }

    fn elapsed(&self) -> Duration {
        self.began.elapsed()
    }
}

#[cfg(test)]
mod tests {
    use super::parse_status;

    #[test]
    fn curl_status_is_read_with_or_without_shell_quotes() {
        assert_eq!(parse_status("429"), Some(429));
        assert_eq!(parse_status("'200'\r\n"), Some(200));
        assert_eq!(parse_status("\"503\""), Some(503));
        assert_eq!(parse_status("'000'"), None);
        assert_eq!(parse_status(""), None);
    }
}
