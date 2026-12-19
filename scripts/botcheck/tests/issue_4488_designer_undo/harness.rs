//! Minimal DOM harness for the shipped Designer modules (issue #4488).

pub const HARNESS_JS: &str = r##"
globalThis.window = globalThis;
globalThis.gbLog = { debug: function () {} };
globalThis.gbLogError = function () {};
globalThis.gbT = function (key, fallback) { return fallback || key; };
globalThis.console = { warn: function () {}, error: function () {}, log: function () {} };
globalThis.URLSearchParams = globalThis.URLSearchParams || function () {
  return { get: function () { return null; } };
};
globalThis.fetch = function () { return Promise.resolve({ ok: false, status: 404 }); };

var elementsById = {};
var documentListeners = {};

function decodeHtml(value) {
  return String(value).replace(/&quot;/g, '"').replace(/&amp;/g, '&')
    .replace(/&lt;/g, '<').replace(/&gt;/g, '>');
}

function parseAttrs(text) {
  var attrs = {};
  var re = /([a-zA-Z_:][\w:.-]*)(?:\s*=\s*(?:"([^"]*)"|'([^']*)'|([^\s>]+)))?/g;
  var match;
  while ((match = re.exec(text))) {
    var name = match[1].toLowerCase();
    var value = match[2] !== undefined ? match[2]
      : (match[3] !== undefined ? match[3] : (match[4] !== undefined ? match[4] : ''));
    attrs[name] = decodeHtml(value);
  }
  return attrs;
}

function Element(tagName) {
  var el = this;
  this.tagName = String(tagName || 'div').toUpperCase();
  this._id = '';
  this._className = '';
  this.dataset = {};
  this.style = {};
  this.attributes = {};
  this.value = '';
  this.textContent = '';
  this.checked = false;
  this.disabled = false;
  this.readonly = false;
  this.hidden = false;
  this.offsetWidth = 180;
  this.offsetHeight = 90;
  this.scrollLeft = 0;
  this.scrollTop = 0;
  this.children = [];
  this.parentNode = null;
  this.listeners = {};
  this._innerHTML = '';
  Object.defineProperty(this, 'id', {
    get: function () { return el._id; },
    set: function (value) {
      if (el._id && elementsById[el._id] === el) delete elementsById[el._id];
      el._id = String(value || '');
      if (el._id) elementsById[el._id] = el;
    }
  });
  Object.defineProperty(this, 'className', {
    get: function () { return el._className; },
    set: function (value) { el._className = String(value || ''); }
  });
  Object.defineProperty(this, 'innerHTML', {
    get: function () { return el._innerHTML; },
    set: function (value) {
      el._innerHTML = String(value || '');
      el.clearChildren();
      if (el._innerHTML) parseHtmlInto(el, el._innerHTML);
    }
  });
  this.classList = {
    add: function (name) {
      var names = el.className.split(/\s+/).filter(Boolean);
      if (names.indexOf(name) === -1) names.push(name);
      el.className = names.join(' ');
    },
    remove: function (name) {
      el.className = el.className.split(/\s+/).filter(function (item) {
        return item && item !== name;
      }).join(' ');
    },
    contains: function (name) {
      return el.className.split(/\s+/).indexOf(name) !== -1;
    },
    toggle: function (name, force) {
      var present = this.contains(name);
      var next = force === undefined ? !present : Boolean(force);
      if (next) this.add(name); else this.remove(name);
      return next;
    }
  };
}
Element.prototype.clearChildren = function () {
  this.children.slice().forEach(function (child) { child.detach(); });
  this.children = [];
};
Element.prototype.detach = function () {
  if (this.parentNode) {
    this.parentNode.children = this.parentNode.children.filter(function (child) {
      return child !== this;
    }, this);
    this.parentNode = null;
  }
  if (this.id && elementsById[this.id] === this) delete elementsById[this.id];
  this.children.slice().forEach(function (child) { child.detach(); });
};
Element.prototype.remove = function () { this.detach(); };
Element.prototype.appendChild = function (child) {
  child.parentNode = this;
  this.children.push(child);
  if (child.id) elementsById[child.id] = child;
  return child;
};
Element.prototype.addEventListener = function (type, fn) {
  (this.listeners[type] = this.listeners[type] || []).push(fn);
};
Element.prototype.removeEventListener = function (type, fn) {
  if (!this.listeners[type]) return;
  this.listeners[type] = this.listeners[type].filter(function (item) { return item !== fn; });
};
Element.prototype.trigger = function (type, extra) {
  var event = extra || {};
  event.type = type;
  if (!event.target) event.target = this;
  if (!event.preventDefault) event.preventDefault = function () {};
  if (!event.stopPropagation) event.stopPropagation = function () {};
  (this.listeners[type] || []).slice().forEach(function (fn) { fn.call(this, event); }, this);
  return event;
};
Element.prototype.getBoundingClientRect = function () {
  var left = parseFloat(this.style.left) || 0;
  var top = parseFloat(this.style.top) || 0;
  var width = this.offsetWidth || 10;
  var height = this.offsetHeight || 10;
  return { left: left, top: top, width: width, height: height,
    right: left + width, bottom: top + height };
};
Element.prototype.getAttribute = function (name) { return this.attributes[name]; };
Element.prototype.setAttribute = function (name, value) { this.attributes[name] = String(value); };
Element.prototype.closest = function (selector) {
  var current = this;
  while (current) {
    if (elementMatches(current, selector)) return current;
    current = current.parentNode;
  }
  return null;
};
Element.prototype.focus = function () {};
Element.prototype.click = function () { this.trigger('click'); };
Element.prototype.setPointerCapture = function () {};
Element.prototype.releasePointerCapture = function () {};

function elementMatches(el, selector) {
  selector = selector.trim();
  if (!selector) return false;
  if (selector.indexOf(':not([readonly])') !== -1) {
    if (el.readonly) return false;
    selector = selector.replace(':not([readonly])', '');
  }
  var idMatch = selector.match(/^#([A-Za-z0-9_-]+)$/);
  if (idMatch) return el.id === idMatch[1];
  var attrMatch = selector.match(/^\[([\w-]+)(?:="([^"]*)")?\]$/);
  if (attrMatch) {
    var name = attrMatch[1];
    var expected = attrMatch[2];
    if (name.indexOf('data-') === 0) {
      var key = name.slice(5);
      if (!Object.prototype.hasOwnProperty.call(el.dataset, key)) return false;
      return expected === undefined || el.dataset[key] === expected;
    }
    if (name === 'readonly') return expected === undefined ? el.readonly : String(el.readonly) === expected;
    if (!Object.prototype.hasOwnProperty.call(el.attributes, name)) return false;
    return expected === undefined || el.attributes[name] === expected;
  }
  if (selector.charAt(0) === '.') {
    return selector.slice(1).split('.').every(function (name) {
      return el.classList.contains(name);
    });
  }
  return el.tagName === selector.toUpperCase();
}
Element.prototype.querySelectorAll = function (selector) {
  var selectors = String(selector).split(',').map(function (item) { return item.trim(); });
  var found = [];
  function walk(node) {
    node.children.forEach(function (child) {
      if (selectors.some(function (sel) { return elementMatches(child, sel); })) found.push(child);
      walk(child);
    });
  }
  walk(this);
  return found;
};
Element.prototype.querySelector = function (selector) {
  var parts = String(selector).trim().split(/\s+/);
  if (parts.length > 1) {
    var current = this.querySelector(parts[0]);
    return current ? current.querySelector(parts.slice(1).join(' ')) : null;
  }
  var list = this.querySelectorAll(selector);
  return list.length ? list[0] : null;
};

function createFromTag(tag, attrText, textContent) {
  var attrs = parseAttrs(attrText || '');
  var child = new Element(tag);
  if (attrs.id) child.id = attrs.id;
  if (attrs.class) child.className = attrs.class;
  if (attrs.value !== undefined) child.value = attrs.value;
  if (attrs.type) child.type = attrs.type;
  if (attrs.readonly !== undefined) child.readonly = true;
  if (attrs.checked !== undefined) child.checked = true;
  if (attrs.disabled !== undefined) child.disabled = true;
  Object.keys(attrs).forEach(function (name) {
    if (name.indexOf('data-') === 0) child.dataset[name.slice(5)] = attrs[name];
    child.attributes[name] = attrs[name];
  });
  if (textContent !== undefined) {
    child.textContent = decodeHtml(textContent);
    if (tag === 'textarea') child.value = child.textContent;
  }
  if (tag === 'select') {
    var selected = /<option[^>]*selected[^>]*>([^<]*)<\/option>/i.exec(textContent || '');
    var any = /<option[^>]*>([^<]*)<\/option>/i.exec(textContent || '');
    child.value = decodeHtml((selected || any || ['', ''])[1] || '');
  }
  return child;
}

function parseHtmlInto(parent, html) {
  var match;
  var inputRe = /<input\b([^>]*)>/gi;
  while ((match = inputRe.exec(html))) parent.appendChild(createFromTag('input', match[1], undefined));
  var textareaRe = /<textarea\b([^>]*)>([\s\S]*?)<\/textarea>/gi;
  while ((match = textareaRe.exec(html))) parent.appendChild(createFromTag('textarea', match[1], match[2]));
  var selectRe = /<select\b([^>]*)>([\s\S]*?)<\/select>/gi;
  while ((match = selectRe.exec(html))) parent.appendChild(createFromTag('select', match[1], match[2]));
  var portRe = /<div\b([^>]*class="[^"]*\bnode-port\b[^"]*"[^>]*)>/gi;
  while ((match = portRe.exec(html))) parent.appendChild(createFromTag('div', match[1], undefined));
  var buttonRe = /<button\b([^>]*)>([\s\S]*?)<\/button>/gi;
  while ((match = buttonRe.exec(html))) parent.appendChild(createFromTag('button', match[1], match[2]));
}

globalThis.document = {
  readyState: 'complete',
  currentScript: null,
  body: new Element('body'),
  addEventListener: function (type, fn) {
    (documentListeners[type] = documentListeners[type] || []).push(fn);
  },
  removeEventListener: function (type, fn) {
    if (!documentListeners[type]) return;
    documentListeners[type] = documentListeners[type].filter(function (item) { return item !== fn; });
  },
  getElementById: function (id) { return elementsById[id] || null; },
  querySelector: function (selector) {
    var parts = String(selector).trim().split(/\s+/);
    if (parts.length > 1) {
      var current = document.querySelector(parts[0]);
      return current ? current.querySelector(parts.slice(1).join(' ')) : null;
    }
    var match = parts[0].match(/^#([A-Za-z0-9_-]+)$/);
    return match ? document.getElementById(match[1]) : null;
  },
  querySelectorAll: function () { return []; },
  createElement: function (tag) { return new Element(tag); },
  createTextNode: function (text) { return { textContent: String(text) }; },
  elementFromPoint: function () { return null; }
};

function registerElement(id, tag, props) {
  var el = new Element(tag || 'div');
  el.id = id;
  if (props) Object.keys(props).forEach(function (key) { el[key] = props[key]; });
  return el;
}
registerElement('canvas-inner', 'div', { offsetWidth: 3000, offsetHeight: 2000 });
registerElement('canvas', 'div');
registerElement('connections-layer', 'svg');
registerElement('properties-content', 'div');
registerElement('properties-empty', 'div');
registerElement('node-count', 'span');
registerElement('connection-count', 'span');
registerElement('save-status', 'div');
registerElement('current-filename', 'input', { value: '' });
registerElement('selected-file', 'input', { value: '' });
registerElement('file-name', 'span');
registerElement('nodes-data', 'textarea');
registerElement('connections-data', 'textarea');
registerElement('designer-data', 'form');
registerElement('zoom-value', 'span');
registerElement('context-menu', 'div');
registerElement('magic-panel', 'div');
registerElement('magic-content', 'div');
registerElement('file-list-content', 'div');
registerElement('open-modal', 'div');
"##;
