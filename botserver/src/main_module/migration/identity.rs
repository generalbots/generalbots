//! Where an imported item lands, derived from its identity and the tenant.
//!
//! One function per object type, all deterministic: the same item imported
//! twice resolves to the same target, which is what makes the writes
//! idempotent (a re-import finds its own rows and skips them) instead of
//! merely unlikely to collide. `plan` uses these functions to look an item up
//! and `store` uses them to write it, so the two can never disagree.

use uuid::Uuid;

use super::bundle::{MAX_PATH, MAX_TOOL_NAME};
use super::scope::TenantScope;
use super::scope::DRIVE_PREFIX;

/// Namespace the deterministic ids are derived in. Fixed, so an id survives a
/// redeploy of the importer.
const IMPORT_NAMESPACE: &str = "gb-migration-import";

/// Session row that carries one imported conversation. Deterministic, so a
/// re-import addresses the same row.
pub fn session_id(scope: &TenantScope, source_key: &str) -> Uuid {
    Uuid::new_v5(
        &Uuid::NAMESPACE_DNS,
        format!(
            "{IMPORT_NAMESPACE}:conversation:{}:{}",
            scope.branch_id, source_key
        )
        .as_bytes(),
    )
}

/// One imported message. Deterministic from its session and its index, so a
/// re-import cannot append a second copy of the same turn.
pub fn message_id(session_id: Uuid, index: usize) -> Uuid {
    Uuid::new_v5(
        &Uuid::NAMESPACE_DNS,
        format!("{IMPORT_NAMESPACE}:message:{session_id}:{index}").as_bytes(),
    )
}

/// The bot-memory key an imported note is stored under.
///
/// The prefix keeps an imported note apart from a note the bot wrote itself,
/// so a re-import (and the dry-run that looks for it) can find exactly its own
/// rows inside the shared memory table.
pub fn memory_key(source_key: &str) -> String {
    format!("migration-import:{source_key}")
}

/// The tool name an imported skill tool is registered under.
///
/// `basic_tools` is unique on `(bot_id, tool_name)`, so an imported tool that
/// shares its name with a native one would overwrite it. The slug prefix keeps
/// the two apart, and the bound keeps the column inside its declared length.
pub fn tool_name(slug: &str, tool: &str) -> String {
    let prefix = bounded(slug, MAX_TOOL_NAME - 1);
    let suffix = bounded(tool, MAX_TOOL_NAME - 1);
    format!("{prefix}-{suffix}")
}

/// Drive-relative path an imported file lands at, inside this bot's
/// `migration-import/files/` area.
///
/// The path carries the item identity *and* its content fingerprint: the same
/// bundle entry always resolves to the same object (so a re-import is a no-op),
/// while a file whose content changed resolves to a new one (so an update is
/// visible instead of silently keeping the stale copy).
pub fn file_path(source_key: &str, fingerprint: &str, file_name: &str) -> String {
    format!("{DRIVE_PREFIX}{}", file_relative_path(source_key, fingerprint, file_name))
}

/// The same path relative to the importer's area, for callers that already add
/// [`DRIVE_PREFIX`] through [`TenantScope::key`]. Passing the prefixed form to
/// `scope.key` wrote the object under `migration-import/migration-import/…`
/// while the index row and the report named the single-prefix path, so Drive
/// listed a file whose bytes were somewhere else.
pub fn file_relative_path(source_key: &str, fingerprint: &str, file_name: &str) -> String {
    format!("files/{source_key}/{fingerprint}/{file_name}")
}

/// The `drive_files` index row of an imported file. The table is unique on
/// `(branch_id, path)`, and `path` stores the full store key.
pub fn file_index_path(
    scope: &TenantScope,
    source_key: &str,
    fingerprint: &str,
    file_name: &str,
) -> String {
    scope
        .location
        .key_for(&file_path(source_key, fingerprint, file_name))
}

/// Deterministic id of one `drive_files` row.
pub fn file_index_id(scope: &TenantScope, source_key: &str) -> Uuid {
    Uuid::new_v5(
        &Uuid::NAMESPACE_DNS,
        format!("{IMPORT_NAMESPACE}:file:{}:{}", scope.branch_id, source_key).as_bytes(),
    )
}

/// Reduces a declared identifier to a bounded, path-safe token.
fn bounded(value: &str, max: usize) -> String {
    let mut out = String::new();
    for character in value.chars() {
        if out.len() >= max {
            break;
        }
        if character.is_ascii_alphanumeric() || matches!(character, '-' | '_' | '.') {
            out.push(character);
        } else {
            out.push('-');
        }
    }
    if out.is_empty() {
        out.push('-');
    }
    out
}

/// File name of an imported file: the last segment of its declared path,
/// bounded. A declared traversal cannot survive the reduction.
pub fn file_name(path: &str) -> String {
    let last = path.rsplit('/').next().unwrap_or(path);
    bounded(last, MAX_PATH)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scope() -> TenantScope {
        TenantScope {
            org_id: Uuid::nil(),
            branch_id: Uuid::new_v4(),
            bot_id: Uuid::nil(),
            bot_name: "beiner".to_string(),
            user_id: Uuid::nil(),
            location: botbasic_core::utils::resolve_bot_drive_location(
                "beiner",
                Some("beiner"),
                Some("beiner"),
            ),
        }
    }

    #[test]
    fn the_same_item_resolves_to_the_same_target() {
        let scope = scope();
        let first = session_id(&scope, "conversation-c1");
        assert_eq!(first, session_id(&scope, "conversation-c1"));
        assert_ne!(first, session_id(&scope, "conversation-c2"));
        assert_ne!(
            session_id(&scope, "conversation-c1"),
            session_id(
                &TenantScope {
                    branch_id: Uuid::new_v4(),
                    ..scope.clone()
                },
                "conversation-c1"
            ),
            "another tenant must never resolve to the same session"
        );
    }

    #[test]
    fn a_message_index_is_part_of_its_identity() {
        let session = Uuid::nil();
        assert_ne!(message_id(session, 0), message_id(session, 1));
        assert_eq!(message_id(session, 3), message_id(session, 3));
    }

    #[test]
    fn an_imported_memory_key_stays_inside_its_prefix() {
        let key = memory_key("memory-lang");
        assert_eq!(key, "migration-import:memory-lang");
    }

    #[test]
    fn an_imported_tool_name_is_namespaced_and_bounded() {
        let name = tool_name("daily-report", "report");
        assert_eq!(name, "daily-report-report");
        let long = tool_name(&"s".repeat(200), &"t".repeat(200));
        assert!(long.len() <= 2 * MAX_TOOL_NAME - 1);
        assert!(!name.contains(".."), "no traversal may survive the bound");
    }

    #[test]
    fn an_imported_file_lands_in_the_tenants_own_tree() {
        let scope = scope();
        let index = file_index_path(&scope, "file-abc", "deadbeef", "q1.txt");
        assert_eq!(
            index,
            "beiner.gbai/beiner.gbdrive/migration-import/files/file-abc/deadbeef/q1.txt"
        );
        assert!(index.starts_with("beiner.gbai/beiner.gbdrive/"));
        assert_eq!(
            file_name("reports/q1.txt"),
            "q1.txt",
            "the file name is the last declared segment"
        );
        assert_eq!(
            file_name("../../etc/passwd"),
            "passwd",
            "traversal is reduced to a name"
        );
    }

    #[test]
    fn the_object_key_is_the_index_key() {
        let scope = scope();
        let relative = file_relative_path("file-abc", "deadbeef", "q1.txt");
        assert_eq!(
            scope.key(&relative),
            file_index_path(&scope, "file-abc", "deadbeef", "q1.txt"),
            "the object and the drive_files row must name the same key"
        );
        assert_eq!(file_path("file-abc", "deadbeef", "q1.txt"), format!("{DRIVE_PREFIX}{relative}"));
    }

    #[test]
    fn a_changed_file_resolves_to_a_new_object() {        let scope = scope();
        let first = file_index_path(&scope, "file-abc", "aaaa", "q1.txt");
        let second = file_index_path(&scope, "file-abc", "bbbb", "q1.txt");
        assert_ne!(
            first, second,
            "a changed file must not land on the old object"
        );
        assert_eq!(
            file_index_path(&scope, "file-abc", "aaaa", "q1.txt"),
            first,
            "an unchanged file must land on the same object"
        );
    }
}
