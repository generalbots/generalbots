use super::*;
use super::super::notes_groups_stub::{Env, Group, SEED_TS};
use super::super::support::{require_locale_key_line, require_locale_line_contains};

const GROUP_KEYS: [&str; 33] = [
    "notes-count",
    "notes-count-one",
    "notes-count-filtered",
    "notes-groups-filter",
    "notes-groups-all",
    "notes-groups-ungrouped",
    "notes-groups-option",
    "notes-groups-count",
    "notes-groups-count-one",
    "notes-groups-manage",
    "notes-groups-panel",
    "notes-groups-new",
    "notes-groups-create",
    "notes-groups-rename",
    "notes-groups-rename-name",
    "notes-groups-save",
    "notes-groups-cancel",
    "notes-groups-dissolve",
    "notes-groups-dissolve-name",
    "notes-groups-dissolve-confirm",
    "notes-groups-empty-title",
    "notes-groups-empty-desc",
    "notes-groups-empty-action",
    "notes-groups-none-yet",
    "notes-groups-invalid",
    "notes-groups-duplicate",
    "notes-groups-created",
    "notes-groups-renamed",
    "notes-groups-dissolved",
    "notes-groups-moved",
    "notes-groups-failed",
    "notes-groups-retry",
    "notes-groups-move-note",
];

pub(super) fn key(index: usize) -> String {
    SEED_TS[index].to_string()
}

pub(super) fn group_named(env: &Env, name: &str) -> Option<Group> {
    env.groups_list()
        .into_iter()
        .find(|group| group.name == name)
}

pub(super) fn seed_count(env: &Env) -> usize {
    env.notes_list().len()
}


pub(super) fn check_group_locales() {
    for key_name in GROUP_KEYS {
        require_locale_key_line("botlib/locales/{locale}/apps.ftl", key_name);
    }
    for key_name in ["notes-count", "notes-groups-count", "notes-groups-option"] {
        require_locale_line_contains(
            "botlib/locales/{locale}/apps.ftl",
            key_name,
            "{count}",
        );
    }
    require_locale_line_contains(
        "botlib/locales/{locale}/apps.ftl",
        "notes-groups-option",
        "{name}",
    );
    require_locale_line_contains(
        "botlib/locales/{locale}/apps.ftl",
        "notes-groups-move-note",
        "{title}",
    );
}
