use super::*;
use std::cell::{Cell, RefCell};

/// A Vault that is standby for `standby_polls` health calls, sealed for
/// `sealed_polls` more, then active; token creation fails `create_failures`
/// times. Time only moves when the step pauses.
struct FakeVault {
    standby_polls: Cell<u32>,
    sealed_polls: Cell<u32>,
    create_failures: Cell<u32>,
    never_active: bool,
    corrupt_store: bool,
    clock: Cell<Duration>,
    stored: RefCell<Option<String>>,
    calls: RefCell<Vec<&'static str>>,
}

impl FakeVault {
    fn new() -> Self {
        Self {
            standby_polls: Cell::new(0),
            sealed_polls: Cell::new(0),
            create_failures: Cell::new(0),
            never_active: false,
            corrupt_store: false,
            clock: Cell::new(Duration::ZERO),
            stored: RefCell::new(None),
            calls: RefCell::new(Vec::new()),
        }
    }

    fn count(&self, call: &str) -> usize {
        self.calls.borrow().iter().filter(|c| **c == call).count()
    }
}

impl FirstTokenOps for FakeVault {
    fn health(&self) -> VaultHealth {
        self.calls.borrow_mut().push("health");
        if self.never_active {
            return VaultHealth::Standby;
        }
        if self.standby_polls.get() > 0 {
            self.standby_polls.set(self.standby_polls.get() - 1);
            return VaultHealth::Standby;
        }
        if self.sealed_polls.get() > 0 {
            self.sealed_polls.set(self.sealed_polls.get() - 1);
            return VaultHealth::Sealed;
        }
        VaultHealth::Active
    }

    fn unseal(&self) {
        self.calls.borrow_mut().push("unseal");
    }

    fn create_scoped(&self) -> Result<String, String> {
        self.calls.borrow_mut().push("create");
        if self.create_failures.get() > 0 {
            self.create_failures.set(self.create_failures.get() - 1);
            return Err("local node not active but active cluster node not found".to_string());
        }
        Ok("scoped-token".to_string())
    }

    fn store(&self, token: &str) -> Result<(), String> {
        self.calls.borrow_mut().push("store");
        let value = if self.corrupt_store { String::new() } else { token.to_string() };
        *self.stored.borrow_mut() = Some(value);
        Ok(())
    }

    fn stored(&self) -> Option<String> {
        self.stored.borrow().clone()
    }

    fn pause(&self, duration: Duration) {
        self.clock.set(self.clock.get() + duration);
    }

    fn elapsed(&self) -> Duration {
        self.clock.get()
    }
}

#[test]
fn health_codes_map_to_states() {
    assert_eq!(classify_health(Some(200)), VaultHealth::Active);
    assert_eq!(classify_health(Some(429)), VaultHealth::Standby);
    assert_eq!(classify_health(Some(503)), VaultHealth::Sealed);
    assert_eq!(classify_health(Some(501)), VaultHealth::Uninitialized);
    assert_eq!(classify_health(None), VaultHealth::NoAnswer);
    assert_eq!(classify_health(Some(0)), VaultHealth::NoAnswer);
}

#[test]
fn token_is_created_only_once_vault_is_active() {
    let vault = FakeVault::new();
    vault.standby_polls.set(9);
    let token = issue_first_token(&vault, Budget::FIRST_RUN);
    assert_eq!(token.as_deref(), Ok("scoped-token"));
    let calls = vault.calls.borrow();
    let first_create = calls.iter().position(|c| *c == "create");
    assert_eq!(first_create, Some(10), "ten health polls (nine standby) come before the token call");
    assert_eq!(vault.stored().as_deref(), Some("scoped-token"));
}

#[test]
fn a_sealed_vault_is_unsealed_again_before_the_token_call() {
    let vault = FakeVault::new();
    vault.sealed_polls.set(2);
    assert!(issue_first_token(&vault, Budget::FIRST_RUN).is_ok());
    assert_eq!(vault.count("unseal"), 2);
}

#[test]
fn a_failed_token_call_is_retried_and_stored_once() {
    let vault = FakeVault::new();
    vault.create_failures.set(3);
    assert!(issue_first_token(&vault, Budget::FIRST_RUN).is_ok());
    assert_eq!(vault.count("create"), 4);
    assert_eq!(vault.count("store"), 1);
}

#[test]
fn retries_are_bounded_and_the_error_names_the_step() {
    let vault = FakeVault::new();
    vault.create_failures.set(100);
    let error = issue_first_token(&vault, Budget::FIRST_RUN).err().unwrap_or_default();
    assert_eq!(vault.count("create"), Budget::FIRST_RUN.create_attempts as usize);
    assert_eq!(vault.count("store"), 0);
    assert!(error.starts_with("creating the server token failed 5 times"), "{error}");
    assert!(!error.contains("scoped-token"));
}

#[test]
fn a_vault_that_never_becomes_active_fails_within_the_budget() {
    let vault = FakeVault { never_active: true, ..FakeVault::new() };
    let budget = Budget::FIRST_RUN;
    let error = issue_first_token(&vault, budget).err().unwrap_or_default();
    assert!(error.contains("was not active after 240 seconds"), "{error}");
    assert!(error.contains("Standby"), "{error}");
    assert_eq!(vault.count("create"), 0);
    assert!(vault.elapsed() <= budget.active_wait + budget.poll);
}

#[test]
fn a_token_that_does_not_read_back_is_a_failure() {
    let vault = FakeVault { corrupt_store: true, ..FakeVault::new() };
    let error = issue_first_token(&vault, Budget::FIRST_RUN).err().unwrap_or_default();
    assert_eq!(error, "the stored server token does not read back");
}
