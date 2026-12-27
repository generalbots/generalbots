"use strict";

/* Minimal DOM node for the #4244 sample panel bridge offline test. */
function makeNode(tag) {
  const node = {
    tagName: String(tag || "div").toUpperCase(), parentNode: null, children: [], attrs: {}, dataset: {}, className: "",
    innerHTML: "", textContent: "", _listeners: {},
    classList: {
      _set: new Set(),
      add(c) { this._set.add(c); }, remove(c) { this._set.delete(c); },
      contains(c) { return this._set.has(c) || String(node.className || "").split(/\s+/).includes(c); },
    },
    setAttribute(k, v) { this.attrs[k] = String(v); if (k === "class") this.className = String(v); if (k === "id") this.id = String(v); },
    getAttribute(k) { return Object.prototype.hasOwnProperty.call(this.attrs, k) ? this.attrs[k] : null; },
    appendChild(child) { child.parentNode = this; this.children.push(child); return child; },
    insertBefore(child, ref) { child.parentNode = this; const idx = this.children.indexOf(ref); if (idx < 0) this.children.push(child); else this.children.splice(idx, 0, child); return child; },
    removeChild(child) { const idx = this.children.indexOf(child); if (idx >= 0) this.children.splice(idx, 1); child.parentNode = null; },
    closest(sel) {
      let cur = this;
      while (cur) {
        if (sel === ".gb-window-content" && cur.className && cur.className.includes("gb-window-content")) return cur;
        if (sel === "[data-gb-window-app]" && cur.attrs["data-gb-window-app"]) return cur;
        if (sel === "[id^='window-']" && cur.id && cur.id.startsWith("window-")) return cur;
        if (sel === ".gb-sample-app-panel" && cur.className && cur.className.includes("gb-sample-app-panel")) return cur;
        cur = cur.parentNode;
      }
      return null;
    },
    querySelector(sel) {
      if (sel === ".gb-sample-app-status") return { textContent: "" };
      if (sel === "[data-sample-cell-input]") return { value: "E8" };
      if (sel === "[data-sample-value-input]") return { value: "13" };
      const all = [];
      const walk = (n) => { (n.children || []).forEach((c) => { all.push(c); walk(c); }); };
      walk(this);
      for (const c of all) {
        if (sel === ".gb-sample-app-panel" && String(c.className).includes("gb-sample-app-panel")) return c;
        if (sel.startsWith("#") && c.id === sel.slice(1)) return c;
        if (sel.startsWith('[data-gb-app="') && c.attrs["data-gb-app"] === sel.slice(14, -2)) return c;
      }
      return this.children[0] || null;
    },
    querySelectorAll() { return []; },
  };
  return node;
}

module.exports = { makeNode };
