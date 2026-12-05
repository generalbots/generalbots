//! Mention parsing and resolution for meet messages (#3149).
//!
//! `@name` resolves only against active room members, so a mention can never
//! reveal a room or a person outside it. `@channel` reaches every member and is
//! restricted to moderators/owners; mentioning a name that is not a member is
//! not an error, it simply does not resolve (nobody is notified).

use uuid::Uuid;

use crate::conversation_access::{MemberRole, RoomMember};
use crate::conversation_errors::ConversationError;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MentionKind {
    User,
    Group,
    Channel,
}

impl MentionKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::User => "user",
            Self::Group => "group",
            Self::Channel => "channel",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedMention {
    pub kind: MentionKind,
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedMention {
    pub kind: MentionKind,
    pub label: String,
    pub user_ids: Vec<Uuid>,
}

const MAX_MENTION_LEN: usize = 64;
/// `@all` and `@here` are the same broadcast as `@channel` (Slack/Discord
/// compatibility); all three require a moderator.
const BROADCAST_NAMES: [&str; 3] = ["channel", "all", "here"];

fn is_name_char(c: char) -> bool {
    c.is_alphanumeric() || matches!(c, '_' | '-' | '.')
}

/// Extracts `@mentions` from message text.
///
/// An `@` glued to a word (`ana@example.com`) is an address, not a mention.
/// Mentions are deduplicated case-insensitively so a message that writes
/// `@Ana` twice notifies once.
pub fn parse_mentions(content: &str) -> Vec<ParsedMention> {
    let mut found: Vec<ParsedMention> = Vec::new();
    let mut seen: Vec<String> = Vec::new();
    let chars: Vec<char> = content.chars().collect();
    let mut index = 0;
    while index < chars.len() {
        if chars[index] != '@' {
            index += 1;
            continue;
        }
        let glued = index > 0 && (chars[index - 1].is_alphanumeric() || chars[index - 1] == '@');
        if glued {
            index += 1;
            continue;
        }
        let start = index + 1;
        let mut end = start;
        while end < chars.len() && is_name_char(chars[end]) {
            end += 1;
        }
        let raw: String = chars[start..end].iter().collect();
        let name = raw.trim_end_matches('.').to_string();
        index = end.max(index + 1);
        if name.is_empty() || name.len() > MAX_MENTION_LEN {
            continue;
        }
        let lowered = name.to_ascii_lowercase();
        let key = lowered.clone();
        if seen.contains(&key) {
            continue;
        }
        seen.push(key);
        let kind = if BROADCAST_NAMES.contains(&lowered.as_str()) {
            MentionKind::Channel
        } else {
            MentionKind::User
        };
        found.push(ParsedMention { kind, name });
    }
    found
}

/// Resolves parsed mentions against the room roster.
///
/// The roster passed in is already membership-filtered; a non-member can never
/// appear in `user_ids`. A name matching a member role (`@moderators`) becomes
/// a group mention; an unknown name resolves to nobody.
pub fn resolve_mentions(
    parsed: &[ParsedMention],
    members: &[RoomMember],
    author_role: MemberRole,
) -> Result<Vec<ResolvedMention>, ConversationError> {
    let mut resolved: Vec<ResolvedMention> = Vec::new();
    for mention in parsed {
        match mention.kind {
            MentionKind::Channel => {
                if !author_role.can_mention_channel() {
                    return Err(ConversationError::MentionForbidden);
                }
                let mut ids: Vec<Uuid> = members.iter().map(|m| m.user_id).collect();
                ids.sort_unstable();
                ids.dedup();
                resolved.push(ResolvedMention {
                    kind: MentionKind::Channel,
                    label: "channel".to_string(),
                    user_ids: ids,
                });
            }
            MentionKind::User | MentionKind::Group => {
                let lowered = mention.name.to_ascii_lowercase();
                let direct: Vec<Uuid> = members
                    .iter()
                    .filter(|member| {
                        member.name.to_ascii_lowercase() == lowered
                            || member.user_id.to_string() == lowered
                    })
                    .map(|member| member.user_id)
                    .collect();
                if !direct.is_empty() {
                    let mut ids = direct;
                    ids.sort_unstable();
                    ids.dedup();
                    resolved.push(ResolvedMention {
                        kind: MentionKind::User,
                        label: mention.name.clone(),
                        user_ids: ids,
                    });
                    continue;
                }
                let group_role = group_role_for(&lowered);
                if let Some(role) = group_role {
                    let mut ids: Vec<Uuid> = members
                        .iter()
                        .filter(|member| member.role == role)
                        .map(|member| member.user_id)
                        .collect();
                    ids.sort_unstable();
                    ids.dedup();
                    if !ids.is_empty() {
                        resolved.push(ResolvedMention {
                            kind: MentionKind::Group,
                            label: mention.name.clone(),
                            user_ids: ids,
                        });
                    }
                }
                // Unknown name: intentionally silent, not an error.
            }
        }
    }
    Ok(resolved)
}

fn group_role_for(name: &str) -> Option<MemberRole> {
    match name {
        "owners" | "owner" => Some(MemberRole::Owner),
        "moderators" | "moderator" | "admins" | "admin" => Some(MemberRole::Moderator),
        "members" | "member" => Some(MemberRole::Member),
        _ => None,
    }
}

/// Flat, deduplicated recipient list used for notification and for the stored
/// `mentions` column.
pub fn mention_recipients(resolved: &[ResolvedMention]) -> Vec<Uuid> {
    let mut ids: Vec<Uuid> = resolved
        .iter()
        .flat_map(|mention| mention.user_ids.iter().copied())
        .collect();
    ids.sort_unstable();
    ids.dedup();
    ids
}

#[cfg(test)]
mod tests {
    use super::{mention_recipients, parse_mentions, resolve_mentions, MentionKind, ParsedMention};
    use crate::conversation_access::{MemberRole, RoomMember};
    use crate::conversation_errors::ConversationError;
    use uuid::Uuid;

    fn ana() -> Uuid {
        Uuid::parse_str("aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa").unwrap_or(Uuid::nil())
    }

    fn bob() -> Uuid {
        Uuid::parse_str("bbbbbbbb-bbbb-bbbb-bbbb-bbbbbbbbbbbb").unwrap_or(Uuid::nil())
    }

    fn roster() -> Vec<RoomMember> {
        vec![
            RoomMember {
                user_id: ana(),
                name: "Ana".to_string(),
                role: MemberRole::Moderator,
            },
            RoomMember {
                user_id: bob(),
                name: "bob".to_string(),
                role: MemberRole::Member,
            },
        ]
    }

    #[test]
    fn parses_user_and_channel_mentions() {
        let parsed = parse_mentions("hi @Ana, please check @channel and @bob");
        assert_eq!(parsed.len(), 3);
        assert_eq!(parsed[0].kind, MentionKind::User);
        assert_eq!(parsed[0].name, "Ana");
        assert_eq!(parsed[1].kind, MentionKind::Channel);
        assert_eq!(parsed[2].name, "bob");
    }

    #[test]
    fn an_email_address_is_not_a_mention() {
        let parsed = parse_mentions("write to ana@example.com about @bob");
        assert_eq!(parsed.len(), 1);
        assert_eq!(parsed[0].name, "bob");
    }

    #[test]
    fn duplicate_mentions_are_parsed_once() {
        let parsed = parse_mentions("@ana @ANA @Ana");
        assert_eq!(parsed.len(), 1);
        assert_eq!(parsed[0].name, "ana");
    }

    #[test]
    fn resolution_only_uses_room_members() {
        let parsed = vec![ParsedMention {
            kind: MentionKind::User,
            name: "carol".to_string(),
        }];
        let resolved = resolve_mentions(&parsed, &roster(), MemberRole::Member);
        assert!(resolved.unwrap_or_default().is_empty());
    }

    #[test]
    fn channel_mention_is_refused_for_plain_members() {
        let parsed = parse_mentions("@channel stand up");
        let result = resolve_mentions(&parsed, &roster(), MemberRole::Member);
        assert_eq!(result, Err(ConversationError::MentionForbidden));
    }

    #[test]
    fn channel_mention_reaches_every_member_once() {
        let parsed = parse_mentions("@channel @bob");
        let resolved = resolve_mentions(&parsed, &roster(), MemberRole::Moderator);
        let resolved = resolved.unwrap_or_default();
        let recipients = mention_recipients(&resolved);
        assert_eq!(recipients.len(), 2);
        assert!(recipients.contains(&ana()));
        assert!(recipients.contains(&bob()));
    }

    #[test]
    fn group_mention_resolves_by_member_role() {
        let parsed = parse_mentions("@moderators review");
        let resolved = resolve_mentions(&parsed, &roster(), MemberRole::Member);
        let resolved = resolved.unwrap_or_default();
        assert_eq!(resolved.len(), 1);
        assert_eq!(resolved[0].kind, MentionKind::Group);
        assert_eq!(resolved[0].user_ids, vec![ana()]);
    }
}
