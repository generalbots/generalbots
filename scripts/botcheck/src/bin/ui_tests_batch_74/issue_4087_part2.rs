use super::*;
use super::super::common::{require_match, read, LOCALES};

pub(super) fn check_recurrence_locales() {
    let keys = [
        "tasks-repeat",
        "tasks-repeat-none",
        "tasks-repeat-daily",
        "tasks-repeat-weekly",
        "tasks-repeat-monthly",
        "tasks-repeat-start",
        "tasks-repeat-time",
        "tasks-repeat-weekday",
        "tasks-repeat-monthday",
        "tasks-repeat-timezone",
        "tasks-repeat-end",
        "tasks-repeat-end-never",
        "tasks-repeat-end-until",
        "tasks-repeat-end-count",
        "tasks-repeat-count-label",
        "tasks-repeat-rule-weekly",
        "tasks-repeat-rule-monthly",
        "tasks-repeat-rule-daily",
        "tasks-repeat-rule-end-until",
        "tasks-repeat-rule-end-count",
        "tasks-repeat-rule-end-never",
        "tasks-repeat-skip",
        "tasks-repeat-move",
        "tasks-repeat-moved",
        "tasks-repeat-empty",
        "tasks-repeat-required",
        "tasks-repeat-created",
        "tasks-repeat-partial",
        "tasks-repeat-series",
        "tasks-repeat-scope",
        "tasks-repeat-scope-this",
        "tasks-repeat-scope-following",
        "tasks-repeat-cancel-future",
        "tasks-repeat-cancelled",
        "tasks-repeat-conflict",
        "tasks-repeat-completed-preserved",
        "tasks-repeat-saved",
        "tasks-repeat-save-failed",
    ];
    for locale in LOCALES {
        let source = read(&format!("botlib/locales/{locale}/ui-productivity.ftl"));
        for key in keys {
            require_match(
                &source,
                &format!("(?m)^{key}\\s*="),
                &format!("catalog {locale} carries {key}"),
            );
        }
    }
}
