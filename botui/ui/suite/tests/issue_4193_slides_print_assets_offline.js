#!/usr/bin/env node
"use strict";

/*
 * #4193 — offline regression for the Slides print asset wait.
 *
 * The PDF command prints the HTML export in the browser. Before printing it
 * must wait for images to load/decode and fonts to be ready, then report a
 * failed picture with its slide number and offer a retry. This test boots the
 * real `08_toolbar.js` helpers in a tiny DOM sandbox (no browser, server or
 * cargo) and covers cold cache, slow images, decode failure and missing fonts.
 *
 * Run: node botui/ui/suite/tests/issue_4193_slides_print_assets_offline.js
 */

const fs = require("fs");
const path = require("path");
const vm = require("vm");

const SUITE = path.resolve(__dirname, "..");
const TOOLBAR = path.join(SUITE, "slides", "modules", "08_toolbar.js");
const LOCALES = path.resolve(SUITE, "..", "..", "..", "botlib", "locales");
const LOCALE_NAMES = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];

let passed = 0;
const failures = [];

function check(condition, label) {
  if (condition) {
    passed += 1;
    return;
  }
  failures.push(label);
  console.error("FAIL " + label);
}

function fakeImage(options) {
  const opts = options || {};
  const listeners = {};
  const src = opts.src || "data:image/png;base64,AA==";
  const image = {
    complete: !!opts.complete,
    naturalWidth: opts.naturalWidth === undefined ? 16 : opts.naturalWidth,
    src: src,
    getAttribute: function (name) {
      return name === "src" ? src : null;
    },
    addEventListener: function (type, handler) {
      listeners[type] = listeners[type] || [];
      listeners[type].push(handler);
    },
    emit: function (type) {
      (listeners[type] || []).forEach(function (handler) { handler(); });
    },
  };
  if (opts.decode) image.decode = opts.decode;
  return image;
}

function makeHolder(slides) {
  return {
    _html: "",
    set innerHTML(value) { this._html = String(value); },
    get innerHTML() { return this._html; },
    querySelectorAll: function (selector) {
      if (selector === ".slide") return slides;
      if (selector === "img") {
        return slides.reduce(function (all, slide) {
          return all.concat(slide.querySelectorAll("img"));
        }, []);
      }
      return [];
    },
  };
}

function makeSlide(images) {
  return {
    querySelectorAll: function (selector) {
      return selector === "img" ? images : [];
    },
  };
}

function boot(holder, fonts) {
  const document = {
    readyState: "loading",
    addEventListener: function () {},
    createElement: function () { return holder; },
    fonts: fonts || { ready: Promise.resolve() },
  };
  const context = {
    console: { log() {}, error() {}, warn() {} },
    Promise: Promise,
    Object: Object,
    Array: Array,
    String: String,
    Number: Number,
    Math: Math,
    JSON: JSON,
    RegExp: RegExp,
    Error: Error,
    Date: Date,
    setTimeout: setTimeout,
    clearTimeout: clearTimeout,
    document: document,
  };
  context.window = context;
  vm.createContext(context);
  vm.runInContext(fs.readFileSync(TOOLBAR, "utf8"), context, { filename: TOOLBAR });
  return context;
}

function delay(ms) {
  return new Promise(function (resolve) { setTimeout(resolve, ms); });
}

async function main() {
  const html = "<!DOCTYPE html><html><body></body></html>";

  // Cold cache: a picture that has not finished loading blocks the wait until
  // its load event fires (including a pending decode()).
  {
    const img = fakeImage({ complete: false, decode: function () { return Promise.resolve(); } });
    const holder = makeHolder([makeSlide([]), makeSlide([img])]);
    const window = boot(holder);
    let settled = false;
    let result = null;
    const pending = window.GBSlidesPrint.waitForAssets(html, { timeoutMs: 500 }).then(function (value) {
      settled = true;
      result = value;
    });
    await delay(5);
    check(!settled, "cold cache waits for the picture load event");
    img.emit("load");
    await pending;
    check(settled && result && result.failures.length === 0, "a loaded picture resolves cleanly");
  }

  // Slow/missing image: the image never fires load, so the timeout reports
  // the exact slide and image ordinal instead of printing an empty box.
  {
    const ready = fakeImage({ complete: true, naturalWidth: 8 });
    const slow = fakeImage({ complete: false });
    const slides = [makeSlide([]), makeSlide([]), makeSlide([]), makeSlide([]), makeSlide([]), makeSlide([ready, slow])];
    const holder = makeHolder(slides);
    const window = boot(holder);
    const result = await window.GBSlidesPrint.waitForAssets(html, { timeoutMs: 20 });
    check(result.timedOut === true, "slow image hits the bounded wait timeout");
    check(
      result.failures.length === 1 &&
        result.failures[0].slide === 6 &&
        result.failures[0].index === 2,
      "failed asset is reported with slide number and image ordinal: " + JSON.stringify(result.failures),
    );
  }

  // Image decode is awaited; a decode rejection counts as the failed asset.
  {
    let releaseDecode;
    const img = fakeImage({
      complete: true,
      decode: function () {
        return new Promise(function (resolve) { releaseDecode = resolve; });
      },
    });
    const window = boot(makeHolder([makeSlide([img])]));
    let settled = false;
    const pending = window.GBSlidesPrint.waitForAssets(html, { timeoutMs: 500 }).then(function (value) {
      settled = true;
      return value;
    });
    await delay(5);
    check(!settled, "the wait awaits image decoding before print");
    releaseDecode();
    const result = await pending;
    check(result.failures.length === 0, "decoded picture resolves without a false failure");
  }
  {
    const img = fakeImage({
      complete: true,
      decode: function () { return Promise.reject(new Error("bad pixels")); },
    });
    const window = boot(makeHolder([makeSlide([]), makeSlide([img])]));
    const result = await window.GBSlidesPrint.waitForAssets(html, { timeoutMs: 500 });
    check(
      result.failures.length === 1 && result.failures[0].slide === 2 && result.failures[0].index === 1,
      "decode failure reports its slide and image",
    );
  }

  // Missing fonts: document.fonts.ready rejection resolves rather than hangs.
  {
    const img = fakeImage({ complete: true });
    const fonts = { ready: Promise.reject(new Error("missing font")) };
    const window = boot(makeHolder([makeSlide([img])]), fonts);
    const result = await window.GBSlidesPrint.waitForAssets(html, { timeoutMs: 500 });
    check(result.fontsFailed === true && result.failures.length === 0, "missing font is awaited and surfaced");
  }
  {
    const img = fakeImage({ complete: true });
    const fonts = { ready: new Promise(function () {}) };
    const window = boot(makeHolder([makeSlide([img])]), fonts);
    const result = await window.GBSlidesPrint.waitForAssets(html, { timeoutMs: 20 });
    check(result.timedOut === true, "never-blocking timeout survives an unresolved font promise");
  }

  // Source contract: print failure uses slide-scoped text and a persistent
  // toast retry, and every locale catalog carries the new keys.
  const source = fs.readFileSync(TOOLBAR, "utf8");
  [
    "function gbWaitForSlidesPrintAssets",
    "document.fonts",
    "img.decode",
    "slides-export-asset-slide",
    "slides-export-images-warn",
    "slides-export-retry-print",
    "retry: retry",
    "persistent: true",
    "GB_SLIDES_PRINT_ASSET_TIMEOUT_MS = 15000",
  ].forEach(function (needle) {
    check(source.indexOf(needle) !== -1, "toolbar print path keeps " + needle);
  });
  check(!source.includes("var timer = setTimeout(finish, 3500)"), "old generic 3.5s wait is gone");
  LOCALE_NAMES.forEach(function (locale) {
    const catalog = path.join(LOCALES, locale, "slides-animation.ftl");
    const text = fs.existsSync(catalog) ? fs.readFileSync(catalog, "utf8") : "";
    ["slides-export-images-warn", "slides-export-asset-slide", "slides-export-retry-print"].forEach(function (key) {
      check(text.indexOf(key + " =") !== -1, locale + " catalog carries " + key);
    });
  });

  if (failures.length) {
    console.error(passed + " passed, " + failures.length + " failed");
    process.exit(1);
  }
  console.log(passed + " passed");
}

main().catch(function (error) {
  console.error(error && error.stack ? error.stack : error);
  process.exit(1);
});
