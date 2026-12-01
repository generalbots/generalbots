//! Delivery ceilings a messaging platform enforces (#3094).
//!
//! A ceiling is not a suggestion: the delivery planner refuses to send past it
//! and records a degradation note instead, so a Telegram document larger than
//! 20 MB is reported to the sender rather than silently dropped by the
//! platform API.

use serde::Serialize;

/// What one turn may carry on a platform.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct DeliveryLimits {
    pub max_text_chars: usize,
    pub max_file_bytes: u64,
    pub max_voice_seconds: u32,
    pub max_files_per_turn: u8,
}

/// No ceiling at all — the suite socket has none.
pub const LIMITS_FULL: DeliveryLimits = DeliveryLimits {
    max_text_chars: usize::MAX,
    max_file_bytes: u64::MAX,
    max_voice_seconds: u32::MAX,
    max_files_per_turn: u8::MAX,
};

/// Documented ceilings for rich chat platforms.
pub const LIMITS_CHAT: DeliveryLimits = DeliveryLimits {
    max_text_chars: 4096,
    max_file_bytes: 20 * 1024 * 1024,
    max_voice_seconds: 120,
    max_files_per_turn: 10,
};

/// Documented ceilings for the slightly tighter messengers.
pub const LIMITS_MESSENGER: DeliveryLimits = DeliveryLimits {
    max_text_chars: 2000,
    max_file_bytes: 25 * 1024 * 1024,
    max_voice_seconds: 120,
    max_files_per_turn: 5,
};

/// Text-only transports: no file and no voice note.
pub const LIMITS_TEXT: DeliveryLimits = DeliveryLimits {
    max_text_chars: 1600,
    max_file_bytes: 0,
    max_voice_seconds: 0,
    max_files_per_turn: 0,
};

/// Mail carries large attachments but nothing live.
pub const LIMITS_MAIL: DeliveryLimits = DeliveryLimits {
    max_text_chars: usize::MAX,
    max_file_bytes: 25 * 1024 * 1024,
    max_voice_seconds: 600,
    max_files_per_turn: 10,
};

/// A phone call: speech in and out, no files.
pub const LIMITS_CALL: DeliveryLimits = DeliveryLimits {
    max_text_chars: 1200,
    max_file_bytes: 0,
    max_voice_seconds: 900,
    max_files_per_turn: 0,
};

/// Nothing may be delivered — the degradation-only ceiling.
pub const LIMITS_NONE: DeliveryLimits = DeliveryLimits {
    max_text_chars: 0,
    max_file_bytes: 0,
    max_voice_seconds: 0,
    max_files_per_turn: 0,
};

impl DeliveryLimits {
    /// The tighter of the two, so a capability an adapter lacks is never
    /// re-opened by a generous platform profile.
    pub const fn intersect(self, other: Self) -> Self {
        Self {
            max_text_chars: smaller_usize(self.max_text_chars, other.max_text_chars),
            max_file_bytes: smaller_u64(self.max_file_bytes, other.max_file_bytes),
            max_voice_seconds: smaller_u32(self.max_voice_seconds, other.max_voice_seconds),
            max_files_per_turn: smaller_u8(self.max_files_per_turn, other.max_files_per_turn),
        }
    }

    /// Whether a file of `size` may be sent at all.
    pub const fn accepts_bytes(self, size: u64) -> bool {
        self.max_file_bytes > 0 && size <= self.max_file_bytes
    }

    /// Whether a voice note of `seconds` may be sent.
    pub const fn accepts_voice(self, seconds: u32) -> bool {
        self.max_voice_seconds > 0 && seconds <= self.max_voice_seconds
    }
}

const fn smaller_usize(left: usize, right: usize) -> usize {
    if left <= right {
        left
    } else {
        right
    }
}

const fn smaller_u64(left: u64, right: u64) -> u64 {
    if left <= right {
        left
    } else {
        right
    }
}

const fn smaller_u32(left: u32, right: u32) -> u32 {
    if left <= right {
        left
    } else {
        right
    }
}

const fn smaller_u8(left: u8, right: u8) -> u8 {
    if left <= right {
        left
    } else {
        right
    }
}

#[cfg(test)]
mod tests {
    use super::{
        LIMITS_CALL, LIMITS_CHAT, LIMITS_FULL, LIMITS_MAIL, LIMITS_MESSENGER, LIMITS_NONE,
        LIMITS_TEXT,
    };

    #[test]
    fn the_tighter_platform_wins_the_intersection() {
        let effective = LIMITS_CHAT.intersect(LIMITS_MESSENGER);
        assert_eq!(effective.max_text_chars, 2000);
        assert_eq!(effective.max_voice_seconds, 120);
        assert_eq!(effective.max_files_per_turn, 5);
        assert!(!effective.accepts_voice(121));
        assert!(!effective.accepts_bytes(26 * 1024 * 1024));
    }

    /// A text-only adapter must not gain file delivery by intersecting with a
    /// generous platform — that is how a "supports files" claim would start
    /// outrunning the code.
    #[test]
    fn a_text_only_ceiling_absorbs_file_delivery() {
        let effective = LIMITS_TEXT.intersect(LIMITS_MAIL);
        assert_eq!(effective.max_file_bytes, 0);
        assert!(!effective.accepts_bytes(1024));
        assert!(!effective.accepts_voice(1));
    }

    #[test]
    fn the_unavailable_ceiling_accepts_nothing() {
        assert!(!LIMITS_NONE.accepts_bytes(0));
        assert!(!LIMITS_NONE.accepts_voice(0));
    }

    #[test]
    fn a_call_carries_speech_only() {
        assert!(!LIMITS_CALL.accepts_bytes(1));
        assert!(LIMITS_CALL.accepts_voice(600));
    }

    #[test]
    fn the_suite_socket_has_no_ceiling() {
        assert!(LIMITS_FULL.accepts_bytes(u64::MAX));
        assert!(LIMITS_FULL.accepts_voice(u32::MAX));
    }
}
