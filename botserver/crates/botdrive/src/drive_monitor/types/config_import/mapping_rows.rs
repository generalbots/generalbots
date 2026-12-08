//! The `config.csv` key table: `key -> owner + reason` (#3240).
//!
//! Split from `mapping.rs` so neither file grows past the 450-line limit:
//! `mapping.rs` holds the types and the lookup, this file holds the data.
//! `mapping::mapping_problems` validates it, and `guard_tests.rs` keeps the
//! BotBook table and this one in step.
//!
//! One row per key, grouped by owner. Every row carries the one-sentence reason
//! the import log prints, so a key can never be dropped without a trace.

use super::mapping::{KeyMapping, KeyTarget, SettingsSurface as Surface};

const fn set(key: &'static str, surface: Surface, note: &'static str) -> KeyMapping {
    KeyMapping {
        key,
        target: KeyTarget::Settings(surface),
        note,
    }
}

const fn cred(key: &'static str, owner: &'static str, note: &'static str) -> KeyMapping {
    KeyMapping {
        key,
        target: KeyTarget::Credential(owner),
        note,
    }
}

/// A provider setting the Integrations connection row owns (the non-secret ids,
/// numbers and URLs). The importer reports it instead of copying it into the
/// settings store, because nothing reads `bot_configuration` for it any more.
const fn conn(key: &'static str, provider: &'static str, note: &'static str) -> KeyMapping {
    KeyMapping {
        key,
        target: KeyTarget::Connection(provider),
        note,
    }
}

const fn file(key: &'static str, note: &'static str) -> KeyMapping {
    KeyMapping {
        key,
        target: KeyTarget::PromptFile,
        note,
    }
}

const fn record(key: &'static str, note: &'static str) -> KeyMapping {
    KeyMapping {
        key,
        target: KeyTarget::BotRecord,
        note,
    }
}

const fn stack(key: &'static str, source: &'static str, note: &'static str) -> KeyMapping {
    KeyMapping {
        key,
        target: KeyTarget::Derived(source),
        note,
    }
}

/// Every key the retired `config.csv` documented, with its new owner.
pub const KEY_ROWS: [KeyMapping; 109] = [
    cred(
        "anthropic-key",
        "Integrations > Anthropic",
        "Anthropic API key: the provider connection stores it in Vault.",
    ),
    set(
        "attendant-auto-summary",
        Surface::Agent,
        "Attendant auto-summary toggle, read by the assistant configuration.",
    ),
    set(
        "attendant-llm-tips",
        Surface::Agent,
        "Attendant tip generation toggle.",
    ),
    set(
        "attendant-polish-message",
        Surface::Agent,
        "Attendant message polishing toggle.",
    ),
    set(
        "attendant-sentiment-analysis",
        Surface::Agent,
        "Attendant sentiment analysis toggle.",
    ),
    set(
        "attendant-smart-replies",
        Surface::Agent,
        "Attendant smart-reply toggle.",
    ),
    set(
        "autotask-llm-model",
        Surface::Model,
        "Model that writes BASIC programs; the model picker owns it.",
    ),
    cred(
        "aws-access-key",
        "Integrations > AWS",
        "AWS access key id used to sign SNS requests: a Vault credential.",
    ),
    conn(
        "aws-region",
        "Integrations > AWS",
        "AWS region: stored on the AWS connection, read by the SMS/AWS keywords.",
    ),
    cred(
        "aws-secret-key",
        "Integrations > AWS",
        "AWS secret access key: a Vault credential.",
    ),
    set(
        "bot-reflection-enabled",
        Surface::Agent,
        "Reflection keyword toggle stored per bot.",
    ),
    cred(
        "botmodels-api-key",
        "Settings > Model (Vault)",
        "BotModels service token: a Vault credential.",
    ),
    set(
        "botmodels-enabled",
        Surface::Media,
        "BotModels media service toggle: the media settings own it.",
    ),
    stack(
        "botmodels-host",
        "installer stack layout",
        "Loopback endpoint the installer provisions (#3238).",
    ),
    stack(
        "botmodels-https",
        "installer stack layout",
        "Transport of the provisioned BotModels endpoint (#3238).",
    ),
    stack(
        "botmodels-port",
        "installer stack layout",
        "Loopback port the installer provisions (#3238).",
    ),
    stack(
        "cors-allowed-origins",
        "installer/proxy topology",
        "Allowed origins follow the deployed domain (#3245).",
    ),
    stack(
        "data-dir",
        "installer stack layout",
        "Data directory comes from BOTSERVER_STACK_PATH.",
    ),
    set(
        "embedding-batch-size",
        Surface::Model,
        "Embedding batch size of the selected engine (#3238).",
    ),
    set(
        "embedding-concurrent",
        Surface::Model,
        "Concurrent embedding requests of the selected engine (#3238).",
    ),
    set(
        "embedding-dimensions",
        Surface::Model,
        "Vector size of the selected embedding model (#3238).",
    ),
    cred(
        "embedding-key",
        "Settings > Model (Vault)",
        "API key of the embedding endpoint: a Vault credential.",
    ),
    set(
        "embedding-model",
        Surface::Model,
        "Embedding model name; follows the selected engine (#3238).",
    ),
    set(
        "embedding-timeout",
        Surface::Model,
        "Embedding request timeout (#3238).",
    ),
    set(
        "embedding-url",
        Surface::Model,
        "Embedding endpoint of the selected engine (#3238).",
    ),
    set(
        "episodic-memory-enabled",
        Surface::Knowledge,
        "Episodic memory toggle read by the memory keywords.",
    ),
    set(
        "episodic-memory-history",
        Surface::Knowledge,
        "Number of exchanges kept in episodic memory.",
    ),
    set(
        "episodic-memory-model",
        Surface::Knowledge,
        "Model that summarizes episodic memory.",
    ),
    set(
        "episodic-memory-threshold",
        Surface::Knowledge,
        "Compaction threshold of the conversation memory, stored per bot by Settings > Knowledge (#3237).",
    ),
    set(
        "history-limit",
        Surface::Knowledge,
        "Conversation turns sent to the model, stored per bot by Settings > Knowledge (#3237).",
    ),
    set(
        "image-generator-batch-size",
        Surface::Media,
        "Image generator batch size (#3238).",
    ),
    set(
        "image-generator-gpu-layers",
        Surface::Media,
        "Image generator GPU offload (#3238).",
    ),
    set(
        "image-generator-height",
        Surface::Media,
        "Image generator output height (#3238).",
    ),
    set(
        "image-generator-model",
        Surface::Media,
        "Image generator model (#3238).",
    ),
    set(
        "image-generator-steps",
        Surface::Media,
        "Image generator sampling steps (#3238).",
    ),
    set(
        "image-generator-width",
        Surface::Media,
        "Image generator output width (#3238).",
    ),
    cred(
        "instagram-access-token",
        "Integrations > Instagram",
        "Instagram Graph API token: a Vault credential.",
    ),
    conn(
        "instagram-account-id",
        "Integrations > Instagram",
        "Instagram business account id: stored on the Instagram connection.",
    ),
    conn(
        "instagram-page-id",
        "Integrations > Instagram",
        "Instagram page id: stored on the Instagram connection.",
    ),
    set(
        "llm-cache",
        Surface::Model,
        "Exact-match response cache toggle.",
    ),
    set(
        "llm-cache-semantic",
        Surface::Model,
        "Semantic response cache toggle (#3236).",
    ),
    set(
        "llm-cache-threshold",
        Surface::Model,
        "Semantic cache similarity threshold (#3236).",
    ),
    set(
        "llm-cache-ttl",
        Surface::Model,
        "Response cache lifetime (#3236).",
    ),
    set(
        "llm-endpoint-path",
        Surface::Model,
        "Chat-completions path appended to the endpoint.",
    ),
    cred(
        "llm-key",
        "Settings > Model (Vault)",
        "Provider API key: a Vault credential.",
    ),
    set("llm-model", Surface::Model, "Selected model name (#3236)."),
    set("llm-provider", Surface::Model, "Selected provider (#3236)."),
    stack(
        "llm-server",
        "Settings > Model (engine defaults)",
        "Local engine binary comes from the installed stack (#3236).",
    ),
    stack(
        "llm-server-cont-batching",
        "Settings > Model (engine defaults)",
        "Continuous batching follows the installed engine (#3236).",
    ),
    stack(
        "llm-server-ctx-size",
        "Settings > Model (engine defaults)",
        "Context size follows the installed engine and host memory (#3236).",
    ),
    stack(
        "llm-server-gpu-layers",
        "Settings > Model (engine defaults)",
        "GPU offload is measured from the host at startup (#3236).",
    ),
    stack(
        "llm-server-mlock",
        "Settings > Model (engine defaults)",
        "Memory locking follows the installed engine (#3236).",
    ),
    stack(
        "llm-server-n-moe",
        "Settings > Model (engine defaults)",
        "MoE expert count is read from the model file (#3236).",
    ),
    stack(
        "llm-server-n-predict",
        "Settings > Model (engine defaults)",
        "Prediction cap is a run limit, not an engine key (#3236).",
    ),
    stack(
        "llm-server-no-mmap",
        "Settings > Model (engine defaults)",
        "Memory mapping follows the installed engine (#3236).",
    ),
    stack(
        "llm-server-parallel",
        "Settings > Model (engine defaults)",
        "Parallel slots follow the installed engine (#3236).",
    ),
    stack(
        "llm-server-path",
        "installer stack layout",
        "Engine binary path is provisioned by the installer (#3236).",
    ),
    stack(
        "llm-server-reasoning-format",
        "Settings > Model (engine defaults)",
        "Reasoning format follows the installed engine (#3236).",
    ),
    stack(
        "llm-server-ubatch-size",
        "Settings > Model (engine defaults)",
        "Micro-batch size follows the installed engine (#3236).",
    ),
    set(
        "llm-temperature",
        Surface::Model,
        "Sampling temperature of the selected model.",
    ),
    set(
        "llm-url",
        Surface::Model,
        "Chat-completions endpoint (#3236).",
    ),
    set(
        "locale",
        Surface::Language,
        "Response language, already persisted by Settings > Language.",
    ),
    set(
        "mention-class",
        Surface::Knowledge,
        "Mention classes the model may @mention, stored per bot by Settings > Knowledge (#3237).",
    ),
    cred(
        "messagebird-api-key",
        "Integrations > MessageBird",
        "MessageBird API key: a Vault credential.",
    ),
    conn(
        "messagebird-originator",
        "Integrations > MessageBird",
        "MessageBird originator: stored on the MessageBird connection.",
    ),
    cred(
        "openai-key",
        "Integrations > OpenAI",
        "OpenAI API key: a Vault credential.",
    ),
    set(
        "rag-mode",
        Surface::Knowledge,
        "Retrieval mode, one of the six implemented modes, stored per bot by Settings > Knowledge (#3237).",
    ),
    set(
        "run-max-seconds",
        Surface::Limits,
        "Per-run time budget, stored per bot by Settings > Limits (#3237).",
    ),
    set(
        "run-max-tokens",
        Surface::Limits,
        "Per-run token budget stored per bot by Settings > Limits: a cap, not a credential (#3237).",
    ),
    set(
        "sms-default-priority",
        Surface::Integrations,
        "Default SMS priority of the active provider.",
    ),
    set(
        "sms-provider",
        Surface::Integrations,
        "Active SMS provider, chosen per bot.",
    ),
    conn(
        "teams-app-id",
        "Integrations > Microsoft Teams",
        "Teams app id: stored on the Microsoft Teams connection.",
    ),
    cred(
        "teams-app-password",
        "Integrations > Microsoft Teams",
        "Teams app client secret: a Vault credential.",
    ),
    conn(
        "teams-bot-id",
        "Integrations > Microsoft Teams",
        "Teams bot id: stored on the Microsoft Teams connection.",
    ),
    conn(
        "teams-service-url",
        "Integrations > Microsoft Teams",
        "Teams service endpoint: stored on the Microsoft Teams connection.",
    ),
    conn(
        "teams-tenant-id",
        "Integrations > Microsoft Teams",
        "Teams tenant id: stored on the Microsoft Teams connection.",
    ),
    cred(
        "telegram-bot-token",
        "Integrations > Telegram",
        "Telegram bot token: a Vault credential.",
    ),
    cred(
        "telegram-webhook-secret",
        "Integrations > Telegram",
        "Webhook signature secret: a Vault credential.",
    ),
    conn(
        "twilio-account-sid",
        "Integrations > Twilio",
        "Twilio account sid: stored on the Twilio connection.",
    ),
    cred(
        "twilio-auth-token",
        "Integrations > Twilio",
        "Twilio auth token used to sign REST calls: a Vault credential.",
    ),
    conn(
        "twilio-from-number",
        "Integrations > Twilio",
        "Twilio sender number: stored on the Twilio connection.",
    ),
    stack(
        "vectordb-url",
        "installer stack layout",
        "Qdrant endpoint comes from the installer secret (#3238).",
    ),
    set(
        "video-generator-batch-size",
        Surface::Media,
        "Video generator batch size (#3238).",
    ),
    set(
        "video-generator-fps",
        Surface::Media,
        "Video generator frame rate (#3238).",
    ),
    set(
        "video-generator-frames",
        Surface::Media,
        "Video generator frame count (#3238).",
    ),
    set(
        "video-generator-gpu-layers",
        Surface::Media,
        "Video generator GPU offload (#3238).",
    ),
    set(
        "video-generator-height",
        Surface::Media,
        "Video generator output height (#3238).",
    ),
    set(
        "video-generator-model",
        Surface::Media,
        "Video generator model (#3238).",
    ),
    set(
        "video-generator-width",
        Surface::Media,
        "Video generator output width (#3238).",
    ),
    cred(
        "vonage-api-key",
        "Integrations > Vonage",
        "Vonage API key: a Vault credential.",
    ),
    cred(
        "vonage-api-secret",
        "Integrations > Vonage",
        "Vonage API secret: a Vault credential.",
    ),
    conn(
        "vonage-from-number",
        "Integrations > Vonage",
        "Vonage sender number: stored on the Vonage connection.",
    ),
    cred(
        "weather-api-key",
        "Integrations > Weather",
        "Weather provider API key: a Vault credential.",
    ),
    set(
        "website-max-depth",
        Surface::Knowledge,
        "Crawler depth limit stored per bot by Settings > Knowledge; the source value is the default (#3237).",
    ),
    set(
        "website-max-pages",
        Surface::Knowledge,
        "Crawler page budget stored per bot by Settings > Knowledge; the source value is the default (#3237).",
    ),
    conn(
        "whatsapp-api-url",
        "Integrations > WhatsApp",
        "WhatsApp Cloud API base URL: stored on the WhatsApp connection.",
    ),
    cred(
        "whatsapp-api-key",
        "Integrations > WhatsApp",
        "WhatsApp Cloud API token, hyphen spelling: a Vault credential.",
    ),
    cred(
        "whatsapp_app_secret",
        "Integrations > WhatsApp",
        "App secret used to verify the webhook HMAC: a Vault credential.",
    ),
    conn(
        "whatsapp-business-account-id",
        "Integrations > WhatsApp",
        "WhatsApp business account id: stored on the WhatsApp connection.",
    ),
    conn(
        "whatsapp-phone-number-id",
        "Integrations > WhatsApp",
        "WhatsApp phone number id: stored on the WhatsApp connection; the inbound router resolves the bot from it.",
    ),
    cred(
        "whatsapp_api_key",
        "Integrations > WhatsApp",
        "WhatsApp Cloud API token: a Vault credential.",
    ),
    conn(
        "whatsapp_api_url",
        "Integrations > WhatsApp",
        "WhatsApp Cloud API base URL: stored on the WhatsApp connection.",
    ),
    conn(
        "whatsapp_phone_number_id",
        "Integrations > WhatsApp",
        "WhatsApp phone number id, underscore spelling: stored on the WhatsApp connection.",
    ),
    cred(
        "whatsapp_verify_token",
        "Integrations > WhatsApp",
        "Webhook verification token: a Vault credential.",
    ),
    record(
        "bot-description",
        "The bot's one-line summary is bots.description, edited in the bot editor (#3239).",
    ),
    record(
        "bot_description",
        "The bot's one-line summary is bots.description, edited in the bot editor (#3239).",
    ),
    record(
        "bot-name",
        "The bot's name is bots.name, edited in the bot editor (#3239).",
    ),
    file(
        "bot-system-prompt",
        "The system prompt is PROMPT.md, edited in the bot editor (#3239).",
    ),
    file(
        "system-prompt",
        "The system prompt is PROMPT.md, edited in the bot editor (#3239).",
    ),
];
