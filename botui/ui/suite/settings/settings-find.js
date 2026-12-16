"use strict";
/* #3470 — Find a setting. The settings tree is long and mostly collapsed by
   section, so a keyboard-first search jumps straight to the matching control,
   highlights it and keeps focus on the control (not on the result list). */
(function () {
  var MAX_RESULTS = 9;
  var HIGHLIGHT_MS = 2600;
  var current = -1;
  var results = [];

  function t(key, fallback, params) {
    var text = window.gbT ? window.gbT(key, fallback) : fallback;
    if (!params) return text;
    Object.keys(params).forEach(function (name) {
      text = text.split("{" + name + "}").join(String(params[name]));
    });
    return text;
  }

  function input() {
    return document.getElementById("settings-find-input");
  }

  function list() {
    return document.getElementById("settings-find-results");
  }

  function state() {
    return document.getElementById("settings-find-state");
  }

  function text(node) {
    return node ? String(node.textContent || "").replace(/\s+/g, " ").trim() : "";
  }

  function options(control) {
    if (!control || !control.options) return "";
    return Array.prototype.map.call(control.options, function (option) {
      return String(option.textContent || "") + " " + String(option.value || "");
    }).join(" ");
  }

  function controlLabel(control) {
    if (!control) return "";
    var id = control.id || "";
    if (id) {
      var label = document.querySelector('label[for="' + id.replace(/"/g, '\\"') + '"]');
      if (label) return text(label);
    }
    var wrapper = control.closest ? control.closest("label") : null;
    if (wrapper) return text(wrapper);
    var aria = control.getAttribute && control.getAttribute("aria-label");
    if (aria) return aria;
    // A label that neither wraps the control nor carries for= is still the
    // visible caption of its group (e.g. the Language selects).
    var group = control.closest ? control.closest(".form-group, .setting-info") : null;
    var caption = group ? text(group.querySelector("label, .setting-title")) : "";
    if (caption) return caption;
    // Theme and chat-background choices are buttons whose own text is the name.
    var choice = /^(BUTTON|A)$/.test(control.tagName || "") ||
      (control.getAttribute && control.getAttribute("role") === "radio");
    return choice ? text(control) : "";
  }

  function sectionOf(node) {
    var section = node.closest ? node.closest(".settings-section") : null;
    return section && section.id ? section.id.replace(/-section$/, "") : "";
  }

  function headingOf(node) {
    if (!node || !node.querySelector) return "";
    return text(node.querySelector("h2, h3, legend, .setting-title"));
  }

  function detailOf(node) {
    if (!node || !node.querySelector) return "";
    return text(node.querySelector(".setting-desc, p"));
  }

  function metaLine(parts) {
    var out = [];
    parts.forEach(function (part) {
      var value = String(part || "").trim();
      if (value && out.indexOf(value) === -1) out.push(value);
    });
    return out.join(" · ");
  }

  function build() {
    var items = [];
    var seen = new Set();
    var sections = document.querySelectorAll(".settings-section");
    Array.prototype.forEach.call(sections, function (section) {
      var sectionId = String(section.id || "").replace(/-section$/, "");
      var nav = document.querySelector('.settings-nav a[href="#' + sectionId + '"]');
      var sectionLabel = nav ? text(nav) : text(section.querySelector("h1, h2"));
      var cards = section.querySelectorAll(".setting-card, .setting-row, fieldset");
      Array.prototype.forEach.call(cards, function (card) {
        var header = card.querySelector ? card.querySelector(".card-header") : null;
        var hasRows = !!card.querySelector(".setting-row");
        var cardHeading = hasRows && !header ? "" : headingOf(card);
        var group = header ? headingOf(header) : cardHeading;
        var groupDetail = header ? detailOf(header) : (hasRows ? "" : detailOf(card));
        var controls = card.querySelectorAll("input, select, textarea, button[role='radio'], .theme-option");
        if (!controls.length) return;
        Array.prototype.forEach.call(controls, function (control) {
          if (control.disabled) return;
          if (control.type === "hidden") return;
          if (seen.has(control)) return;
          seen.add(control);
          // #3991 — name each control from its own row; the card heading is
          // supporting context, never the title of every nested toggle.
          var row = control.closest ? control.closest(".setting-row") : null;
          var label = controlLabel(control);
          var title = headingOf(row) || label || group;
          if (!title) return;
          var detail = detailOf(row) || (row ? "" : groupDetail);
          var haystack = [sectionLabel, sectionId, cardHeading, group, title, detail, label,
            control.id, control.name, control.getAttribute("data-i18n"),
            control.getAttribute("data-i18n-placeholder"), options(control)]
            .filter(Boolean).join(" ").toLowerCase();
          items.push({
            section: sectionId,
            sectionLabel: sectionLabel,
            title: title,
            meta: metaLine([sectionLabel, group, detail]),
            haystack: haystack,
            control: control
          });
        });
      });
    });
    return items;
  }

  function close() {
    var box = list();
    if (box) {
      box.hidden = true;
      box.textContent = "";
    }
    var field = input();
    if (field) {
      field.setAttribute("aria-expanded", "false");
      field.removeAttribute("aria-activedescendant");
    }
    current = -1;
    results = [];
  }

  function announce(message) {
    var live = state();
    if (live) live.textContent = message;
  }

  function paintActive() {
    var box = list();
    if (!box) return;
    Array.prototype.forEach.call(box.querySelectorAll(".settings-find-result"), function (row, index) {
      var active = index === current;
      row.classList.toggle("active", active);
      row.setAttribute("aria-selected", active ? "true" : "false");
      if (active) row.scrollIntoView({ block: "nearest" });
    });
  }

  function jump(item) {
    if (!item) return;
    close();
    if (item.section && typeof window.GBSettingsActivateSection === "function") {
      window.GBSettingsActivateSection(item.section, null);
    }
    var target = item.control;
    if (!target || !target.isConnected) return;
    if (!target.hasAttribute("tabindex") && !/^(INPUT|SELECT|TEXTAREA|BUTTON|A)$/.test(target.tagName)) {
      target.setAttribute("tabindex", "-1");
    }
    target.scrollIntoView({ block: "center", behavior: "smooth" });
    try { target.focus({ preventScroll: true }); } catch (error) { target.focus(); }
    target.classList.add("settings-find-hit");
    window.setTimeout(function () { target.classList.remove("settings-find-hit"); }, HIGHLIGHT_MS);
    var live = document.getElementById("aria-live");
    if (live) live.textContent = t("settings-find-jumped", "Moved to {name}", { name: item.title });
  }

  function render(items, query) {
    var box = list();
    var field = input();
    if (!box) return;
    results = items.slice(0, MAX_RESULTS);
    current = results.length ? 0 : -1;
    box.textContent = "";
    if (!query) {
      close();
      return;
    }
    if (!results.length) {
      var empty = document.createElement("li");
      empty.className = "settings-find-empty";
      empty.textContent = t("settings-find-none", "No setting matches “{query}”.", { query: query });
      box.appendChild(empty);
      box.hidden = false;
      if (field) {
        field.setAttribute("aria-expanded", "true");
        field.removeAttribute("aria-activedescendant");
      }
      announce(empty.textContent);
      return;
    }
    results.forEach(function (item, index) {
      var row = document.createElement("li");
      row.className = "settings-find-result";
      row.id = "settings-find-result-" + index;
      row.setAttribute("role", "option");
      row.setAttribute("aria-selected", index === 0 ? "true" : "false");
      var title = document.createElement("span");
      title.className = "settings-find-title";
      title.textContent = item.title;
      var meta = document.createElement("span");
      meta.className = "settings-find-meta";
      meta.textContent = item.meta;
      row.appendChild(title);
      row.appendChild(meta);
      row.addEventListener("mousedown", function (event) {
        event.preventDefault();
        jump(item);
      });
      box.appendChild(row);
    });
    box.hidden = false;
    if (field) {
      field.setAttribute("aria-expanded", "true");
      field.setAttribute("aria-activedescendant", "settings-find-result-0");
    }
    paintActive();
    announce(t("settings-find-count", "{count} settings found", { count: results.length }));
  }

  function search(value) {
    var query = String(value || "").trim().toLowerCase();
    if (!query) {
      close();
      return;
    }
    var terms = query.split(/\s+/).filter(Boolean);
    var items = build().filter(function (item) {
      return terms.every(function (term) { return item.haystack.indexOf(term) !== -1; });
    });
    render(items, query);
  }

  function move(delta) {
    if (!results.length) return;
    current = (current + delta + results.length) % results.length;
    paintActive();
    var field = input();
    if (field) field.setAttribute("aria-activedescendant", "settings-find-result-" + current);
  }

  function bind() {
    var field = input();
    if (!field || field.dataset.findBound === "1") return;
    field.dataset.findBound = "1";
    field.addEventListener("input", function () { search(field.value); });
    field.addEventListener("keydown", function (event) {
      if (event.key === "ArrowDown") {
        event.preventDefault();
        move(1);
      } else if (event.key === "ArrowUp") {
        event.preventDefault();
        move(-1);
      } else if (event.key === "Enter") {
        event.preventDefault();
        if (results[current]) jump(results[current]);
      } else if (event.key === "Escape" || event.key === "Esc") {
        event.preventDefault();
        field.value = "";
        close();
        field.blur();
      }
    });
    field.addEventListener("search", function () {
      if (!field.value) close();
    });
  }

  document.addEventListener("keydown", function (event) {
    var target = event.target;
    var typing = target && (/^(INPUT|TEXTAREA|SELECT)$/.test(target.tagName) || target.isContentEditable);
    if (event.key === "/" && !typing && !event.metaKey && !event.ctrlKey && !event.altKey) {
      var field = input();
      if (!field || field.offsetParent === null) return;
      event.preventDefault();
      field.focus();
      field.select();
    } else if ((event.ctrlKey || event.metaKey) && String(event.key).toLowerCase() === "k") {
      var box = input();
      if (!box || box.offsetParent === null) return;
      event.preventDefault();
      box.focus();
      box.select();
    }
  });

  document.addEventListener("click", function (event) {
    var field = input();
    var box = list();
    if (!field || !box) return;
    if (field.contains(event.target) || box.contains(event.target)) return;
    close();
  });

  function init() {
    bind();
    var field = input();
    if (field) field.setAttribute("aria-expanded", "false");
  }

  document.addEventListener("htmx:load", init);
  document.addEventListener("htmx:afterSwap", init);
  if (document.readyState === "loading") document.addEventListener("DOMContentLoaded", init);
  else init();

  window.GBSettingsFind = { search: search, focus: function () { var field = input(); if (field) field.focus(); } };
})();
