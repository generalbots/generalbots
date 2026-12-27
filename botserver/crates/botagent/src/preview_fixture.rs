//! Deterministic sample artifacts for the Preview app (#4767).
//!
//! The sample tenant cannot start an agent VM just to show a fixture, so the
//! preview conversation seeded by `botsampledata` carries a marker in
//! `user_sessions.data` and this module serves the bytes for its fixed paths.
//! Access stays scoped to the sample conversation: the owner, a member of its
//! organization, a platform admin or a single-user desktop install.
//!
//! The text artifact advances from version 1 to version 2 once, on the first
//! preview read, so polling has a deterministic update to observe.

use base64::Engine;
use diesel::prelude::*;
use diesel::sql_types::{BigInt, Integer, Text, Uuid as SqlUuid};
use diesel::OptionalExtension;
use uuid::Uuid;

use crate::state::DbPool;

/// Marker stored in `user_sessions.data.preview_fixture`.
pub const FIXTURE_MARKER: &str = "sample";
/// Fixed namespace for preview fixture helpers (not a secret).
pub const FIXTURE_NAMESPACE: Uuid = Uuid::from_u128(0x4767_0000_0000_4000_8000_0000_0000_0001);

pub const FILE_PDF: &str = "output/sample-report.pdf";
pub const FILE_PNG: &str = "output/sample-image.png";
pub const FILE_TEXT: &str = "output/sample-notes.txt";

/// Names returned by `/api/agent/vm/files` (output/ is prepended by the UI).
pub const FILE_NAMES: &[&str] = &["sample-report.pdf", "sample-image.png", "sample-notes.txt"];

pub const TEXT_V1: &str = "Sample Preview Artifact\n\
=======================\n\
Status: generated\n\
Version: 1\n\
This deterministic text artifact belongs to the sample preview conversation.\n\
It contains no personal data, secrets or external links.\n";

pub const TEXT_V2: &str = "Sample Preview Artifact\n\
=======================\n\
Status: generated\n\
Version: 2\n\
This deterministic text artifact belongs to the sample preview conversation.\n\
It contains no personal data, secrets or external links.\n\
Update: the Preview window detected this new version while watching.\n";

// 160x90 RGB PNG gradient (500 bytes) and a one-page PDF report.
const PNG_B64: &str = "iVBORw0KGgoAAAANSUhEUgAAAKAAAABaCAIAAACwpMoFAAABu0lEQVR42u3CjW4LAACF0e9J7tMhhCCEIIQgpNPVptPpZtXpatX9WW22WW26WlUIQghCCC/iPW7uyUEHhmkcHRymcXTodRpHhwdpHB0ZpHF0dD+No2Ov0jg63k/j6EQ/jaOTe2kcneqlcXS6l8bRmZdpHJ3dTePo3E4aR+d30ji68CKNo4vdNI4uddM4urydxtGV52kcXd1K4+jaVhpH1zfTOLqxkcbRzY00jgrP0jgaWU/jqLiWxtHoWhpHpadpHI110jga76RxVF5N42jiSRpHlZU0jiZX0jiqLqdxNLWUxtH0UhpHM4tpHNUW0jiqt9M4mm2ncdR4nMbRXCuNo2YrjaP5+TSOWo/SOGo30zhaaKZxtDSXxtFyI42jlUYaR6sP0zjqzKZxtFZP42i9nsbRxoM0jjZraRxt1dI42p5J46h7P42jnek0jnan0zjqTaVxtFdN46hfTeNo/14aR4PJNI6GlTSO3lTSOHp7N42jdxNpHL0vp3H0oZzG0cc7aRx9Gk/j6PN4GkdfxtI4+no7jaNvpTSOvpfSOPoxmsbRz2IaR7+KaRz9vpXG0Z+RNI7+FtI4+ldI4/8B4MSIQksLf20AAAAASUVORK5CYII=";
const PDF_B64: &str = "JVBERi0xLjQKMSAwIG9iago8PCAvVHlwZSAvQ2F0YWxvZyAvUGFnZXMgMiAwIFIgPj4KZW5kb2JqCjIgMCBvYmoKPDwgL1R5cGUgL1BhZ2VzIC9LaWRzIFszIDAgUl0gL0NvdW50IDEgPj4KZW5kb2JqCjMgMCBvYmoKPDwgL1R5cGUgL1BhZ2UgL1BhcmVudCAyIDAgUiAvTWVkaWFCb3ggWzAgMCA2MTIgNzkyXSAvUmVzb3VyY2VzIDw8IC9Gb250IDw8IC9GMSA0IDAgUiA+PiA+PiAvQ29udGVudHMgNSAwIFIgPj4KZW5kb2JqCjQgMCBvYmoKPDwgL1R5cGUgL0ZvbnQgL1N1YnR5cGUgL1R5cGUxIC9CYXNlRm9udCAvSGVsdmV0aWNhID4+CmVuZG9iago1IDAgb2JqCjw8IC9MZW5ndGggMTkyID4+CnN0cmVhbQpCVCAvRjEgMjQgVGYgNzIgNzIwIFRkIChTYW1wbGUgUHJldmlldyBSZXBvcnQpIFRqIEVUCkJUIC9GMSAxMiBUZiA3MiA2OTAgVGQgKERldGVybWluaXN0aWMgZml4dHVyZSBhcnRpZmFjdCBmb3IgdGhlIFByZXZpZXcgYXBwLikgVGogRVQKQlQgL0YxIDEyIFRmIDcyIDY3MCBUZCAoVmVyc2lvbiAxIC0gZ2VuZXJhdGVkIFBERikgVGogRVQKZW5kc3RyZWFtCmVuZG9iagp4cmVmCjAgNgowMDAwMDAwMDAwIDY1NTM1IGYgCjAwMDAwMDAwMDkgMDAwMDAgbiAKMDAwMDAwMDA1OCAwMDAwMCBuIAowMDAwMDAwMTE1IDAwMDAwIG4gCjAwMDAwMDAyNDEgMDAwMDAgbiAKMDAwMDAwMDMxMSAwMDAwMCBuIAp0cmFpbGVyCjw8IC9TaXplIDYgL1Jvb3QgMSAwIFIgPj4Kc3RhcnR4cmVmCjU1NAolJUVPRgo=";

/// Result of looking up a preview fixture request.
#[derive(Debug)]
pub enum FixtureLookup {
    /// The conversation is not a seeded preview fixture; use the VM path.
    NotFixture,
    /// The conversation is a fixture but the requested path does not exist.
    NotFound,
    /// The caller may not read this conversation.
    Forbidden,
    /// Fixture bytes for the requested artifact.
    Bytes(Vec<u8>),
}

#[derive(diesel::QueryableByName)]
struct FixtureSessionRow {
    #[diesel(sql_type = Text)]
    owner: String,
    #[diesel(sql_type = Text)]
    branch_id: String,
    #[diesel(sql_type = Integer)]
    version: i32,
}

#[derive(diesel::QueryableByName)]
struct CountRow {
    #[diesel(sql_type = BigInt)]
    n: i64,
}

fn decode_b64(raw: &str) -> Option<Vec<u8>> {
    base64::engine::general_purpose::STANDARD
        .decode(raw.as_bytes())
        .ok()
}

/// Deterministic artifact bytes for a fixture path and version.
pub fn fixture_payload(path: &str, version: i32) -> Option<Vec<u8>> {
    match path {
        FILE_PDF => decode_b64(PDF_B64),
        FILE_PNG => decode_b64(PNG_B64),
        FILE_TEXT => Some(if version >= 2 {
            TEXT_V2.as_bytes().to_vec()
        } else {
            TEXT_V1.as_bytes().to_vec()
        }),
        _ => None,
    }
}

fn load_session(conn: &mut PgConnection, conversation: Uuid) -> Option<FixtureSessionRow> {
    let result: Result<Option<FixtureSessionRow>, _> = diesel::sql_query(
        "SELECT user_id::text AS owner, branch_id::text AS branch_id, \
         COALESCE(NULLIF(data->>'preview_fixture_version', '')::int4, 1) AS version \
         FROM user_sessions WHERE id = $1 AND data->>'preview_fixture' = $2 LIMIT 1",
    )
    .bind::<SqlUuid, _>(conversation)
    .bind::<Text, _>(FIXTURE_MARKER)
    .get_result::<FixtureSessionRow>(conn)
    .optional();
    match result {
        Ok(row) => row,
        Err(error) => {
            tracing::warn!("preview fixture session lookup failed: {error}");
            None
        }
    }
}

fn member_of_branch(conn: &mut PgConnection, user_id: Uuid, branch_id: &str) -> bool {
    let result: Result<CountRow, _> = diesel::sql_query(
        "SELECT count(*) AS n FROM user_organizations uo \
         JOIN branches b ON b.org_id = uo.org_id \
         WHERE uo.user_id::text = $1 AND b.id::text = $2",
    )
    .bind::<Text, _>(user_id.to_string())
    .bind::<Text, _>(branch_id)
    .get_result(conn);
    match result {
        Ok(row) => row.n > 0,
        Err(error) => {
            tracing::warn!("preview fixture membership check failed: {error}");
            false
        }
    }
}

fn may_read(conn: &mut PgConnection, row: &FixtureSessionRow, caller: Option<(Uuid, bool)>) -> bool {
    match caller {
        Some((user_id, admin)) => {
            admin
                || row.owner.eq_ignore_ascii_case(&user_id.to_string())
                || member_of_branch(conn, user_id, &row.branch_id)
        }
        None => crate::vm::allow_unregistered_identities(),
    }
}

/// Look up fixture bytes for a conversation path. `caller` is the verified
/// `(user_id, is_admin)` pair when the request carried credentials.
pub fn fixture_file_for(
    pool: &DbPool,
    conversation_id: &str,
    path: &str,
    caller: Option<(Uuid, bool)>,
    advance: bool,
) -> FixtureLookup {
    let Ok(conversation) = Uuid::parse_str(conversation_id) else {
        return FixtureLookup::NotFixture;
    };
    let Ok(mut conn) = pool.get() else {
        return FixtureLookup::NotFixture;
    };
    let Some(row) = load_session(&mut conn, conversation) else {
        return FixtureLookup::NotFixture;
    };
    if !may_read(&mut conn, &row, caller) {
        return FixtureLookup::Forbidden;
    }
    if !FILE_NAMES
        .iter()
        .any(|name| path == format!("output/{name}").as_str())
    {
        return FixtureLookup::NotFound;
    }
    let version = if advance && path == FILE_TEXT && row.version < 2 {
        let update = diesel::sql_query(
            "UPDATE user_sessions \
             SET data = jsonb_set(COALESCE(data, '{}'::jsonb), '{preview_fixture_version}', '2'::jsonb), \
                 updated_at = NOW() \
             WHERE id = $1 AND COALESCE(NULLIF(data->>'preview_fixture_version', '')::int4, 1) < 2",
        )
        .bind::<SqlUuid, _>(conversation)
        .execute(&mut conn);
        if let Err(error) = update {
            tracing::warn!("preview fixture version advance failed: {error}");
        }
        row.version
    } else {
        row.version
    };
    match fixture_payload(path, version) {
        Some(bytes) => FixtureLookup::Bytes(bytes),
        None => FixtureLookup::NotFound,
    }
}

/// Fixture file names when the conversation is a readable sample fixture.
pub fn fixture_names_for(
    pool: &DbPool,
    conversation_id: &str,
    caller: Option<(Uuid, bool)>,
) -> Option<Vec<String>> {
    let conversation = Uuid::parse_str(conversation_id).ok()?;
    let mut conn = pool.get().ok()?;
    let row = load_session(&mut conn, conversation)?;
    if !may_read(&mut conn, &row, caller) {
        return None;
    }
    Some(FILE_NAMES.iter().map(|name| (*name).to_string()).collect())
}

/// Owner-scoped fixture lookup for the Drive share/save handlers.
pub fn read_fixture_for_user(
    pool: &DbPool,
    conversation_id: &str,
    path: &str,
    user_id: Uuid,
) -> Option<Vec<u8>> {
    match fixture_file_for(pool, conversation_id, path, Some((user_id, false)), false) {
        FixtureLookup::Bytes(bytes) => Some(bytes),
        _ => None,
    }
}

/// Owner-scoped fixture names for the Drive save handler.
pub fn list_fixture_names_for_user(
    pool: &DbPool,
    conversation_id: &str,
    user_id: Uuid,
) -> Option<Vec<String>> {
    fixture_names_for(pool, conversation_id, Some((user_id, false)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fixture_pdf_and_png_are_valid_signatures() {
        let pdf = fixture_payload(FILE_PDF, 1).unwrap_or_default();
        let png = fixture_payload(FILE_PNG, 1).unwrap_or_default();
        assert!(pdf.starts_with(b"%PDF-1.4"));
        assert!(png.starts_with(&[0x89, b'P', b'N', b'G']));
    }

    #[test]
    fn text_fixture_has_two_deterministic_versions() {
        let v1 = fixture_payload(FILE_TEXT, 1).unwrap_or_default();
        let v2 = fixture_payload(FILE_TEXT, 2).unwrap_or_default();
        assert!(String::from_utf8_lossy(&v1).contains("Version: 1"));
        assert!(String::from_utf8_lossy(&v2).contains("Version: 2"));
        assert_ne!(v1, v2);
        assert_eq!(
            fixture_payload(FILE_TEXT, 2).unwrap_or_default(),
            fixture_payload(FILE_TEXT, 7).unwrap_or_default()
        );
    }

    #[test]
    fn unknown_paths_are_not_fixture_payloads() {
        assert!(fixture_payload("output/other.txt", 1).is_none());
        assert_eq!(FILE_NAMES.len(), 3);
    }
}
