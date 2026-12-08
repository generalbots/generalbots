"use strict";
/* Minimal DOM used by webtest-assistant-drive-attach.js (#3290).
   Big enough to mount the real composer and the real Drive picker: element tree,
   class queries, listeners, focus, `innerHTML` parsing for the picker's fixed
   overlay markup. No layout, no rendering, no timers. */

function El(tag) {
  this.nodeType = 1;
  this.tagName = String(tag || "div").toUpperCase();
  this.className = "";
  this.id = "";
  this.hidden = false;
  this.disabled = false;
  this.tabIndex = 0;
  this.style = {};
  this.attributes = {};
  this.listeners = {};
  this.childNodes = [];
  this.value = "";
  this.textContent = "";
}

El.prototype.appendChild = function (child) {
  this.childNodes.push(child);
  child.parentNode = this;
  if (!child.ownerDocument) child.ownerDocument = this.ownerDocument;
  return child;
};
El.prototype.remove = function () {
  if (!this.parentNode) return;
  var at = this.parentNode.childNodes.indexOf(this);
  if (at >= 0) this.parentNode.childNodes.splice(at, 1);
  this.parentNode = null;
};
El.prototype.setAttribute = function (name, value) { this.attributes[name] = String(value); };
El.prototype.getAttribute = function (name) {
  return Object.prototype.hasOwnProperty.call(this.attributes, name) ? this.attributes[name] : null;
};
El.prototype.hasAttribute = function (name) {
  return Object.prototype.hasOwnProperty.call(this.attributes, name);
};
El.prototype.addEventListener = function (type, handler) {
  (this.listeners[type] = this.listeners[type] || []).push(handler);
};
El.prototype.fire = function (type, event) {
  var list = this.listeners[type] || [];
  if (!list.length) {
    throw new Error("nothing listens to " + type + " on " + (this.className || this.tagName));
  }
  for (var i = 0; i < list.length; i++) list[i].call(this, event || { preventDefault: function () {} });
};
El.prototype.focus = function () { if (this.ownerDocument) this.ownerDocument.activeElement = this; };
El.prototype.contains = function (node) {
  var found = false;
  (function walk(current) {
    if (found || !current) return;
    if (current === node) { found = true; return; }
    (current.childNodes || []).forEach(walk);
  })(this);
  return found;
};

Object.defineProperty(El.prototype, "classList", {
  get: function () {
    var node = this;
    function has(name) { return node.className.split(/\s+/).indexOf(name) >= 0; }
    return {
      contains: has,
      add: function (name) { if (!has(name)) node.className = (node.className + " " + name).trim(); },
      remove: function (name) {
        node.className = node.className.split(/\s+/).filter(function (part) {
          return part !== name;
        }).join(" ");
      }
    };
  }
});

function matches(node, selector) {
  if (!node || node.nodeType !== 1) return false;
  var target = String(selector).trim().split(/\s+/).pop();
  if (target.charAt(0) === ".") return node.classList.contains(target.slice(1));
  return node.tagName === target.toUpperCase();
}

El.prototype.querySelectorAll = function (selector) {
  var out = [];
  (function walk(node) {
    (node.childNodes || []).forEach(function (child) {
      if (matches(child, selector)) out.push(child);
      walk(child);
    });
  })(this);
  return out;
};
El.prototype.querySelector = function (selector) {
  var all = this.querySelectorAll(selector);
  return all.length ? all[0] : null;
};

/* The picker builds its overlay from one fixed markup string; this parses just
   that shape (tags with class/role/aria attributes, self-closed inputs). */
function parseInto(root, html) {
  var stack = [root];
  var re = /<(input|br)([^>]*)\/>|<\/?([a-zA-Z]+)([^>]*)>/g;
  var match;
  while ((match = re.exec(String(html))) !== null) {
    var selfClosing = !!match[1];
    var name = selfClosing ? match[1] : match[3];
    if (!name) continue;
    if (!selfClosing && match[0].charAt(1) === "/") {
      if (stack.length > 1) stack.pop();
      continue;
    }
    var raw = selfClosing ? match[2] : match[4];
    var node = new El(name);
    var attrRe = /([-\w:]+)="([^"]*)"/g;
    var attr;
    while ((attr = attrRe.exec(raw)) !== null) {
      if (attr[1] === "class") node.className = attr[2];
      else node.setAttribute(attr[1], attr[2]);
    }
    stack[stack.length - 1].appendChild(node);
    if (!selfClosing) stack.push(node);
  }
  return root;
}

Object.defineProperty(El.prototype, "innerHTML", {
  get: function () { return this._html || ""; },
  set: function (value) {
    this._html = String(value);
    this.childNodes = [];
    if (this._html.indexOf("<") === 0) parseInto(this, this._html);
  }
});

function makeDocument() {
  var body = new El("body");
  var head = new El("head");
  var doc = {
    readyState: "complete",
    activeElement: null,
    body: body,
    head: head,
    listeners: {},
    createElement: function (tag) {
      var node = new El(tag);
      node.ownerDocument = doc;
      return node;
    },
    getElementById: function (id) {
      var all = head.childNodes.concat(body.childNodes);
      for (var i = 0; i < all.length; i++) if (all[i].id === id) return all[i];
      return null;
    },
    querySelector: function (selector) {
      var found = body.querySelector(selector) || head.querySelector(selector);
      return found && matches(found, selector) ? found : null;
    },
    querySelectorAll: function (selector) {
      return body.querySelectorAll(selector).concat(head.querySelectorAll(selector));
    },
    addEventListener: function (type, handler) {
      (doc.listeners[type] = doc.listeners[type] || []).push(handler);
    },
    removeEventListener: function (type, handler) {
      doc.listeners[type] = (doc.listeners[type] || []).filter(function (h) { return h !== handler; });
    }
  };
  body.ownerDocument = doc;
  head.ownerDocument = doc;
  return doc;
}

function make(tag, props) {
  var node = new El(tag);
  Object.keys(props || {}).forEach(function (key) { node[key] = props[key]; });
  return node;
}

/* Install a node in the document body so `getElementById` can find it. */
function attach(doc, tag, props) {
  var node = make(tag, props);
  doc.body.appendChild(node);
  return node;
}

module.exports = {
  El: El,
  make: make,
  attach: attach,
  makeDocument: makeDocument
};
