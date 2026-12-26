"use strict";

// Deterministic offline exercise of the shipped Notes store, renderer and color
// module. Every note, storage operation and HTTP response is a fixture; never
// connect to a server. Run: node botui/ui/suite/tests/issue_4758_notes_color_offline.js
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");

const sourceRoot = path.join(__dirname, "../notes");
const palette = ["#fef3c7", "#fde68a", "#d9f99d", "#a7f3d0", "#bfdbfe", "#fbcfe8"];
const key = "gb-sticky-notes";
const repoRoot = path.resolve(__dirname, "../../../..");

function fixture(storage = new Map()) {
  const calls = [], remote = [
    { id: "owner", ts: 100, text: "owner text", color: palette[0], role: "owner", mine: true },
    { id: "editor", ts: 99, text: "editor text", color: palette[1], role: "editor", mine: false },
    { id: "viewer", ts: 98, text: "viewer text", color: palette[2], role: "viewer", mine: false },
    { id: "unsynced", ts: 97, text: "pending text", color: palette[3], role: "owner", mine: true, pending: true },
    { id: "legacy", ts: 96, text: "legacy color", color: "#112233", role: "owner", mine: true }
  ];
  let failStorage = false, response = "ok", gate = null, controls = [], localErrors = 0;
  const count = { textContent: "" }, status = { textContent: "" };
  // Minimal DOM-adapter for the actual renderer: only the new select's change
  // event, current value, disabled state and card background are used here.
  const board = {
    style: {}, _html: "",
    set innerHTML(html) {
      this._html = html;
      controls = Array.from(html.matchAll(/<select\b[^>]*data-color-key="([^"]+)"[^>]*>(.*?)<\/select>/gs)).map(m => {
        const attrs = m[0].slice(0, m[0].indexOf(">")), handlers = {};
        const options = Array.from(m[2].matchAll(/<option\b([^>]*)>(.*?)<\/option>/gs)).map(o => ({
          value: (o[1].match(/value="([^"]*)"/) || [,""])[1],
          selected: /\bselected\b/.test(o[1]), disabled: /\bdisabled\b/.test(o[1])
        }));
        const card = { style: {} };
        return {
          dataset: { colorKey: m[1] }, value: options.find(o => o.selected)?.value || "",
          disabled: /\bdisabled\b/.test(attrs), options, card,
          closest: () => card,
          addEventListener(kind, handler) { handlers[kind] = handler; },
          async change(value) { this.value = value; if (handlers.change) await handlers.change(); }
        };
      });
    },
    get innerHTML() { return this._html; },
    querySelectorAll(selector) { return selector === "[data-color-key]" ? controls : []; },
    querySelector() { return null; }
  };
  const document = { readyState: "loading", querySelector() { return null; }, addEventListener() {},
    getElementById(id) { return id === "notesBoard" ? board : id === "notesCount" ? count : id === "notesColorStatus" ? status : null; }
  };
  const window = {};
  const context = vm.createContext({ window, document, console:{error(){localErrors++;}}, setTimeout, clearTimeout, Date, Map, Set,
    gbFormatDateTime: d => d.toISOString(),
    gbStoreGet: (name, fallback) => storage.has(name) ? JSON.parse(storage.get(name)) : fallback,
    localStorage: { setItem(name, value) { if (failStorage) throw Error("fixture storage unavailable"); storage.set(name, value); } },
    async fetch(uri, options = {}) {
      const method = options.method || "GET", body = options.body ? JSON.parse(options.body) : null;
      calls.push({ uri, method, body });
      if (uri === "/api/notes" && method === "GET") return {ok:true, json:async()=>({notes:remote.map(n=>({...n}))})};
      // Exact existing endpoint and typed color-only body. No live HTTP.
      assert.equal(method, "PATCH");
      assert.match(uri, /^\/api\/notes\/(?:owner|editor|legacy)$/);
      assert.deepEqual(Object.keys(body), ["color"]);
      assert.ok(palette.includes(body.color));
      if (gate) await gate.promise;
      if (response === "denied") return {ok:false, status:403};
      if (response === "disconnected") throw Error("fixture connection lost");
      if (response === "unconfirmed") return {ok:true, json:async()=>({ok:false})};
      remote.find(n => n.id === uri.split("/").pop()).color = body.color;
      return {ok:true, json:async()=>({ok:true})};
    }
  });
  vm.runInContext(fs.readFileSync(path.join(sourceRoot,"notes.js"),"utf8"),context,{filename:"notes.js"});
  const colorModule=path.join(sourceRoot,"modules/21_color.js");
  if(fs.existsSync(colorModule)) vm.runInContext(fs.readFileSync(colorModule,"utf8"),context,{filename:"21_color.js"});
  vm.runInContext(fs.readFileSync(path.join(sourceRoot,"modules/11_render.js"),"utf8"),context,{filename:"11_render.js"});
  return { notes:window.GBNotes, board, status, calls, remote, get controls(){return controls;},
    find(id) { return controls.find(c=>c.dataset.colorKey===String(id)); },
    get localErrors(){return localErrors;}, failStorage(value) { failStorage=value; }, response(value) {response=value;},
    defer() { let release; const promise=new Promise(resolve=>{release=resolve;}); gate={promise}; return ()=>{gate=null;release();}; }
  };
}

(async function run() {
  const storage=new Map(), f=fixture(storage);
  const localId=f.notes.add("keep every word, including blue",palette[0]);
  assert.ok(f.find(localId),"editable note must provide a color selector");
  assert.deepEqual(f.find(localId).options.map(o=>o.value),palette);
  await f.find(localId).change(palette[4]);
  assert.equal(f.notes.list()[0].color,palette[4]);
  assert.equal(f.notes.list()[0].text,"keep every word, including blue");
  assert.equal(f.find(localId).card.style.backgroundColor,palette[4]);
  assert.equal(f.calls.length,0,"offline recolor must not contact the server");
  f.failStorage(true);
  await f.find(localId).change(palette[5]);
  assert.equal(f.notes.list()[0].color,palette[4]);
  assert.equal(f.find(localId).value,palette[4],"failed write resets selected value");
  assert.match(f.status.textContent,/confirm|save/i);
  assert.equal(f.localErrors,1,"simulated storage error reported once");
  f.failStorage(false);
  assert.equal(await f.notes.setColor(localId,"#123456"),false,"arbitrary colors refused");
  assert.equal(await f.notes.setColor("missing",palette[0]),false);
  const reopened=fixture(storage);
  reopened.notes.render();
  assert.equal(reopened.notes.list()[0].color,palette[4],"local color survives reload");

  await f.notes.sync();
  assert.ok(f.find("owner") && f.find("editor"));
  assert.equal(f.find("viewer"),undefined,"viewer must not receive a color control");
  assert.equal(f.find("unsynced").disabled,true,"pending server note must wait for sync");
  assert.equal(f.find("legacy").value,"","legacy custom color shows a neutral placeholder");
  assert.equal(f.find("legacy").options[0].disabled,true);
  assert.deepEqual(f.find("legacy").options.slice(1).map(o=>o.value),palette);
  assert.equal(await f.notes.setColor("viewer",palette[5]),false);
  assert.equal(await f.notes.setColor("unsynced",palette[5]),false);
  assert.equal(f.calls.length,1);
  assert.equal(await f.notes.setColor("owner",palette[0]),true,"no-op color succeeds without PATCH");
  assert.equal(f.calls.length,1);
  const release=f.defer();
  const changing=f.find("owner").change(palette[5]);
  assert.equal(f.find("owner").disabled,true);
  assert.equal(f.notes.list().find(n=>n.id==="owner").color,palette[0],"wait for server acknowledgement");
  assert.equal(await f.notes.setColor("owner",palette[3]),false,"duplicate in-flight write refused");
  f.notes.render(); // rerender during request must keep ownership and pending state
  assert.equal(f.find("owner").disabled,true);
  release();
  await changing;
  assert.equal(f.notes.list().find(n=>n.id==="owner").color,palette[5]);
  assert.equal(f.notes.list().find(n=>n.id==="owner").text,"owner text");
  assert.equal(f.find("owner").disabled,false);
  assert.equal(f.find("owner").card.style.backgroundColor,palette[5]);
  assert.equal(f.calls.length,2);
  f.response("denied");
  await f.find("editor").change(palette[4]);
  assert.equal(f.notes.list().find(n=>n.id==="editor").color,palette[1]);
  assert.equal(f.find("editor").value,palette[1]);
  f.response("disconnected");
  await f.find("editor").change(palette[4]);
  assert.equal(f.notes.list().find(n=>n.id==="editor").color,palette[1]);
  f.response("unconfirmed");
  await f.find("editor").change(palette[4]);
  assert.equal(f.notes.list().find(n=>n.id==="editor").color,palette[1]);
  f.response("ok");
  await f.find("editor").change(palette[4]);
  await f.notes.sync();
  assert.equal(f.notes.list().find(n=>n.id==="editor").color,palette[4]);
  assert.equal(f.notes.list().find(n=>n.id==="editor").text,"editor text");
  assert.equal(JSON.parse(storage.get(key))[0].color,palette[4],"server mode never writes browser fallback");
  // The selected note can disappear while an update is pending. A delayed
  // denial must not repaint a removed card or recreate the note.
  f.response("denied");
  const finish=f.defer(), removed=f.find("legacy").change(palette[1]);
  f.remote.splice(f.remote.findIndex(n=>n.id==="legacy"),1);
  await f.notes.sync();
  assert.equal(f.find("legacy"),undefined);
  finish(); await removed;
  assert.equal(f.find("legacy"),undefined);
  assert.equal(f.notes.list().find(n=>n.id==="legacy"),undefined);

  const localeKeys=["yellow","amber","green","cyan","blue","pink","current","label","saving","saved","save-failed"];
  for(const locale of ["en","it","ru","pt-BR","es","fr","de","ja","ko","zh-CN"]) {
    const catalog=fs.readFileSync(path.join(repoRoot,"botlib/locales",locale,"notes-color.ftl"),"utf8");
    for(const name of localeKeys) assert.match(catalog,new RegExp("^notes-color-"+name+" = .+$","m"),locale+"/"+name);
    assert.match(catalog,/^notes-color-label = .*\{title\}/m);
  }
  const entry=fs.readFileSync(path.join(sourceRoot,"notes.html"),"utf8");
  assert.ok(entry.indexOf("modules/21_color.js")<entry.indexOf("modules/11_render.js"));
  assert.match(entry,/id="notesColorStatus" role="status" aria-live="polite"/);
  console.log("PASS Notes palette control: local and server-mode, allowlist, viewer/pending refusal, failure reset, in-flight guard, rerender, text preservation, and reload.");
})().catch(err=>{console.error(err);process.exitCode=1});
