"use strict";
(function () {
  var O = window.GBSlidesOutline;
  var STORE = "sections";
  var COLLAPSE = "sections-collapsed";
  var DELIVERY_PREFIX = "slides-delivery:";
  function slideCount() { return O.slides().length; }
  function deckId() { return O.deckId(); }
  function model() { return window.GBSlidesSectionsModel; }
  function clampStart(value) {
    var max = Math.max(0, slideCount() - 1);
    var parsed = typeof value === "number" ? Math.floor(value) : parseInt(value, 10);
    if (!isFinite(parsed) || parsed < 0) parsed = 0;
    return Math.max(0, Math.min(max, parsed));
  }
  function keyAt(index) { return O.slideKeyAt(clampStart(index)); }
  function resolvedStart(section) {
    if (!section) return 0;
    var startKey = section.startKey || section.start_key || "";
    if (startKey) {
      var mapped = O.slideIndexForKey(startKey);
      if (mapped >= 0) return clampStart(mapped);
    }
    return clampStart(section.start);
  }
  function defaultSection() {
    return { id: "default", name: O.t("slides-outline-section-default", "Default section"), start: 0, startKey: keyAt(0), slideIds: [] };
  }
  function cloneList(list) {
    return (list || []).map(function (section) {
      return { id: section.id, name: section.name, start: section.start, startKey: section.startKey,
        slideIds: (section.slideIds || section.slide_ids || []).slice() };
    });
  }
  function warnInvalid(error) {
    try {
      var code = error && error.message ? error.message : "invalid-sections";
      O.status(O.t("slides-persistence-save-failed", "Save failed. Retry before closing.") + " (" + code + ")");
    } catch (ignored) { /* status optional */ }
  }
  function parseStrict(raw, keys) {
    var M = model();
    if (!M) return (raw || []).map(function (section) {
      return { id: section.id, name: section.name, start: section.start, startKey: section.startKey, slideIds: [] };
    });
    return M.normalize(raw, deckId(), keys, O);
  }
  function readDeliveryLegacy() {
    try {
      var raw = window.localStorage.getItem(DELIVERY_PREFIX + deckId());
      if (!raw) return [];
      var data = JSON.parse(raw);
      return data && Array.isArray(data.sections) ? data.sections : [];
    } catch (error) { return []; }
  }
  function serverSections() {
    var presentation = window.__SLIDES_PRESENTATION__ || window.__SLIDES_CURRENT_DECK__;
    var raw = presentation && Array.isArray(presentation.sections) ? presentation.sections : null;
    if (!raw || !raw.length) return [];
    return raw;
  }
  function sections() {
    var keys = model() ? model().slideKeys(O) : null;
    var server = serverSections();
    if (server.length) {
      try { return parseStrict(server, keys); } catch (error) { warnInvalid(error); return [defaultSection()]; }
    }
    var stored = O.load(STORE, null);
    if (Array.isArray(stored) && stored.length) {
      try { return parseStrict(stored, keys); } catch (error) { warnInvalid(error); return [defaultSection()]; }
    }
    var legacy = readDeliveryLegacy();
    if (legacy.length) {
      try { return parseStrict(legacy, keys); } catch (error) { warnInvalid(error); return [defaultSection()]; }
    }
    return parseStrict([defaultSection()], keys);
  }
  function tracePlanner(edit, list) {
    var M = model();
    if (!M || typeof M.plan !== "function") return;
    try {
      M.plan(O, edit || { op: "validate" }, cloneList(list)).then(function (result) {
        window.__GB_SLIDES_LAST_SECTION_PLAN__ = result;
      }, function (error) {
        window.__GB_SLIDES_LAST_SECTION_PLAN_ERROR__ = error && error.message ? error.message : String(error);
      });
    } catch (error) { /* planner trace is non-authoritative */ }
  }
  function persist(list) {
    var normalized = parseStrict(list, model() ? model().slideKeys(O) : null);
    O.save(STORE, normalized);
    var presentation = window.__SLIDES_PRESENTATION__ || window.__SLIDES_CURRENT_DECK__;
    if (presentation && typeof presentation === "object") {
      presentation.sections = cloneList(normalized).map(function (section) {
        return { id: section.id, name: section.name, start: section.start,
          start_key: section.startKey, slide_ids: section.slideIds };
      });
    }
    try {
      var key = DELIVERY_PREFIX + deckId();
      var raw = window.localStorage.getItem(key);
      var data = raw ? JSON.parse(raw) : {};
      if (!data || typeof data !== "object") data = {};
      data.sections = cloneList(normalized);
      window.localStorage.setItem(key, JSON.stringify(data));
    } catch (error) { /* storage unavailable */ }
    try {
      if (typeof window.dispatchEvent === "function") {
        window.dispatchEvent(new CustomEvent("gb-slides-sections-changed", { detail: { deckId: deckId() } }));
      }
    } catch (error) { /* event unavailable */ }
    var M = model();
    if (M && typeof M.save === "function") {
      M.save(normalized, deckId()).then(function () {
        try { O.status(O.t("slides-persistence-saved", "Saved")); } catch (ignored) { /* status optional */ }
      }, function (error) {
        warnInvalid(error);
        try {
          if (typeof window.dispatchEvent === "function") {
            window.dispatchEvent(new CustomEvent("gb-slides-sections-save-failed", {
              detail: { deckId: deckId(), code: error && error.code }
            }));
          }
        } catch (ignored) { /* event optional */ }
      });
    }
    tracePlanner({ op: "validate" }, normalized);
    return normalized;
  }
  function collapsed() { return O.load(COLLAPSE, {}); }
  function persistCollapsed(map) { O.save(COLLAPSE, map); }
  function owner(start, list) {
    var all = list || sections();
    var found = all[0];
    all.forEach(function (section) { if (resolvedStart(section) <= start) found = section; });
    return found;
  }
  function bounds(section, list) {
    var all = (list || sections()).slice().sort(function (a, b) { return resolvedStart(a) - resolvedStart(b); });
    var ordered = all.map(function (item) { return item.id; }).indexOf(section.id);
    if (ordered < 0) {
      ordered = 0;
      all.forEach(function (item, index) { if (resolvedStart(item) <= resolvedStart(section)) ordered = index; });
    }
    var current = all[ordered] || section;
    var from = clampStart(resolvedStart(current));
    var next = all[ordered + 1];
    var to = next ? Math.max(from, clampStart(resolvedStart(next)) - 1) : Math.max(from, Math.max(0, slideCount() - 1));
    return { from: from, to: to };
  }
  function annotate(list) {
    var all = list || sections();
    O.slides().forEach(function (slide) {
      if (!slide.thumb) return;
      var section = owner(slide.index, all);
      slide.thumb.setAttribute("data-section-id", section.id);
      slide.thumb.setAttribute("data-section-name", section.name);
      slide.thumb.setAttribute("data-i18n-aria-label", "slides-outline-section-chip");
      slide.thumb.setAttribute("aria-label", O.t("slides-outline-section-chip", "Section: {name}", { name: section.name }));
    });
  }
  function clearAnnotate() {
    O.slides().forEach(function (slide) {
      if (!slide.thumb) return;
      slide.thumb.removeAttribute("data-section-name");
      slide.thumb.removeAttribute("data-section-id");
    });
  }
  function create(name, start, startKey) {
    var clean = String(name === null || name === undefined ? "" : name).trim();
    if (!clean) return null;
    var list = sections();
    var startIndex = startKey ? O.slideIndexForKey(startKey) : -1;
    if (startIndex < 0) {
      startIndex = clampStart(start === undefined || start === null
        ? Math.max(0, slideCount() - 1) : start);
    }
    var id = "sec-" + Date.now().toString(36);
    while (list.some(function (section) { return section.id === id; })) id += "x";
    var section = { id: id, name: clean, start: startIndex, startKey: keyAt(startIndex), slideIds: [] };
    var before = cloneList(list);
    var edit = startIndex > 0
      ? { op: "add_section", section_id: id, name: clean, slide_id: keyAt(startIndex) }
      : { op: "validate" };
    tracePlanner(edit, before);
    list.push(section);
    try { persist(list); } catch (error) { warnInvalid(error); return null; }
    return section;
  }
  function rename(id, name) {
    var clean = String(name === null || name === undefined ? "" : name).trim();
    if (!clean) return false;
    var list = sections();
    var before = cloneList(list);
    var found = false;
    list.forEach(function (section) {
      if (section.id !== id) return;
      section.name = clean;
      found = true;
    });
    if (!found) return false;
    tracePlanner({ op: "rename_section", section_id: id, name: clean }, before);
    try {
      persist(list);
    } catch (error) { warnInvalid(error); return false; }
    return true;
  }
  function remove(id) {
    if (id === "default") return false;
    var list = sections();
    var before = list.length;
    tracePlanner({ op: "remove_section", section_id: id }, list);
    list = list.filter(function (section) { return section.id !== id; });
    if (list.length === before) return false;
    if (!list.length) list = [defaultSection()];
    else if (resolvedStart(list[0]) > 0) {
      list[0].start = 0;
      list[0].startKey = keyAt(0);
      list[0].slideIds = [];
    }
    try {
      persist(list);
    } catch (error) { warnInvalid(error); return false; }
    return true;
  }
  function move(id, delta) {
    var step = delta < 0 ? -1 : 1;
    var list = sections();
    var index = list.map(function (section) { return section.id; }).indexOf(id);
    var target = index + step;
    if (index < 0 || target < 0 || target >= list.length) return false;
    var current = list[index];
    var other = list[target];
    var start = current.start;
    var startKey = current.startKey;
    current.start = other.start;
    current.startKey = other.startKey;
    current.slideIds = [];
    other.start = start;
    other.startKey = startKey;
    other.slideIds = [];
    try {
      persist(list);
    } catch (error) { warnInvalid(error); return false; }
    return true;
  }
  function jumpSection(section) {
    if (!section) return false;
    var list = sections();
    var match = list.filter(function (item) { return item.id === section.id; })[0] || section;
    var range = bounds(match, list);
    O.jump(range.from);
    return true;
  }
  function askName(titleKey, title, value, onSave) {
    var dialog = O.dialog({ titleKey: titleKey, title: title });
    var label = O.el("label", "slides-tools-field-label",
      O.t("slides-outline-section-name", "Section name"), "slides-outline-section-name");
    var input = document.createElement("input");
    input.type = "text";
    input.value = value || "";
    input.setAttribute("data-i18n-placeholder", "slides-outline-section-name");
    input.placeholder = O.t("slides-outline-section-name", "Section name");
    label.appendChild(input);
    dialog.body.appendChild(label);
    var cancel = O.el("button", "slides-tools-btn", O.t("slides-outline-cancel", "Cancel"), "slides-outline-cancel");
    var save = O.el("button", "slides-tools-btn primary", O.t("slides-outline-save", "Save"), "slides-outline-save");
    cancel.type = "button"; save.type = "button";
    cancel.addEventListener("click", function () { dialog.dismiss(false); });
    save.addEventListener("click", function () {
      var name = (input.value || "").trim();
      if (!name) { O.status(O.t("slides-outline-section-required", "Enter a section name")); return; }
      dialog.dismiss(true);
      onSave(name);
    });
    dialog.foot.appendChild(cancel);
    dialog.foot.appendChild(save);
    window.setTimeout(function () { input.focus(); input.select(); }, 0);
  }
  function mutateWithUndo(key, fallback, run, render) {
    var before = cloneList(sections());
    if (!run()) return false;
    var after = cloneList(sections());
    render();
    O.pushUndo({
      label: O.t(key, fallback),
      undo: function () { persist(before); render(); },
      redo: function () { persist(after); render(); }
    });
    return true;
  }
  function createSection(render) {
    var count = slideCount();
    askName("slides-outline-section-create", "New section", "", function (name) {
      if (!mutateWithUndo("slides-outline-action-section-add", "add section", function () {
        return !!create(name, count ? count - 1 : 0);
      }, render)) return;
      O.status(O.t("slides-persistence-saved", "Saved"));
    });
  }
  function sectionRow(list, section, render, listHost) {
    var map = collapsed();
    var range = bounds(section, list);
    var row = O.el("div", "slides-section-row");
    row.dataset.id = section.id;
    var toggle = O.el("button", "slides-section-toggle", map[section.id] ? "+" : "−", "slides-outline-section-toggle");
    toggle.type = "button";
    toggle.setAttribute("aria-expanded", map[section.id] ? "false" : "true");
    toggle.addEventListener("click", function () {
      map[section.id] = !map[section.id];
      persistCollapsed(map); render();
    });
    row.appendChild(toggle);
    var name = O.el("button", "slides-section-name", section.name);
    name.type = "button";
    name.addEventListener("click", function () { O.jump(range.from); });
    row.appendChild(name);
    var rangeLabel = O.el("span", "slides-section-range",
      O.t("slides-outline-section-range", "{from}–{to}", { from: range.from + 1, to: range.to + 1 }));
    row.appendChild(rangeLabel);
    var actions = O.el("div", "slides-section-actions");
    [
      { cls: "slides-section-up", key: "slides-outline-move-up", fallback: "Move up", run: function () {
        mutateWithUndo("slides-outline-action-section-move", "move section", function () {
          return move(section.id, -1);
        }, render);
      } },
      { cls: "slides-section-down", key: "slides-outline-move-down", fallback: "Move down", run: function () {
        mutateWithUndo("slides-outline-action-section-move", "move section", function () {
          return move(section.id, 1);
        }, render);
      } },
      { cls: "slides-section-rename", key: "slides-outline-section-rename", fallback: "Rename section", run: function () {
        askName("slides-outline-section-rename", "Rename section", section.name, function (value) {
          mutateWithUndo("slides-outline-action-section-rename", "rename section", function () {
            return rename(section.id, value);
          }, render);
        });
      } },
      { cls: "slides-section-delete", key: "slides-outline-section-delete", fallback: "Delete section", run: function () {
        if (section.id === "default") {
          O.status(O.t("slides-outline-section-default-locked", "The default section cannot be deleted")); return;
        }
        mutateWithUndo("slides-outline-action-section-delete", "delete section", function () {
          return remove(section.id);
        }, render);
      } }
    ].forEach(function (spec) {
      var button = O.el("button", "slides-tools-icon " + spec.cls, O.t(spec.key, spec.fallback), spec.key);
      button.type = "button";
      button.title = O.t(spec.key, spec.fallback);
      button.setAttribute("aria-label", O.t(spec.key, spec.fallback));
      button.addEventListener("click", spec.run);
      actions.appendChild(button);
    });
    row.appendChild(actions);
    listHost.appendChild(row);
    if (!map[section.id]) {
      var group = O.el("div", "slides-section-group");
      O.slides().forEach(function (slide) {
        if (owner(slide.index, list).id !== section.id) return;
        var item = O.el("button", "slides-section-slide",
          O.t("slides-outline-untitled", "Slide {n}", { n: slide.index + 1 }), "slides-outline-untitled");
        item.type = "button";
        item.setAttribute("data-i18n-params", JSON.stringify({ n: slide.index + 1 }));
        item.addEventListener("click", function () { O.jump(slide.index); });
        group.appendChild(item);
      });
      listHost.appendChild(group);
    }
  }
  function open() {
    var list = sections();
    var select = null;
    var panel = O.openPanel("slides-sections-panel", function () {
      var root = O.el("section", "slides-tools-panel slides-sections-panel");
      var head = O.el("div", "slides-tools-panel-head");
      head.appendChild(O.el("h2", "", O.t("slides-outline-sections-title", "Sections"), "slides-outline-sections-title"));
      var close = O.el("button", "slides-tools-close", O.t("slides-outline-close", "Close"), "slides-outline-close");
      close.type = "button"; close.addEventListener("click", function () { O.closePanels(); clearAnnotate(); });
      head.appendChild(close);
      root.appendChild(head);
      var nav = O.el("div", "slides-tools-toolbar");
      select = document.createElement("select");
      select.setAttribute("aria-label", O.t("slides-outline-section-nav", "Go to section"));
      select.setAttribute("data-i18n-aria-label", "slides-outline-section-nav");
      select.addEventListener("change", function () {
        var chosen = list.filter(function (section) { return section.id === select.value; })[0];
        if (chosen) O.jump(bounds(chosen, list).from);
      });
      var createButton = O.el("button", "slides-tools-btn", O.t("slides-outline-section-create", "New section"), "slides-outline-section-create");
      createButton.type = "button";
      var undo = O.el("button", "slides-tools-btn slides-tools-undo", O.t("action-undo", "Undo"), "action-undo");
      undo.type = "button"; undo.addEventListener("click", O.undo);
      createButton.addEventListener("click", function () { createSection(render); });
      nav.appendChild(select); nav.appendChild(createButton); nav.appendChild(undo);
      root.appendChild(nav);
      var host = O.el("div", "slides-sections-list");
      root.appendChild(host);
      return root;
    });
    var listHost = panel.querySelector(".slides-sections-list");
    function fillNav() {
      if (!select) return;
      var previous = select.value;
      select.textContent = "";
      list.forEach(function (section) {
        var option = document.createElement("option");
        option.value = section.id;
        option.textContent = section.name;
        select.appendChild(option);
      });
      if (previous && list.some(function (section) { return section.id === previous; })) select.value = previous;
    }
    function render() {
      list = sections();
      fillNav();
      listHost.textContent = "";
      list.forEach(function (section) { sectionRow(list, section, render, listHost); });
      annotate(list);
    }
    render();
    O.updateUndoUI();
    return panel;
  }
  window.GBSlidesSections = {
    open: open,
    annotate: function () { annotate(sections()); },
    list: sections,
    ordered: sections,
    owner: function (index) { return owner(index, sections()); },
    bounds: function (section) { return bounds(section, sections()); },
    resolvedStart: resolvedStart,
    create: create,
    rename: rename,
    remove: remove,
    move: move,
    jumpTo: jumpSection,
    plan: function (edit) {
      var M = model();
      if (!M) return Promise.reject(new Error("planner-unavailable"));
      return M.plan(O, edit, cloneList(sections()));
    },
    persist: function (list) { return persist(list); }
  };
})();
