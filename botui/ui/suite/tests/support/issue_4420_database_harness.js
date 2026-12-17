"use strict";

/*
 * Tiny DOM + transport harness for the #4420 database row editor offline test.
 * Loads the shipped modules from botui/ui/suite/database/modules in a Node vm.
 */

const fs = require("fs");
const path = require("path");
const vm = require("vm");

const SUITE = path.resolve(__dirname, "..", "..");
const MODULES = [
  "database/modules/01_state.js",
  "database/modules/02_render.js",
  "database/modules/03_actions.js",
  "database/modules/04_actions.js",
  "database/modules/05a_row_editor_values.js",
  "database/modules/05_row_editor.js",
  "database/modules/05b_row_editor_save.js",
];

function parseCompound(part) {
  const result = { tag: null, classes: [], attrs: [], notAttrs: [] };
  let rest = part;
  const tag = rest.match(/^([a-zA-Z][a-zA-Z0-9_-]*)/);
  if (tag) {
    result.tag = tag[1].toUpperCase();
    rest = rest.slice(tag[0].length);
  }
  while (rest.length) {
    let match = rest.match(/^\.([a-zA-Z0-9_-]+)/);
    if (match) {
      result.classes.push(match[1]);
      rest = rest.slice(match[0].length);
      continue;
    }
    match = rest.match(/^:not\(\[([a-zA-Z0-9_-]+)(?:="([^"]*)")?\]\)/);
    if (match) {
      result.notAttrs.push([match[1], match[2]]);
      rest = rest.slice(match[0].length);
      continue;
    }
    match = rest.match(/^\[([a-zA-Z0-9_-]+)(?:="([^"]*)")?\]/);
    if (match) {
      result.attrs.push([match[1], match[2]]);
      rest = rest.slice(match[0].length);
      continue;
    }
    return null;
  }
  return result;
}

function attributeValue(el, name) {
  if (name === "disabled") return el.disabled ? "" : el.getAttribute("disabled");
  if (name === "readonly") return el.readOnly ? "" : el.getAttribute("readonly");
  return el.getAttribute(name);
}

function matchesCompound(el, compound) {
  if (!compound) return false;
  if (compound.tag && el.tagName !== compound.tag) return false;
  const classes = String(el.className || "").split(/\s+/);
  if (compound.classes.some((name) => classes.indexOf(name) === -1)) return false;
  for (const [name, value] of compound.attrs) {
    const actual = attributeValue(el, name);
    if (actual == null) return false;
    if (value !== undefined && String(actual) !== value) return false;
  }
  for (const [name, value] of compound.notAttrs) {
    if (attributeValue(el, name) != null || value !== undefined) return false;
  }
  return true;
}

class Element {
  constructor(tag, document) {
    this.tagName = String(tag || "div").toUpperCase();
    this.ownerDocument = document;
    this.id = "";
    this.className = "";
    this.attributes = Object.create(null);
    this.children = [];
    this.parentNode = null;
    this.style = {};
    this.dataset = {};
    this.hidden = false;
    this.disabled = false;
    this.readOnly = false;
    this.checked = false;
    this.value = "";
    this.type = "";
    this._text = "";
    this._html = "";
    this._listeners = {};
    const self = this;
    this.classList = {
      add(name) {
        if (!this.contains(name)) self.className = (self.className + " " + name).trim();
      },
      remove(name) {
        self.className = String(self.className || "").split(/\s+/)
          .filter((part) => part && part !== name).join(" ");
      },
      toggle(name, force) {
        if (force === false) this.remove(name);
        else this.add(name);
      },
      contains(name) {
        return String(self.className || "").split(/\s+/).indexOf(name) !== -1;
      },
    };
  }

  get textContent() { return this._text; }
  set textContent(value) {
    this._text = String(value);
    this._html = this._text;
    this.children = [];
  }

  get innerHTML() { return this._html; }
  set innerHTML(value) {
    this._html = String(value);
    if (this._html === "") {
      this.children.forEach((child) => this.ownerDocument.unregisterTree(child));
      this.children = [];
    }
  }

  setAttribute(name, value) {
    const text = String(value);
    this.attributes[name] = text;
    if (name === "id") {
      this.id = text;
      if (this.ownerDocument) this.ownerDocument._ids[text] = this;
    } else if (name === "class") {
      this.className = text;
    } else if (name === "type") {
      this.type = text;
    }
  }

  getAttribute(name) {
    return Object.prototype.hasOwnProperty.call(this.attributes, name)
      ? this.attributes[name]
      : null;
  }

  hasAttribute(name) {
    return this.getAttribute(name) != null;
  }

  removeAttribute(name) {
    delete this.attributes[name];
    if (name === "id") this.id = "";
  }

  appendChild(child) {
    child.parentNode = this;
    this.children.push(child);
    if (child.id && this.ownerDocument) this.ownerDocument._ids[child.id] = child;
    return child;
  }

  addEventListener(type, handler) {
    (this._listeners[type] = this._listeners[type] || []).push(handler);
  }

  focus() {
    if (this.ownerDocument) this.ownerDocument.activeElement = this;
  }

  select() {}

  matches(selector) {
    return matchesCompound(this, parseCompound(selector.trim()));
  }

  _descendants(result) {
    this.children.forEach((child) => {
      result.push(child);
      child._descendants(result);
    });
    return result;
  }

  querySelectorAll(selector) {
    const parts = String(selector).trim().split(/\s+/);
    const last = parseCompound(parts[parts.length - 1]);
    const descendants = this._descendants([]);
    if (parts.length === 1) {
      return descendants.filter((el) => matchesCompound(el, last));
    }
    return descendants.filter((el) => {
      if (!matchesCompound(el, last)) return false;
      let cursor = el.parentNode;
      for (let i = parts.length - 2; i >= 0; i -= 1) {
        const wanted = parseCompound(parts[i]);
        while (cursor && !matchesCompound(cursor, wanted)) cursor = cursor.parentNode;
        if (!cursor) return false;
        cursor = cursor.parentNode;
      }
      return true;
    });
  }

  querySelector(selector) {
    return this.querySelectorAll(selector)[0] || null;
  }
}

function boot() {
  const document = {
    _ids: Object.create(null),
    _listeners: {},
    readyState: "loading",
    activeElement: null,
    createElement(tag) { return new Element(tag, document); },
    createTextNode(text) {
      const node = new Element("#text", document);
      node._text = String(text);
      return node;
    },
    getElementById(id) { return this._ids[id] || null; },
    addEventListener(type, handler) {
      (this._listeners[type] = this._listeners[type] || []).push(handler);
    },
    querySelectorAll() { return []; },
    querySelector() { return null; },
    unregisterTree(node) {
      if (node.id && this._ids[node.id] === node) delete this._ids[node.id];
      node.children.forEach((child) => this.unregisterTree(child));
    },
  };

  const modal = document.createElement("div");
  modal.setAttribute("id", "db-cell-edit-modal");
  modal.style.display = "none";
  const saveButton = document.createElement("button");
  saveButton.className = "db-btn db-save-btn";
  const cancelButton = document.createElement("button");
  cancelButton.className = "db-btn db-cancel-btn";
  modal.appendChild(saveButton);
  modal.appendChild(cancelButton);
  const body = document.createElement("div");
  body.setAttribute("id", "db-row-edit-body");
  const stale = document.createElement("div");
  stale.setAttribute("id", "db-stale-banner");
  stale.hidden = true;
  modal.appendChild(body);
  modal.appendChild(stale);

  const toasts = [];
  const sandbox = {
    console,
    document,
    Promise,
    JSON,
    Math,
    Date,
    Object,
    Array,
    String,
    Number,
    RegExp,
    Error,
    isNaN,
    parseInt,
    encodeURIComponent,
    CSS: { escape: (value) => String(value).replace(/"/g, '\\"') },
    localStorage: { getItem: () => null, setItem: () => {} },
    setTimeout: () => 0,
    clearTimeout: () => {},
    GBToasts: { show: (...args) => toasts.push(args) },
    gbT: (key, fallback, params) => {
      let text = fallback == null ? key : String(fallback);
      Object.keys(params || {}).forEach((name) => {
        text = text.split("{" + name + "}").join(String(params[name]));
      });
      return text;
    },
  };
  sandbox.window = sandbox;
  sandbox.globalThis = sandbox;
  vm.createContext(sandbox);
  MODULES.forEach((name) => {
    const file = path.join(SUITE, name);
    vm.runInContext(fs.readFileSync(file, "utf8"), sandbox, { filename: name });
  });

  const fetchCalls = [];
  sandbox.DB.fetchJson = function fetchJson(url, options) {
    const call = {
      url: String(url),
      method: (options && options.method) || "GET",
      body: options && options.body ? JSON.parse(options.body) : null,
    };
    call.promise = new Promise((resolve, reject) => {
      call.resolve = resolve;
      call.reject = reject;
    });
    fetchCalls.push(call);
    return call.promise;
  };
  ["renderGrid", "renderPagination", "renderFilters", "renderTableList"].forEach((name) => {
    sandbox.DB[name] = function stub() {};
  });

  return {
    sandbox,
    document,
    modal,
    body,
    stale,
    saveButton,
    fetchCalls,
    toasts,
    DB: sandbox.DB,
    DBApp: sandbox.DBApp,
  };
}

function configure(ctx, table, columns, rows) {
  const DB = ctx.DB;
  DB.tables = [{ name: table, columns, row_count: rows.length }];
  DB.currentTable = table;
  DB.columns = columns;
  DB.typeMap = {};
  columns.forEach((col) => { DB.typeMap[col.name] = col.data_type || ""; });
  DB.rows = rows.map((row) => Object.assign({}, row));
  DB.pkColumns = columns.filter((col) => col.is_pk).map((col) => col.name);
  DB.pkColumn = DB.pkColumns.length === 1 ? DB.pkColumns[0] : null;
  DB.rowPks = DB.rows.map((row) => (DB.pkColumn && row[DB.pkColumn] != null ? String(row[DB.pkColumn]) : null));
  DB.totalCount = rows.length;
  DB.currentPage = 0;
  DB.pageSize = 50;
}

function fieldRow(ctx, column) {
  return ctx.modal.querySelector('[data-col="' + column + '"].db-diff-row');
}

function fieldInput(ctx, column) {
  const row = fieldRow(ctx, column);
  if (!row) throw new Error("missing editor row for " + column);
  return row.querySelector('[data-edit-col="' + column + '"]');
}

async function settle(rounds) {
  for (let i = 0; i < (rounds || 8); i += 1) await Promise.resolve();
}

module.exports = { boot, configure, fieldRow, fieldInput, settle };
