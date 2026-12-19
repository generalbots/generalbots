//! Embedded synthetic DOM source (part B) for the Rust QuickJS worker.

pub(super) const SOURCE: &str = r####"  appendChild(child) {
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
    for (const el of nodes) this.appendChild(el);
  }
  remove() { if (this.parentNode) this.parentNode.removeChild(this); }
  replaceWith(el) {
    if (!this.parentNode) return;
    this.parentNode.insertBefore(el, this);
    this.parentNode.removeChild(this);
  }
  insertAdjacentElement(position, el) {
    if (position === "afterend" && this.parentNode) {
      const index = this.parentNode.children.indexOf(this);
      el.parentNode = this.parentNode;
      this.parentNode.children.splice(index + 1, 0, el);
      return el;
    }
    if (position === "beforebegin" && this.parentNode) return this.parentNode.insertBefore(el, this);
    if (position === "afterbegin") return this.insertBefore(el, this.children[0] || null);
    if (position === "beforeend") return this.appendChild(el);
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
    let el = this;
    while (el && el.nodeType === 1) {
      if (matchesAny(el, selectors)) return el;
      el = el.parentNode;
    }
    return null;
  }
  contains(el) {
    let current = el;
    while (current) {
      if (current === this) return true;
      current = current.parentNode;
    }
    return false;
  }
  querySelectorAll(selector) {
    const selectors = parseSelector(selector);
    const out = [];
    const walk = (el) => {
      for (const child of el.children) {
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
    let el = this;
    while (el) {
      event.currentTarget = el;
      const list = el._listeners && el._listeners[event.type] ? el._listeners[event.type].slice() : [];
      for (const listener of list) listener.call(el, event);
      if (event._stopped) break;
      el = el.parentNode;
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
    let el = this.parentElement;
    while (el) {
      if (el.tagName === "LABEL") out.push(el);
      el = el.parentElement;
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

function serialize(el) {
  if (el.nodeType === 3) return el.nodeValue;
  const attrs = Object.keys(el.attributes).map((name) => " " + name + '="' + el.attributes[name].replace(/"/g, "&quot;") + '"').join("");
  if (VOID.has(el.tagName.toLowerCase())) return "<" + el.tagName.toLowerCase() + attrs + ">";
  return "<" + el.tagName.toLowerCase() + attrs + ">" + el.children.map(serialize).join("") + "</" + el.tagName.toLowerCase() + ">";
}

function parseInto(parent, html) {
  const document = parent.ownerDocument;
  const stack = [parent];
  let index = 0;
  const addText = (text) => {
    if (!text) return;
    const el = new MiniNode(document, "#text");
    el.nodeType = 3;
    el.nodeValue = decode(text);
    el.parentNode = stack[stack.length - 1];
    stack[stack.length - 1].children.push(el);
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
    const el = new MiniNode(document, "#text");
    el.nodeType = 3;
    el.nodeValue = String(value);
    return el;
  };
  document.getElementById = (id) => {
    let found = null;
    const walk = (el) => {
      for (const child of el.children) {
        if (found) return;
        if (child.nodeType === 1 && child.getAttribute("id") === String(id)) { found = child; return; }
        walk(child);
      }
    };
    walk(document);
    return found;
  };
  document.contains = (el) => {
    if (!el) return false;
    let current = el;
    while (current) {
      if (current === document) return true;
      current = current.parentNode;
    }
    return false;
  };
  document.importNode = (el, deep) => el.cloneNode(!!deep);
  document.querySelectorAll = (selector) => {
    const selectors = parseSelector(selector);
    const out = [];
    const walk = (el) => {
      for (const child of el.children) {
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
"####;
