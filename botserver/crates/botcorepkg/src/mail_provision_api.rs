//! Management-API client of the tenant mail defaults (issue #3106).
//!
//! Stalwart keeps domains and accounts in its own store: they cannot be
//! declared in `config.toml`, so a fresh host has a running mail server with no
//! domain and no account to log in with. This module creates both through the
//! management API the pinned release documents (`POST /api/principal`), and is
//! deliberately idempotent:
//!
//! * the domain is created with `type = "domain"` and its own name;
//! * the service account is created with `type = "individual"`, the generated
//!   password and the `user` role — without that role the account authenticates
//!   but every protocol refuses it with `security.unauthorized`;
//! * a re-run that hits `fieldAlreadyExists` is logged at `info` and treated as
//!   success, so provisioning twice creates nothing twice.
//!
//! Every failure carries a reason an operator can act on: an unreachable API, a
//! rejected administrator password or an unexpected payload are reported, never
//! swallowed. No password or key ever reaches a log line.

use anyhow::{bail, Context, Result};
use log::info;
use std::error::Error;
use std::future::Future;
use std::time::{Duration, Instant};

use super::MailProvisionInputs;
use crate::stalwart_config::ADMIN_USER;

/// Timeout of one management API request.
pub const REQUEST_TIMEOUT: Duration = Duration::from_secs(10);

/// How long a just-started mail server is given to answer `/health`.
pub const READY_TIMEOUT: Duration = Duration::from_secs(20);

/// Delay between two `/health` probes.
const READY_POLL: Duration = Duration::from_millis(500);

/// Outcome of one provisioned object.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProvisionStatus {
    /// The object did not exist and was created by this run.
    Created,
    /// The object already existed; nothing was written.
    AlreadyPresent,
}

impl std::fmt::Display for ProvisionStatus {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Created => f.write_str("created"),
            Self::AlreadyPresent => f.write_str("already present"),
        }
    }
}

/// Administrator access to one mail server's management API.
#[derive(Clone)]
pub struct StalwartAdmin {
    base_url: String,
    user: String,
    secret: String,
}

impl StalwartAdmin {
    /// Build the client from the stack: the address comes from the inputs and
    /// the password from the generated `conf/email/admin.secret`.
    pub fn from_inputs(inputs: &MailProvisionInputs) -> Result<Self> {
        let path = inputs.admin_secret_path();
        let text = std::fs::read_to_string(&path).with_context(|| {
            format!(
                "read the mail administrator password {} (the mail service writes it on first start)",
                path.display()
            )
        })?;
        let secret = first_value(&text).ok_or_else(|| {
            anyhow::anyhow!(
                "the mail administrator password file {} is empty",
                path.display()
            )
        })?;
        Ok(Self::new(&inputs.admin_url, ADMIN_USER, &secret))
    }

    /// Build the client from explicit values (tests, container installs).
    #[must_use]
    pub fn new(base_url: &str, user: &str, secret: &str) -> Self {
        Self {
            base_url: base_url.trim().trim_end_matches('/').to_string(),
            user: user.to_string(),
            secret: secret.to_string(),
        }
    }

    /// Base URL every request is sent to.
    #[must_use]
    pub fn base_url(&self) -> &str {
        &self.base_url
    }

    /// Wait until `/health` answers, then return. The mail server is spawned by
    /// the installer, so the first start has to wait for the listener.
    pub fn wait_until_ready(&self, timeout: Duration) -> Result<()> {
        let client = self.client()?;
        let deadline = Instant::now() + timeout;
        let mut last = String::from("no response");
        loop {
            let url = format!("{}/health", self.base_url);
            match block_on(client.get(&url).send())? {
                Ok(response) if response.status().is_success() => return Ok(()),
                Ok(response) => last = format!("HTTP {}", response.status().as_u16()),
                Err(error) => last = transport_reason(&error),
            }
            if Instant::now() >= deadline {
                bail!(
                    "the Stalwart management API at {} is unreachable after {}s: {last}",
                    self.base_url,
                    timeout.as_secs()
                );
            }
            std::thread::sleep(READY_POLL);
        }
    }

    /// Create the tenant mail domain, or report that it is already there.
    pub fn ensure_domain(&self, domain: &str, description: &str) -> Result<ProvisionStatus> {
        let payload = serde_json::json!({
            "type": "domain",
            "name": domain,
            "description": description,
            "quota": 0,
            "secrets": [],
            "emails": [],
            "urls": [],
            "memberOf": [],
            "roles": [],
            "lists": [],
            "members": [],
            "enabledPermissions": [],
            "disabledPermissions": [],
            "externalMembers": [],
        });
        let status = self.post_principal(&payload)?;
        match status {
            ProvisionStatus::Created => info!("Created the tenant mail domain {domain}"),
            ProvisionStatus::AlreadyPresent => {
                info!("The tenant mail domain {domain} already exists")
            }
        }
        Ok(status)
    }

    /// Create the service account, or report that it is already there.
    ///
    /// The account gets the `user` role: Stalwart grants the protocol
    /// permissions (`authenticate`, `imap-*`, `smtp-*`) through that role, and
    /// an account without it is refused after a correct password.
    pub fn ensure_account(
        &self,
        address: &str,
        password: &str,
        description: &str,
    ) -> Result<ProvisionStatus> {
        if password.trim().is_empty() {
            bail!("refusing to create {address} with an empty password");
        }
        let existing = self.lookup_account(address)?;
        if existing {
            info!("The mail service account {address} already exists");
            return Ok(ProvisionStatus::AlreadyPresent);
        }
        let payload = serde_json::json!({
            "type": "individual",
            "name": address,
            "description": description,
            "quota": 0,
            "secrets": [password],
            "emails": [address],
            "urls": [],
            "memberOf": [],
            "roles": ["user"],
            "lists": [],
            "members": [],
            "enabledPermissions": [],
            "disabledPermissions": [],
            "externalMembers": [],
        });
        let status = self.post_principal(&payload)?;
        if status == ProvisionStatus::Created {
            info!("Created the tenant mail service account {address}");
        }
        Ok(status)
    }

    /// `true` when the principal already exists.
    fn lookup_account(&self, address: &str) -> Result<bool> {
        let client = self.client()?;
        let url = format!("{}/api/principal/{}", self.base_url, percent_encode(address));
        let (status, body) = match block_on(
            client
                .get(&url)
                .basic_auth(&self.user, Some(&self.secret))
                .send(),
        )? {
            Ok(response) => {
                let status = response.status();
                let body = block_on(response.text())?
                    .map_err(|error| anyhow::anyhow!("cannot read the answer of {url}: {error}"))?;
                (status, body)
            }
            Err(error) => {
                return Err(unreachable(&self.base_url, &error));
            }
        };
        if !status.is_success() {
            return Err(credentials_rejected_or_status(&self.base_url, status.as_u16()));
        }
        match classify(&body) {
            Ok(Some(_)) => Ok(true),
            Ok(None) => Ok(false),
            Err(error) => Err(error.context(format!("look up the principal {address}"))),
        }
    }

    fn post_principal(&self, payload: &serde_json::Value) -> Result<ProvisionStatus> {
        let client = self.client()?;
        let url = format!("{}/api/principal", self.base_url);
        let (status, body) = match block_on(
            client
                .post(&url)
                .basic_auth(&self.user, Some(&self.secret))
                .json(payload)
                .send(),
        )? {
            Ok(response) => {
                let status = response.status();
                let body = block_on(response.text())?
                    .map_err(|error| anyhow::anyhow!("cannot read the answer of {url}: {error}"))?;
                (status, body)
            }
            Err(error) => {
                return Err(unreachable(&self.base_url, &error));
            }
        };
        if status.as_u16() == 401 || status.as_u16() == 403 {
            return Err(credentials_rejected_or_status(&self.base_url, status.as_u16()));
        }
        if !status.is_success() {
            return Err(anyhow::anyhow!(
                "the Stalwart management API at {} answered HTTP {} for POST /api/principal: {}",
                self.base_url,
                status.as_u16(),
                truncate(&body)
            ));
        }
        match classify(&body)? {
            Some(result) => Ok(result),
            None => bail!(
                "the Stalwart management API at {} answered POST /api/principal with an unexpected payload: {}",
                self.base_url,
                truncate(&body)
            ),
        }
    }

    /// The API authenticates with the bootstrap administrator over loopback,
    /// where the generated listener presents its self-signed certificate until
    /// `register_secrets` installs the tenant one.
    fn client(&self) -> Result<reqwest::Client> {
        reqwest::Client::builder()
            .danger_accept_invalid_certs(true)
            .timeout(REQUEST_TIMEOUT)
            .build()
            .map_err(|error| anyhow::anyhow!("cannot build the mail administration client: {error}"))
    }
}

/// Classify a principal response without trusting the HTTP status, which the
/// API returns as `200` even for a conflict.
///
/// * `{"data": <id>}` -> the object was created;
/// * `{"error": "fieldAlreadyExists", ...}` -> it already existed;
/// * `{"error": "notFound"}` -> the lookup found nothing (`Ok(None)`).
pub fn classify(body: &str) -> Result<Option<ProvisionStatus>> {
    let value: serde_json::Value = serde_json::from_str(body)
        .map_err(|error| anyhow::anyhow!("the management API did not answer with JSON: {error}"))?;
    if let Some(error) = value.get("error").and_then(serde_json::Value::as_str) {
        return match error {
            "fieldAlreadyExists" => Ok(Some(ProvisionStatus::AlreadyPresent)),
            "notFound" => Ok(None),
            other => Err(anyhow::anyhow!(
                "the management API refused the object: {other}{}",
                value
                    .get("field")
                    .and_then(serde_json::Value::as_str)
                    .map(|field| format!(" (field {field})"))
                    .unwrap_or_default()
            )),
        };
    }
    if value.get("data").is_some() {
        return Ok(Some(ProvisionStatus::Created));
    }
    Ok(None)
}

/// Percent-encode a principal name for a path segment (`@` is not allowed).
#[must_use]
pub fn percent_encode(value: &str) -> String {
    let mut encoded = String::with_capacity(value.len());
    for byte in value.bytes() {
        let unreserved = byte.is_ascii_alphanumeric()
            || matches!(byte, b'-' | b'.' | b'_' | b'~');
        if unreserved {
            encoded.push(char::from(byte));
        } else {
            encoded.push_str(&format!("%{byte:02X}"));
        }
    }
    encoded
}

/// The first non-empty, non-comment line of a generated secret file.
fn first_value(text: &str) -> Option<String> {
    text.lines()
        .map(str::trim)
        .find(|line| !line.is_empty() && !line.starts_with('#'))
        .map(str::to_string)
}

fn truncate(body: &str) -> String {
    let trimmed = body.trim();
    if trimmed.chars().count() <= 200 {
        return trimmed.to_string();
    }
    trimmed.chars().take(200).collect::<String>() + "..."
}

fn unreachable(base_url: &str, error: &reqwest::Error) -> anyhow::Error {
    anyhow::anyhow!(
        "the Stalwart management API at {base_url} is unreachable: {}",
        transport_reason(error)
    )
}

fn transport_reason(error: &reqwest::Error) -> String {
    if error.is_timeout() {
        "the request timed out".to_string()
    } else if error.is_connect() {
        "connection refused or no listener".to_string()
    } else {
        error
            .source()
            .map(ToString::to_string)
            .unwrap_or_else(|| error.to_string())
    }
}

fn credentials_rejected_or_status(base_url: &str, status: u16) -> anyhow::Error {
    if status == 401 || status == 403 {
        anyhow::anyhow!(
            "the Stalwart administrator password in conf/email/admin.secret was rejected by {base_url}"
        )
    } else {
        anyhow::anyhow!("the Stalwart management API at {base_url} answered HTTP {status}")
    }
}

/// Run one request on a private current-thread runtime: the installer hooks are
/// synchronous, and this module must not require a running executor.
fn block_on<F>(future: F) -> Result<F::Output>
where
    F: Future,
{
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|error| anyhow::anyhow!("cannot start the mail provisioning runtime: {error}"))?;
    Ok(runtime.block_on(future))
}
