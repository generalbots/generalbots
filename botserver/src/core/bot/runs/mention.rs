//! Mention routing for named agents (#3089).
//!
//! A message inside a group room can name its audience. `@ana` scopes the turn
//! to the named agent `ana`, `@user` escalates to the human, and a handle that
//! names nobody is settled by one documented rule: the turn is neither dropped
//! nor escalated — it is broadcast to the room and the unknown handle is
//! recorded on the turn so the room reports it back to the human. A typo can
//! therefore never stall the room nor silently reach the wrong agent.

/// Reserved handle that always means the human participant of the room.
pub const USER_HANDLE: &str = "user";

/// Longest accepted handle; matches the roster name bound.
pub const MAX_HANDLE_LEN: usize = super::roster::MAX_NAME_LEN;

/// One `@handle` occurrence, in reading order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Mention {
    /// A handle shaped like an agent name.
    Agent(String),
    /// `@user`, in any capitalization.
    User,
    /// A handle that can never name an agent (bad shape, or too long).
    Unknown(String),
}

impl Mention {
    /// Classifies one raw handle. The stored form is normalized to lower case
    /// so `@Ana` and `@ana` reach the same named agent.
    fn parse(handle: &str) -> Self {
        let normalized = normalize_handle(handle);
        if normalized == USER_HANDLE {
            return Self::User;
        }
        let first = normalized.chars().next();
        let shaped = matches!(first, Some(ch) if ch.is_ascii_alphanumeric())
            && normalized.chars().all(|ch| is_handle_char(ch))
            && normalized.chars().count() <= MAX_HANDLE_LEN;
        if shaped {
            Self::Agent(normalized)
        } else {
            Self::Unknown(normalized)
        }
    }

    /// The handle as it is recorded on a turn (`user` for [`Mention::User`]).
    #[must_use]
    pub fn handle(&self) -> &str {
        match self {
            Self::Agent(handle) => handle,
            Self::User => USER_HANDLE,
            Self::Unknown(handle) => handle,
        }
    }
}

/// Normalizes a handle for comparison: trimmed and lower case.
#[must_use]
pub fn normalize_handle(handle: &str) -> String {
    handle.trim().to_lowercase()
}

fn is_handle_char(ch: char) -> bool {
    ch.is_ascii_alphanumeric() || ch == '-' || ch == '_' || ch == '.'
}

/// Extracts every mention of a message in reading order. An `@` that follows a
/// letter or a digit is part of an address, not a mention; a handle ends at the
/// first character that cannot be part of a name.
#[must_use]
pub fn parse_mentions(text: &str) -> Vec<Mention> {
    let mut found: Vec<Mention> = Vec::new();
    let mut after_alphanumeric = false;
    for (index, ch) in text.char_indices() {
        if ch == '@' && !after_alphanumeric {
            let rest = &text[index + ch.len_utf8()..];
            let handle: String = rest.chars().take_while(|ch| is_handle_char(*ch)).collect();
            if !handle.is_empty() {
                found.push(Mention::parse(&handle));
            }
        }
        after_alphanumeric = ch.is_alphanumeric();
    }
    found
}

/// The handles one message names, split by whether the room answers to them.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Named {
    /// Handles the room answers to, in reading order (`user` included).
    pub resolved: Vec<String>,
    /// Handles that name nobody in this room, in reading order.
    pub unresolved: Vec<String>,
}

impl Named {
    /// True when the message pulls the human in.
    #[must_use]
    pub fn names_human(&self) -> bool {
        self.resolved.iter().any(|handle| handle == USER_HANDLE)
    }

    /// The first handle that is a member of the room and not the speaker.
    #[must_use]
    pub fn first_handoff(&self, speaker: Option<&str>) -> Option<String> {
        self.resolved
            .iter()
            .find(|handle| handle.as_str() != USER_HANDLE && Some(handle.as_str()) != speaker)
            .cloned()
    }
}

/// Splits the mentions of one message against the handles present in the room.
/// `known` carries normalized handles.
///
/// This is the documented rule for a handle that names nobody: it is neither
/// dropped nor escalated — it lands in [`Named::unresolved`], so the turn is
/// broadcast to the room and the room reports the handle back to the human.
#[must_use]
pub fn classify(mentions: &[Mention], known: &[String]) -> Named {
    let mut named = Named::default();
    for mention in mentions {
        match mention {
            Mention::User => push_unique(&mut named.resolved, mention.handle().to_string()),
            Mention::Agent(handle) if known.iter().any(|entry| entry == handle) => {
                push_unique(&mut named.resolved, handle.clone());
            }
            Mention::Agent(_) | Mention::Unknown(_) => {
                push_unique(&mut named.unresolved, mention.handle().to_string());
            }
        }
    }
    named
}

fn push_unique(entries: &mut Vec<String>, value: String) {
    if !entries.contains(&value) {
        entries.push(value);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_handles_and_skips_addresses() {
        assert_eq!(
            parse_mentions("@ana please review the draft"),
            vec![Mention::Agent("ana".to_string())]
        );
        assert_eq!(
            parse_mentions("mail ana@example.com, then @bruno,@carla"),
            vec![
                Mention::Agent("bruno".to_string()),
                Mention::Agent("carla".to_string())
            ]
        );
        assert!(parse_mentions("no handle here").is_empty());
    }

    #[test]
    fn user_handle_is_case_insensitive_and_shapes_are_checked() {
        assert_eq!(parse_mentions("ask @User now"), vec![Mention::User]);
        assert_eq!(
            parse_mentions("ping @.hidden"),
            vec![Mention::Unknown(".hidden".to_string())]
        );
        let long = format!("@{}", "a".repeat(MAX_HANDLE_LEN + 1));
        assert!(matches!(
            parse_mentions(&long).first(),
            Some(Mention::Unknown(_))
        ));
    }

    #[test]
    fn classification_resolves_members_and_reports_the_rest() {
        let known = vec!["ana".to_string(), "bruno".to_string()];
        let mentions = parse_mentions("@ana check @ghost and @user, then @bruno,@ana");
        let named = classify(&mentions, &known);
        let expected = vec!["ana".to_string(), "user".to_string(), "bruno".to_string()];
        assert_eq!(named.resolved, expected);
        assert_eq!(named.unresolved, vec!["ghost".to_string()]);
        assert!(named.names_human());
        assert_eq!(named.first_handoff(Some("ana")).as_deref(), Some("bruno"));
        assert_eq!(named.first_handoff(Some("bruno")).as_deref(), Some("ana"));
    }

    #[test]
    fn a_message_without_mentions_classifies_as_empty() {
        let known = vec!["ana".to_string()];
        let named = classify(&parse_mentions("no handle here"), &known);
        assert_eq!(named, Named::default());
        assert!(!named.names_human());
        assert_eq!(named.first_handoff(None), None);
    }
}
