//! Exercise the shipped Memory dialogs without writing to a real workspace.

use rquickjs::{Context, Runtime};

const STATE: &str = include_str!("../../../../../botui/ui/suite/memory/memory-state.js");
const MODALS: &str = include_str!("../../../../../botui/ui/suite/memory/memory-modals.js");

const SETUP: &str = r#"
var window = globalThis;
const file = { files: [] };
const report = { classList: { add() {}, remove() {} } };
const controls = {
    "mem-import-file": file, "mem-import-report": report, "mem-import-run": {},
    "mem-f-content": { value: "New memory" }, "mem-save-item": {}
};
const document = {
    addEventListener() {}, getElementById: id => controls[id], querySelectorAll: () => []
};
class URLSearchParams { set() {} toString() { return ""; } }
const writes = [];
const created = { id: "new", content: "New memory" };
async function fetch(url, options) {
    if (options.method === "POST") writes.push(JSON.parse(options.body));
    return {
        ok: true,
        json: async () => ({
            report: { created: 0, would_create: 2, superseded: 1, skipped: 3 },
            memory: created,
            items: [created]
        })
    };
}
"#;
const SCENARIO: &str = r#"
function check(condition, message) { if (!condition) throw Error(message); }
async function run() {
    file.files = [{ text: async () => '[{"content":"first"}]' }];
    await runImport(true);
    check(report.innerHTML.includes("Created: 2") && report.innerHTML.includes("Updated: 1"),
        "preview reports projected additions and replacements");
    file.files = [{ text: async () => 'invalid JSON' }];
    await runImport(false);
    check(writes.length === 1, "invalid selection cannot import the previous preview");
    file.files = [{ text: async () => '{"items":[{"content":"second"}]}' }];
    await Promise.all([runImport(false), runImport(false)]);
    check(writes.length === 2 && writes[1].items[0].content === "second", "current file sent once");
    let release;
    file.files = [{ text: () => new Promise(resolve => { release = resolve; }) }];
    const pending = runImport(false);
    memCloseModals();
    release('[{"content":"cancelled"}]');
    await pending;
    check(writes.length === 2, "closing during file read prevents submission");

    MemState.selectedId = "old";
    MemState.draft = "Previous draft";
    MemState.draftRevision += 1;
    MemState.forgetOpen = true;
    await Promise.all([memSaveNewItem(), memSaveNewItem()]);
    check(writes.length === 3, "double click adds one memory");
    check(MemState.selectedId === created.id && MemState.draft === created.content,
        "new memory never inherits another item's draft");
    check(!MemState.forgetOpen, "confirmation cannot carry over to another memory");
    const refresh = loadItems();
    MemState.draft = "edited during refresh";
    MemState.draftRevision += 1;
    await refresh;
    check(MemState.draft === "edited during refresh", "in-flight edits survive refresh");
}
run().then(() => { globalThis.result = "ok"; }, error => { globalThis.result = String(error); });
"#;

#[test]
fn memory_import_and_new_item_keep_the_current_content() -> Result<(), String> {
    let runtime = Runtime::new().map_err(|error| error.to_string())?;
    let context = Context::full(&runtime).map_err(|error| error.to_string())?;
    for source in [SETUP, STATE, MODALS, SCENARIO] {
        context
            .with(|ctx| ctx.eval::<(), _>(source))
            .map_err(|error| format!("load memory scenario: {error}"))?;
    }
    for _ in 0..100 {
        if !runtime.is_job_pending() {
            break;
        }
        runtime.execute_pending_job().map_err(|error| error.to_string())?;
    }
    let result = context
        .with(|ctx| ctx.eval::<String, _>("globalThis.result || 'unfinished'"))
        .map_err(|error| error.to_string())?;
    assert_eq!(result, "ok");
    Ok(())
}
