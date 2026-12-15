"use strict";

function escapeText(value) {
  return String(value == null ? "" : value)
    .replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;")
    .replace(/"/g, "&quot;").replace(/'/g, "&#39;");
}

function walk(root, fn) {
  fn(root);
  root.children.forEach(function (child) { walk(child, fn); });
}

function hasAttr(node, name) {
  return Object.prototype.hasOwnProperty.call(node._attrs, name);
}

function matchesSimple(node, selector) {
  selector = String(selector || "").trim();
  if (selector === "*") return true;
  var m = selector.match(/^([a-zA-Z][\w-]*)\.([\w-]+)$/);
  if (m) return node.tagName === m[1].toUpperCase() && node._classes.indexOf(m[2]) >= 0;
  m = selector.match(/^\.([\w-]+)$/);
  if (m) return node._classes.indexOf(m[1]) >= 0;
  m = selector.match(/^#([\w-]+)$/);
  if (m) return node.id === m[1];
  m = selector.match(/^([a-zA-Z][\w-]*)\[([^=\]]+)="([^"]+)"\]$/);
  if (m) return node.tagName === m[1].toUpperCase() && node.getAttribute(m[2]) === m[3];
  m = selector.match(/^\[([^=\]]+)="([^"]+)"\]$/);
  if (m) return node.getAttribute(m[1]) === m[2];
  m = selector.match(/^([a-zA-Z][\w-]*)\[([^\]]+)\]$/);
  if (m) return node.tagName === m[1].toUpperCase() && hasAttr(node, m[2]);
  m = selector.match(/^\[([^\]=]+)\]$/);
  if (m) return hasAttr(node, m[1]);
  if (/^[a-zA-Z][\w-]*$/.test(selector)) return node.tagName === selector.toUpperCase();
  return false;
}

function find(root, selector, all) {
  var parts = String(selector || "").trim().split(/\s+/).filter(Boolean);
  var out = [];
  walk(root, function (candidate) {
    if (candidate === root || !matchesSimple(candidate, parts[parts.length - 1])) return;
    var index = parts.length - 2;
    var ancestor = candidate.parentNode;
    while (index >= 0 && ancestor) {
      if (matchesSimple(ancestor, parts[index])) index--;
      ancestor = ancestor.parentNode;
    }
    if (index < 0 && out.indexOf(candidate) < 0) out.push(candidate);
  });
  return all ? out : (out[0] || null);
}

var VOID_TAGS = {
  AREA: true, BASE: true, BR: true, COL: true, EMBED: true, HR: true, IMG: true,
  INPUT: true, LINK: true, META: true, OPTION: true, PARAM: true, SOURCE: true,
  TRACK: true, WBR: true,
};

function applyParsedAttrs(node, attrText) {
  var re = /([a-zA-Z_:][\w:.-]*)="([^"]*)"/g;
  var match = re.exec(attrText);
  while (match) {
    var name = match[1];
    node._attrs[name] = match[2];
    if (name === "id") node.id = match[2];
    if (name === "class") node.className = match[2];
    if (name === "value") node.value = match[2];
    match = re.exec(attrText);
  }
}

function attrPattern(name) {
  return new RegExp("(^|\\s)" + String(name).replace(/[.*+?^${}()|[\]\\]/g, "\\$&") + "=\"[^\"]*\"");
}

function escapeAttr(value) {
  return String(value)
    .replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;")
    .replace(/"/g, "&quot;");
}

function mergeAttr(raw, name, value) {
  var next = name + '="' + escapeAttr(value) + '"';
  var pattern = attrPattern(name);
  if (pattern.test(raw)) return raw.replace(pattern, function (match, lead) { return lead + next; });
  return raw ? raw + " " + next : next;
}

function serializeNode(node) {
  if (node.tagName === "#TEXT") return node._text;
  var attrs = node._rawAttrs ? " " + String(node._rawAttrs).trim() : "";
  var tag = String(node.tagName).toLowerCase();
  var open = "<" + tag + attrs + ">";
  if (VOID_TAGS[node.tagName]) return open;
  var inner = node.children.length
    ? node.children.map(serializeNode).join("")
    : escapeText(node._text);
  return open + inner + "</" + tag + ">";
}

function parseChildren(node, html) {
  node.children = [];
  node._text = "";
  var source = String(html == null ? "" : html);
  var stack = [node];
  var re = /<!--[\s\S]*?-->|<\/([a-zA-Z][\w-]*)\s*>|<([a-zA-Z][\w-]*)((?:\s+[^<>]*?)?)\/?>|([^<]+)/g;
  var match = re.exec(source);
  while (match) {
    if (match[1]) {
      var closing = match[1].toUpperCase();
      for (var i = stack.length - 1; i > 0; i--) {
        if (stack[i].tagName === closing) { stack.length = i; break; }
      }
    } else if (match[2]) {
      var child = new FakeNode(match[2], node._ownerDoc);
      child._rawAttrs = match[3] || "";
      applyParsedAttrs(child, child._rawAttrs);
      var parent = stack[stack.length - 1];
      child.parentNode = parent;
      parent.children.push(child);
      if (!VOID_TAGS[child.tagName] && !/\/\s*>$/.test(match[0])) stack.push(child);
    } else if (match[4] && match[4].length) {
      var textNode = new FakeNode("#text", node._ownerDoc);
      textNode._text = match[4];
      var textParent = stack[stack.length - 1];
      textNode.parentNode = textParent;
      textParent.children.push(textNode);
    }
    match = re.exec(source);
  }
}

function FakeNode(tag, ownerDoc) {
  this.tagName = String(tag || "").toUpperCase();
  this.nodeType = this.tagName === "#TEXT" ? 3 : 1;
  this.children = [];
  this.parentNode = null;
  this._attrs = {};
  this._classes = [];
  this._text = "";
  this._html = "";
  this._rawAttrs = "";
  this.listeners = {};
  this.value = "";
  this.id = "";
  this.hidden = false;
  this.clientWidth = 0;
  this.scrollTop = 0;
  this.scrollLeft = 0;
  this.focusCalls = 0;
  this.scrollIntoViewCalls = 0;
  this.selectionRange = null;
  this.rect = { top: 0, bottom: 0, left: 0, right: 0, width: 0, height: 0 };
  this._ownerDoc = ownerDoc || null;
  var self = this;
  this.style = {
    setProperty: function (name, value) { this[name] = String(value); },
    getPropertyValue: function (name) {
      return Object.prototype.hasOwnProperty.call(this, name) ? this[name] : "";
    },
  };
  this.dataset = new Proxy({}, {
    set: function (target, prop, value) {
      target[prop] = value;
      self._attrs["data-" + String(prop)] = String(value);
      return true;
    },
  });
  this.classList = {
    add: function (name) { if (self._classes.indexOf(name) < 0) self._classes.push(name); },
    remove: function (name) {
      var index = self._classes.indexOf(name);
      if (index >= 0) self._classes.splice(index, 1);
    },
    contains: function (name) { return self._classes.indexOf(name) >= 0; },
    toggle: function (name, force) {
      var present = self._classes.indexOf(name) >= 0;
      var next = force === undefined ? !present : !!force;
      if (next && !present) self._classes.push(name);
      if (!next && present) self._classes.splice(self._classes.indexOf(name), 1);
      return next;
    },
  };
}

Object.defineProperty(FakeNode.prototype, "className", {
  get: function () { return this._classes.join(" "); },
  set: function (value) {
    this._classes = String(value || "").split(/\s+/).filter(function (name) { return !!name; });
  },
});

Object.defineProperty(FakeNode.prototype, "textContent", {
  get: function () {
    if (!this.children.length) return this._text;
    return this.children.map(function (child) { return child.textContent; }).join("");
  },
  set: function (value) {
    this.children = [];
    this._html = "";
    this._text = value == null ? "" : String(value);
  },
});

Object.defineProperty(FakeNode.prototype, "innerHTML", {
  get: function () {
    // Serialize the live tree, never a stale snapshot: a delegated re-render
    // that only rewrites an inner container must stay visible to assertions
    // (and to the module itself) on the stable root.
    if (this.children.length) return this.children.map(serializeNode).join("");
    if (this._html) return this._html;
    return escapeText(this._text);
  },
  set: function (value) {
    this._text = "";
    this._html = String(value == null ? "" : value);
    parseChildren(this, this._html);
  },
});

Object.defineProperty(FakeNode.prototype, "firstChild", {
  get: function () { return this.children.length ? this.children[0] : null; },
});

FakeNode.prototype.appendChild = function (child) {
  child.parentNode = this;
  this.children.push(child);
  return child;
};

FakeNode.prototype.insertBefore = function (child, ref) {
  child.parentNode = this;
  var index = ref ? this.children.indexOf(ref) : -1;
  if (index < 0) this.children.push(child);
  else this.children.splice(index, 0, child);
  return child;
};

FakeNode.prototype.removeChild = function (child) {
  var index = this.children.indexOf(child);
  if (index >= 0) this.children.splice(index, 1);
  child.parentNode = null;
  return child;
};

FakeNode.prototype.remove = function () {
  if (this.parentNode) this.parentNode.removeChild(this);
};

FakeNode.prototype.setAttribute = function (name, value) {
  this._attrs[name] = String(value);
  this._rawAttrs = mergeAttr(this._rawAttrs, name, value);
  if (name === "class") this.className = value;
  if (name === "id") this.id = String(value);
};

FakeNode.prototype.getAttribute = function (name) {
  return hasAttr(this, name) ? this._attrs[name] : null;
};
FakeNode.prototype.removeAttribute = function (name) {
  delete this._attrs[name];
  if (this._rawAttrs) delete this._rawAttrs[name];
  if (name === "class") this.className = "";
};
FakeNode.prototype.hasAttribute = function (name) { return hasAttr(this, name); };

FakeNode.prototype.addEventListener = function (type, fn) {
  (this.listeners[type] || (this.listeners[type] = [])).push(fn);
};
FakeNode.prototype.removeEventListener = function (type, fn) {
  var list = this.listeners[type] || [];
  var index = list.indexOf(fn);
  if (index >= 0) list.splice(index, 1);
};
FakeNode.prototype.dispatchEvent = function (event) {
  // Real DOM events bubble from the target to the document. Delegated
  // handlers on a stable ancestor (e.g. the command palette root) only work
  // if the fixture does the same, so walk the parent chain and finish at the
  // owner document (its own listeners are dispatched there).
  if (event.target == null) event.target = this;
  var node = this;
  while (node) {
    (node.listeners[event.type] || []).slice().forEach(function (fn) { fn(event); });
    if (node._isDocumentBody && node._ownerDoc) {
      node._ownerDoc.dispatchEvent(event);
      break;
    }
    node = node.parentNode;
  }
  return true;
};
FakeNode.prototype.contains = function (node) {
  var found = false;
  walk(this, function (candidate) { if (candidate === node) found = true; });
  return found;
};
FakeNode.prototype.querySelector = function (selector) { return find(this, selector, false); };
FakeNode.prototype.querySelectorAll = function (selector) { return find(this, selector, true); };
FakeNode.prototype.closest = function (selector) {
  var node = this;
  while (node) {
    if (matchesSimple(node, selector)) return node;
    node = node.parentNode;
  }
  return null;
};
FakeNode.prototype.focus = function () {
  this.focusCalls++;
  if (this._ownerDoc) this._ownerDoc.activeElement = this;
  return this;
};
FakeNode.prototype.getBoundingClientRect = function () { return this.rect; };
FakeNode.prototype.setSelectionRange = function (start, end) {
  this.selectionRange = { start: start, end: end };
};
FakeNode.prototype.scrollIntoView = function (options) {
  this.scrollIntoViewCalls++;
  this.lastScrollOptions = options || null;
};

function makeDocument() {
  var doc = {
    readyState: "complete",
    activeElement: null,
    _nodes: {},
    _listeners: {},
    createElement: function (tag) { return new FakeNode(tag, doc); },
    createTextNode: function (value) {
      var node = new FakeNode("#text", doc);
      node._text = String(value);
      return node;
    },
    getElementById: function (id) {
      if (Object.prototype.hasOwnProperty.call(doc._nodes, id)) return doc._nodes[id];
      var found = null;
      walk(doc.body, function (candidate) {
        if (!found && candidate.id === id) found = candidate;
      });
      return found;
    },
    querySelector: function (selector) { return find(doc.body, selector, false); },
    querySelectorAll: function (selector) { return find(doc.body, selector, true); },
    addEventListener: function (type, fn) {
      (doc._listeners[type] || (doc._listeners[type] = [])).push(fn);
    },
    removeEventListener: function (type, fn) {
      var list = doc._listeners[type] || [];
      var index = list.indexOf(fn);
      if (index >= 0) list.splice(index, 1);
    },
    dispatchEvent: function (event) {
      (doc._listeners[event.type] || []).slice().forEach(function (fn) { fn(event); });
      return true;
    },
  };
  doc.body = new FakeNode("body", doc);
  doc.body._isDocumentBody = true;
  doc.documentElement = new FakeNode("html", doc);
  doc.head = new FakeNode("head", doc);
  return doc;
}

function el(tag, attrs) {
  var node = new FakeNode(tag, null);
  Object.keys(attrs || {}).forEach(function (name) {
    if (name === "class") node.className = attrs[name];
    else node.setAttribute(name, attrs[name]);
  });
  return node;
}

module.exports = { FakeNode, makeDocument, el, walk, escapeText, find };
