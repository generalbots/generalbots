use serde::Serialize;
use std::collections::BTreeSet;
use std::path::Path;

#[derive(Serialize, Debug)]
pub struct Case {
    pub id: &'static str,
    pub path: &'static str,
    pub issues: &'static [u32],
    pub inputs: &'static [&'static str],
    pub engine: &'static str,
}

// Reviewed migration metadata. Every registered case carries the fields required
// to inventory and retire its Node-era predecessor without discovery-by-name.
#[derive(Serialize, Debug)]
pub struct ManifestEntry {
    pub id: &'static str,
    pub category: &'static str,
    pub fixtures: &'static [&'static str],
    pub services: &'static [&'static str],
    pub selection: &'static str,
    pub expected: &'static str,
    pub replacement: &'static str,
    pub owner: &'static str,
    pub status: &'static str,
    pub required: bool,
    pub reason: &'static str,
}

// Registration is intentionally separate from discovery. This table is the ONLY dispatch list.
macro_rules! suite {
    ($id:literal, $file:literal, $issue:literal, $engine:literal, $($input:literal),+ $(,)?) => {
        Case {
            id: $id, path: concat!("botui/ui/suite/tests/", $file),
            issues: &[$issue], engine: $engine,
            inputs: &[$(concat!("botui/ui/suite/", $input)),+],
        }
    };
}
pub static CASES: &[Case] = &[
    Case {
        id: "plugins.install",
        path: "scripts/botcheck/src/ui/plugins-install.js",
        issues: &[4362],
        engine: "shared-ui",
        inputs: &["botui/ui/suite/plugins/"],
    },
    Case {
        id: "chat.composer",
        path: "scripts/botcheck/src/ui/chat-composer-contract.js",
        issues: &[3706],
        engine: "shared-ui",
        inputs: &["botui/ui/suite/chat/"],
    },
    Case {
        id: "chat.render",
        path: "scripts/botcheck/src/ui/chat-render-contract.js",
        issues: &[3853],
        engine: "shared-ui",
        inputs: &["botui/ui/suite/chat/"],
    },
    Case {
        id: "settings.admin-workspace",
        path: "botui/tests/admin_workspace.test.js",
        issues: &[],
        engine: "shared-ui",
        inputs: &["botui/ui/suite/settings/"],
    },
    Case {
        id: "learn.session",
        path: "botui/tests/learn_session.test.js",
        issues: &[],
        engine: "shared-ui",
        inputs: &["botui/ui/suite/learn/"],
    },
    Case {
        id: "memory.session",
        path: "botui/tests/memory_session.test.js",
        issues: &[],
        engine: "shared-ui",
        inputs: &["botui/ui/suite/memory/"],
    },
    Case {
        id: "people.workspace",
        path: "botui/tests/people_workspace.test.js",
        issues: &[],
        engine: "shared-ui",
        inputs: &["botui/ui/suite/people/"],
    },
    Case {
        id: "slides.persistence",
        path: "botui/tests/slides_persistence.test.js",
        issues: &[],
        engine: "shared-ui",
        inputs: &["botui/ui/suite/slides/"],
    },
    Case {
        id: "workspace.editor",
        path: "botui/tests/workspace_editor.test.js",
        issues: &[],
        engine: "shared-ui",
        inputs: &["botui/ui/suite/workspace/"],
    },
    suite!(
        "settings.model-key",
        "webtest-settings-model-key.js",
        3236,
        "settings",
        "settings/"
    ),
    suite!(
        "mail.narrow",
        "issue_3680_mail_narrow_offline.js",
        3680,
        "shared-ui",
        "mail/"
    ),
    suite!(
        "notepad.more",
        "issue_3684_notepad_more_offline.js",
        3684,
        "shared-ui",
        "notepad/"
    ),
    suite!(
        "campaigns.social-narrow",
        "issue_3686_narrow_offline.js",
        3686,
        "shared-ui",
        "campaigns/",
        "social/"
    ),
    suite!(
        "learn.narrow",
        "issue_3688_learn_narrow_offline.js",
        3688,
        "shared-ui",
        "learn/"
    ),
    suite!(
        "fraud.narrow",
        "issue_3690_fraud_narrow_offline.js",
        3690,
        "shared-ui",
        "fraud/"
    ),
    suite!(
        "browser.narrow",
        "issue_3694_browser_narrow_offline.js",
        3694,
        "shared-ui",
        "browser/"
    ),
    suite!(
        "vibe.review-placeholders",
        "issue_4343_vibe_review_placeholders_offline.js",
        4343,
        "shared-ui",
        "vibe/"
    ),
    suite!(
        "collab.realtime",
        "issue_3012_collab_cursor_presence_offline.js",
        3012,
        "shared-ui",
        "js/",
        "docs/modules/",
        "sheet/",
        "slides/modules/",
        "css/"
    ),
];

macro_rules! manifest {
    ($id:literal, $category:literal, $fixtures:expr, $selection:literal, $expected:literal, $replacement:literal, $owner:literal $(,)?) => {
        ManifestEntry {
            id: $id,
            category: $category,
            fixtures: $fixtures,
            services: &["none"],
            selection: $selection,
            expected: $expected,
            replacement: $replacement,
            owner: $owner,
            status: "scheduled",
            required: true,
            reason: "",
        }
    };
}

pub static MANIFEST: &[ManifestEntry] = &[
    manifest!("plugins.install", "shared-ui-contract",
        &["scripts/botcheck/src/ui/plugins-install.js", "botui/ui/suite/plugins/"],
        "id plugins.install or feature prefix plugins", "One upload, signing refusal, version checks and activation pass",
        "Rust QuickJS shared-ui worker", "suite-plugins"),
    manifest!("chat.composer", "shared-ui-contract",
        &["scripts/botcheck/src/ui/chat-composer-contract.js", "botui/ui/suite/chat/"],
        "id chat.composer or feature prefix chat", "chat composer source contract passes",
        "Rust QuickJS shared-ui worker (retires legacy chat composer contract)", "suite-chat"),
    manifest!("chat.render", "shared-ui-contract",
        &["scripts/botcheck/src/ui/chat-render-contract.js", "botui/ui/suite/chat/"],
        "id chat.render or feature prefix chat", "chat render source contract passes",
        "Rust QuickJS shared-ui worker (retires legacy chat render contract)", "suite-chat"),
    manifest!("settings.admin-workspace", "settings-pilot",
        &["botui/ui/suite/settings/main/06_users_groups.js"],
        "id settings.admin-workspace or feature prefix settings", "four administrator workspace paging and request assertions pass",
        "Rust QuickJS shared-ui worker (retires legacy Node admin workspace test)", "suite-settings"),
    manifest!("learn.session", "suite-offline-port",
        &["botui/ui/suite/learn/learn-app.js", "botui/ui/suite/learn/learn-enroll.js"],
        "id learn.session or feature prefix learn", "Learn session and enrollment contracts pass in QuickJS",
        "Rust QuickJS shared-ui worker (retires legacy Node Learn test)", "suite-learn"),
    manifest!("memory.session", "suite-offline-port",
        &["botui/ui/suite/memory/memory-state.js", "botui/ui/suite/memory/memory-modals.js"],
        "id memory.session or feature prefix memory", "Memory session and deletion contracts pass in QuickJS",
        "Rust QuickJS shared-ui worker (retires legacy Node Memory test)", "suite-memory"),
    manifest!("people.workspace", "suite-offline-port",
        &["botui/ui/suite/people/modules/people-state/01_state_helpers.js", "botui/ui/suite/people/modules/people-state/02_contacts.js", "botui/ui/suite/people/modules/people-state/03_directory_boot.js"],
        "id people.workspace or feature prefix people", "People workspace and contact contracts pass in QuickJS",
        "Rust QuickJS shared-ui worker (retires legacy Node People test)", "suite-people"),
    manifest!("slides.persistence", "suite-offline-port",
        &["botui/ui/suite/slides/modules/01_persistence.js", "botui/ui/suite/slides/modules/99_init.js"],
        "id slides.persistence or feature prefix slides", "Slides persistence contracts pass in QuickJS",
        "Rust QuickJS shared-ui worker (retires legacy Node Slides test)", "suite-slides"),
    manifest!("workspace.editor", "suite-offline-port",
        &["botui/ui/suite/workspace/workspace-inline.js"],
        "id workspace.editor or feature prefix workspace", "Workspace editor navigation contracts pass in QuickJS",
        "Rust QuickJS shared-ui worker (retires legacy Node Workspace test)", "suite-workspace"),
    manifest!("settings.model-key", "settings-pilot",
        &[ "botui/ui/suite/settings/partials/12_model.html", "botui/ui/suite/settings/settings-model.js", "botui/ui/suite/settings/settings-model-tuning.js", "botserver/crates/botsettings/src/model_config/mod.rs", ],
        "id settings.model-key or feature prefix settings", "48 Settings assertions pass",
        "Rust QuickJS settings worker (retires legacy settings-model-key test)", "suite-settings"),
    manifest!("mail.narrow", "suite-offline-port",
        &["botui/ui/suite/tests/issue_3680_mail_narrow_offline.js", "botui/ui/suite/mail/"],
        "id mail.narrow or feature prefix mail", "mail narrow offline regression passes in QuickJS",
        "Rust QuickJS shared-ui worker (retires legacy mail narrow test)", "suite-mail"),
    manifest!("notepad.more", "suite-offline-port",
        &["botui/ui/suite/tests/issue_3684_notepad_more_offline.js", "botui/ui/suite/notepad/"],
        "id notepad.more or feature prefix notepad", "notepad more-menu offline regression passes in QuickJS",
        "Rust QuickJS shared-ui worker (retires legacy notepad more test)", "suite-office"),
    manifest!("campaigns.social-narrow", "suite-offline-port",
        &[ "botui/ui/suite/tests/issue_3686_narrow_offline.js", "botui/ui/suite/campaigns/", "botui/ui/suite/social/", ],
        "id campaigns.social-narrow or feature prefix campaigns", "campaigns and social narrow offline regression passes in QuickJS",
        "Rust QuickJS shared-ui worker (retires legacy campaigns social narrow test)", "suite-offline"),
    manifest!("learn.narrow", "suite-offline-port",
        &["botui/ui/suite/tests/issue_3688_learn_narrow_offline.js", "botui/ui/suite/learn/"],
        "id learn.narrow or feature prefix learn", "learn narrow offline regression passes in QuickJS",
        "Rust QuickJS shared-ui worker (retires legacy learn narrow test)", "suite-offline"),
    manifest!("fraud.narrow", "suite-offline-port",
        &["botui/ui/suite/tests/issue_3690_fraud_narrow_offline.js", "botui/ui/suite/fraud/"],
        "id fraud.narrow or feature prefix fraud", "fraud narrow offline regression passes in QuickJS",
        "Rust QuickJS shared-ui worker (retires legacy fraud narrow test)", "suite-xrm"),
    manifest!("browser.narrow", "suite-offline-port",
        &["botui/ui/suite/tests/issue_3694_browser_narrow_offline.js", "botui/ui/suite/browser/"],
        "id browser.narrow or feature prefix browser", "browser narrow offline regression passes in QuickJS",
        "Rust QuickJS shared-ui worker (retires legacy browser narrow test)", "suite-offline"),
    manifest!("vibe.review-placeholders", "suite-offline-port",
        &["botui/ui/suite/tests/issue_4343_vibe_review_placeholders_offline.js", "botui/ui/suite/vibe/vibe-run-review.js"],
        "id vibe.review-placeholders or feature prefix vibe", "localized review placeholders and Chat context pass in QuickJS",
        "Rust QuickJS shared-ui worker (retires standalone Node review test)", "suite-vibe"),
    manifest!("collab.realtime", "suite-offline-port",
        &["botui/ui/suite/tests/issue_3012_collab_cursor_presence_offline.js", "botui/ui/suite/js/collab.js", "botui/ui/suite/js/collab-socket.js", "botui/ui/suite/js/collab-follow.js", "botui/ui/suite/docs/modules/05_collab.js", "botui/ui/suite/docs/modules/07_presence.js", "botui/ui/suite/sheet/js/modules-sheet-advanced/21_presence.js", "botui/ui/suite/slides/modules/05_presence.js"],
        "id collab.realtime or feature prefix collab", "multi-collab cursor, presence, typing and resync contracts pass in QuickJS",
        "Rust QuickJS shared-ui worker (retires standalone Node collab realtime test)", "suite-office"),
];

const MANIFEST_STATUSES: &[&str] = &["scheduled", "skipped", "unavailable"];

fn check_manifest_ids<'a>(
    ids: impl IntoIterator<Item = &'a str>,
    entries: &[ManifestEntry],
) -> Result<(), String> {
    let case_ids: BTreeSet<&str> = ids.into_iter().collect();
    let mut manifest_ids = BTreeSet::new();
    for entry in entries {
        if !manifest_ids.insert(entry.id) {
            return Err(format!("duplicate manifest id: {}", entry.id));
        }
        if !case_ids.contains(entry.id) {
            return Err(format!("orphaned manifest entry: {}", entry.id));
        }
        for (label, value) in [
            ("category", entry.category),
            ("selection", entry.selection),
            ("expected", entry.expected),
            ("replacement", entry.replacement),
            ("owner", entry.owner),
            ("status", entry.status),
        ] {
            if value.trim().is_empty() || value.trim() == "-" {
                return Err(format!("missing manifest {label} for {}", entry.id));
            }
        }
        if !MANIFEST_STATUSES.contains(&entry.status) {
            return Err(format!(
                "unknown manifest status {:?} for {}",
                entry.status, entry.id
            ));
        }
        if entry.fixtures.is_empty()
            || entry
                .fixtures
                .iter()
                .any(|value| value.trim().is_empty() || value.trim() == "-")
        {
            return Err(format!("missing manifest fixtures for {}", entry.id));
        }
        if entry.services.is_empty()
            || entry
                .services
                .iter()
                .any(|value| value.trim().is_empty() || value.trim() == "-")
        {
            return Err(format!("missing manifest services for {}", entry.id));
        }
        if entry.status == "scheduled" {
            if !entry.reason.trim().is_empty() {
                return Err(format!("scheduled manifest entry has a reason: {}", entry.id));
            }
        } else if entry.reason.trim().is_empty() {
            return Err(format!(
                "{} manifest entry needs a reason: {}",
                entry.status, entry.id
            ));
        }
    }
    if let Some(missing) = case_ids.difference(&manifest_ids).next() {
        return Err(format!("registered case has no manifest entry: {missing}"));
    }
    Ok(())
}

pub fn manifest_entry(id: &str) -> Option<&'static ManifestEntry> {
    MANIFEST.iter().find(|entry| entry.id == id)
}

pub fn inventory(paths: &[String]) -> BTreeSet<&str> {
    paths
        .iter()
        .map(String::as_str)
        .filter(|p| {
            p.starts_with("botui/")
                && p.contains("/tests/")
                && [".js", ".cjs", ".mjs"].iter().any(|ext| p.ends_with(ext))
        })
        .collect()
}

pub fn validate<'a>(paths: &'a [String], root: &Path) -> Result<BTreeSet<&'a str>, String> {
    check_manifest_ids(CASES.iter().map(|case| case.id), MANIFEST)?;
    let candidates = inventory(paths);
    let mut pending = candidates.clone();
    let mut ids = BTreeSet::new();
    let mut sources = BTreeSet::new();
    for case in CASES {
        pending.remove(case.path);
        if !ids.insert(case.id)
            || !sources.insert(case.path)
            || !paths.iter().any(|path| path == case.path)
            || !root.join(case.path).is_file()
        {
            return Err(format!(
                "duplicate ID, duplicate path or missing source: {} ({})",
                case.id, case.path
            ));
        }
    }
    let expected = std::fs::read_to_string(root.join("scripts/botcheck/pending.txt"))
        .map_err(|err| format!("read UI inventory: {err}"))?;
    for path in &pending {
        if !root.join(path).is_file() {
            return Err(format!("missing UI inventory input {path}"));
        }
    }
    let registered = expected.lines().collect::<BTreeSet<_>>();
    if registered.len() != expected.lines().count() {
        return Err("duplicate pending path".into());
    }
    if let Some(path) = pending.symmetric_difference(&registered).next() {
        return Err(format!("UI inventory drift at {path}. Review the candidate and update the catalog or pending.txt"));
    }
    Ok(pending)
}

pub fn select(selector: &str, changes: &[String]) -> Result<Vec<&'static Case>, String> {
    if selector == "--all" {
        return Ok(CASES.iter().collect());
    }
    if selector == "--changed" {
        // Only narrow when ALL changed paths map to specific cases. Rust route changes,
        // harness edits, shared UI assets and clean CI checkouts run the full registered set.
        let affected = |case: &Case, path: &String| {
            case.path == path || case.inputs.iter().any(|prefix| path.starts_with(prefix))
        };
        if changes.is_empty()
            || changes
                .iter()
                .any(|p| !CASES.iter().any(|c| affected(c, p)))
        {
            return Ok(CASES.iter().collect());
        }
        return Ok(CASES
            .iter()
            .filter(|c| changes.iter().any(|p| affected(c, p)))
            .collect());
    }
    let cases: Vec<_> = CASES
        .iter()
        .filter(|c| c.id == selector || c.id.split('.').next() == Some(selector))
        .collect();
    if cases.is_empty() {
        Err(format!("unknown or unavailable test selector {selector:?}"))
    } else {
        Ok(cases)
    }
}

pub fn shard<'a>(cases: Vec<&'a Case>, part: usize, total: usize) -> Vec<&'a Case> {
    cases
        .into_iter()
        .enumerate()
        .filter(|(index, _)| index % total == part.saturating_sub(1))
        .map(|(_, case)| case)
        .collect()
}

pub fn execute(root: &Path, id: &str) -> Result<String, String> {
    let case = CASES
        .iter()
        .find(|case| case.id == id)
        .ok_or("unregistered test")?;
    match case.engine {
        "settings" => crate::settings::run(root),
        "shared-ui" => {
            let file = root.join(case.path);
            let meta = file.symlink_metadata().map_err(|e| e.to_string())?;
            if !meta.is_file()
                || meta.len() > 512 * 1024
                || file.canonicalize().map_err(|e| e.to_string())?
                    != root
                        .canonicalize()
                        .map_err(|e| e.to_string())?
                        .join(case.path)
            {
                return Err("expected a bounded, regular test file in this checkout".into());
            }
            let input = std::fs::read_to_string(file).map_err(|e| e.to_string())?;
            crate::ui::run(root, &input)
        }
        _ => Err("unknown engine".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn selection_fails_closed_and_falls_back_on_shared_changes() {
        assert!(select("not-a-feature", &[]).is_err());
        assert_eq!(
            select("--changed", &["botui/ui/suite/mail/mail.css".into()]).unwrap()[0].id,
            "mail.narrow"
        );
        assert_eq!(
            select("--changed", &["botui/ui/suite/js/ui.js".into()])
                .unwrap()
                .len(),
            CASES.len()
        );
        assert_eq!(select("settings.model-key", &[]).unwrap().len(), 1);
        assert!(execute(Path::new("."), "../../file.js").is_err());
    }

    #[test]
    fn shards_partition_registered_cases_exactly_once() {
        for total in 1..=5 {
            let mut ids = BTreeSet::new();
            for part in 1..=total {
                for case in shard(CASES.iter().collect(), part, total) {
                    assert!(ids.insert(case.id), "duplicate case in shard partition");
                }
            }
            assert_eq!(ids.len(), CASES.len());
        }
        let empty = shard(CASES.iter().collect(), 99, 100);
        assert!(empty.is_empty());
    }

    fn manifest_entry(id: &'static str) -> ManifestEntry {
        ManifestEntry {
            id,
            category: "test",
            fixtures: &["fixture"],
            services: &["none"],
            selection: "id",
            expected: "pass",
            replacement: "Rust port",
            owner: "suite-test",
            status: "scheduled",
            required: true,
            reason: "",
        }
    }

    #[test]
    fn manifest_records_reviewed_fields_for_every_registered_case() {
        assert!(check_manifest_ids(CASES.iter().map(|case| case.id), MANIFEST).is_ok());
        assert_eq!(MANIFEST.len(), CASES.len());
        let settings = MANIFEST
            .iter()
            .find(|entry| entry.id == "settings.model-key")
            .expect("settings manifest row");
        assert_eq!(settings.category, "settings-pilot");
        assert_eq!(settings.expected, "48 Settings assertions pass");
        assert!(settings.fixtures.contains(&"botui/ui/suite/settings/partials/12_model.html"));
        for entry in MANIFEST {
            assert!(!entry.category.is_empty());
            assert!(!entry.fixtures.is_empty());
            assert!(!entry.services.is_empty());
            assert!(!entry.selection.is_empty());
            assert!(!entry.expected.is_empty());
            assert!(!entry.replacement.is_empty());
            assert!(!entry.owner.is_empty());
            assert_eq!(entry.status, "scheduled");
            assert!(entry.required);
        }
    }

    #[test]
    fn manifest_rejects_duplicate_orphan_missing_and_unavailable_without_reason() {
        let good = manifest_entry("a");
        assert!(check_manifest_ids(["a"], std::slice::from_ref(&good)).is_ok());
        let duplicate = [manifest_entry("a"), manifest_entry("a")];
        assert!(check_manifest_ids(["a"], &duplicate).is_err());
        let orphan = [manifest_entry("b")];
        assert!(check_manifest_ids(["a"], &orphan).is_err());
        let missing = [manifest_entry("a")];
        assert!(check_manifest_ids(["a", "b"], &missing).is_err());
        let mut bad = manifest_entry("a");
        bad.status = "unavailable";
        assert!(check_manifest_ids(["a"], &[bad]).is_err());
        let mut skipped = manifest_entry("a");
        skipped.status = "skipped";
        skipped.reason = "requires live provider";
        assert!(check_manifest_ids(["a"], &[skipped]).is_ok());
        let mut empty = manifest_entry("a");
        empty.fixtures = &[];
        assert!(check_manifest_ids(["a"], &[empty]).is_err());
    }

}
