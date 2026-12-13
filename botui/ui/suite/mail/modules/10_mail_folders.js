"use strict";

/*
 * Mail folders and categories (#3482).
 *
 * Folders are local to this mailbox cache: Create, Rename and Remove change
 * what this mailbox shows, and the dialog says so instead of implying the
 * provider was changed. Categories are applied to messages without moving
 * them, and several can narrow the list together. Drag and drop, the Move to
 * dialog and the keyboard path run the same command, so a cancelled dialog
 * always leaves the messages where they were.
 */
(function (window, document) {
  if (window.GBMailFolders) return;

  var activeFilter = [];

  function triage() {
    return window.GBMailTriage || null;
  }

  function t(key, fallback, params) {
    if (triage()) return triage().t(key, fallback, params);
    var text = typeof window.gbT === "function" ? window.gbT(key, fallback, params) : fallback;
    if (!params) return text;
    return Object.keys(params).reduce(function (out, name) {
      return out.split("{" + name + "}").join(String(params[name]));
    }, text);
  }

  function announce(message, kind) {
    if (triage()) triage().announce(message, kind);
  }

  function esc(value) {
    var node = document.createElement("div");
    node.textContent = value == null ? "" : String(value);
    return node.innerHTML;
  }

  function post(url, payload) {
    var body = JSON.stringify(payload || {});
    if (triage()) return triage().postJson(url, payload);
    return window.fetch(url, {
      method: "POST",
      credentials: "same-origin",
      headers: { "Content-Type": "application/json" },
      body: body,
    });
  }

  function accountId() {
    var select = document.getElementById("mail-account-select");
    if (select && select.value) return select.value;
    var active = document.querySelector("#accounts-list .account-item.active[data-account-id]");
    return active ? active.getAttribute("data-account-id") : null;
  }

  function dialog(id, titleKey, titleFallback) {
    var existing = document.getElementById(id);
    if (existing) return existing;
    var modal = document.createElement("dialog");
    modal.id = id;
    modal.className = "modal modal-small mail-dialog";
    modal.innerHTML =
      '<form method="dialog" class="modal-content">' +
      '<div class="modal-header"><h2 data-i18n="' + titleKey + '">' + esc(t(titleKey, titleFallback)) + "</h2>" +
      '<button class="icon-btn" type="button" data-mail-close data-i18n-aria-label="action-close" aria-label="' +
      esc(t("action-close", "Close")) + '">&times;</button></div>' +
      '<div class="mail-dialog-body"></div>' +
      '<p class="mail-dialog-status" role="status" aria-live="polite"></p>' +
      '<div class="modal-footer">' +
      '<button class="btn-secondary" type="button" data-mail-close data-i18n="action-cancel">' + esc(t("action-cancel", "Cancel")) + "</button>" +
      "</div></form>";
    Array.prototype.slice.call(modal.querySelectorAll("[data-mail-close]")).forEach(function (button) {
      button.addEventListener("click", function () { modal.close(); });
    });
    modal.addEventListener("click", function (event) {
      if (event.target === modal) modal.close();
    });
    document.body.appendChild(modal);
    return modal;
  }

  function dialogParts(modal) {
    return {
      body: modal.querySelector(".mail-dialog-body"),
      status: modal.querySelector(".mail-dialog-status"),
      footer: modal.querySelector(".modal-footer"),
    };
  }

  function folderNames() {
    return Array.prototype.slice
      .call(document.querySelectorAll("#mail-folders .nav-item[data-folder]"))
      .map(function (item) { return item.getAttribute("data-folder"); })
      .filter(function (name) { return name && name !== "starred"; });
  }

  function selectedRows() {
    var triage = window.GBMailTriage;
    var ids = triage ? triage.selectedIds() : [];
    var accounts = {};
    ids.forEach(function (id) {
      var row = document.querySelector('#mail-list [data-thread-id="' + id + '"], #mail-list [data-message-id="' + id + '"]');
      if (row) accounts[row.getAttribute("data-account-id") || "?"] = true;
    });
    return { ids: ids, accounts: Object.keys(accounts) };
  }

  /** One command for drag, Move to, and the folder menu. */
  function moveIds(ids, folder) {
    if (!ids.length) {
      announce(t("mail-move-none", "Nothing was moved."), "warning");
      return Promise.resolve(false);
    }
    var rows = selectedRows();
    if (rows.accounts.length > 1) {
      announce(t("mail-move-one-account", "Select messages from one mailbox at a time."), "warning");
      return Promise.resolve(false);
    }
    if (window.navigator && window.navigator.onLine === false) {
      announce(t("mail-archive-offline", "You are offline. Nothing was archived."), "error");
      return Promise.resolve(false);
    }
    return post("/api/email/bulk/move", { ids: ids, folder: folder })
      .then(function (response) {
        if (response.status === 401 || response.status === 403) {
          announce(t("mail-archive-denied", "Your session expired. Sign in again to archive mail."), "error");
          return null;
        }
        if (!response.ok) throw new Error("HTTP " + response.status);
        return response.json();
      })
      .then(function (body) {
        if (!body) return false;
        var moved = body.data && body.data.moved ? Number(body.data.moved) : 0;
        if (!body.success || !moved) {
          announce(t("mail-move-none", "Nothing was moved."), "warning");
          return false;
        }
        if (typeof window.selectedEmails !== "undefined") window.selectedEmails.clear();
        if (typeof window.updateBulkActions === "function") window.updateBulkActions();
        announce(t("mail-move-done", "Moved {count} conversations to {folder}.", {
          count: moved,
          folder: folder,
        }), "success");
        if (triage()) {
          triage().refreshRail();
          triage().reloadList(0);
        }
        return true;
      })
      .catch(function (error) {
        announce(t("mail-archive-error", "The archive could not be completed. Your messages are unchanged."), "error");
        if (window.console) console.warn("[mail] move failed", error);
        return false;
      });
  }

  // ---- Move to dialog -------------------------------------------------------
  function openMoveDialog(presetIds) {
    var modal = dialog("mail-move-dialog", "mail-move-title", "Move to folder");
    var parts = dialogParts(modal);
    parts.body.innerHTML =
      '<label class="mail-dialog-field"><span data-i18n="mail-move-search">Search folders</span>' +
      '<input type="search" class="mail-dialog-input" id="mail-move-search" data-i18n-placeholder="mail-move-search" placeholder="Search folders" autocomplete="off" /></label>' +
      '<div class="mail-move-list" role="listbox" aria-label="' + esc(t("mail-move-title", "Move to folder")) + '"></div>';
    var list = parts.body.querySelector(".mail-move-list");
    var search = parts.body.querySelector("#mail-move-search");
    function render() {
      var query = String(search.value || "").trim().toLowerCase();
      list.innerHTML = "";
      folderNames().forEach(function (name) {
        if (query && name.toLowerCase().indexOf(query) < 0) return;
        var option = document.createElement("button");
        option.type = "button";
        option.className = "mail-move-option";
        option.setAttribute("role", "option");
        option.textContent = name;
        option.addEventListener("click", function () {
          var ids = presetIds && presetIds.length
            ? presetIds
            : (window.GBMailTriage ? window.GBMailTriage.selectedIds() : []);
          moveIds(ids, name).then(function (ok) {
            if (ok) modal.close();
          });
        });
        list.appendChild(option);
      });
      if (!list.childNodes.length) {
        var empty = document.createElement("p");
        empty.className = "nav-hint";
        empty.textContent = t("mail-move-no-match", "No folder matches that search.");
        list.appendChild(empty);
      }
    }
    search.addEventListener("input", render);
    render();
    modal.showModal();
    search.focus();
    parts.status.textContent = t("mail-folder-local-only", "Folders are local to this mailbox; the provider is not changed.");
  }

  function openCategorizeDialog(presetIds) {
    var modal = dialog("mail-categorize-dialog", "mail-categorize-title", "Apply or remove categories");
    var parts = dialogParts(modal);
    var categories = Array.prototype.slice.call(document.querySelectorAll("#labels-list .label-item"));
    if (!categories.length) {
      parts.body.innerHTML = '<p class="nav-hint" data-i18n="mail-categories-empty">' +
        esc(t("mail-categories-empty", "No categories yet. Create one to group mail without moving it.")) + "</p>";
    } else {
      parts.body.innerHTML = '<div class="mail-category-list">' + categories.map(function (item) {
        return '<label class="mail-category-option"><input type="checkbox" value="' +
          esc(item.getAttribute("data-label-id")) + '" data-label-name="' +
          esc(item.getAttribute("data-label-name")) + '" /> <span class="label-dot" style="background:' +
          esc(item.querySelector(".label-dot") ? item.querySelector(".label-dot").style.background : "var(--id-accent)") +
          '"></span> <span>' + esc(item.getAttribute("data-label-name")) + "</span></label>";
      }).join("") + "</div>";
    }
    var actions = document.createElement("div");
    actions.className = "mail-dialog-actions";
    actions.innerHTML =
      '<button type="button" class="btn-primary" data-mail-apply data-i18n="mail-categorize-apply">' +
      esc(t("mail-categorize-apply", "Apply")) + "</button>" +
      '<button type="button" class="btn-secondary" data-mail-remove data-i18n="mail-categorize-remove">' +
      esc(t("mail-categorize-remove", "Remove")) + "</button>";
    parts.body.appendChild(actions);
    parts.status.textContent = t("mail-folder-local-only", "Folders are local to this mailbox; the provider is not changed.");

    function checked() {
      return Array.prototype.slice.call(parts.body.querySelectorAll('input[type="checkbox"]:checked'));
    }
    function run(remove) {
      var boxes = checked();
      var ids = presetIds && presetIds.length
        ? presetIds
        : (window.GBMailTriage ? window.GBMailTriage.selectedIds() : []);
      if (!boxes.length || !ids.length) {
        parts.status.textContent = t("mail-categorize-none", "Nothing changed.");
        return;
      }
      var requests = boxes.map(function (box) {
        if (remove) {
          return post("/api/email/bulk/remove-label", {
            ids: ids,
            label_id: box.value,
          });
        }
        return post("/api/email/bulk/add-label", {
          ids: ids,
          label_name: box.getAttribute("data-label-name"),
        });
      });
      Promise.all(requests).then(function () {
        if (triage()) {
          triage().reloadList(0);
          var labels = document.getElementById("labels-list");
          if (labels && window.htmx) window.htmx.ajax("GET", "/api/ui/email/labels", { target: "#labels-list", swap: "innerHTML" });
        }
        announce(t("mail-categorize-done", "Categories updated."), "success");
        modal.close();
      }).catch(function (error) {
        parts.status.textContent = t("mail-categorize-none", "Nothing changed.");
        if (window.console) console.warn("[mail] category update failed", error);
      });
    }
    actions.querySelector("[data-mail-apply]").addEventListener("click", function () { run(false); });
    actions.querySelector("[data-mail-remove]").addEventListener("click", function () { run(true); });
    modal.showModal();
  }

  // ---- Folder menu: Create / Rename / Pin / Remove ---------------------------
  function folderDialog(action, folder) {
    var titles = {
      create: ["mail-folder-new", "New folder"],
      rename: ["mail-folder-rename", "Rename folder"],
      remove: ["mail-folder-remove", "Remove folder"],
    };
    var keys = titles[action];
    var id = "mail-folder-dialog";
    var existing = document.getElementById(id);
    if (existing) existing.remove();
    var modal = dialog(id, keys[0], keys[1]);
    var parts = dialogParts(modal);
    if (action === "remove") {
      parts.body.innerHTML = '<p data-i18n="mail-folder-remove-confirm">' +
        esc(t("mail-folder-remove-confirm", "Remove “{name}”? Messages move to Trash.", { name: folder })) + "</p>";
      var confirm = document.createElement("button");
      confirm.type = "button";
      confirm.className = "btn-danger";
      confirm.textContent = t("mail-folder-remove", "Remove folder");
      confirm.addEventListener("click", function () {
        post("/api/email/folders/delete", { account_id: accountId(), name: folder })
          .then(function (response) { return response.json(); })
          .then(function (body) {
            if (!body || !body.success) throw new Error((body && body.message) || "");
            modal.close();
            announce(t("mail-folder-removed", "Folder removed; its messages moved to Trash."), "success");
            if (triage()) { triage().refreshRail(); triage().reloadList(0); }
          })
          .catch(function (error) {
            parts.status.textContent = String(error.message || t("mail-archive-error", "The archive could not be completed. Your messages are unchanged."));
          });
      });
      parts.footer.insertBefore(confirm, parts.footer.firstChild);
      modal.showModal();
      return;
    }
    parts.body.innerHTML =
      '<label class="mail-dialog-field"><span data-i18n="mail-folder-name">Folder name</span>' +
      '<input type="text" class="mail-dialog-input" id="mail-folder-name" value="' +
      esc(action === "rename" ? folder : "") + '" maxlength="100" required /></label>';
    var input = parts.body.querySelector("#mail-folder-name");
    var submit = document.createElement("button");
    submit.type = "button";
    submit.className = "btn-primary";
    submit.textContent = action === "rename"
      ? t("mail-folder-rename", "Rename folder")
      : t("mail-folder-new", "New folder");
    submit.addEventListener("click", function () {
      var name = String(input.value || "").trim();
      if (!name) {
        parts.status.textContent = t("mail-folder-name-required", "Enter a folder name.");
        return;
      }
      var request = action === "rename"
        ? post("/api/email/folders/rename", { account_id: accountId(), from: folder, to: name })
        : post("/api/email/folders", { account_id: accountId(), name: name });
      request.then(function (response) { return response.json(); })
        .then(function (body) {
          if (!body || !body.success) throw new Error((body && body.message) || t("mail-archive-error", "The archive could not be completed. Your messages are unchanged."));
          modal.close();
          announce(action === "rename"
            ? t("mail-folder-renamed", "Folder renamed in this mailbox.")
            : t("mail-folder-created", "Folder created in this mailbox."), "success");
          if (triage()) triage().refreshRail();
        })
        .catch(function (error) {
          parts.status.textContent = String(error.message || "");
        });
    });
    parts.footer.insertBefore(submit, parts.footer.firstChild);
    modal.showModal();
    input.focus();
    if (action === "rename") input.select();
    parts.status.textContent = t("mail-folder-local-only", "Folders are local to this mailbox; the provider is not changed.");
  }

  // ---- Pins (local, per account) --------------------------------------------
  function pinKey() {
    return "gb-mail-pins:" + (accountId() || "primary");
  }

  function pinned() {
    try {
      var raw = window.localStorage.getItem(pinKey());
      var list = raw ? JSON.parse(raw) : [];
      return Array.isArray(list) ? list : [];
    } catch (error) {
      return [];
    }
  }

  function togglePin(name) {
    var list = pinned();
    var index = list.indexOf(name);
    if (index >= 0) list.splice(index, 1);
    else list.push(name);
    try {
      window.localStorage.setItem(pinKey(), JSON.stringify(list));
    } catch (error) {
      announce(t("mail-folder-local-only", "Folders are local to this mailbox; the provider is not changed."), "warning");
    }
    applyPins();
  }

  function applyPins() {
    var list = pinned();
    var rows = Array.prototype.slice.call(
      document.querySelectorAll("#mail-folders .nav-row[data-folder]")
    );
    rows.forEach(function (row) {
      var name = row.getAttribute("data-folder");
      var on = list.indexOf(name) >= 0;
      row.classList.toggle("is-pinned", on);
      row.setAttribute("data-pinned", on ? "1" : "0");
      var button = row.querySelector(".nav-item");
      if (button) {
        button.setAttribute("data-i18n-title", on ? "mail-folder-unpin" : "mail-folder-pin");
        button.title = on ? t("mail-folder-unpin", "Unpin folder") : t("mail-folder-pin", "Pin folder");
      }
    });
    // Pinned folders stay on top, in the order they were pinned.
    var group = rows.length ? rows[0].parentNode : null;
    if (!group) return;
    var ordered = rows.slice().sort(function (left, right) {
      var leftIndex = list.indexOf(left.getAttribute("data-folder"));
      var rightIndex = list.indexOf(right.getAttribute("data-folder"));
      if (leftIndex >= 0 && rightIndex >= 0) return leftIndex - rightIndex;
      if (leftIndex >= 0) return -1;
      if (rightIndex >= 0) return 1;
      return 0;
    });
    ordered.forEach(function (row) { group.appendChild(row); });
  }

  // ---- Drag and drop ---------------------------------------------------------
  function draggedIds() {
    var triage = window.GBMailTriage;
    return triage ? triage.selectedIds() : [];
  }

  function bindDrag() {
    Array.prototype.slice.call(document.querySelectorAll("#mail-list .mail-item")).forEach(function (row) {
      if (row.dataset.mailDragBound) return;
      row.dataset.mailDragBound = "1";
      row.setAttribute("draggable", "true");
      row.addEventListener("dragstart", function (event) {
        var ids = draggedIds();
        if (!ids.length) {
          var id = row.getAttribute("data-thread-id") || row.getAttribute("data-message-id");
          ids = id ? [id] : [];
        }
        if (window.GBMailTriage) window.GBMailTriage.state.dragIds = ids;
        if (event.dataTransfer) {
          event.dataTransfer.effectAllowed = "move";
          event.dataTransfer.setData("text/plain", ids.join(","));
        }
      });
    });
  }

  function bindDropTargets(root) {
    Array.prototype.slice.call(root.querySelectorAll(".nav-item[data-folder], .nav-row[data-folder]")).forEach(function (target) {
      if (target.dataset.mailDropBound) return;
      // A custom folder renders a row wrapper plus its button; only the
      // wrapper owns the drop so one drop cannot run two moves.
      if (target.classList.contains("nav-item") && target.closest(".nav-row")) return;
      target.dataset.mailDropBound = "1";
      var folder = target.getAttribute("data-folder");
      target.addEventListener("dragover", function (event) {
        event.preventDefault();
        target.classList.add("mail-drop-target");
        if (event.dataTransfer) event.dataTransfer.dropEffect = "move";
      });
      target.addEventListener("dragleave", function () {
        target.classList.remove("mail-drop-target");
      });
      target.addEventListener("drop", function (event) {
        event.preventDefault();
        target.classList.remove("mail-drop-target");
        var ids = (window.GBMailTriage && window.GBMailTriage.state.dragIds) || [];
        if (!ids.length && event.dataTransfer) {
          ids = String(event.dataTransfer.getData("text/plain") || "").split(",").filter(Boolean);
        }
        moveIds(ids, folder);
      });
    });
  }

  // Auto-scroll the rail while dragging near its top or bottom edge.
  function bindRailAutoscroll() {
    var rail = document.getElementById("mail-folders");
    if (!rail || rail.dataset.mailScrollBound) return;
    rail.dataset.mailScrollBound = "1";
    rail.addEventListener("dragover", function (event) {
      var rect = rail.getBoundingClientRect();
      if (event.clientY < rect.top + 24) rail.scrollTop -= 12;
      else if (event.clientY > rect.bottom - 24) rail.scrollTop += 12;
    });
  }

  // ---- Categories filter -----------------------------------------------------
  function activeCategories() {
    return activeFilter.slice();
  }

  function renderFilterChips() {
    var host = document.getElementById("mail-search-chips");
    if (!host) return;
    while (host.firstChild) host.removeChild(host.firstChild);
    if (!activeFilter.length) {
      host.hidden = true;
      return;
    }
    host.hidden = false;
    var label = document.createElement("span");
    label.className = "mail-chip-label";
    label.textContent = t("mail-category-active", "Category filter: {names}", {
      names: activeFilter.join(", "),
    });
    host.appendChild(label);
    var clear = document.createElement("button");
    clear.type = "button";
    clear.className = "mail-chip-clear";
    clear.textContent = t("mail-category-clear", "Clear filter");
    clear.addEventListener("click", function () { setCategories([]); });
    host.appendChild(clear);
  }

  function applyCategoryFilter() {
    if (!window.htmx) return;
    var folder = window.GBMailTriage ? window.GBMailTriage.currentFolder() : "inbox";
    var url = "/api/ui/email/list?folder=" + encodeURIComponent(folder);
    if (activeFilter.length) url += "&label=" + encodeURIComponent(activeFilter.join(","));
    window.htmx.ajax("GET", url, { target: "#mail-list", swap: "innerHTML" });
    renderFilterChips();
  }

  function setCategories(names) {
    activeFilter = names.slice();
    Array.prototype.slice.call(document.querySelectorAll("#labels-list .label-item")).forEach(function (item) {
      var on = activeFilter.indexOf(item.getAttribute("data-label-name")) >= 0;
      item.classList.toggle("active", on);
      item.setAttribute("aria-pressed", on ? "true" : "false");
    });
    applyCategoryFilter();
  }

  function toggleCategory(name) {
    var index = activeFilter.indexOf(name);
    if (index >= 0) activeFilter.splice(index, 1);
    else activeFilter.push(name);
    setCategories(activeFilter.slice());
  }

  function clearSearch() {
    var search = document.getElementById("email-search");
    if (search) search.value = "";
    ["filter-unread", "filter-has-attachment", "filter-from", "filter-date"].forEach(function (id) {
      var field = document.getElementById(id);
      if (!field) return;
      if (field.type === "checkbox") field.checked = false;
      else field.value = "";
    });
    setCategories([]);
    var filters = document.getElementById("search-filters");
    if (filters) filters.hidden = true;
    var folder = window.GBMailTriage ? window.GBMailTriage.currentFolder() : "inbox";
    if (window.htmx) {
      window.htmx.ajax("GET", "/api/ui/email/list?folder=" + encodeURIComponent(folder), {
        target: "#mail-list",
        swap: "innerHTML",
      });
    }
  }

  // ---- Wiring ----------------------------------------------------------------
  document.addEventListener("click", function (event) {
    var target = event.target;
    if (!target || !target.closest) return;
    var menu = target.closest("[data-folder-menu]");
    if (menu) {
      event.preventDefault();
      folderMenu(menu.getAttribute("data-folder-menu"));
      return;
    }
    var label = target.closest("#labels-list .label-item");
    if (label) {
      event.preventDefault();
      toggleCategory(label.getAttribute("data-label-name"));
      return;
    }
    var create = target.closest("[data-mail-folder-create]");
    if (create) {
      event.preventDefault();
      folderDialog("create");
    }
  });

  function folderMenu(name) {
    var modal = dialog("mail-folder-menu", "mail-folder-actions", "Folder actions");
    var parts = dialogParts(modal);
    var pinnedNow = pinned().indexOf(name) >= 0;
    parts.body.innerHTML = '<p class="mail-dialog-folder-name">' + esc(name) + "</p>";
    var actions = [
      ["mail-folder-rename", "Rename folder", function () { modal.close(); folderDialog("rename", name); }],
      [pinnedNow ? "mail-folder-unpin" : "mail-folder-pin", pinnedNow ? "Unpin folder" : "Pin folder", function () { togglePin(name); modal.close(); }],
      ["mail-folder-move-here", "Move messages here", function () { modal.close(); moveIds(window.GBMailTriage ? window.GBMailTriage.selectedIds() : [], name); }],
      ["mail-folder-remove", "Remove folder", function () { modal.close(); folderDialog("remove", name); }],
    ];
    actions.forEach(function (entry) {
      var button = document.createElement("button");
      button.type = "button";
      button.className = "mail-menu-item";
      button.textContent = t(entry[0], entry[1]);
      button.addEventListener("click", entry[2]);
      parts.body.appendChild(button);
    });
    parts.status.textContent = t("mail-folder-local-only", "Folders are local to this mailbox; the provider is not changed.");
    modal.showModal();
  }

  document.addEventListener("htmx:afterSwap", function (event) {
    var target = event.detail && event.detail.target;
    if (target && (target.id === "mail-folders" || target.id === "mail-list")) {
      applyPins();
      bindDrag();
      bindDropTargets(document.getElementById("mail-folders") || document);
    }
  });
  document.addEventListener("DOMContentLoaded", function () {
    bindRailAutoscroll();
    bindDropTargets(document.getElementById("mail-folders") || document);
  });

  window.mailCreateFolder = function () { folderDialog("create"); };
  window.mailCreateCategory = function () {
    var open = document.getElementById("labels-modal");
    if (open && open.showModal) open.showModal();
    else if (typeof window.openLabelManager === "function") window.openLabelManager();
  };
  window.mailMoveSelection = function () { openMoveDialog(null); };
  window.mailMoveTo = function (id) { openMoveDialog(id ? [id] : null); };
  window.mailCategorizeSelection = function () { openCategorizeDialog(null); };
  window.mailCategorize = function (id) { openCategorizeDialog(id ? [id] : null); };
  window.mailClearSearch = clearSearch;
  window.mailFilterByCategory = setCategories;
  window.mailActiveCategories = activeCategories;

  window.GBMailFolders = {
    moveIds: moveIds,
    openMoveDialog: openMoveDialog,
    openCategorizeDialog: openCategorizeDialog,
    setCategories: setCategories,
    activeCategories: activeCategories,
    pinned: pinned,
  };
})(window, document);
