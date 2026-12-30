#!/usr/bin/env node
"use strict";
/*
 * #4245 — offline regression for the ordinary Slides Save control.
 *
 * Covers the missing #slidesSaveBtn toolbar control, its command priority and
 * pinning beside the distinct #slidesSavePptxBtn save-a-copy action, localized
 * labels in all ten catalogs, duplicate-ID checks for the shell and presenter
 * views, the 01_persistence.js click/title-blur binding and fail-closed state,
 * and the live 01b_save_close.js Save button + Ctrl/Cmd+S wiring.
 *
 * Run: node botui/ui/suite/tests/issue_4245_slides_save_offline.js
 */

const fs = require("fs");
const path = require("path");
const H = require("./shared_ui_harness.js");

const SUITE = path.resolve(__dirname, "..");
const REPO = path.resolve(SUITE, "..", "..", "..");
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

function read(rel) {
  return fs.readFileSync(path.join(REPO, rel), "utf8");
}

function tick(ms) {
  return new Promise(function (resolve) { setTimeout(resolve, ms || 20); });
}

function jsonResponse(status, body) {
  return Promise.resolve({
    ok: status >= 200 && status < 300,
    status: status,
    json: function () { return Promise.resolve(body); }
  });
}

function makeSlidesPersistenceSandbox(options) {
  const opts = options || {};
  const doc = H.makeDocument();
  doc.cookie = opts.cookie === undefined ? "csrf_token=csrf.4245" : opts.cookie;
  const root = doc.createElement("div");
  root.id = "slides-app";
  root.setAttribute("id", "slides-app");
  root.setAttribute("data-gb-app", "slides");
  doc.body.appendChild(root);

  let title = null;
  if (opts.title !== false) {
    title = doc.createElement("input");
    title.id = "presTitle";
    title.value = opts.titleValue || "Board deck";
    root.appendChild(title);
    root._map["#presTitle"] = title;
  }
  const status = doc.createElement("span");
  status.id = "slides-tools-status";
  root.appendChild(status);
  root._map["#slides-tools-status"] = status;

  let button = null;
  if (opts.button !== false) {
    button = doc.createElement("button");
    button.id = "slidesSaveBtn";
    root.appendChild(button);
    root._map["#slidesSaveBtn"] = button;
  }
  doc.querySelector = function (selector) {
    if (selector === '[data-gb-app="slides"]') return root;
    return null;
  };
  doc.querySelectorAll = function () { return []; };
  doc.getElementById = function (id) {
    if (id === "slides-app") return root;
    return doc._ids[id] || null;
  };

  const calls = [];
  const sandbox = H.makeSandbox(doc);
  sandbox.context.getSlidesPresentationId = function () {
    return opts.deckId === undefined ? "deck-4245" : opts.deckId;
  };
  sandbox.context.__SLIDES_PRESENTATION_ID = "deck-4245";
  if (opts.fetch !== false) {
    sandbox.context.fetch = function (url, init) {
      const body = init && init.body ? JSON.parse(init.body) : null;
      calls.push({ url: url, method: (init && init.method) || "GET", body: body, headers: (init && init.headers) || {} });
      if (opts.fetchImpl) return opts.fetchImpl(url, init, calls);
      return jsonResponse(200, {
        success: true,
        id: (body && body.id) || "deck-4245",
        target: { bucket: "gbo", path: "users/u/presentations/deck-4245.pptx", in_place: true },
        fidelity: "preserved",
        model_revision: 1798149333485
      });
    };
  }
  return { doc, root, title, button, status, sandbox, raw: sandbox.raw, calls };
}

function makeLiveSaveSandbox(options) {
  const opts = options || {};
  const doc = H.makeDocument();
  doc.cookie = "csrf_token=csrf.4245";
  const root = doc.createElement("div");
  root.id = "slides-app";
  root.setAttribute("id", "slides-app");
  root.setAttribute("data-gb-app", "slides");
  doc.body.appendChild(root);

  const title = doc.createElement("input");
  title.id = "presTitle";
  title.value = opts.titleValue || "Board deck";
  root.appendChild(title);
  root._map["#presTitle"] = title;

  const button = doc.createElement("button");
  button.id = "slidesSaveBtn";
  root.appendChild(button);
  root._map["#slidesSaveBtn"] = button;

  const status = doc.createElement("span");
  status.id = "slides-tools-status";
  root.appendChild(status);
  root._map["#slides-tools-status"] = status;
  root._map["#saveStatus"] = null;

  doc.querySelector = function (selector) {
    if (selector === '[data-gb-app="slides"]') return root;
    return null;
  };
  doc.querySelectorAll = function () { return []; };
  doc.getElementById = function (id) {
    if (id === "slides-app") return root;
    return doc._ids[id] || null;
  };

  const calls = [];
  const sandbox = H.makeSandbox(doc);
  const raw = sandbox.raw;
  raw.__SLIDES_PRESENTATION_ID = "deck-4245";
  raw.getSlidesPresentationId = function () { return opts.deckId || "deck-4245"; };
  raw.gbSlidesDeckMeta = function () {
    return opts.meta || {
      id: "deck-4245",
      persisted: true,
      saveTarget: { bucket: "gbo", path: "users/u/presentations/deck-4245.pptx", in_place: true }
    };
  };
  raw.gbSlidesCaptureDeckPayload = function (id, name) {
    return {
      id: id,
      name: name || "Board deck",
      slides: [{ id: "slide-1", elements: [] }]
    };
  };
  raw.fetch = function (url, init) {
    const body = init && init.body ? JSON.parse(init.body) : null;
    calls.push({ url: url, method: (init && init.method) || "GET", body: body, headers: (init && init.headers) || {} });
    if (opts.fetchImpl) return opts.fetchImpl(url, init, calls);
    return jsonResponse(200, {
      success: true,
      id: (body && body.id) || "deck-4245",
      target: { bucket: "gbo", path: "users/u/presentations/deck-4245.pptx", in_place: true },
      fidelity: "preserved",
      model_revision: 1798149333485
    });
  };
  H.load(path.join("slides", "modules", "01b_save_close.js"), sandbox);
  return { doc, root, title, button, status, sandbox, raw, calls };
}

async function main() {
  const html = read("botui/ui/suite/slides/slides.html");
  const overflow = read("botui/ui/suite/slides/modules/08_toolbar_overflow.js");
  const css = read("botui/ui/suite/slides/slides.css");
  const persistence = read("botui/ui/suite/slides/modules/01_persistence.js");
  const saveClose = read("botui/ui/suite/slides/modules/01b_save_close.js");

  // 1. The ordinary Save control exists once, is accessible/localized, is
  // pinned with its own command priority, and precedes the distinct copy.
  {
    const saveTags = html.match(/<button\b[^>]*\bid="slidesSaveBtn"[^>]*>/g) || [];
    const copyTags = html.match(/<button\b[^>]*\bid="slidesSavePptxBtn"[^>]*>/g) || [];
    check(saveTags.length === 1, "slides.html contains exactly one #slidesSaveBtn button");
    check(copyTags.length === 1, "slides.html keeps exactly one #slidesSavePptxBtn button");
    const saveTag = saveTags[0] || "";
    const copyTag = copyTags[0] || "";
    check(/type="button"/.test(saveTag), "#slidesSaveBtn is a real type=button control");
    check(/\btitle="Save"/.test(saveTag) && /\baria-label="Save"/.test(saveTag),
      "#slidesSaveBtn carries title and aria-label");
    check(/data-i18n-title="action-save"/.test(saveTag) &&
      /data-i18n-aria-label="action-save"/.test(saveTag),
      "#slidesSaveBtn uses the shared action-save i18n key for title and aria-label");
    check(/aria-keyshortcuts="Control\+S"/.test(saveTag),
      "#slidesSaveBtn advertises Control+S");
    check(/data-command-priority="59"/.test(saveTag) &&
      /data-command-pinned="true"/.test(saveTag),
      "#slidesSaveBtn has command priority 59 and is pinned");
    check(/data-command-priority="60"/.test(copyTag) &&
      /data-command-pinned="true"/.test(copyTag) &&
      /data-i18n-title="docs-save-copy"/.test(copyTag) &&
      /data-i18n-aria-label="docs-save-copy"/.test(copyTag) &&
      /aria-keyshortcuts="Control\+Shift\+S"/.test(copyTag),
      "#slidesSavePptxBtn remains the distinct pinned Save a copy action");
    check(html.indexOf('id="slidesSaveBtn"') < html.indexOf('id="slidesSavePptxBtn"'),
      "ordinary Save is ordered before Save a copy in the toolbar");
    check(html.indexOf('id="slidesSavePptxBtn"') < html.indexOf('id="exportBtn"'),
      "Save a copy remains inside the Export command group before Export");
    check(/function isPinnedCommand\(el\)/.test(overflow) &&
      /el\.id === "slidesSaveBtn" \|\| el\.id === "slidesSavePptxBtn"/.test(overflow) &&
      /if \(isPinnedCommand\(el\)\) continue;/.test(overflow),
      "toolbar overflow pins both ordinary Save and Save a copy");
    check(/\[data-command-pinned="true"\]\s*\{\s*flex:\s*0 0 auto;\s*\}/.test(css),
      "pinned commands keep their flex box in slides.css");
  }

  // 2. action-save and docs-save-copy exist in all ten locales.
  {
    const locales = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];
    function countKey(file, key) {
      return read(file).split(/\r?\n/).filter(function (line) {
        return line.indexOf(key + " = ") === 0;
      }).length;
    }
    function valueOf(file, key) {
      var line = read(file).split(/\r?\n/).find(function (item) {
        return item.indexOf(key + " = ") === 0;
      });
      return line ? line.slice((key + " = ").length).trim() : "";
    }
    locales.forEach(function (locale) {
      const common = path.join("botlib", "locales", locale, "common.ftl");
      const desktop = path.join("botlib", "locales", locale, "desktop.ftl");
      check(countKey(common, "action-save") === 1,
        locale + "/common.ftl defines action-save exactly once");
      check(valueOf(common, "action-save").length > 0,
        locale + "/common.ftl has a non-empty action-save");
      check(countKey(desktop, "docs-save-copy") === 1,
        locale + "/desktop.ftl defines docs-save-copy exactly once");
    });
    check(valueOf("botlib/locales/pt-BR/common.ftl", "action-save") === "Salvar",
      "pt-BR action-save is localized");
  }

  // 3. No duplicate IDs in the shell or in runtime presentation/presenter
  // panels that mount alongside it.
  {
    const ids = [];
    const re = /\bid="([^"]+)"/g;
    let match;
    while ((match = re.exec(html))) ids.push(match[1]);
    const seen = new Set();
    const dupes = ids.filter(function (id) {
      if (seen.has(id)) return true;
      seen.add(id);
      return false;
    });
    check(dupes.length === 0, "slides.html has no duplicate element IDs (" + dupes.join(", ") + ")");
    ["presTitle", "slidesSaveBtn", "slidesSavePptxBtn", "slidesSaveState", "slides-tools-status"].forEach(function (id) {
      check(ids.indexOf(id) >= 0, "slides.html keeps #" + id);
    });
    const runtimeSources = [
      ["botui/ui/suite/slides/modules/07_presenter.js", ["gb-qa-panel", "gb-slides-presenter-css"]],
      ["botui/ui/suite/slides/modules/99_present_touch.js", ["gb-touch-present"]],
      ["botui/ui/suite/slides/modules/91b_present_chat.js", ["slPresentChatStatus", "slPresentChatBtn", "slPresentNotesChatBtn"]],
      ["botui/ui/suite/slides/modules/91c_present_notes_review.js", ["slPresentNotesPanel"]],
      ["botserver/crates/botslides/src/ui_fragments/panels.rs", ["presenter-panel"]]
    ];
    const shellIds = new Set(ids);
    runtimeSources.forEach(function (entry) {
      const source = read(entry[0]);
      entry[1].forEach(function (id) {
        check(source.indexOf(id) >= 0, entry[0] + " declares its expected " + id);
        check(!shellIds.has(id), entry[0] + " does not duplicate shell ID " + id);
      });
      ["presTitle", "slidesSaveBtn", "slidesSavePptxBtn", "slidesSaveState"].forEach(function (id) {
        check(source.indexOf(id) < 0,
          entry[0] + " does not redeclare shell ID " + id);
      });
    });
    const shared = read("botui/ui/suite/slides/shared.html");
    const sharedIds = [];
    while ((match = re.exec(shared))) sharedIds.push(match[1]);
    check(new Set(sharedIds).size === sharedIds.length,
      "shared.html has no duplicate element IDs");
    check(read("botui/ui/suite/slides/modules/91c_present_notes_review.js").indexOf('PANEL_ID + "-title"') >= 0,
      "presenter notes panel derives its unique title ID from PANEL_ID");
  }

  // 4. Legacy 01_persistence.js click binding and title-blur rename work,
  // report through the shell status region, and send CSRF headers.
  {
    const app = makeSlidesPersistenceSandbox({ titleValue: "Board deck" });
    H.load(path.join("slides", "modules", "01_persistence.js"), app.sandbox);
    app.button.click();
    await tick(25);
    check(app.calls.length === 1 && app.calls[0].url === "/api/slides/save" &&
      app.calls[0].method === "POST" && app.calls[0].body.id === "deck-4245" &&
      app.calls[0].body.name === "Board deck",
      "01_persistence.js Save click posts the current deck id/name");
    check(app.calls[0] && app.calls[0].headers["X-CSRF-Token"] === "csrf.4245",
      "01_persistence.js Save click sends the CSRF token");
    check(app.status.textContent === "Saved",
      "01_persistence.js Save click reports Saved through #slides-tools-status");
    check(app.root.gbBeforeClose && typeof app.root.gbBeforeClose === "function",
      "01_persistence.js still installs the before-close hook");

    const doc = H.makeDocument();
    doc.cookie = "csrf_token=csrf.4245";
    const root = doc.createElement("div");
    root.id = "slides-app";
    doc.body.appendChild(root);
    const title = doc.createElement("input");
    title.id = "presTitle";
    title.value = "Initial";
    const button = doc.createElement("button");
    button.id = "slidesSaveBtn";
    const status = doc.createElement("span");
    status.id = "saveStatus";
    [title, button, status].forEach(function (node) { root.appendChild(node); });
    root._map["#presTitle"] = title;
    root._map["#slidesSaveBtn"] = button;
    root._map["#saveStatus"] = status;
    doc.querySelector = function (selector) {
      if (selector === '[data-gb-app="slides"]') return root;
      return null;
    };
    doc.querySelectorAll = function () { return []; };
    doc.getElementById = function (id) {
      if (id === "slides-app") return root;
      return doc._ids[id] || null;
    };
    const blurSandbox = H.makeSandbox(doc);
    const blurRaw = blurSandbox.raw;
    const blurCalls = [];
    blurRaw.getSlidesPresentationId = function () { return "deck-4245"; };
    blurRaw.fetch = function (url, init) {
      const body = init && init.body ? JSON.parse(init.body) : null;
      blurCalls.push({ url: url, body: body });
      return jsonResponse(200, {
        success: true,
        id: "deck-4245",
        target: { bucket: "gbo", path: "users/u/presentations/deck-4245.pptx", in_place: true }
      });
    };
    H.load(path.join("slides", "modules", "01_persistence.js"), blurSandbox);
    title.value = "Renamed deck";
    (title._listeners.input || []).forEach(function (handler) { handler({ target: title }); });
    (title._listeners.blur || []).forEach(function (handler) {
      handler({ target: title, relatedTarget: null });
    });
    await tick(25);
    check(blurCalls.length === 1 && blurCalls[0].url === "/api/slides/save" &&
      blurCalls[0].body.name === "Renamed deck",
      "title blur after an edit saves the rename once");
    check(status.textContent === "Saved",
      "title-blur rename reaches the Saved state");

    blurCalls.length = 0;
    title.value = "Blurred to Save";
    (title._listeners.input || []).forEach(function (handler) { handler({ target: title }); });
    (title._listeners.blur || []).forEach(function (handler) {
      handler({ target: title, relatedTarget: button });
    });
    await tick(20);
    check(blurCalls.length === 0,
      "title blur into the Save button does not duplicate the click save");
  }

  // 5. 01_persistence.js fails closed when its persisted layer is unavailable
  // and missing optional controls do not abort the script.
  {
    const noFetch = makeSlidesPersistenceSandbox({ fetch: false });
    H.load(path.join("slides", "modules", "01_persistence.js"), noFetch.sandbox);
    noFetch.button.click();
    await tick(20);
    check(noFetch.status.textContent.indexOf("Save failed") >= 0,
      "missing fetch layer fails closed with a visible save failure");
    check(noFetch.status.textContent !== "Saved",
      "missing fetch layer never reports Saved");

    const badId = makeSlidesPersistenceSandbox({ deckId: "" });
    H.load(path.join("slides", "modules", "01_persistence.js"), badId.sandbox);
    badId.button.click();
    await tick(20);
    check(badId.calls.length === 0 && badId.status.textContent.indexOf("Save failed") >= 0,
      "missing presentation id fails closed without posting a fake save");

    const noButton = makeSlidesPersistenceSandbox({ button: false });
    let threw = false;
    try {
      H.load(path.join("slides", "modules", "01_persistence.js"), noButton.sandbox);
    } catch (error) {
      threw = true;
    }
    check(threw === false, "loading 01_persistence.js without #slidesSaveBtn does not throw");
    check(noButton.root.__gbSlidesSaveShortcutBound === true,
      "keyboard save shortcut still binds when the button is absent");

    const delegated = makeSlidesPersistenceSandbox();
    let delegatedCalls = 0;
    delegated.raw.GBSlidesClose = {
      saveNow: function () { delegatedCalls += 1; return Promise.resolve(true); }
    };
    H.load(path.join("slides", "modules", "01_persistence.js"), delegated.sandbox);
    delegated.button.click();
    await tick(10);
    check(delegatedCalls === 1 && delegated.calls.length === 0,
      "01_persistence.js delegates to the live GBSlidesClose.saveNow when present");
  }

  // 6. Live 01b_save_close.js wiring: #slidesSaveBtn and Ctrl/Cmd+S request
  // an ordinary full save (with CSRF), while Ctrl+Shift+S stays Save a copy.
  {
    const app = makeLiveSaveSandbox();
    app.button.click();
    await tick(40);
    check(app.calls.length === 1 && app.calls[0].url === "/api/slides/save" &&
      app.calls[0].method === "POST" && app.calls[0].body.id === "deck-4245" &&
      app.calls[0].body.name === "Board deck" &&
      Array.isArray(app.calls[0].body.slides),
      "live #slidesSaveBtn click posts the ordinary deck save");
    check(app.calls[0] && app.calls[0].headers["X-CSRF-Token"] === "csrf.4245",
      "live ordinary Save sends the CSRF token");
    check(app.raw.GBSlidesClose && typeof app.raw.GBSlidesClose.saveNow === "function",
      "GBSlidesClose exposes the explicit saveNow action");

    let prevented = false;
    (app.root._listeners.keydown || []).forEach(function (handler) {
      handler({
        ctrlKey: true, metaKey: false, altKey: false, shiftKey: false,
        key: "s", target: app.root,
        preventDefault: function () { prevented = true; }
      });
    });
    await tick(40);
    check(prevented === true && app.calls.length === 2 &&
      app.calls[1].url === "/api/slides/save" &&
      app.calls[1].body.id === "deck-4245",
      "Ctrl+S performs an ordinary Save request");
    check(app.calls[1] && app.calls[1].headers["X-CSRF-Token"] === "csrf.4245",
      "Ctrl+S ordinary Save sends the CSRF token");

    let copyPrevented = false;
    (app.root._listeners.keydown || []).forEach(function (handler) {
      handler({
        ctrlKey: true, metaKey: false, altKey: false, shiftKey: true,
        key: "s", target: app.root,
        preventDefault: function () { copyPrevented = true; }
      });
    });
    await tick(20);
    check(copyPrevented === false && app.calls.length === 2,
      "Ctrl+Shift+S is not intercepted by ordinary Save (Save a copy stays distinct)");
    check(/window\.GBSlidesSavePptx\s*=/.test(read("botui/ui/suite/slides/modules/08_toolbar.js")) &&
      /id="slidesSavePptxBtn"/.test(html) &&
      !/GBSlidesSavePptx/.test(persistence),
      "Save a copy remains wired to GBSlidesSavePptx, not the ordinary save");
  }

  // 7. Live ordinary Save fails closed on non-durable/refused responses.
  {
    const refused = makeLiveSaveSandbox({
      fetchImpl: function () {
        return jsonResponse(200, { success: true, id: "deck-4245", fidelity: "not_written" });
      }
    });
    refused.button.click();
    await tick(40);
    check(refused.status.textContent.indexOf("Saved to") < 0 &&
      refused.status.textContent.indexOf("Saved") !== 0 &&
      refused.status.textContent.length > 0,
      "non-durable save response never displays Saved");
    check(refused.raw.GBSlidesClose.hasUnsaved() === true,
      "refused ordinary Save keeps the editor marked unsaved");

    const denied = makeLiveSaveSandbox({
      fetchImpl: function () {
        return jsonResponse(403, {
          error: "This share does not allow this action",
          code: "slides_acl_denied"
        });
      }
    });
    denied.button.click();
    await tick(40);
    check(/permission/i.test(denied.status.textContent) &&
      denied.status.textContent.indexOf("Saved") < 0,
      "denied ordinary Save reports the permission refusal instead of Saved");
    check(denied.raw.GBSlidesClose.hasUnsaved() === true,
      "denied ordinary Save keeps the draft open");
  }

  check(saveClose.indexOf("saveNow") >= 0 &&
    persistence.indexOf('q("#slidesSaveBtn")') >= 0,
    "save modules carry the explicit Save control wiring");

  if (failures.length) {
    console.error("\n" + failures.length + " failure(s), " + passed + " passed");
    process.exit(1);
  }
  console.log("ok — " + passed + " checks passed");
}

main().catch(function (error) {
  console.error(error && error.stack ? error.stack : error);
  process.exit(1);
});
