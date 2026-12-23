//! Exercise the deployed grid against out-of-order filter and table responses.

use rquickjs::{Context, Runtime};

const STATE: &str = include_str!("../../../../../botui/ui/suite/database/modules/01_state.js");
const RENDER: &str = include_str!("../../../../../botui/ui/suite/database/modules/02_render.js");
const ACTIONS: &str = include_str!("../../../../../botui/ui/suite/database/modules/03_actions.js");

const SCENARIO: &str = r#"
const controls = {
    'db-selection-bar': {},
    'db-next-page': {},
    'db-grid-container': {
        setAttribute() {}, querySelector() { return null; }
    }
};
const document = {
    querySelectorAll: () => [],
    getElementById: id => controls[id],
    createElement: () => ({ get innerHTML() { return this.textContent; } })
};
const CSS = { escape: s => s };
const pending = [];
DB.fetchJson = url => new Promise(resolve => pending.push({url, resolve}));
DB.tables = ['customers', 'regions'].map(name => ({
    name, columns: [
        { name: 'id', data_type: 'integer', is_pk: true },
        { name: 'name', data_type: 'text' },
        { name: 'city', data_type: 'text' }
    ]
}));
function check(condition, message) { if (!condition) throw Error(message); }
async function run() {
    const initial = DB.loadTableData('customers');
    pending.shift().resolve({rows: [{id: 1}, {id: 2}], total: 150});
    await initial;
    DB.activeCell = {row: 0, col: 'id', colIdx: 2};
    DB.navigate(0, 1);
    check(DB.activeCell.col === 'name', 'Right moves one data column');
    DB.navigate(1, 0);
    check(DB.activeCell.col === 'name' && DB.activeCell.row === 1, 'Down stays in the column');
    DB.selected.add(0);
    const older = DB.filterAndReload('name', 'A');
    const newer = DB.filterAndReload('name', 'Al');
    check(!DB.selected.size && controls['db-selection-bar'].hidden, 'filter clears row selection');
    check(!DB.activeCell && !DB.rowPks.length, 'old row keys are unavailable during the request');
    const stale = pending.shift();
    pending.shift().resolve({rows: [{id: 17}], total: 150});
    await newer;
    stale.resolve({rows: [{id: 11}], total: 150});
    await older;
    check(DB.rowPks[0] === '17', 'latest filter owns row keys');
    check(controls['db-next-page'].disabled, 'short filtered page has no next page');
    DB.sortColumn = 'city';
    const sorted = DB.loadTableData('customers');
    const sort = pending.shift();
    check(sort.url.includes('sort=city') && sort.url.includes('filter_val=Al'), 'sort keeps filter');
    sort.resolve({rows: [], total: 150});
    await sorted;
    check(controls['db-grid-container'].innerHTML.includes('No results found'), 'empty filter is not an empty table');
    const filtered = DB.filterAndReload('id', '17');
    const late = pending.shift();
    check(late.url.includes('filter_op=eq'), 'numeric filters use equality');
    DB.sortColumn = null;
    const next = DB.loadTableData('regions');
    const regions = pending.shift();
    check(!regions.url.includes('filter_'), 'table switch clears filter');
    regions.resolve({rows: [{id: 42}], total: 1});
    await next;
    late.resolve({rows: [{id: 17}], total: 150});
    await filtered;
    check(DB.currentTable === 'regions' && DB.rowPks[0] === '42', 'old table cannot replace new rows');
}
run().then(() => { globalThis.result = "ok"; }, error => { globalThis.result = String(error); });
"#;

#[test]
fn filter_and_keyboard_navigation_stay_on_the_current_grid() -> Result<(), String> {
    let runtime = Runtime::new().map_err(|error| error.to_string())?;
    let context = Context::full(&runtime).map_err(|error| error.to_string())?;
    for source in ["var window = globalThis;", STATE, RENDER, ACTIONS, SCENARIO] {
        context
            .with(|ctx| ctx.eval::<(), _>(source))
            .map_err(|error| format!("load grid scenario: {error}"))?;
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
