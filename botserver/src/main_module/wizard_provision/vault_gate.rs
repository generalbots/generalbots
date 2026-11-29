//! The wizard reports the local vault ready only once the server can use it:
//! unsealed and answering, with the server's scoped token stored in the
//! stack. An open port alone (what the component check accepts) is not that.

use botcorepkg::installer_vault::secret_store as secrets;
use botlib::security::SafeCommand;
use std::path::Path;
use std::time::{Duration, Instant};

/// Generous for a starved first run, still bounded.
pub(super) const SETUP_WAIT: Duration = Duration::from_secs(180);
const POLL: Duration = Duration::from_secs(2);
const STATUS_TIMEOUT: Duration = Duration::from_secs(15);

#[derive(Debug, PartialEq, Eq)]
pub(super) enum Verdict {
    Ready,
    Wait,
    Fail(String),
}

pub(super) fn verdict(token_stored: bool, unsealed: bool, waited: Duration, limit: Duration) -> Verdict {
    if token_stored && unsealed {
        return Verdict::Ready;
    }
    if waited < limit {
        return Verdict::Wait;
    }
    let missing = match (token_stored, unsealed) {
        (false, false) => "no server token is stored and the vault does not answer unsealed",
        (false, true) => "no server token is stored",
        _ => "the vault does not answer unsealed",
    };
    Verdict::Fail(format!(
        "Local vault did not finish its setup within {} seconds: {missing}. Open the log folder for details.",
        limit.as_secs()
    ))
}

fn token_stored() -> bool {
    secrets::read(secrets::VAULT_TOKEN_SECRET)
        .map(|token| !token.trim().is_empty())
        .unwrap_or(false)
}

/// `status` exits 0 only for an initialised, unsealed Vault that answered.
async fn unsealed(stack: &Path) -> bool {
    let program = botcorepkg::secrets_engine::cli_path(stack);
    let address = botcoresecrets::local_vault_addr();
    let ca_cert = stack.join("conf/system/certificates/ca/ca.crt");
    let command = SafeCommand::new(&program.to_string_lossy())
        .and_then(|c| c.env("VAULT_ADDR", address))
        .and_then(|c| {
            if ca_cert.is_file() {
                c.env("VAULT_CACERT", &ca_cert.to_string_lossy())
            } else {
                Ok(c)
            }
        })
        .and_then(|c| c.args(&["status", "-format=json"]));
    let command = match command {
        Ok(command) => command,
        Err(e) => {
            eprintln!("provision: cannot build the vault status check: {e}");
            return false;
        }
    };
    match tokio::time::timeout(STATUS_TIMEOUT, command.execute_async()).await {
        Ok(Ok(output)) => output.status.success(),
        _ => false,
    }
}

/// Waits, bounded, until the vault is usable; `waiting` is called once when
/// the first check is not yet satisfied.
pub(super) async fn confirm(stack: &Path, waiting: impl Fn()) -> Result<(), String> {
    let began = Instant::now();
    let mut announced = false;
    loop {
        let stored = token_stored();
        let open = unsealed(stack).await;
        match verdict(stored, open, began.elapsed(), SETUP_WAIT) {
            Verdict::Ready => return Ok(()),
            Verdict::Fail(reason) => return Err(reason),
            Verdict::Wait => {
                if !announced {
                    eprintln!("provision: vault setup not complete yet (token stored: {stored}, unsealed: {open})");
                    waiting();
                    announced = true;
                }
                tokio::time::sleep(POLL).await;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ready_needs_both_the_token_and_an_unsealed_vault() {
        let limit = SETUP_WAIT;
        assert_eq!(verdict(true, true, Duration::ZERO, limit), Verdict::Ready);
        assert_eq!(verdict(false, true, Duration::ZERO, limit), Verdict::Wait);
        assert_eq!(verdict(true, false, Duration::ZERO, limit), Verdict::Wait);
        assert_eq!(verdict(true, true, limit * 2, limit), Verdict::Ready);
    }

    #[test]
    fn the_wait_is_bounded_and_names_what_is_missing() {
        let limit = Duration::from_secs(180);
        match verdict(false, true, limit, limit) {
            Verdict::Fail(reason) => {
                assert!(reason.contains("within 180 seconds"), "{reason}");
                assert!(reason.contains("no server token is stored"), "{reason}");
            }
            other => panic!("expected a failure, got {other:?}"),
        }
        match verdict(true, false, limit, limit) {
            Verdict::Fail(reason) => assert!(reason.contains("does not answer unsealed"), "{reason}"),
            other => panic!("expected a failure, got {other:?}"),
        }
    }
}
