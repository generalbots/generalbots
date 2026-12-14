// Offline Chromium contract using real editor modules and simulated HTTP.
const { chromium } = require("playwright");
const assert = require("node:assert/strict");
const path = require("node:path");
const suite = path.join(__dirname, "../ui/suite");

(async () => {
  const browser = await chromium.launch({ executablePath: process.env.CHROMIUM_PATH || undefined });
  try {
    const page = await browser.newPage({viewport: {width: 390, height: 844}});
    const errors = [];
    page.on("pageerror", error => errors.push(error.message));
    const load = file => page.addScriptTag({path: path.join(suite, file)});
    await page.setContent('<div id="window-docs"><div data-gb-app="docs"><article data-doc-id="a" contenteditable></article></div></div>');
    await page.evaluate(() => {
      window.__GBWindowManager = {WindowManager: class {}, defineMethods: Object.assign};
      window.SAVE_DEBOUNCE_MS = 5000;
      window.docsT = (_, fallback) => fallback;
      window.saved = {};
      window.requests = [];
      window.fetch = async (url, options) => {
        const value = JSON.parse(options.body);
        requests.push(value);
        await new Promise(resolve => setTimeout(resolve, value.id === "a" ? 30 : 1));
        saved[value.id] = value;
        return Response.json({success: true, id: value.id});
      };
    });
    await load("js/window-manager/04_window_state.js");
    await load("docs/docs-sanitize.js");
    await load("docs/docs-view-html.js");
    await load("docs/modules/02_save.js");
    const result = await page.evaluate(async () => {
      const wm = new __GBWindowManager.WindowManager();
      wm.openWindows = [{id: "docs"}];
      const article = document.querySelector("article");
      bindDocsClose(article);
      scheduleSave("a", "earlier");
      flushDocSave("a");
      await Promise.resolve();
      article.innerHTML = '<p><strong>Bold</strong> <em>italic</em></p><table><tbody><tr><td style="color: red;">Cell</td></tr></tbody></table>';
      scheduleSave("a", article.innerHTML, "Report");
      scheduleSave("b", "<u>second</u>");
      const closing = wm.close("docs");
      const stillMounted = article.isConnected;
      await Promise.all([closing, wm.close("docs"), flushDocSave("b")]);
      const reopened = document.createElement("article");
      reopened.innerHTML = docsSanitizeHtml(saved.a.content);
      return [stillMounted, article.isConnected, requests.length, saved.a.title,
        reopened.querySelector("strong").textContent, reopened.querySelector("em").textContent,
        reopened.querySelector("td").style.color, saved.b.content];
    });
    assert.deepEqual(result, [true,false,3,"Report","Bold","italic","red","<u>second</u>"]);
    await page.setContent('<div data-gb-app="sheets"><input id="sheetName" value="Budget"></div>');
    await page.evaluate(() => {
      window.SheetDefaults = {parseCellRef: () => ({row: 0,col: 0}), currentSheetId: () => "budget"};
      window.__SHEET_INITIAL_ID = "budget";
      window.sheetNotify = () => {};
      window.calls = [];
      window.fetch = async (url, options) => {
        if (url.endsWith("/format")) await new Promise(resolve => setTimeout(resolve, 30));
        calls.push([url, JSON.parse(options.body)]);
        return Response.json({success: true, id: "budget"});
      };
    });
    await load("sheet/sheet-inline/01_sidebar_a.js");
    await load("sheet/sheet-inline/01_sidebar_b.js");
    await load("sheet/js/constants/05_sheet_api.js");
    const order = await page.evaluate(async () => {
      SheetDefaults.SheetAPI.format({sheet_id:"budget",style:{font_weight:"bold"}});
      await document.querySelector('[data-gb-app="sheets"]').gbBeforeClose();
      return calls.map(([url]) => url);
    });
    assert.deepEqual(order, ["/api/sheet/format","/api/sheet/save"]);
    assert.deepEqual(errors, []);
    console.log("PASS Docs multi-document save, close and formatted reopen; Sheet format before close");
  } finally {
    await browser.close();
  }
})().catch(err => { console.error(err); process.exitCode = 1; });
