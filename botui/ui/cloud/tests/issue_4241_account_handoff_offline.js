const assert = require("node:assert/strict");
const { preservePublicQuery } = require("../../login/js/signup-review.js");

const context = "?provider=fixture&offer=plan-a&plan=free&ignored=discard";
const once = preservePublicQuery("/?locale=en#signin", context);
assert.equal(once, "/?locale=en&provider=fixture&offer=plan-a&plan=free#signin");
assert.equal(preservePublicQuery(once, context), once);
const changed = new URL(preservePublicQuery(once, "?provider=other&offer=plan-b"), "https://example.test");
assert.deepEqual(changed.searchParams.getAll("provider"), ["other"]);
assert.deepEqual(changed.searchParams.getAll("offer"), ["plan-b"]);
assert.equal(changed.hash, "#signin");
console.log("Account handoff survives rerender and seller replacement");

const fs = require("node:fs");
const vm = require("node:vm");
const auth = fs.readFileSync(require.resolve("../../login/js/cloud-auth.js"), "utf8");
const source = auth.slice(auth.indexOf("var PUBLIC_AUTH_KEYS"), auth.indexOf("function carryPublicQuery"));
const wiring = auth.slice(auth.indexOf("  var createAccount ="), auth.indexOf("  var presetPlan ="));
let href;
const document = {
  querySelector(selector) {
    assert.equal(selector, '.alt a[href="/signup"]');
    return { setAttribute(key, value) { assert.equal(key, "href"); href = value; } };
  },
};
vm.runInNewContext(source + wiring, {
  URLSearchParams, document, window: { location: { search: context + "&redirect=//example.test" } },
});
assert.equal(href, "/signup?provider=fixture&offer=plan-a&plan=free");
