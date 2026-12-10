//! Thread grouping and reaction aggregation for meet messages (#3149).
//!
//! Both helpers are pure so the thread/reply/reaction contract is unit tested
//! without a database. The handlers persist the same rules with SQL.

use std::collections::BTreeMap;

use chrono::{DateTime, Utc};
use uuid::Uuid;

use crate::conversation_types::{MessageResponse, ReactionResponse, ReactionSummary};

/// One root message and the replies it owns.
#[derive(Debug, Clone, PartialEq)]
pub struct ThreadGroup {
    pub root_id: Uuid,
    pub reply_count: u32,
    pub last_reply_at: Option<DateTime<Utc>>,
    pub replier_ids: Vec<Uuid>,
}

/// Groups a room's messages by `thread_root_id`.
///
/// A message whose parent is itself unknown (the root was deleted and the FK
/// nulled the column) is treated as a root, so no reply ever disappears from
/// the room view.
pub fn group_threads(messages: &[MessageResponse]) -> Vec<ThreadGroup> {
    let mut groups: BTreeMap<Uuid, ThreadGroup> = BTreeMap::new();
    for message in messages {
        if message.is_deleted {
            continue;
        }
        match message.thread_root_id {
            Some(root_id) => {
                let group = groups.entry(root_id).or_insert_with(|| ThreadGroup {
                    root_id,
                    reply_count: 0,
                    last_reply_at: None,
                    replier_ids: Vec::new(),
                });
                group.reply_count = group.reply_count.saturating_add(1);
                if group
                    .last_reply_at
                    .map_or(true, |last| message.created_at > last)
                {
                    group.last_reply_at = Some(message.created_at);
                }
                if !group.replier_ids.contains(&message.sender_id) {
                    group.replier_ids.push(message.sender_id);
                }
                if group.replier_ids.len() > 3 {
                    group.replier_ids.remove(0);
                }
            }
            None => {
                groups.entry(message.id).or_insert_with(|| ThreadGroup {
                    root_id: message.id,
                    reply_count: 0,
                    last_reply_at: None,
                    replier_ids: Vec::new(),
                });
            }
        }
    }
    groups.into_values().collect()
}

/// The group for one root; replies are already filtered to that thread.
pub fn thread_for(messages: &[MessageResponse], root_id: Uuid) -> Option<ThreadGroup> {
    group_threads(messages)
        .into_iter()
        .find(|group| group.root_id == root_id)
}

/// Threads of a room for one viewer, with their muted flag.
pub async fn list_thread_summaries(
    pool: &crate::conversation_store::DbPool,
    conversation_id: Uuid,
    user_id: Uuid,
) -> Result<
    Vec<crate::conversation_types::ThreadSummary>,
    crate::conversation_errors::ConversationError,
> {
    let messages =
        crate::conversation_message_reads::list_messages_for_grouping(pool, conversation_id)
            .await?;
    let muted =
        crate::conversation_reads::muted_thread_roots(pool, conversation_id, user_id).await?;
    let marker = crate::conversation_reads::last_read_at(pool, conversation_id, user_id).await?;
    Ok(group_threads(&messages)
        .into_iter()
        .map(|group| crate::conversation_types::ThreadSummary {
            unread_count: crate::conversation_unread::count_thread_unread(
                &messages,
                group.root_id,
                user_id,
                marker,
            ),
            muted: muted.contains(&group.root_id),
            root_id: group.root_id,
            reply_count: group.reply_count,
            last_reply_at: group.last_reply_at,
            replier_ids: group.replier_ids,
        })
        .collect())
}

/// Toggles one user's reaction. Adding twice is a no-op; removing an absent
/// reaction is a no-op; counts never double.
pub fn toggle_reaction(
    current: &[ReactionResponse],
    user_id: Uuid,
    reaction: &str,
) -> Vec<ReactionResponse> {
    let mut updated: Vec<ReactionResponse> = current.to_vec();
    let existing = updated
        .iter()
        .position(|item| item.user_id == user_id && item.reaction == reaction);
    match existing {
        Some(index) => {
            updated.remove(index);
        }
        None => updated.push(ReactionResponse {
            user_id,
            reaction: reaction.to_string(),
            timestamp: Utc::now(),
        }),
    }
    updated
}

/// Per-emoji counts plus who reacted, for the message badge.
pub fn reaction_summaries(reactions: &[ReactionResponse]) -> Vec<ReactionSummary> {
    let mut order: Vec<String> = Vec::new();
    let mut users: BTreeMap<String, Vec<Uuid>> = BTreeMap::new();
    for item in reactions {
        if !users.contains_key(&item.reaction) {
            order.push(item.reaction.clone());
        }
        let entry = users.entry(item.reaction.clone()).or_default();
        if !entry.contains(&item.user_id) {
            entry.push(item.user_id);
        }
    }
    order
        .into_iter()
        .filter_map(|reaction| {
            users.remove(&reaction).map(|user_ids| ReactionSummary {
                count: user_ids.len() as u32,
                reaction,
                user_ids,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::{group_threads, reaction_summaries, thread_for, toggle_reaction};
    use crate::conversation_types::{MessageResponse, ReactionResponse};
    use chrono::{Duration, Utc};
    use uuid::Uuid;

    fn message(id: Uuid, root: Option<Uuid>, sender: Uuid, minutes: i64) -> MessageResponse {
        MessageResponse {
            channel_id: None,
            sender_kind: "user".to_string(),
            sender_badge: None,
            id,
            conversation_id: Uuid::new_v4(),
            sender_id: sender,
            sender_name: "tester".to_string(),
            content: "body".to_string(),
            message_type: "text".to_string(),
            reply_to: None,
            thread_root_id: root,
            attachments: Vec::new(),
            mentions: Vec::new(),
            reactions: Vec::new(),
            reaction_summary: Vec::new(),
            reply_count: 0,
            is_pinned: false,
            is_edited: false,
            is_deleted: false,
            created_at: Utc::now() + Duration::minutes(minutes),
            updated_at: Utc::now(),
        }
    }

    #[test]
    fn a_reply_stays_within_its_thread() {
        let root = Uuid::new_v4();
        let ana = Uuid::new_v4();
        let bob = Uuid::new_v4();
        let messages = vec![
            message(root, None, ana, 0),
            message(Uuid::new_v4(), Some(root), bob, 1),
            message(Uuid::new_v4(), Some(root), ana, 2),
        ];
        let groups = group_threads(&messages);
        assert_eq!(groups.len(), 1);
        assert_eq!(groups[0].root_id, root);
        assert_eq!(groups[0].reply_count, 2);
        assert_eq!(groups[0].replier_ids, vec![bob, ana]);
    }

    #[test]
    fn reply_count_ignores_tombstones() {
        let root = Uuid::new_v4();
        let mut deleted = message(Uuid::new_v4(), Some(root), Uuid::new_v4(), 1);
        deleted.is_deleted = true;
        let messages = vec![message(root, None, Uuid::new_v4(), 0), deleted];
        assert_eq!(
            thread_for(&messages, root).map(|group| group.reply_count),
            Some(0)
        );
    }

    #[test]
    fn reaction_toggle_never_duplicates_a_count() {
        let user = Uuid::new_v4();
        let added = toggle_reaction(&[], user, "👍");
        assert_eq!(added.len(), 1);
        let removed = toggle_reaction(&added, user, "👍");
        assert!(removed.is_empty());
        let readded = toggle_reaction(&removed, user, "👍");
        let summary = reaction_summaries(&readded);
        assert_eq!(summary.len(), 1);
        assert_eq!(summary[0].count, 1);
    }

    #[test]
    fn reaction_counts_group_users_per_emoji() {
        let now = Utc::now();
        let reactions = vec![
            ReactionResponse {
                user_id: Uuid::new_v4(),
                reaction: "👍".to_string(),
                timestamp: now,
            },
            ReactionResponse {
                user_id: Uuid::new_v4(),
                reaction: "👍".to_string(),
                timestamp: now,
            },
            ReactionResponse {
                user_id: Uuid::new_v4(),
                reaction: "🎉".to_string(),
                timestamp: now,
            },
        ];
        let summaries = reaction_summaries(&reactions);
        assert_eq!(summaries.len(), 2);
        assert_eq!(summaries[0].reaction, "👍");
        assert_eq!(summaries[0].count, 2);
        assert_eq!(summaries[1].count, 1);
    }
}
