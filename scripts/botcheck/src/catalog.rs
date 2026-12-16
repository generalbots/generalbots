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
];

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
}
