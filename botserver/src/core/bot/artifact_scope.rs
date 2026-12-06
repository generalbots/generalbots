//! #3278 — who owns a conversation artifact in the bot's Drive tree.
//!
//! Everything a conversation produced used to land in one bot-wide folder,
//! `{bot}.gbdrive/conversations/{title}/{name}`, and prompt grounding listed
//! that whole folder for every user of the bot. A generated note of user A
//! could therefore be injected into user B's prompt as soon as B's question
//! matched its name or contents.
//!
//! Ownership is now an explicit segment of the object key:
//!
//! * `conversations/person/{user_id}/{folder}/{name}` — one person's private
//!   conversation output ([`person_prefix`]);
//! * `conversations/shared/{folder}/{name}` — output deliberately published to
//!   every member of the bot ([`SHARED_SEGMENT`]); the only conversation
//!   content grounding may read on behalf of every user;
//! * `conversations/{anything}/{folder}/{name}` — output written before this
//!   rule, whose owner cannot be verified from the key.
//!
//! [`KeyScope::admits`] is the single retrieval decision: it answers whether a
//! key may be listed, read or cited for the caller. It fails closed — a key it
//! cannot attribute to the verified caller is refused, so an unknown key never
//! reaches a prompt. Content outside `conversations/` (and outside `users/`) is
//! the bot's shared knowledge tree and stays bot-wide, as before.

use uuid::Uuid;

/// Top folder of conversation output inside the bot's `.gbdrive/`.
pub const CONVERSATIONS_ROOT: &str = "conversations";
/// Segment that names the owner of a private artifact.
pub const PERSON_SEGMENT: &str = "person";
/// Segment for content deliberately published to every member of the bot.
pub const SHARED_SEGMENT: &str = "shared";

/// How a key classifies for the bot-wide `users/` tree, which exists inside
/// the bot's own Drive for office documents (#2137).
const USERS_ROOT: &str = "users";

/// Who a bot-relative object path says it belongs to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ArtifactOwner {
    /// Not conversation output: the bot's shared knowledge tree.
    BotTree,
    /// One person's private conversation output.
    Person(Uuid),
    /// Output deliberately published to every member of the bot.
    Shared,
    /// Conversation output whose owner cannot be verified (legacy key, or a
    /// malformed owner segment).
    Unverified,
}

/// Bot-relative prefix of one person's private conversation output:
/// `conversations/person/{user_id}/`. Writers build keys from it so the owner
/// is recorded in the object name, not inferred later.
#[must_use]
pub fn person_prefix(user_id: Uuid) -> String {
    format!("{CONVERSATIONS_ROOT}/{PERSON_SEGMENT}/{user_id}/")
}

/// Classifies `relative`, a path relative to the bot's `.gbdrive/` root.
#[must_use]
pub fn owner_of(relative: &str) -> ArtifactOwner {
    let mut segments = relative.trim_start_matches('/').split('/');
    if segments.next() != Some(CONVERSATIONS_ROOT) {
        return ArtifactOwner::BotTree;
    }
    match segments.next() {
        Some(SHARED_SEGMENT) => ArtifactOwner::Shared,
        Some(PERSON_SEGMENT) => match segments.next().and_then(|id| Uuid::parse_str(id).ok()) {
            Some(id) => ArtifactOwner::Person(id),
            None => ArtifactOwner::Unverified,
        },
        // `conversations/<title>/…` predates the owner segment, and a bare
        // `conversations/` names nobody: both are unverifiable, never shared.
        _ => ArtifactOwner::Unverified,
    }
}

/// What one caller is grounded on: the bot's `.gbdrive/` prefix and the
/// caller's own bucket-root `users/{id}/` tree.
#[derive(Clone, Copy, Debug)]
pub struct KeyScope<'a> {
    /// `{workspace}.gbai/{bot}.gbdrive/` or `{bot}.gbdrive/`.
    pub bot_prefix: &'a str,
    /// `users/{verified user id}/` inside the bucket, when known.
    pub user_prefix: Option<&'a str>,
    /// The verified caller id — the only id whose private content is admitted.
    pub user_id: Uuid,
}

impl<'a> KeyScope<'a> {
    /// May this caller list, read or cite `key`? Fails closed.
    #[must_use]
    pub fn admits(&self, key: &str) -> bool {
        if let Some(relative) = key.strip_prefix(self.bot_prefix) {
            return self.admits_bot_relative(relative);
        }
        // A key outside the caller's bot tree is only admissible inside the
        // caller's own area of the bucket.
        match self.user_prefix {
            Some(prefix) => key.starts_with(prefix) && key.len() > prefix.len(),
            None => false,
        }
    }

    fn admits_bot_relative(&self, relative: &str) -> bool {
        // Office documents are stored per person inside the bot's tree too.
        if let Some(rest) = relative
            .strip_prefix(USERS_ROOT)
            .and_then(|r| r.strip_prefix('/'))
        {
            let owner = rest.split('/').next().unwrap_or_default();
            return self.is_caller(owner);
        }
        match owner_of(relative) {
            ArtifactOwner::BotTree | ArtifactOwner::Shared => true,
            ArtifactOwner::Person(id) => id == self.user_id,
            ArtifactOwner::Unverified => false,
        }
    }

    fn is_caller(&self, segment: &str) -> bool {
        match Uuid::parse_str(segment) {
            Ok(id) => id == self.user_id,
            Err(_) => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALICE: &str = "0b7c2a9e-1111-4222-8333-944455556666";
    const BOB: &str = "1c8d3baf-2222-4333-8444-a55556666777";
    const CAROL: &str = "2d9e4cb0-3333-4444-8555-b66667777888";

    fn user(raw: &str) -> Uuid {
        Uuid::parse_str(raw).unwrap_or_default()
    }

    /// `users/{id}/` of the caller, as the bucket root shows it.
    fn bucket_area(raw: &str) -> &'static str {
        match raw {
            ALICE => "users/0b7c2a9e-1111-4222-8333-944455556666/",
            BOB => "users/1c8d3baf-2222-4333-8444-a55556666777/",
            _ => "users/2d9e4cb0-3333-4444-8555-b66667777888/",
        }
    }

    /// Standalone layout: bucket `beiner.gbai`, key prefix `beiner.gbdrive/`.
    fn standalone(raw: &str) -> KeyScope<'static> {
        KeyScope {
            bot_prefix: "beiner.gbdrive/",
            user_prefix: Some(bucket_area(raw)),
            user_id: user(raw),
        }
    }

    /// Org workspace layout: bucket `acme.gborg`, prefix
    /// `sales.gbai/beiner.gbdrive/`.
    fn org(raw: &str) -> KeyScope<'static> {
        KeyScope {
            bot_prefix: "sales.gbai/beiner.gbdrive/",
            user_prefix: None,
            user_id: user(raw),
        }
    }

    #[test]
    fn a_private_artifact_of_another_user_is_never_admitted() {
        let key = format!(
            "beiner.gbdrive/{}segredo/planilha.md",
            person_prefix(user(ALICE))
        );
        assert!(
            standalone(ALICE).admits(&key),
            "the owner keeps the artifact"
        );
        assert!(
            org(ALICE).admits(&format!("sales.gbai/{key}")),
            "org layout, owner"
        );
        assert!(!standalone(BOB).admits(&key), "same tenant, other user");
        assert!(
            !org(BOB).admits(&format!("sales.gbai/{key}")),
            "same org workspace, other user"
        );
    }

    #[test]
    fn another_tenants_artifact_never_resolves() {
        let foreign = format!(
            "cristo.gbdrive/{}relatorio/x.md",
            person_prefix(user(ALICE))
        );
        for caller in [ALICE, BOB, CAROL] {
            assert!(!standalone(caller).admits(&foreign));
            assert!(!org(caller).admits(&foreign));
        }
        let foreign_org = format!(
            "outra.gbai/beiner.gbdrive/{}relatorio/x.md",
            person_prefix(user(ALICE))
        );
        assert!(!org(ALICE).admits(&foreign_org), "another workspace prefix");
    }

    #[test]
    fn shared_conversation_output_is_admitted_for_every_member() {
        let key = "beiner.gbdrive/conversations/shared/releases/notas.md";
        for caller in [ALICE, BOB, CAROL] {
            assert!(standalone(caller).admits(key));
        }
        let org_key = "sales.gbai/beiner.gbdrive/conversations/shared/releases/notas.md";
        for caller in [ALICE, BOB, CAROL] {
            assert!(org(caller).admits(org_key));
        }
    }

    #[test]
    fn legacy_conversation_output_stays_hidden() {
        let legacy = "beiner.gbdrive/conversations/Relatorio-de-marco-1a2b3c4d/planilha.md";
        for caller in [ALICE, BOB] {
            assert!(!standalone(caller).admits(legacy));
        }
        assert_eq!(
            owner_of("conversations/Relatorio/planilha.md"),
            ArtifactOwner::Unverified
        );
        assert_eq!(owner_of("conversations/"), ArtifactOwner::Unverified);
    }

    #[test]
    fn the_bot_knowledge_tree_stays_bot_wide() {
        for key in [
            "beiner.gbdrive/inbox/politica.md",
            "beiner.gbdrive/documents/contrato.json",
            "beiner.gbdrive/kb/faq.txt",
        ] {
            for caller in [ALICE, BOB, CAROL] {
                assert!(standalone(caller).admits(key), "{key} for {caller}");
            }
        }
    }

    #[test]
    fn a_personal_tree_inside_the_bot_is_admitted_only_for_its_owner() {
        let mine = format!("beiner.gbdrive/users/{ALICE}/docs/nota.md");
        let theirs = format!("beiner.gbdrive/users/{BOB}/docs/nota.md");
        assert!(standalone(ALICE).admits(&mine));
        assert!(!standalone(BOB).admits(&mine));
        assert!(standalone(BOB).admits(&theirs));
        assert!(!standalone(ALICE).admits(&theirs));
    }

    #[test]
    fn the_callers_bucket_root_area_is_admitted_and_nobody_elses() {
        let mine = format!("users/{ALICE}/Conversas/relatorio/nota.md");
        let theirs = format!("users/{BOB}/Conversas/relatorio/nota.md");
        assert!(standalone(ALICE).admits(&mine));
        assert!(!standalone(ALICE).admits(&theirs));
        assert!(!standalone(BOB).admits(&mine));
        // Without a user prefix the caller has no area to address.
        assert!(!org(ALICE).admits(&mine));
    }

    #[test]
    fn an_owner_segment_must_be_a_uuid() {
        assert_eq!(
            owner_of("conversations/person/not-a-uuid/x.md"),
            ArtifactOwner::Unverified
        );
        assert_eq!(
            owner_of(&format!("conversations/person/{ALICE}/x.md")),
            ArtifactOwner::Person(user(ALICE))
        );
        assert!(!standalone(ALICE).admits("beiner.gbdrive/conversations/person/not-a-uuid/x.md"));
    }
}
