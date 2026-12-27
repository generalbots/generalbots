use super::*;

impl BotDriveLocation {
    /// Sibling archive bucket for the branch workspace. Organization-backed
    /// bots use the branch encoded in `bot_prefix`; standalone bots use their
    /// own name, matching the fallback branch in `resolve_bot_drive_location`.
    pub fn archive_bucket(&self) -> String {
        let branch = self
            .bot_prefix
            .strip_suffix(".gbai/")
            .filter(|value| !value.is_empty())
            .or_else(|| self.bucket.strip_suffix(".gbai"))
            .unwrap_or(&self.bucket);
        format!("{branch}.gbarchive")
    }

    /// Bucket plus the bot's Drive directory, i.e. what a LIST must target to
    /// enumerate this bot's files.
    pub fn drive_prefix(&self) -> String {
        self.key_prefix.clone()
    }

    /// Exact prefix of this bot's whole tree (`{…}{bot}.gb`): every
    /// `{bot}.gb*` directory of the bot, and nothing of a sibling. Safe to
    /// scan or delete — `cristo.gb` does not match `cristo-test.gbdrive/…`.
    pub fn bot_tree_prefix(&self, bot_name: &str) -> String {
        format!("{}{bot_name}.gb", self.bot_prefix)
    }

    /// Sibling archive bucket for this branch/workspace (#4545).
    ///
    /// Org layout mirrors the branch workspace in the org bucket and stores
    /// archives in the branch sibling `{branch}.gbarchive`; the standalone
    /// layout falls back to the bot name (`beiner.gbai` -> `beiner.gbarchive`).
    /// The archive bucket is never derived from a caller-supplied name.
    pub fn archive_bucket(&self) -> String {
        let workspace = self
            .bot_prefix
            .trim_end_matches('/')
            .strip_suffix(".gbai")
            .filter(|value| !value.is_empty())
            .or_else(|| {
                self.key_prefix
                    .split('/')
                    .next()
                    .and_then(|segment| segment.strip_suffix(".gbdrive"))
                    .filter(|value| !value.is_empty())
            })
            .or_else(|| {
                let trimmed = self.bucket.trim();
                let base = trimmed
                    .strip_suffix(GBORG_SUFFIX)
                    .or_else(|| trimmed.strip_suffix(".gbai"))
                    .unwrap_or(trimmed);
                (!base.is_empty()).then_some(base)
            })
            .unwrap_or("default");
        format!("{workspace}.gbarchive")
    }

    /// Mirrored archive key: the same relative path from `.gbdrive` lives in
    /// [`BotDriveLocation::archive_bucket`] under the same key prefix, so an
    /// archived `Clients/Account/Proposal.pdf` stays `Clients/Account/Proposal.pdf`.
    pub fn archive_key_for(
        &self,
        path: &str,
    ) -> Result<String, BotDrivePathError> {
        self.checked_key_for(path)
    }
}

#[cfg(test)]
mod archive_bucket_tests {
    use super::*;

    #[test]
    fn org_branch_uses_a_sibling_gbarchive_bucket() {
        let loc = resolve_bot_drive_location(
            "pragmatismo",
            Some("pragmatismo"),
            Some("pragmatismo"),
        );
        assert_eq!(loc.archive_bucket(), "pragmatismo.gbarchive");
        assert_eq!(
            loc.archive_key_for("Clients/Acme/Proposals/2026/p.pdf")
                .expect("valid relative path"),
            "pragmatismo.gbai/pragmatismo.gbdrive/Clients/Acme/Proposals/2026/p.pdf"
        );
    }

    #[test]
    fn archive_bucket_uses_the_branch_not_the_bot_or_org_name() {
        let loc = resolve_bot_drive_location(
            "oppbot",
            Some("opportunity-oppbot"),
            Some("opportunity"),
        );
        assert_eq!(loc.bucket, "opportunity.gborg");
        assert_eq!(loc.archive_bucket(), "opportunity-oppbot.gbarchive");
        assert!(!loc.archive_bucket().starts_with("oppbot"));
        assert!(!loc.archive_bucket().starts_with("opportunity.gb"));
    }

    #[test]
    fn standalone_and_same_branch_org_names_resolve_to_their_own_siblings() {
        let standalone = resolve_bot_drive_location("beiner", None, None);
        assert_eq!(standalone.archive_bucket(), "beiner.gbarchive");
        assert_eq!(
            standalone
                .archive_key_for("media/a.mp4")
                .expect("valid relative path"),
            "beiner.gbdrive/media/a.mp4"
        );
        let org = resolve_bot_drive_location("beiner", Some("beiner"), Some("beiner"));
        assert_eq!(org.archive_bucket(), "beiner.gbarchive");
        assert_ne!(standalone.bucket, org.bucket);
    }

    #[test]
    fn archive_key_mirrors_but_rejects_traversal() {
        let loc = resolve_bot_drive_location("cristo", Some("cristo"), Some("cristo-org"));
        assert_eq!(
            loc.archive_key_for("a/b.txt").expect("valid"),
            "cristo.gbai/cristo.gbdrive/a/b.txt"
        );
        assert!(loc.archive_key_for("../outro.gbdrive/x").is_err());
    }
}
/// Resolves the bucket and key prefixes for a bot's Drive tree.
///
/// `branch_slug` and `org_slug` must be the `branches.slug` and
/// `organizations.slug` columns, never the UUIDs. The branch decides the
/// workspace prefix inside the org bucket (`{branch}.gbai/`) — a bot whose
/// branch differs from its name (`oppbot` in branch `opportunity-oppbot`)
/// would otherwise write outside its own workspace. It falls back to the bot
/// name only when the caller has no branch information, which is correct for
/// every single-bot branch (`beiner`, `cristo`, …).
pub fn resolve_bot_drive_location(
    bot_name: &str,
    branch_slug: Option<&str>,
    org_slug: Option<&str>,
) -> BotDriveLocation {
    match org_slug.map(str::trim).filter(|s| !s.is_empty()) {
        Some(slug) => {
            let workspace = branch_slug
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or(bot_name);
            BotDriveLocation {
                bucket: org_drive_bucket(slug),
                key_prefix: format!("{workspace}.gbai/{bot_name}.gbdrive/"),
                bot_prefix: format!("{workspace}.gbai/"),
            }
        }
        None => BotDriveLocation {
            bucket: format!("{bot_name}.gbai"),
            key_prefix: format!("{bot_name}.gbdrive/"),
            bot_prefix: String::new(),
        },
    }
}
