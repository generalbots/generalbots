"use strict";

/*
 * Lists — member panel and contextual handoff (#3479).
 *
 * The panel keeps the frequent membership commands visible with an icon and a
 * text label. Keyboard equivalents are declared with aria-keyshortcuts and
 * handled for the open dialog: / search, U undo, A ask, R remove selected and
 * Ctrl/Cmd+Enter add selected. Every re-render restores the field and caret
 * that was active, and closing the dialog returns focus to the opener.
 */
(function (window, document) {
  var M = window.GBListMembership;
  if (!M) return;
  if (M.panelReady) return;
  M.panelReady = true;

  var pickerResults = [];
  var pickerSelected = {};

  function t(key, fallback, params) { return M.t(key, fallback, params); }
  function esc(value) { return M.esc(value); }

  function icon(name) {
    var paths = {
      undo: '<path d="M9 14 4 9l5-5"/><path d="M4 9h10a6 6 0 0 1 0 12h-3"/>',
      chat: '<path d="M4 5h16v11H9l-5 4V5Z"/><path d="M8 9h8m-8 4h5"/>',
      plus: '<path d="M12 5v14M5 12h14"/>',
      trash: '<path d="M4 7h16m-10 4v6m4-6v6M6 7l1 13h10l1-13M9 7V4h6v3"/>',
      search: '<circle cx="11" cy="11" r="7"/><path d="m20 20-4-4"/>',
      close: '<path d="M6 6l12 12M18 6 6 18"/>',
    };
    return '<svg width="14" height="14" viewBox="0 0 24 24" fill="none" ' +
      'stroke="currentColor" stroke-width="1.8" stroke-linecap="round" ' +
      'stroke-linejoin="round" aria-hidden="true" focusable="false">' +
      (paths[name] || "") + "</svg>";
  }

  function selectedIds() {
    var chosen = M.selectionFor(M.state.listId);
    return Object.keys(chosen).filter(function (id) { return chosen[id]; });
  }

  function memberIds() {
    var ids = {};
    M.state.members.forEach(function (member) { ids[String(member.id)] = true; });
    return ids;
  }

  function render(options) {
    var els = M.modalEls();
    if (!els.content) return;
    var listId = M.state.listId;
    var view = M.stateFor(listId);
    var chosen = M.selectionFor(listId);
    var rows = M.filterMembers();
    var focused = document.activeElement;
    var hadFocus = !!focused && els.content.contains(focused);
    var activeId = hadFocus ? focused.id : "";
    var caret = hadFocus && typeof focused.selectionStart === "number"
      ? [focused.selectionStart, focused.selectionEnd] : null;
    var scroll = els.content.scrollTop;
    var selectedCount = selectedIds().length;
    var stack = M.undoStackFor(listId);
    var html = "";

    if (M.state.loadFailed) {
      html += '<p class="lm-error" role="alert">' + esc(M.state.error) + "</p>";
      html += '<div class="lm-bulk"><button type="button" class="lm-btn" id="lm-retry">' +
        esc(t("action-retry", "Retry")) + "</button></div>";
      els.content.innerHTML = html;
      var retry = document.getElementById("lm-retry");
      if (retry) {
        retry.addEventListener("click", function () {
          M.load(listId, { focus: "#lm-search" });
        });
      }
      return;
    }

    if (M.state.error) {
      html += '<p class="lm-error" role="alert">' + esc(M.state.error) + "</p>";
    }

    html += '<div class="lm-toolbar">';
    html += '<label class="lm-search"><span class="lm-sr">' +
      esc(t("lists-members-search-label", "Search members")) + '</span>';
    html += '<input type="search" id="lm-search" value="' + esc(view.query) +
      '" aria-keyshortcuts="/" placeholder="' +
      esc(t("lists-members-search-placeholder", "Search this list by name or e-mail")) + '"></label>';
    html += '<div class="lm-chips" role="group" aria-label="' +
      esc(t("lists-members-filters", "Filters")) + '">';
    [["all", t("lists-members-filter-all", "All")],
      ["subscribed", t("lists-members-filter-subscribed", "Subscribed")],
      ["unsubscribed", t("lists-members-filter-unsubscribed", "Unsubscribed")]].forEach(function (pair) {
      html += '<button type="button" class="lm-chip" data-status="' + pair[0] + '" aria-pressed="' +
        (view.status === pair[0]) + '">' + esc(pair[1]) + "</button>";
    });
    if (view.query) {
      html += '<button type="button" class="lm-chip lm-chip-query" data-clear-query="1">' +
        esc(t("lists-members-chip-query", "Search: {query}", { query: view.query })) + " ×</button>";
    }
    html += "</div>";
    html += '<span class="lm-count" role="status" aria-live="polite">' +
      esc(t("lists-members-count", "{shown} shown · {unique} unique members", {
        shown: rows.length, unique: M.state.unique,
      })) + "</span>";
    html += '<button type="button" class="lm-btn" id="lm-undo" aria-keyshortcuts="U"' +
      (stack.length ? "" : " disabled") + ">" + icon("undo") + " " +
      esc(t("lists-members-undo", "Undo ({count})", { count: stack.length })) + "</button>";
    html += '<button type="button" class="lm-btn" id="lm-ask" aria-keyshortcuts="A">' +
      icon("chat") + " " + esc(t("lists-members-ask", "Ask why")) + "</button>";
    html += "</div>";

    html += '<p class="lm-hint">' +
      esc(t("lists-members-hint",
        "Removing somebody from this list keeps their contact record and their other lists.")) +
      "</p>";

    if (!rows.length) {
      html += '<p class="lm-empty">' + esc(M.state.members.length
        ? t("lists-members-no-match", "No member matches this filter.")
        : t("lists-members-empty", "No members yet. Add contacts from the picker below.")) + "</p>";
    } else {
      html += '<ul class="lm-list" role="list">';
      rows.forEach(function (member) {
        var id = String(member.id);
        html += '<li class="lm-row" data-id="' + esc(id) + '">';
        html += '<label class="lm-check"><input type="checkbox" data-select="' + esc(id) +
          '"' + (chosen[id] ? " checked" : "") + ' aria-label="' +
          esc(t("lists-members-select", "Select {name}", { name: member.name || member.email })) +
          '"></label>';
        html += '<span class="lm-body"><span class="lm-name">' + esc(member.name || member.email) +
          "</span>";
        html += '<span class="lm-email">' + esc(member.email) + "</span></span>";
        html += '<span class="lm-status' + (member.subscribed === false ? " is-off" : "") + '">' +
          esc(member.subscribed === false
            ? t("lists-members-unsubscribed", "Unsubscribed")
            : t("lists-members-subscribed", "Subscribed")) + "</span>";
        html += '<button type="button" class="lm-btn lm-btn-remove" data-remove="' + esc(id) +
          '" title="' + esc(t("lists-members-remove-title",
            "Remove from this list only; the contact stays")) + '">' + icon("trash") + " " +
          esc(t("lists-members-remove", "Remove from list")) + "</button>";
        html += "</li>";
      });
      html += "</ul>";
      html += '<div class="lm-bulk"><button type="button" class="lm-btn" id="lm-remove-selected" ' +
        'aria-keyshortcuts="R"' + (selectedCount ? "" : " disabled") + ">" + icon("trash") + " " +
        esc(t("lists-members-remove-selected", "Remove selected")) + "</button></div>";
    }

    html += '<section class="lm-picker" aria-labelledby="lm-picker-title">';
    html += '<h3 id="lm-picker-title">' + esc(t("lists-members-picker-title", "Add contacts")) + "</h3>";
    html += '<label class="lm-search"><span class="lm-sr">' +
      esc(t("lists-members-picker-label", "Search contacts")) + "</span>";
    html += '<input type="search" id="lm-picker-search" placeholder="' +
      esc(t("lists-members-picker-placeholder", "Search contacts by name or e-mail")) + '"></label>';
    html += '<div id="lm-picker-results" role="list"></div>';
    html += '<button type="button" class="lm-btn lm-btn-primary" id="lm-add-selected" ' +
      'aria-keyshortcuts="Control+Enter" disabled>' + icon("plus") + " " +
      esc(t("lists-members-add-selected", "Add selected")) + "</button>";
    html += "</section>";

    els.content.innerHTML = html;
    wire(els.content);
    renderPicker();
    els.content.scrollTop = scroll;
    restoreFocus(options, hadFocus, activeId, caret);
  }

  function restoreFocus(options, hadFocus, activeId, caret) {
    var content = M.modalEls().content;
    if (!content) return;
    var target = null;
    var selector = options && options.focus;
    if (selector) target = content.querySelector(selector);
    if (!target && activeId) target = document.getElementById(activeId);
    if (target && target.disabled) target = content.querySelector("#lm-search");
    if (!target || (!hadFocus && !selector)) return;
    target.focus({ preventScroll: true });
    if (caret && typeof target.setSelectionRange === "function") {
      try { target.setSelectionRange(caret[0], caret[1]); } catch (error) { void error; }
    }
  }

  function wire(root) {
    var search = root.querySelector("#lm-search");
    if (search) {
      search.addEventListener("input", function () {
        M.stateFor(M.state.listId).query = this.value;
        render({ focus: "#lm-search" });
      });
    }
    root.querySelectorAll("[data-status]").forEach(function (node) {
      node.addEventListener("click", function () {
        var status = node.getAttribute("data-status");
        M.stateFor(M.state.listId).status = status;
        render({ focus: '[data-status="' + status + '"]' });
      });
    });
    var clear = root.querySelector("[data-clear-query]");
    if (clear) {
      clear.addEventListener("click", function () {
        M.stateFor(M.state.listId).query = "";
        render({ focus: "#lm-search" });
      });
    }
    root.querySelectorAll("[data-select]").forEach(function (box) {
      box.addEventListener("change", function () {
        var chosen = M.selectionFor(M.state.listId);
        var id = box.getAttribute("data-select");
        if (box.checked) chosen[id] = true;
        else delete chosen[id];
        var bulk = document.getElementById("lm-remove-selected");
        if (bulk) bulk.disabled = !selectedIds().length;
      });
    });
    root.querySelectorAll("[data-remove]").forEach(function (node) {
      node.addEventListener("click", function () {
        M.change("remove", node.getAttribute("data-remove"));
      });
    });
    var removeSelected = root.querySelector("#lm-remove-selected");
    if (removeSelected) removeSelected.addEventListener("click", M.removeSelected);
    var undo = root.querySelector("#lm-undo");
    if (undo) undo.addEventListener("click", M.undo);
    var ask = root.querySelector("#lm-ask");
    if (ask) ask.addEventListener("click", askInChat);
    var pickerSearch = root.querySelector("#lm-picker-search");
    if (pickerSearch) {
      var timer = null;
      pickerSearch.addEventListener("input", function () {
        var value = this.value;
        clearTimeout(timer);
        timer = setTimeout(function () { searchContacts(value); }, 250);
      });
    }
    var addSelected = root.querySelector("#lm-add-selected");
    if (addSelected) addSelected.addEventListener("click", addSelectedContacts);
  }

  function searchContacts(query) {
    var needle = (query || "").trim();
    pickerResults = [];
    if (needle.length < 2) { renderPicker(); return; }
    M.request("/api/xrm/lists/contacts/search?q=" + encodeURIComponent(needle))
      .then(function (data) {
        pickerResults = (data && data.contacts) || [];
        renderPicker();
      })
      .catch(function () {
        pickerResults = [];
        renderPicker();
      });
  }

  function syncAddButton() {
    var add = document.getElementById("lm-add-selected");
    if (add) add.disabled = !Object.keys(pickerSelected).length;
  }

  function renderPicker() {
    var host = document.getElementById("lm-picker-results");
    if (!host) return;
    var ids = memberIds();
    host.textContent = "";
    if (!pickerResults.length) {
      var empty = document.createElement("p");
      empty.className = "lm-empty";
      empty.textContent = t("lists-members-picker-empty",
        "Type at least two characters to search contacts.");
      host.appendChild(empty);
      syncAddButton();
      return;
    }
    pickerResults.forEach(function (contact) {
      var already = ids[String(contact.id)];
      var row = document.createElement("label");
      row.className = "lm-picker-row" + (already ? " is-member" : "");
      var box = document.createElement("input");
      box.type = "checkbox";
      box.disabled = !!already;
      box.checked = !!pickerSelected[String(contact.id)] && !already;
      box.setAttribute("data-pick", contact.id);
      box.addEventListener("change", function () {
        if (box.checked) pickerSelected[String(contact.id)] = true;
        else delete pickerSelected[String(contact.id)];
        syncAddButton();
      });
      row.appendChild(box);
      var body = document.createElement("span");
      body.className = "lm-body";
      var name = document.createElement("span");
      name.className = "lm-name";
      name.textContent = contact.name || contact.email;
      var email = document.createElement("span");
      email.className = "lm-email";
      email.textContent = contact.email;
      body.appendChild(name);
      body.appendChild(email);
      row.appendChild(body);
      if (already) {
        var badge = document.createElement("span");
        badge.className = "lm-status";
        badge.textContent = t("lists-members-already", "Already in list");
        row.appendChild(badge);
      }
      host.appendChild(row);
    });
    syncAddButton();
  }

  function addSelectedContacts() {
    var listId = M.state.listId;
    var ids = Object.keys(pickerSelected).filter(function (id) { return pickerSelected[id]; });
    if (!listId || !ids.length) return Promise.resolve();
    var chain = Promise.resolve();
    ids.forEach(function (contactId) {
      chain = chain.then(function () { return M.applyChange("add", contactId); });
    });
    pickerSelected = {};
    return chain
      .then(function () { return M.load(listId, { focus: "#lm-picker-search" }); })
      .catch(function (error) {
        M.state.error = M.t("lists-members-change-failed",
          "Could not update membership: {reason}", {
            reason: error && error.message ? error.message : String(error),
          });
        render({ focus: "#lm-picker-search" });
      });
  }

  function askInChat() {
    if (!window.GBEntityChat || typeof window.GBEntityChat.mount !== "function") return;
    var listId = M.state.listId;
    var list = M.state.list || {};
    var context = [
      t("lists-members-fact-members", "Members: {count}", { count: M.state.unique }),
      t("lists-members-fact-selected", "Selected: {count}", { count: selectedIds().length }),
      t("lists-members-fact-rule", "Rule: {rule}", {
        rule: (list.list_type || "static") + (list.query_text ? " · " + list.query_text : ""),
      }),
    ].join("; ");
    function recheck() {
      return M.request("/api/xrm/lists/" + encodeURIComponent(listId))
        .then(function () { return { allowed: true }; })
        .catch(function () {
          return { allowed: false, message: t("lists-members-access",
            "You no longer have access to this audience.") };
        });
    }
    // Re-check before opening and again when the person asks in Chat. Only
    // counts and the rule summary leave the app; member details never do.
    recheck().then(function (verdict) {
      if (verdict.allowed === false) {
        M.state.error = verdict.message;
        render({ focus: "#lm-ask" });
        return;
      }
      window.GBEntityChat.mount({
        title: t("lists-members-title", "Members"),
        entity: {
          type: "list", id: listId,
          name: list.name || t("lists-unnamed", "List"),
        },
        context: context,
        question: t("lists-members-question", "Explain why this audience changed."),
        recheck: recheck,
      });
    }).catch(function (error) {
      M.state.error = M.t("lists-members-access",
        "You no longer have access to this audience.") + " " +
        (error && error.message ? error.message : "");
      render({ focus: "#lm-ask" });
    });
  }

  function resetPanel() {
    pickerResults = [];
    pickerSelected = {};
  }

  function onKeydown(event) {
    var modal = M.modalEls().modal;
    if (!modal || modal.style.display === "none" || !modal.contains(event.target)) return;
    if (event.key === "Escape") {
      event.preventDefault();
      M.close();
      return;
    }
    var target = event.target;
    var tag = String(target && target.tagName || "").toLowerCase();
    if (tag === "input" || tag === "textarea" || tag === "select" || target.isContentEditable) return;
    var key = String(event.key || "").toLowerCase();
    if (key === "/" && !event.ctrlKey && !event.metaKey && !event.altKey) {
      event.preventDefault();
      var search = document.getElementById("lm-search");
      if (search) search.focus();
    } else if (key === "u" && !event.ctrlKey && !event.metaKey && !event.altKey) {
      event.preventDefault();
      M.undo();
    } else if (key === "a" && !event.ctrlKey && !event.metaKey && !event.altKey) {
      event.preventDefault();
      askInChat();
    } else if (key === "r" && !event.ctrlKey && !event.metaKey && !event.altKey) {
      event.preventDefault();
      M.removeSelected();
    } else if (event.key === "Enter" && (event.ctrlKey || event.metaKey)) {
      event.preventDefault();
      addSelectedContacts();
    }
  }

  M.renderImpl = render;
  M.resetPanel = resetPanel;
  document.addEventListener("keydown", onKeydown);
})(window, document);
