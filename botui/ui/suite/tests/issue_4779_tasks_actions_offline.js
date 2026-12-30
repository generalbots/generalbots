"use strict";
const assert = require("node:assert/strict");
const vm = require("node:vm");
const fs = require("node:fs");
const source = fs.readFileSync("botui/ui/suite/tasks/tasks-autotask-api.js", "utf8");
const tick = () => new Promise(setImmediate);
const stats = { isConnected: true }, result = {};
let buttons = [];
const list = {
  isConnected: true,
  querySelectorAll(selector) {
    if (selector !== "[data-auto-action]") return [];
    buttons = Array.from(this.innerHTML.matchAll(/data-auto-action="(.*?)" data-auto-bot="(.*?)" data-auto-id="(.*?)"/g),
      ([,autoAction,autoBot,autoId]) => ({
        dataset: {autoAction,autoBot,autoId},
        parentElement: { querySelectorAll: () => buttons },
        addEventListener(event, fn) { this.click = fn; }
      }));
    return buttons;
  }
};
const window = { setTimeout, clearTimeout, __INITIAL_BOT_ID__: "bot" };
const document = {
  readyState: "complete", addEventListener() {},
  getElementById(id) { return {"autotask-stats":stats,"autotask-items-list":list,"autotask-action-result":result}[id]; }
};
let status = "waiting_approval", manage = true, eligible = true, denied = false, posts = 0, unavailable = false;
async function fetch(url, options) {
  assert.ok(url.endsWith("?bot_id=bot"));
  if (options.method === "POST") {
    posts++;
    if (denied) return {ok:false,status:403};
    const action = status === "ready" ? "cancel" : "approve";
    assert.equal(url, "/api/autotask/tasks/run/" + action + "?bot_id=bot");
    status = action === "approve" ? "ready" : "cancelled";
    return {ok:true,json:async () => ({success:true})};
  }
  if (url.includes("/stats")) return {ok:!unavailable,json:async () => ({
    total:124, pending:1, running:2, pending_approval:Number(status==="waiting_approval"),
    failed:0, completed:50, cancelled:Number(status==="cancelled")
  })};
  return {ok:true,json:async () => [{id:"run",bot_id:"bot",status,can_manage:manage,can_approve:eligible}]};
}
(async () => {
  vm.runInNewContext(source,{window,document,fetch});
  await tick();
  assert.match(stats.innerHTML,/Total 124.*Awaiting approval 1/);
  assert.equal(buttons.length,2);
  denied = true;
  await buttons[0].click();
  assert.match(result.innerHTML,/Access denied/);
  assert.equal(buttons[0].disabled,false);
  denied = false;
  await Promise.all([buttons[0].click(),buttons[1].click()]);
  await tick();
  assert.equal(posts,2);
  assert.equal(buttons.length,1);
  assert.match(stats.innerHTML,/Awaiting approval 0/);
  await buttons[0].click();
  await tick();
  assert.match(stats.innerHTML,/Cancelled 1/);
  assert.equal(buttons.length,0);
  status = "waiting_approval";
  eligible = false;
  await window.gbTasksLoadAutoTaskItems();
  assert.deepEqual(buttons.map(button => button.dataset.autoAction), ["cancel"]);
  manage = false;
  unavailable = true;
  await window.gbTasksLoadAutoTaskItems();
  await tick();
  assert.match(stats.innerHTML,/Statistics unavailable/);
  assert.equal(buttons.length,0);
  console.log("Tasks #4779 scoped controls and stats passed");
})().catch(error => { console.error(error); process.exitCode = 1; });
