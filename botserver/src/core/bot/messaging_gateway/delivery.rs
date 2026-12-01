//! Delivery planning for the messaging gateway (#3094).
//!
//! [`plan_delivery`] is the single place that decides what a turn may send. It
//! applies three ceilings in order — the platform's capability matrix, the
//! platform's delivery limits, and whether the gateway can actually reach the
//! platform for this bot — and records a localized note for everything it
//! refuses to send. The answer itself is never dropped for a missing feature:
//! only the unsupported part is.
//!
//! The stages live in [`super::planning`], the per-turn guards in
//! [`super::guards`], and the tests in `delivery_tests.rs`.

use botlib::i18n::Locale;

use super::capabilities::Capability;
use super::degradation::{self, DropReason};
use super::platform::{ConnectionState, EffectiveProfile, PlatformProfile};
use super::session::ChatSessionKey;
use super::turn::{Attachment, OutboundTurn, ReplyTarget};

use super::planning::{plan_attachments, plan_interactivity, plan_reply, plan_text, push_drop};

/// One answer for one chat on one platform.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct DeliveryRequest {
    pub platform: String,
    /// The chat the answer belongs to.
    #[serde(default)]
    pub chat_id: String,
    /// The thread inside that chat, when the answer is a reply.
    #[serde(default)]
    pub thread_id: Option<String>,
    /// The turn the answer belongs to, for the typing and answer guards.
    #[serde(default)]
    pub turn_id: String,
    pub text: String,
    pub attachments: Vec<Attachment>,
    pub reply: Option<ReplyTarget>,
    pub wants_typing: bool,
    pub wants_streaming: bool,
}

impl DeliveryRequest {
    /// A plain answer for one platform.
    pub fn text(platform: &str, text: &str) -> Self {
        Self {
            platform: platform.to_string(),
            chat_id: String::new(),
            thread_id: None,
            turn_id: String::new(),
            text: text.to_string(),
            attachments: Vec::new(),
            reply: None,
            wants_typing: false,
            wants_streaming: false,
        }
    }
}

/// What the gateway will do after the ceilings are applied.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct DeliveryPlan {
    pub platform: &'static PlatformProfile,
    pub effective: EffectiveProfile,
    pub text: String,
    pub attachments: Vec<Attachment>,
    pub reply: Option<ReplyTarget>,
    pub typing: bool,
    pub streaming: bool,
    pub dropped: Vec<Dropped>,
    pub notes: Vec<String>,
}

/// One thing the platform could not take.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct Dropped {
    pub reason: DropReason,
    pub capability: Option<Capability>,
    /// What was refused — a drive path or a size, never a credential.
    pub detail: Option<String>,
}

impl DeliveryPlan {
    /// Whether a turn may still be delivered after the ceilings are applied.
    pub fn is_deliverable(&self) -> bool {
        self.effective.connection.is_ready()
    }

    /// The reasons this turn lost something, in the order they happened.
    pub fn drop_reasons(&self) -> Vec<DropReason> {
        self.dropped.iter().map(|dropped| dropped.reason).collect()
    }

    /// The outbound turn an adapter receives.
    pub fn into_turn(self, key: ChatSessionKey) -> OutboundTurn {
        let session_id = key.session_id();
        OutboundTurn {
            key,
            session_id,
            text: self.text,
            attachments: self.attachments,
            reply: self.reply,
            is_final: true,
            chunk_index: None,
        }
    }

    /// Every note the sender reads, joined into one message.
    pub fn notes_text(&self) -> String {
        self.notes.join("\n")
    }
}

/// Plans one answer for one platform.
///
/// The locale is the bot's own: a channel sender has no `users` row, so the
/// bot/workspace language is the only signal available (the same rule
/// `botlib::i18n::locale_from_config` documents).
pub fn plan_delivery(
    profile: &'static PlatformProfile,
    connection: ConnectionState,
    request: &DeliveryRequest,
    locale: &Locale,
) -> DeliveryPlan {
    let effective = EffectiveProfile::resolve(profile, connection);
    let mut plan = DeliveryPlan {
        platform: profile,
        effective,
        text: request.text.clone(),
        attachments: Vec::new(),
        reply: request.reply.clone(),
        typing: false,
        streaming: false,
        dropped: Vec::new(),
        notes: Vec::new(),
    };

    match connection {
        ConnectionState::Unknown => {
            plan.dropped.push(Dropped {
                reason: DropReason::UnknownPlatform,
                capability: None,
                detail: Some(request.platform.clone()),
            });
            plan.notes.push(degradation::unknown_platform_note(
                &request.platform,
                locale,
            ));
            plan.text.clear();
            return plan;
        }
        ConnectionState::AdapterUnavailable => {
            push_drop(
                &mut plan,
                DropReason::AdapterUnavailable,
                None,
                None,
                locale,
                profile,
            );
            plan.text.clear();
            return plan;
        }
        ConnectionState::MissingCredentials => {
            push_drop(
                &mut plan,
                DropReason::NoCredentials,
                None,
                None,
                locale,
                profile,
            );
            plan.text.clear();
            return plan;
        }
        ConnectionState::Ready => {}
    }

    plan_text(&mut plan, request, locale);
    plan_attachments(&mut plan, request, locale);
    plan_reply(&mut plan, request, locale);
    plan_interactivity(&mut plan, request, locale);
    plan
}

#[cfg(test)]
#[path = "delivery_tests.rs"]
mod tests;
