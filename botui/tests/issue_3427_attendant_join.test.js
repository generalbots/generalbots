"use strict";

/*
 * #3427 — a fresh signed-in user must be able to join the attendant console.
 *
 * This drives the real join module: joining registers the identity, stores it,
 * opens the notification socket and refreshes the queue. It also pins the error
 * path: a rejected roster fetch is reported instead of silently looking like an
 * empty workspace.
 */

const fs = require("fs");
const path = require("path");
const vm = require("vm");

const ROOT = path.join(__dirname, "..", "..");
let failed = 0;

function check(condition, label) {
    if (condition) {
        console.log("PASS " + label);
    } else {
        failed++;
        console.error("FAIL " + label);
    }
}

function source(file) {
    return fs.readFileSync(path.join(ROOT, file), "utf8");
}

function makeSandbox() {
    const joinStateNode = {
        textContent: "",
        tone: "",
        setAttribute: function (name, value) {
            if (name === "data-tone") this.tone = value;
        },
    };
    const state = {
        joinStateNode: joinStateNode,
        toasts: [],
        wsConnections: 0,
        stored: null,
        api: null,
    };
    const sandbox = {
        console: console,
        document: {
            getElementById: function (id) {
                return id === "attendantJoinState" ? joinStateNode : null;
            },
        },
        setTimeout: function () { return 0; },
        clearTimeout: function () {},
        setInterval: function () { return 0; },
        clearInterval: function () {},
        navigator: { onLine: true },
        location: { protocol: "https:", host: "suite.example" },
        attendantJoined: false,
        attendantIdentity: null,
        currentAttendantId: null,
        currentAttendantName: "",
        currentAttendantStatus: "offline",
        attendants: [],
        attendantApi: function () { return Promise.resolve([]); },
        attendantApiError: function (error) {
            return "error " + ((error && error.status) || "");
        },
        setJoinState: function (message, tone) {
            state.joinedStates.push({ message: message, tone: tone });
        },
        showToast: function (message, tone) {
            state.toasts.push({ message: message, tone: tone });
        },
        renderJoinPanel: function () {},
        updateAttendantHeader: function () {},
        loadQueue: function () { return Promise.resolve(); },
        connectWebSocket: function () { state.wsConnections++; },
        startPolling: function () {},
        attendantStoredAgent: function () { return state.stored; },
        attendantRememberAgent: function (id, name) { state.stored = { id: id, name: name }; },
        at: function (key, fallback) { return fallback || key; },
    };
    sandbox.window = sandbox;
    vm.createContext(sandbox);
    vm.runInContext(
        source("botui/ui/suite/attendant/attendant-events/00_join.js"),
        sandbox,
        { filename: "00_join.js" },
    );
    return { sandbox: sandbox, state: state };
}

(async function () {
    const joined = makeSandbox();
    joined.sandbox.attendantIdentity = { authenticated: true, userId: "user-1" };
    joined.sandbox.attendantApi = function (url, options) {
        if (url === "/api/attendance/join") {
            check(options && options.method === "POST", "join registers through the attendance API");
            return Promise.resolve({ agent_id: "agent-1", name: "Ana", status: "online" });
        }
        return Promise.resolve([]);
    };
    // Stub the refreshers so the test observes the join itself, not the roster.
    joined.sandbox.loadAgents = function () { return Promise.resolve(); };
    joined.sandbox.loadQueue = function () { return Promise.resolve(); };
    await joined.sandbox.joinAsAttendant();
    check(joined.sandbox.attendantJoined === true, "a fresh user becomes a joined attendant");
    check(joined.sandbox.currentAttendantId === "agent-1", "the server agent id becomes current");
    check(joined.sandbox.currentAttendantStatus === "online", "joining sets the status online");
    check(joined.state.stored && joined.state.stored.id === "agent-1",
        "the joined identity is remembered for the session");
    check(joined.state.wsConnections === 1, "the notification socket opens after joining");

    const rejected = makeSandbox();
    rejected.sandbox.attendantApi = function () {
        const error = new Error("forbidden");
        error.status = 403;
        return Promise.reject(error);
    };
    await rejected.sandbox.loadAgents();
    check(/error 403/.test(rejected.state.joinStateNode.textContent) &&
        rejected.state.joinStateNode.tone === "error",
        "a rejected roster fetch explains the 403 in the join panel");
    check(rejected.state.toasts.length === 1 && rejected.state.toasts[0].tone === "error",
        "a rejected roster fetch is not swallowed as an empty workspace");
    check(rejected.sandbox.attendants.length === 0, "the roster is cleared after a failed fetch");

    const moduleText = source("botui/ui/suite/attendant/attendant-events/00_join.js") +
        source("botui/ui/suite/attendant/attendant-events/01_init_queue.js") +
        source("botui/ui/suite/attendant/attendant-state.js") +
        source("botui/ui/suite/attendant/attendant-websocket.js");
    check(moduleText.includes("/api/attendance/join") &&
        moduleText.includes("/api/attendance/claim-next") &&
        moduleText.includes("/api/attendance/assign"),
        "the console uses the canonical attendance endpoints");
    check(source("botui/ui/suite/attendant/index.html").includes("attendantJoinBtn"),
        "the console renders a Join as attendant action");
    check(source("botui/ui/suite/attendant/attendant-websocket.js").includes("attemptReconnect") &&
        source("botui/ui/suite/attendant/attendant-websocket.js").includes("setConnectionState"),
        "the socket reconnects and reports connection state");

    if (failed) {
        console.error(`issue_3427_attendant_join: ${failed} failed`);
        process.exit(1);
    }
    console.log("issue_3427_attendant_join: all checks passed");
})().catch(function (error) {
    console.error(error);
    process.exit(1);
});
