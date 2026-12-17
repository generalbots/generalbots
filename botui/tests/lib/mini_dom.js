"use strict";

/*
 * Tiny deterministic DOM used by the offline regression tests for the suite
 * UI modules. It is intentionally narrow: just the element, attribute,
 * selector, event and table surface those modules touch. No layout, no CSS,
 * no timers of its own.
 */

const VOID = new Set([
  "area", "base", "br", "col", "embed", "hr", "img", "input", "link", "meta",
  "param", "source", "track", "wbr", "line", "circle", "path", "rect",
  "polyline", "polygon", "stop", "ellipse", "use",
]);

function decode(text) {
  return String(text)
    .replace(/&lt;/g, "<")
    .replace(/&gt;/g, ">")
    .replace(/&quot;/g, '"')
    .replace(/&#39;/g, "'")
    .replace(/&amp;/g, "&");
}

function parseAttributes(raw) {
  const out = {};
  const re = /([^\s=/>]+)(?:\s*=\s*(?:"([^"]*)"|'([^']*)'|([^\s>]+)))?/g;
  let match;
  while ((match = re.exec(raw)) !== null) {
    const name = match[1].toLowerCase();
    if (name === "/" || name === "") continue;
    out[name] = decode(match[2] !== undefined ? match[2] : match[3] !== undefined ? match[3] : match[4] !== undefined ? match[4] : "");
  }
  return out;
}

function parseCompound(part) {
  const compound = { tag: null, id: null, classes: [], attrs: [] };
  let index = 0;
  const tag = /^[a-zA-Z][\w-]*/.exec(part);
  if (tag) {
    compound.tag = tag[0].toLowerCase();
    index = tag[0].length;
  }
  while (index < part.length) {
    const char = part[index];
    if (char === "." || char === "#") {
      const name = /^[.#]([\w-]+)/.exec(part.slice(index));
      if (!name) { index += 1; continue; }
      if (char === ".") compound.classes.push(name[1]);
      else compound.id = name[1];
      index += name[0].length;
      continue;
    }
    if (char === "[") {
      let end = index + 1;
      let quoted = null;
      for (; end < part.length; end += 1) {
        const c = part[end];
        if (quoted) {
          if (c === quoted) quoted = null;
        } else if (c === '"' || c === "'") {
          quoted = c;
        } else if (c === "]") {
          break;
        }
      }
      const body = part.slice(index + 1, end);
      const eq = body.indexOf("=");
      if (eq === -1) {
        compound.attrs.push({ name: body.trim().toLowerCase(), value: undefined });
      } else {
        let value = body.slice(eq + 1).trim();
        if ((value.startsWith('"') && value.endsWith('"')) || (value.startsWith("'") && value.endsWith("'"))) {
          value = value.slice(1, -1);
        }
        compound.attrs.push({ name: body.slice(0, eq).trim().toLowerCase(), value });
      }
      index = end + 1;
      continue;
    }
    index += 1;
  }
  return compound;
}

function parseComplex(selector) {
  const parts = [];
  let buffer = "";
  let depth = 0;
  let quoted = null;
  for (const char of selector.trim()) {
    if (quoted) {
      buffer += char;
      if (char === quoted) quoted = null;
      continue;
    }
    if (char === '"' || char === "'") {
      quoted = char;
      buffer += char;
      continue;
    }
    if (char === "[") depth += 1;
    if (char === "]") depth -= 1;
    if (/\s/.test(char) && depth === 0) {
      if (buffer) { parts.push(parseCompound(buffer)); buffer = ""; }
      continue;
    }
    buffer += char;
  }
  if (buffer) parts.push(parseCompound(buffer));
  return parts;
}

function parseSelector(selector) {
  const groups = [];
  let buffer = "";
  let depth = 0;
  let quoted = null;
  for (const char of String(selector)) {
    if (quoted) {
      buffer += char;
      if (char === quoted) quoted = null;
      continue;
    }
    if (char === '"' || char === "'") { quoted = char; buffer += char; continue; }
    if (char === "[") depth += 1;
    if (char === "]") depth -= 1;
    if (char === "," && depth === 0) { groups.push(parseComplex(buffer)); buffer = ""; continue; }
    buffer += char;
  }
  if (buffer.trim()) groups.push(parseComplex(buffer));
  return groups;
}

function compoundMatches(element, compound) {
  if (compound.tag && element.tagName.toLowerCase() !== compound.tag) return false;
  if (compound.id && element.getAttribute("id") !== compound.id) return false;
  for (const name of compound.classes) {
    if (!element.classList.contains(name)) return false;
  }
  for (const attr of compound.attrs) {
    if (!element.hasAttribute(attr.name)) return false;
    if (attr.value !== undefined && element.getAttribute(attr.name) !== attr.value) return false;
  }
  return true;
}

function complexMatches(element, complex) {
  let index = complex.length - 1;
  if (index < 0 || !compoundMatches(element, complex[index])) return false;
  index -= 1;
  let node = element.parentElement;
  while (index >= 0 && node) {
    if (compoundMatches(node, complex[index])) index -= 1;
    node = node.parentElement;
  }
  return index < 0;
}

function matchesAny(element, selectors) {
  for (const complex of selectors) {
    if (complexMatches(element, complex)) return true;
  }
  return false;
}

class MiniNode {
  constructor(document, tagName) {
    this.ownerDocument = document;
    this.children = [];
    this.parentNode = null;
    this.attributes = Object.create(null);
    this._className = "";
    this._text = null;
    this._listeners = Object.create(null);
    this._rect = { top: 0, bottom: 0, left: 0, right: 0, width: 0, height: 0 };
    this.scrollTop = 0;
    this.scrollHeight = 0;
    this.clientHeight = 0;
    this.value = "";
    this.checked = false;
    this.indeterminate = false;
    this.disabled = false;
    this.hidden = false;
    this.required = false;
    this.tabIndex = -1;
    this.type = "";
    this.nodeType = 1;
    this.tagName = String(tagName).toUpperCase();
    this.style = {
      setProperty(name, value) { this[name] = value; },
      removeProperty(name) { delete this[name]; },
      getPropertyValue(name) { return this[name] || ""; },
    };
    const element = this;
    this._dataset = new Proxy(Object.create(null), {
      get(_target, key) {
        if (typeof key !== "string") return undefined;
        return element.getAttribute("data-" + key.replace(/[A-Z]/g, (c) => "-" + c.toLowerCase())) || undefined;
      },
      set(_target, key, value) {
        element.setAttribute("data-" + key.replace(/[A-Z]/g, (c) => "-" + c.toLowerCase()), value);
        return true;
      },
      deleteProperty(_target, key) {
        element.removeAttribute("data-" + key.replace(/[A-Z]/g, (c) => "-" + c.toLowerCase()));
        return true;
      },
      has(_target, key) {
        return element.hasAttribute("data-" + key.replace(/[A-Z]/g, (c) => "-" + c.toLowerCase()));
      },
      ownKeys() {
        return Object.keys(element.attributes).filter((name) => name.startsWith("data-"));
      },
      getOwnPropertyDescriptor() {
        return { enumerable: true, configurable: true };
      },
    });
    this.classList = {
      add: (...names) => {
        const set = new Set(element._className.split(/\s+/).filter(Boolean));
        names.forEach((name) => set.add(name));
        element._className = Array.from(set).join(" ");
      },
      remove: (...names) => {
        const drop = new Set(names);
        element._className = element._className.split(/\s+/)
          .filter((name) => name && !drop.has(name)).join(" ");
      },
      contains: (name) => element._className.split(/\s+/).includes(name),
      toggle: (name, force) => {
        const on = force === undefined ? !element.classList.contains(name) : !!force;
        if (on) element.classList.add(name);
        else element.classList.remove(name);
        return on;
      },
    };
  }

  get id() { return this.getAttribute("id") || ""; }
  set id(value) { this.setAttribute("id", value); }
  get className() { return this._className; }
  set className(value) { this._className = String(value || ""); }
  get dataset() { return this._dataset; }
  get parentElement() { return this.parentNode && this.parentNode.nodeType === 1 ? this.parentNode : null; }
  get firstChild() { return this.children[0] || null; }
  get lastChild() { return this.children[this.children.length - 1] || null; }
  get childNodes() { return this.children; }
  get nextSibling() {
    if (!this.parentNode) return null;
    const index = this.parentNode.children.indexOf(this);
    return index === -1 ? null : this.parentNode.children[index + 1] || null;
  }
  get nextElementSibling() {
    if (!this.parentNode) return null;
    const index = this.parentNode.children.indexOf(this);
    if (index === -1) return null;
    for (let i = index + 1; i < this.parentNode.children.length; i += 1) {
      if (this.parentNode.children[i].nodeType === 1) return this.parentNode.children[i];
    }
    return null;
  }
  get isConnected() {
    let node = this;
    while (node.parentNode) node = node.parentNode;
    return node === this.ownerDocument || node === this.ownerDocument.documentElement;
  }
  get htmlFor() { return this.getAttribute("for") || ""; }
  set htmlFor(value) { this.setAttribute("for", value); }

  get textContent() {
    if (this._text !== null) return this._text;
    let text = "";
    for (const child of this.children) {
      if (child.nodeType === 3) text += child.nodeValue;
      else text += child.textContent;
    }
    return text;
  }
  set textContent(value) {
    for (const child of this.children) child.parentNode = null;
    this.children = [];
    const text = String(value == null ? "" : value);
    if (text) {
      const node = new MiniNode(this.ownerDocument, "#text");
      node.nodeType = 3;
      node.nodeValue = text;
      node.parentNode = this;
      this.children.push(node);
    }
    this._text = this.children.length ? null : "";
  }

  get innerHTML() {
    return this._innerHTML || this.children.map(serialize).join("");
  }
  set innerHTML(value) {
    const html = String(value == null ? "" : value);
    this._innerHTML = html;
    for (const child of this.children) child.parentNode = null;
    this.children = [];
    this._text = null;
    if (html) parseInto(this, html);
    if (this.children.length) this._innerHTML = null;
  }

  setAttribute(name, value) {
    const key = String(name).toLowerCase();
    this.attributes[key] = String(value);
    if (key === "class") this._className = String(value);
    if (key === "id") this.attributes.id = String(value);
    if (key === "required") this.required = true;
    if (key === "disabled") this.disabled = true;
    if (key === "hidden") this.hidden = true;
    if (key === "checked") this.checked = true;
    if (key === "tabindex") this.tabIndex = Number(value);
    if (key === "type") this.type = String(value);
    if (key === "value") this.value = String(value);
  }
  getAttribute(name) {
    const key = String(name).toLowerCase();
    return Object.prototype.hasOwnProperty.call(this.attributes, key) ? this.attributes[key] : null;
  }
  hasAttribute(name) { return Object.prototype.hasOwnProperty.call(this.attributes, String(name).toLowerCase()); }
  removeAttribute(name) {
    const key = String(name).toLowerCase();
    delete this.attributes[key];
    if (key === "class") this._className = "";
    if (key === "required") this.required = false;
    if (key === "disabled") this.disabled = false;
    if (key === "hidden") this.hidden = false;
    if (key === "checked") this.checked = false;
  }

  appendChild(child) {
    if (child.parentNode) child.parentNode.removeChild(child);
    child.parentNode = this;
    this.children.push(child);
    this._text = null;
    return child;
  }
  insertBefore(child, reference) {
    child.parentNode = this;
    const index = this.children.indexOf(reference);
    if (index === -1) this.children.push(child);
    else this.children.splice(index, 0, child);
    this._text = null;
    return child;
  }
  removeChild(child) {
    const index = this.children.indexOf(child);
    if (index !== -1) this.children.splice(index, 1);
    child.parentNode = null;
    this._text = null;
    return child;
  }
  replaceChildren(...nodes) {
    for (const child of this.children) child.parentNode = null;
    this.children = [];
    this._text = null;
    this._innerHTML = null;
    for (const node of nodes) this.appendChild(node);
  }
  remove() { if (this.parentNode) this.parentNode.removeChild(this); }
  replaceWith(node) {
    if (!this.parentNode) return;
    this.parentNode.insertBefore(node, this);
    this.parentNode.removeChild(this);
  }
  insertAdjacentElement(position, node) {
    if (position === "afterend" && this.parentNode) {
      const index = this.parentNode.children.indexOf(this);
      node.parentNode = this.parentNode;
      this.parentNode.children.splice(index + 1, 0, node);
      return node;
    }
    if (position === "beforebegin" && this.parentNode) return this.parentNode.insertBefore(node, this);
    if (position === "afterbegin") return this.insertBefore(node, this.children[0] || null);
    if (position === "beforeend") return this.appendChild(node);
    return null;
  }
  cloneNode(deep) {
    const copy = new MiniNode(this.ownerDocument, this.tagName);
    copy.attributes = Object.assign(Object.create(null), this.attributes);
    copy._className = this._className;
    copy._text = this._text;
    copy.value = this.value;
    copy.checked = this.checked;
    copy.disabled = this.disabled;
    copy.hidden = this.hidden;
    if (deep) for (const child of this.children) copy.appendChild(child.cloneNode(true));
    return copy;
  }

  matches(selector) { return matchesAny(this, parseSelector(selector)); }
  closest(selector) {
    const selectors = parseSelector(selector);
    let node = this;
    while (node && node.nodeType === 1) {
      if (matchesAny(node, selectors)) return node;
      node = node.parentNode;
    }
    return null;
  }
  contains(node) {
    let current = node;
    while (current) {
      if (current === this) return true;
      current = current.parentNode;
    }
    return false;
  }
  querySelectorAll(selector) {
    const selectors = parseSelector(selector);
    const out = [];
    const walk = (node) => {
      for (const child of node.children) {
        if (child.nodeType !== 1) continue;
        if (matchesAny(child, selectors)) out.push(child);
        walk(child);
      }
    };
    walk(this);
    return out;
  }
  querySelector(selector) { return this.querySelectorAll(selector)[0] || null; }

  addEventListener(type, listener) {
    (this._listeners[type] || (this._listeners[type] = [])).push(listener);
  }
  removeEventListener(type, listener) {
    this._listeners[type] = (this._listeners[type] || []).filter((item) => item !== listener);
  }
  dispatchEvent(event) {
    if (!event.target) event.target = this;
    let node = this;
    while (node) {
      event.currentTarget = node;
      const list = node._listeners && node._listeners[event.type] ? node._listeners[event.type].slice() : [];
      for (const listener of list) listener.call(node, event);
      if (event._stopped) break;
      node = node.parentNode;
    }
    return !event.defaultPrevented;
  }
  click() {
    this.dispatchEvent({ type: "click", target: this, preventDefault() { this.defaultPrevented = true; }, stopPropagation() { this._stopped = true; } });
  }

  isInert() {
    let current = this;
    while (current && current.nodeType === 1) {
      if (current.hasAttribute("inert")) return true;
      current = current.parentNode;
    }
    return false;
  }
  focus() {
    /* Browsers refuse focus inside an inert subtree, including focus(). */
    if (this.isInert()) return;
    if (this.ownerDocument) this.ownerDocument.activeElement = this;
    this.dispatchEvent({ type: "focus", target: this, preventDefault() {}, stopPropagation() {} });
  }
  blur() {
    if (this.ownerDocument && this.ownerDocument.activeElement === this) this.ownerDocument.activeElement = null;
  }
  scrollIntoView() {}
  getBoundingClientRect() { return this._rect; }

  get labels() {
    const out = [];
    let node = this.parentElement;
    while (node) {
      if (node.tagName === "LABEL") out.push(node);
      node = node.parentElement;
    }
    if (this.id && this.ownerDocument) out.push(...this.ownerDocument.querySelectorAll('label[for="' + this.id + '"]'));
    return out;
  }

  get tBodies() { return this.children.filter((child) => child.tagName === "TBODY"); }
  get rows() {
    if (this.tagName === "TABLE") {
      const out = [];
      for (const body of this.tBodies) out.push(...body.rows);
      for (const child of this.children) if (child.tagName === "TR") out.push(child);
      return out;
    }
    return this.children.filter((child) => child.tagName === "TR");
  }
  get cells() { return this.children.filter((child) => child.tagName === "TD" || child.tagName === "TH"); }
  get sectionRowIndex() {
    const body = this.parentNode;
    return body && body.tagName === "TBODY" ? body.children.filter((c) => c.tagName === "TR").indexOf(this) : -1;
  }
  get cellIndex() {
    const row = this.parentNode;
    return row && row.tagName === "TR" ? row.children.filter((c) => c.tagName === "TD" || c.tagName === "TH").indexOf(this) : -1;
  }
}

function serialize(node) {
  if (node.nodeType === 3) return node.nodeValue;
  const attrs = Object.keys(node.attributes).map((name) => " " + name + '="' + node.attributes[name].replace(/"/g, "&quot;") + '"').join("");
  if (VOID.has(node.tagName.toLowerCase())) return "<" + node.tagName.toLowerCase() + attrs + ">";
  return "<" + node.tagName.toLowerCase() + attrs + ">" + node.children.map(serialize).join("") + "</" + node.tagName.toLowerCase() + ">";
}

function parseInto(parent, html) {
  const document = parent.ownerDocument;
  const stack = [parent];
  let index = 0;
  const addText = (text) => {
    if (!text) return;
    const node = new MiniNode(document, "#text");
    node.nodeType = 3;
    node.nodeValue = decode(text);
    node.parentNode = stack[stack.length - 1];
    stack[stack.length - 1].children.push(node);
  };
  while (index < html.length) {
    const lt = html.indexOf("<", index);
    if (lt === -1) { addText(html.slice(index)); break; }
    if (lt > index) addText(html.slice(index, lt));
    if (html.startsWith("<!--", lt)) {
      const end = html.indexOf("-->", lt + 4);
      index = end === -1 ? html.length : end + 3;
      continue;
    }
    if (html.startsWith("<!", lt)) {
      const end = html.indexOf(">", lt);
      index = end === -1 ? html.length : end + 1;
      continue;
    }
    const match = /^<\s*(\/?)\s*([a-zA-Z][\w:-]*)([^>]*)>/.exec(html.slice(lt));
    if (!match) { addText("<"); index = lt + 1; continue; }
    const closing = !!match[1];
    const tag = match[2].toLowerCase();
    const raw = match[3] || "";
    index = lt + match[0].length;
    if (closing) {
      for (let level = stack.length - 1; level > 0; level -= 1) {
        if (stack[level].tagName.toLowerCase() === tag) { stack.length = level; break; }
      }
      continue;
    }
    const element = new MiniNode(document, tag);
    const attrs = parseAttributes(raw);
    for (const name of Object.keys(attrs)) element.setAttribute(name, attrs[name]);
    stack[stack.length - 1].appendChild(element);
    const selfClosing = /\/\s*$/.test(raw);
    if (!VOID.has(tag) && !selfClosing) stack.push(element);
  }
  for (const child of parent.children) child.parentNode = parent;
}

function createDocument() {
  const document = new MiniNode(null, "#document");
  document.nodeType = 9;
  document.ownerDocument = document;
  const html = new MiniNode(document, "html");
  const head = new MiniNode(document, "head");
  const body = new MiniNode(document, "body");
  html.appendChild(head);
  html.appendChild(body);
  document.appendChild(html);
  document.documentElement = html;
  document.head = head;
  document.body = body;
  document.readyState = "complete";
  document.activeElement = null;
  document.createElement = (tag) => new MiniNode(document, tag);
  document.createTextNode = (value) => {
    const node = new MiniNode(document, "#text");
    node.nodeType = 3;
    node.nodeValue = String(value);
    return node;
  };
  document.getElementById = (id) => {
    let found = null;
    const walk = (node) => {
      for (const child of node.children) {
        if (found) return;
        if (child.nodeType === 1 && child.getAttribute("id") === String(id)) { found = child; return; }
        walk(child);
      }
    };
    walk(document);
    return found;
  };
  document.contains = (node) => {
    if (!node) return false;
    let current = node;
    while (current) {
      if (current === document) return true;
      current = current.parentNode;
    }
    return false;
  };
  document.importNode = (node, deep) => node.cloneNode(!!deep);
  document.querySelectorAll = (selector) => {
    const selectors = parseSelector(selector);
    const out = [];
    const walk = (node) => {
      for (const child of node.children) {
        if (child.nodeType !== 1) continue;
        if (matchesAny(child, selectors)) out.push(child);
        walk(child);
      }
    };
    walk(document.documentElement);
    return out;
  };
  document.querySelector = (selector) => document.querySelectorAll(selector)[0] || null;
  return document;
}

module.exports = { createDocument, MiniNode, parseSelector };
