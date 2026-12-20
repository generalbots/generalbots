//! Embedded synthetic DOM source (part A) for the Rust QuickJS worker.

pub(super) const SOURCE: &str = r####""use strict";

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
  let el = element.parentElement;
  while (index >= 0 && el) {
    if (compoundMatches(el, complex[index])) index -= 1;
    el = el.parentElement;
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
    let el = this;
    while (el.parentNode) el = el.parentNode;
    return el === this.ownerDocument || el === this.ownerDocument.documentElement;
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
      const el = new MiniNode(this.ownerDocument, "#text");
      el.nodeType = 3;
      el.nodeValue = text;
      el.parentNode = this;
      this.children.push(el);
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

"####;
