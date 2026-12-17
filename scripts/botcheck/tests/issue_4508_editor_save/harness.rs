//! Minimal DOM + storage harness for executing the shipped Editor modules in QuickJS.
pub const HARNESS_JS: &str = r####"
var __now = 0;
var __nextTimer = 1;
var __timers = {};
globalThis.setTimeout = function (fn, ms) {
    var id = __nextTimer++;
    __timers[id] = { fn: fn, due: __now + (ms || 0) };
    return id;
};
globalThis.clearTimeout = function (id) { delete __timers[id]; };
function __advanceTimers(ms) {
    __now += ms;
    Object.keys(__timers).forEach(function (id) {
        var timer = __timers[id];
        if (timer && timer.due <= __now) {
            delete __timers[id];
            timer.fn();
        }
    });
}

function __classes(el) {
    return String(el.className || "").split(/\s+/).filter(function (part) { return part; });
}
function FakeElement(tag) {
    this.tagName = String(tag || "div").toUpperCase();
    this.id = "";
    this.className = "";
    this.dataset = {};
    this.style = {};
    this.children = [];
    this.parentNode = null;
    this.attributes = {};
    this._listeners = {};
    this._text = "";
    this._html = "";
    this.hidden = false;
    this.disabled = false;
    this.value = "";
    this.title = "";
    this.scrollTop = 0;
    this.scrollHeight = 1000;
    this.clientHeight = 300;
    this.selectionStart = 0;
    this.selectionEnd = 0;
    this.tabIndex = 0;
    var self = this;
    this.classList = {
        add: function (name) {
            var list = __classes(self);
            if (list.indexOf(name) === -1) list.push(name);
            self.className = list.join(" ");
        },
        remove: function (name) {
            self.className = __classes(self).filter(function (p) { return p !== name; }).join(" ");
        },
        toggle: function (name, force) {
            var on = force === undefined ? !this.contains(name) : !!force;
            if (on) this.add(name); else this.remove(name);
            return on;
        },
        contains: function (name) { return __classes(self).indexOf(name) !== -1; }
    };
}
FakeElement.prototype.setAttribute = function (name, value) {
    this.attributes[name] = String(value);
    if (name === "id") this.id = String(value);
    if (name === "class") this.className = String(value);
};
FakeElement.prototype.getAttribute = function (name) {
    return Object.prototype.hasOwnProperty.call(this.attributes, name)
        ? this.attributes[name] : null;
};
FakeElement.prototype.removeAttribute = function (name) { delete this.attributes[name]; };
FakeElement.prototype.addEventListener = function (type, handler) {
    (this._listeners[type] = this._listeners[type] || []).push(handler);
};
FakeElement.prototype.appendChild = function (child) {
    child.parentNode = this;
    this.children.push(child);
    return child;
};
FakeElement.prototype.insertBefore = function (child, reference) {
    child.parentNode = this;
    var index = reference ? this.children.indexOf(reference) : -1;
    if (index === -1) this.children.push(child); else this.children.splice(index, 0, child);
    return child;
};
FakeElement.prototype.insertAdjacentElement = function (position, child) {
    var parent = this.parentNode || document.body;
    var index = parent.children.indexOf(this);
    child.parentNode = parent;
    if (position === "afterend" && index !== -1) parent.children.splice(index + 1, 0, child);
    else parent.children.push(child);
    return child;
};
FakeElement.prototype.remove = function () {
    if (!this.parentNode) return;
    this.parentNode.children = this.parentNode.children.filter(function (c) { return c !== this; });
    this.parentNode = null;
};
FakeElement.prototype.focus = function () {};
FakeElement.prototype.setSelectionRange = function (start, end) {
    this.selectionStart = start; this.selectionEnd = end;
};
FakeElement.prototype.closest = function () { return null; };
Object.defineProperty(FakeElement.prototype, "innerHTML", {
    get: function () { return this._html; },
    set: function (value) {
        this._html = String(value || "");
        this.children = [];
        var pattern = /<([a-z]+)\b([^>]*)>/gi;
        var match;
        while ((match = pattern.exec(this._html)) !== null) {
            var child = new FakeElement(match[1]);
            var attrs = match[2] || "";
            var attrPattern = /([\w-]+)(?:="([^"]*)")?/g;
            var attr;
            while ((attr = attrPattern.exec(attrs)) !== null) {
                child.setAttribute(attr[1], attr[2] === undefined ? "" : attr[2]);
            }
            this.appendChild(child);
        }
    }
});
Object.defineProperty(FakeElement.prototype, "textContent", {
    get: function () {
        if (this._text) return this._text;
        return this.children.map(function (child) { return child.textContent; }).join("");
    },
    set: function (value) { this._text = String(value == null ? "" : value); this.children = []; }
});
function __matches(el, selector) {
    var value = String(selector || "").trim();
    if (!value) return false;
    if (value.charAt(0) === "#") return el.id === value.slice(1).replace(/\\/g, "");
    if (value.charAt(0) === ".") return __classes(el).indexOf(value.slice(1)) !== -1;
    var attr = /^\[([\w-]+)(?:="([^"]*)")?\]$/.exec(value);
    if (attr) {
        var found = el.getAttribute(attr[1]);
        return attr[2] === undefined ? found !== null : found === attr[2];
    }
    return String(el.tagName).toUpperCase() === value.toUpperCase();
}
FakeElement.prototype.querySelectorAll = function (selector) {
    var out = [];
    this.children.forEach(function (child) {
        if (__matches(child, selector)) out.push(child);
        out.push.apply(out, child.querySelectorAll(selector));
    });
    return out;
};
FakeElement.prototype.querySelector = function (selector) {
    var all = this.querySelectorAll(selector);
    return all.length ? all[0] : null;
};
Object.defineProperty(FakeElement.prototype, "firstChild", {
    get: function () { return this.children[0] || null; }
});

var __body = new FakeElement("body");
var __container = new FakeElement("div");
__container.id = "editor-container";
__container.className = "gb-app editor-container";
var __main = new FakeElement("div");
__main.className = "editor-main-col";
__container.appendChild(__main);
var __content = new FakeElement("div");
__content.id = "editor-content";
__main.appendChild(__content);
var __sidebar = new FakeElement("div");
__sidebar.id = "editor-sidebar";
__container.appendChild(__sidebar);
var __tree = new FakeElement("div");
__tree.id = "editor-tree";
__sidebar.appendChild(__tree);
var __indicator = new FakeElement("div");
__indicator.id = "dirty-indicator";
__container.appendChild(__indicator);
var __stateEl = new FakeElement("div");
__stateEl.id = "editor-change-state";
__container.appendChild(__stateEl);
var __notification = new FakeElement("div");
__notification.id = "notification";
__notification.className = "notification";
__container.appendChild(__notification);
var __spinner = new FakeElement("span");
__spinner.id = "save-spinner";
__container.appendChild(__spinner);
__body.appendChild(__container);

var document = {
    readyState: "complete",
    activeElement: null,
    body: __body,
    createElement: function (tag) { return new FakeElement(tag); },
    getElementById: function (id) { return __body.querySelector("#" + id); },
    querySelector: function (selector) { return __body.querySelector(selector); },
    querySelectorAll: function (selector) { return __body.querySelectorAll(selector); },
    addEventListener: function () {}
};
var window = globalThis;
window.document = document;
window.localStorage = { getItem: function () { return null; } };
window.sessionStorage = { getItem: function () { return null; } };
window.CSS = { escape: function (value) { return String(value); } };
window.vibeProjectId = "proj-1";
window.vibeSetActiveFile = function () {};
window.gbT = function (key, fallback, params) {
    var text = fallback == null ? key : String(fallback);
    Object.keys(params || {}).forEach(function (name) {
        text = text.split("{" + name + "}").join(String(params[name]));
    });
    return text;
};
var __notifications = [];
var __states = [];
window.showSaveNotification = function (event) {
    var ok = !!(event && event.detail && event.detail.successful);
    __notifications.push(ok);
    var n = document.getElementById("notification");
    if (!n) return;
    if (ok) { n.textContent = "saved"; n.className = "notification success show"; }
    else { n.textContent = "failed"; n.className = "notification error show"; }
};

var __drafts = {};
window.GBOfflineDraft = {
    save: function (key, content, meta) {
        if (typeof content !== "string") return false;
        var record = { c: content };
        Object.keys(meta || {}).forEach(function (name) {
            if (typeof meta[name] === "string" || typeof meta[name] === "number") record[name] = meta[name];
        });
        record.t = Date.now();
        __drafts[key] = record;
        return true;
    },
    load: function (key) {
        var record = __drafts[key];
        if (!record) return null;
        return { c: record.c, path: record.path, project: record.project, baseContent: record.baseContent };
    },
    clear: function (key) { delete __drafts[key]; },
    list: function (prefix) {
        var drafts = [];
        Object.keys(__drafts).forEach(function (key) {
            if (key.indexOf(prefix) === 0) drafts.push(__drafts[key]);
        });
        return { state: "ok", drafts: drafts };
    }
};

var __serverFiles = {};
var __requests = [];
var __handler = null;
function jsonResponse(status, body, malformed) {
    return {
        ok: status >= 200 && status < 300,
        status: status,
        json: async function () {
            if (malformed === "throw") throw new Error("bad json");
            return body;
        }
    };
}
function __utf8Length(text) {
    return unescape(encodeURIComponent(String(text))).length;
}
window.fetch = function (url, options) {
    var opts = options || {};
    var method = String(opts.method || "GET").toUpperCase();
    var body = opts.body ? JSON.parse(opts.body) : null;
    __requests.push({ url: url, method: method, body: body });
    if (typeof __handler === "function") return __handler(url, method, body);
    if (method === "GET") {
        var match = /path=([^&]+)/.exec(url);
        var path = match ? decodeURIComponent(match[1]) : "";
        if (!Object.prototype.hasOwnProperty.call(__serverFiles, path)) {
            return Promise.resolve(jsonResponse(404, { success: false, error: "not found" }));
        }
        return Promise.resolve(jsonResponse(200, {
            success: true, path: path, project_id: "proj-1", content: __serverFiles[path]
        }));
    }
    __serverFiles[body.path] = body.content;
    return Promise.resolve(jsonResponse(200, {
        success: true, path: body.path, project_id: "proj-1", bytes: __utf8Length(body.content)
    }));
};
function __flush(rounds) {
    var promise = Promise.resolve();
    for (var i = 0; i < (rounds || 16); i++) promise = promise.then(function () {});
    return promise;
}
function __draftKey(path) {
    return "editor:proj-1:" + encodeURIComponent(path);
}
function __draft(path) {
    return __drafts[__draftKey(path)] || null;
}
function __edit(buffer, value) {
    return window.GBEditorChanges.applyBufferValue(buffer, value, { source: "user" });
}
function __revert(buffer) {
    return window.GBEditorChanges.applyBufferValue(buffer, buffer.saved, { source: "user" });
}
async function __open(path, content) {
    __serverFiles[path] = content;
    window.vibeOpenFile(path);
    await __flush();
    return window.GBEditorChanges.buffers[path];
}
function __assert(condition, message) {
    if (!condition) throw new Error(message || "assertion failed");
}
"####;
