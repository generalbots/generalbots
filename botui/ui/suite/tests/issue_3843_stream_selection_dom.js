#!/usr/bin/env node
"use strict";

/* Small DOM used by #3843: nodes, innerHTML parsing, Range/Selection.
   Only the subset the streaming reconciler exercises. */

function escapeHtml(value) {
  return String(value == null ? "" : value)
    .replace(/&/g, "&amp;")
    .replace(/</g, "&lt;")
    .replace(/>/g, "&gt;")
    .replace(/"/g, "&quot;");
}
function decodeEntities(value) {
  return String(value)
    .replace(/&lt;/g, "<")
    .replace(/&gt;/g, ">")
    .replace(/&quot;/g, '"')
    .replace(/&#39;/g, "'")
    .replace(/&amp;/g, "&");
}
function GNode(doc, tag, nodeType) {
  var node = this;
  this.ownerDocument = doc;
  this.nodeType = nodeType || 1;
  this.nodeName = nodeType === 1 ? String(tag || "div").toUpperCase() :
    (nodeType === 3 ? "#text" : (nodeType === 9 ? "#document" : "#document-fragment"));
  this.tagName = nodeType === 1 ? this.nodeName : null;
  this.parentNode = null;
  this.childNodes = [];
  this._listeners = {};
  this._nodeValue = nodeType === 3 ? "" : null;
  this._attrs = {};
  this._classes = {};
  this.id = "";
  this.dataset = {};
  this.style = {};
  this.classList = {
    contains: function (name) { return !!node._classes[name]; },
    add: function (name) { node._classes[name] = true; node._syncClass(); },
    remove: function (name) { delete node._classes[name]; node._syncClass(); },
    toggle: function (name) {
      if (node._classes[name]) { delete node._classes[name]; node._syncClass(); return false; }
      node._classes[name] = true; node._syncClass(); return true;
    },
  };
}
GNode.prototype._syncClass = function () {
  var value = Object.keys(this._classes).join(" ");
  if (value) this._attrs["class"] = value;
  else delete this._attrs["class"];
};
Object.defineProperty(GNode.prototype, "className", {
  get: function () { return Object.keys(this._classes).join(" "); },
  set: function (value) {
    var node = this;
    this._classes = {};
    String(value == null ? "" : value).split(/\s+/).forEach(function (name) {
      if (name) node._classes[name] = true;
    });
    this._syncClass();
  },
});
Object.defineProperty(GNode.prototype, "nodeValue", {
  get: function () { return this._nodeValue; },
  set: function (value) { this._nodeValue = String(value == null ? "" : value); },
});
Object.defineProperty(GNode.prototype, "textContent", {
  get: function () {
    if (this.nodeType === 3) return this._nodeValue;
    return this.childNodes.map(function (child) { return child.textContent; }).join("");
  },
  set: function (value) {
    while (this.childNodes.length) this.removeChild(this.childNodes[0]);
    if (this.nodeType === 3) this._nodeValue = String(value == null ? "" : value);
    else if (value !== "" && value != null) this.appendChild(this.ownerDocument.createTextNode(String(value)));
  },
});
Object.defineProperty(GNode.prototype, "isConnected", {
  get: function () {
    var walk = this;
    while (walk) {
      if (walk.nodeType === 9) return true;
      walk = walk.parentNode;
    }
    return false;
  },
});
Object.defineProperty(GNode.prototype, "firstChild", {
  get: function () { return this.childNodes.length ? this.childNodes[0] : null; },
});
Object.defineProperty(GNode.prototype, "lastChild", {
  get: function () { return this.childNodes.length ? this.childNodes[this.childNodes.length - 1] : null; },
});
GNode.prototype._index = function () {
  return this.parentNode ? this.parentNode.childNodes.indexOf(this) : -1;
};
Object.defineProperty(GNode.prototype, "nextSibling", {
  get: function () {
    var at = this._index();
    if (at < 0 || !this.parentNode) return null;
    return this.parentNode.childNodes[at + 1] || null;
  },
});
GNode.prototype.appendChild = function (child) {
  if (child.parentNode) child.parentNode.removeChild(child);
  child.parentNode = this;
  this.childNodes.push(child);
  return child;
};
GNode.prototype.insertBefore = function (child, before) {
  if (!before) return this.appendChild(child);
  if (child.parentNode) child.parentNode.removeChild(child);
  var at = this.childNodes.indexOf(before);
  child.parentNode = this;
  if (at < 0) this.childNodes.push(child);
  else this.childNodes.splice(at, 0, child);
  return child;
};
GNode.prototype.removeChild = function (child) {
  var at = this.childNodes.indexOf(child);
  if (at < 0) return child;
  this.childNodes.splice(at, 1);
  child.parentNode = null;
  this.ownerDocument._selectionDetached(child);
  return child;
};
GNode.prototype.replaceChild = function (fresh, old) {
  var at = this.childNodes.indexOf(old);
  if (at < 0) return old;
  this.childNodes[at] = fresh;
  fresh.parentNode = this;
  old.parentNode = null;
  this.ownerDocument._selectionDetached(old);
  return old;
};
GNode.prototype.remove = function () {
  if (this.parentNode) this.parentNode.removeChild(this);
};
GNode.prototype.contains = function (other) {
  var walk = other;
  while (walk) {
    if (walk === this) return true;
    walk = walk.parentNode;
  }
  return false;
};
GNode.prototype.setAttribute = function (name, value) {
  var text = String(value == null ? "" : value);
  this._attrs[name] = text;
  if (name === "id") this.id = text;
  if (name === "class") this.className = text;
  if (/^data-/.test(name)) this.dataset[name.slice(5).replace(/-([a-z])/g, function (m, c) { return c.toUpperCase(); })] = text;
};
GNode.prototype.getAttribute = function (name) {
  return Object.prototype.hasOwnProperty.call(this._attrs, name) ? this._attrs[name] : null;
};
GNode.prototype.hasAttribute = function (name) {
  return Object.prototype.hasOwnProperty.call(this._attrs, name);
};
GNode.prototype.removeAttribute = function (name) {
  delete this._attrs[name];
  if (name === "id") this.id = "";
  if (name === "class") { this._classes = {}; this.className = ""; }
};
GNode.prototype.addEventListener = function (type, fn, options) {
  if (!fn) return;
  var capture = typeof options === "boolean" ? options : !!(options && options.capture);
  var list = this._listeners[type] || (this._listeners[type] = []);
  if (!list.some(function (entry) { return entry.fn === fn && entry.capture === capture; })) {
    list.push({ fn: fn, capture: capture });
  }
};
GNode.prototype.removeEventListener = function (type, fn, options) {
  var capture = typeof options === "boolean" ? options : !!(options && options.capture);
  var list = this._listeners[type];
  if (!list) return;
  this._listeners[type] = list.filter(function (entry) {
    return !(entry.fn === fn && entry.capture === capture);
  });
};
function eventPath(node) {
  var path = [];
  var walk = node;
  while (walk) {
    path.push(walk);
    walk = walk.parentNode;
  }
  return path;
}
function runListeners(node, event, capture) {
  var list = node && node._listeners && node._listeners[event.type];
  if (!list) return;
  var snapshot = list.slice();
  for (var i = 0; i < snapshot.length; i++) {
    if (snapshot[i].capture !== capture) continue;
    if (event._immediateStopped) break;
    snapshot[i].fn.call(node, event);
  }
}
GNode.prototype.dispatchEvent = function (event) {
  if (!event || !event.type) return true;
  if (!event.target) event.target = this;
  if (!event.preventDefault) event.preventDefault = function () { event.defaultPrevented = true; };
  if (!event.stopPropagation) event.stopPropagation = function () { event._propagationStopped = true; };
  if (!event.stopImmediatePropagation) {
    event.stopImmediatePropagation = function () {
      event._propagationStopped = true;
      event._immediateStopped = true;
    };
  }
  var path = eventPath(this);
  for (var i = path.length - 1; i > 0 && !event._propagationStopped; i--) {
    runListeners(path[i], event, true);
  }
  if (!event._propagationStopped) runListeners(this, event, true);
  if (!event._propagationStopped) runListeners(this, event, false);
  if (event.bubbles !== false) {
    for (var j = 1; j < path.length && !event._propagationStopped; j++) {
      runListeners(path[j], event, false);
    }
  }
  return !event.defaultPrevented;
};
GNode.prototype.closest = function (selector) {
  var walk = this;
  while (walk && walk.nodeType === 1) {
    if (matchesSimple(walk, selector)) return walk;
    walk = walk.parentNode;
  }
  return null;
};
GNode.prototype.matches = function (selector) {
  return this.nodeType === 1 && matchesSimple(this, selector);
};
GNode.prototype.focus = function () {
  this.ownerDocument.activeElement = this;
};
GNode.prototype.blur = function () {
  if (this.ownerDocument.activeElement === this) this.ownerDocument.activeElement = this.ownerDocument.body;
};
GNode.prototype.click = function () {
  return this.dispatchEvent({
    type: "click",
    bubbles: true,
    cancelable: true,
    target: this,
    defaultPrevented: false,
  });
};
Object.defineProperty(GNode.prototype, "hidden", {
  get: function () { return this.hasAttribute("hidden"); },
  set: function (value) {
    if (value) this.setAttribute("hidden", "");
    else this.removeAttribute("hidden");
  },
});
function serialize(node) {
  if (node.nodeType === 3) return escapeHtml(node._nodeValue);
  if (node.nodeType !== 1) {
    return node.childNodes.map(serialize).join("");
  }
  var attrs = "";
  Object.keys(node._attrs).forEach(function (name) {
    attrs += " " + name + '="' + escapeHtml(node._attrs[name]) + '"';
  });
  return "<" + node.tagName.toLowerCase() + attrs + ">" +
    node.childNodes.map(serialize).join("") + "</" + node.tagName.toLowerCase() + ">";
}
Object.defineProperty(GNode.prototype, "innerHTML", {
  get: function () { return this.childNodes.map(serialize).join(""); },
  set: function (value) {
    while (this.childNodes.length) this.removeChild(this.childNodes[0]);
    var fragment = this.ownerDocument._parse(String(value == null ? "" : value));
    while (fragment.childNodes.length) this.appendChild(fragment.childNodes[0]);
  },
});
Object.defineProperty(GNode.prototype, "outerHTML", {
  get: function () { return serialize(this); },
});
function descendants(root, out) {
  (root.childNodes || []).forEach(function (child) {
    out.push(child);
    descendants(child, out);
  });
  return out;
}
function matchesSimple(node, selector) {
  var text = selector.trim();
  var bracket = text.indexOf("[");
  var head = bracket < 0 ? text : text.slice(0, bracket);
  if (head.charAt(0) === ".") {
    if (!node.classList || !node.classList.contains(head.slice(1))) return false;
  } else if (head.charAt(0) === "#") {
    if (node.id !== head.slice(1)) return false;
  } else if (head && node.tagName && node.tagName.toLowerCase() !== head.toLowerCase()) {
    return false;
  }
  if (bracket >= 0) {
    var attr = /^\[([\w-]+)(?:=['"]?([^'"\]]*)['"]?)?\]$/.exec(text.slice(bracket));
    if (!attr) return false;
    if (!node.hasAttribute(attr[1])) return false;
    if (attr[2] !== undefined && node.getAttribute(attr[1]) !== attr[2]) return false;
  }
  return true;
}
GNode.prototype.querySelectorAll = function (selector) {
  return descendants(this, []).filter(function (node) {
    return node.nodeType === 1 && matchesSimple(node, selector);
  });
};
GNode.prototype.querySelector = function (selector) {
  return this.querySelectorAll(selector)[0] || null;
};

function GRange(doc) {
  this.ownerDocument = doc;
  this.startContainer = null;
  this.startOffset = 0;
  this.endContainer = null;
  this.endOffset = 0;
  this.collapsed = true;
}
GRange.prototype.selectNodeContents = function (node) {
  this.startContainer = node;
  this.endContainer = node;
  this.startOffset = 0;
  this.endOffset = node.nodeType === 3 ? node._nodeValue.length : node.childNodes.length;
  this.collapsed = this.startOffset === this.endOffset;
};
GRange.prototype.setStart = function (node, offset) {
  this.startContainer = node;
  this.startOffset = offset;
  this.collapsed = this.startContainer === this.endContainer && this.startOffset === this.endOffset;
};
GRange.prototype.setEnd = function (node, offset) {
  this.endContainer = node;
  this.endOffset = offset;
  this.collapsed = this.startContainer === this.endContainer && this.startOffset === this.endOffset;
};
GRange.prototype.collapse = function (toStart) {
  if (toStart) {
    this.endContainer = this.startContainer;
    this.endOffset = this.startOffset;
  } else {
    this.startContainer = this.endContainer;
    this.startOffset = this.endOffset;
  }
  this.collapsed = true;
};

function GSelection(doc) {
  this.ownerDocument = doc;
  this._range = null;
}
Object.defineProperty(GSelection.prototype, "rangeCount", {
  get: function () { return this._range ? 1 : 0; },
});
GSelection.prototype.getRangeAt = function () { return this._range; };
GSelection.prototype.removeAllRanges = function () { this._range = null; };
GSelection.prototype.addRange = function (range) { this._range = range; };
GSelection.prototype.toString = function () {
  var range = this._range;
  if (!range || !range.startContainer || !range.endContainer) return "";
  if (range.startContainer === range.endContainer) {
    var node = range.startContainer;
    if (node.nodeType === 3) return node._nodeValue.slice(range.startOffset, range.endOffset);
    var out = "";
    for (var i = range.startOffset; i < range.endOffset && i < node.childNodes.length; i++) {
      out += node.childNodes[i].textContent;
    }
    return out;
  }
  return (range.startContainer.textContent || "") + (range.endContainer.textContent || "");
};

function GDocument() {
  var doc = this;
  this.nodeType = 9;
  this.body = new GNode(this, "body");
  this.documentElement = new GNode(this, "html");
  this.documentElement.parentNode = this;
  this.documentElement.appendChild(this.body);
  this.activeElement = this.body;
  this._listeners = {};
  this._selection = new GSelection(this);
}
GDocument.prototype.addEventListener = function (type, fn, options) {
  if (!fn) return;
  var capture = typeof options === "boolean" ? options : !!(options && options.capture);
  var list = this._listeners[type] || (this._listeners[type] = []);
  if (!list.some(function (entry) { return entry.fn === fn && entry.capture === capture; })) {
    list.push({ fn: fn, capture: capture });
  }
};
GDocument.prototype.removeEventListener = function (type, fn, options) {
  var capture = typeof options === "boolean" ? options : !!(options && options.capture);
  var list = this._listeners[type];
  if (!list) return;
  this._listeners[type] = list.filter(function (entry) {
    return !(entry.fn === fn && entry.capture === capture);
  });
};
GDocument.prototype.dispatchEvent = function (event) {
  if (!event || !event.type) return true;
  if (!event.target) event.target = this;
  if (!event.preventDefault) event.preventDefault = function () { event.defaultPrevented = true; };
  if (!event.stopPropagation) event.stopPropagation = function () { event._propagationStopped = true; };
  if (!event.stopImmediatePropagation) {
    event.stopImmediatePropagation = function () {
      event._propagationStopped = true;
      event._immediateStopped = true;
    };
  }
  runListeners(this, event, true);
  runListeners(this, event, false);
  return !event.defaultPrevented;
};
GDocument.prototype.createElement = function (tag) { return new GNode(this, tag, 1); };
GDocument.prototype.querySelectorAll = function (selector) {
  return descendants(this.documentElement, []).filter(function (node) {
    return node.nodeType === 1 && matchesSimple(node, selector);
  });
};
GDocument.prototype.querySelector = function (selector) {
  return this.querySelectorAll(selector)[0] || null;
};
GDocument.prototype.createTextNode = function (value) {
  var node = new GNode(this, "#text", 3);
  node.nodeValue = value;
  return node;
};
GDocument.prototype.createRange = function () { return new GRange(this); };
GDocument.prototype.getSelection = function () { return this._selection; };
GDocument.prototype._selectionDetached = function (node) {
  var range = this._selection._range;
  if (!range) return;
  if (node.contains(range.startContainer) || node.contains(range.endContainer)) {
    this._selection._range = null;
  }
};
GDocument.prototype.getElementById = function (id) {
  var all = descendants(this.documentElement, []);
  for (var i = 0; i < all.length; i++) {
    if (all[i].id === id) return all[i];
  }
  return null;
};
GDocument.prototype._applyAttrs = function (node, text) {
  var re = /([\w:-]+)(?:\s*=\s*(?:"([^"]*)"|'([^']*)'|([^\s"'<>]+)))?/g;
  var match;
  while ((match = re.exec(text || "")) !== null) {
    var value = match[2] !== undefined ? match[2] :
      (match[3] !== undefined ? match[3] : (match[4] !== undefined ? match[4] : ""));
    node.setAttribute(match[1], decodeEntities(value));
  }
};
GDocument.prototype._parse = function (html) {
  var root = new GNode(this, "#fragment", 11);
  var stack = [root];
  var re = /<!--[\s\S]*?-->|<\/([a-zA-Z][\w:-]*)\s*>|<([a-zA-Z][\w:-]*)((?:\s+[^>]*?)?)\s*\/?>|([^<]+)/g;
  var match;
  while ((match = re.exec(String(html))) !== null) {
    if (match[0].indexOf("<!--") === 0) continue;
    if (match[1]) {
      var closing = match[1].toLowerCase();
      for (var i = stack.length - 1; i > 0; i--) {
        if (stack[i].tagName && stack[i].tagName.toLowerCase() === closing) {
          stack.length = i;
          break;
        }
      }
      continue;
    }
    if (match[2]) {
      var element = this.createElement(match[2]);
      this._applyAttrs(element, match[3] || "");
      stack[stack.length - 1].appendChild(element);
      var selfClosing = /\/>$/.test(match[0]) || /^(br|hr|img|input|meta|link|source)$/i.test(match[2]);
      if (!selfClosing) stack.push(element);
      continue;
    }
    if (match[4] && match[4].length) {
      stack[stack.length - 1].appendChild(this.createTextNode(decodeEntities(match[4])));
    }
  }
  return root;
};

module.exports = { GDocument: GDocument, escapeHtml: escapeHtml };
