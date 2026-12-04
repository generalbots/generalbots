"use strict";

const fs = require("fs");
const path = require("path");
const vm = require("vm");

const FOLDER_MODULE = path.join(
  __dirname,
  "..",
  "ui",
  "suite",
  "chat",
  "modules",
  "vm_attachments",
  "05_folder.js"
);

let passed = 0;
let failed = 0;

function assertEqual(actual, expected, label) {
  const a = JSON.stringify(actual);
  const e = JSON.stringify(expected);
  if (a === e) {
    passed++;
  } else {
    failed++;
    console.error("FAIL " + label + "\n  expected: " + e + "\n  actual:   " + a);
  }
}


class DomNode {
  constructor(tagName, className) {
    this.tagName = String(tagName || "div").toUpperCase();
    this.className = className || "";
    this.children = [];
    this.parentElement = null;
  }

  append(...nodes) {
    for (const child of nodes) {
      child.parentElement = this;
      this.children.push(child);
    }
    return this;
  }

  get textContent() {
    return this.children.map((child) => child.textContent).join("");
  }

  remove() {
    if (!this.parentElement) return;
    const index = this.parentElement.children.indexOf(this);
    if (index !== -1) this.parentElement.children.splice(index, 1);
    this.parentElement = null;
  }

  get previousElementSibling() {
    if (!this.parentElement) return null;
    const index = this.parentElement.children.indexOf(this);
    return index > 0 ? this.parentElement.children[index - 1] : null;
  }

  matches(selector) {
    return selector
      .split(",")
      .map((part) => part.trim())
      .some((part) => {
        if (part.startsWith(".")) {
          return (" " + this.className + " ").indexOf(" " + part.slice(1) + " ") !== -1;
        }
        return this.tagName === part.toUpperCase();
      });
  }

  querySelectorAll(selector) {
    const found = [];
    const visit = (node) => {
      for (const child of node.children) {
        if (child.matches(selector)) found.push(child);
        visit(child);
      }
    };
    visit(this);
    return found;
  }

  querySelector(selector) {
    const all = this.querySelectorAll(selector);
    return all.length ? all[0] : null;
  }
}

class DomText extends DomNode {
  constructor(value) {
    super("#text");
    this.value = String(value);
  }

  get textContent() {
    return this.value;
  }

  matches() {
    return false;
  }
}

function text(value) {
  return new DomNode("p").append(new DomText(value));
}


function loadFolderModule() {
  const sandbox = {
    window: {},
    document: {
      createElement: (tag) => new DomNode(tag),
      querySelector: () => null,
      querySelectorAll: () => [],
    },
    console,
  };
  sandbox.window = sandbox;
  vm.createContext(sandbox);
  vm.runInContext(fs.readFileSync(FOLDER_MODULE, "utf8"), sandbox, {
    filename: FOLDER_MODULE,
  });
  return sandbox;
}

function messageWithFiles(heading) {
  const content = new DomNode("div", "message-content bot-message");
  content.append(text(heading));
  const list = new DomNode("ul");
  list.append(new DomNode("li"), new DomNode("li"));
  content.append(list);
  return { content, list };
}


const sandbox = loadFolderModule();
if (typeof sandbox.vmDropOrphanFileList !== "function") {
  console.error("FAIL vmDropOrphanFileList is not exported by 05_folder.js");
  process.exit(1);
}

{
  const fixture = messageWithFiles("Files");
  sandbox.vmDropOrphanFileList(fixture.content);
  assertEqual(fixture.content.querySelectorAll("li").length, 0, "empty bullets removed");
  assertEqual(fixture.content.querySelectorAll("ul").length, 0, "empty list removed");
  assertEqual(fixture.content.querySelectorAll("p").length, 0, "Files heading removed");
}

{
  const fixture = messageWithFiles("Arquivos");
  sandbox.vmDropOrphanFileList(fixture.content);
  assertEqual(fixture.content.querySelectorAll("ul").length, 0, "Arquivos list removed");
  assertEqual(fixture.content.querySelectorAll("p").length, 0, "Arquivos heading removed");
}

{
  const content = new DomNode("div", "message-content bot-message");
  content.append(text("Files"));
  const list = new DomNode("ul");
  const item = new DomNode("li");
  item.append(text("report.pdf"));
  list.append(item);
  content.append(list);
  sandbox.vmDropOrphanFileList(content);
  assertEqual(content.querySelectorAll("li").length, 1, "real bullet kept");
  assertEqual(content.querySelectorAll("ul").length, 1, "real list kept");
  assertEqual(
    content.children.filter((child) => child.tagName === "P").length,
    1,
    "heading kept with a real list"
  );
}

{
  const content = new DomNode("div", "message-content bot-message");
  const list = new DomNode("ul");
  const item = new DomNode("li");
  item.append(new DomNode("span", "gb-attachment"));
  list.append(item);
  content.append(list);
  sandbox.vmDropOrphanFileList(content);
  assertEqual(content.querySelectorAll("li").length, 1, "card item kept");
}

{
  const content = new DomNode("div", "message-content bot-message");
  content.append(text("All good."));
  sandbox.vmDropOrphanFileList(content);
  assertEqual(content.querySelectorAll("p").length, 1, "plain paragraph kept");
}

console.log(passed + " passed, " + failed + " failed");
process.exit(failed ? 1 : 0);
