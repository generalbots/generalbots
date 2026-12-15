"use strict";

/*
 * A tiny DevTools "page" with the subset of the browser page API the botui
 * browser contracts use: goto, setContent, addScriptTag, addStyleTag, evaluate,
 * click, fill, inputValue, isVisible, waitForSelector, waitForFunction.
 *
 * It drives an already-running Chrome/Firefox DevTools endpoint. It reuses an
 * existing about:blank tab when one is available, creates at most one tab when
 * none exists, and only closes the tab it created (never the browser).
 */

const fs = require("node:fs");
const client = require("./cdp_client.cjs");

const MAX_TABS = 4;
const DEFAULT_TIMEOUT = 5000;

function sleep(ms) {
  return new Promise((resolve) => setTimeout(resolve, ms));
}

function quote(value) {
  return value === undefined ? "" : JSON.stringify(value);
}

function visiblePredicate(args) {
  let element;
  try {
    element = document.querySelector(args.selector);
  } catch (error) {
    return false;
  }
  if (args.state === "detached") return !element;
  if (!element) return false;
  if (args.state === "attached") return true;
  const rect = element.getBoundingClientRect();
  const style = getComputedStyle(element);
  const visible = rect.width > 0 && rect.height > 0 && style.visibility !== "hidden" && style.display !== "none";
  return args.state === "hidden" ? !visible : visible;
}

class CdpPage {
  constructor(connection, info) {
    this.connection = connection;
    this.endpoint = info.endpoint;
    this.targetId = info.targetId;
    this.created = info.created;
    this.browserInfo = info.browserInfo;
    this.defaultTimeout = DEFAULT_TIMEOUT;
    this.errors = [];
    connection.on("Runtime.exceptionThrown", (params) => {
      const details = params.exceptionDetails || {};
      const exception = details.exception || {};
      this.errors.push(String(exception.description || details.text || "page error"));
    });
  }

  static async open(browserInfo, options) {
    const settings = options || {};
    const timeout = settings.timeout || 10000;
    let targets;
    try {
      targets = await client.listTargets(browserInfo.endpoint);
    } catch (error) {
      throw client.failure("CDP_TARGETS", `cannot list tabs at ${browserInfo.endpoint}`, error);
    }
    const pages = targets.filter((target) => target.type === "page" && typeof target.webSocketDebuggerUrl === "string");
    let target = pages.find((entry) => !entry.url || entry.url === "about:blank");
    let created = false;
    if (!target) {
      if (pages.length >= MAX_TABS) {
        throw client.failure("CDP_TAB_LIMIT", `${pages.length} tabs are already open; the contracts keep at most ${MAX_TABS}`);
      }
      target = await client.createTarget(browserInfo.endpoint, "about:blank");
      created = true;
    }
    const connection = await client.CdpConnection.connect(target.webSocketDebuggerUrl, timeout);
    const page = new CdpPage(connection, {
      endpoint: browserInfo.endpoint,
      targetId: target.id || null,
      created,
      browserInfo,
    });
    await connection.send("Page.enable");
    await connection.send("Runtime.enable");
    if (settings.viewport) await page.setViewport(settings.viewport);
    return page;
  }

  setDefaultTimeout(ms) {
    this.defaultTimeout = ms;
  }

  async setViewport(viewport) {
    await this.connection.send("Emulation.setDeviceMetricsOverride", {
      width: viewport.width,
      height: viewport.height,
      deviceScaleFactor: 1,
      mobile: false,
    });
  }

  async evaluate(target, arg) {
    const expression = typeof target === "function" ? `(${target.toString()})(${quote(arg)})` : String(target);
    const response = await this.connection.send("Runtime.evaluate", {
      expression,
      awaitPromise: true,
      returnByValue: true,
      userGesture: true,
    });
    if (response.exceptionDetails) {
      const details = response.exceptionDetails;
      const exception = details.exception || {};
      const text = String(exception.description || details.text || "evaluation failed");
      throw new Error(text.split("\n").slice(0, 3).join("\n"));
    }
    return response.result ? response.result.value : undefined;
  }

  async goto(url, options) {
    const settings = options || {};
    const timeout = settings.timeout || this.defaultTimeout * 3;
    const loaded = this.connection.once("Page.loadEventFired", timeout);
    loaded.catch(() => {});
    const result = await this.connection.send("Page.navigate", { url });
    if (result.errorText) throw new Error(`navigation to ${url} failed: ${result.errorText}`);
    try {
      await loaded;
    } catch (error) {
      const ready = await this.evaluate("document.readyState");
      if (ready !== "complete") throw new Error(`navigation to ${url} did not finish loading`);
    }
  }

  async setContent(html) {
    // Write into the current document instead of navigating, so window globals
    // set by the previous step stay available across setContent calls.
    const href = await this.evaluate("location.href");
    if (href !== "about:blank") await this.goto("about:blank", { timeout: 3000 });
    await this.evaluate((markup) => {
      document.open();
      document.write(markup);
      document.close();
      return document.readyState;
    }, html);
  }

  async addScriptTag(options) {
    const source = options && options.content != null ? String(options.content) : fs.readFileSync(options.path, "utf8");
    try {
      await this.evaluate(source);
    } catch (error) {
      const wrapped = new Error(`script ${options.path || "<inline>"} failed: ${error.message}`);
      wrapped.cause = error;
      throw wrapped;
    }
  }

  async addStyleTag(options) {
    const css = options && options.content != null ? String(options.content) : fs.readFileSync(options.path, "utf8");
    await this.evaluate((rules) => {
      const style = document.createElement("style");
      style.textContent = rules;
      document.head.appendChild(style);
      return true;
    }, css);
  }

  async click(selector) {
    await this.evaluate((target) => {
      const element = document.querySelector(target);
      if (!element) throw new Error("no element matches " + target);
      element.scrollIntoView({ block: "center" });
      element.click();
      return true;
    }, selector);
  }

  async fill(selector, value) {
    await this.evaluate((args) => {
      const element = document.querySelector(args.selector);
      if (!element) throw new Error("no element matches " + args.selector);
      const setter = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value").set;
      setter.call(element, args.value);
      element.dispatchEvent(new Event("input", { bubbles: true }));
      element.dispatchEvent(new Event("change", { bubbles: true }));
      return true;
    }, { selector, value });
  }

  async inputValue(selector) {
    return this.evaluate((target) => {
      const element = document.querySelector(target);
      return element ? element.value : null;
    }, selector);
  }

  async isVisible(selector) {
    return this.evaluate(visiblePredicate, { selector, state: "visible" });
  }

  async waitForSelector(selector, options) {
    const settings = options || {};
    const state = settings.state || "visible";
    return this.poll(() => this.evaluate(visiblePredicate, { selector, state }), settings.timeout,
      `waiting for ${selector} to be ${state}`);
  }

  async waitForFunction(fn, arg, options) {
    const settings = options || {};
    return this.poll(async () => {
      try {
        return Boolean(await this.evaluate(fn, arg));
      } catch (error) {
        return false;
      }
    }, settings.timeout, `waiting for ${String(fn).split("\n")[0]} to return true`);
  }

  async poll(check, timeout, label) {
    const limit = timeout || this.defaultTimeout;
    const deadline = Date.now() + limit;
    for (;;) {
      if (await check()) return true;
      if (Date.now() > deadline) throw new Error(`timed out after ${limit} ms ${label}`);
      await sleep(50);
    }
  }

  async close() {
    this.connection.close();
    if (this.created) await client.closeTarget(this.endpoint, this.targetId);
  }
}

module.exports = { CdpPage };
