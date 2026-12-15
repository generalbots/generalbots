"use strict";

/*
 * Sticky Notes group editor (#4030).
 * The compact panel behind the Groups toolbar action creates, renames and
 * dissolves a project, always naming the note count that would move. All
 * controls are keyboard reachable and the destructive action asks first.
 */
(function () {
  if (!window.GBNotes || !window.GBNotesGroups) return;

  var editingId = "";

  function t(key, fallback, params) {
    var text = typeof window.gbT === "function" ? window.gbT(key, fallback) : fallback;
    Object.keys(params || {}).forEach(function (name) {
      text = text.split("{" + name + "}").join(String(params[name]));
    });
    return text;
  }

  function escapeHtml(text) {
    if (window.GBNotesCore && typeof window.GBNotesCore.escape === "function") {
      return window.GBNotesCore.escape(text);
    }
    return String(text).replace(/&/g, "&amp;").replace(/</g, "&lt;")
      .replace(/>/g, "&gt;").replace(/"/g, "&quot;");
  }

  function optionText(name, value) {
    return t("notes-groups-option", "{name} ({count})", { name: name, count: value });
  }

  // The compact toolbar switch: All, Ungrouped, then every named project with
  // its note count. Filtering never rearranges the board.
  function refreshSwitcher() {
    var select = node("notesGroupFilter");
    if (!select) return;
    var state = window.GBNotesGroups;
    var totals = state.count(window.GBNotes.list());
    var html = [];
    html.push('<option value="all">' + escapeHtml(optionText(
      t("notes-groups-all", "All"), totals.all)) + "</option>");
    html.push('<option value="ungrouped">' + escapeHtml(optionText(
      t("notes-groups-ungrouped", "Ungrouped"), totals.ungrouped)) + "</option>");
    state.list().forEach(function (group) {
      html.push('<option value="' + escapeHtml(group.id) + '">' + escapeHtml(optionText(
        group.name, totals.groups[group.id] || 0)) + "</option>");
    });
    select.innerHTML = html.join("");
    select.value = state.selected();
    select.setAttribute("aria-label", t("notes-groups-filter", "Group"));
  }

  // Per-card accessible alternative to drag and drop: a labelled select.
  function selectMarkup(value, label) {
    var groups = window.GBNotesGroups.list();
    var current = window.GBNotesGroups.groupOf(value) || "";
    var html = ['<select class="note-group" data-group-key="' +
      escapeHtml(window.GBNotesGroups.keyOf(value)) +
      '" aria-label="' + escapeHtml(label) + '">'];
    html.push('<option value="">' + escapeHtml(t("notes-groups-ungrouped", "Ungrouped")) + "</option>");
    groups.forEach(function (group) {
      html.push('<option value="' + escapeHtml(group.id) + '"' +
        (group.id === current ? " selected" : "") + ">" + escapeHtml(group.name) + "</option>");
    });
    html.push("</select>");
    return html.join("");
  }

  function node(id) {
    return document.getElementById(id);
  }

  function input() {
    return node("notesGroupName");
  }

  function createButton() {
    return node("notesGroupCreate");
  }

  function cancelButton() {
    return node("notesGroupCancel");
  }

  function resetForm() {
    editingId = "";
    var field = input();
    if (field) field.value = "";
    var create = createButton();
    if (create) create.textContent = t("notes-groups-create", "Create group");
    var cancel = cancelButton();
    if (cancel) cancel.hidden = true;
  }

  function beginRename(group) {
    editingId = group.id;
    var field = input();
    if (field) {
      field.value = group.name;
      if (typeof field.focus === "function") field.focus();
    }
    var create = createButton();
    if (create) create.textContent = t("notes-groups-save", "Save");
    var cancel = cancelButton();
    if (cancel) cancel.hidden = false;
  }

  function submit() {
    var field = input();
    var name = field ? field.value : "";
    var done = editingId
      ? window.GBNotesGroups.rename(editingId, name)
      : !!window.GBNotesGroups.create(name);
    if (done) resetForm();
    return done;
  }

  function dissolve(group) {
    var question = t("notes-groups-dissolve-confirm",
      "Dissolve \"{name}\"? Its notes return to Ungrouped.", { name: group.name });
    var run = function () {
      window.GBNotesGroups.dissolve(group.id);
      resetForm();
    };
    if (window.GBModal && typeof window.GBModal.confirm === "function") {
      window.GBModal.confirm(question, run);
    } else {
      run();
    }
  }

  function actionButton(label, ariaLabel, className) {
    var button = document.createElement("button");
    button.type = "button";
    button.className = className || "notes-groups-action";
    button.textContent = label;
    button.setAttribute("aria-label", ariaLabel);
    return button;
  }

  function row(group, totals) {
    var item = document.createElement("li");
    item.className = "notes-groups-item";
    item.setAttribute("data-group-id", group.id);

    var name = document.createElement("span");
    name.className = "notes-groups-item-name";
    name.textContent = group.name;
    item.appendChild(name);

    var count = Number(totals.groups[group.id] || 0);
    var amount = document.createElement("span");
    amount.className = "notes-groups-item-count";
    amount.textContent = count === 1
      ? t("notes-groups-count-one", "1 note")
      : t("notes-groups-count", "{count} notes", { count: count });
    item.appendChild(amount);

    var rename = actionButton(
      t("notes-groups-rename", "Rename"),
      t("notes-groups-rename-name", "Rename {name}", { name: group.name })
    );
    rename.addEventListener("click", function () { beginRename(group); });
    item.appendChild(rename);

    var remove = actionButton(
      t("notes-groups-dissolve", "Dissolve"),
      t("notes-groups-dissolve-name", "Dissolve {name}", { name: group.name })
    );
    remove.addEventListener("click", function () { dissolve(group); });
    item.appendChild(remove);

    return item;
  }

  function refresh() {
    refreshSwitcher();
    var list = node("notesGroupsList");
    if (!list) return;
    var groups = window.GBNotesGroups.list();
    var totals = window.GBNotesGroups.count(window.GBNotes.list());
    list.innerHTML = "";
    if (!groups.length) {
      var empty = document.createElement("li");
      empty.className = "notes-groups-empty";
      empty.textContent = t("notes-groups-none-yet", "No groups yet.");
      list.appendChild(empty);
    } else {
      groups.forEach(function (group) { list.appendChild(row(group, totals)); });
    }
    if (editingId && !groups.some(function (group) { return group.id === editingId; })) {
      resetForm();
    }
  }

  function toggle() {
    var panel = node("notesGroupsPanel");
    var button = node("notesGroupsManage");
    if (!panel) return false;
    var show = !!panel.hidden;
    panel.hidden = !show;
    if (button) {
      button.setAttribute("aria-expanded", show ? "true" : "false");
      button.setAttribute("aria-pressed", show ? "true" : "false");
    }
    if (show) {
      refresh();
      var field = input();
      if (field && typeof field.focus === "function") field.focus();
    }
    return show;
  }

  function bind() {
    var filter = node("notesGroupFilter");
    if (filter && !filter.__gbGroupsFilterBound) {
      filter.__gbGroupsFilterBound = true;
      filter.addEventListener("change", function () {
        window.GBNotesGroups.setSelected(filter.value);
      });
    }
    var manage = node("notesGroupsManage");
    if (manage && !manage.__gbGroupsManageBound) {
      manage.__gbGroupsManageBound = true;
      manage.addEventListener("click", toggle);
      manage.setAttribute("aria-expanded", node("notesGroupsPanel") && !node("notesGroupsPanel").hidden ? "true" : "false");
    }
    var create = createButton();
    if (create && !create.__gbGroupsCreateBound) {
      create.__gbGroupsCreateBound = true;
      create.addEventListener("click", submit);
    }
    var cancel = cancelButton();
    if (cancel && !cancel.__gbGroupsCancelBound) {
      cancel.__gbGroupsCancelBound = true;
      cancel.addEventListener("click", resetForm);
    }
    var field = input();
    if (field && !field.__gbGroupsFieldBound) {
      field.__gbGroupsFieldBound = true;
      field.addEventListener("keydown", function (event) {
        if (event.key === "Enter") {
          if (event.preventDefault) event.preventDefault();
          submit();
        } else if (event.key === "Escape") {
          resetForm();
          var panel = node("notesGroupsPanel");
          if (panel) panel.hidden = true;
        }
      });
    }
  }

  function init() {
    bind();
    refresh();
  }

  window.GBNotesGroupEditor = {
    refresh: refresh,
    selectMarkup: selectMarkup,
    toggle: toggle,
    submit: submit,
    reset: resetForm,
    editing: function () { return editingId; },
  };

  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", init, { once: true });
  } else {
    init();
  }
})();
