//! #3228 — the approved write and the run binding.
//!
//! [`approve`] is the single place a conversational draft becomes a program:
//!
//! 1. the approval must repeat the hash the consent card showed
//!    ([`AuthoringError::DraftNotApproved`]);
//! 2. the key result must still exist in the caller's bot scope, checked
//!    *before* the write so a refusal commits nothing
//!    ([`AuthoringError::KeyResultNotFound`]);
//! 3. the program is written through the git-owned `.gbdialog` facade of
//!    #3224 — a bot without a repository is
//!    [`AuthoringError::RepoRequired`], a refused commit
//!    [`AuthoringError::WriteFailed`].
//!
//! The write is idempotent: the flat `{name}.bas` is the only target and an
//! unchanged program is not committed again, so approving the same hash twice
//! leaves one file and reports `written: false`.
//!
//! [`bind`] returns the reference and content hash a run stores for a key
//! result, refusing a key result that is not in scope.

use uuid::Uuid;

use super::{AuthoringError, ProgramDraft};
use crate::program::write::{write_to, ProgramWriteError, ProgramWriter};

/// Proves that a key result exists inside the caller's bot scope.
///
/// Implemented over `okr_key_results` by the host. It is a separate seam so the
/// approval order (validate, then write) is exercised without a database.
pub trait KeyResultLookup {
    /// Whether `key_result_id` exists for the bot the program belongs to.
    fn key_result_exists(&self, key_result_id: Uuid) -> Result<bool, String>;
}

/// A committed program. `written` is `false` when the repository already held
/// this exact revision (second approval of the same hash).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ApprovalOutcome {
    /// `tool:<name>` — what `goal_runs.program_ref` stores.
    pub program_ref: String,
    /// Flat path inside `.gbdialog` (`{name}.bas`).
    pub relative_path: String,
    /// Fingerprint of the committed source, recorded at bind time.
    pub content_hash: String,
    /// Key result the draft was authored for, when any.
    pub key_result_id: Option<Uuid>,
    /// `true` when this approval created a commit.
    pub written: bool,
}

/// What a run needs to execute the approved program for a key result.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Binding {
    /// `tool:<name>`.
    pub program_ref: String,
    /// Hash of the source at bind time.
    pub content_hash: String,
    /// Key result the run belongs to.
    pub key_result_id: Uuid,
}

/// Commits an approved draft, then reports what a run should store.
///
/// `repo` is the bot's `.gbdialog` writer and is `None` for a bot without a git
/// repository; `key_results` is the scope check and is required whenever the
/// draft serves a key result.
pub fn approve(
    repo: Option<&dyn ProgramWriter>,
    key_results: Option<&dyn KeyResultLookup>,
    draft: &ProgramDraft,
    approved_hash: &str,
) -> Result<ApprovalOutcome, AuthoringError> {
    if !draft.hash_matches(approved_hash) {
        return Err(AuthoringError::DraftNotApproved {
            approved: approved_hash.trim().to_string(),
            expected: draft.hash().to_string(),
        });
    }
    if let Some(key_result_id) = draft.key_result_id() {
        // Validate before writing: a refusal must leave the repository alone.
        let exists = match key_results {
            Some(lookup) => lookup
                .key_result_exists(key_result_id)
                .map_err(AuthoringError::KeyResultUnavailable)?,
            None => false,
        };
        if !exists {
            return Err(AuthoringError::KeyResultNotFound(key_result_id));
        }
    }
    let writer = repo.ok_or(AuthoringError::RepoRequired)?;
    let write = write_to(writer, &draft.spec()).map_err(map_write_error)?;
    Ok(ApprovalOutcome {
        program_ref: draft.program_ref(),
        relative_path: draft.relative_path(),
        content_hash: write.content_hash().to_string(),
        key_result_id: draft.key_result_id(),
        written: !write.unchanged(),
    })
}

/// Binds a committed program to a key result, re-proving the scope.
pub fn bind(
    outcome: &ApprovalOutcome,
    key_result_id: Uuid,
    key_results: &dyn KeyResultLookup,
) -> Result<Binding, AuthoringError> {
    let exists = key_results
        .key_result_exists(key_result_id)
        .map_err(AuthoringError::KeyResultUnavailable)?;
    if !exists {
        return Err(AuthoringError::KeyResultNotFound(key_result_id));
    }
    Ok(Binding {
        program_ref: outcome.program_ref.clone(),
        content_hash: outcome.content_hash.clone(),
        key_result_id,
    })
}

fn map_write_error(error: ProgramWriteError) -> AuthoringError {
    match error {
        ProgramWriteError::RepoRequired => AuthoringError::RepoRequired,
        ProgramWriteError::Repo(detail) => AuthoringError::WriteFailed(detail),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::program::authoring::{draft, AuthoringRequest, ProgramDraft};
    use crate::program::lookup::content_hash;
    use std::cell::RefCell;
    use std::collections::HashMap;

    #[derive(Default)]
    struct RecordingWriter {
        files: RefCell<HashMap<String, String>>,
        writes: RefCell<Vec<String>>,
        fail: bool,
    }

    impl RecordingWriter {
        fn failing() -> Self {
            Self {
                fail: true,
                ..Self::default()
            }
        }
    }

    impl ProgramWriter for RecordingWriter {
        fn read_program(&self, file_name: &str) -> Result<Option<String>, String> {
            Ok(self.files.borrow().get(file_name).cloned())
        }

        fn write_program(
            &self,
            file_name: &str,
            content: &str,
            _message: &str,
        ) -> Result<Vec<String>, String> {
            if self.fail {
                return Err("remote rejected the push".to_string());
            }
            self.files
                .borrow_mut()
                .insert(file_name.to_string(), content.to_string());
            self.writes.borrow_mut().push(file_name.to_string());
            Ok(vec![file_name.to_string()])
        }
    }

    struct KnownKeyResults {
        ids: Vec<Uuid>,
    }

    impl KeyResultLookup for KnownKeyResults {
        fn key_result_exists(&self, key_result_id: Uuid) -> Result<bool, String> {
            Ok(self.ids.contains(&key_result_id))
        }
    }

    struct BrokenKeyResults;

    impl KeyResultLookup for BrokenKeyResults {
        fn key_result_exists(&self, _key_result_id: Uuid) -> Result<bool, String> {
            Err("database unavailable".to_string())
        }
    }

    fn drafted(key_result_id: Option<Uuid>, body: &str) -> ProgramDraft {
        let request = AuthoringRequest {
            objective: "Grow repeat sales",
            key_result: Some("Restock low SKUs"),
            key_result_id,
            description: "every Monday 8am, post to the support channel",
        };
        match draft(&request, body) {
            Ok(draft) => draft,
            Err(error) => panic!("draft must render: {error}"),
        }
    }

    fn known(id: Uuid) -> KnownKeyResults {
        KnownKeyResults { ids: vec![id] }
    }

    #[test]
    fn approval_writes_the_program_and_reports_the_binding() {
        let kr = Uuid::new_v4();
        let writer = RecordingWriter::default();
        let draft = drafted(Some(kr), "TALK \"restock\"\n");
        let outcome = match approve(Some(&writer), Some(&known(kr)), &draft, draft.hash()) {
            Ok(outcome) => outcome,
            Err(error) => panic!("approval must write: {error}"),
        };
        assert!(outcome.written);
        assert_eq!(outcome.program_ref, "tool:restock-low-skus");
        assert_eq!(outcome.relative_path, "restock-low-skus.bas");
        assert_eq!(outcome.content_hash, content_hash(draft.code()));
        let files = writer.files.borrow();
        assert_eq!(files.len(), 1);
        assert_eq!(
            files.get("restock-low-skus.bas").cloned().unwrap_or_default(),
            draft.code()
        );
        let binding = match bind(&outcome, kr, &known(kr)) {
            Ok(binding) => binding,
            Err(error) => panic!("bind must accept the key result: {error}"),
        };
        assert_eq!(binding.program_ref, "tool:restock-low-skus");
        assert_eq!(binding.content_hash, content_hash(draft.code()));
        assert_eq!(binding.key_result_id, kr);
    }

    #[test]
    fn approving_the_same_hash_twice_commits_one_file() {
        let kr = Uuid::new_v4();
        let writer = RecordingWriter::default();
        let draft = drafted(Some(kr), "TALK \"restock\"\n");
        let first = match approve(Some(&writer), Some(&known(kr)), &draft, draft.hash()) {
            Ok(outcome) => outcome,
            Err(error) => panic!("first approval must write: {error}"),
        };
        let second = match approve(Some(&writer), Some(&known(kr)), &draft, draft.hash()) {
            Ok(outcome) => outcome,
            Err(error) => panic!("second approval must succeed idempotently: {error}"),
        };
        assert!(first.written);
        assert!(!second.written, "a second approval must not create a commit");
        assert_eq!(first.content_hash, second.content_hash);
        assert_eq!(writer.files.borrow().len(), 1);
        assert_eq!(writer.writes.borrow().len(), 1);
    }

    #[test]
    fn an_approval_without_the_card_hash_commits_nothing() {
        let writer = RecordingWriter::default();
        let draft = drafted(None, "TALK \"restock\"\n");
        for approved in ["", "fnv1a64:0000000000000000", "  "] {
            let refused = approve(Some(&writer), None, &draft, approved);
            assert_eq!(
                refused.err().map(|error| error.code()),
                Some("draft_not_approved"),
                "approved={approved:?}"
            );
        }
        assert!(writer.files.borrow().is_empty());
        assert!(writer.writes.borrow().is_empty());
    }

    #[test]
    fn an_edited_program_with_the_old_card_hash_commits_nothing() {
        let writer = RecordingWriter::default();
        let draft = drafted(None, "TALK \"restock\"\n");
        let edited = drafted(None, "TALK \"anything\"\n");

        let refused = approve(Some(&writer), None, &edited, draft.hash());
        assert_eq!(
            refused.err().map(|error| error.code()),
            Some("draft_not_approved")
        );
        assert!(writer.files.borrow().is_empty());
        assert!(writer.writes.borrow().is_empty());
    }

    #[test]
    fn a_card_for_a_same_title_sibling_cannot_approve_it() {
        let first = Uuid::new_v4();
        let sibling = Uuid::new_v4();
        let writer = RecordingWriter::default();
        let card = drafted(Some(first), "TALK \"restock\"\n");
        let sibling = drafted(Some(sibling), "TALK \"restock\"\n");
        // Equal titles render equal source, so only the target-aware card hash
        // keeps the consent bound to the key result the user selected.
        assert_eq!(card.code(), sibling.code());
        let refused = approve(
            Some(&writer),
            Some(&known(sibling.key_result_id().unwrap_or_default())),
            &sibling,
            card.hash(),
        );
        assert_eq!(
            refused.err().map(|error| error.code()),
            Some("draft_not_approved")
        );
        assert!(writer.files.borrow().is_empty());
        assert!(writer.writes.borrow().is_empty());
    }

    #[test]
    fn a_key_result_out_of_scope_is_refused_before_the_write() {
        let writer = RecordingWriter::default();
        let gone = Uuid::new_v4();
        let draft = drafted(Some(gone), "TALK \"restock\"\n");
        let refused = approve(Some(&writer), Some(&known(Uuid::new_v4())), &draft, draft.hash());
        assert_eq!(refused.err().map(|error| error.code()), Some("kr_not_found"));
        assert!(writer.files.borrow().is_empty());
        assert!(writer.writes.borrow().is_empty());
    }

    #[test]
    fn a_key_result_that_cannot_be_read_is_a_typed_refusal() {
        let writer = RecordingWriter::default();
        let draft = drafted(Some(Uuid::new_v4()), "TALK \"restock\"\n");
        let refused = approve(Some(&writer), Some(&BrokenKeyResults), &draft, draft.hash());
        assert_eq!(
            refused.err().map(|error| error.code()),
            Some("kr_lookup_failed")
        );
        assert!(writer.files.borrow().is_empty());
    }

    #[test]
    fn a_bot_without_a_repository_cannot_approve() {
        let draft = drafted(None, "TALK \"restock\"\n");
        let refused = approve(None, None, &draft, draft.hash());
        assert_eq!(
            refused.err().map(|error| error.code()),
            Some("program_repo_required")
        );
    }

    #[test]
    fn a_failed_commit_is_a_typed_refusal() {
        let writer = RecordingWriter::failing();
        let draft = drafted(None, "TALK \"restock\"\n");
        let refused = approve(Some(&writer), None, &draft, draft.hash());
        assert_eq!(
            refused.err().map(|error| error.code()),
            Some("program_write_failed")
        );
        assert!(writer.writes.borrow().is_empty());
    }

    #[test]
    fn binding_refuses_a_key_result_that_is_gone() {
        let writer = RecordingWriter::default();
        let draft = drafted(None, "TALK \"restock\"\n");
        let outcome = match approve(Some(&writer), None, &draft, draft.hash()) {
            Ok(outcome) => outcome,
            Err(error) => panic!("approval must write: {error}"),
        };
        let refused = bind(&outcome, Uuid::new_v4(), &known(Uuid::nil()));
        assert_eq!(refused.err().map(|error| error.code()), Some("kr_not_found"));
    }
}
