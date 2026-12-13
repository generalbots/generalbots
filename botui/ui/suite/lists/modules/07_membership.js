"use strict";

/*
 * Lists — editable audience membership (#3479).
 *
 * Replaces the read-only member list with an editor that keeps three ideas
 * apart: membership (add/remove), the contact record (never deleted here) and
 * the list itself. Features:
 *  - searchable membership, filter chips (all/subscribed/unsubscribed) and a
 *    chip for the active search, preserved when the list is reopened;
 *  - a contact picker that adds the selected contacts (already-members are
 *    shown but disabled);
 *  - an import preview that separates invalid rows and duplicates before any
 *    write, keeps failed rows retryable, and reports the resulting unique
 *    member count;
 *  - undo for every membership change, applied as the inverse membership
 *    operation, so the contact row itself is never touched;
 *  - a chat handoff carrying the list reference, counts and rule summary only.
 */
(function (window, document) {
  if (window.GBListMembership) return;

  var current = { listId: null, list: null, members: [], unique: 0 };
  var filters = {};       // listId -> {query, status}
  var undoStack = [];     // [{listId, op, contactId, email, name}]
  var pickerResults = [];
  var pickerSelected = {};
  var importState = null;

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

  function request(path, options) {
    var init = Object.assign({ credentials: "same-origin" }, options || {});
    if (init.body && !init.headers) init.headers = { "Content-Type": "application/json" };
    return fetch(path, init).then(function (response) {
      if (!response.ok) throw new Error("HTTP " + response.status);
      return response.status === 204 ? null : response.json();
    });
  }

  function stateFor(listId) {
    if (!filters[listId]) filters[listId] = { query: "", status: "all" };
    return filters[listId];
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

  function render() {
    var els = modalEls();
    if (!els.content) return;
    var view = stateFor(current.listId);
    var rows = filterMembers();
    var html = "";

    if (current.error) {
      html += '<p class="lm-error" role="alert">' + esc(current.error) + "</p>";
    }

    html += '<div class="lm-toolbar">';
    html += '<label class="lm-search"><span class="lm-sr">' +
      esc(t("lists-members-search-label", "Search members")) + '</span>';
    html += '<input type="search" id="lm-search" value="' + esc(view.query) + '" placeholder="' +
      esc(t("lists-members-search-placeholder", "Search this list by name or e-mail")) + '"></label>';
    html += '<div class="lm-chips" role="group" aria-label="' + esc(t("lists-members-filters", "Filters")) + '">';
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
        shown: rows.length, unique: current.unique,
      })) + "</span>";
    html += '<button type="button" class="lm-btn" id="lm-undo"' + (undoStack.length ? "" : " disabled") + ">" +
      esc(t("lists-members-undo", "Undo ({count})", { count: undoStack.length })) + "</button>";
    html += '<button type="button" class="lm-btn" id="lm-ask">' +
      esc(t("lists-members-ask", "Ask why")) + "</button>";
    html += "</div>";

    html += '<p class="lm-hint">' +
      esc(t("lists-members-hint", "Removing somebody from this list keeps their contact record and their other lists.")) + "</p>";

    if (!rows.length) {
      html += '<p class="lm-empty">' + esc(current.members.length
        ? t("lists-members-no-match", "No member matches this filter.")
        : t("lists-members-empty", "No members yet. Add contacts from the picker below.")) + "</p>";
    } else {
      html += '<ul class="lm-list" role="list">';
      rows.forEach(function (member) {
        html += '<li class="lm-row" data-id="' + esc(member.id) + '">';
        html += '<label class="lm-check"><input type="checkbox" data-select="' + esc(member.id) +
          '" aria-label="' + esc(t("lists-members-select", "Select {name}", { name: member.name || member.email })) + '"></label>';
        html += '<span class="lm-body"><span class="lm-name">' + esc(member.name || member.email) + "</span>";
        html += '<span class="lm-email">' + esc(member.email) + "</span></span>";
        html += '<span class="lm-status' + (member.subscribed === false ? " is-off" : "") + '">' +
          esc(member.subscribed === false
            ? t("lists-members-unsubscribed", "Unsubscribed")
            : t("lists-members-subscribed", "Subscribed")) + "</span>";
        html += '<button type="button" class="lm-btn lm-btn-remove" data-remove="' + esc(member.id) + '" title="' +
          esc(t("lists-members-remove-title", "Remove from this list only; the contact stays")) + '">' +
          esc(t("lists-members-remove", "Remove from list")) + "</button>";
        html += "</li>";
      });
      html += "</ul>";
      html += '<div class="lm-bulk"><button type="button" class="lm-btn" id="lm-remove-selected">' +
        esc(t("lists-members-remove-selected", "Remove selected")) + "</button></div>";
    }

    html += '<section class="lm-picker" aria-labelledby="lm-picker-title">';
    html += '<h3 id="lm-picker-title">' + esc(t("lists-members-picker-title", "Add contacts")) + "</h3>";
    html += '<label class="lm-search"><span class="lm-sr">' +
      esc(t("lists-members-picker-label", "Search contacts")) + "</span>";
    html += '<input type="search" id="lm-picker-search" placeholder="' +
      esc(t("lists-members-picker-placeholder", "Search contacts by name or e-mail")) + '"></label>';
    html += '<div id="lm-picker-results" role="list"></div>';
    html += '<button type="button" class="lm-btn lm-btn-primary" id="lm-add-selected">' +
      esc(t("lists-members-add-selected", "Add selected")) + "</button>";
    html += "</section>";

    els.content.innerHTML = html;
    wire(els.content);
    renderPicker();
  }

  function wire(root) {
    var search = root.querySelector("#lm-search");
    if (search) {
      search.addEventListener("input", function () {
        stateFor(current.listId).query = this.value;
        render();
        var again = document.getElementById("lm-search");
        if (again) { again.focus(); again.setSelectionRange(again.value.length, again.value.length); }
      });
    }
    root.querySelectorAll("[data-status]").forEach(function (node) {
      node.addEventListener("click", function () {
        stateFor(current.listId).status = node.getAttribute("data-status");
        render();
      });
    });
    var clear = root.querySelector("[data-clear-query]");
    if (clear) {
      clear.addEventListener("click", function () {
        stateFor(current.listId).query = "";
        render();
      });
    }
    root.querySelectorAll("[data-remove]").forEach(function (node) {
      node.addEventListener("click", function () {
        change("remove", node.getAttribute("data-remove"));
      });
    });
    var removeSelected = root.querySelector("#lm-remove-selected");
    if (removeSelected) {
      removeSelected.addEventListener("click", function () {
        var ids = [];
        root.querySelectorAll("[data-select]").forEach(function (box) {
          if (box.checked) ids.push(box.getAttribute("data-select"));
        });
        ids.forEach(function (id) { change("remove", id); });
      });
    }
    var undo = root.querySelector("#lm-undo");
    if (undo) undo.addEventListener("click", undoLast);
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
    request("/api/xrm/lists/contacts/search?q=" + encodeURIComponent(needle))
      .then(function (data) {
        pickerResults = (data && data.contacts) || [];
        renderPicker();
      })
      .catch(function () {
        pickerResults = [];
        renderPicker();
      });
  }

  function memberIds() {
    var ids = {};
    current.members.forEach(function (member) { ids[String(member.id)] = true; });
    return ids;
  }

  function renderPicker() {
    var host = document.getElementById("lm-picker-results");
    if (!host) return;
    var ids = memberIds();
    host.textContent = "";
    if (!pickerResults.length) {
      var empty = document.createElement("p");
      empty.className = "lm-empty";
      empty.textContent = t("lists-members-picker-empty", "Type at least two characters to search contacts.");
      host.appendChild(empty);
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
  }

  function addSelectedContacts() {
    var ids = Object.keys(pickerSelected);
    if (!ids.length || !current.listId) return;
    var listId = current.listId;
    var chain = Promise.resolve();
    ids.forEach(function (contactId) {
      chain = chain.then(function () {
        return request("/api/xrm/lists/" + encodeURIComponent(listId) + "/members", {
          method: "POST",
          body: JSON.stringify({ contact_id: contactId }),
        }).then(function () {
          var contact = pickerResults.filter(function (row) { return String(row.id) === String(contactId); })[0];
          undoStack.push({
            listId: listId,
            op: "add",
            contactId: contactId,
            email: contact && contact.email,
            name: contact && contact.name,
          });
        });
      });
    });
    pickerSelected = {};
    chain.then(function () { return load(listId); });
  }

  function load(listId) {
    if (!listId) return Promise.resolve();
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
      })
      .catch(function (error) {
        current.members = [];
        current.unique = 0;
        current.error = t("lists-members-load-failed", "Could not load this audience: {reason}", {
          reason: error && error.message ? error.message : String(error),
        });
      })
      .then(render);
  }

  function change(op, contactId) {
    var listId = current.listId;
    if (!listId || !contactId) return;
    var member = current.members.filter(function (m) { return String(m.id) === String(contactId); })[0] || {};
    var cleanup = function () {
      return request("/api/xrm/lists/" + encodeURIComponent(listId) + "/members/" + encodeURIComponent(contactId), {
        method: "DELETE",
      });
    };
    var addBack = function () {
      return request("/api/xrm/lists/" + encodeURIComponent(listId) + "/members", {
        method: "POST",
        body: JSON.stringify({ contact_id: contactId }),
      });
    };
    var action = op === "remove" ? cleanup : addBack;
    action().then(function () {
      undoStack.push({ listId: listId, op: op, contactId: contactId, email: member.email, name: member.name });
      return load(listId);
    }).catch(function (error) {
      current.error = t("lists-members-change-failed", "Could not update membership: {reason}", {
        reason: error && error.message ? error.message : String(error),
      });
      render();
    });
  }

  function undoLast() {
    var entry = undoStack.pop();
    if (!entry) return;
    var inverse = entry.op === "remove" ? "add" : "remove";
    var url = "/api/xrm/lists/" + encodeURIComponent(entry.listId) + "/members";
    var action = inverse === "remove"
      ? request(url + "/" + encodeURIComponent(entry.contactId), { method: "DELETE" })
      : request(url, { method: "POST", body: JSON.stringify({ contact_id: entry.contactId }) });
    action.then(function () { return load(current.listId); }).catch(function (error) {
      current.error = t("lists-members-undo-failed", "Could not undo that change: {reason}", {
        reason: error && error.message ? error.message : String(error),
      });
      undoStack.push(entry);
      render();
    });
  }

  function askInChat() {
    if (!window.GBEntityChat || typeof window.GBEntityChat.mount !== "function") return;
    var list = current.list || {};
    var selected = 0;
    document.querySelectorAll("#members-content [data-select]").forEach(function (box) {
      if (box.checked) selected += 1;
    });
    var context = [
      t("lists-members-fact-members", "Members: {count}", { count: current.unique }),
      t("lists-members-fact-selected", "Selected: {count}", { count: selected }),
      t("lists-members-fact-rule", "Rule: {rule}", {
        rule: (list.list_type || "static") + (list.query_text ? " · " + list.query_text : ""),
      }),
    ].join("; ");
    // Re-check the list before resolving the reference; no member details leave
    // the app, only counts and the rule summary.
    request("/api/xrm/lists/" + encodeURIComponent(current.listId))
      .then(function () {
        window.GBEntityChat.mount({
          title: t("lists-members-title", "Members"),
          entity: { type: "list", id: current.listId, name: list.name || t("lists-unnamed", "List") },
          context: context,
          question: t("lists-members-question", "Explain why this audience changed."),
        });
      })
      .catch(function () {
        current.error = t("lists-members-access", "You no longer have access to this audience.");
        render();
      });
  }

  function openModal(listId) {
    var els = modalEls();
    if (!els.modal) return;
    if (els.title) els.title.textContent = t("lists-members-title", "Members");
    els.modal.style.display = "flex";
    syncLegacyRow();
    current.list = null;
    if (els.content) {
      els.content.innerHTML = '<p class="lm-empty" role="status">' +
        esc(t("lists-members-loading", "Loading members…")) + "</p>";
    }
    load(listId);
  }

  /* ---------- Import with preview, duplicates and retry ---------- */

  function parseCsv(text) {
    var lines = String(text || "").split(/\r?\n/).filter(function (line) { return line.trim(); });
    var rows = [];
    lines.forEach(function (line, index) {
      var cols = line.split(",").map(function (cell) { return cell.replace(/^"|"$/g, "").trim(); });
      if (index === 0 && /name/i.test(cols[0] || "") && /email/i.test(cols[1] || "")) return;
      rows.push({ name: cols[0] || "", email: (cols[1] || "").toLowerCase(), line: index + 1 });
    });
    return rows;
  }

  function previewImport(rows, listId, known) {
    var seen = {};
    var valid = [];
    var duplicates = [];
    var invalid = [];
    rows.forEach(function (row) {
      if (!row.email || row.email.indexOf("@") < 1) { invalid.push(row); return; }
      if (seen[row.email]) { duplicates.push(Object.assign({ reason: "file" }, row)); return; }
      if (known[row.email]) { duplicates.push(Object.assign({ reason: "list" }, row)); return; }
      seen[row.email] = true;
      valid.push(row);
    });
    importState = { listId: listId, valid: valid, duplicates: duplicates, invalid: invalid, failed: [] };
    var host = document.getElementById("import-preview");
    if (!host) return;
    var html = '<h3>' + esc(t("lists-import-preview-title", "Preview")) + "</h3>";
    html += '<p class="lm-count" role="status" aria-live="polite">' +
      esc(t("lists-import-preview-count", "{valid} ready · {duplicates} duplicates · {invalid} invalid", {
        valid: valid.length, duplicates: duplicates.length, invalid: invalid.length,
      })) + "</p>";
    if (valid.length) {
      html += '<ul class="lm-import-list">';
      valid.slice(0, 8).forEach(function (row) {
        html += '<li>' + esc(row.name || row.email) + " · " + esc(row.email) + "</li>";
      });
      if (valid.length > 8) html += '<li>' + esc(t("lists-import-more", "+{count} more", { count: valid.length - 8 })) + "</li>";
      html += "</ul>";
    }
    if (invalid.length) {
      html += '<details><summary>' + esc(t("lists-import-invalid", "Invalid rows ({count})", { count: invalid.length })) +
        '</summary><ul class="lm-import-list">';
      invalid.slice(0, 20).forEach(function (row) {
        html += '<li>' + esc(t("lists-import-line", "Line {line}: no valid e-mail", { line: row.line })) + "</li>";
      });
      html += "</ul></details>";
    }
    if (duplicates.length) {
      html += '<details><summary>' + esc(t("lists-import-duplicates", "Duplicates ({count})", { count: duplicates.length })) +
        '</summary><ul class="lm-import-list">';
      duplicates.slice(0, 20).forEach(function (row) {
        html += '<li>' + esc(row.email) + " · " + esc(row.reason === "file"
          ? t("lists-import-dup-file", "repeated in the file")
          : t("lists-import-dup-list", "already in this list")) + "</li>";
      });
      html += "</ul></details>";
    }
    html += '<button type="button" class="lm-btn lm-btn-primary" id="lm-import-run">' +
      esc(t("lists-import-run", "Import {count} rows", { count: valid.length })) + "</button>";
    host.innerHTML = html;
    var run = document.getElementById("lm-import-run");
    if (run) run.addEventListener("click", runImport);
  }

  function postRow(listId, row) {
    return request("/api/xrm/lists/" + encodeURIComponent(listId) + "/members", {
      method: "POST",
      body: JSON.stringify({ name: row.name, email: row.email }),
    });
  }

  function runImport() {
    if (!importState || !importState.valid.length) return;
    var state = importState;
    var failures = [];
    var chain = Promise.resolve();
    state.valid.forEach(function (row) {
      chain = chain.then(function () {
        return postRow(state.listId, row).catch(function (error) {
          failures.push({ row: row, reason: error && error.message ? error.message : String(error) });
        });
      });
    });
    chain.then(function () {
      state.failed = failures;
      return request("/api/xrm/lists/" + encodeURIComponent(state.listId) + "/members").then(function (data) {
        var unique = (data && data.unique_count != null) ? data.unique_count : (data.members || []).length;
        var host = document.getElementById("import-preview");
        if (!host) return;
        var html = '<h3>' + esc(t("lists-import-result-title", "Import result")) + "</h3>";
        html += '<p class="lm-count" role="status" aria-live="polite">' +
          esc(t("lists-import-result", "{imported} imported · {failed} failed · {unique} unique members", {
            imported: state.valid.length - failures.length,
            failed: failures.length,
            unique: unique,
          })) + "</p>";
        if (failures.length) {
          html += '<ul class="lm-import-list">';
          failures.forEach(function (failure) {
            html += "<li>" + esc(failure.row.email) + " · " + esc(failure.reason) + "</li>";
          });
          html += "</ul>";
          html += '<button type="button" class="lm-btn" id="lm-import-retry">' +
            esc(t("lists-import-retry", "Retry failed rows")) + "</button>";
        }
        html += '<button type="button" class="lm-btn lm-btn-primary" id="lm-import-done">' +
          esc(t("action-close", "Close")) + "</button>";
        host.innerHTML = html;
        var retry = document.getElementById("lm-import-retry");
        if (retry) retry.addEventListener("click", retryFailed);
        var done = document.getElementById("lm-import-done");
        if (done) done.addEventListener("click", function () {
          if (window.hideImportModal) window.hideImportModal();
          load(state.listId);
        });
        load(state.listId);
      });
    });
  }

  function retryFailed() {
    if (!importState || !importState.failed.length) return;
    var retry = importState.failed.map(function (failure) { return failure.row; });
    importState.valid = retry;
    importState.failed = [];
    runImport();
  }

  function processImport() {
    var fileInput = document.getElementById("import-csv-file");
    var listSelect = document.getElementById("import-target-list");
    var file = fileInput && fileInput.files && fileInput.files[0];
    var listId = listSelect && listSelect.value;
    if (!file || !listId) return;
    var reader = new FileReader();
    reader.onload = function (event) {
      request("/api/xrm/lists/" + encodeURIComponent(listId) + "/members")
        .then(function (data) {
          var known = {};
          ((data && data.members) || []).forEach(function (member) {
            known[String(member.email || "").toLowerCase()] = true;
          });
          previewImport(parseCsv(event.target.result), listId, known);
        })
        .catch(function () {
          var host = document.getElementById("import-preview");
          if (host) host.textContent = t("lists-import-read-failed", "Could not read that file.");
        });
    };
    reader.readAsText(file);
  }

  window.GBListMembership = {
    open: openModal,
    load: load,
    change: change,
    undo: undoLast,
    state: current,
  };

  /* Take over the members modal and the import preview from lists.js. */
  window.showMembersModal = openModal;
  window.loadMembers = function (listId) { return load(listId || current.listId); };
  window.addMemberToList = function () {
    var input = document.getElementById("add-member-search");
    var email = input ? input.value.trim() : "";
    if (!email || !current.listId) return;
    request("/api/xrm/lists/" + encodeURIComponent(current.listId) + "/members", {
      method: "POST",
      body: JSON.stringify({ email: email }),
    }).then(function () {
      if (input) input.value = "";
      return load(current.listId);
    }).catch(function (error) {
      current.error = t("lists-members-add-failed", "Could not add that contact: {reason}", {
        reason: error && error.message ? error.message : String(error),
      });
      render();
    });
  };
  window.processImport = processImport;
})(window, document);
