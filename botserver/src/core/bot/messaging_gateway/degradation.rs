//! Graceful degradation notes (#3094).
//!
//! A platform that cannot do something must not fail the turn: the answer the
//! bot produced is still delivered, and a localized note travels with it saying
//! what was left out and why. Every note is a catalogue message in
//! `channels-gateway.ftl`, so a sender reads it in their own language instead
//! of a bracket placeholder.

use botlib::i18n::Locale;

use super::capabilities::Capability;

/// Why one part of a turn could not be sent.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case", tag = "kind", content = "capability")]
pub enum DropReason {
    /// The platform lacks a capability.
    Capability(Capability),
    /// The file is larger than the platform accepts.
    FileTooLarge,
    /// More files than the platform accepts in one answer.
    TooManyFiles,
    /// The voice note is longer than the platform accepts.
    VoiceTooLong,
    /// The answer was longer than the platform accepts and was trimmed.
    TextTruncated,
    /// A reply was requested but the gateway cannot address the turn.
    NoReplyTarget,
    /// The channel id is not in the roster.
    UnknownPlatform,
    /// Vault holds no credentials for the bot on this channel.
    NoCredentials,
    /// No adapter is compiled in this build.
    AdapterUnavailable,
}

impl DropReason {
    /// Catalogue id of the note a sender reads.
    pub const fn message_key(self) -> &'static str {
        match self {
            Self::Capability(capability) => capability.degradation(),
            Self::FileTooLarge => "channel-gateway-degrade-file-too-large",
            Self::TooManyFiles => "channel-gateway-degrade-too-many-files",
            Self::VoiceTooLong => "channel-gateway-degrade-voice-too-long",
            Self::TextTruncated => "channel-gateway-degrade-text-truncated",
            Self::NoReplyTarget => "channel-gateway-degrade-no-reply-target",
            Self::UnknownPlatform => "channel-gateway-degrade-unknown-platform",
            Self::NoCredentials => "channel-gateway-degrade-no-credentials",
            Self::AdapterUnavailable => "channel-gateway-degrade-adapter-unavailable",
        }
    }

    /// The capability this reason removes, when it removes one.
    pub const fn capability(self) -> Option<Capability> {
        match self {
            Self::Capability(capability) => Some(capability),
            _ => None,
        }
    }
}

/// The note for a capability the platform does not have.
pub fn capability_note(capability: Capability, platform_name: &str, locale: &Locale) -> String {
    let label = botlib::i18n::translate(locale, capability.label_key(), &[]);
    botlib::i18n::translate(
        locale,
        capability.degradation(),
        &[("platform", platform_name), ("capability", label.as_str())],
    )
}

/// The note for a ceiling the platform enforces.
pub fn limit_note(reason: DropReason, platform_name: &str, limit: u64, locale: &Locale) -> String {
    let value = limit.to_string();
    botlib::i18n::translate(
        locale,
        reason.message_key(),
        &[("platform", platform_name), ("limit", value.as_str())],
    )
}

/// The note for a reason with no number and no capability in it.
pub fn plain_note(reason: DropReason, platform_name: &str, locale: &Locale) -> String {
    botlib::i18n::translate(locale, reason.message_key(), &[("platform", platform_name)])
}

/// The note for a channel the roster does not know.
pub fn unknown_platform_note(platform: &str, locale: &Locale) -> String {
    botlib::i18n::translate(
        locale,
        DropReason::UnknownPlatform.message_key(),
        &[("platform", platform)],
    )
}

#[cfg(test)]
mod tests {
    use super::super::capabilities::Capability;
    use super::{capability_note, limit_note, plain_note, unknown_platform_note, DropReason};
    use botlib::i18n::Locale;

    /// A missing catalogue entry must not leak a bracket placeholder to the
    /// sender; the gateway ships every key it references in all ten locales.
    #[test]
    fn every_drop_reason_maps_to_a_catalogue_id() {
        for key in [
            DropReason::Capability(Capability::Voice).message_key(),
            DropReason::FileTooLarge.message_key(),
            DropReason::TooManyFiles.message_key(),
            DropReason::VoiceTooLong.message_key(),
            DropReason::TextTruncated.message_key(),
            DropReason::NoReplyTarget.message_key(),
            DropReason::UnknownPlatform.message_key(),
            DropReason::NoCredentials.message_key(),
            DropReason::AdapterUnavailable.message_key(),
        ] {
            assert!(key.starts_with("channel-gateway-degrade-"), "{key}");
        }
    }

    #[test]
    fn a_capability_reason_names_the_capability_it_removes() {
        assert_eq!(
            DropReason::Capability(Capability::Threads).capability(),
            Some(Capability::Threads)
        );
        assert_eq!(DropReason::FileTooLarge.capability(), None);
    }

    #[test]
    fn the_notes_render_without_a_bracket_placeholder() {
        let locale = Locale::new("en").unwrap_or_default();
        let voice = capability_note(Capability::Voice, "Telegram", &locale);
        assert!(!voice.contains('['), "{voice}");
        assert!(voice.contains("Telegram"), "{voice}");

        let size = limit_note(DropReason::FileTooLarge, "Telegram", 20_971_520, &locale);
        assert!(!size.contains('['), "{size}");
        assert!(size.contains("Telegram"), "{size}");

        let plain = plain_note(DropReason::NoReplyTarget, "Telegram", &locale);
        assert!(!plain.contains('['), "{plain}");

        let unknown = unknown_platform_note("carrier-pigeon", &locale);
        assert!(!unknown.contains('['), "{unknown}");
        assert!(unknown.contains("carrier-pigeon"), "{unknown}");
    }
}
