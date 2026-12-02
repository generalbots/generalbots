//! The planning stages of one turn (#3094).
//!
//! [`super::plan_delivery`] dispatches here once the connection is known: text
//! first, then the attachments, then the reply target, then the interactive
//! parts. Each stage only ever removes something and records the note the
//! sender reads; none of them can fail the turn.

use botlib::i18n::Locale;

use super::capabilities::Capability;
use super::degradation::{self, DropReason};
use super::delivery::{DeliveryPlan, DeliveryRequest, Dropped};
use super::platform::PlatformProfile;

/// Trims the answer to the platform's ceiling.
pub fn plan_text(plan: &mut DeliveryPlan, request: &DeliveryRequest, locale: &Locale) {
    let profile = plan.platform;
    let limit = plan.effective.limits.max_text_chars;
    if limit == 0 {
        if !request.text.is_empty() {
            let name = profile.localized_name(locale);
            let chars = request.text.chars().count();
            plan.dropped.push(Dropped {
                reason: DropReason::TextTruncated,
                capability: None,
                detail: Some(format!("{chars} characters")),
            });
            plan.notes.push(degradation::limit_note(
                DropReason::TextTruncated,
                &name,
                0,
                locale,
            ));
        }
        plan.text.clear();
        return;
    }

    if request.text.chars().count() > limit {
        let name = profile.localized_name(locale);
        let chars = request.text.chars().count();
        plan.text = truncate_at(&request.text, limit);
        plan.dropped.push(Dropped {
            reason: DropReason::TextTruncated,
            capability: None,
            detail: Some(format!("{chars} characters")),
        });
        plan.notes.push(degradation::limit_note(
            DropReason::TextTruncated,
            &name,
            limit as u64,
            locale,
        ));
    }
}

/// Keeps only the attachments the platform can take.
pub fn plan_attachments(plan: &mut DeliveryPlan, request: &DeliveryRequest, locale: &Locale) {
    let profile = plan.platform;
    let name = profile.localized_name(locale);
    let limits = plan.effective.limits;
    let mut budget = limits.max_files_per_turn;

    for attachment in &request.attachments {
        let Some(capability) = attachment.kind.capability() else {
            continue;
        };

        if plan.effective.is_missing(capability) {
            push_drop(
                plan,
                DropReason::Capability(capability),
                Some(capability),
                Some(attachment.drive_path.clone()),
                locale,
                profile,
            );
            continue;
        }

        if !limits.accepts_bytes(attachment.byte_len) {
            plan.dropped.push(Dropped {
                reason: DropReason::FileTooLarge,
                capability: Some(capability),
                detail: Some(format!("{} bytes", attachment.byte_len)),
            });
            plan.notes.push(degradation::limit_note(
                DropReason::FileTooLarge,
                &name,
                limits.max_file_bytes,
                locale,
            ));
            continue;
        }

        if let Some(seconds) = attachment.duration_seconds {
            if !limits.accepts_voice(seconds) {
                plan.dropped.push(Dropped {
                    reason: DropReason::VoiceTooLong,
                    capability: Some(capability),
                    detail: Some(format!("{seconds} seconds")),
                });
                plan.notes.push(degradation::limit_note(
                    DropReason::VoiceTooLong,
                    &name,
                    u64::from(limits.max_voice_seconds),
                    locale,
                ));
                continue;
            }
        }

        if budget == 0 {
            plan.dropped.push(Dropped {
                reason: DropReason::TooManyFiles,
                capability: Some(capability),
                detail: Some(attachment.drive_path.clone()),
            });
            plan.notes.push(degradation::limit_note(
                DropReason::TooManyFiles,
                &name,
                u64::from(limits.max_files_per_turn),
                locale,
            ));
            continue;
        }

        budget -= 1;
        plan.attachments.push(attachment.clone());
    }
}

/// Attaches a reply only when the platform can address the turn it answers.
pub fn plan_reply(plan: &mut DeliveryPlan, request: &DeliveryRequest, locale: &Locale) {
    let Some(reply) = request.reply.as_ref() else {
        return;
    };

    if plan.effective.is_missing(Capability::Threads) {
        let profile = plan.platform;
        plan.reply = None;
        push_drop(
            plan,
            DropReason::Capability(Capability::Threads),
            Some(Capability::Threads),
            None,
            locale,
            profile,
        );
        return;
    }

    if !reply.is_addressable() {
        let profile = plan.platform;
        let name = profile.localized_name(locale);
        plan.reply = None;
        plan.dropped.push(Dropped {
            reason: DropReason::NoReplyTarget,
            capability: None,
            detail: None,
        });
        plan.notes.push(degradation::plain_note(
            DropReason::NoReplyTarget,
            &name,
            locale,
        ));
    }
}

/// Typing indicators and streaming both degrade on their own.
pub fn plan_interactivity(plan: &mut DeliveryPlan, request: &DeliveryRequest, locale: &Locale) {
    let profile = plan.platform;
    plan.typing = request.wants_typing && plan.effective.supports(Capability::Typing);
    plan.streaming = request.wants_streaming && plan.effective.supports(Capability::Streaming);

    if request.wants_typing && !plan.typing {
        push_drop(
            plan,
            DropReason::Capability(Capability::Typing),
            Some(Capability::Typing),
            None,
            locale,
            profile,
        );
    }

    if request.wants_streaming && !plan.streaming {
        push_drop(
            plan,
            DropReason::Capability(Capability::Streaming),
            Some(Capability::Streaming),
            None,
            locale,
            profile,
        );
    }
}

/// Records one dropped item and the note that travels with the answer.
pub fn push_drop(
    plan: &mut DeliveryPlan,
    reason: DropReason,
    capability: Option<Capability>,
    detail: Option<String>,
    locale: &Locale,
    profile: &'static PlatformProfile,
) {
    let name = profile.localized_name(locale);
    let note = match reason.capability() {
        Some(missing) => degradation::capability_note(missing, &name, locale),
        None => degradation::plain_note(reason, &name, locale),
    };
    plan.dropped.push(Dropped {
        reason,
        capability,
        detail,
    });
    plan.notes.push(note);
}

/// Trims `text` to at most `max_chars` characters on a character boundary, so a
/// multi-byte answer is never sliced mid-codepoint.
fn truncate_at(text: &str, max_chars: usize) -> String {
    if text.chars().count() <= max_chars {
        return text.to_string();
    }
    let byte = text
        .char_indices()
        .nth(max_chars)
        .map_or(text.len(), |(index, _)| index);
    text[..byte].to_string()
}
