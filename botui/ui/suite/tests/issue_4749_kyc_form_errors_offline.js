"use strict";
const test = require("node:test");
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");
const read = file => fs.readFileSync(path.join(__dirname, "..", file), "utf8");

for (const [name, endpoint, failure] of [
  ["new-verification", "verifications", "create-failed"],
  ["add-document", "verifications/case-1/documents", "document-failed"],
  ["new-signature", "signatures", "signature-create-failed"],
  ["new-certificate", "certificates", "certificate-failed"]
]) {
  test(name + " distinguishes denied, expired and failed writes before retry", async () => {
    const id = "kyc-" + name + "-form";
    const markup = read("kyc/kyc.html").split('id="' + id + '"')[1].split("</form>")[0];
    assert.match(markup, /role="alert" data-kyc-form-error/);
    const alert = {};
    let submit, status, resets = 0, closed = 0, refreshed = 0;
    const form = {
      querySelector: selector => selector === "[data-kyc-form-error]" ? alert : null,
      addEventListener(type, handler) { if (type === "submit") submit = handler; },
      reset() { resets++; }
    };
    const fields = {
      [id]: form,
      "kyc-new-legal-name": { value: "Synthetic" },
      "kyc-add-doc-case": { value: "case-1" },
      "kyc-add-doc-number": { value: "TEST-1" },
      "kyc-sig-doc-name": { value: "Agreement" },
      "kyc-sig-signer-name": { value: "Synthetic" },
      "kyc-cert-subject": { value: "Synthetic" }
    };
    const window = {
      location: new URL("https://uat.example.test/suite/kyc/kyc.html"),
      document: { cookie: "csrf_token=uat%2Dtest", getElementById: key => fields[key], addEventListener() {} },
      gbT: key => key,
      GBToasts: { show() {} },
      _kyc: {
        hideModal() { closed++; },
        loadVerifications() { refreshed++; },
        loadSignatures() { refreshed++; },
        loadCertificates() { refreshed++; }
      }
    };
    const requests = [];
    const context = vm.createContext({
      window, URL, document: window.document,
      async fetch(url, options) {
        assert.equal(options.headers["X-CSRF-Token"], "uat-test");
        requests.push([url, options.method]);
        return { ok: status === 201, status, text: async () => '{"id":"created"}' };
      }
    });
    vm.runInContext(read("js/gb-app-kit.js"), context);
    vm.runInContext(read("kyc/kyc-mvp.js"), context);
    for (const [code, expected] of [
      [403, "error-permission-denied"],
      [401, "error-auth-session-expired"],
      [500, "kyc-mvp-" + failure],
      [201, ""]
    ]) {
      status = code;
      submit({ currentTarget: form, preventDefault() {} });
      await new Promise(resolve => setImmediate(resolve));
      assert.deepEqual(requests.splice(0), [["/api/kyc/" + endpoint, "POST"]]);
      assert.equal(alert.textContent, expected);
      assert.deepEqual([resets, closed, refreshed], code === 201 ? [1, 1, 1] : [0, 0, 0]);
    }
  });
}
