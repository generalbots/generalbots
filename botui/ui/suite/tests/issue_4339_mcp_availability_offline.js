"use strict";
const test = require("node:test");
const assert = require("node:assert/strict");
const vm = require("node:vm");
const fs = require("node:fs");

function desktop() {
    const listeners = {};
    const elements = {
        vibeShellProjectSelect: { value: "project" },
        chatEngineerStatus: { querySelector() { return null; } },
        chatStatusMcp: {}
    };
    const button = { setAttribute() {} };
    const document = {
        readyState: "loading",
        getElementById: id => elements[id],
        querySelector: () => button,
        addEventListener(name, fn) { listeners[name] = fn; }
    };
    const ctx = { document, ChatState: { currentBotId: "bot" }, addEventListener() {} };
    ctx.window = ctx;
    vm.createContext(ctx);
    for (const file of ["js/vibe-mcp.js", "vibe/vibe-mcp-palette.js", "chat/chat-engineer-status.js"]) {
        vm.runInContext(fs.readFileSync(require.resolve("../" + file), "utf8"), ctx);
    }
    const server = { enabled: true, health: "connected", tools_active: true, tools_count: 2 };
    ctx.vibeMcpAvailability = { projectId: "project", botId: "bot", servers: [server] };
    function render() {
        listeners["gb:vibe-mcp-status"]();
        ctx.gbUpdateEngineerStatus();
        return elements.chatStatusMcp.textContent;
    }
    return { ctx, button, server, elements, render };
}

test("project and Chat share verified counts only for the same active bot", () => {
    const { ctx, button, elements, render } = desktop();
    assert.equal(render(), "MCP · 2 tools");
    assert.match(button.title, /2 tools$/);
    ctx.GBMultiChat = { activeId: "other", tabs: { other: { botId: "another" } } };
    assert.equal(render(), "MCP · Tools unavailable");
    assert.match(button.title, /2 tools$/);
    elements.vibeShellProjectSelect.value = "elsewhere";
    assert.equal(render(), "");
    assert.equal(elements.chatStatusMcp.hidden, true);
    assert.doesNotMatch(button.title, /tools/);
});

test("zero requires completed discovery and invalidation clears the count", () => {
    const { ctx, server, render } = desktop();
    server.tools_count = 0;
    assert.equal(render(), "MCP · 0 tools");
    ctx.vibeMcpAvailability.servers.push({ enabled: true, health: "unchecked" });
    assert.equal(render(), "MCP · Not checked");
    ctx.vibeMcpAvailability.servers.pop();
    server.tools_count = 2;
    for (const change of [{ stale: true }, { tools_active: false }, { enabled: false }]) {
        Object.assign(server, { stale: false, tools_active: true, enabled: true }, change);
        assert.equal(render(), "MCP · Tools unavailable");
    }
});
