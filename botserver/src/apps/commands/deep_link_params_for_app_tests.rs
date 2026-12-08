//! Command-catalog tests. Kept in a sibling file so
//! `deep_link_params_for_app.rs` stays under the repository size limit.

use super::*;

#[cfg(test)]
mod database_verb_tests {
    use super::*;

    /// #2475 — the office `app://` contract emits `file` for every surface.
    /// The chat renderer's catalog gate drops links whose keys are all absent
    /// from the declared params, so a missing `file` key silently degrades a
    /// canonical Docs/Sheet/Slides link to plain text.
    #[test]
    fn office_apps_declare_the_contract_file_key() {
        for app in ["docs", "sheet", "slides"] {
            let params = deep_link_params_for_app(app);
            assert!(
                params.iter().any(|p| p.key == "file"),
                "{app} must declare the `file` deep-link key"
            );
        }
    }

    #[test]
    fn database_exposes_write_verbs() {
        let names: Vec<&str> = all_commands().iter().map(|command| command.name).collect();
        for name in [
            "database.rows.insert",
            "database.rows.update",
            "database.rows.delete",
            "database.rows.batch_delete",
            "database.rows.import",
            "database.table.create",
            "database.column.add",
        ] {
            assert!(names.contains(&name), "missing command {name}");
        }
    }

    /// #2752 — the catalogue flag is the only RBAC layer for chat writes.
    #[test]
    fn state_changing_database_verbs_are_admin_only() {
        for name in [
            "database.rows.insert",
            "database.rows.update",
            "database.rows.import",
            "database.rows.delete",
            "database.rows.batch_delete",
            "database.table.create",
            "database.column.add",
            "database.connections.create",
        ] {
            let command = all_commands()
                .iter()
                .find(|command| command.name == name)
                .expect("command is declared");
            assert!(command.admin_only, "{name} must be admin-only");
        }
    }
}

#[cfg(test)]
mod verb_coverage_tests {
    use super::*;

    /// #2035 — these apps had no curated verb at all, so a request to open or
    /// operate them could not be routed.
    #[test]
    fn every_app_has_at_least_one_verb() {
        for app in [
            "about",
            "automations",
            "calculator",
            "clock",
            "clock-widget",
            "concierge",
            "designer",
            "desktop",
            "memory",
            "notes",
            "o365",
            "photos",
            "plugins",
            "recycle",
            "store",
            "terminal",
            "timer",
            "weather",
        ] {
            assert!(
                !commands_for_app(app).is_empty(),
                "app {app} still has no verb"
            );
        }
    }

    #[test]
    fn office_apps_expose_create_and_export() {
        for name in [
            "docs.create",
            "docs.update",
            "docs.export",
            "sheet.create",
            "sheet.cells.set",
            "sheet.chart.create",
            "sheet.export",
            "slides.create",
            "slides.slide.add",
            "canvas.create",
            "canvas.export",
        ] {
            assert!(
                all_commands().iter().any(|command| command.name == name),
                "missing office verb {name}"
            );
        }
    }
}

#[cfg(test)]
mod surface_coverage_tests {
    use super::*;

    /// #2036 — every registered app must be reachable in both modes: a verb for
    /// api.find/api.exec, a deep link to point at a record, and a UI hint so a
    /// plan follows the app's real flow.
    #[test]
    fn every_registry_app_has_a_verb_a_deep_link_and_a_ui_hint() {
        for app in crate::apps::registry::all_apps() {
            // #2501/#2503 — UI-only preview apps; see UI_ONLY_PREVIEW_APPS in
            // the parent module for the scoped justification and owner issues.
            if crate::apps::commands::UI_ONLY_PREVIEW_APPS.contains(&app.id.as_str()) {
                continue;
            }
            assert!(
                !commands_for_app(&app.id).is_empty(),
                "{} has no curated verb",
                app.id
            );
            assert!(
                crate::apps::commands::all_deep_links().any(|(id, _)| *id == app.id),
                "{} has no deep link",
                app.id
            );
            assert!(
                !ui_sequence_hint_for(&app.id).is_empty(),
                "{} has no UI sequence hint",
                app.id
            );
        }
    }
}

#[cfg(test)]
mod command_name_tests {
    use super::*;
    use std::collections::HashSet;

    /// Two commands with the same name make api.find and the executor
    /// ambiguous; the joined table must stay unique.
    #[test]
    fn command_names_are_unique() {
        let mut seen = HashSet::new();
        for command in all_commands() {
            assert!(
                seen.insert(command.name),
                "duplicate command name {}",
                command.name
            );
        }
    }
}

#[cfg(test)]
mod learned_skill_tests {
    use super::*;

    /// #3099 — the five learning-loop verbs are declared: a chat session can
    /// read what was learned, derive a proposal, accept it and toggle one.
    #[test]
    fn the_learning_loop_verbs_are_declared() {
        let names: Vec<&str> = all_commands().iter().map(|c| c.name).collect();
        for name in [
            "skills.learned.list",
            "skills.proposals.create",
            "skills.proposals.accept",
            "skills.enable",
            "skills.disable",
        ] {
            assert!(names.contains(&name), "missing command {name}");
        }
        for (name, admin_only) in [
            ("skills.learned.list", false),
            ("skills.proposals.create", false),
            ("skills.proposals.accept", true),
            ("skills.enable", true),
            ("skills.disable", true),
        ] {
            let command = all_commands()
                .iter()
                .find(|c| c.name == name)
                .expect("declared");
            assert_eq!(command.admin_only, admin_only, "{name} admin flag");
        }
    }

    /// #3099 — a learning command points at the Settings skills card, so the
    /// chat answer opens the review surface instead of a dead link.
    #[test]
    fn a_learning_command_opens_the_settings_skills_card() {
        for name in [
            "skills.learned.list",
            "skills.proposals.create",
            "skills.proposals.accept",
            "skills.enable",
            "skills.disable",
        ] {
            let command = all_commands()
                .iter()
                .find(|c| c.name == name)
                .expect("declared");
            assert!(
                command
                    .deep_link
                    .is_some_and(|link| link.contains("app://settings")),
                "{name} must deep-link into the Settings skills card"
            );
        }
    }

    /// #3099 — the focused-skill key is declared, so the chat renderer's
    /// catalog gate keeps a link that opens one learned skill.
    #[test]
    fn settings_declares_the_skill_focus_key() {
        let params = deep_link_params_for_app("settings");
        assert!(
            params.iter().any(|p| p.key == "skill_id"),
            "settings must declare the skill_id deep-link key"
        );
        assert!(
            params.iter().any(|p| p.key == "section"),
            "settings must keep its section key"
        );
        // Another app is untouched.
        assert!(
            !deep_link_params_for_app("crm")
                .iter()
                .any(|p| p.key == "skill_id"),
            "the skill key must not leak into other apps"
        );
    }
}
