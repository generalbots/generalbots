"use strict";
const assert = require("node:assert/strict");
const vm = require("node:vm");
const src = require("node:fs").readFileSync(require("node:path").join(__dirname, "../js/security-bootstrap/02_interceptors.js"), "utf8");
async function check(options = {}) {
  const calls = [];
  let nonce = "old";
  const auth = { user_id: "alice", organization_id: "sample" };
  const gb = {
    getCsrfToken: () => nonce,
    isPublicEndpoint: () => false,
    isSameOrigin: u => new URL(u).origin === "https://example.test",
    buildAuthHeaders: h => h.set("X-CSRF-Token", nonce)
  };
  const window = {
    setTimeout: callback => { nonce = "fresh"; callback(); },
    location: new URL("https://example.test/"),
    GBSession: {auth, isAuthenticated: () => true},
    GBSecurity: gb,
    async fetch(url, init) {
      calls.push(url);
      if (url === "/api/auth/me") {
        if (options.changed) window.GBSession.auth = null;
        nonce = options.delayed ? "" : "fresh";
        return Response.json({id: options.owner || "alice", organization_id: "sample"});
      }
      if (calls.length > 1) {
        assert.equal(init.headers.get("X-CSRF-Token"), "fresh");
        assert.equal(init.body, "{}");
      }
      return Response.json({error: options.error || "csrf_validation_failed", message: "CSRF token invalid"}, {status: 403});
    }
  };
  const document = {__gb_mod_security_bootstrap: {s: {}, GBSecurity: gb}};
  vm.runInNewContext(src, {window, document, Headers, Request, URL, gbLog: {debug() {}}});
  gb.initFetchInterceptor();
  const result = await window.fetch(options.path || "/api/tasks", {method: "POST", body: "{}"});
  assert.equal(result.status, 403);
  return calls.length;
}
(async () => {
  assert.equal(await check(), 3);
  assert.equal(await check({path:"/api/hr/recruitment"}), 3);
  assert.equal(await check({path:"/api/hr/recruitment", error:"access_denied"}), 1);
  assert.equal(await check({path:"/api/hr/recruitment", owner:"bob"}), 2);
  assert.equal(await check({path:"/api/hr/recruitment/id/publish"}), 1);
  assert.equal(await check({path:"/api/goals/growth-plan/draft"}), 3);
  assert.equal(await check({path:"/api/automations/schedules/sched-1/run"}), 3);
  assert.equal(await check({path:"/api/automations/runs/run-1/retry"}), 3);
  assert.equal(await check({path:"/api/automations/schedules/sched-1", error:"access_denied"}), 1);
  assert.equal(await check({path:"/api/automations/schedules/sched-1/run", changed:true}), 2);
  assert.equal(await check({path:"/api/conversation-autotasks/job-1/cancel"}), 3);
  assert.equal(await check({path:"/api/goals/growth-plan/id/approve", error:"access_denied"}), 1);
  assert.equal(await check({path:"/api/goals/growth-plan/id/publish", changed:true}), 2);
  assert.equal(await check({path:"/api/files/download-inline", delayed:true}), 3);
  assert.equal(await check({path:"/api/files/share", error:"access_denied"}), 1);
  assert.equal(await check({path:"/api/files/share/email"}), 1);
  assert.equal(await check({delayed:true}), 3);
  assert.equal(await check({owner:"bob"}), 2);
  assert.equal(await check({changed:true}), 2);
  assert.equal(await check({error:"access_denied"}), 1);
  assert.equal(await check({path:"/api/mail/send"}), 1);
  assert.equal(await check({path:"https://other.test/api/tasks"}), 1);
  console.log("Task CSRF refresh and bounded retry passed");
})();
