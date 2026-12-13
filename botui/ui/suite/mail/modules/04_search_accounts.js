
  function handleCheckboxChange(e) {
    if (e.target.classList.contains("mail-item-checkbox")) {
      if (e.target.checked) {
        selectedEmails.add(e.target.dataset.id);
      } else {
        selectedEmails.delete(e.target.dataset.id);
      }
      updateBulkActions();
    }
  }

  function openAddAccount() {
    var modal = document.getElementById("add-account-modal");
    if (modal && modal.showModal) {
      modal.showModal();
    }
  }

  function closeAddAccount() {
    var modal = document.getElementById("add-account-modal");
    if (modal && modal.close) {
      modal.close();
    }
  }

  function saveAccount(evt) {
    var form = document.getElementById("account-form");
    if (!form) return;
    if (evt) evt.preventDefault();
    if (typeof form.requestSubmit === "function") {
      form.requestSubmit();
    } else {
      form.dispatchEvent(new Event("submit", { cancelable: true, bubbles: true }));
    }
  }

  function toggleSearchFilters() {
    var filters = document.getElementById("search-filters");
    if (filters) {
      var isVisible = filters.style.display !== "none";
      filters.style.display = isVisible ? "none" : "block";
      var toggle = document.querySelector('[aria-controls="search-filters"]');
      if (toggle) toggle.setAttribute("aria-expanded", String(!isVisible));
    }
  }

  function mailT(key, fallback, params) {
    return typeof window.gbT === "function" ? window.gbT(key, fallback, params) : fallback;
  }

  function currentSearchAccount() {
    var select = document.getElementById("mail-account-select");
    return select && select.value ? select.value : "";
  }

  function currentSearchFolder() {
    if (typeof currentFolder === "string" && currentFolder) return currentFolder;
    var active = document.querySelector("#mail-folders .nav-item.active");
    return active ? active.getAttribute("data-folder") || "inbox" : "inbox";
  }

  function searchParams(query) {
    var params = new URLSearchParams();
    if (query && query.trim()) params.set("q", query.trim());
    var from = document.getElementById("filter-from");
    if (from && from.value.trim()) {
      var existing = params.get("q") || "";
      params.set("q", (existing ? existing + " " : "") + from.value.trim());
    }
    var unread = document.getElementById("filter-unread");
    if (unread && unread.checked) params.set("unread_only", "1");
    var attachment = document.getElementById("filter-has-attachment");
    if (attachment && attachment.checked) params.set("has_attachment", "1");
    var date = document.getElementById("filter-date");
    if (date && date.value) params.set("date_from", date.value);
    var folder = currentSearchFolder();
    if (folder && folder !== "inbox") params.set("folder", folder);
    var account = currentSearchAccount();
    if (account) params.set("account", account);
    return params;
  }

  function renderSearchChips(query) {
    var host = document.getElementById("mail-search-chips");
    if (!host) return;
    var chips = [];
    if (query && query.trim()) chips.push(query.trim());
    var from = document.getElementById("filter-from");
    if (from && from.value.trim()) chips.push(mailT("mail-filter-from", "From") + ": " + from.value.trim());
    var unread = document.getElementById("filter-unread");
    if (unread && unread.checked) chips.push(mailT("mail-filter-unread", "Unread"));
    var attachment = document.getElementById("filter-has-attachment");
    if (attachment && attachment.checked) chips.push(mailT("mail-filter-attachment", "Has attachment"));
    var date = document.getElementById("filter-date");
    if (date && date.value) chips.push(mailT("mail-filter-date", "Since") + " " + date.value);
    chips.push(currentSearchFolder());
    while (host.firstChild) host.removeChild(host.firstChild);
    if (!chips.length) {
      host.hidden = true;
      return;
    }
    host.hidden = false;
    var text = document.createElement("span");
    text.className = "mail-chip-label";
    text.textContent = chips.join(" \u00b7 ");
    host.appendChild(text);
    var clear = document.createElement("button");
    clear.type = "button";
    clear.className = "mail-chip-clear";
    clear.textContent = mailT("mail-category-clear", "Clear filter");
    clear.addEventListener("click", function () {
      if (typeof window.mailClearSearch === "function") window.mailClearSearch();
    });
    host.appendChild(clear);
  }

  function applySearchFilters() {
    var qInput = document.getElementById("email-search");
    var query = qInput ? qInput.value : "";
    searchAllAccounts(query);
  }

  function loadUnifiedInbox() {
    var mailList = document.getElementById("mail-list");
    if (mailList && typeof htmx !== "undefined") {
      htmx.ajax("GET", "/api/ui/email/unified-list", {
        target: "#mail-list",
        swap: "innerHTML",
      });
    }
  }

  function searchAllAccounts(query) {
    if (typeof htmx === "undefined") return;
    var params = searchParams(query);
    renderSearchChips(query);
    if (!params.get("q") && !params.get("unread_only") && !params.get("has_attachment") &&
        !params.get("date_from") && currentSearchFolder() === "inbox") {
      loadUnifiedInbox();
      return;
    }
    htmx.ajax("GET", "/api/ui/email/search-all?" + params.toString(), {
      target: "#mail-list",
      swap: "innerHTML",
      source: "#email-search",
    });
  }

  var searchDebounceTimer = null;

  function handleSearchInput(e) {
    var query = e.target.value;
    if (searchDebounceTimer) {
      clearTimeout(searchDebounceTimer);
    }
    searchDebounceTimer = setTimeout(function () {
      searchAllAccounts(query);
    }, 300);
  }

  function mailEscapeHtml(value) {
    if (window.GBShared && window.GBShared.html) return window.GBShared.html.escape(value);
    return String(value == null ? "" : value)
      .replace(/&/g, "&amp;")
      .replace(/</g, "&lt;")
      .replace(/>/g, "&gt;")
      .replace(/"/g, "&quot;")
      .replace(/'/g, "&#39;");
  }

  function initFolderHandlers() {
    document
      .querySelectorAll(".nav-item[data-folder]")
      .forEach(function (item) {
        item.addEventListener("click", function () {
          document.querySelectorAll(".nav-item").forEach(function (i) {
            i.classList.remove("active");
          });
          this.classList.add("active");
          currentFolder = this.dataset.folder;
        });
      });

    var searchInput = document.getElementById("email-search");
    if (searchInput) {
      searchInput.removeEventListener("input", handleSearchInput);
      searchInput.addEventListener("input", handleSearchInput);
    }
  }
