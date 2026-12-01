//! Documented capability matrices, one per shape of messaging platform (#3094).
//!
//! These are the *platform* facts: what a messaging network itself can do.
//! What a bot actually gets is the intersection with the adapter and the
//! connection state (`platform::EffectiveProfile`), so publishing a generous
//! preset here can never make the gateway claim more than it delivers.

use super::capabilities::{CapabilityMatrix, Support};

/// A platform that cannot carry a turn at all — the state the gateway reports
/// before an adapter is compiled in or credentials are stored.
pub const MATRIX_NONE: CapabilityMatrix = CapabilityMatrix {
    voice: Support::No,
    images: Support::No,
    files: Support::No,
    threads: Support::No,
    reactions: Support::No,
    typing: Support::No,
    streaming: Support::No,
};

/// Everything the gateway can express, for transports without a limit.
pub const MATRIX_FULL: CapabilityMatrix = CapabilityMatrix {
    voice: Support::Yes,
    images: Support::Yes,
    files: Support::Yes,
    threads: Support::Yes,
    reactions: Support::Yes,
    typing: Support::Yes,
    streaming: Support::Yes,
};

/// Rich conversational transports with topics/threads and edited streaming.
pub const MATRIX_RICH: CapabilityMatrix = CapabilityMatrix {
    voice: Support::Yes,
    images: Support::Yes,
    files: Support::Yes,
    threads: Support::Yes,
    reactions: Support::Yes,
    typing: Support::Yes,
    streaming: Support::Partial,
};

/// Mobile messengers: media and voice notes, no threading.
pub const MATRIX_CHAT: CapabilityMatrix = CapabilityMatrix {
    voice: Support::Yes,
    images: Support::Yes,
    files: Support::Yes,
    threads: Support::No,
    reactions: Support::Yes,
    typing: Support::Yes,
    streaming: Support::No,
};

/// Messengers whose reaction surface is an emoji toggle on a single bubble.
pub const MATRIX_DM: CapabilityMatrix = CapabilityMatrix {
    voice: Support::Yes,
    images: Support::Yes,
    files: Support::Yes,
    threads: Support::No,
    reactions: Support::Partial,
    typing: Support::Yes,
    streaming: Support::No,
};

/// Instagram: comments thread a reply, DMs carry a smaller file surface.
pub const MATRIX_INSTAGRAM: CapabilityMatrix = CapabilityMatrix {
    voice: Support::Yes,
    images: Support::Yes,
    files: Support::Partial,
    threads: Support::Partial,
    reactions: Support::Yes,
    typing: Support::Partial,
    streaming: Support::No,
};

/// WeChat: media and voice notes, no reactions and no presence signal.
pub const MATRIX_WECHAT: CapabilityMatrix = CapabilityMatrix {
    voice: Support::Yes,
    images: Support::Yes,
    files: Support::Partial,
    threads: Support::No,
    reactions: Support::No,
    typing: Support::No,
    streaming: Support::No,
};

/// KakaoTalk: rich media without reactions or presence.
pub const MATRIX_KAKAO: CapabilityMatrix = CapabilityMatrix {
    voice: Support::Yes,
    images: Support::Yes,
    files: Support::Yes,
    threads: Support::No,
    reactions: Support::No,
    typing: Support::No,
    streaming: Support::No,
};

/// Threema: end-to-end media without reactions.
pub const MATRIX_THREEMA: CapabilityMatrix = CapabilityMatrix {
    voice: Support::Yes,
    images: Support::Yes,
    files: Support::Yes,
    threads: Support::No,
    reactions: Support::No,
    typing: Support::Yes,
    streaming: Support::No,
};

/// Signal: replies exist, reactions are an emoji, no presence signal.
pub const MATRIX_SIGNAL: CapabilityMatrix = CapabilityMatrix {
    voice: Support::Yes,
    images: Support::Yes,
    files: Support::Yes,
    threads: Support::Partial,
    reactions: Support::Partial,
    typing: Support::Yes,
    streaming: Support::No,
};

/// Mastodon: public posts and direct messages, no presence signal.
pub const MATRIX_MASTODON: CapabilityMatrix = CapabilityMatrix {
    voice: Support::No,
    images: Support::Yes,
    files: Support::Yes,
    threads: Support::Partial,
    reactions: Support::Yes,
    typing: Support::No,
    streaming: Support::No,
};

/// Mail: files yes, threads by subject, no typing and no streaming.
pub const MATRIX_MAIL: CapabilityMatrix = CapabilityMatrix {
    voice: Support::Partial,
    images: Support::Partial,
    files: Support::Yes,
    threads: Support::Yes,
    reactions: Support::No,
    typing: Support::No,
    streaming: Support::No,
};

/// A phone call: voice in, voice out, nothing else.
pub const MATRIX_CALL: CapabilityMatrix = CapabilityMatrix {
    voice: Support::Yes,
    images: Support::No,
    files: Support::No,
    threads: Support::No,
    reactions: Support::No,
    typing: Support::No,
    streaming: Support::Yes,
};

/// Text-only transports: SMS, and platforms without a media surface.
pub const MATRIX_TEXT: CapabilityMatrix = CapabilityMatrix {
    voice: Support::No,
    images: Support::No,
    files: Support::No,
    threads: Support::No,
    reactions: Support::No,
    typing: Support::No,
    streaming: Support::No,
};
