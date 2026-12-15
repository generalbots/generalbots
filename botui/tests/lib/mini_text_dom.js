"use strict";

/*
 * Tiny text-node DOM for offline collaboration tests. It models only the
 * surface the Docs modules touch: elements/text nodes, a TreeWalker over text,
 * and a Range with selectNodeContents/setEnd/toString/deleteContents/insertNode
 * so the shipped getSelectionCharacterOffsets and applyDeltaEdit can run for
 * real in Node. No layout, CSS or timers.
 */

const SHOW_TEXT = 4;

class TextNode {
  constructor(document, data) {
    this.ownerDocument = document;
    this.parentNode = null;
    this.nodeType = 3;
    this._data = String(data);
  }
  get data() { return this._data; }
  set data(value) { this._data = String(value); }
  get nodeValue() { return this._data; }
  set nodeValue(value) { this._data = String(value); }
  get textContent() { return this._data; }
  get nextSibling() {
    if (!this.parentNode) return null;
    const list = this.parentNode.childNodes;
    const index = list.indexOf(this);
    return index === -1 ? null : list[index + 1] || null;
  }
  splitText(offset) {
    const tail = new TextNode(this.ownerDocument, this._data.slice(offset));
    this._data = this._data.slice(0, offset);
    this.parentNode.insertBefore(tail, this.nextSibling);
    return tail;
  }
  deleteData(offset, count) {
    this._data = this._data.slice(0, offset) + this._data.slice(offset + count);
  }
  insertData(offset, value) {
    this._data = this._data.slice(0, offset) + String(value) + this._data.slice(offset);
  }
}

class Element {
  constructor(document, tagName) {
    this.ownerDocument = document;
    this.parentNode = null;
    this.nodeType = 1;
    this.tagName = String(tagName).toUpperCase();
    this.childNodes = [];
    this.attributes = Object.create(null);
    this.dataset = Object.create(null);
  }
  get firstChild() { return this.childNodes[0] || null; }
  get lastChild() { return this.childNodes[this.childNodes.length - 1] || null; }
  get textContent() {
    let text = "";
    for (const child of this.childNodes) text += child.textContent;
    return text;
  }
  set textContent(value) {
    for (const child of this.childNodes) child.parentNode = null;
    this.childNodes = [];
    const text = String(value == null ? "" : value);
    if (text) this.appendChild(new TextNode(this.ownerDocument, text));
  }
  appendChild(child) {
    if (child.parentNode) child.parentNode.removeChild(child);
    child.parentNode = this;
    this.childNodes.push(child);
    return child;
  }
  insertBefore(child, reference) {
    if (child.parentNode) child.parentNode.removeChild(child);
    child.parentNode = this;
    const index = reference ? this.childNodes.indexOf(reference) : -1;
    if (index === -1) this.childNodes.push(child);
    else this.childNodes.splice(index, 0, child);
    return child;
  }
  removeChild(child) {
    const index = this.childNodes.indexOf(child);
    if (index !== -1) this.childNodes.splice(index, 1);
    child.parentNode = null;
    return child;
  }
  setAttribute(name, value) { this.attributes[String(name).toLowerCase()] = String(value); }
  getAttribute(name) {
    const key = String(name).toLowerCase();
    return Object.prototype.hasOwnProperty.call(this.attributes, key) ? this.attributes[key] : null;
  }
  hasAttribute(name) { return Object.prototype.hasOwnProperty.call(this.attributes, String(name).toLowerCase()); }
  matches(selector) {
    const match = /^([a-zA-Z][\w-]*)?(?:\[([\w-]+)(?:="([^"]*)")?\])?$/.exec(selector);
    if (!match) return false;
    if (match[1] && this.tagName.toLowerCase() !== match[1].toLowerCase()) return false;
    if (match[2] && !this.hasAttribute(match[2])) return false;
    if (match[3] !== undefined && this.getAttribute(match[2]) !== match[3]) return false;
    return true;
  }
  querySelectorAll(selector) {
    const out = [];
    const walk = (node) => {
      for (const child of node.childNodes) {
        if (child.nodeType !== 1) continue;
        if (child.matches(selector)) out.push(child);
        walk(child);
      }
    };
    walk(this);
    return out;
  }
  querySelector(selector) { return this.querySelectorAll(selector)[0] || null; }
  addEventListener(type, listener) {
    (this._listeners || (this._listeners = {}))[type] = (this._listeners[type] || []).concat(listener);
  }
  dispatchEvent(event) {
    if (!event.target) event.target = this;
    let node = this;
    while (node) {
      event.currentTarget = node;
      const list = node._listeners && node._listeners[event.type];
      if (list) for (const listener of list.slice()) listener.call(node, event);
      node = node.parentNode;
    }
    return true;
  }
}

class Fragment {
  constructor(document) {
    this.ownerDocument = document;
    this.nodeType = 11;
    this.childNodes = [];
  }
  appendChild(child) { child.parentNode = this; this.childNodes.push(child); return child; }
  insertBefore(child, reference) {
    if (child.parentNode) child.parentNode.removeChild(child);
    child.parentNode = this;
    const index = reference ? this.childNodes.indexOf(reference) : -1;
    if (index === -1) this.childNodes.push(child);
    else this.childNodes.splice(index, 0, child);
    return child;
  }
  removeChild(child) {
    const index = this.childNodes.indexOf(child);
    if (index !== -1) this.childNodes.splice(index, 1);
    child.parentNode = null;
    return child;
  }
}

function textNodes(root) {
  if (root.nodeType === 3) return [root];
  const out = [];
  const walk = (node) => {
    for (const child of node.childNodes) {
      if (child.nodeType === 3) out.push(child);
      else if (child.nodeType === 1) walk(child);
    }
  };
  walk(root);
  return out;
}

function textOf(root) {
  return textNodes(root).map((node) => node.data).join("");
}

function topAncestor(node) {
  let current = node;
  while (current.parentNode) current = current.parentNode;
  return current;
}

function globalOffset(root, node, offset) {
  if (node.nodeType === 3) {
    let total = 0;
    for (const text of textNodes(root)) {
      if (text === node) return total + offset;
      total += text.data.length;
    }
    return total;
  }
  let total = 0;
  for (let i = 0; i < offset && i < node.childNodes.length; i += 1) {
    total += node.childNodes[i].nodeType === 3 ? node.childNodes[i].data.length : textOf(node.childNodes[i]);
  }
  return total;
}

function locate(root, offset) {
  const nodes = textNodes(root);
  let consumed = 0;
  for (const node of nodes) {
    const length = node.data.length;
    if (offset <= consumed + length) return { node, local: offset - consumed };
    consumed += length;
  }
  const last = nodes[nodes.length - 1];
  return { node: last, local: last ? last.data.length : 0 };
}

class Range {
  constructor(document) {
    this.ownerDocument = document;
    this.startContainer = null;
    this.startOffset = 0;
    this.endContainer = null;
    this.endOffset = 0;
    this._root = null;
  }
  cloneRange() {
    const copy = new Range(this.ownerDocument);
    copy.startContainer = this.startContainer;
    copy.startOffset = this.startOffset;
    copy.endContainer = this.endContainer;
    copy.endOffset = this.endOffset;
    copy._root = this._root;
    return copy;
  }
  selectNodeContents(node) {
    this._root = node;
    this.startContainer = node;
    this.startOffset = 0;
    this.endContainer = node;
    this.endOffset = node.childNodes.length;
  }
  setStart(node, offset) { this.startContainer = node; this.startOffset = offset; }
  setEnd(node, offset) { this.endContainer = node; this.endOffset = offset; }
  collapse(toStart) {
    if (toStart === false) {
      this.startContainer = this.endContainer;
      this.startOffset = this.endOffset;
    } else {
      this.endContainer = this.startContainer;
      this.endOffset = this.startOffset;
    }
  }
  toString() {
    if (!this._root) return "";
    const start = globalOffset(this._root, this.startContainer, this.startOffset);
    const end = globalOffset(this._root, this.endContainer, this.endOffset);
    return textOf(this._root).slice(start, end);
  }
  deleteContents() {
    const root = this._root || topAncestor(this.startContainer);
    const start = globalOffset(root, this.startContainer, this.startOffset);
    const end = globalOffset(root, this.endContainer, this.endOffset);
    const anchor = locate(root, start);
    let consumed = 0;
    for (const node of textNodes(root)) {
      const nodeStart = consumed;
      const nodeEnd = consumed + node.data.length;
      if (nodeEnd > start && nodeStart < end) {
        const from = Math.max(start, nodeStart) - nodeStart;
        const to = Math.min(end, nodeEnd) - nodeStart;
        node.deleteData(from, to - from);
      }
      consumed = nodeEnd;
    }
    this._root = root;
    this.startContainer = anchor.node;
    this.startOffset = Math.min(anchor.local, anchor.node.data.length);
    this.endContainer = anchor.node;
    this.endOffset = this.startOffset;
  }
  insertNode(node) {
    const parent = this.startContainer.nodeType === 3
      ? this.startContainer.parentNode
      : this.startContainer;
    const children = node.nodeType === 11 ? node.childNodes.slice() : [node];
    if (this.startContainer.nodeType === 3) {
      const tail = this.startContainer.splitText(this.startOffset);
      for (const child of children) parent.insertBefore(child, tail);
    } else {
      const reference = parent.childNodes[this.startOffset] || null;
      for (const child of children) parent.insertBefore(child, reference);
    }
  }
}

class TreeWalker {
  constructor(root) {
    this.root = root;
    this.currentNode = root;
    this._index = -1;
  }
  nextNode() {
    const nodes = textNodes(this.root);
    this._index += 1;
    if (this._index >= nodes.length) {
      this.currentNode = null;
      return null;
    }
    this.currentNode = nodes[this._index];
    return this.currentNode;
  }
}

class Document {
  constructor() {
    this.nodeType = 9;
    this.defaultView = null;
    this.documentElement = new Element(this, "html");
    this.body = new Element(this, "body");
    this.documentElement.appendChild(this.body);
  }
  createElement(tag) { return new Element(this, tag); }
  createTextNode(value) { return new TextNode(this, value); }
  createDocumentFragment() { return new Fragment(this); }
  createTreeWalker(root) { return new TreeWalker(root); }
  createRange() { return new Range(this); }
  getElementById(id) {
    let found = null;
    const walk = (node) => {
      for (const child of node.childNodes) {
        if (found) return;
        if (child.nodeType !== 1) continue;
        if (child.getAttribute("id") === String(id)) { found = child; return; }
        walk(child);
      }
    };
    walk(this.documentElement);
    return found;
  }
  querySelectorAll(selector) {
    const out = [];
    const walk = (node) => {
      for (const child of node.childNodes) {
        if (child.nodeType !== 1) continue;
        if (child.matches(selector)) out.push(child);
        walk(child);
      }
    };
    walk(this.documentElement);
    return out;
  }
  querySelector(selector) { return this.querySelectorAll(selector)[0] || null; }
}

function createDocument() {
  return new Document();
}

module.exports = { SHOW_TEXT, createDocument, textNodes, textOf, locate };
