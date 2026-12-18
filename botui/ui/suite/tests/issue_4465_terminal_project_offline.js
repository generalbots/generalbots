"use strict";

// Exercise the shipped session resolver without opening a socket to a VM.
const assert = require("node:assert/strict");
const fs = require("node:fs");
const vm = require("node:vm");
const source = fs.readFileSync(require.resolve("../js/terminal-session.js"), "utf8");

function row(project_id, container_name, status = "running", env = "dev") {
    return { project_id, container_name, status, env };
}

async function main() {
    const calls = [];
    const targets = [];
    const output = [];
    let rows = [];
    let delay;
    const window = { location: {}, __gbAppParams__: { project: "A", env: "dev" } };
    const app = { container: "cached-B", renderTabs() {}, updateToolbar() {} };
    const tab = { generation: 0, term: { options: {}, write: line => output.push(line) } };
    window.fetch = async (url, options) => {
        calls.push(url);
        if (url === "/api/terminal/kill") return Response.json({});
        if (url === "/api/terminal/create") {
            targets.push(JSON.parse(options.body).container);
            return Response.json({ id: "fixture" });
        }
        if (url === "/api/agent/vm/status") return Response.json({ has_vm: true, vm_name: "agent" });
        assert.match(url, /^\/api\/vibe\/projects\/[AB]\/vms$/);
        const snapshot = rows;
        if (delay) await delay;
        return Response.json({ vms: snapshot });
    };
    vm.runInNewContext(source, {
        window, fetch: window.fetch, WebSocket: class { close() {} }
    });
    const connect = () => window.GBTerminalSession.connect(app, tab);
    async function check(list, expected, label) {
        rows = list;
        const start = targets.length;
        output.length = 0;
        await connect();
        assert.deepEqual(targets.slice(start), expected ? [expected] : []);
        assert.match(output.join(""), label);
        if (!expected) assert.match(output.join(""), /Run/);
    }
    const a = row("A", "A-dev");
    const b = row("B", "B-dev");
    const failed = row("A", "broken", "failed");
    const global = row(null, "unscoped");
    await check([a], "A-dev", /A-dev/);
    await check([b, a], "A-dev", /A-dev/);
    await check([failed, row("A", "prod", "running", "prod")], null, /failed/);
    await check([failed], null, /failed/);
    await check([a], "A-dev", /A-dev/);
    await check([row("A", "replacement")], "replacement", /replacement/);
    await check([row("A", "off", "stopped")], null, /stopped/);
    await check([], null, /No development VM/);
    await check([global, a], "A-dev", /A-dev/);
    await check([global, row(undefined, "missing-id")], null, /No development VM/);
    assert.ok(!calls.includes("/api/agent/vm/status"));
    let release;
    rows = [a];
    delay = new Promise(resolve => { release = resolve; });
    const before = targets.length;
    const pending = connect();
    window.__gbAppParams__.project = "B";
    rows = [b];
    delay = null;
    release();
    await pending;
    await new Promise(resolve => setImmediate(resolve));
    assert.deepEqual(targets.slice(before), ["B-dev"]);
    window.__gbAppParams__ = {};
    await check([], "agent", /agent/);
    window.__gbAppParams__ = { project: "A" };
    rows = [a];
    delay = new Promise(resolve => { release = resolve; });
    const count = targets.length;
    const closing = connect();
    tab.disposed = true;
    release();
    await closing;
    assert.equal(targets.length, count);
    console.log("issue_4465: 13 project, reconnect and standalone scenarios passed");
}

main().catch(error => { console.error(error); process.exitCode = 1; });
