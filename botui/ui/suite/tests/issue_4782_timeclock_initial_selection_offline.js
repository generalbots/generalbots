"use strict";

// #4782 — a populated sample tenant must render the first employee's
// dashboard, and changing employees must request that employee's timeline.
const assert = require("node:assert/strict");
const fs = require("node:fs");
const vm = require("node:vm");

const source = fs.readFileSync("botui/ui/suite/timeclock/timeclock.js", "utf8");
const start = source.indexOf("    function useManualSelect(");
const end = source.indexOf("\n    function dispatchPunchChanged", start);
assert.ok(start >= 0 && end > start, "employee/dashboard helpers remain isolated");

const select = {
    options: [{ value: "", textContent: "Choose" }],
    value: "",
    hidden: false,
    disabled: false,
    remove(index) { this.options.splice(index, 1); },
    appendChild(option) { this.options.push(option); },
    removeAttribute() {},
    setAttribute() {}
};
const manual = { hidden: true, disabled: true, focus() {}, setAttribute() {} };
const content = {
    attributes: {},
    hasDashboard: false,
    getAttribute(name) { return this.attributes[name] || null; },
    setAttribute(name, value) { this.attributes[name] = String(value); },
    querySelector(selector) { return selector === ".tc-dashboard" && this.hasDashboard ? {} : null; }
};
const calls = [];
const context = {
    document: {
        getElementById(id) {
            return id === "tc-punch-employee" ? select : id === "tc-punch-employee-manual" ? manual : id === "tc-content" ? content : null;
        },
        createElement() { return { value: "", textContent: "" }; },
        querySelector() { return { getAttribute() { return "dashboard"; } }; }
    },
    fetch: async () => ({ ok: true, json: async () => ({ items: [
        { id: "employee-1", name: "Sample Employee One" },
        { id: "employee-2", name: "Sample Employee Two" }
    ] }) }),
    t: (_key, fallback) => fallback,
    setStatus() {},
    currentTabTrigger() { return { getAttribute() { return "dashboard"; } }; },
    window: null,
    htmx: {
        ajax(method, url, options) {
            calls.push({ method, url, employee: options.values.employee_id });
            content.hasDashboard = true;
        }
    }
};
context.window = context;
vm.runInNewContext(source.slice(start, end) + "\nthis.fillEmployeeSelect = fillEmployeeSelect;\nthis.refreshPunchDashboard = refreshPunchDashboard;", context);

(async () => {
    assert.equal(await context.fillEmployeeSelect("tc-punch-employee", "tc-punch-employee-manual", "tc-punch-status", false), true);
    assert.equal(select.value, "employee-1", "the first valid employee is selected by default");

    context.refreshPunchDashboard();
    assert.deepEqual(calls, [{ method: "GET", url: "/suite/timeclock/fragments/dashboard", employee: "employee-1" }]);

    context.refreshPunchDashboard();
    assert.equal(calls.length, 1, "the same employee does not duplicate the request");

    select.value = "employee-2";
    context.refreshPunchDashboard();
    assert.equal(calls.length, 2, "changing employees reloads the selected dashboard");
    assert.equal(calls[1].employee, "employee-2");
    const requests = [];
    context.fetch = async (url) => {
        requests.push(url);
        if (url === "/api/hr/employees") return { ok: false, status: 403 };
        return { ok: true, json: async () => ({ employee_id: "verified-self", can_allocate: true }) };
    };
    assert.equal(await context.fillEmployeeSelect("tc-punch-employee", "tc-punch-employee-manual", "tc-punch-status", false), true);
    assert.deepEqual(requests, ["/api/hr/employees", "/api/timeclock/workday"]);
    assert.equal(select.options.length, 2);
    assert.equal(select.value, "verified-self");
    console.log("issue 4782 Timeclock initial selection/dashboard reload: PASS");
})().catch((error) => {
    console.error(error);
    process.exitCode = 1;
});
