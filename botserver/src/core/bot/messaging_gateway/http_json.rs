//! The generic JSON transport (#3094).
//!
//! One JSON POST per turn, described entirely by the platform's
//! [`SendContract`]: where the chat id, the text and the thread id go, how the
//! request authenticates, and which literal fields the API always requires.
//! Every credential is read from Vault per bot at delivery time, so the
//! transport holds no secret of its own.
//!
//! The URL and body builders below are free functions on purpose: they are the
//! part of the transport that can be tested without a network, and the adapter
//! only adds the credential lookup around them.

use async_trait::async_trait;
use serde_json::{Map, Value};
use uuid::Uuid;

use super::adapter::{AuthStyle, DeliveryOutcome, GatewayAdapter, SendContract};
use super::platform::PlatformProfile;
use super::turn::OutboundTurn;

pub struct HttpJsonAdapter {
    profile: &'static PlatformProfile,
    bot_id: Uuid,
    contract: SendContract,
    credentials: super::credentials::ChannelCredentialReader,
    client: reqwest::Client,
}

impl HttpJsonAdapter {
    /// An adapter for one bot on one platform.
    ///
    /// A platform the roster does not know gets the gateway's unknown profile,
    /// whose credential list is empty: the adapter then reports the missing
    /// credential instead of sending to an address nobody configured.
    pub fn new(
        platform: &str,
        bot_id: Uuid,
        contract: SendContract,
        pool: botcore::shared::utils::DbPool,
    ) -> Self {
        let profile = super::roster::platform(platform).unwrap_or(&super::roster::UNKNOWN_PLATFORM);
        Self {
            profile,
            bot_id,
            contract,
            credentials: super::credentials::ChannelCredentialReader::new(pool),
            client: reqwest::Client::new(),
        }
    }

    /// The token the transport authenticates with, or `None` when Vault holds
    /// no credential for the bot.
    fn token(&self) -> Option<String> {
        self.credential(&self.contract.token_field)
    }

    /// One credential by its contract-relative field name.
    fn credential(&self, field: &str) -> Option<String> {
        if field.is_empty() {
            return None;
        }
        let key = self.profile.credential_field(field);
        self.credentials.read(&self.bot_id, &key)
    }

    /// The literal body values of this contract, with every `{field}`
    /// placeholder resolved from Vault.
    fn literals(&self) -> Vec<(String, String)> {
        self.contract
            .const_fields
            .iter()
            .flat_map(|(_, template)| placeholders(template))
            .filter_map(|field| self.credential(&field).map(|value| (field, value)))
            .collect()
    }

    /// The request URL for one chat, with every placeholder substituted.
    fn url(&self, chat_id: &str, token: &str) -> Result<String, String> {
        let txn = Uuid::new_v4().simple().to_string();
        build_url(
            self.contract,
            &self
                .credential(&self.contract.server_field)
                .unwrap_or_default(),
            chat_id,
            token,
            &txn,
        )
    }

    /// The JSON body for one turn.
    fn body(&self, turn: &OutboundTurn) -> Value {
        build_body(self.contract, turn, &self.literals())
    }

    /// Sends one request and reads the created message id back.
    async fn post(&self, url: &str, body: &Value) -> Result<DeliveryOutcome, String> {
        let token = self.token();
        let mut request = self.client.request(method_of(&self.contract.method), url);

        match self.contract.auth {
            AuthStyle::Header if !self.contract.auth_header.is_empty() => {
                let value = format!(
                    "{}{}",
                    self.contract.auth_prefix,
                    token.as_deref().unwrap_or_default()
                );
                request = request.header(self.contract.auth_header, value);
            }
            AuthStyle::Query if !self.contract.auth_query.is_empty() => {
                let value = token.as_deref().unwrap_or_default();
                request = request.query(&[(self.contract.auth_query, value)]);
            }
            AuthStyle::Bearer => {
                if let Some(token) = token.as_deref() {
                    request = request.bearer_auth(token);
                }
            }
            AuthStyle::Header | AuthStyle::Query => {}
        }

        let response = match request.json(body).send().await {
            Ok(response) => response,
            Err(error) => {
                return Err(format!("gateway: {} send failed: {error}", self.platform()));
            }
        };

        let status = response.status();
        let payload = response.json::<Value>().await.unwrap_or(Value::Null);

        if !status.is_success() {
            return Err(format!(
                "gateway: {} rejected the turn with status {status}",
                self.platform()
            ));
        }

        Ok(DeliveryOutcome {
            platform_message_id: read_path(&payload, self.contract.message_id_field),
            delivered: true,
        })
    }
}

impl std::fmt::Debug for HttpJsonAdapter {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // The contract is public data; the credential reader is not, and its
        // own `Debug` prints nothing, so this cannot publish a token.
        f.debug_struct("HttpJsonAdapter")
            .field("platform", &self.platform())
            .field("bot_id", &self.bot_id)
            .field("contract", &self.contract)
            .finish()
    }
}

#[async_trait]
impl GatewayAdapter for HttpJsonAdapter {
    fn platform(&self) -> &str {
        self.profile.id
    }

    async fn deliver(&self, turn: &OutboundTurn) -> Result<DeliveryOutcome, String> {
        let token = match self.token() {
            Some(token) => token,
            None => {
                let field = self.profile.credential_field(&self.contract.token_field);
                return Err(format!(
                    "gateway: {} has no {field} credential in Vault",
                    self.platform()
                ));
            }
        };

        let url = self.url(&turn.key.chat_id, &token)?;
        let body = self.body(turn);
        self.post(&url, &body).await
    }
}

/// Substitutes the URL placeholders of a contract.
///
/// A placeholder the contract forgot to fill is an error, never a URL the
/// transport would send with `{chat}` still in it.
fn build_url(
    contract: SendContract,
    server: &str,
    chat_id: &str,
    token: &str,
    txn: &str,
) -> Result<String, String> {
    let mut url = contract.url.to_string();
    for (placeholder, value) in [
        ("{server}", server),
        ("{chat}", chat_id),
        ("{token}", token),
        ("{txn}", txn),
    ] {
        url = url.replace(placeholder, value);
    }
    if url.contains('{') {
        return Err(format!(
            "gateway: send contract has an unsubstituted placeholder in {url}"
        ));
    }
    Ok(url)
}

/// Builds the JSON body of a contract from one planned turn.
fn build_body(contract: SendContract, turn: &OutboundTurn, literals: &[(String, String)]) -> Value {
    let mut fields = Map::new();

    if !contract.chat_field.is_empty() {
        set_path(&mut fields, contract.chat_field, &turn.key.chat_id);
    }

    if !turn.text.is_empty() {
        set_path(&mut fields, contract.text_field, &turn.text);
    }

    if let Some(reply) = turn.reply.as_ref() {
        let thread = reply
            .platform_thread_id
            .clone()
            .or_else(|| reply.turn_id.clone())
            .unwrap_or_default();
        if !contract.thread_field.is_empty() && !thread.is_empty() {
            set_path(&mut fields, contract.thread_field, &thread);
        }
    }

    for (key, value) in contract.const_fields {
        let resolved = resolve_literal(value, literals);
        fields.insert((*key).to_string(), Value::String(resolved));
    }

    Value::Object(fields)
}

/// Substitutes `{field}` placeholders with the literal values supplied.
fn resolve_literal(value: &str, literals: &[(String, String)]) -> String {
    let mut resolved = value.to_string();
    for (field, credential) in literals {
        resolved = resolved.replace(&format!("{{{field}}}"), credential);
    }
    resolved
}

/// The `{field}` names a literal template references, in order.
fn placeholders(template: &str) -> Vec<String> {
    let mut names = Vec::new();
    let mut rest = template;
    while let Some(open) = rest.find('{') {
        let after = &rest[open + 1..];
        let Some(close) = after.find('}') else {
            break;
        };
        names.push(after[..close].to_string());
        rest = &after[close + 1..];
    }
    names
}

/// Writes `value` at a dot path inside `fields`, creating the objects it needs.
pub fn set_path(fields: &mut Map<String, Value>, path: &str, value: &str) {
    let mut segments = path.split('.').filter(|segment| !segment.is_empty());
    let Some(first) = segments.next() else {
        return;
    };
    let rest: Vec<&str> = segments.collect();

    if rest.is_empty() {
        fields.insert(first.to_string(), Value::String(value.to_string()));
        return;
    }

    let mut nested = Map::new();
    set_path(&mut nested, &rest.join("."), value);
    fields.insert(first.to_string(), Value::Object(nested));
}

/// Reads a dot path out of a JSON payload.
pub fn read_path(payload: &Value, path: &str) -> Option<String> {
    let mut current = payload;
    for segment in path.split('.').filter(|segment| !segment.is_empty()) {
        current = current.get(segment)?;
    }
    current.as_str().map(str::to_string)
}

/// The HTTP method of a contract, defaulting to POST.
pub fn method_of(method: &str) -> reqwest::Method {
    match method.trim().to_ascii_uppercase().as_str() {
        "PUT" => reqwest::Method::PUT,
        "PATCH" => reqwest::Method::PATCH,
        "DELETE" => reqwest::Method::DELETE,
        "GET" => reqwest::Method::GET,
        _ => reqwest::Method::POST,
    }
}

#[cfg(test)]
#[path = "http_json_tests.rs"]
mod tests;
