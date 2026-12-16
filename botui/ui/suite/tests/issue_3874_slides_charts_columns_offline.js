#!/usr/bin/env node
"use strict";

/*
 * #3874 — the chart data grid let each series header drift away from its data
 * column (independent flex rows) and named every numeric field "Value".
 *
 * Root cause: 82_charts_editor.js put a name input plus a Remove button in the
 * header cell while data rows held bare inputs, and slides-charts.css sized the
 * two row kinds independently (`display: flex` + per-cell `min-width`).
 *
 * The fix gives the header and every data row one explicit shared track list
 * (`--gbch-template`, derived from the series count), keeps the Remove button
 * inside its series column, and labels each numeric field with its series and
 * category through the locale catalogs.
 *
 * This regression drives the shipped modules in a Node vm over the shared DOM
 * stub (no server, browser, database or cargo):
 *   - header cell i and data cell i address the same series, proven by editing
 *     each column and reading the saved model;
 *   - three, six and renamed series, renamed categories and removed series keep
 *     one column each;
 *   - every numeric field has a unique catalog label naming series + category
 *     and relabels in place when a name changes;
 *   - the stylesheet shares one grid template and scrolls horizontally.
 *
 * Pixel geometry (getBoundingClientRect x positions at 1440x900 and 390x844)
 * still needs Chrome/Firefox; no layout engine exists in Node.
 *
 * Run: node botui/ui/suite/tests/issue_3874_slides_charts_columns_offline.js
 */

var fs = require("fs");
var path = require("path");
var vm = require("vm");
var fixture = require("./lib/slides_ai_fixture");

var El = fixture.El;

var SUITE = path.resolve(__dirname, "..");
var MODULES = path.join(SUITE, "slides", "modules");
var MODULE_FILES = [
  "75_charts_state.js",
  "76_charts_style.js",
  "77_charts_render_basic.js",
  "78_charts_render_circular.js",
  "79_charts_render_cartesian.js",
  "80_charts_linking.js",
  "81_charts_dialog.js",
  "82_charts_editor.js",
  "83_charts_editor_panels.js"
];
var CSS = fs.readFileSync(path.join(SUITE, "slides", "slides-charts.css"), "utf8");

var passed = 0;
var failed = 0;

function check(condition, label, detail) {
  if (condition) { passed += 1; return; }
  failed += 1;
  console.error("FAIL:", label, detail === undefined ? "" : JSON.stringify(detail));
}

function test(name, fn) {
  try {
    fn();
  } catch (error) {
    failed += 1;
    console.error("FAIL:", name, "::", error && error.message ? error.message : error);
  }
}

function silent() {
  return { log: function () {}, warn: function () {}, error: function () {} };
}

function makeWorld(options) {
  options = options || {};
  var doc = fixture.makeDocument();
  var win = fixture.makeWindow();
  var realCreate = doc.createElement;

  /* Real browsers expose HTMLLabelElement.control as a getter-only accessor. */
  doc.createElement = function (tag) {
    var node = realCreate(tag);
    if (String(tag).toLowerCase() === "label") {
      Object.defineProperty(node, "control", {
        enumerable: true,
        get: function () {
          var found = null;
          (node.children || []).some(function (child) {
            if (child.tagName && /^(INPUT|SELECT|TEXTAREA)$/.test(child.tagName)) {
              found = child;
              return true;
            }
            return false;
          });
          return found;
        }
      });
    }
    return node;
  };
  doc.createElementNS = function (ns, tag) { return realCreate(tag); };

  var app = El("div");
  app.id = "slides-app";
  var host = El("div");
  host.id = "slides-modal-container";
  app.appendChild(host);
  var trigger = El("button");
  trigger.id = "slChartsBtn";
  trigger.setAttribute("data-i18n", "slides-charts-open");
  doc.body.appendChild(app);
  doc.body.appendChild(trigger);

  win.gbT = options.translate || function (key, fallback) { return fallback; };
  win.GBSlidesMasters = {
    state: { themes: { t1: { flat: { "color.accent1": "#336699" } } }, master: { defaultThemeId: "t1" } },
    view: function (raw) { return raw; }
  };

  var sandbox = { window: win, document: doc, console: silent(), Date: Date };
  var context = vm.createContext(sandbox);
  vm.runInContext(fs.readFileSync(path.join(MODULES, "04d_dialog_layer.js"), "utf8"), context,
    { filename: "04d_dialog_layer.js" });
  MODULE_FILES.forEach(function (file) {
    vm.runInContext(fs.readFileSync(path.join(MODULES, file), "utf8"), context, { filename: file });
  });

  return { doc: doc, win: win, host: host, trigger: trigger, C: win.GBSlidesCharts };
}

function fire(world, node, type, init) {
  return fixture.fire(world, node, type, init || {});
}

function click(world, node) {
  return fire(world, node, "click");
}

function byKey(root, keyName) {
  return root.querySelector('[data-i18n="' + keyName + '"]');
}

function open(world) {
  world.trigger.focus();
  return world.C.editor.open(null, 0);
}

function withEditor(options, fn) {
  var world = makeWorld(options);
  var api = open(world);
  try {
    fn(world, api);
  } finally {
    api.close();
  }
}

function rows(api) {
  return api.root.querySelectorAll(".gbch-grid-row");
}

function headerCells(api) {
  return rows(api)[0].children;
}

function bodyRows(api) {
  return rows(api).slice(1);
}

function nameInput(api, index) {
  return headerCells(api)[index + 1].children[0];
}

function removeButton(api, index) {
  return headerCells(api)[index + 1].children[1];
}

function categoryInput(api, rowIndex) {
  return bodyRows(api)[rowIndex].children[0];
}

function valueInput(api, rowIndex, seriesIndex) {
  return bodyRows(api)[rowIndex].children[seriesIndex + 1];
}

function typeInto(world, node, value) {
  node.value = value;
  fire(world, node, "input");
}

function addSeries(world, api, times) {
  for (var i = 0; i < times; i += 1) {
    click(world, byKey(api.root, "slides-charts-add-series"));
  }
}

function saveLast(world, api) {
  click(world, byKey(api.footer, "slides-charts-save"));
  var list = world.C.list();
  return list[list.length - 1];
}

function allValueInputs(api) {
  var out = [];
  bodyRows(api).forEach(function (row) {
    Array.prototype.slice.call(row.children, 1).forEach(function (input) { out.push(input); });
  });
  return out;
}

function cssRule(selector) {
  var at = CSS.indexOf(selector + " {");
  if (at < 0) return "";
  var end = CSS.indexOf("}", at);
  return end < 0 ? CSS.slice(at) : CSS.slice(at, end + 1);
}

/* 1. Shared widths: one track list, one template, horizontal scrolling. */
test("header and every data row share one column template", function () {
  withEditor({}, function (world, api) {
    var grid = api.root.querySelector(".gbch-grid");
    check(!!grid, "the data grid renders");
    check(grid.style["--gbch-template"] ===
      "repeat(2, minmax(var(--gbch-track-min, 132px), 1fr))",
      "the grid publishes one track per category/name column plus one per series",
      grid.style["--gbch-template"]);
    check(grid.style["--gbch-cols"] === "2", "the grid knows how many columns it has",
      grid.style["--gbch-cols"]);

    var gridRows = rows(api);
    check(gridRows.length === 4, "header plus three default categories", gridRows.length);
    check(gridRows.every(function (row) {
      return String(row.className).split(/\s+/).indexOf("gbch-grid-row") >= 0;
    }), "every row consumes the shared template");
    check(headerCells(api).length === 2, "header has the category column plus one series",
      headerCells(api).length);
    check(bodyRows(api).every(function (row) { return row.children.length === 2; }),
      "every category row has the category column plus one value column");
    check(bodyRows(api).filter(function (row) {
      return row.children[0].tagName !== "INPUT";
    }).length === 0, "category inputs keep their row-level position (no extra wrappers)");

    var row = cssRule(".gbch-grid-row");
    var cell = cssRule(".gbch-grid-cell");
    var field = cssRule(".gbch-grid-row input");
    check(cssRule(".gbch-grid").indexOf("overflow-x: auto") >= 0,
      "the grid scrolls horizontally instead of squeezing columns");
    check(row.indexOf("display: grid") >= 0, "rows are laid out with grid", row);
    check(row.indexOf("grid-template-columns: var(--gbch-template") >= 0,
      "rows read the one shared template", row);
    check(row.indexOf("min-width: calc(var(--gbch-cols") >= 0,
      "rows keep a floor width so six series scroll", row);
    check(row.indexOf("display: flex") < 0, "rows no longer size columns independently", row);
    check(cell.indexOf("min-width: 130px") < 0,
      "header cells no longer force an independent 130px column", cell);
    check(field.indexOf("max-width: 130px") < 0,
      "value inputs no longer cap themselves at a different width", field);
    check(field.indexOf("width: 100%") >= 0,
      "value inputs fill exactly one shared track", field);
    check(CSS.indexOf(".gbch-grid { --gbch-track-min: 112px; }") >= 0,
      "narrow viewports keep the scroll floor by lowering one token, not per-cell widths");
  });
});

/* 2. Column identity: editing header i and row cells i writes series i. */
test("each series header owns its own data column", function () {
  withEditor({}, function (world, api) {
    addSeries(world, api, 2);
    check(headerCells(api).length === 4, "three series plus the category column",
      headerCells(api).length);
    check(bodyRows(api).every(function (row) { return row.children.length === 4; }),
      "every data row carries one cell per series");

    typeInto(world, nameInput(api, 0), "Alpha");
    typeInto(world, nameInput(api, 1), "Beta");
    typeInto(world, nameInput(api, 2), "Gamma");
    typeInto(world, valueInput(api, 0, 0), "11");
    typeInto(world, valueInput(api, 0, 1), "22");
    typeInto(world, valueInput(api, 0, 2), "33");
    typeInto(world, valueInput(api, 1, 0), "44");
    typeInto(world, valueInput(api, 1, 1), "55");
    typeInto(world, valueInput(api, 1, 2), "66");

    var saved = saveLast(world, api);
    check(!!saved, "the chart saves");
    if (!saved) return;
    check(saved.series.map(function (series) { return series.name; }).join(",") === "Alpha,Beta,Gamma",
      "header i renamed series i", saved.series.map(function (series) { return series.name; }));
    check(saved.series[0].values[0] === 11 && saved.series[1].values[0] === 22 &&
      saved.series[2].values[0] === 33, "row 1 column i wrote series i", saved.series.map(function (series) {
        return series.values[0];
      }));
    check(saved.series[0].values[1] === 44 && saved.series[1].values[1] === 55 &&
      saved.series[2].values[1] === 66, "row 2 column i wrote series i", saved.series.map(function (series) {
        return series.values[1];
      }));

    var grid = api.root.querySelector(".gbch-grid");
    check(grid.style["--gbch-template"].indexOf("repeat(4,") === 0,
      "adding series widens the shared template", grid.style["--gbch-template"]);
  });
});

/* 3. Numeric fields are named by series + category through the catalog. */
test("numeric fields announce category and series", function () {
  var seen = [];
  withEditor({
    translate: function (key, fallback) {
      seen.push(key);
      return key === "slides-charts-value-labelled" ? "LOC " + fallback : fallback;
    }
  }, function (world, api) {
    addSeries(world, api, 2);
    typeInto(world, nameInput(api, 0), "Revenue");
    typeInto(world, nameInput(api, 1), "Costs");
    typeInto(world, nameInput(api, 2), "Margin");
    typeInto(world, categoryInput(api, 0), "January");
    typeInto(world, categoryInput(api, 1), "February");

    check(valueInput(api, 0, 0).getAttribute("aria-label") ===
      "LOC Value for Revenue, January", "cell labels series and category via the catalog",
      valueInput(api, 0, 0).getAttribute("aria-label"));
    check(seen.indexOf("slides-charts-value-labelled") >= 0,
      "the label comes from a catalog key, not a literal");
    check(nameInput(api, 1).getAttribute("aria-label") === "Series 2 name",
      "the header input names its series number", nameInput(api, 1).getAttribute("aria-label"));
    check(removeButton(api, 1).getAttribute("aria-label") === "Remove series 2",
      "the Remove button names the series it removes",
      removeButton(api, 1).getAttribute("aria-label"));
    check(categoryInput(api, 0).getAttribute("aria-label") === "Category 1",
      "the category input names its row", categoryInput(api, 0).getAttribute("aria-label"));

    var labels = allValueInputs(api).map(function (input) {
      return input.getAttribute("aria-label");
    });
    check(labels.length === 9, "three series by three categories give nine value fields",
      labels.length);
    check(labels.filter(function (label) { return label === "Value"; }).length === 0,
      "no field is still called Value", labels.filter(function (label) { return label === "Value"; }));
    check(new Set(labels).size === labels.length, "every value field has a distinct name",
      labels.filter(function (label, index) { return labels.indexOf(label) !== index; }));

    var cell = valueInput(api, 0, 0);
    typeInto(world, nameInput(api, 0), "Receita");
    check(valueInput(api, 0, 0) === cell,
      "renaming a series relabels in place, without replacing the field");
    check(cell.getAttribute("aria-label") === "LOC Value for Receita, January",
      "the renamed series relabels its dependent fields", cell.getAttribute("aria-label"));

    typeInto(world, nameInput(api, 2), "");
    check(valueInput(api, 0, 2).getAttribute("aria-label") === "LOC Value for Series 3, January",
      "an empty series name falls back to its series number",
      valueInput(api, 0, 2).getAttribute("aria-label"));
  });
});

/* 4. Remove stays attached to its series column. */
test("removal keeps its series association", function () {
  withEditor({}, function (world, api) {
    addSeries(world, api, 2);
    typeInto(world, nameInput(api, 0), "A");
    typeInto(world, nameInput(api, 1), "B");
    typeInto(world, nameInput(api, 2), "C");
    typeInto(world, valueInput(api, 0, 0), "1");
    typeInto(world, valueInput(api, 0, 1), "2");
    typeInto(world, valueInput(api, 0, 2), "3");
    typeInto(world, valueInput(api, 1, 0), "4");
    typeInto(world, valueInput(api, 1, 1), "5");
    typeInto(world, valueInput(api, 1, 2), "6");

    click(world, removeButton(api, 1));

    check(headerCells(api).length === 3, "removing a series drops one header column",
      headerCells(api).length);
    check(nameInput(api, 0).value === "A" && nameInput(api, 1).value === "C",
      "the remaining headers are the other two series",
      [nameInput(api, 0).value, nameInput(api, 1).value]);
    check(removeButton(api, 1).getAttribute("aria-label") === "Remove series 2",
      "Remove buttons renumber with their columns", removeButton(api, 1).getAttribute("aria-label"));

    var saved = saveLast(world, api);
    check(!!saved, "the chart saves after removal");
    if (!saved) return;
    check(saved.series.map(function (series) { return series.name; }).join(",") === "A,C",
      "series B is gone and A/C survive", saved.series.map(function (series) { return series.name; }));
    check(saved.series[0].values.slice(0, 2).join(",") === "1,4" &&
      saved.series[1].values.slice(0, 2).join(",") === "3,6",
      "each surviving series keeps its own values", saved.series.map(function (series) {
        return series.values;
      }));
  });
});

/* 5. Six series, narrow width, scrolling contract. */
test("six series keep seven distinct columns", function () {
  withEditor({}, function (world, api) {
    addSeries(world, api, 5);
    check(headerCells(api).length === 7, "six series plus the category column",
      headerCells(api).length);
    check(bodyRows(api).every(function (row) { return row.children.length === 7; }),
      "all three category rows carry six value columns");
    var grid = api.root.querySelector(".gbch-grid");
    check(grid.style["--gbch-template"].indexOf("repeat(7,") === 0,
      "the shared template grows with the series count", grid.style["--gbch-template"]);
    check(grid.style["--gbch-cols"] === "7", "the scroll floor uses the same count",
      grid.style["--gbch-cols"]);

    var labels = allValueInputs(api).map(function (input) {
      return input.getAttribute("aria-label");
    });
    check(labels.length === 18, "six series by three categories give eighteen value fields",
      labels.length);
    check(new Set(labels).size === labels.length, "all eighteen fields are distinguishable");
    check(valueInput(api, 2, 5).getAttribute("aria-label") === "Value for Series 6, Q3",
      "the last cell names its own series and category",
      valueInput(api, 2, 5).getAttribute("aria-label"));
  });
});

console.log("issue_3874_slides_charts_columns_offline: " + passed + " passed, " + failed + " failed");
process.exit(failed === 0 ? 0 : 1);
