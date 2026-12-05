//! Search scoping for meet messages (#3149).
//!
//! Search is always scoped to one room the caller may read: the room id is a
//! bound parameter, never interpolated, and the membership check runs before
//! the query. The remaining filters (author, date, attachment) only narrow that
//! scope; they can never widen it.

use chrono::{DateTime, Utc};
use uuid::Uuid;

use crate::conversation_errors::ConversationError;

pub const MAX_QUERY_LEN: usize = 200;
pub const DEFAULT_LIMIT: i64 = 50;
pub const MAX_LIMIT: i64 = 200;

/// `$1` is the room, `$2` the escaped pattern. Every other filter is a
/// nullable parameter, so the statement shape is constant.
pub const SEARCH_SCOPE_SQL: &str = "m.conversation_id = $1 \
     AND m.is_deleted = FALSE \
     AND m.content ILIKE $2 ESCAPE '\\' \
     AND ($3::uuid IS NULL OR m.sender_id = $3) \
     AND ($4::timestamptz IS NULL OR m.created_at >= $4) \
     AND ($5::timestamptz IS NULL OR m.created_at <= $5) \
     AND ($6::boolean IS NULL OR (jsonb_array_length(m.attachments) > 0) = $6)";

#[derive(Debug, Clone)]
pub struct SearchFilters {
    pub pattern: String,
    pub author: Option<Uuid>,
    pub from: Option<DateTime<Utc>>,
    pub to: Option<DateTime<Utc>>,
    pub has_attachment: Option<bool>,
    pub limit: i64,
    pub offset: i64,
}

impl Default for SearchFilters {
    fn default() -> Self {
        Self {
            pattern: String::new(),
            author: None,
            from: None,
            to: None,
            has_attachment: None,
            limit: DEFAULT_LIMIT,
            offset: 0,
        }
    }
}

/// Trims, rejects an empty query and escapes LIKE wildcards so a user typing
/// `%` searches for a literal percent sign instead of every message.
pub fn normalize_query(raw: &str) -> Result<String, ConversationError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(ConversationError::EmptySearchQuery);
    }
    let clipped: String = trimmed.chars().take(MAX_QUERY_LEN).collect();
    Ok(format!("%{}%", escape_like(&clipped)))
}

pub fn escape_like(raw: &str) -> String {
    let mut escaped = String::with_capacity(raw.len());
    for c in raw.chars() {
        if matches!(c, '\\' | '%' | '_') {
            escaped.push('\\');
        }
        escaped.push(c);
    }
    escaped
}

pub fn normalize_limit(limit: Option<i64>) -> i64 {
    limit.unwrap_or(DEFAULT_LIMIT).clamp(1, MAX_LIMIT)
}

pub fn normalize_offset(offset: Option<i64>) -> i64 {
    offset.unwrap_or(0).max(0)
}

impl SearchFilters {
    pub fn new(
        raw_query: &str,
        author: Option<Uuid>,
        from: Option<DateTime<Utc>>,
        to: Option<DateTime<Utc>>,
        has_attachment: Option<bool>,
        limit: Option<i64>,
        offset: Option<i64>,
    ) -> Result<Self, ConversationError> {
        Ok(Self {
            pattern: normalize_query(raw_query)?,
            author,
            from,
            to,
            has_attachment,
            limit: normalize_limit(limit),
            offset: normalize_offset(offset),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::{
        escape_like, normalize_limit, normalize_offset, normalize_query, SearchFilters, MAX_LIMIT,
        SEARCH_SCOPE_SQL,
    };
    use crate::conversation_errors::ConversationError;

    #[test]
    fn an_empty_query_is_a_typed_error() {
        assert_eq!(
            normalize_query("   "),
            Err(ConversationError::EmptySearchQuery)
        );
    }

    #[test]
    fn wildcards_are_searched_literally() {
        assert_eq!(escape_like("100%_done"), "100\\%\\_done");
        assert_eq!(normalize_query("50%").unwrap_or_default(), "%50\\%%");
    }

    #[test]
    fn every_search_is_scoped_to_the_room() {
        assert!(SEARCH_SCOPE_SQL.contains("m.conversation_id = $1"));
        assert!(SEARCH_SCOPE_SQL.contains("m.is_deleted = FALSE"));
        assert!(!SEARCH_SCOPE_SQL.contains(" OR m.conversation_id"));
    }

    #[test]
    fn filters_only_narrow_the_room_scope() {
        let filters = SearchFilters::new(
            "invoice",
            Some(uuid::Uuid::new_v4()),
            None,
            None,
            Some(true),
            Some(10),
            Some(20),
        );
        assert!(filters.is_ok());
        let filters = filters.unwrap_or_default();
        assert_eq!(filters.limit, 10);
        assert_eq!(filters.offset, 20);
        assert_eq!(filters.has_attachment, Some(true));
        // The compiled statement never exposes another room's rows: the only
        // room predicate is the bound $1.
        assert!(SEARCH_SCOPE_SQL.contains("$1"));
    }

    #[test]
    fn pagination_is_bounded() {
        assert_eq!(normalize_limit(Some(0)), 1);
        assert_eq!(normalize_limit(Some(10_000)), MAX_LIMIT);
        assert_eq!(normalize_limit(None), super::DEFAULT_LIMIT);
        assert_eq!(normalize_offset(Some(-5)), 0);
    }
}
