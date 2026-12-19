pub const HARNESS_JS: &str = r##"
globalThis.window = globalThis;
function El(tag, doc) {
    this.tagName = String(tag || "div").toUpperCase();
    this.ownerDocument = doc;
    this.attributes = {};
    this.children = [];
    this.listeners = {};
    this.className = "";
    this.style = {};
    this.hidden = false;
    this.id = "";
    this.value = "";
    this.selectionStart = 0;
    this.selectionEnd = 0;
    this.scrollTop = 0;
    this.scrollHeight = 1000;
    this.clientHeight = 300;
    this.dataset = {};
    this._text = "";
    this.parentNode = null;
    var self = this;
    this.classList = {
        add: function (name) {
            if (String(self.className).split(/\s+/).indexOf(name) === -1) {
                self.className += (self.className ? " " : "") + name;
            }
        },
        remove: function (name) {
            self.className = String(self.className).split(/\s+/)
                .filter(function (item) { return item && item !== name; }).join(" ");
        },
        toggle: function (name, force) {
            var on = force === undefined
                ? String(self.className).split(/\s+/).indexOf(name) === -1 : !!force;
            if (on) self.classList.add(name); else self.classList.remove(name);
        },
        contains: function (name) {
            return String(self.className).split(/\s+/).indexOf(name) !== -1;
        }
    };
}
El.prototype.hasClass = function (name) {
    return String(this.className || "").split(/\s+/).indexOf(name) !== -1;
};
El.prototype.setAttribute = function (name, value) {
    this.attributes[name] = String(value);
    if (name === "id") this.id = String(value);
    if (name === "class") this.className = String(value);
};
El.prototype.getAttribute = function (name) {
    return Object.prototype.hasOwnProperty.call(this.attributes, name)
        ? this.attributes[name] : null;
};
El.prototype.addEventListener = function (type, handler) {
    (this.listeners[type] = this.listeners[type] || []).push(handler);
};
El.prototype.appendChild = function (child) {
    child.parentNode = this;
    this.children.push(child);
    return child;
};
El.prototype.insertBefore = function (child, reference) {
    child.parentNode = this;
    var index = reference ? this.children.indexOf(reference) : -1;
    if (index === -1) this.children.push(child);
    else this.children.splice(index, 0, child);
    return child;
};
El.prototype.insertAdjacentElement = function (position, child) {
    var parent = this.parentNode || (this.ownerDocument && this.ownerDocument.body);
    if (position === "afterend" && parent) {
        var index = parent.children.indexOf(this);
        child.parentNode = parent;
        parent.children.splice(index + 1, 0, child);
    }
    return child;
};
El.prototype.remove = function () {
    if (!this.parentNode) return;
    this.parentNode.children = this.parentNode.children.filter(function (item) {
        return item !== this;
    });
    this.parentNode = null;
};
El.prototype.focus = function () {
    if (this.ownerDocument) this.ownerDocument.activeElement = this;
};
El.prototype.setSelectionRange = function (start, end) {
    var maximum = String(this.value || "").length;
    this.selectionStart = Math.max(0, Math.min(start, maximum));
    this.selectionEnd = Math.max(this.selectionStart, Math.min(end, maximum));
};
function matches(el, selector) {
    var value = String(selector || "").trim();
    if (!value) return false;
    if (value.charAt(0) === "#") return el.id === value.slice(1).replace(/\\/g, "");
    if (value.charAt(0) === ".") return el.hasClass(value.slice(1));
    var data = /^\[([\w-]+)(?:="([^"]*)")?\]$/.exec(value);
    if (data) {
        var found = el.getAttribute(data[1]);
        return data[2] === undefined ? found !== null : found === data[2];
    }
    return el.tagName === value.toUpperCase();
}
El.prototype.querySelector = function (selector) {
    for (var i = 0; i < this.children.length; i += 1) {
        var child = this.children[i];
        if (matches(child, selector)) return child;
        var nested = child.querySelector(selector);
        if (nested) return nested;
    }
    return null;
};
El.prototype.querySelectorAll = function (selector) {
    var found = [];
    for (var i = 0; i < this.children.length; i += 1) {
        var child = this.children[i];
        if (matches(child, selector)) found.push(child);
        found = found.concat(child.querySelectorAll(selector));
    }
    return found;
};
El.prototype.closest = function (selector) {
    var node = this;
    while (node) {
        if (matches(node, selector)) return node;
        node = node.parentNode;
    }
    return null;
};
Object.defineProperty(El.prototype, "firstChild", {
    get: function () { return this.children[0] || null; }
});
Object.defineProperty(El.prototype, "textContent", {
    get: function () {
        if (this._text) return this._text;
        return this.children.map(function (child) { return child.textContent; }).join("");
    },
    set: function (value) {
        this._text = String(value == null ? "" : value);
        this.children = [];
    }
});
Object.defineProperty(El.prototype, "innerHTML", {
    get: function () { return this._html || ""; },
    set: function (value) {
        this._html = String(value || "");
        this.children = [];
        var pattern = /<([a-z]+)\b([^>]*)>/gi;
        var match;
        while ((match = pattern.exec(this._html)) !== null) {
            var child = this.ownerDocument.createElement(match[1]);
            var attrs = {};
            var attrPattern = /([\w-]+)(?:="([^"]*)")?/g;
            var attr;
            while ((attr = attrPattern.exec(match[2])) !== null) {
                attrs[attr[1]] = attr[2] === undefined ? "" : attr[2];
            }
            Object.keys(attrs).forEach(function (name) {
                child.setAttribute(name, attrs[name]);
            });
            this.appendChild(child);
        }
    }
});
var created = [];
var docListeners = {};
var document = {
    readyState: "complete",
    activeElement: null,
    body: null,
    createElement: function (tag) {
        var el = new El(tag, document);
        created.push(el);
        return el;
    },
    getElementById: function (id) {
        for (var i = created.length - 1; i >= 0; i -= 1) {
            if (created[i].id === id) return created[i];
        }
        return null;
    },
    querySelector: function (selector) {
        for (var i = created.length - 1; i >= 0; i -= 1) {
            if (matches(created[i], selector)) return created[i];
        }
        return null;
    },
    querySelectorAll: function (selector) {
        return created.filter(function (el) { return matches(el, selector); });
    },
    addEventListener: function (type, handler) {
        (docListeners[type] = docListeners[type] || []).push(handler);
    }
};
globalThis.document = document;
document.body = document.createElement("body");
var container = document.createElement("div");
container.className = "editor-container";
document.body.appendChild(container);
var main = document.createElement("div");
main.className = "editor-main-col";
container.appendChild(main);
var content = document.createElement("div");
content.setAttribute("id", "editor-content");
main.appendChild(content);
var sidebar = document.createElement("div");
sidebar.setAttribute("id", "editor-sidebar");
container.appendChild(sidebar);
var tree = document.createElement("div");
tree.setAttribute("id", "editor-tree");
sidebar.appendChild(tree);
var indicator = document.createElement("div");
indicator.setAttribute("id", "dirty-indicator");
container.appendChild(indicator);
var stateEl = document.createElement("div");
stateEl.setAttribute("id", "editor-change-state");
container.appendChild(stateEl);
globalThis.CSS = { escape: function (value) { return String(value); } };
globalThis.localStorage = { getItem: function () { return "token"; } };
globalThis.sessionStorage = { getItem: function () { return null; } };
globalThis.getComputedStyle = function () { return { lineHeight: "20px" }; };
globalThis.gbT = function (key, fallback) { return fallback == null ? key : String(fallback); };
globalThis.vibeProjectId = "A";
globalThis.vibeFilePath = "";
globalThis.vibeSetActiveFile = function (path) { globalThis.__ACTIVE_FILE__ = path; };
var notifications = [];
globalThis.showSaveNotification = function (event) {
    notifications.push(event && event.detail ? event.detail : null);
};
globalThis.setTimeout = function (fn, delay) {
    if (Number(delay) >= 10000) return 1;
    fn();
    return 0;
};
globalThis.clearTimeout = function () {};
var draftRecords = {};
globalThis.GBOfflineDraft = {
    save: function (key, content, meta) {
        var record = { c: content, t: Date.now() };
        Object.keys(meta || {}).forEach(function (field) { record[field] = meta[field]; });
        draftRecords[key] = record;
        return true;
    },
    load: function (key) { return draftRecords[key] || null; },
    list: function (prefix) {
        var out = [];
        Object.keys(draftRecords).forEach(function (key) {
            if (key.indexOf(prefix) === 0) {
                var record = Object.assign({}, draftRecords[key]);
                record.key = key;
                out.push(record);
            }
        });
        return { state: "ok", drafts: out };
    },
    clear: function (key) { delete draftRecords[key]; }
};
var requests = [];
var fetchHandler = null;
function makeResponse(status, payload) {
    return {
        ok: status >= 200 && status < 300,
        status: status,
        json: function () { return Promise.resolve(payload); }
    };
}
function deferred() {
    var result = {};
    result.promise = new Promise(function (resolve, reject) {
        result.resolve = resolve;
        result.reject = reject;
    });
    return result;
}
globalThis.fetch = function (url, options) {
    var method = (options && options.method) || "GET";
    var projectMatch = /^\/api\/vibe\/projects\/([^/]+)\//.exec(String(url));
    var pathMatch = /[?&]path=([^&]+)/.exec(String(url));
    var request = {
        method: method,
        url: String(url),
        project: projectMatch ? decodeURIComponent(projectMatch[1]) : "",
        path: pathMatch ? decodeURIComponent(pathMatch[1]) : "",
        body: options && options.body ? JSON.parse(options.body) : null
    };
    if (!request.path && request.body && typeof request.body.path === "string") {
        request.path = request.body.path;
    }
    requests.push(request);
    if (!fetchHandler) throw new Error("no fetch handler for " + method + " " + url);
    return fetchHandler(request);
};
globalThis.__REQUESTS__ = requests;
globalThis.__NOTIFICATIONS__ = notifications;
globalThis.__setFetchHandler = function (handler) { fetchHandler = handler; };
function draftOf(project, path) {
    var key = "editor:" + encodeURIComponent(project) + ":" + encodeURIComponent(path);
    return draftRecords[key] || null;
}
function editBuffer(buffer, value) {
    window.GBEditorChanges.applyBufferValue(buffer, value, { source: "user" });
}
function flush(rounds) {
    var chain = Promise.resolve();
    for (var i = 0; i < (rounds || 40); i += 1) {
        chain = chain.then(function () { return Promise.resolve(); });
    }
    return chain;
}
function click(selector) {
    var el = document.querySelector(selector);
    if (!el) throw new Error("missing clickable " + selector);
    var listeners = el.listeners.click || [];
    if (!listeners.length) throw new Error("no click handler on " + selector);
    listeners[0]({ target: el, stopPropagation: function () {}, preventDefault: function () {} });
}
async function openProjectFile(project, path) {
    window.vibeProjectId = project;
    window.vibeOpenFile(path);
    await flush();
    return window.GBEditorChanges.bufferFor(project, path);
}
"##;
