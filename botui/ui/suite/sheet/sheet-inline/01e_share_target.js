"use strict";

/*
 * #4130 — the Share dialog must name the workbook the window actually shows.
 *
 * The toolbar used to post the literal {id:"current", name:"Spreadsheet"}; with
 * several workbooks open, that shared the wrong (or a stale) file and could
 * answer 404 "content not found". `htmx:configRequest` still rewrites a
 * placeholder id as a last resort for an unsaved draft.
 */
function gbSheetShareValues() {
    var ctx = _sheetCtx();
    var loaded = (ctx.inst && ctx.inst.loadedSheet) || window.__LOADED_SHEET || null;
    var id = getLiveSheetId(ctx);
    var input = _q(ctx, "#sheetName") || document.getElementById("sheetName");
    var name = (loaded && loaded.name) || (input && input.value) || "";
    return {
        id: _sheetIsRealWorkbookId(id) ? String(id) : "current",
        name: String(name || "").trim() || _t("sheet-untitled", "Untitled Spreadsheet")
    };
}
window.gbSheetShareValues = gbSheetShareValues;
