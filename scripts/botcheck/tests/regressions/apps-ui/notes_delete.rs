//! The server permits only owners to delete, and a board can change mid-request.

use rquickjs::{Context, Runtime};

const STORE: &str = include_str!("../../../../../botui/ui/suite/notes/notes.js");
const RENDER: &str = include_str!("../../../../../botui/ui/suite/notes/modules/11_render.js");
const HARNESS: &str = r#"
let release, deletes = 0;
const undo = [];
const board = {style: {}, querySelectorAll: () => []};
const window = {GBNotesRecover: {record: entry => undo.push(entry.key)}};
const document = {
    getElementById: id => id === "notesBoard" ? board : null,
    addEventListener() {}
};
const clearTimeout = () => {};
const gbFormatDateTime = () => "";
const response = body => ({ok: true, json: () => body});
function fetch(url, options) {
    if (options.method === "DELETE") {
        deletes++;
        return new Promise(resolve => { release = () => resolve(response({ok: true})); });
    }
    if (options.method === "POST") return Promise.resolve(response({id: "new"}));
    return Promise.resolve(response({notes: [
        {id: "own", mine: true, role: "owner", text: "Original"},
        {id: "shared", mine: false, role: "editor", text: "Shared"}
    ]}));
}
"#;

#[test]
fn editor_cannot_delete_and_pending_delete_targets_the_original_note() -> Result<(), String> {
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
    run(HARNESS)?;
    run(STORE)?;
    run(RENDER)?;
    let html = context
        .with(|ctx| ctx.eval::<String, _>("board.innerHTML"))
        .map_err(|e| e.to_string())?;
    assert!(html.contains("data-del-key=\"own\""));
    assert!(!html.contains("data-del-key=\"shared\""));
    run("const notes = window.GBNotes;
         notes.remove('shared'); notes.remove('own', {record: true}); notes.add('New')")?;
    run("release()")?;
    let result = context
        .with(|ctx| {
            ctx.eval::<String, _>(
                "[deletes, undo.join(','), notes.list().map(n => n.id).join(',')].join('|')",
            )
        })
        .map_err(|e| e.to_string())?;
    assert_eq!(result, "1|own|new,shared");
    Ok(())
}
