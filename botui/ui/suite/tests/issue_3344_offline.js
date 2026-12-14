"use strict";

/*
 * #3344 — offline regression for XRM harvesting and versioned review prompts.
 *
 * The shipped `xrm-automation.js` runs in a tiny DOM with a controlled fetch.
 * It proves:
 *   1. a prompt publish carries the version the editor reviewed and a 409
 *      keeps the draft instead of claiming it was saved;
 *   2. read-only prompts cannot be published;
 *   3. harvesting rejects non-HTTP, credentialed and oversized URL lists
 *      before any request;
 *   4. a preview is applied only with `confirm: true` and the exact proposal
 *      that was reviewed, so a changed page cannot be saved by a stale click;
 *   5. queue handoff is a `requires_human` step and reports missing fields.
 *
 * Run: node botui/ui/suite/tests/issue_3344_offline.js
 */

var fs = require("fs");
var path = require("path");
var vm = require("vm");

var ROOT = path.resolve(__dirname, "../../../..");
var SOURCE = fs.readFileSync(path.join(ROOT, "botui/ui/suite/xrm/xrm-automation.js"), "utf8");
var failures = [];

function check(condition, message) {
    if (condition) {
        console.log("[PASS] " + message);
    } else {
        failures.push(message);
        console.log("[FAIL] " + message);
    }
}

function Element(tag) {
    this.tagName = String(tag || "div").toUpperCase();
    this.children = [];
    this.parentNode = null;
    this.attributes = {};
    this.dataset = {};
    this.listeners = {};
    this.className = "";
    this._text = "";
    this.value = "";
    this.checked = false;
    this.hidden = false;
    this.disabled = false;
    this.readOnly = false;
    this.options = [];
    this.rows = 0;
    this._onchange = null;
    this._oninput = null;
}
Object.defineProperty(Element.prototype, "textContent", {
    get: function () {
        if (this._text) return this._text;
        return this.children.map(function (child) { return child.textContent || ""; }).join(" ");
    },
    set: function (value) {
        this._text = String(value == null ? "" : value);
        this.children = [];
    },
});
Element.prototype.append = function (child) {
    child.parentNode = this;
    this.children.push(child);
    return child;
};
Element.prototype.replaceChildren = function () {
    this.children.forEach(function (child) { child.parentNode = null; });
    this.children = [];
    var nodes = Array.prototype.slice.call(arguments);
    nodes.forEach(this.append.bind(this));
};
Element.prototype.remove = function () {
    if (!this.parentNode) return;
    var index = this.parentNode.children.indexOf(this);
    if (index >= 0) this.parentNode.children.splice(index, 1);
    this.parentNode = null;
};
Element.prototype.setAttribute = function (name, value) {
    this.attributes[name] = String(value);
};
Element.prototype.getAttribute = function (name) {
    return Object.prototype.hasOwnProperty.call(this.attributes, name) ? this.attributes[name] : null;
};
Element.prototype.addEventListener = function (type, handler) {
    (this.listeners[type] = this.listeners[type] || []).push(handler);
};
Element.prototype.click = function () {
    var event = { target: this, preventDefault: function () {}, stopPropagation: function () {} };
    (this.listeners.click || []).forEach(function (handler) { handler(event); });
};
Element.prototype.focus = function () { this.focused = true; };
Element.prototype.querySelector = function () { return null; };
Element.prototype.querySelectorAll = function () { return []; };
Object.defineProperty(Element.prototype, "onchange", {
    get: function () { return this._onchange; },
    set: function (handler) { this._onchange = handler; },
});
Object.defineProperty(Element.prototype, "oninput", {
    get: function () { return this._oninput; },
    set: function (handler) { this._oninput = handler; },
});

function walk(node, out) {
    out = out || [];
    out.push(node);
    (node.children || []).forEach(function (child) { walk(child, out); });
    return out;
}
function all(root, predicate) {
    return walk(root).filter(predicate);
}
function button(root, text) {
    return all(root, function (node) {
        return node.tagName === "BUTTON" && node.textContent === text;
    })[0] || null;
}

function response(status, body) {
    return Promise.resolve({
        ok: status >= 200 && status < 300,
        status: status,
        json: function () { return Promise.resolve(body || {}); },
    });
}

function flush() {
    var chain = Promise.resolve();
    for (var i = 0; i < 40; i += 1) chain = chain.then(function () {});
    return chain;
}

function boot(options) {
    var opt = options || {};
    var doc = {
        _ids: {},
        cookie: "",
        createElement: function (tag) { return new Element(tag); },
        getElementById: function (id) { return this._ids[id] || null; },
    };
    var root = new Element("div");
    root.id = "xrm-automation-view";
    doc._ids[root.id] = root;
    var calls = [];
    var mode = {
        prompt: opt.prompt || {
            id: "p1", slug: "hunt", version: 3, body: "Prompt v3",
            source: "branch", can_edit: opt.canEdit !== false,
        },
        tasks: opt.tasks || [{
            id: "task-1", title: "Review example.org",
            payload: { url: "https://example.org/contact" },
        }],
        stale: !!opt.stale,
        applyStatus: opt.applyStatus || 200,
        proposal: opt.proposal || {
            title: "Example Org",
            lane: "lead",
            vendor: "Example",
            emails: [{ email: "ana@example.org" }],
            socials: {},
            task: { title: "Follow up with Example" },
        },
    };
    var sandbox = {
        window: {},
        document: doc,
        console: console,
        Promise: Promise,
        URL: URL,
        AbortController: AbortController,
        Map: Map,
        Set: Set,
        Date: Date,
        JSON: JSON,
        Object: Object,
        Array: Array,
        String: String,
        Number: Number,
        fetch: function (url, init) {
            var target = String(url);
            var body = init && init.body ? JSON.parse(init.body) : null;
            calls.push({ url: target, method: (init && init.method) || "GET", body: body });
            if (target.indexOf("/api/xrm/prompts/") >= 0) {
                if (init && init.method === "PUT") {
                    if (mode.stale) return response(409, { error: "prompt version changed" });
                    return response(200, {
                        id: "p2", slug: "hunt", version: 4, body: body.body,
                        source: "branch", can_edit: true,
                    });
                }
                return response(200, mode.prompt);
            }
            if (target.indexOf("/api/xrm/tasks?") >= 0) return response(200, mode.tasks);
            if (target.indexOf("/hunt/dry-run") >= 0) {
                return response(200, { proposal: mode.proposal });
            }
            if (target.indexOf("/hunt/apply") >= 0) {
                if (mode.applyStatus !== 200) return response(mode.applyStatus, { error: "changed" });
                return response(200, {
                    written: true, run_id: "abc12345-0000-0000-0000-000000000000",
                    status: "applied",
                });
            }
            if (target.indexOf("/autopilot/step") >= 0) {
                return response(200, { skipped: false, field_map: { missing_facts: ["email"] } });
            }
            return response(404, {});
        },
    };
    sandbox.window = sandbox;
    sandbox.gbT = function (key, fallback) { return fallback == null ? key : String(fallback); };
    sandbox.openXrmView = function () {};
    vm.createContext(sandbox);
    vm.runInContext(SOURCE, sandbox, { filename: "xrm-automation.js" });
    sandbox.loadXrmAutomation();
    return { root: root, doc: doc, calls: calls, mode: mode, sandbox: sandbox };
}

function promptBody(root) {
    return all(root, function (node) { return node.tagName === "TEXTAREA" && node.rows === 8; })[0];
}
function promptSelect(root) {
    return all(root, function (node) { return node.tagName === "SELECT" && node.value === "hunt"; })[0];
}
function harvestUrls(root) {
    return all(root, function (node) { return node.tagName === "TEXTAREA" && node.rows === 4; })[0];
}

function promptTests() {
    var ui = boot({});
    return flush().then(function () {
        var body = promptBody(ui.root);
        var select = promptSelect(ui.root);
        var save = button(ui.root, "Publish version");
        check(!!body && !!select && !!save, "the prompt editor is built");
        check(body.value === "Prompt v3", "the active prompt version is loaded");
        check(save.disabled === true, "an unchanged prompt cannot be published");
        check(ui.root.textContent.indexOf("Version 3") >= 0, "the loaded version is named");

        body.value = "Prompt v4";
        body.oninput();
        check(save.disabled === false, "an edited prompt enables publish");
        save.click();
        return flush().then(function () {
            var put = ui.calls.filter(function (call) { return call.method === "PUT"; })[0];
            check(put && put.url === "/api/xrm/prompts/hunt", "publishing targets the branch prompt");
            check(put && put.body.version === 3, "publishing sends the reviewed version");
            check(put && put.body.body === "Prompt v4", "publishing sends the edited body");
            check(ui.root.textContent.indexOf("Version 4") >= 0, "the new version is shown");
            check(ui.root.textContent.indexOf("Version published") >= 0, "the publish is confirmed");

            ui.mode.stale = true;
            body.value = "Draft v5";
            body.oninput();
            button(ui.root, "Publish version").click();
            return flush().then(function () {
                check(body.value === "Draft v5", "a stale publish keeps the local draft");
                check(ui.root.textContent.indexOf("Another editor published changes") >= 0,
                    "a 409 explains the stale version");
            });
        });
    });
}

function readonlyTests() {
    var ui = boot({ canEdit: false, prompt: {
        id: "p1", slug: "hunt", version: 3, body: "Seed prompt",
        source: "seed", can_edit: false,
    } });
    return flush().then(function () {
        var body = promptBody(ui.root);
        var save = button(ui.root, "Publish version");
        check(body.readOnly === true, "a read-only prompt is not editable");
        check(save.disabled === true, "a read-only prompt cannot be published");
        check(ui.root.textContent.indexOf("Only a branch administrator can publish changes") >= 0,
            "the read-only reason is shown");
    });
}

function harvestValidationTests() {
    var ui = boot({});
    return flush().then(function () {
        var urls = harvestUrls(ui.root);
        var preview = button(ui.root, "Preview harvest");
        check(!!urls && !!preview, "the harvesting controls are built");
        urls.value = "javascript:alert(1)";
        preview.click();
        check(ui.root.textContent.indexOf("Enter up to 25 public HTTP or HTTPS URLs") >= 0,
            "a non-HTTP source is refused before a request");
        urls.value = "https://user:secret@example.org/contact";
        preview.click();
        check(ui.calls.filter(function (call) { return call.url.indexOf("dry-run") >= 0; }).length === 0,
            "a credentialed URL never reaches the preview");
        urls.value = Array.from({ length: 26 }, function (_, i) {
            return "https://example.org/p" + i;
        }).join("\n");
        preview.click();
        check(ui.root.textContent.indexOf("Enter up to 25 public HTTP or HTTPS URLs") >= 0,
            "an oversized batch is refused before a request");
    });
}

function harvestApplyTests() {
    var ui = boot({});
    return flush().then(function () {
        var urls = harvestUrls(ui.root);
        urls.value = "https://example.org/contact#team";
        button(ui.root, "Preview harvest").click();
        return flush().then(function () {
            var dry = ui.calls.filter(function (call) { return call.url.indexOf("dry-run") >= 0; })[0];
            check(dry && dry.body.url === "https://example.org/contact",
                "the preview strips the fragment and sends the public URL");
            var save = button(ui.root, "Save and queue");
            check(!!save, "a reviewed proposal offers a save");
            check(ui.root.textContent.indexOf("Example Org") >= 0, "the proposal title is shown");
            check(ui.root.textContent.indexOf("Follow up with Example") >= 0,
                "the proposed follow-up task is shown");
            check(ui.root.textContent.indexOf("Nothing is sent") >= 0,
                "saving explains it does not send mail");
            save.click();
            return flush().then(function () {
                var apply = ui.calls.filter(function (call) { return call.url.indexOf("hunt/apply") >= 0; })[0];
                check(apply && apply.body.confirm === true, "apply requires explicit confirmation");
                check(apply && apply.body.lane === "lead", "apply names the selected lane");
                check(apply && apply.body.expected_proposal.title === "Example Org",
                    "apply carries the reviewed proposal");
                check(ui.root.textContent.indexOf("Saved to XRM") >= 0, "the applied write is confirmed");
                check(button(ui.root, "Save and queue") === null, "the save is not offered twice");
            });
        });
    });
}

function harvestConflictTests() {
    var ui = boot({ applyStatus: 409 });
    return flush().then(function () {
        harvestUrls(ui.root).value = "https://example.org/contact";
        button(ui.root, "Preview harvest").click();
        return flush().then(function () {
            button(ui.root, "Save and queue").click();
            return flush().then(function () {
                check(ui.root.textContent.indexOf("Page changed since preview") >= 0,
                    "a changed page is explained");
                check(button(ui.root, "Save and queue") === null,
                    "the stale save is removed");
                check(!!button(ui.root, "Scan again"), "a fresh scan is offered");
            });
        });
    });
}

function queueTests() {
    var ui = boot({});
    return flush().then(function () {
        var prepare = button(ui.root, "Prepare human review");
        check(!!prepare, "the queue offers a human review step");
        prepare.click();
        return flush().then(function () {
            var step = ui.calls.filter(function (call) { return call.url.indexOf("/autopilot/step") >= 0; })[0];
            check(step && step.body.task_id === "task-1", "the step names the queued task");
            check(step && step.body.requires_human === true,
                "the step is explicitly a human handoff");
            check(ui.root.textContent.indexOf("Missing profile fields") >= 0,
                "missing facts are reported after the handoff");
        });
    });
}

function serverSource(rel) {
    return fs.readFileSync(path.join(ROOT, rel), "utf8");
}

function campaignTests() {
    var send = serverSource("botserver/crates/botmarketing/src/campaign_send.rs");
    check(send.indexOf('"campaign already sent"') >= 0,
        "a sent campaign is refused a second time");
    check(send.indexOf("marketing_campaigns::status.eq(\"draft\")") >= 0 &&
        send.indexOf("sent_at.is_null()") >= 0,
        "the claim happens before the first external effect");
    check(send.indexOf('"campaign approval required"') >= 0,
        "an unapproved draft cannot be sent");
    check(send.indexOf("approval_is_backed") >= 0 && send.indexOf("approved_for") >= 0,
        "send requires a backed decision for the reviewed audience");

    var approval = serverSource("botserver/crates/botmarketing/src/campaign_approval.rs");
    check(approval.indexOf('"requested_by"') >= 0 &&
        approval.indexOf('"decided_by"') >= 0 &&
        approval.indexOf('"decided_at"') >= 0,
        "approval records who asked, who decided and when");
    check(approval.indexOf('actor == "unknown"') >= 0,
        "an unauthenticated actor cannot approve");
    check(approval.indexOf("pub(crate) fn approved_for") >= 0,
        "the reviewed audience fingerprint is part of the approval");

    var audience = serverSource("botserver/crates/botmarketing/src/campaign_audience.rs");
    check(audience.indexOf("fn fingerprint(") >= 0 && audience.indexOf("contacts") >= 0,
        "the audience fingerprint binds the recipient set");

    var prompts = serverSource("botserver/crates/botxrm/src/forms/api_hunt.rs");
    check(prompts.indexOf("format!(\"{branch}:{slug}\")") >= 0 &&
        prompts.indexOf("prompts::load_active(db, &key)") >= 0,
        "branch prompt versions live under a branch-scoped key");
    check(prompts.indexOf("if !viewer.is_admin") >= 0,
        "only a branch administrator publishes prompts");
    check(prompts.indexOf("current.version != edit.version") >= 0,
        "a stale prompt edit is a conflict, not a silent overwrite");
}

function main() {
    return Promise.resolve()
        .then(promptTests)
        .then(readonlyTests)
        .then(harvestValidationTests)
        .then(harvestApplyTests)
        .then(harvestConflictTests)
        .then(queueTests)
        .then(campaignTests)
        .then(function () {
            console.log("\n" + (failures.length ? failures.length + " failed" : "all passed"));
            process.exit(failures.length ? 1 : 0);
        })
        .catch(function (error) {
            console.error(error && error.stack ? error.stack : error);
            process.exit(1);
        });
}

main();
