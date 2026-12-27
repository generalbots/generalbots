use super::super::types::{ActionTemplate, Parameter, ParameterType};
use super::{destructive, param, read, write};

const BREVO_LIST_PARAMS: &[Parameter] = &[
    param(
        "limit",
        ParameterType::Integer,
        false,
        "Maximum number of messages (1-100)",
    ),
    param("offset", ParameterType::Integer, false, "Pagination offset"),
    param(
        "email",
        ParameterType::String,
        false,
        "Filter by recipient email address",
    ),
    param(
        "message_id",
        ParameterType::String,
        false,
        "Filter by provider message id",
    ),
    param(
        "template_id",
        ParameterType::Integer,
        false,
        "Filter by template id",
    ),
    param(
        "date_from",
        ParameterType::DateTime,
        false,
        "Created after (ISO 8601 date or date-time)",
    ),
    param(
        "date_to",
        ParameterType::DateTime,
        false,
        "Created before (ISO 8601 date or date-time)",
    ),
    param(
        "sort",
        ParameterType::String,
        false,
        "Sort order: asc or desc",
    ),
];
const BREVO_MESSAGE_GET_PARAMS: &[Parameter] = &[param(
    "resource_id",
    ParameterType::String,
    true,
    "Transactional email UUID",
)];
const BREVO_SEND_PARAMS: &[Parameter] = &[
    param("to", ParameterType::String, true, "Recipient email address"),
    param("subject", ParameterType::String, true, "Message subject"),
    param("body", ParameterType::String, true, "Plain-text message body"),
    param(
        "sender",
        ParameterType::String,
        true,
        "Verified sender email address",
    ),
    param(
        "sender_name",
        ParameterType::String,
        false,
        "Sender display name",
    ),
    param(
        "html",
        ParameterType::String,
        false,
        "Optional HTML message body",
    ),
];
const BREVO_DOMAIN_DELETE_PARAMS: &[Parameter] = &[param(
    "domain_name",
    ParameterType::String,
    true,
    "Sender domain name to delete",
)];

/// #4793 — Brevo transactional email messages and sender domains.
pub(crate) const BREVO_ACTIONS: &[ActionTemplate] = &[
    read(
        "messages.list",
        "list",
        "List messages",
        "List sent transactional email messages.",
        BREVO_LIST_PARAMS,
    ),
    read(
        "messages.get",
        "get",
        "Get message",
        "Read one sent transactional email message.",
        BREVO_MESSAGE_GET_PARAMS,
    ),
    read(
        "domains.list",
        "list",
        "List domains",
        "List verified sender domains.",
        &[],
    ),
    write(
        "messages.send",
        "send",
        "Send email",
        "Send a transactional email.",
        BREVO_SEND_PARAMS,
    ),
    destructive(
        "domains.delete",
        "delete",
        "Delete domain",
        "Delete a sender domain.",
        BREVO_DOMAIN_DELETE_PARAMS,
    ),
];
