"use strict";

/*
 * Mail categories and Move to (#3482).
 *
 * A category is applied to messages without moving them; several categories
 * can narrow the list together. Move to is a searchable dialog with the same
 * destinations as drag and drop, so touch and keyboard get identical results.
 * Cancelling either dialog performs no command at all.
 */
(function (window, document) {
  if (window.GBMailCategories) return;

  var activeFilter = [];

  function folders() {
    return window.GBMailFolders || null;
  }

  function t(key, fallback, params) {
    if (folders()) return folders().t(key, fallback, params);
    return typeof window.gbT === "function" ? window.gbT(key, fallback, params) : fallback;
  }

  function announce(message, kind) {
    if (folders()) folders().announce(message, kind);
  }

  function esc(value) {
    if (folders()) return folders().esc(value);
    return String(value == null ? "" : value);
  }

  function post(url, payload) {
    return folders().post(url, payload);
  }

  function openMoveDialog(presetIds) {
    var modal = folders().dialog("mail-move-dialog", "mail-move-title", "Move to folder");
    var parts = folders().dialogParts(modal);
    parts.body.innerHTML =
      '<label class="mail-dialog-field"><span data-i18n="mail-move-search">Search folders</span>' +
      '<input type="search" class="mail-dialog-input" id="mail-move-search" data-i18n-placeholder="mail-move-search" placeholder="Search folders" autocomplete="off" /></label>' +
      '<div class="mail-move-list" role="listbox" aria-label="' + esc(t("mail-move-title", "Move to folder")) + '"></div>';
    var list = parts.body.querySelector(".mail-move-list");
    var search = parts.body.querySelector("#mail-move-search");
    function render() {
      var query = String(search.value || "").trim().toLowerCase();
      list.innerHTML = "";
      folders().folderNames().forEach(function (name) {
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
          folders().moveIds(ids, name).then(function (ok) {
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
    var modal = folders().dialog("mail-categorize-dialog", "mail-categorize-title", "Apply or remove categories");
    var parts = folders().dialogParts(modal);
    var categories = Array.prototype.slice.call(document.querySelectorAll("#labels-list .label-item"));
    if (!categories.length) {
      parts.body.innerHTML = '<p class="nav-hint" data-i18n="mail-categories-empty">' +
        esc(t("mail-categories-empty", "No categories yet. Create one to group mail without moving it.")) + "</p>";
    } else {
      parts.body.innerHTML = '<div class="mail-category-list">' + categories.map(function (item) {
        var dot = item.querySelector(".label-dot");
        return '<label class="mail-category-option"><input type="checkbox" value="' +
          esc(item.getAttribute("data-label-id")) + '" data-label-name="' +
          esc(item.getAttribute("data-label-name")) + '" /> <span class="label-dot" style="background:' +
          esc(dot ? dot.style.background : "var(--id-accent)") +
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
          return post("/api/email/bulk/remove-label", { ids: ids, label_id: box.value });
        }
        return post("/api/email/bulk/add-label", {
          ids: ids,
          label_name: box.getAttribute("data-label-name"),
        });
      });
      Promise.all(requests).then(function () {
        if (window.GBMailTriage) {
          window.GBMailTriage.reloadList(0);
          var labels = document.getElementById("labels-list");
          if (labels && window.htmx) {
            window.htmx.ajax("GET", "/api/ui/email/labels", { target: "#labels-list", swap: "innerHTML" });
          }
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

  // ---- Category filter -------------------------------------------------------
  function activeCategories() {
    return activeFilter.slice();
  }

  // #3746 — the category chip has its own row. Writing it into
  // #mail-search-chips erased the sender, folder and attachment chips whenever
  // a label was applied or cleared.
  function categoryChipHost() {
    var host = document.getElementById("mail-category-chips");
    if (host) return host;
    var anchor = document.getElementById("mail-search-chips");
    if (!anchor || !anchor.parentNode) return null;
    host = document.createElement("div");
    host.id = "mail-category-chips";
    host.className = "mail-search-chips mail-category-chips";
    host.setAttribute("role", "status");
    host.setAttribute("aria-live", "polite");
    host.setAttribute("aria-atomic", "true");
    host.hidden = true;
    anchor.parentNode.appendChild(host);
    return host;
  }

  function renderFilterChips() {
    var host = categoryChipHost();
    if (!host) return;
    host.textContent = "";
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

  function listUrl() {
    var folder = window.GBMailTriage ? window.GBMailTriage.currentFolder() : "inbox";
    var select = document.getElementById("mail-account-select");
    var params = ["folder=" + encodeURIComponent(folder)];
    if (select && select.value) params.push("account=" + encodeURIComponent(select.value));
    if (activeFilter.length) params.push("label=" + encodeURIComponent(activeFilter.join(",")));
    return "/api/ui/email/list?" + params.join("&");
  }

  function applyCategoryFilter() {
    if (!window.htmx) return;
    window.htmx.ajax("GET", listUrl(), { target: "#mail-list", swap: "innerHTML" });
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
    // #3746 — clearing the visible fields must also clear the stored active
    // query, or a reload would bring the chips back.
    if (window.GBMailSearch) window.GBMailSearch.clear({ reload: false });
    setCategories([]);
    var filters = document.getElementById("search-filters");
    if (filters) filters.hidden = true;
    var toggle = document.querySelector('[aria-controls="search-filters"]');
    if (toggle) toggle.setAttribute("aria-expanded", "false");
    var folder = window.GBMailTriage ? window.GBMailTriage.currentFolder() : "inbox";
    if (window.htmx) {
      window.htmx.ajax("GET", "/api/ui/email/list?folder=" + encodeURIComponent(folder), {
        target: "#mail-list",
        swap: "innerHTML",
      });
    }
  }

  document.addEventListener("click", function (event) {
    var target = event.target;
    if (!target || !target.closest) return;
    var label = target.closest("#labels-list .label-item");
    if (label) {
      event.preventDefault();
      toggleCategory(label.getAttribute("data-label-name"));
    }
  });

  window.mailCreateCategory = function () {
    var open = document.getElementById("labels-modal");
    if (open && open.showModal) open.showModal();
  };
  window.mailMoveSelection = function () { openMoveDialog(null); };
  window.mailMoveTo = function (id) { openMoveDialog(id ? [id] : null); };
  window.mailCategorizeSelection = function () { openCategorizeDialog(null); };
  window.mailCategorize = function (id) { openCategorizeDialog(id ? [id] : null); };
  window.mailClearSearch = clearSearch;
  window.mailFilterByCategory = setCategories;
  window.mailActiveCategories = activeCategories;

  window.GBMailCategories = {
    openMoveDialog: openMoveDialog,
    openCategorizeDialog: openCategorizeDialog,
    setCategories: setCategories,
    activeCategories: activeCategories,
  };
})(window, document);
