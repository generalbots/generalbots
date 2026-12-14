"use strict";

var h = require("./00_harness");
var fx = require("./02_sandbox");
var test = h.test;
var knownBug = h.knownBug;
var assert = h.assert;
var equal = h.assertEqual;

test("#2505: shipped command palette loads unmodified and exposes its shell API", function () {
  var f = fx.create();
  assert(f.win.GBCommandPalette, "window.GBCommandPalette missing after module load");
  assert(typeof f.win.GBCommandPalette.toggle === "function", "toggle missing");
  assert(typeof f.win.GBCommandPalette.open === "function", "open missing");
  assert(typeof f.win.GBCommandPalette.close === "function", "close missing");
  assert(f.ctx.window === f.win, "vm window must be the shipped window object");
});

test("#2505: Ctrl+K opens the palette from the shipped catalog and translates via gbT", function () {
  var f = fx.create();
  var shortcut = f.ctrlK();
  equal(f.fetchCalls.length, 1, "catalog fetch count");
  equal(f.fetchCalls[0].url, "/api/apps/catalog", "catalog URL");
  assert(f.overlay(), "no overlay appended");
  assert(f.items().length > 0, "no rendered palette items");
  ["palette-placeholder", "palette-open-app", "palette-kind-app", "palette-hint"].forEach(function (key) {
    assert(f.gbTCalls.some(function (call) { return call.key === key; }), "gbT key not used: " + key);
  });
  equal(shortcut.stopImmediatePropagationCalls, 1, "Ctrl+K must stop immediate propagation");
  equal(shortcut.preventDefaultCalls, 1, "Ctrl+K must prevent the browser default");
  f.ctrlK();
  assert(!f.overlay(), "second Ctrl+K must close the palette");
});

test("#2505: palette query matches across apps and their commands (cross-app surface)", function () {
  var f = fx.create();
  f.ctrlK();
  f.typeQuery("slide");
  var html = f.overlay().innerHTML;
  assert(html.indexOf("Slides") >= 0, "Slides app missing");
  assert(html.indexOf("New deck") >= 0, "Slides command missing");
  assert(f.items().length === 2, "expected exactly app + command, got " + f.items().length);
  f.typeQuery("zzz-no-match-token");
  assert(f.items().length === 0, "no-match query must yield no items");
  assert(f.overlay().innerHTML.indexOf("No matching apps or commands") >= 0, "empty state missing");
});

test("#2505: toolwindow apps are excluded when the registry has normal apps", function () {
  var f = fx.create();
  f.ctrlK();
  assert(f.overlay().innerHTML.indexOf("Vibe tool") < 0, "toolwindow app leaked into palette");
});

knownBug("#2505 KNOWN BUG: catalog fallback re-admits vibe- apps when no normal app remains", function () {
  var vibed = fx.create({ catalog: [{ id: "vibe-project", title: "Vibe Project", commands: [] }] });
  vibed.ctrlK();
  equal(vibed.items().length, 1, "OBSERVED: excluded app reappeared through the fallback");
  assert(vibed.overlay().innerHTML.indexOf("Vibe Project") >= 0,
    "OBSERVED: vibe- prefix leaked into the palette");
  h.note("KNOWN BUG (reported, not patched): js/command-palette.js:58-61 — the empty-registry fallback filters only enabled/compiled, silently undoing the #1312 toolwindow and vibe- exclusions. Apply the same predicate to both lists in production.");
});

test("#2505: keyboard navigation moves the active item and Enter runs it", function () {
  var f = fx.create();
  f.ctrlK();
  var first = f.items()[0];
  assert(first.classList.contains("gb-palette-item-active"), "first item must start active");
  var input = f.overlay().querySelector("#gb-palette-input");
  input.dispatchEvent(f.event({ type: "keydown", key: "ArrowDown", target: input }));
  assert(f.items()[1].classList.contains("gb-palette-item-active"), "ArrowDown must move selection");
  input.dispatchEvent(f.event({ type: "keydown", key: "Enter", target: input }));
  // #3599 — actions rank above applications, so the second row is a command:
  // running it either opens a deep link, launches an app or stages a chat
  // request. The invariant is "Enter runs the selected row exactly once".
  var ran = f.launches.length + f.deepLinks.length + (f.chatInput.value ? 1 : 0);
  equal(ran, 1, "Enter must run the selected row once");
});

test("#2505: a command deep link without placeholders opens the exact app", function () {
  var f = fx.create();
  f.ctrlK();
  f.typeQuery("deck");
  var items = f.items();
  equal(items.length, 2, "app + command expected");
  assert(optionLabels(f)[0].indexOf("New deck") === 0,
    "exact action label must rank before the broader app match");
  var input = f.overlay().querySelector("#gb-palette-input");
  input.dispatchEvent(f.event({ type: "keydown", key: "Enter", target: input }));
  equal(f.deepLinks.length, 1, "deep link count");
  equal(f.deepLinks[0].api, "window", "no-placeholder path must use window.openDeepLink");
  equal(f.deepLinks[0].app, "slides", "deep link app");
  equal(JSON.stringify(f.deepLinks[0].params), "{}", "deep link params");
});

test("#2505: deep-link placeholders are prompted in sequence and collected", function () {
  var f = fx.create();
  f.ctrlK();
  f.typeQuery("Open document");
  equal(f.items().length, 1, "one command expected");
  var input = f.overlay().querySelector("#gb-palette-input");
  input.dispatchEvent(f.event({ type: "keydown", key: "Enter", target: input }));
  equal(f.prompts.length, 1, "one placeholder prompt expected");
  assert(f.prompts[0].indexOf("doc_id") >= 0, "prompt must name the placeholder");
  assert(f.gbTCalls.some(function (call) { return call.key === "palette-value-prompt"; }),
    "prompt translation key used");
  equal(f.deepLinks.length, 1, "deep link count");
  equal(f.deepLinks[0].app, "docs", "deep link app");
  equal(f.deepLinks[0].params.doc_id, "doc-42", "collected value must reach the deep link");
});

test("#2505: optional {key?} placeholders are excluded from prompting", function () {
  var f = fx.create();
  f.ctrlK();
  f.typeQuery("Scoped document");
  equal(f.items().length, 1, "one command expected");
  var input = f.overlay().querySelector("#gb-palette-input");
  input.dispatchEvent(f.event({ type: "keydown", key: "Enter", target: input }));
  equal(f.prompts.length, 1, "only the required placeholder is asked");
  assert(f.prompts[0].indexOf("record?") < 0, "optional placeholder must not be prompted");
  equal(f.deepLinks[0].params.doc_id, "doc-42", "required value collected");
  assert(!Object.prototype.hasOwnProperty.call(f.deepLinks[0].params, "record"),
    "optional value must stay absent");
});

test("#2505: derived endpoint commands are executed through the chat api surface", function () {
  var f = fx.create();
  var chatEvents = 0;
  f.chatInput.addEventListener("input", function () { chatEvents++; });
  f.ctrlK();
  f.typeQuery("Recalculate");
  var input = f.overlay().querySelector("#gb-palette-input");
  input.dispatchEvent(f.event({ type: "keydown", key: "Enter", target: input }));
  assert(f.chatInput.value.indexOf("/api/sheet/recalculate") >= 0, "api path missing in chat text");
  equal(chatEvents, 1, "chat input event must be dispatched");
});

test("#2505: palette HTML-escapes titles from the app catalog", function () {
  var marker = String.fromCharCode(60) + "img src=x" + String.fromCharCode(62);
  var f = fx.create({ catalog: [{ id: "evil", title: marker, commands: [] }] });
  f.ctrlK();
  var html = f.overlay().innerHTML;
  assert(html.indexOf("&lt;img") >= 0, "title must be HTML-escaped");
  assert(html.indexOf(marker) < 0, "raw markup must not reach the palette");
});

test("#2505: guided tours are replayable from the palette with force", function () {
  var f = fx.create({ tourIds: ["drive"] });
  f.ctrlK();
  assert(f.overlay().innerHTML.indexOf("Show tour: Drive") >= 0, "tour result missing");
  assert(f.gbTCalls.some(function (call) { return call.key === "palette-show-tour"; }),
    "tour translation key used");
  assert(f.gbTCalls.some(function (call) { return call.key === "palette-show-tour-hint"; }),
    "tour hint translation key used");
  var match = f.overlay().innerHTML.match(
    /data-index="(\d+)"[^>]*><span class="gb-palette-label"><b>Show tour:/);
  assert(match, "tour item not found");
  var index = parseInt(match[1], 10);
  var tourItem = f.items().filter(function (item) {
    return item.getAttribute("data-index") === String(index);
  })[0];
  assert(tourItem, "tour item node missing");
  tourItem.dispatchEvent(f.event({ type: "click", target: tourItem }));
  equal(f.tourStarts.length, 1, "tour must start once");
  equal(f.tourStarts[0].appId, "drive", "tour app");
  equal(f.tourStarts[0].options.force, true, "tour must replay with force");
});

function optionLabels(f) {
  var html = f.overlay().innerHTML;
  var labels = [];
  var re = /role="option"[^>]*aria-label="([^"]*)"/g;
  var match = re.exec(html);
  while (match) {
    labels.push(match[1]);
    match = re.exec(html);
  }
  return labels;
}

function resultHtml(f) {
  var html = f.overlay().innerHTML;
  var body = html.split('id="gb-palette-body"')[1] || "";
  return body.split('class="gb-palette-footer"')[0];
}

function syntheticCatalog(extra) {
  var catalog = [];
  for (var i = 0; i < 62; i++) {
    catalog.push({
      id: "app-" + i,
      title: "Configurações " + i,
      keywords: "configuracoes ajustes preferencias",
      commands: [
        { name: "app-" + i + "-settings", label: "Settings panel " + i,
          summary: "Opens the settings panel" },
        { name: "app-" + i + "-help", label: "Ajuda " + i, summary: "Opens help",
          category: "help" },
      ],
    });
  }
  catalog.push({
    id: "target", title: "Área de trabalho",
    commands: [{ name: "target-exact", label: "Settings", summary: "Exact action" }],
  });
  return catalog.concat(extra || []);
}

test("#3599: an exact action stays first above more than 60 broad matches", function () {
  var f = fx.create({ catalog: syntheticCatalog() });
  f.ctrlK();
  f.typeQuery("settings");
  var items = f.items();
  equal(items.length, 40, "first page is capped");
  assert(optionLabels(f)[0].indexOf("Settings") === 0, "exact label must be the first row");
  var more = f.overlay().querySelector("#gb-palette-more");
  assert(more, "truncated list must offer more results");
  assert(f.overlay().innerHTML.indexOf("40 of") >= 0, "footer must show the shown/total count");
  more.dispatchEvent(f.event({ type: "click", target: more }));
  assert(f.items().length > 40, "more must widen the page");
  assert(optionLabels(f)[0].indexOf("Settings") === 0, "exact action stays first after widening");
});

test("#3599: identical titles sort deterministically and accents fold", function () {
  var catalog = [];
  for (var i = 0; i < 45; i++) {
    catalog.push({
      id: "dup-" + i, title: "Duplicado",
      commands: [{ name: "dup-" + i + "-run", label: "Settings", summary: "Runs" }],
    });
  }
  var f = fx.create({ catalog: catalog });
  f.ctrlK();
  f.typeQuery("settings");
  var first = optionLabels(f);
  f.typeQuery("zzz-no-match");
  equal(f.items().length, 0, "clear intermediate query");
  f.typeQuery("settings");
  var second = optionLabels(f);
  equal(JSON.stringify(first), JSON.stringify(second), "repeated titles must not swap");
  var accented = fx.create({ catalog: syntheticCatalog() });
  accented.ctrlK();
  accented.typeQuery("configuracoes");
  assert(resultHtml(accented).indexOf("Configurações") >= 0, "accent-folded query must match");
  accented.typeQuery("configurações");
  assert(resultHtml(accented).indexOf("Configurações") >= 0, "accented query must match");
});

test("#3599: unavailable catalog entries stay out of the results", function () {
  var catalog = syntheticCatalog([
    { id: "hidden-app", title: "Hidden settings", hidden: true, commands: [] },
    { id: "internal-app", title: "Internal settings", internal: true, commands: [] },
    { id: "disabled-app", title: "Disabled settings", enabled: false, commands: [] },
  ]);
  var f = fx.create({ catalog: catalog });
  f.ctrlK();
  f.typeQuery("hidden settings");
  equal(f.items().length, 0, "hidden app must be absent");
  f.typeQuery("internal settings");
  equal(f.items().length, 0, "internal app must be absent");
  f.typeQuery("disabled settings");
  equal(f.items().length, 0, "disabled app must be absent");
});

test("#3599: rows stay grouped as action, application and help blocks", function () {
  var f = fx.create({ tourIds: ["drive"] });
  f.ctrlK();
  var html = f.overlay().innerHTML;
  equal(f.overlay().querySelectorAll(".gb-palette-group").length, 3,
    "one contiguous block per group");
  var actions = html.indexOf(">Actions<");
  var apps = html.indexOf(">Applications<");
  var help = html.indexOf(">Help<");
  assert(actions >= 0 && apps >= 0 && help >= 0, "all three group labels render");
  assert(actions < apps && apps < help, "actions, then applications, then help");
  assert(html.indexOf(">Actions<", actions + 1) < 0, "action block is contiguous");
  assert(html.indexOf(">Applications<", apps + 1) < 0, "application block is contiguous");
  assert(html.indexOf(">Help<", help + 1) < 0, "help block is contiguous");
});

test("#3599: the explicit app filter narrows to one app", function () {
  var f = fx.create();
  f.ctrlK();
  var filter = f.overlay().querySelector("#gb-palette-app-filter");
  assert(filter, "app filter missing");
  filter.value = "slides";
  filter.dispatchEvent(f.event({ type: "change", target: filter }));
  var items = f.items();
  equal(items.length, 2, "filtered app plus its command");
  var results = resultHtml(f);
  assert(results.indexOf("Slides") >= 0, "selected app remains");
  assert(results.indexOf("New deck") >= 0, "selected app command remains");
  assert(results.indexOf("Docs") < 0, "other apps are filtered out");
});

test("#3599: destination and required selection are visible", function () {
  var f = fx.create();
  f.ctrlK();
  f.typeQuery("Open document");
  equal(f.items().length, 1, "one command expected");
  var html = f.overlay().innerHTML;
  var results = resultHtml(f);
  assert(results.indexOf("Docs · docs-open") >= 0 || html.indexOf("Docs · docs-open") >= 0,
    "destination must be shown");
  assert(html.indexOf("Needs: doc_id") >= 0, "required selection must be shown");
  assert(optionLabels(f)[0].indexOf("Needs: doc_id") >= 0,
    "screen-reader label must include the required selection");
});

test("#3599: typing alone never runs a command", function () {
  var f = fx.create();
  var opener = f.doc.createElement("input");
  opener.value = "my draft";
  f.doc.body.appendChild(opener);
  opener.focus();
  f.ctrlK();
  f.typeQuery("Recalculate");
  equal(f.deepLinks.length, 0, "no deep link from typing");
  equal(f.launches.length, 0, "no app launch from typing");
  equal(f.chatInput.value, "", "typing must not write to the chat draft");
  var input = f.overlay().querySelector("#gb-palette-input");
  input.dispatchEvent(f.event({ type: "keydown", key: "Escape", target: input }));
  assert(!f.overlay(), "Escape closes");
  equal(f.deepLinks.length, 0, "Escape must not run the command");
  equal(f.chatInput.value, "", "Escape must not touch the chat draft");
});

test("#3599: closing restores the opener focus and keeps the palette draft", function () {
  var f = fx.create();
  var opener = f.doc.createElement("input");
  opener.value = "composer draft";
  f.doc.body.appendChild(opener);
  opener.focus();
  var focusBefore = opener.focusCalls;
  f.ctrlK();
  f.typeQuery("deck");
  var input = f.overlay().querySelector("#gb-palette-input");
  input.dispatchEvent(f.event({ type: "keydown", key: "Escape", target: input }));
  assert(!f.overlay(), "Escape must close the palette");
  equal(f.doc.activeElement, opener, "focus returns to the opener");
  assert(opener.focusCalls > focusBefore, "opener focus was restored");
  equal(opener.value, "composer draft", "underlying draft is untouched");
  f.ctrlK();
  equal(f.overlay().querySelector("#gb-palette-input").value, "deck",
    "reopening restores the palette draft");
});
