// ===== LOCAL KEYWORDS =====
pub mod basic_bindings;
pub mod keyword_reference;
pub mod mention_config;
pub mod preview;

#[cfg(test)]
mod binding_tests;

// ===== RE-EXPORTED FROM botbasic_core =====
pub use botbasic_core::keywords::arrays;
pub use botbasic_core::keywords::core_functions;
pub use botbasic_core::keywords::datetime;
pub use botbasic_core::keywords::errors;
pub use botbasic_core::keywords::first;
pub use botbasic_core::keywords::for_next;
pub use botbasic_core::keywords::format;
pub use botbasic_core::keywords::hear_talk;
pub use botbasic_core::keywords::hearing;
pub use botbasic_core::keywords::last;
pub use botbasic_core::keywords::math;
pub use botbasic_core::keywords::print;
pub use botbasic_core::keywords::procedures;
pub use botbasic_core::keywords::set_context;
pub use botbasic_core::keywords::set_user;
pub use botbasic_core::keywords::string_functions;
pub use botbasic_core::keywords::switch_case;
pub use botbasic_core::keywords::validation;
pub use botbasic_core::keywords::wait;

// ===== RE-EXPORTED FROM botbasic_data =====
pub use botbasic_data::keywords::bot_memory;
pub use botbasic_data::keywords::clear_kb;
#[cfg(feature = "people")]
pub use botbasic_data::keywords::xrm;
pub use botbasic_data::keywords::data_operations;
#[cfg(feature = "people")]
pub use botbasic_data::keywords::db_api;
pub use botbasic_data::keywords::detect;
pub use botbasic_data::keywords::find;
pub use botbasic_data::keywords::get;
pub use botbasic_data::keywords::import_export;
pub use botbasic_data::keywords::kb_statistics;
#[cfg(feature = "people")]
pub use botbasic_data::keywords::lead_scoring;
#[cfg(all(feature = "billing", feature = "multimodal"))]
pub use botbasic_data::keywords::products;
pub use botbasic_data::keywords::save_from_unstructured;
pub use botbasic_data::keywords::search;
pub use botbasic_data::keywords::set;
pub use botbasic_data::keywords::table_access;
pub use botbasic_data::keywords::table_definition;
pub use botbasic_data::keywords::table_migration;
pub use botbasic_data::keywords::think_kb;
pub use botbasic_data::keywords::use_account;
pub use botbasic_data::keywords::use_kb;
pub use botbasic_data::keywords::user_memory;

// ===== RE-EXPORTED FROM botbasic_comms =====
#[cfg(feature = "chat")]
pub use botbasic_comms::keywords::add_bot;
#[cfg(feature = "chat")]
pub use botbasic_comms::keywords::add_member;
#[cfg(feature = "chat")]
pub use botbasic_comms::keywords::add_suggestion;
#[cfg(feature = "calendar")]
pub use botbasic_comms::keywords::book;
#[cfg(feature = "mail")]
pub use botbasic_comms::keywords::create_draft;
pub use botbasic_comms::keywords::messaging;
#[cfg(feature = "mail")]
pub use botbasic_comms::keywords::on_email;
#[cfg(feature = "meet")]
pub use botbasic_comms::keywords::play;
#[cfg(feature = "mail")]
pub use botbasic_comms::keywords::send_mail;
#[cfg(feature = "mail")]
pub use botbasic_comms::keywords::send_template;
#[cfg(any(feature = "whatsapp", feature = "telegram", feature = "mail"))]
pub use botbasic_comms::keywords::sms;
#[cfg(feature = "social")]
pub use botbasic_comms::keywords::social;
#[cfg(feature = "social")]
pub use botbasic_comms::keywords::social_media;
#[cfg(feature = "chat")]
pub use botbasic_comms::keywords::switcher;
#[cfg(feature = "chat")]
pub use botbasic_comms::keywords::transfer_to_human;
pub use botbasic_comms::keywords::universal_messaging;
#[cfg(feature = "video")]
pub use botbasic_comms::keywords::weather;
#[cfg(feature = "automation")]
pub use botbasic_comms::keywords::webhook;

// ===== RE-EXPORTED FROM botbasic_ai =====
pub use botbasic_ai::keywords::agent_reflection;
#[cfg(feature = "llm")]
pub use botbasic_ai::keywords::ai_tools;
#[cfg(feature = "automation")]
pub use botbasic_ai::keywords::api_tool_generator;
pub use botbasic_ai::keywords::clear_tools;
#[cfg(feature = "automation")]
pub use botbasic_ai::keywords::code_sandbox;
pub use botbasic_ai::keywords::enhanced_llm;
pub use botbasic_ai::keywords::enhanced_memory;
#[cfg(feature = "llm")]
pub use botbasic_ai::keywords::episodic_memory;
pub use botbasic_ai::keywords::events;
pub use botbasic_ai::keywords::http_operations;
pub use botbasic_ai::keywords::human_approval;
#[cfg(feature = "llm")]
pub use botbasic_ai::keywords::knowledge_graph;
#[cfg(feature = "llm")]
pub use botbasic_ai::keywords::llm_keyword;
#[cfg(feature = "llm")]
pub use botbasic_ai::keywords::llm_macros;
#[cfg(feature = "automation")]
pub use botbasic_ai::keywords::mcp_client;
#[cfg(feature = "automation")]
pub use botbasic_ai::keywords::mcp_directory;
#[cfg(feature = "llm")]
pub use botbasic_ai::keywords::model_routing;
#[cfg(feature = "multimodal")]
pub use botbasic_ai::keywords::multimodal;
#[cfg(feature = "automation")]
pub use botbasic_ai::keywords::on_form_submit;
pub use botbasic_ai::keywords::orchestration;
pub use botbasic_ai::keywords::qrcode;
#[cfg(feature = "llm")]
pub use botbasic_ai::keywords::remember;
pub use botbasic_ai::keywords::use_tool;
pub use botbasic_ai::keywords::use_website;
pub use botbasic_ai::keywords::web_data;

// ===== RE-EXPORTED FROM botbasic_system =====
pub use botbasic_system::keywords::app_server;
#[cfg(feature = "drive")]
pub use botbasic_system::keywords::create_site;
#[cfg(feature = "tasks")]
pub use botbasic_system::keywords::create_task;
pub use botbasic_system::keywords::face_api;
#[cfg(feature = "drive")]
pub use botbasic_system::keywords::file_operations;
#[cfg(feature = "automation")]
pub use botbasic_system::keywords::on;
#[cfg(feature = "automation")]
pub use botbasic_system::keywords::on_change;
#[cfg(feature = "security")]
pub use botbasic_system::keywords::security_protection;
pub use botbasic_system::keywords::on_update;
pub use botbasic_system::keywords::set_schedule;
#[cfg(feature = "automation")]
pub use botbasic_system::keywords::synchronize;

// ===== LOCAL MODULES (botserver-only, no crate counterpart) =====
pub mod card;
#[cfg(feature = "social")]
pub mod post_to;
pub mod set_answer_mode;
pub mod invoke_action;
pub mod vibe_agent;

pub fn get_all_keywords() -> Vec<String> {
    vec![
        "ADD BOT".to_string(),
        "DELEGATE TO".to_string(),
        "ADD MEMBER".to_string(),
        "CREATE DRAFT".to_string(),
        "SEND MAIL".to_string(),
        "SEND TEMPLATE".to_string(),
        "SEND SMS".to_string(),
        "ADD SUGGESTION".to_string(),
        "ADD_SUGGESTION_TOOL".to_string(),
        // One spelling per form: `ADD SWITCHER` is rewritten to the runtime
        // `ADD_SWITCHER` by `preprocess_basic.rs`, so advertising both would
        // repeat the same catalog row once the spellings are normalized.
        "ADD SWITCHER".to_string(),
        "CLEAR SWITCHERS".to_string(),
        "CLEAR SUGGESTIONS".to_string(),
        "CLEAR TOOLS".to_string(),
        "CREATE TASK".to_string(),
        "DETECT".to_string(),
        "USE TOOL".to_string(),
        "AGGREGATE".to_string(),
        "DELETE".to_string(),
        "FILL".to_string(),
        "FILTER".to_string(),
        "FIND".to_string(),
        "FIRST".to_string(),
        "SEARCH".to_string(),
        "GROUP BY".to_string(),
        "INSERT".to_string(),
        "JOIN".to_string(),
        "LAST".to_string(),
        "MAP".to_string(),
        "MERGE".to_string(),
        "PIVOT".to_string(),
        "SAVE".to_string(),
        "SAVE FROM UNSTRUCTURED".to_string(),
        "UPDATE".to_string(),
        "COMPRESS".to_string(),
        "COPY".to_string(),
        "DELETE FILE".to_string(),
        "DOWNLOAD".to_string(),
        "EXTRACT".to_string(),
        "GENERATE PDF".to_string(),
        "LIST".to_string(),
        "MERGE PDF".to_string(),
        "MOVE".to_string(),
        "READ".to_string(),
        "UPLOAD".to_string(),
        "WRITE".to_string(),
        "CLEAR HEADERS".to_string(),
        "DELETE HTTP".to_string(),
        "GET".to_string(),
        "GRAPHQL".to_string(),
        "PATCH".to_string(),
        "POST".to_string(),
        "PUT".to_string(),
        "SET HEADER".to_string(),
        "SOAP".to_string(),
        "EXIT FOR".to_string(),
        "FOR EACH".to_string(),
        "IF".to_string(),
        "SWITCH".to_string(),
        "WAIT".to_string(),
        "WHILE".to_string(),
        "SET".to_string(),
        "GET BOT MEMORY".to_string(),
        "GET USER MEMORY".to_string(),
        "REMEMBER".to_string(),
        "REMEMBER USER FACT".to_string(),
        "SET BOT MEMORY".to_string(),
        "SET CONTEXT".to_string(),
        "SET USER MEMORY".to_string(),
        // `USER FACTS` is not executable; `GET USER FACTS()` is the registered
        // function. Kept out of the catalog on purpose (see
        // `get_unavailable_keywords`).
        "CLEAR KB".to_string(),
        "THINK KB".to_string(),
        "USE KB".to_string(),
        "USE ACCOUNT".to_string(),
        "USE WEBSITE".to_string(),
        "LLM".to_string(),
        "USE MODEL".to_string(),
        "RUN BASH".to_string(),
        "RUN JAVASCRIPT".to_string(),
        "RUN PYTHON".to_string(),
        "HEAR".to_string(),
        "TALK".to_string(),
        "ON".to_string(),
        "ON EMAIL".to_string(),
        // `ON CHANGE` names a folder-monitor configuration, not a statement the
        // Rhai engine or the preprocessor consumes. See `get_unavailable_keywords`.
        "SET ANSWER MODE".to_string(),
        "SET SCHEDULE".to_string(),
        "WEBHOOK".to_string(),
        "SET USER".to_string(),
        "BOOK".to_string(),
        "WEATHER".to_string(),
        "PRINT".to_string(),
        "FORMAT".to_string(),
        "INSTR".to_string(),
        "IS NUMERIC".to_string(),
        // `PLAN START` / `PLAN END` / `AUTO TASK` / `OPTION A OR B` / `DECIDE`
        // name no registration. Durable plans are `ORCHESTRATE WORKFLOW` +
        // `STEP … BOT …`; decisions belong to the AutoTask API. See
        // `get_unavailable_keywords`.
        "STEP".to_string(),
        "ESCALATE".to_string(),
        // The SECURITY helpers in `botbasic_system/src/keywords/security_protection.rs`
        // are plain async functions with no Rhai registration, so a script
        // cannot call any `SECURITY …` verb. They stay out of the catalog until
        // one is registered (see `get_unavailable_keywords`).
        // Filesystem: the runtime registers READ / WRITE / LIST with a single
        // argument, so the catalog used to advertise forms that could not
        // compile (`READ FILE`, `WRITE FILE`, `LIST FILES`, `GET FILE`). Only
        // the multiword keywords that really exist stay here.
        "CREATE FILE".to_string(),
        "READ TEXT".to_string(),
        // HTTP: the runtime registers POST / PUT / PATCH as
        // `VERB "url", data` and `DELETE HTTP "url"`. The `GET HTTP`,
        // `POST HTTP` and `PUT HTTP` names never had a handler; drop them
        // instead of teaching a form that cannot compile (see
        // `get_unavailable_keywords`).
        // Messaging. `BROADCAST` is registered as
        // `BROADCAST message TO recipients`; `BROADCAST TO BOTS` is not.
        "BROADCAST".to_string(),
        "SEND TO".to_string(),
        // Session memory.
        "RECALL".to_string(),
        // Agent reflection: the bare `BOT REFLECTION` label is not a command
        // (see `get_unavailable_keywords`); these are the forms that register
        // in `agent_reflection/register_reflection_keywords.rs`.
        "SET BOT REFLECTION".to_string(),
        "REFLECT ON".to_string(),
        "GET REFLECTION INSIGHTS".to_string(),
        // Perception / media: enough to generate a classify-and-file tool from
        // the catalog alone (no shipped implementation required). The bare
        // `CLASSIFY` text form is deliberately absent: `CLASSIFY IMAGE` shares
        // the same Rhai first-token key and shadows it at runtime, so only the
        // forms that actually work are advertised.
        "DESCRIBE IMAGE".to_string(),
        "DESCRIBE VIDEO".to_string(),
        "SPEECH TO TEXT".to_string(),
        // Declarative control.
        "ON EVENT".to_string(),
        "TRANSFER TO HUMAN".to_string(),
        "RETURN".to_string(),
        // Registered engine functions, not multi-word keywords, but the scripts
        // use them as if they were keywords and the reference must teach the
        // exact form (`TODAY`/`NOW` are registered functions, so the call form
        // is what compiles).
        "COUNT".to_string(),
        "SPLIT".to_string(),
        "TRIM".to_string(),
        "UPPER".to_string(),
        "LCASE".to_string(),
        "UCASE".to_string(),
        "LEN".to_string(),
        "REPLACE".to_string(),
        "LEFT".to_string(),
        "STR".to_string(),
        "TODAY".to_string(),
        "NOW".to_string(),
    ]
}

/// Verbs that were advertised before but have no registration, directive or
/// rewrite behind them. Each pair is `(verb, implemented surface to use
/// instead)`; an empty reason means there is no BASIC replacement.
///
/// This list is the honest counterpart to [`get_all_keywords`]: the generator
/// (`scripts/gen_basic_reference.py`) renders it as "unavailable" and its
/// `--check` mode fails when a name listed here becomes registered, so the
/// entry must be moved back into the catalog instead of left to rot.
pub fn get_unavailable_keywords() -> Vec<(&'static str, &'static str)> {
    vec![
        // The bare spelling is not a compatibility alias: `SMS` has no
        // registration or rewrite. `SEND SMS`/`SEND_SMS` are the forms (#3561).
        ("SMS", "SEND SMS phone, message"),
        (
            "BOT REFLECTION",
            "SET BOT REFLECTION / REFLECT ON / GET REFLECTION INSIGHTS()",
        ),
        ("USER FACTS", "GET USER FACTS()"),
        (
            "CREATE SITE",
            "no callable BASIC form; use the Vibe site/project API",
        ),
        ("USE MCP", "USE TOOL with a {tool}.mcp.json manifest"),
        ("MCP LIST TOOLS", "USE TOOL with a {tool}.mcp.json manifest"),
        ("MCP INVOKE", "USE TOOL with a {tool}.mcp.json manifest"),
        ("PLAN START", "ORCHESTRATE WORKFLOW + STEP … BOT …"),
        ("PLAN END", "ORCHESTRATE WORKFLOW + STEP … BOT …"),
        (
            "AUTO TASK",
            "no BASIC form; automations run through the AutoTask API",
        ),
        (
            "OPTION A OR B",
            "HEAR menu + IF, or the AutoTask decide API",
        ),
        (
            "DECIDE",
            "no BASIC form; decisions run through the AutoTask decide API",
        ),
        (
            "SECURITY TOOL STATUS",
            "no BASIC form; helper-only in botbasic_system",
        ),
        (
            "SECURITY RUN SCAN",
            "no BASIC form; helper-only in botbasic_system",
        ),
        (
            "SECURITY GET REPORT",
            "no BASIC form; helper-only in botbasic_system",
        ),
        (
            "SECURITY UPDATE DEFINITIONS",
            "no BASIC form; helper-only in botbasic_system",
        ),
        (
            "SECURITY START SERVICE",
            "no BASIC form; helper-only in botbasic_system",
        ),
        (
            "SECURITY STOP SERVICE",
            "no BASIC form; helper-only in botbasic_system",
        ),
        (
            "SECURITY INSTALL TOOL",
            "no BASIC form; helper-only in botbasic_system",
        ),
        (
            "SECURITY HARDENING SCORE",
            "no BASIC form; helper-only in botbasic_system",
        ),
        // Governance and multi-bot phrases the compiler rejects explicitly;
        // the diagnostic text lives next to the scanner in
        // `botbasic_compiler::unsupported_syntax`.
    ]
    .into_iter()
    .chain(
        botbasic_compiler::unsupported_syntax::UNAVAILABLE_STATEMENTS
            .iter()
            .copied(),
    )
    .collect()
}
