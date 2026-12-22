//! Meet and Minutes share the same listeners when both are open in Desktop.

use rquickjs::{Context, Runtime};

const INLINE: &str = include_str!("../../../../../botui/ui/suite/minutes/minutes-inline.js");
#[test]
fn meeting_notes_use_scoped_drafts_without_credential_derived_keys() {
    assert!(!INLINE.contains("localStorage"));
    assert!(!INLINE.contains("GBSession.token("));
    assert!(INLINE.contains("if (!scope || !user || !id)"));
    assert!(INLINE.contains("window.GBOfflineDraft"));
    assert!(INLINE.contains("box.__minutesOwner !== active"));
}

const HARNESS: &str = r#"
const handlers = {submit: [], click: [], "htmx:afterSwap": []};
const button = {}, feedback = {setAttribute() {}};
let posts = 0, resets = 0, refreshes = 0, accepted = false;
const meeting = {getAttribute: () => "meeting"};
const form = {
    elements: [{name: "title", value: "Draft"}],
    closest: selector => selector === ".min-meeting" ? meeting : form,
    getAttribute: () => destination,
    querySelector: selector => selector.startsWith("button") ? button : feedback,
    reset() { resets++; }
};
let destination = "/api/minutes/forms/document";
const window = {
    document: {
        addEventListener(type, cb) { handlers[type].push(cb); },
        querySelectorAll() { return []; }
    },
    htmx: {ajax() { refreshes++; }},
    async fetch(url, init) {
        if (init.mode !== "same-origin" || init.redirect !== "error") throw Error("unscoped form");
        posts++;
        return {ok: true, text: async () => JSON.stringify({ok: accepted})};
    }
};
const send = () => handlers.submit.forEach(cb => cb({target: form, preventDefault() {}}));
const snapshot = () => [handlers.submit.length, handlers.click.length, posts, resets,
                        refreshes, button.disabled, feedback.textContent].join("|");
"#;

#[test]
fn one_submission_after_loading_both_apps_and_failed_save_can_retry() -> Result<(), String> {
    let runtime = Runtime::new().map_err(|e| e.to_string())?;
    let context = Context::full(&runtime).map_err(|e| e.to_string())?;
    let run = |source: &str| -> Result<(), String> {
        context
            .with(|ctx| ctx.eval::<(), _>(source))
            .map_err(|e| e.to_string())?;
        while runtime.is_job_pending() {
            runtime.execute_pending_job().map_err(|e| e.to_string())?;
        }
        Ok(())
    };
    let snapshot = || {
        context
            .with(|ctx| ctx.eval::<String, _>("snapshot()"))
            .map_err(|e| e.to_string())
    };
    run(HARNESS)?;
    run(INLINE)?;
    run(INLINE)?;
    run("destination = '/api/other'; send(); destination = '/api/minutes/forms/document'; send(); send()")?;
    assert_eq!(snapshot()?, "1|1|1|0|0|false|Could not save. Try again.");
    run("accepted = true; send()")?;
    assert_eq!(snapshot()?, "1|1|2|1|1|false|Saved.");
    Ok(())
}
