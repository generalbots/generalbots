"use strict";

/*
 * Lists — editable audience membership (#3479).
 *
 * Core state, API access and history for the member panel. The rendered panel
 * lives in 08_membership_panel.js and the CSV preview in
 * 09_membership_import.js so every file stays focused and reviewable.
 *
 * Membership is separate from the contact record: removing somebody deletes
 * only the `marketing_list_contacts` row. Undo applies the inverse membership
 * operation, and every write is idempotent, so repeating it is safe.
 */
(function (window, document) {
  if (window.GBListMembership) return;

  var M;
  var current = {
    listId: null, list: null, members: [], unique: 0, error: "", loadFailed: false,
  };
  var filters = {};        // listId -> {query, status}
  var selection = {};      // listId -> {contactId: true}
  var undoByList = {};     // listId -> [{op, contactId, email, name}]
  var opener = null;

  function t(key, fallback, params) {
    var text = typeof window.gbT === "function" ? window.gbT(key, fallback) : fallback;
    if (!params) return text;
    return Object.keys(params).reduce(function (out, name) {
      return out.split("{" + name + "}").join(String(params[name]));
    }, text);
  }

  function esc(value) {
    return String(value == null ? "" : value)
      .replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;")
      .replace(/"/g, "&quot;").replace(/'/g, "&#39;");
  }

  function responseError(response) {
    return response.text().then(function (raw) {
      var text = String(raw || "").trim();
      var message = "";
      try {
        var body = JSON.parse(text);
        if (body && typeof body === "object") {
          message = String(body.message || body.error || body.detail || body.code || "");
        }
      } catch (error) { void error; }
      if (!message && text && text.charAt(0) !== "<" && text.length <= 300) message = text;
      return message || ("HTTP " + response.status);
    }).catch(function () {
      return "HTTP " + response.status;
    });
  }

  function request(path, options) {
    var init = Object.assign({ credentials: "same-origin" }, options || {});
    if (init.body && !init.headers) init.headers = { "Content-Type": "application/json" };
    return fetch(path, init).then(function (response) {
      if (!response.ok) {
        return responseError(response).then(function (message) {
          throw new Error(message);
        });
      }
      return response.status === 204 ? null : response.json();
    });
  }

  function stateFor(listId) {
    if (!filters[listId]) filters[listId] = { query: "", status: "all" };
    return filters[listId];
  }

  function selectionFor(listId) {
    if (!selection[listId]) selection[listId] = {};
    return selection[listId];
  }

  function undoStackFor(listId) {
    if (!undoByList[listId]) undoByList[listId] = [];
    return undoByList[listId];
  }

  function modalEls() {
    return {
      modal: document.getElementById("members-modal"),
      content: document.getElementById("members-content"),
      title: document.getElementById("members-modal-title"),
    };
  }

  function filterMembers() {
    var view = stateFor(current.listId);
    var needle = (view.query || "").toLowerCase();
    return current.members.filter(function (member) {
      if (view.status === "subscribed" && member.subscribed === false) return false;
      if (view.status === "unsubscribed" && member.subscribed !== false) return false;
      if (!needle) return true;
      return String(member.name || "").toLowerCase().indexOf(needle) >= 0 ||
        String(member.email || "").toLowerCase().indexOf(needle) >= 0;
    });
  }

  function syncLegacyRow() {
    var legacy = document.getElementById("add-member-search");
    if (legacy && legacy.parentNode) legacy.parentNode.style.display = "none";
  }

  function resetForList(listId) {
    if (current.listId !== listId) {
      current.list = null;
      current.error = "";
      current.loadFailed = false;
      if (typeof M.resetPanel === "function") M.resetPanel();
    }
  }

  function render(options) {
    if (typeof M.renderImpl === "function") return M.renderImpl(options);
    return undefined;
  }

  function load(listId, options) {
    if (!listId) return Promise.resolve();
    resetForList(listId);
    current.listId = listId;
    stateFor(listId);
    var ensureList = current.list
      ? Promise.resolve(current.list)
      : request("/api/xrm/lists/" + encodeURIComponent(listId)).catch(function () { return null; });
    return ensureList
      .then(function (list) {
        if (list) {
          current.list = list;
          var title = document.getElementById("members-modal-title");
          if (title) {
            title.textContent = (list.name || t("lists-unnamed", "List")) + " · " +
              t("lists-members-title", "Members");
          }
        }
        return request("/api/xrm/lists/" + encodeURIComponent(listId) + "/members");
      })
      .then(function (data) {
        current.members = (data && data.members) || [];
        current.unique = (data && data.unique_count != null) ? data.unique_count : current.members.length;
        current.error = "";
        current.loadFailed = false;
      })
      .catch(function (error) {
        current.members = [];
        current.unique = 0;
        current.loadFailed = true;
        current.error = t("lists-members-load-failed", "Could not load this audience: {reason}", {
          reason: error && error.message ? error.message : String(error),
        });
      })
      .then(function () {
        render(options);
        if (typeof window.GBListsRefresh === "function") window.GBListsRefresh();
      });
  }

  /* One membership write plus the history entry that reverses it. Callers
     chain this for bulk edits so two requests never run out of order. */
  function applyChange(op, contactId) {
    var listId = current.listId;
    if (!listId || !contactId) return Promise.resolve(false);
    var member = current.members.filter(function (row) {
      return String(row.id) === String(contactId);
    })[0] || {};
    var removeMembership = function () {
      return request("/api/xrm/lists/" + encodeURIComponent(listId) + "/members/" +
        encodeURIComponent(contactId), { method: "DELETE" });
    };
    var addMembership = function () {
      return request("/api/xrm/lists/" + encodeURIComponent(listId) + "/members", {
        method: "POST",
        body: JSON.stringify({ contact_id: contactId }),
      });
    };
    var action = op === "remove" ? removeMembership : addMembership;
    return action().then(function (data) {
      var unchanged = (op === "add" && data && data.added === false) ||
        (op === "remove" && data && data.removed === false);
      if (!unchanged) {
        undoStackFor(listId).push({
          listId: listId, op: op, contactId: contactId,
          email: member.email, name: member.name,
        });
      }
      return true;
    });
  }

  function failureMessage(error, key, fallback) {
    return t(key, fallback, {
      reason: error && error.message ? error.message : String(error),
    });
  }

  function change(op, contactId) {
    var listId = current.listId;
    if (!listId || !contactId) return Promise.resolve();
    current.error = "";
    return applyChange(op, contactId)
      .then(function () { return load(listId, { focus: "#lm-undo" }); })
      .catch(function (error) {
        current.error = failureMessage(error, "lists-members-change-failed",
          "Could not update membership: {reason}");
        render({ focus: "#lm-undo" });
      });
  }

  function removeSelected() {
    var listId = current.listId;
    if (!listId) return Promise.resolve();
    var chosen = selectionFor(listId);
    var ids = Object.keys(chosen).filter(function (id) { return chosen[id]; });
    if (!ids.length) return Promise.resolve();
    current.error = "";
    var chain = Promise.resolve();
    ids.forEach(function (contactId) {
      chain = chain.then(function () { return applyChange("remove", contactId); });
    });
    return chain
      .then(function () {
        ids.forEach(function (contactId) { delete chosen[contactId]; });
        return load(listId, { focus: "#lm-remove-selected" });
      })
      .catch(function (error) {
        current.error = failureMessage(error, "lists-members-change-failed",
          "Could not update membership: {reason}");
        render({ focus: "#lm-remove-selected" });
      });
  }

  function undoLast() {
    var listId = current.listId;
    var stack = undoStackFor(listId);
    var entry = stack.pop();
    if (!entry) return Promise.resolve();
    var inverse = entry.op === "remove" ? "add" : "remove";
    var url = "/api/xrm/lists/" + encodeURIComponent(entry.listId) + "/members";
    var action = inverse === "remove"
      ? request(url + "/" + encodeURIComponent(entry.contactId), { method: "DELETE" })
      : request(url, { method: "POST", body: JSON.stringify({ contact_id: entry.contactId }) });
    return action
      .then(function () { return load(listId, { focus: "#lm-undo" }); })
      .catch(function (error) {
        stack.push(entry);
        current.error = failureMessage(error, "lists-members-undo-failed",
          "Could not undo that change: {reason}");
        render({ focus: "#lm-undo" });
      });
  }

  function addByEmail() {
    var input = document.getElementById("add-member-search");
    var email = input ? input.value.trim() : "";
    var listId = current.listId;
    if (!email || !listId) return Promise.resolve();
    current.error = "";
    return request("/api/xrm/lists/" + encodeURIComponent(listId) + "/members", {
      method: "POST",
      body: JSON.stringify({ email: email }),
    }).then(function (data) {
      if (data && data.contact_id) {
        undoStackFor(listId).push({
          listId: listId, op: "add", contactId: data.contact_id, email: email, name: "",
        });
      }
      if (input) input.value = "";
      return load(listId, { focus: "#lm-picker-search" });
    }).catch(function (error) {
      current.error = failureMessage(error, "lists-members-add-failed",
        "Could not add that contact: {reason}");
      render({ focus: "#add-member-search" });
    });
  }

  function openModal(listId) {
    var els = modalEls();
    if (!els.modal || !listId) return;
    opener = document.activeElement;
    resetForList(listId);
    current.listId = listId;
    current.error = "";
    current.loadFailed = false;
    stateFor(listId);
    var list = (window.allLists || []).filter(function (item) { return String(item.id) === String(listId); })[0];
    if (els.title) {
      els.title.textContent = (list ? list.name : t("lists-unnamed", "List")) + " · " +
        t("lists-members-title", "Members");
    }
    els.modal.style.display = "flex";
    syncLegacyRow();
    if (els.content) {
      els.content.innerHTML = '<p class="lm-empty" role="status">' +
        esc(t("lists-members-loading", "Loading members…")) + "</p>";
    }
    load(listId);
  }

  function closeModal() {
    var els = modalEls();
    if (els.modal) els.modal.style.display = "none";
    var target = opener;
    opener = null;
    if (target && typeof target.focus === "function") {
      try { target.focus({ preventScroll: false }); } catch (error) { void error; }
    }
  }

  M = window.GBListMembership = {
    state: current,
    filters: filters,
    selection: selection,
    t: t,
    esc: esc,
    request: request,
    stateFor: stateFor,
    selectionFor: selectionFor,
    undoStackFor: undoStackFor,
    modalEls: modalEls,
    filterMembers: filterMembers,
    load: load,
    applyChange: applyChange,
    change: change,
    removeSelected: removeSelected,
    undo: undoLast,
    open: openModal,
    close: closeModal,
    render: render,
    resetPanel: null,
    renderImpl: null,
  };

  /* Take over the members modal and its legacy controls from lists.js. */
  window.showMembersModal = openModal;
  window.hideMembersModal = closeModal;
  window.loadMembers = function (listId) { return load(listId || current.listId); };
  window.addMemberToList = addByEmail;
})(window, document);
