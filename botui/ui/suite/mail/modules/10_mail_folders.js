"use strict";

/*
 * Mail folders (#3482).
 *
 * Folders are local to this mailbox cache: Create, Rename and Remove change
 * what this mailbox shows, and the dialog says so instead of implying the
 * provider was changed. A folder appears in the rail before the first message
 * lands in it. Drag and drop, the folder menu and the Move to dialog all call
 * the same move command, so a cancelled dialog leaves mail where it was.
 */
(function (window, document) {
  if (window.GBMailFolders) return;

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
    if (triage()) return triage().postJson(url, payload);
    return window.fetch(url, {
      method: "POST",
      credentials: "same-origin",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify(payload || {}),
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
    var api = window.GBMailTriage;
    var ids = api ? api.selectedIds() : [];
    var accounts = {};
    var rows = Array.prototype.slice.call(
      document.querySelectorAll("#mail-list [data-thread-id], #mail-list [data-message-id]")
    );
    ids.forEach(function (id) {
      var row = rows.find(function (item) {
        return item.getAttribute("data-thread-id") === String(id) ||
          item.getAttribute("data-message-id") === String(id);
      });
      if (row) accounts[row.getAttribute("data-account-id") || "?"] = true;
    });
    return { ids: ids, accounts: Object.keys(accounts) };
  }

  /** One command for drag, Move to and the folder menu. */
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

  // ---- Create / Rename / Remove ---------------------------------------------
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
    var group = rows.length ? rows[0].parentNode : null;
    if (!group) return;
    rows.slice().sort(function (left, right) {
      var leftIndex = list.indexOf(left.getAttribute("data-folder"));
      var rightIndex = list.indexOf(right.getAttribute("data-folder"));
      if (leftIndex >= 0 && rightIndex >= 0) return leftIndex - rightIndex;
      if (leftIndex >= 0) return -1;
      if (rightIndex >= 0) return 1;
      return 0;
    }).forEach(function (row) { group.appendChild(row); });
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

  // ---- Drag and drop ---------------------------------------------------------
  function draggedIds() {
    return triage() ? triage().selectedIds() : [];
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

  // ---- Folder menu -----------------------------------------------------------
  function folderMenu(name) {
    var modal = dialog("mail-folder-menu", "mail-folder-actions", "Folder actions");
    var parts = dialogParts(modal);
    var pinnedNow = pinned().indexOf(name) >= 0;
    parts.body.innerHTML = '<p class="mail-dialog-folder-name">' + esc(name) + "</p>";
    var actions = [
      ["mail-folder-rename", "Rename folder", function () { modal.close(); folderDialog("rename", name); }],
      [pinnedNow ? "mail-folder-unpin" : "mail-folder-pin", pinnedNow ? "Unpin folder" : "Pin folder", function () { togglePin(name); modal.close(); }],
      ["mail-folder-move-here", "Move messages here", function () { modal.close(); moveIds(triage() ? triage().selectedIds() : [], name); }],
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

  document.addEventListener("click", function (event) {
    var target = event.target;
    if (!target || !target.closest) return;
    var menu = target.closest("[data-folder-menu]");
    if (menu) {
      event.preventDefault();
      folderMenu(menu.getAttribute("data-folder-menu"));
      return;
    }
    if (target.closest("[data-mail-folder-create]")) {
      event.preventDefault();
      folderDialog("create");
    }
  });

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

  window.GBMailFolders = {
    moveIds: moveIds,
    folderDialog: folderDialog,
    folderMenu: folderMenu,
    dialog: dialog,
    dialogParts: dialogParts,
    folderNames: folderNames,
    post: post,
    t: t,
    esc: esc,
    announce: announce,
    pinned: pinned,
  };
})(window, document);
