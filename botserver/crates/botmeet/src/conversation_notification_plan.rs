//! Pure notification rules for meet messages (#3150).
//!
//! Deciding *who* to tell and *why* is a pure function of the roster, the
//! thread follows, the author and each recipient's preference. Keeping it here
//! makes the guarantees — never the author, never a muted thread, one row per
//! event, mentions-only suppresses plain messages — testable without a
//! database. `conversation_notifications` only persists the result.

use std::collections::HashMap;

use uuid::Uuid;

use crate::conversation_errors::ConversationError;

/// Why a person is being told about a message, highest priority first.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NotificationKind {
    Mention,
    Reply,
    ThreadReply,
    Message,
}

impl NotificationKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Mention => "mention",
            Self::Reply => "reply",
            Self::ThreadReply => "thread_reply",
            Self::Message => "message",
        }
    }

    fn rank(self) -> u8 {
        match self {
            Self::Mention => 3,
            Self::Reply => 2,
            Self::ThreadReply => 1,
            Self::Message => 0,
        }
    }

    pub fn from_stored(raw: &str) -> Self {
        match raw {
            "reply" => Self::Reply,
            "thread_reply" => Self::ThreadReply,
            "message" => Self::Message,
            _ => Self::Mention,
        }
    }
}

impl std::fmt::Display for NotificationKind {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Per user, per room attention preference.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NotificationPreference {
    /// Every new message in the room.
    All,
    /// Mentions, replies to my message and replies in a thread I follow.
    Mentions,
    /// Nothing.
    Muted,
}

impl NotificationPreference {
    /// The default when a member has never chosen.
    pub const DEFAULT: Self = Self::Mentions;

    pub fn as_str(self) -> &'static str {
        match self {
            Self::All => "all",
            Self::Mentions => "mentions",
            Self::Muted => "muted",
        }
    }

    pub fn from_raw(raw: &str) -> Result<Self, ConversationError> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "all" => Ok(Self::All),
            "mentions" => Ok(Self::Mentions),
            "muted" => Ok(Self::Muted),
            _ => Err(ConversationError::InvalidNotificationMode),
        }
    }

    pub fn allows(self, kind: NotificationKind) -> bool {
        match self {
            Self::All => true,
            Self::Mentions => kind != NotificationKind::Message,
            Self::Muted => false,
        }
    }
}

/// One recipient plus the reason they are told.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NotificationCandidate {
    pub user_id: Uuid,
    pub kind: NotificationKind,
}

/// Everything the decision needs. `muted_thread_users` is only populated when
/// the message belongs to a thread root the user muted.
#[derive(Debug)]
pub struct NotificationInput<'a> {
    pub author_id: Uuid,
    /// Active room members; only these may receive a plain `message` notice.
    pub members: &'a [Uuid],
    pub mentioned: &'a [Uuid],
    pub replied_to_author: Option<Uuid>,
    pub thread_root_author: Option<Uuid>,
    pub thread_followers: &'a [Uuid],
    pub muted_thread_users: &'a [Uuid],
    pub preferences: &'a HashMap<Uuid, NotificationPreference>,
}

/// Applies author exclusion, thread mute, preference mode and dedupe, and
/// keeps the highest-priority reason per recipient.
pub fn plan_notifications(input: &NotificationInput<'_>) -> Vec<NotificationCandidate> {
    let mut users: Vec<Uuid> = input.members.to_vec();
    users.extend_from_slice(input.mentioned);
    users.extend_from_slice(input.thread_followers);
    if let Some(user_id) = input.replied_to_author {
        users.push(user_id);
    }
    if let Some(user_id) = input.thread_root_author {
        users.push(user_id);
    }
    users.sort_unstable();
    users.dedup();

    let mut chosen: HashMap<Uuid, NotificationKind> = HashMap::new();
    for user_id in users {
        let kind = if input.mentioned.contains(&user_id) {
            NotificationKind::Mention
        } else if input.replied_to_author == Some(user_id) {
            NotificationKind::Reply
        } else if input.thread_root_author == Some(user_id)
            || input.thread_followers.contains(&user_id)
        {
            NotificationKind::ThreadReply
        } else if input.members.contains(&user_id) {
            NotificationKind::Message
        } else {
            // A follow row can outlive membership; only members are told.
            continue;
        };
        consider(input, &mut chosen, user_id, kind);
    }
    let mut candidates: Vec<NotificationCandidate> = chosen
        .into_iter()
        .map(|(user_id, kind)| NotificationCandidate { user_id, kind })
        .collect();
    candidates.sort_by_key(|candidate| candidate.user_id);
    candidates
}

fn consider(
    input: &NotificationInput<'_>,
    chosen: &mut HashMap<Uuid, NotificationKind>,
    user_id: Uuid,
    kind: NotificationKind,
) {
    if user_id.is_nil() || user_id == input.author_id {
        return;
    }
    if input.muted_thread_users.contains(&user_id) {
        return;
    }
    let preference = input
        .preferences
        .get(&user_id)
        .copied()
        .unwrap_or(NotificationPreference::DEFAULT);
    if !preference.allows(kind) {
        return;
    }
    chosen
        .entry(user_id)
        .and_modify(|existing| {
            if kind.rank() > existing.rank() {
                *existing = kind;
            }
        })
        .or_insert(kind);
}

#[cfg(test)]
mod tests {
    use super::{plan_notifications, NotificationInput, NotificationKind, NotificationPreference};
    use std::collections::HashMap;
    use uuid::Uuid;

    fn ids() -> (Uuid, Uuid, Uuid) {
        (Uuid::new_v4(), Uuid::new_v4(), Uuid::new_v4())
    }

    fn planned(input: &NotificationInput<'_>) -> Vec<(Uuid, NotificationKind)> {
        plan_notifications(input)
            .into_iter()
            .map(|candidate| (candidate.user_id, candidate.kind))
            .collect()
    }

    #[test]
    fn the_author_is_never_notified() {
        let (author, ana, bob) = ids();
        let members = [author, ana, bob];
        let mentioned = [author, ana];
        let followers = [author];
        let preferences = HashMap::from([
            (author, NotificationPreference::All),
            (bob, NotificationPreference::All),
        ]);
        let input = NotificationInput {
            author_id: author,
            members: &members,
            mentioned: &mentioned,
            replied_to_author: Some(author),
            thread_root_author: Some(author),
            thread_followers: &followers,
            muted_thread_users: &[],
            preferences: &preferences,
        };
        let plan = planned(&input);
        assert!(plan.iter().all(|(user, _)| *user != author));
        assert!(plan
            .iter()
            .any(|(user, kind)| *user == ana && *kind == NotificationKind::Mention));
        assert!(plan
            .iter()
            .any(|(user, kind)| *user == bob && *kind == NotificationKind::Message));
    }

    #[test]
    fn a_muted_thread_does_not_notify_even_a_mention() {
        let (author, ana, bob) = ids();
        let members = [author, ana, bob];
        let mentioned = [ana];
        let followers = [ana];
        let muted = [ana];
        let preferences = HashMap::from([(bob, NotificationPreference::All)]);
        let input = NotificationInput {
            author_id: author,
            members: &members,
            mentioned: &mentioned,
            replied_to_author: Some(ana),
            thread_root_author: Some(ana),
            thread_followers: &followers,
            muted_thread_users: &muted,
            preferences: &preferences,
        };
        let plan = planned(&input);
        assert!(plan.iter().all(|(user, _)| *user != ana));
        assert!(plan.iter().any(|(user, _)| *user == bob));
    }

    #[test]
    fn mentions_only_suppresses_plain_room_messages() {
        let (author, ana, bob) = ids();
        let members = [author, ana, bob];
        let mentioned = [ana];
        let preferences = HashMap::from([(bob, NotificationPreference::Mentions)]);
        let input = NotificationInput {
            author_id: author,
            members: &members,
            mentioned: &mentioned,
            replied_to_author: None,
            thread_root_author: None,
            thread_followers: &[],
            muted_thread_users: &[],
            preferences: &preferences,
        };
        assert_eq!(
            planned(&input),
            vec![(ana, NotificationKind::Mention)],
            "bob chose mentions only, so a plain message must not notify him"
        );
    }

    #[test]
    fn one_event_yields_one_notification_per_recipient() {
        let (author, ana, _bob) = ids();
        let members = [author, ana];
        let mentioned = [ana];
        let followers = [ana];
        let preferences = HashMap::from([(ana, NotificationPreference::All)]);
        let input = NotificationInput {
            author_id: author,
            members: &members,
            mentioned: &mentioned,
            replied_to_author: Some(ana),
            thread_root_author: Some(ana),
            thread_followers: &followers,
            muted_thread_users: &[],
            preferences: &preferences,
        };
        let plan = planned(&input);
        let anas: Vec<_> = plan.iter().filter(|(user, _)| *user == ana).collect();
        assert_eq!(anas.len(), 1);
        assert_eq!(anas[0].1, NotificationKind::Mention);
    }

    #[test]
    fn a_muted_room_notifies_nobody() {
        let (author, ana, bob) = ids();
        let members = [author, ana, bob];
        let mentioned = [ana, bob];
        let preferences = HashMap::from([
            (ana, NotificationPreference::Muted),
            (bob, NotificationPreference::Muted),
        ]);
        let input = NotificationInput {
            author_id: author,
            members: &members,
            mentioned: &mentioned,
            replied_to_author: None,
            thread_root_author: None,
            thread_followers: &[],
            muted_thread_users: &[],
            preferences: &preferences,
        };
        assert!(planned(&input).is_empty());
    }

    #[test]
    fn each_preference_mode_answers_for_every_reason() {
        assert!(NotificationPreference::All.allows(NotificationKind::Message));
        assert!(!NotificationPreference::Mentions.allows(NotificationKind::Message));
        assert!(NotificationPreference::Mentions.allows(NotificationKind::Reply));
        assert!(!NotificationPreference::Muted.allows(NotificationKind::Mention));
        assert!(NotificationPreference::from_raw("MENTIONS").is_ok());
        assert!(NotificationPreference::from_raw("everything").is_err());
    }
}
