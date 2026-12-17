//! Rust port of `botui/ui/suite/tests/webtest-slides-outline/00_dom.js`.
//! The JavaScript file implements the shared DOM shim used by the outline
//! suites. This port pins every selector/event/DOM contract in source form.

use super::support::{ordered_all, require_all, require_text, suite};

const DOM: &str = "tests/webtest-slides-outline/00_dom.js";

#[test]
fn outline_dom_element_attributes_text_and_classlist() {
    let src = suite(DOM);
    require_all(
        &src,
        &[
            "\"use strict\";",
            "var DOC = null;",
            "function dash(name) {",
            "return String(name).replace(/([A-Z])/g, \"-$1\").toLowerCase();",
            "function El(tag) {",
            "this.nodeType = 1;",
            "this.tagName = String(tag || \"div\").toUpperCase();",
            "this.nodeName = this.tagName;",
            "this.childNodes = [];",
            "this.parentNode = null;",
            "this._attrs = Object.create(null);",
            "this._text = \"\";",
            "this._listeners = Object.create(null);",
            "this._datasetTarget = Object.create(null);",
            "this.style = {",
            "setProperty: function (name, value) { self.style[name] = value; },",
            "removeProperty: function (name) { delete self.style[name]; },",
            "getPropertyValue: function (name) { return self.style[name] || \"\"; }",
            "this.dataset = new Proxy(this._datasetTarget, {",
            "Object.defineProperty(this, \"textContent\", {",
            "Object.defineProperty(this, \"id\", {",
            "Object.defineProperty(this, \"className\", {",
            "Object.defineProperty(this, \"type\", {",
            "Object.defineProperty(this, \"children\", {",
            "Object.defineProperty(this, \"firstChild\", {",
            "Object.defineProperty(this, \"firstElementChild\", {",
            "this.classList = {",
            "El.prototype.getAttribute = function (name) {",
            "El.prototype.setAttribute = function (name, value) {",
            "El.prototype.hasAttribute = function (name) {",
            "El.prototype.removeAttribute = function (name) {",
            "this._attrs[key] = text;",
            "if (key.indexOf(\"data-\") === 0) {",
            "this._datasetTarget[camel] = text;",
        ],
        "outline DOM element contract",
    );
}

#[test]
fn outline_dom_tree_mutation_events_and_focus() {
    let src = suite(DOM);
    require_all(
        &src,
        &[
            "El.prototype.appendChild = function (child) {",
            "if (child.parentNode) child.parentNode.removeChild(child);",
            "child.parentNode = this;",
            "this.childNodes.push(child);",
            "El.prototype.insertBefore = function (child, ref) {",
            "El.prototype.removeChild = function (child) {",
            "El.prototype.addEventListener = function (type, fn) {",
            "El.prototype.removeEventListener = function (type, fn) {",
            "El.prototype.dispatchEvent = function (event) {",
            "if (!ev.preventDefault) ev.preventDefault = function () { ev.defaultPrevented = true; };",
            "if (!ev.stopPropagation) ev.stopPropagation = function () { ev.stopped = true; };",
            "while (node && !ev.stopped) {",
            "node = ev.bubbles === false ? null : node.parentNode;",
            "return !ev.defaultPrevented;",
            "El.prototype.click = function () {",
            "return this.dispatchEvent({ type: \"click\", bubbles: true });",
            "El.prototype.focus = function () {",
            "if (DOC) DOC.activeElement = this;",
            "El.prototype.blur = function () {",
            "if (DOC && DOC.activeElement === this) DOC.activeElement = null;",
            "El.prototype.select = function () {};",
            "El.prototype.scrollIntoView = function () { this.scrolledIntoView = true; };",
        ],
        "outline DOM tree/event contract",
    );
}

#[test]
fn outline_dom_selector_engine_and_exports() {
    let src = suite(DOM);
    require_all(
        &src,
        &[
            "function attributeCondition(text, negate) {",
            "var m = /^([\\w-]+)\\s*(?:([~^$*]?=)\\s*(?:\"([^\"]*)\"|'([^']*)'))?$/.exec(text.trim());",
            "function attributeMatches(el, cond) {",
            "if (cond.op === \"=\") return raw === cond.value;",
            "if (cond.op === \"^=\") return raw.indexOf(cond.value) === 0;",
            "if (cond.op === \"$=\") return raw.slice(-cond.value.length) === cond.value;",
            "return raw.indexOf(cond.value) >= 0;",
            "function compound(token) {",
            "var re = /#([\\w-]+)|\\.([\\w-]+)|\\[([^\\]]+)\\]|:not\\(([^)]+)\\)/g;",
            "function matchesCompound(el, spec) {",
            "function parseSelector(selector) {",
            "function matchesPath(el, parts) {",
            "El.prototype.matches = function (selector) {",
            "El.prototype.querySelectorAll = function (selector) {",
            "El.prototype.querySelector = function (selector) {",
            "return this.querySelectorAll(selector)[0] || null;",
            "El.prototype.closest = function (selector) {",
            "El.prototype.contains = function (other) {",
            "DOC = new El(\"#document\");",
            "DOC.readyState = \"loading\";",
            "DOC.body = new El(\"body\");",
            "DOC.appendChild(DOC.body);",
            "DOC.createElement = function (tag) { return new El(tag); };",
            "DOC.getElementById = function (id) { return DOC.querySelector(\"#\" + id); };",
            "DOC.activeElement = null;",
        ],
        "outline DOM selector contract",
    );
    ordered_all(
        &src,
        &[
            "module.exports = {",
            "El: El,",
            "document: DOC",
        ],
        "outline DOM exports",
    );
}
