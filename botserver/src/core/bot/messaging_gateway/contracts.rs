//! Send contracts for the generic JSON transport (#3094).
//!
//! Each contract is the send API of one platform, as data: method, URL,
//! authentication, and where the chat id, the text and the thread id go in the
//! body. A `{field}` inside a literal body value is substituted with that
//! platform's credential, so a platform that needs a sender id gets it from
//! Vault instead of from source.
//!
//! These are the gateway's defaults, published with the matrix. A platform
//! whose console moves a field is a contract edit here, never a fork of the
//! gateway.

use super::adapter::{AuthStyle, SendContract};

/// Slack: one POST to the Web API, a thread is `thread_ts`.
pub const SLACK: SendContract = SendContract {
    method: "POST",
    url: "https://slack.com/api/chat.postMessage",
    auth: AuthStyle::Bearer,
    auth_header: "",
    auth_prefix: "",
    auth_query: "",
    token_field: "bot-token",
    server_field: "",
    chat_field: "channel",
    text_field: "text",
    thread_field: "thread_ts",
    const_fields: &[],
    message_id_field: "ts",
};

/// Discord: the chat is a path segment, the token is a `Bot` bearer, a reply
/// is a `message_reference`.
pub const DISCORD: SendContract = SendContract {
    method: "POST",
    url: "https://discord.com/api/v10/channels/{chat}/messages",
    auth: AuthStyle::Header,
    auth_header: "Authorization",
    auth_prefix: "Bot ",
    auth_query: "",
    token_field: "bot-token",
    server_field: "",
    chat_field: "",
    text_field: "content",
    thread_field: "message_reference",
    const_fields: &[],
    message_id_field: "id",
};

/// Mattermost: a self-hosted server, a reply is the `root_id` of its post.
pub const MATTERMOST: SendContract = SendContract {
    method: "POST",
    url: "{server}/api/v4/posts",
    auth: AuthStyle::Bearer,
    auth_header: "",
    auth_prefix: "",
    auth_query: "",
    token_field: "access-token",
    server_field: "server-url",
    chat_field: "channel_id",
    text_field: "message",
    thread_field: "root_id",
    const_fields: &[],
    message_id_field: "id",
};

/// Google Chat: the space is a path segment, a thread is `thread.name`.
pub const GOOGLE_CHAT: SendContract = SendContract {
    method: "POST",
    url: "https://chat.googleapis.com/v1/spaces/{chat}/messages",
    auth: AuthStyle::Bearer,
    auth_header: "",
    auth_prefix: "",
    auth_query: "",
    token_field: "access-token",
    server_field: "",
    chat_field: "",
    text_field: "text",
    thread_field: "thread.name",
    const_fields: &[],
    message_id_field: "name",
};

/// Matrix: a PUT with a per-request transaction id, so a retried turn is
/// idempotent instead of a second message in the room.
pub const MATRIX: SendContract = SendContract {
    method: "PUT",
    url: "{server}/_matrix/client/v3/rooms/{chat}/send/m.room.message/{txn}",
    auth: AuthStyle::Bearer,
    auth_header: "",
    auth_prefix: "",
    auth_query: "",
    token_field: "access-token",
    server_field: "server-url",
    chat_field: "",
    text_field: "body",
    thread_field: "",
    const_fields: &[("msgtype", "m.text")],
    message_id_field: "event_id",
};

/// WeChat: the access token is a query parameter, the text is nested under
/// `text.content`.
pub const WECHAT: SendContract = SendContract {
    method: "POST",
    url: "https://api.weixin.qq.com/cgi-bin/message/custom/send?access_token={token}",
    auth: AuthStyle::Query,
    auth_header: "",
    auth_prefix: "",
    auth_query: "",
    token_field: "access-token",
    server_field: "",
    chat_field: "touser",
    text_field: "text.content",
    thread_field: "",
    const_fields: &[("msgtype", "text")],
    message_id_field: "",
};

/// Messenger: the page access token is a query parameter, the recipient is a
/// nested object.
pub const MESSENGER: SendContract = SendContract {
    method: "POST",
    url: "https://graph.facebook.com/v21.0/me/messages?access_token={token}",
    auth: AuthStyle::Query,
    auth_header: "",
    auth_prefix: "",
    auth_query: "",
    token_field: "access-token",
    server_field: "",
    chat_field: "recipient.id",
    text_field: "message.text",
    thread_field: "",
    const_fields: &[("messaging_type", "RESPONSE")],
    message_id_field: "message_id",
};

/// Zalo: the recipient is a nested object, the text is nested under it.
pub const ZALO: SendContract = SendContract {
    method: "POST",
    url: "https://openapi.zalo.me/v3.0/oa/message/cs?access_token={token}",
    auth: AuthStyle::Query,
    auth_header: "",
    auth_prefix: "",
    auth_query: "",
    token_field: "access-token",
    server_field: "",
    chat_field: "recipient.user_id",
    text_field: "message.text",
    thread_field: "",
    const_fields: &[],
    message_id_field: "message_id",
};

/// Viber: the token is its own header, and the sender id the API requires
/// comes from the platform's credential instead of from source.
pub const VIBER: SendContract = SendContract {
    method: "POST",
    url: "https://chatapi.viber.com/pa/send_message",
    auth: AuthStyle::Header,
    auth_header: "X-Viber-Auth-Token",
    auth_prefix: "",
    auth_query: "",
    token_field: "auth-token",
    server_field: "",
    chat_field: "receiver",
    text_field: "text",
    thread_field: "",
    const_fields: &[("type", "text"), ("sender", "{sender-id}")],
    message_id_field: "message_token",
};

/// The contract of a platform, or `None` when the generic transport has no
/// documented default for it.
pub fn contract(platform: &str) -> Option<SendContract> {
    match super::roster::normalize_platform_id(platform).as_str() {
        "slack" => Some(SLACK),
        "discord" => Some(DISCORD),
        "mattermost" => Some(MATTERMOST),
        "googlechat" => Some(GOOGLE_CHAT),
        "matrix" => Some(MATRIX),
        "wechat" => Some(WECHAT),
        "messenger" => Some(MESSENGER),
        "zalo" => Some(ZALO),
        "viber" => Some(VIBER),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::contract;

    #[test]
    fn every_generic_platform_in_the_roster_has_a_contract() {
        for platform in super::super::roster::deliverable_platforms() {
            if !matches!(
                platform.adapter,
                super::super::platform::AdapterKind::Generic
            ) {
                continue;
            }
            let contract = contract(platform.id);
            assert!(contract.is_some(), "{} has no send contract", platform.id);
            let contract = contract.expect("contract");
            assert!(!contract.url.is_empty(), "{} has no url", platform.id);
            assert!(
                !contract.token_field.is_empty(),
                "{} has no credential field",
                platform.id
            );
        }
    }

    #[test]
    fn a_platform_without_a_contract_has_none() {
        assert!(contract("email").is_none());
        assert!(contract("carrier-pigeon").is_none());
    }

    /// A contract must never carry a credential value: the token field is a
    /// name, the URL a template.
    #[test]
    fn no_contract_carries_a_credential_value() {
        for platform in [
            "slack",
            "discord",
            "mattermost",
            "googlechat",
            "matrix",
            "wechat",
            "messenger",
            "zalo",
            "viber",
        ] {
            let contract = contract(platform).expect("contract");
            assert!(!contract.token_field.is_empty());
            assert!(!contract.token_field.contains("://"), "{platform}");
            for (key, value) in contract.const_fields {
                assert!(!value.contains("://"), "{platform}: {key} looks like a URL");
            }
        }
    }
}
