//! Category chips for the Mail list and reader (#3482).
//!
//! A category is a name plus an optional colour, applied to messages without
//! moving them. The list shows every category of a conversation as text (the
//! colour is only a marker), and the reader shows the categories of the open
//! conversation. Filtering is a pure predicate over the same assignments, so a
//! filtered view and a row's chips can never disagree.

use std::collections::{HashMap, HashSet};
use uuid::Uuid;

use crate::conversation::Conversation;
use crate::conversation_store::LabelAssignment;

/// A visible category marker. `color` may be empty: the text still names it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct LabelChip {
    pub name: String,
    pub color: String,
}

fn chips(assignments: &[&LabelAssignment]) -> Vec<LabelChip> {
    let mut seen: HashSet<String> = HashSet::new();
    let mut out: Vec<LabelChip> = Vec::new();
    for assignment in assignments {
        let key = assignment.name.to_ascii_lowercase();
        if !seen.insert(key) {
            continue;
        }
        out.push(LabelChip {
            name: assignment.name.clone(),
            color: assignment.color.clone(),
        });
    }
    out
}

/// Chips per conversation id, in alphabetical order (the loader sorts by name).
pub(crate) fn by_conversation(
    assignments: &[LabelAssignment],
    conversations: &[Conversation],
) -> HashMap<Uuid, Vec<LabelChip>> {
    let mut index: HashMap<Uuid, Vec<&LabelAssignment>> = HashMap::new();
    for assignment in assignments {
        index
            .entry(assignment.message_id)
            .or_default()
            .push(assignment);
    }
    let mut out: HashMap<Uuid, Vec<LabelChip>> = HashMap::new();
    for conversation in conversations {
        let mut hits: Vec<&LabelAssignment> = Vec::new();
        for message_id in &conversation.message_ids {
            if let Some(found) = index.get(message_id) {
                hits.extend(found.iter().copied());
            }
        }
        if !hits.is_empty() {
            out.insert(conversation.id, chips(&hits));
        }
    }
    out
}

/// Chips for one open conversation, oldest → newest message order.
pub(crate) fn for_messages(
    assignments: &[LabelAssignment],
    message_ids: &[Uuid],
) -> Vec<LabelChip> {
    let wanted: HashSet<Uuid> = message_ids.iter().copied().collect();
    let hits: Vec<&LabelAssignment> = assignments
        .iter()
        .filter(|assignment| wanted.contains(&assignment.message_id))
        .collect();
    chips(&hits)
}

/// True when the conversation carries any of the requested categories
/// (case-insensitive). An empty list matches everything; two names mean
/// "either category" so several chips can narrow a view together.
pub(crate) fn matches_filter(
    conversation: &Conversation,
    assignments: &[LabelAssignment],
    filters: &[String],
) -> bool {
    let wanted: Vec<&str> = filters
        .iter()
        .map(|filter| filter.trim())
        .filter(|filter| !filter.is_empty())
        .collect();
    if wanted.is_empty() {
        return true;
    }
    let ids: HashSet<Uuid> = conversation.message_ids.iter().copied().collect();
    assignments.iter().any(|assignment| {
        ids.contains(&assignment.message_id)
            && wanted
                .iter()
                .any(|filter| assignment.name.eq_ignore_ascii_case(filter))
    })
}

#[cfg(test)]
mod tests {
    use super::{by_conversation, for_messages, matches_filter, LabelChip};
    use crate::conversation::{build_conversations, MessageFacts};
    use crate::conversation_store::LabelAssignment;
    use chrono::Utc;
    use uuid::Uuid;

    fn conversation() -> crate::conversation::Conversation {
        let facts = [MessageFacts {
            id: Uuid::nil(),
            account_id: Uuid::nil(),
            folder: "INBOX",
            message_id: Some("<a@x.com>"),
            in_reply_to: None,
            references: None,
            subject: "Hello",
            normalized_subject: "Hello",
            from_address: "ana@example.com",
            body_text: Some("body"),
            received_at: Utc::now(),
            is_read: true,
            is_flagged: false,
            has_attachments: false,
        }];
        let mut built = build_conversations(&facts);
        built.remove(0)
    }

    fn assignment(name: &str) -> LabelAssignment {
        LabelAssignment {
            message_id: Uuid::nil(),
            name: name.to_string(),
            color: "#3b82f6".to_string(),
        }
    }

    #[test]
    fn chips_are_named_once_and_keep_text_without_a_colour() {
        let plain = LabelAssignment {
            message_id: Uuid::nil(),
            name: "Projects".to_string(),
            color: String::new(),
        };
        let chips = for_messages(&[assignment("Projects"), plain], &[Uuid::nil()]);
        assert_eq!(
            chips,
            vec![LabelChip {
                name: "Projects".to_string(),
                color: "#3b82f6".to_string()
            }]
        );
    }

    #[test]
    fn a_filter_matches_one_category_case_insensitively() {
        let conversation = conversation();
        let labels = [assignment("projects")];
        assert!(matches_filter(&conversation, &labels, &["Projects".to_string()]));
        assert!(!matches_filter(&conversation, &labels, &["Invoices".to_string()]));
        assert!(matches_filter(&conversation, &labels, &[]));
        assert!(matches_filter(
            &conversation,
            &labels,
            &["Invoices".to_string(), "projects".to_string()]
        ));
    }

    #[test]
    fn a_conversation_inherits_the_categories_of_its_messages() {
        let conversation = conversation();
        let map = by_conversation(&[assignment("Projects")], &[conversation.clone()]);
        assert_eq!(map.len(), 1, "one conversation carries the chip");
        assert_eq!(map[&conversation.id].len(), 1);
    }
}
