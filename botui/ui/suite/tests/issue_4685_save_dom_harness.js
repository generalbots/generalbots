"use strict";

// Minimal DOM harness used by `issue_4685_docx_table_save_offline.js`.

function Element(tag) {
  this.tagName = String(tag || "div").toUpperCase();
  this.nodeType = 1;
  this.children = [];
  this.attributes = {};
  this.listeners = {};
  this.className = "";
  this.textContent = "";
  this.hidden = false;
  this.id = "";
  this.isConnected = true;
  this.style = {};
  this.parentNode = null;
}
Element.prototype.setAttribute = function (name, value) {
  this.attributes[name] = String(value);
  if (name === "id") this.id = String(value);
};
Element.prototype.getAttribute = function (name) {
  return Object.prototype.hasOwnProperty.call(this.attributes, name)
    ? this.attributes[name]
    : null;
};
Element.prototype.removeAttribute = function (name) {
  delete this.attributes[name];
};
Element.prototype.appendChild = function (child) {
  child.parentNode = this;
  this.children.push(child);
  return child;
};
Element.prototype.removeChild = function (child) {
  const index = this.children.indexOf(child);
  if (index >= 0) this.children.splice(index, 1);
  return child;
};
Object.defineProperty(Element.prototype, "type", {
  get: function () {
    return this.attributes.type || "";
  },
  set: function (value) {
    this.attributes.type = String(value);
  },
});
Object.defineProperty(Element.prototype, "firstChild", {
  get: function () {
    return this.children[0] || null;
  },
});
Element.prototype.addEventListener = function (type, handler) {
  this.listeners[type] = this.listeners[type] || [];
  this.listeners[type].push(handler);
};
Element.prototype.click = function () {
  (this.listeners.click || []).forEach(function (handler) {
    handler();
  });
};
Element.prototype.querySelector = function () {
  return null;
};

function textOf(node) {
  if (!node) return "";
  let text = node.textContent || "";
  (node.children || []).forEach(function (child) {
    text += "\n" + textOf(child);
  });
  return text;
}

function buttonsOf(node, out) {
  const found = out || [];
  if (node && node.tagName === "BUTTON") found.push(node);
  ((node && node.children) || []).forEach(function (child) {
    buttonsOf(child, found);
  });
  return found;
}

function isReachableButton(node) {
  if (!node || node.tagName !== "BUTTON") return false;
  if (node.getAttribute("type") !== "button") return false;
  if (node.getAttribute("disabled") !== null) return false;
  if (node.getAttribute("aria-hidden") === "true") return false;
  if (node.getAttribute("tabindex") === "-1") return false;
  return !!((node.textContent || "").trim() || node.getAttribute("aria-label"));
}

module.exports = { Element, textOf, buttonsOf, isReachableButton };
