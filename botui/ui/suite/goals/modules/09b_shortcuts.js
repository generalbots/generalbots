// #3254 — real keyboard shortcuts for the Goals app.
//
// Scope: the keys act only while the Goals window is the active one, only when
// focus is inside it, and never while the user is typing (input, textarea,
// select, contenteditable). `Esc` and the modifier combos keep working inside
// a field so a keyboard user can always leave a dialog.
(function (app) {
  "use strict";

  const { t } = app;
  const HELP_ID = "goals-shortcuts-help";
  const VIEWS = ["dashboard", "tree", "list", "runs", "templates"];

  const SHORTCUTS = [
    { id: "new-objective", group: "actions", combo: ["N"], label: "goals-shortcut-new-objective", fallback: "New objective" },
    { id: "new-key-result", group: "actions", combo: ["K"], label: "goals-shortcut-new-key-result", fallback: "New key result" },
    { id: "edit-objective", group: "actions", combo: ["E"], label: "goals-shortcut-edit-objective", fallback: "Edit the selected objective" },
    { id: "check-in", group: "actions", combo: ["P"], label: "goals-shortcut-check-in", fallback: "Check in on the first key result" },
    { id: "save", group: "actions", combo: ["Ctrl", "Enter"], label: "goals-shortcut-save", fallback: "Save the open dialog" },
    { id: "export", group: "actions", combo: ["X"], label: "goals-export", fallback: "Export objectives as CSV" },
    { id: "search", group: "navigation", combo: ["/"], label: "goals-search-label", fallback: "Search objectives" },
    { id: "filter", group: "navigation", combo: ["F"], label: "goals-shortcut-filter", fallback: "Focus the period filter" },
    { id: "next-view", group: "navigation", combo: ["V"], label: "goals-shortcut-next-view", fallback: "Next view" },
    { id: "previous-view", group: "navigation", combo: ["Shift", "V"], label: "goals-shortcut-previous-view", fallback: "Previous view" },
    { id: "list-nav", group: "navigation", combo: ["\u2191", "\u2193"], label: "goals-shortcut-list-nav", fallback: "Move between objectives" },
    { id: "activate", group: "navigation", combo: ["Enter"], label: "goals-shortcut-activate", fallback: "Open the focused objective" },
    { id: "help", group: "dialogs", combo: ["?"], label: "goals-shortcuts-title", fallback: "Show this shortcut list" },
    { id: "close", group: "dialogs", combo: ["Esc"], label: "goals-shortcut-close", fallback: "Close the dialog or panel" },
  ];

  const GROUPS = [
    { id: "actions", label: "goals-shortcuts-actions", fallback: "Actions" },
    { id: "navigation", label: "goals-shortcuts-navigation", fallback: "Navigation" },
    { id: "dialogs", label: "goals-shortcuts-dialogs", fallback: "Dialogs" },
  ];

  function rootEl() {
    return document.querySelector('[data-gb-app="goals"]');
  }

  function ownWindow(root) {
    const win = root.closest(".window-element, .window-element-glass, .window");
    if (!win) return true;
    const manager = window.WindowManager;
    if (!manager || !manager.activeWindowId) return true;
    return win.id === "window-" + manager.activeWindowId;
  }

  function isTyping(element) {
    if (!element || element.nodeType !== 1) return false;
    const tag = String(element.tagName || "").toUpperCase();
    if (tag === "INPUT" || tag === "TEXTAREA" || tag === "SELECT") return true;
    if (element.isContentEditable === true) return true;
    const editable = element.getAttribute && element.getAttribute("contenteditable");
    return editable !== null && editable !== "false";
  }

  function announce(message) {
    if (typeof app.announce === "function") app.announce(message);
  }

  function needSelection() {
    announce(t("goals-select-objective", "Select an objective first."));
  }

  function selected() {
    return app.state && app.state.selectedObjective ? app.state.selectedObjective : null;
  }

  // ------------------------------------------------------------- the actions

  function newObjective() {
    if (typeof app.showCreateObjectiveModal !== "function") return false;
    app.showCreateObjectiveModal();
    return true;
  }

  function newKeyResult() {
    const objective = selected();
    if (!objective) {
      needSelection();
      return true;
    }
    if (typeof app.addKeyResult !== "function") return false;
    app.addKeyResult(objective.id);
    return true;
  }

  function editObjective() {
    const objective = selected();
    if (!objective) {
      needSelection();
      return true;
    }
    if (typeof app.editObjective !== "function") return false;
    app.editObjective(objective.id);
    return true;
  }

  function checkIn() {
    const objective = selected();
    if (!objective) {
      needSelection();
      return true;
    }
    const open = function (keyResults) {
      const first = (keyResults || [])[0];
      if (!first) {
        announce(t("goals-no-key-results", "This objective has no key results yet."));
        return;
      }
      if (typeof window.checkIn === "function") window.checkIn(first.id);
    };
    if (Array.isArray(objective.key_results) && objective.key_results.length) {
      open(objective.key_results);
      return true;
    }
    fetch(`/api/goals/objectives/${encodeURIComponent(objective.id)}/key-results`, {
      headers: { Accept: "application/json" },
    })
      .then(function (response) {
        if (!response.ok) throw new Error("HTTP " + response.status);
        return response.json();
      })
      .then(function (rows) { open(Array.isArray(rows) ? rows : (rows.key_results || [])); })
      .catch(function (error) {
        console.error("goals check-in lookup failed", error);
        announce(t("goals-check-in-failed", "Could not save the check-in"));
      });
    return true;
  }

  function focusFilter() {
    const select = document.getElementById("period-select");
    if (!select) return false;
    select.focus();
    return true;
  }

  function focusSearch() {
    const input = document.getElementById("goals-search");
    if (!input) return false;
    input.focus();
    if (typeof input.select === "function") input.select();
    return true;
  }

  function exportGoals() {
    const period = typeof app.currentPeriod === "function" ? app.currentPeriod() : "";
    const url = "/api/goals/export?format=csv" + (period ? "&period=" + encodeURIComponent(period) : "");
    const link = document.createElement("a");
    link.href = url;
    link.download = "";
    link.rel = "noopener";
    document.body.appendChild(link);
    link.click();
    link.remove();
    announce(t("goals-export-started", "Export started."));
    return true;
  }

  function saveDialog() {
    const host = document.getElementById("goals-modal");
    if (!host || !host.children.length) return false;
    const form = host.querySelector("form");
    if (!form) return false;
    if (typeof form.requestSubmit === "function") form.requestSubmit();
    else if (typeof form.submit === "function") form.submit();
    return true;
  }

  function changeView(step) {
    const current = (app.state && app.state.currentView) || "dashboard";
    let index = VIEWS.indexOf(current);
    if (index < 0) index = 0;
    const next = VIEWS[(index + step + VIEWS.length) % VIEWS.length];
    if (typeof app.switchGoalsView !== "function") return false;
    app.switchGoalsView(next);
    const tab = document.querySelector('.goals-app .view-btn[data-view="' + next + '"]');
    if (tab) tab.focus();
    return true;
  }

  function nextView() {
    return changeView(1);
  }

  function previousView() {
    return changeView(-1);
  }

  const ACTIONS = {
    "new-objective": newObjective,
    "new-key-result": newKeyResult,
    "edit-objective": editObjective,
    "check-in": checkIn,
    save: saveDialog,
    export: exportGoals,
    search: focusSearch,
    filter: focusFilter,
    "next-view": nextView,
    "previous-view": previousView,
    help: toggleHelp,
  };

  // ------------------------------------------------------------ help overlay

  function comboHtml(keys) {
    return keys.map(function (key) {
      return "<kbd>" + app.escapeHtml(key) + "</kbd>";
    }).join("");
  }

  function helpMarkup() {
    const sections = GROUPS.map(function (group) {
      const rows = SHORTCUTS.filter(function (item) { return item.group === group.id; })
        .map(function (item) {
          const label = t(item.label, item.fallback);
          return '<li><span>' + app.escapeHtml(label) + '</span><span class="goals-help-combo">' +
            comboHtml(item.combo) + "</span></li>";
        })
        .join("");
      return '<section class="goals-help-section" aria-label="' + app.escapeHtml(t(group.label, group.fallback)) + '">' +
        "<h3>" + app.escapeHtml(t(group.label, group.fallback)) + "</h3>" +
        '<ul class="goals-help-keys">' + rows + "</ul></section>";
    }).join("");
    return '<div class="goals-help-panel">' +
      '<header class="goals-help-header">' +
      '<h2 id="' + HELP_ID + '-title">' +
      app.escapeHtml(t("goals-shortcuts-title", "Keyboard shortcuts")) + "</h2>" +
      '<button type="button" class="goals-help-close" aria-label="' +
      app.escapeHtml(t("action-close", "Close")) + '">\u00d7</button>' +
      "</header>" +
      '<p class="goals-help-hint">' +
      app.escapeHtml(t("goals-shortcuts-hint", "Shortcuts work while the Goals window is active and the cursor is not in a field.")) +
      "</p>" + sections + "</div>";
  }

  function triggerElement() {
    const active = document.activeElement;
    if (active && active !== document.body && active !== document.documentElement && active.nodeType === 1) {
      return active;
    }
    return document.getElementById("goals-help-btn");
  }

  function closeHelp(node) {
    const overlay = node || document.getElementById(HELP_ID);
    if (!overlay) return false;
    overlay.remove();
    if (typeof app.closeLayer === "function") app.closeLayer(overlay);
    return true;
  }

  function toggleHelp() {
    const open = document.getElementById(HELP_ID);
    if (open) return closeHelp(open);
    const root = rootEl();
    if (!root) return false;
    const overlay = document.createElement("div");
    overlay.id = HELP_ID;
    overlay.className = "goals-help";
    overlay.setAttribute("role", "dialog");
    overlay.setAttribute("aria-modal", "true");
    overlay.setAttribute("aria-labelledby", HELP_ID + "-title");
    overlay.innerHTML = helpMarkup();
    root.appendChild(overlay);
    overlay.addEventListener("click", function (event) {
      if (event.target === overlay) closeHelp(overlay);
      else if (event.target.closest && event.target.closest(".goals-help-close")) closeHelp(overlay);
    });
    if (typeof app.openLayer === "function") {
      app.openLayer(overlay, {
        returnFocus: triggerElement(),
        initial: overlay.querySelector(".goals-help-close"),
      });
    }
    announce(t("goals-shortcuts-title", "Keyboard shortcuts"));
    return true;
  }

  window.toggleGoalsHelp = toggleHelp;
  window.exportGoalsCsv = exportGoals;

  // -------------------------------------------------------------- dispatcher

  function pressedId(event) {
    const key = event.key;
    if (key === "Enter" && (event.ctrlKey || event.metaKey)) return "save";
    if (event.ctrlKey || event.metaKey || event.altKey) return "";
    if (key === "?") return "help";
    if (key === "/") return event.shiftKey ? "help" : "search";
    if (key.length !== 1) return "";
    const lower = key.toLowerCase();
    if (lower === "v") return event.shiftKey ? "previous-view" : "next-view";
    return {
      n: "new-objective",
      k: "new-key-result",
      e: "edit-objective",
      p: "check-in",
      f: "filter",
      x: "export",
    }[lower] || "";
  }

  function onKeydown(event) {
    if (event.defaultPrevented || event.isComposing) return;
    const root = rootEl();
    if (!root) return;
    if (!ownWindow(root)) return;
    const target = event.target;
    const insideRoot = root.contains(target);
    if (!insideRoot && target !== document.body && target !== document.documentElement) return;

    if (event.key === "Escape") {
      const closed = typeof app.closeTop === "function" ? app.closeTop() : false;
      if (closed) {
        event.preventDefault();
        event.stopPropagation();
        return;
      }
      // The suite-wide Esc handler removes every `[id$="-modal"]` node, which
      // would delete the empty #goals-modal container and break the next
      // dialog. Keep Esc inside the Goals window.
      if (insideRoot) event.stopPropagation();
      return;
    }
    if (event.repeat) return;
    // Ctrl+Enter saves from inside a field too; every other key is ignored
    // while the user is typing.
    const saveCombo = event.key === "Enter" && (event.ctrlKey || event.metaKey);
    if (!saveCombo && (isTyping(event.target) || isTyping(document.activeElement))) return;

    const id = pressedId(event);
    if (!id) return;
    if (document.getElementById(HELP_ID) && id !== "help") return;
    if (id !== "save" && id !== "help" && typeof app.isDialogOpen === "function" && app.isDialogOpen()) {
      return;
    }
    const action = ACTIONS[id];
    if (typeof action !== "function") return;
    if (action() === false) return;
    event.preventDefault();
    event.stopPropagation();
  }

  function dispose() {
    document.removeEventListener("keydown", onKeydown, true);
    document.removeEventListener("gb-window-close", onWindowClose);
    closeHelp();
  }

  const hostId = (function () {
    const root = rootEl();
    const win = root && root.closest(".window-element, .window-element-glass, .window");
    return win && win.id ? win.id.replace(/^window-/, "") : "";
  })();

  function onWindowClose(event) {
    const id = event && event.detail ? event.detail.id : "";
    if (!hostId || String(id) !== hostId) return;
    dispose();
  }

  if (window.__gbGoalsShortcuts && typeof window.__gbGoalsShortcuts.dispose === "function") {
    window.__gbGoalsShortcuts.dispose();
  }
  window.__gbGoalsShortcuts = { dispose: dispose };

  document.addEventListener("keydown", onKeydown, true);
  document.addEventListener("gb-window-close", onWindowClose);

  Object.assign(app, {
    shortcuts: SHORTCUTS,
    toggleGoalsHelp: toggleHelp,
    exportGoalsCsv: exportGoals,
    disposeShortcuts: dispose,
  });
})(window.__gbGoals = window.__gbGoals || {});
