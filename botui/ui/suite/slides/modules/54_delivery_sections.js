"use strict";
(function (window) {
  var D = window.GBSlidesDelivery;
  var dialogSeq = 0;

  D.labelled = function (el, attr, key, fallback) {
    el.setAttribute(attr, key);
    var value = D.tr(key, fallback);
    if (attr === "data-i18n") el.textContent = value;
    else if (attr === "data-i18n-placeholder") el.setAttribute("placeholder", value);
    else if (attr === "data-i18n-title") el.setAttribute("title", value);
    else if (attr === "data-i18n-aria-label") el.setAttribute("aria-label", value);
    return el;
  };
  D.el = function (tag, cls, key, fallback) {
    var node = document.createElement(tag);
    if (cls) node.className = cls;
    if (key) D.labelled(node, "data-i18n", key, fallback);
    return node;
  };
  D.button = function (key, fallback, onClick, variant) {
    var node = D.el("button", "sd-btn" + (variant ? " sd-btn-" + variant : ""), key, fallback);
    node.type = "button";
    if (typeof onClick === "function") node.addEventListener("click", onClick);
    return node;
  };
  // Keep the localized caption in its own span: the label text must survive a
  // locale refresh and the control must stay a child, never a text overwrite.
  D.caption = function (key, fallback) {
    return D.el("span", "sd-field-label", key, fallback);
  };
  // HTMLLabelElement.control is a read-only getter: assigning it throws in
  // strict mode and aborted every delivery dialog (#3895). Append the control,
  // read the native association back, and expose it as a custom property.
  D.associate = function (label, control) {
    if (control.parentNode !== label) label.appendChild(control);
    label.controlNode = label.control || control;
    return label;
  };
  D.field = function (key, fallback, value, placeholderKey, placeholderFallback) {
    var label = D.el("label", "sd-field");
    var input = document.createElement("input");
    input.type = "text";
    input.value = value === undefined || value === null ? "" : String(value);
    if (placeholderKey) D.labelled(input, "data-i18n-placeholder", placeholderKey, placeholderFallback);
    label.appendChild(D.caption(key, fallback));
    return D.associate(label, input);
  };
  D.select = function (key, fallback, values, current) {
    var label = D.el("label", "sd-field");
    var select = document.createElement("select");
    D.labelled(select, "data-i18n-aria-label", key, fallback);
    (values || []).forEach(function (value) {
      var option = document.createElement("option");
      option.value = String(value);
      option.textContent = String(value);
      select.appendChild(option);
    });
    select.value = String(current === undefined || current === null ? "" : current);
    label.appendChild(D.caption(key, fallback));
    return D.associate(label, select);
  };
  D.localNote = function () {
    return D.el("p", "sd-local-note", "slides-delivery-local-only", "Local only — not saved to the server");
  };

  D.formatTime = function (ms) {
    var total = Math.max(0, Math.floor((Number(ms) || 0) / 1000));
    var minutes = Math.floor(total / 60);
    var seconds = total % 60;
    return minutes + ":" + (seconds < 10 ? "0" : "") + seconds;
  };

  function focusables(root) {
    return Array.prototype.slice.call(root.querySelectorAll(
      "button:not([disabled]),input:not([disabled]),select:not([disabled]),textarea:not([disabled]),[tabindex]:not([tabindex=\"-1\"])"
    ));
  }

  // #4186 — presenter mode is a modal surface; collect its focusable controls
  // even in minimal DOM harnesses where querySelectorAll has no adapter.
  function presenterFocusables(root) {
    var selector = "button:not([disabled]),input:not([disabled]),select:not([disabled]),textarea:not([disabled]),a[href],[tabindex]:not([tabindex=\"-1\"])";
    var found = [];
    if (root && typeof root.querySelectorAll === "function") {
      try { found = Array.prototype.slice.call(root.querySelectorAll(selector)); } catch (_) { found = []; }
    }
    if (!found.length) {
      (function walk(node) {
        if (!node) return;
        var kids = node.children || [];
        for (var i = 0; i < kids.length; i += 1) {
          var child = kids[i];
          var tag = String(child.tagName || "").toUpperCase();
          var disabled = child.disabled === true ||
            (child.getAttribute && child.getAttribute("disabled") !== null);
          var tabindex = child.getAttribute ? child.getAttribute("tabindex") : null;
          if (!disabled && tabindex !== "-1" &&
              (tag === "BUTTON" || tag === "INPUT" || tag === "SELECT" ||
               tag === "TEXTAREA" || tag === "A" || (tabindex !== null && tabindex !== ""))) {
            found.push(child);
          }
          walk(child);
        }
      })(root);
    }
    return found.filter(function (node) {
      if (!node || node.disabled === true) return false;
      var cursor = node;
      while (cursor) {
        if (cursor.style && cursor.style.display === "none") return false;
        if (cursor.getAttribute && (cursor.getAttribute("hidden") !== null ||
            cursor.getAttribute("aria-hidden") === "true")) return false;
        if (cursor === root) break;
        cursor = cursor.parentNode || null;
      }
      return true;
    });
  }

  D.openDialog = function (options) {
    options = options || {};
    var previous = document.activeElement;
    var overlay = document.createElement("div");
    overlay.className = "sd-overlay";
    var dialog = document.createElement("div");
    dialog.className = "sd-dialog";
    dialog.setAttribute("role", "dialog");
    dialog.setAttribute("aria-modal", "true");
    var titleId = "sd-title-" + (++dialogSeq);
    dialog.setAttribute("aria-labelledby", titleId);

    var header = document.createElement("div");
    header.className = "sd-dialog-head";
    var title = D.el("h2", "sd-dialog-title", options.titleKey || "slides-delivery-tools-title",
      options.titleFallback || "Delivery tools");
    title.id = titleId;
    header.appendChild(title);
    var close = document.createElement("button");
    close.type = "button";
    close.className = "sd-dialog-close";
    close.textContent = "\u00d7";
    D.labelled(close, "data-i18n-aria-label", "slides-delivery-close", "Close");
    close.addEventListener("click", function () { api.close(); });
    header.appendChild(close);
    dialog.appendChild(header);

    var body = document.createElement("div");
    body.className = "sd-dialog-body";
    dialog.appendChild(body);
    var status = document.createElement("div");
    status.className = "sd-dialog-status";
    status.setAttribute("role", "status");
    status.setAttribute("aria-live", "polite");
    dialog.appendChild(status);
    var footer = document.createElement("div");
    footer.className = "sd-dialog-foot";
    dialog.appendChild(footer);

    var closed = false;
    var api = {
      root: dialog,
      body: body,
      footer: footer,
      setStatus: function (key, fallback, params) {
        status.textContent = D.tr(key, fallback, params);
        return api;
      },
      addButton: function (key, fallback, onClick, variant) {
        var button = D.button(key, fallback, onClick, variant);
        footer.appendChild(button);
        return button;
      },
      close: function () {
        if (closed) return;
        closed = true;
        document.removeEventListener("keydown", onKeyDown, true);
        if (overlay.parentNode) overlay.parentNode.removeChild(overlay);
        if (previous && typeof previous.focus === "function") previous.focus();
      }
    };

    function onKeyDown(event) {
      if (closed) return;
      if (event.key === "Escape") {
        event.preventDefault();
        event.stopPropagation();
        api.close();
      } else if (event.key === "Tab") {
        var items = focusables(dialog);
        if (!items.length) { event.preventDefault(); return; }
        var first = items[0];
        var last = items[items.length - 1];
        if (event.shiftKey && document.activeElement === first) {
          event.preventDefault();
          last.focus();
        } else if (!event.shiftKey && document.activeElement === last) {
          event.preventDefault();
          first.focus();
        }
      }
    }

    overlay.appendChild(dialog);
    document.body.appendChild(overlay);
    document.addEventListener("keydown", onKeyDown, true);
    if (typeof options.onBuild === "function") options.onBuild(api);
    var initial = focusables(dialog);
    if (initial.length) initial[0].focus();
    else { dialog.setAttribute("tabindex", "-1"); dialog.focus(); }
    return api;
  };

  D.presenterInput = {
    focusables: presenterFocusables,
    keyDown: function (P, event, actions) {
      if (!P.active || !event) return;
      var node = event.target;
      var tag = node && node.tagName ? String(node.tagName).toUpperCase() : "";
      var editable = node && (node.isContentEditable || tag === "INPUT" || tag === "TEXTAREA" || tag === "SELECT");
      if (event.key === "Escape") {
        if (event.preventDefault) event.preventDefault();
        if (event.stopPropagation) event.stopPropagation();
        actions.exit();
        return;
      }
      if (event.key === "Tab") {
        var scope = P.root;
        if (!scope) return;
        var order = presenterFocusables(scope);
        if (!order.length) {
          if (event.preventDefault) event.preventDefault();
          if (typeof scope.focus === "function") scope.focus();
          return;
        }
        var activeEl = document.activeElement;
        var inside = !!(activeEl && activeEl !== scope &&
          typeof scope.contains === "function" && scope.contains(activeEl));
        if (!inside) {
          if (event.preventDefault) event.preventDefault();
          (event.shiftKey ? order[order.length - 1] : order[0]).focus();
          return;
        }
        var firstItem = order[0];
        var lastItem = order[order.length - 1];
        if (event.shiftKey && activeEl === firstItem) {
          if (event.preventDefault) event.preventDefault();
          lastItem.focus();
        } else if (!event.shiftKey && activeEl === lastItem) {
          if (event.preventDefault) event.preventDefault();
          firstItem.focus();
        }
        return;
      }
      if (editable || tag === "VIDEO" || tag === "AUDIO") return;
      var key = event.key;
      if (key === "ArrowRight" || key === "PageDown" || key === " " || key === "Enter" ||
          key === "MediaTrackNext" || key === "n") {
        if (event.preventDefault) event.preventDefault();
        if (event.stopPropagation) event.stopPropagation();
        actions.advance(1);
      } else if (key === "ArrowLeft" || key === "PageUp" || key === "Backspace" ||
          key === "MediaTrackPrevious" || key === "p") {
        if (event.preventDefault) event.preventDefault();
        if (event.stopPropagation) event.stopPropagation();
        actions.advance(-1);
      } else if (key === "Home") {
        if (event.preventDefault) event.preventDefault();
        actions.goTo(0);
      } else if (key === "End") {
        if (event.preventDefault) event.preventDefault();
        actions.goTo(Math.max(0, D.slideCount() - 1));
      }
    },
    bindAudience: function (P, advance) {
      var audience = P.audience;
      audience.addEventListener("pointerdown", function (event) {
        if (event.target && event.target.closest && event.target.closest("video,audio")) return;
        P.pointer = { x: event.clientX, y: event.clientY, moved: false };
      });
      audience.addEventListener("pointermove", function (event) {
        if (!P.pointer) return;
        if (Math.abs(event.clientX - P.pointer.x) > 12 || Math.abs(event.clientY - P.pointer.y) > 12) {
          P.pointer.moved = true;
        }
      });
      audience.addEventListener("pointerup", function (event) {
        if (!P.pointer) return;
        var dx = event.clientX - P.pointer.x;
        var dy = event.clientY - P.pointer.y;
        var moved = P.pointer.moved;
        P.pointer = null;
        if (Math.abs(dx) >= 48 && Math.abs(dx) > Math.abs(dy)) advance(dx < 0 ? 1 : -1);
        else if (!moved) advance(event.clientX > (window.innerWidth || 0) / 2 ? 1 : -1);
      });
    },
    redraw: function (P) {
      if (!P.active || !P.current) return;
      if (D.presenterAudience) D.presenterAudience.render(P, P.current);
      else D.renderScene(P.audience, P.current, { info: P.current });
      if (P.previewCurrent) D.renderScene(P.previewCurrent, P.current, { info: P.current });
      var next = D.presenterSupport ? D.presenterSupport.nextInfo(P.current) : null;
      if (P.previewNext && next) D.renderScene(P.previewNext, next, { info: next });
    }
  };

  // #4851 — Outline and Delivery share one named-section list anchored to
  // stable slide keys. The old delivery-only array is migrated by the shared
  // store and mirrored back so both surfaces read identical names and ranges.
  function shared() {
    var S = window.GBSlidesSections;
    return S && typeof S.list === "function" ? S : null;
  }
  function ordered() {
    var S = shared();
    if (S) return S.list();
    return D.load().sections.slice().sort(function (a, b) {
      return resolvedStart(a) - resolvedStart(b);
    });
  }
  function resolvedStart(section) {
    var S = shared();
    if (S && typeof S.resolvedStart === "function") return S.resolvedStart(section);
    if (!section) return 0;
    if (section.startKey && typeof D.slideIndex === "function") {
      var mapped = D.slideIndex(section.startKey);
      if (mapped >= 0) return mapped;
    }
    return Number(section.start) || 0;
  }
  function owner(index, list) {
    var S = shared();
    if (S && typeof S.owner === "function") {
      var resolved = S.owner(index);
      if (resolved) return resolved;
    }
    var all = list || ordered();
    var found = all.length ? all[0] : null;
    all.forEach(function (section) {
      if (resolvedStart(section) <= index) found = section;
    });
    return found;
  }
  function bounds(section, list) {
    var S = shared();
    if (S && typeof S.bounds === "function") return S.bounds(section);
    var all = list || ordered();
    var position = all.map(function (item) { return item.id; }).indexOf(section.id);
    var next = all[position + 1];
    var from = resolvedStart(section);
    var to = next ? resolvedStart(next) - 1 : Math.max(from, D.slideCount() - 1);
    return { from: from, to: to };
  }
  function create(name, start) {
    var S = shared();
    if (S && typeof S.create === "function") return S.create(name, start);
    var section = {
      id: D.uid("sec"),
      name: name,
      start: start,
      startKey: typeof D.slideKey === "function" ? D.slideKey(start) : ""
    };
    D.patch(function (data) { data.sections.push(section); });
    return section;
  }
  function remove(id) {
    var S = shared();
    if (S && typeof S.remove === "function") return S.remove(id);
    if (id === "default") return false;
    D.patch(function (data) {
      data.sections = data.sections.filter(function (section) { return section.id !== id; });
    });
    return true;
  }
  function neighbours(current) {
    var all = ordered();
    var currentSection = owner(current, all);
    var at = currentSection ? all.map(function (item) { return item.id; }).indexOf(currentSection.id) : -1;
    return {
      previous: at > 0 ? all[at - 1] : null,
      next: at >= 0 && at < all.length - 1 ? all[at + 1] : null
    };
  }
  function jumpTo(section) {
    if (!section) return false;
    D.jump(bounds(section, ordered()).from);
    D.status("slides-delivery-sections-jumped", "Jumped to section { $name }", { name: section.name });
    if (D.console) D.console.render();
    return true;
  }
  function jumpNext() {
    var target = neighbours(D.currentSlide()).next;
    if (!target) {
      D.status("slides-delivery-sections-none-next", "Already at the last section.");
      return false;
    }
    return jumpTo(target);
  }
  function jumpPrev() {
    var target = neighbours(D.currentSlide()).previous;
    if (!target) {
      D.status("slides-delivery-sections-none-prev", "Already at the first section.");
      return false;
    }
    return jumpTo(target);
  }

  function open() {
    var dialog = D.openDialog({
      titleKey: "slides-delivery-sections-title",
      titleFallback: "Sections",
      onBuild: function (api) {
        var nav = D.el("div", "sd-section-nav");
        nav.appendChild(D.button("slides-delivery-sections-prev", "Previous section", jumpPrev));
        nav.appendChild(D.button("slides-delivery-sections-next", "Next section", jumpNext, "primary"));
        api.body.appendChild(nav);

        api.body.appendChild(D.el("h3", "sd-subhead", "slides-delivery-sections-jump", "Jump list"));
        var list = D.el("div", "sd-section-list");
        list.id = "sd-section-list";
        api.body.appendChild(list);

        var nameField = D.field("slides-delivery-name", "Name", "");
        api.body.appendChild(nameField);
        var startField = D.field("slides-delivery-sections-start", "Starts at slide", "1");
        startField.controlNode.type = "number";
        startField.controlNode.min = "1";
        startField.controlNode.max = String(D.slideCount());
        api.body.appendChild(startField);
        api.addButton("slides-delivery-sections-create", "Add section", function () {
          var name = String(nameField.controlNode.value || "").trim();
          var start = parseInt(startField.controlNode.value, 10);
          if (!name || !isFinite(start) || start < 1 || start > D.slideCount()) {
            api.setStatus("slides-delivery-sections-invalid",
              "Enter a name and a slide number from 1 to { $n }.", { n: D.slideCount() });
            return;
          }
          if (!create(name, start - 1)) {
            api.setStatus("slides-persistence-save-failed",
              "Save failed. Retry before closing.");
            return;
          }
          api.setStatus("slides-persistence-saved", "Saved");
          renderRows();
        }, "primary");

        function renderRows() {
          list.textContent = "";
          var all = ordered();
          if (!all.length) {
            list.appendChild(D.el("p", "sd-hint", "slides-delivery-sections-empty", "No sections yet."));
            return;
          }
          all.forEach(function (section) {
            var range = bounds(section, all);
            var row = D.el("div", "sd-section-row");
            var jump = D.button(null, null, function () { jumpTo(section); }, "link");
            var label = D.tr("slides-delivery-sections-range", "Slides { $from }–{ $to }",
              { from: range.from + 1, to: range.to + 1 }) + " · " + section.name;
            jump.textContent = label;
            jump.setAttribute("aria-label", label);
            row.appendChild(jump);
            var deleteButton = D.button("slides-delivery-delete", "Delete", function () {
              if (remove(section.id)) {
                api.setStatus("slides-delivery-sections-deleted", "Section deleted");
              } else {
                api.setStatus("slides-outline-section-default-locked",
                  "The default section cannot be deleted");
              }
              renderRows();
            });
            if (section.id === "default") deleteButton.disabled = true;
            row.appendChild(deleteButton);
            list.appendChild(row);
          });
        }
        function refresh() {
          if (!document.body || !document.body.contains(list)) {
            if (typeof window.removeEventListener === "function") {
              window.removeEventListener("gb-slides-sections-changed", refresh);
            }
            return;
          }
          renderRows();
        }
        if (typeof window.addEventListener === "function") {
          window.addEventListener("gb-slides-sections-changed", refresh);
        }
        renderRows();
        api.addButton("slides-delivery-close", "Close", function () { api.close(); });
      }
    });
    return dialog;
  }

  D.sections = {
    ordered: ordered,
    owner: owner,
    bounds: bounds,
    create: create,
    remove: remove,
    neighbours: neighbours,
    jumpTo: jumpTo,
    jumpNext: jumpNext,
    jumpPrev: jumpPrev,
    open: open
  };
})(window);
