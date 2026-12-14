//! #3228 — conversational AutoTask authoring: draft, consent, approval, bind.
//!
//! A chat turn (or the Goals › Runs wizard) produces a **draft**: the rendered
//! BASIC program — generated header plus body — with the exact code the consent
//! card shows and a stable fingerprint of that code plus the key result it was
//! drafted for. [`draft`] is pure: it touches no repository, no database and no
//! Drive, so an abandoned conversation leaves nothing behind.
//!
//! Approval is the only write path. [`approve`] demands the hash the card
//! showed (approving a different revision is
//! [`REASON_DRAFT_NOT_APPROVED`]), proves the key result still exists in the
//! caller's scope *before* committing anything
//! ([`REASON_KR_NOT_FOUND`]), and writes through the git-owned `.gbdialog`
//! facade of #3224 — never a private store. A bot with no repository is
//! refused with `REASON_PROGRAM_REPO_REQUIRED`, a failed commit with
//! `REASON_PROGRAM_WRITE_FAILED`.
//!
//! Approval is idempotent: the file name is derived from the key result, so
//! approving the same draft twice commits one file and the second approval
//! reports `written: false` instead of adding a duplicate or an empty commit.
//!
//! [`bind`] ties the committed program to a key result — the run row needs the
//! program reference and the bind-time content hash, and nothing is bound to a
//! key result that no longer exists.

use uuid::Uuid;

use super::header::{self, ProgramHeader};
use super::lookup::content_hash;
use super::write::{render, ProgramSpec};
use super::{ProgramName, REASON_PROGRAM_REF_INVALID};

pub mod approve;

pub use approve::{approve, bind, ApprovalOutcome, Binding, KeyResultLookup};

/// Machine code: the approval did not name the revision the card showed.
pub const REASON_DRAFT_NOT_APPROVED: &str = "draft_not_approved";
/// Machine code: the key result the draft was authored for is gone.
pub const REASON_KR_NOT_FOUND: &str = "kr_not_found";
/// Machine code: the key result scope could not be read (database failure).
pub const REASON_KR_LOOKUP_FAILED: &str = "kr_lookup_failed";

/// What the conversation asked for. Titles come from the objective and key
/// result rows, never from the chat text, so the generated header and the tool
/// name are the same for both doors (chat and wizard).
#[derive(Debug, Clone, Copy)]
pub struct AuthoringRequest<'a> {
    /// Objective title the program serves.
    pub objective: &'a str,
    /// Key result title, when the program is authored for one.
    pub key_result: Option<&'a str>,
    /// Key result id, when the program is authored for one.
    pub key_result_id: Option<Uuid>,
    /// The chat turn / wizard description, kept for the audit trail.
    pub description: &'a str,
}

/// A program the conversation produced but that has not been approved.
///
/// Nothing was written: the type only carries the rendered source and the
/// fingerprint the consent card shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProgramDraft {
    name: ProgramName,
    objective: String,
    key_result: Option<String>,
    key_result_id: Option<Uuid>,
    description: String,
    body: String,
    code: String,
    hash: String,
}

impl ProgramDraft {
    /// Tool name derived from the key result (or the objective).
    #[must_use]
    pub fn name(&self) -> &str {
        self.name.as_str()
    }

    /// `tool:<name>` — the reference a run stores in `program_ref`.
    #[must_use]
    pub fn program_ref(&self) -> String {
        self.name.program_ref()
    }

    /// Flat path inside `.gbdialog` (`{name}.bas`).
    #[must_use]
    pub fn relative_path(&self) -> String {
        self.name.relative_path()
    }

    /// Flattened objective title that heads the program.
    #[must_use]
    pub fn objective(&self) -> &str {
        &self.objective
    }

    /// Flattened key result title, when the draft serves one.
    #[must_use]
    pub fn key_result(&self) -> Option<&str> {
        self.key_result.as_deref()
    }

    /// Key result the draft was authored for, when any.
    #[must_use]
    pub fn key_result_id(&self) -> Option<Uuid> {
        self.key_result_id
    }

    /// The chat turn / wizard description this draft came from.
    #[must_use]
    pub fn description(&self) -> &str {
        &self.description
    }

    /// Program body without the generated header.
    #[must_use]
    pub fn body(&self) -> &str {
        &self.body
    }

    /// Exactly what the consent card renders.
    #[must_use]
    pub fn code(&self) -> &str {
        &self.code
    }

    /// Fingerprint of [`Self::code`] **and** the selected key result, the value
    /// the approval must repeat. Two key results that share a title still get
    /// different fingerprints, so a card drafted for one can never approve the
    /// other (#3372).
    #[must_use]
    pub fn hash(&self) -> &str {
        &self.hash
    }

    /// True when `approved` names this exact revision **and** target.
    #[must_use]
    pub fn hash_matches(&self, approved: &str) -> bool {
        approved.trim() == self.hash
    }

    /// The write specification this draft renders to.
    #[must_use]
    pub fn spec(&self) -> ProgramSpec<'_> {
        ProgramSpec {
            name: &self.name,
            objective: &self.objective,
            key_result: self.key_result.as_deref(),
            body: &self.body,
        }
    }
}

/// How a draft or an approval was refused.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AuthoringError {
    /// The approval did not carry the hash of the revision the card showed.
    DraftNotApproved { approved: String, expected: String },
    /// The bot's `.gbdialog` is not a git repository (#3224).
    RepoRequired,
    /// The repository refused the commit.
    WriteFailed(String),
    /// The key result does not exist in this bot's scope.
    KeyResultNotFound(Uuid),
    /// The key result scope could not be read.
    KeyResultUnavailable(String),
    /// The objective/key result cannot become a tool name.
    InvalidName,
}

impl AuthoringError {
    /// Machine code for the API refusal and the run ledger.
    #[must_use]
    pub fn code(&self) -> &'static str {
        match self {
            Self::DraftNotApproved { .. } => REASON_DRAFT_NOT_APPROVED,
            Self::RepoRequired => super::REASON_PROGRAM_REPO_REQUIRED,
            Self::WriteFailed(_) => super::REASON_PROGRAM_WRITE_FAILED,
            Self::KeyResultNotFound(_) => REASON_KR_NOT_FOUND,
            Self::KeyResultUnavailable(_) => REASON_KR_LOOKUP_FAILED,
            Self::InvalidName => REASON_PROGRAM_REF_INVALID,
        }
    }
}

impl std::fmt::Display for AuthoringError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::DraftNotApproved { approved, expected } => write!(
                f,
                "draft_not_approved: the card showed {expected}, the approval named {approved}"
            ),
            Self::RepoRequired => write!(f, "the bot has no git repository for its .gbdialog"),
            Self::WriteFailed(detail) => write!(f, "program write failed: {detail}"),
            Self::KeyResultNotFound(id) => write!(f, "key result {id} is not in this bot's scope"),
            Self::KeyResultUnavailable(detail) => write!(f, "key result lookup failed: {detail}"),
            Self::InvalidName => write!(f, "the objective and key result cannot become a tool name"),
        }
    }
}

/// Renders the draft the conversation produced. **Writes nothing.**
///
/// The name is derived from the key result (falling back to the objective, then
/// to the description), so re-drafting the same request yields the same file
/// name and the same hash — that stability is what makes a later approval
/// overwrite the program instead of duplicating it.
pub fn draft(request: &AuthoringRequest<'_>, body: &str) -> Result<ProgramDraft, AuthoringError> {
    let name = program_name(request)?;
    let header = ProgramHeader::new(request.objective, request.key_result);
    let code = render(&ProgramSpec {
        name: &name,
        objective: request.objective,
        key_result: request.key_result,
        body,
    });
    let hash = consent_hash(&code, request.key_result_id);
    Ok(ProgramDraft {
        name,
        objective: header.objective().to_string(),
        key_result: header.key_result().map(ToString::to_string),
        key_result_id: request.key_result_id,
        description: request.description.to_string(),
        body: body.to_string(),
        code,
        hash,
    })
}

/// Rebuilds the draft a consent card carried from the code it showed.
///
/// The generated header is stripped and re-rendered from the current titles, so
/// a card whose header no longer names this objective/key result — or a card
/// that is not the generated program at all — is
/// [`AuthoringError::DraftNotApproved`]. An edited *body* is a new revision:
/// it comes back with its own hash, and approving it against the hash the card
/// originally showed is what [`approve`] refuses.
pub fn restore(
    request: &AuthoringRequest<'_>,
    card_code: &str,
) -> Result<ProgramDraft, AuthoringError> {
    let restored = draft(request, &header::strip(card_code))?;
    if restored.code == card_code {
        Ok(restored)
    } else {
        Err(AuthoringError::DraftNotApproved {
            approved: content_hash(card_code),
            expected: restored.hash,
        })
    }
}

/// Fingerprint of the consent card: the rendered source plus the key result the
/// user selected when it was drafted. The source alone is not enough — two key
/// results can share a title (and therefore the same generated header), so
/// without the id a card for one would approve the other (#3372).
fn consent_hash(code: &str, key_result_id: Option<Uuid>) -> String {
    match key_result_id {
        Some(id) => content_hash(&format!("key-result:{id}\n{code}")),
        None => content_hash(code),
    }
}

/// Tool name for a request: key result first, then objective, then description.
/// A reserved stem (`start`, `tables`, …) is skipped by [`ProgramName::parse`],
/// so a key result literally titled "Start" falls through to the objective.
fn program_name(request: &AuthoringRequest<'_>) -> Result<ProgramName, AuthoringError> {
    let candidates = [
        request.key_result,
        Some(request.objective),
        Some(request.description),
    ];
    for candidate in candidates.into_iter().flatten() {
        let Some(stem) = ProgramName::slug(candidate) else {
            continue;
        };
        if let Ok(name) = ProgramName::parse(&stem) {
            return Ok(name);
        }
    }
    Err(AuthoringError::InvalidName)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request<'a>(objective: &'a str, key_result: Option<&'a str>) -> AuthoringRequest<'a> {
        AuthoringRequest {
            objective,
            key_result,
            key_result_id: None,
            description: "make this KR happen every Monday 8am and post to the support channel",
        }
    }

    fn drafted(request: &AuthoringRequest<'_>, body: &str) -> ProgramDraft {
        match draft(request, body) {
            Ok(draft) => draft,
            Err(error) => panic!("draft must render: {error}"),
        }
    }

    #[test]
    fn drafting_renders_code_and_hash_without_writing_anything() {
        let text = request("Grow repeat sales", Some("Restock low SKUs"));
        let draft = drafted(&text, "TALK \"restock\"\n");
        assert_eq!(draft.name(), "restock-low-skus");
        assert_eq!(draft.program_ref(), "tool:restock-low-skus");
        assert_eq!(draft.relative_path(), "restock-low-skus.bas");
        assert!(draft.code().starts_with(header::HEADER_MARKER));
        assert!(draft.code().contains("TALK \"restock\""));
        assert_eq!(draft.hash(), content_hash(draft.code()));
        // The body is what a re-render starts from; the header is generated, not
        // stored twice.
        assert_eq!(draft.body(), "TALK \"restock\"\n");
        assert!(!draft.body().contains(header::HEADER_MARKER));
    }

    #[test]
    fn the_same_request_drafts_the_same_path_and_hash() {
        let text = request("Grow repeat sales", Some("Restock low SKUs"));
        let first = drafted(&text, "TALK \"a\"\n");
        let second = drafted(&text, "TALK \"a\"\n");
        assert_eq!(first, second);
        assert_eq!(first.hash(), second.hash());
        assert_eq!(first.relative_path(), second.relative_path());
    }

    #[test]
    fn a_different_body_is_a_different_consent() {
        let text = request("Grow repeat sales", Some("Restock low SKUs"));
        let first = drafted(&text, "TALK \"a\"\n");
        let second = drafted(&text, "TALK \"b\"\n");
        assert_ne!(first.hash(), second.hash());
        assert_eq!(first.relative_path(), second.relative_path());
    }

    #[test]
    fn key_results_with_the_same_title_are_different_consents() {
        let objective = "Grow repeat sales";
        let title = Some("Restock low SKUs");
        let first = AuthoringRequest {
            objective,
            key_result: title,
            key_result_id: Some(Uuid::from_u128(1)),
            description: "every Monday 8am",
        };
        let second = AuthoringRequest {
            key_result_id: Some(Uuid::from_u128(2)),
            ..first
        };
        let first = drafted(&first, "TALK \"restock\"\n");
        let second = drafted(&second, "TALK \"restock\"\n");
        // Same title and body render the same source; only the selected key
        // result keeps the two consents apart.
        assert_eq!(first.code(), second.code());
        assert_ne!(first.hash(), second.hash());
        assert!(!second.hash_matches(first.hash()));
    }

    #[test]
    fn the_name_comes_from_the_key_result_then_the_objective() {
        let with_kr = drafted(&request("Grow repeat sales", Some("Restock low SKUs")), "RETURN 1");
        assert_eq!(with_kr.name(), "restock-low-skus");
        let without_kr = drafted(&request("Grow repeat sales", None), "RETURN 1");
        assert_eq!(without_kr.name(), "grow-repeat-sales");
        assert_eq!(without_kr.key_result(), None);
    }

    #[test]
    fn a_reserved_key_result_title_falls_back_to_the_objective() {
        let draft = drafted(&request("Weekly support digest", Some("Start")), "RETURN 1");
        assert_eq!(draft.name(), "weekly-support-digest");
    }

    #[test]
    fn an_unnamed_request_has_no_program_name() {
        let empty = AuthoringRequest {
            objective: "   ",
            key_result: None,
            key_result_id: None,
            description: "!!!",
        };
        assert_eq!(draft(&empty, "RETURN 1").err(), Some(AuthoringError::InvalidName));
    }

    #[test]
    fn restore_rebuilds_the_card_revision() {
        let text = request("Grow repeat sales", Some("Restock low SKUs"));
        let draft = drafted(&text, "TALK \"restock\"\n");
        let restored = match restore(&text, draft.code()) {
            Ok(restored) => restored,
            Err(error) => panic!("restore must accept the card code: {error}"),
        };
        assert_eq!(restored, draft);
    }

    #[test]
    fn restore_refuses_a_card_that_is_not_the_generated_program() {
        let text = request("Grow repeat sales", Some("Restock low SKUs"));
        let draft = drafted(&text, "TALK \"restock\"\n");
        // Approving a changed title must not commit a header naming another KR.
        let renamed = request("Grow repeat sales", Some("Raise NPS"));
        assert_eq!(
            restore(&renamed, draft.code()).err().map(|error| error.code()),
            Some(REASON_DRAFT_NOT_APPROVED)
        );
        // A card showing only the body (no generated header) is not a revision
        // the pipeline produced either.
        assert_eq!(
            restore(&text, draft.body()).err().map(|error| error.code()),
            Some(REASON_DRAFT_NOT_APPROVED)
        );
    }

    #[test]
    fn an_edited_body_is_a_new_consent_with_a_new_hash() {
        let text = request("Grow repeat sales", Some("Restock low SKUs"));
        let draft = drafted(&text, "TALK \"restock\"\n");
        let edited = draft.code().replace("restock", "anything");
        let restored = match restore(&text, &edited) {
            Ok(restored) => restored,
            Err(error) => panic!("an edited card is a new draft: {error}"),
        };
        assert_eq!(restored.body(), "TALK \"anything\"\n");
        assert_ne!(restored.hash(), draft.hash());
        // Approving the edited code with the hash the card originally showed is
        // refused by `approve` — the old revision is not what the user sees.
        assert!(!draft.hash_matches(restored.hash()));
    }
}
