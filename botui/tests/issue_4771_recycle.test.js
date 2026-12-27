"use strict";

const test = require("node:test");
const assert = require("node:assert/strict");
const vm = require("node:vm");
const fs = require("node:fs");
const path = require("node:path");
const { createDocument } = require("./lib/mini_dom");

const read = file => fs.readFileSync(path.join(__dirname, "../ui/suite/recycle", file), "utf8");
const settle = () => new Promise(resolve => setImmediate(resolve));

async function fixture() {
  const document = createDocument();
  document.body.innerHTML = read("recycle.html").split("<body>")[1].split("</body>")[0];
  const state = {
    items: ["01", "02"].map(id => ({id, original_path: "users/sample/2026-" + id + ".txt"})),
    occupied: new Set(["02"]), writes: [], dialogs: [], messages: [], errors: {}
  };
  const window = {
    addEventListener() {},
    setInterval(fn) { state.tick = fn; return 1; },
    clearInterval() { state.tick = null; },
    GBModal: { confirm(msg, title, yes, no) { state.dialogs.push({msg, yes, no}); } },
    GBToasts: { show(title, msg) { state.messages.push(msg); } }
  };
  async function fetch(url, options) {
    const route = url.split("?")[0].split("/").pop();
    const req = JSON.parse(options.body || "{}");
    const status = state.errors[route] || 200;
    function reply(data) {
      return { status, ok: status === 200, json: async () => data };
    }
    if (status !== 200) return reply({error:"private backend detail"});
    if (route === "trash") return reply([...state.items]);
    if (route === "preview") {
      return reply(state.items.filter(item => req.ids.includes(item.id)).map(item => ({
        ...item, name: item.original_path.split("/").pop(),
        destination:item.original_path, conflict:state.occupied.has(item.id)
      })));
    }
    state.writes.push([route, req]);
    if (state.invalid) return reply({});
    const id = req.id || req.ids[0];
    state.items = state.items.filter(item => item.id !== id);
    if (route === "restore") { state.occupied.add(id); return reply({success:true}); }
    return reply({success:true, emptied:1, failed:0});
  }
  const context = vm.createContext({window, document, fetch});
  for (const file of ["modules/01_helpers.js", "recycle.js"]) vm.runInContext(read(file), context);
  await settle();
  return Object.assign(state, {
    el: selector => document.querySelector(selector),
    reload: async () => { await window.GBRecycle.load(); await settle(); }
  });
}

test("preview conflict, restore and reload, cancel countdown, then empty only the remaining item", async () => {
  const s = await fixture();
  assert.match(s.el("#recycleList").textContent,/2026-01.txt/);
  assert.match(s.el(".recycle-conflict").textContent,/Replaces existing/);
  s.el('.recycle-restore[data-id="02"]').click();
  await settle();
  const conflict = s.dialogs.pop();
  assert.match(conflict.msg,/will replace.*2026-02.txt/);
  conflict.no();
  assert.deepEqual(s.writes, []);
  s.el('.recycle-restore[data-id="01"]').click();
  await settle();
  s.dialogs.pop().yes();
  await settle();
  await s.reload();
  assert.deepEqual(s.writes, [["restore",{id:"01"}]]);
  assert.equal(s.occupied.has("01"), true);
  assert.doesNotMatch(s.el("#recycleList").textContent,/2026-01/);
  s.el("#recycleEmpty").click();
  s.dialogs.pop().yes();
  await settle();
  s.tick();
  s.el(".recycle-status-action").click();
  assert.equal(s.tick, null);
  assert.equal(s.writes.length, 1);
  s.el("#recycleEmpty").click();
  s.dialogs.pop().yes();
  await settle();
  for (let i = 0; i < 5; i++) s.tick();
  await settle();
  await s.reload();
  assert.deepEqual(s.writes[1], ["empty",{ids:["02"]}]);
  assert.match(s.el("#recycleList").textContent,/Trash is empty/);
  assert.equal(s.el("#recycleEmpty").disabled,true);
});

test("restore rechecks occupancy and refuses an unavailable preview", async () => {
  const s = await fixture();
  s.occupied.add("01");
  s.el(".recycle-restore").click();
  await settle();
  assert.match(s.dialogs.pop().msg,/will replace/);
  s.errors.preview = 503;
  s.el(".recycle-restore").click();
  await settle();
  assert.equal(s.dialogs.length,0);
  assert.match(s.el("#recycleStatus").textContent,/Could not check/);
  assert.deepEqual(s.writes, []);
});

test("failed list and denied access cannot look empty or expose backend details", async () => {
  const s = await fixture();
  for (const status of [503, 403, 401]) {
    s.errors.trash = status;
    await s.reload();
    const text = s.el("#recycleList").textContent;
    assert.match(text, status === 503 ? /Could not load/ : /permission/);
    assert.doesNotMatch(text,/private backend detail|Trash is empty/);
    assert.equal(s.el("#recycleEmpty").disabled,true);
  }
});

test("unacknowledged mutations never display success", async () => {
  const s = await fixture();
  s.invalid = true;
  s.el(".recycle-restore").click();
  await settle();
  s.dialogs.pop().yes();
  await settle();
  assert.match(s.el("#recycleStatus").textContent,/Restore failed/);
  s.el("#recycleEmpty").click();
  s.dialogs.pop().yes();
  await settle();
  for (let i = 0; i < 5; i++) s.tick();
  await settle();
  assert.match(s.el("#recycleStatus").textContent,/could not be deleted/);
  assert.equal(s.items.length,2);
  assert.doesNotMatch(s.messages.join(" "), /File restored|permanently deleted/);
});

test("denied empty stops before the next item and clears sensitive rows", async () => {
  const s = await fixture();
  s.errors.empty = 403;
  s.el("#recycleEmpty").click();
  s.dialogs.pop().yes();
  await settle();
  for (let i = 0; i < 5; i++) s.tick();
  await settle();
  assert.equal(s.el("#recycleEmpty").disabled,true);
  assert.match(s.el("#recycleStatus").textContent,/permission/);
  assert.doesNotMatch(s.el("#recycleList").textContent,/2026-|private backend detail/);
  assert.equal(s.items.length,2);
});
