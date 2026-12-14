"use strict";

/*
 * Mail search, account switching and the shared checkboxes (#3466/#3746).
 * #3746 — one typed model serializes each active criterion to its own server
 * parameter and restores the chips on reload. A page never claims to be the
 * total; the server returns a cursor and "Load more" appends the next page.
 */
var MAIL_SEARCH_LIMIT = 50;
var MAIL_SEARCH_STORE = "gb-mail-search-state";
var mailSearchState = emptySearchState();
var searchDebounceTimer = null;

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

function emptySearchState() {
  return {
    text: "",
    from: "",
    folder: "inbox",
    unread: false,
    attachment: false,
    dateFrom: "",
    dateTo: "",
    account: "",
  };
}

function normalizeSearchState(input) {
  var value = input || {};
  return {
    text: String(value.text == null ? "" : value.text).trim(),
    from: String(value.from == null ? "" : value.from).trim(),
    folder: String(value.folder == null ? "" : value.folder) || "inbox",
    unread: !!value.unread,
    attachment: !!value.attachment,
    dateFrom: String(value.dateFrom == null ? "" : value.dateFrom),
    dateTo: String(value.dateTo == null ? "" : value.dateTo),
    account: String(value.account == null ? "" : value.account),
  };
}

function searchStorage() {
  try {
    return window.sessionStorage || null;
  } catch (error) {
    return null;
  }
}

function readStoredSearch() {
  var storage = searchStorage();
  if (!storage) return null;
  try {
    var raw = storage.getItem(MAIL_SEARCH_STORE);
    return raw ? normalizeSearchState(JSON.parse(raw)) : null;
  } catch (error) {
    return null;
  }
}

function persistSearch(state) {
  var storage = searchStorage();
  if (!storage) return;
  try {
    storage.setItem(MAIL_SEARCH_STORE, JSON.stringify(normalizeSearchState(state)));
  } catch (error) {
    /* Storage may be full or disabled; the in-memory model still works. */
  }
}

function forgetStoredSearch() {
  var storage = searchStorage();
  if (!storage) return;
  try {
    storage.removeItem(MAIL_SEARCH_STORE);
  } catch (error) {
    /* Nothing else owns the key. */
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

/* One owner for the panel: `hidden` is the state and aria-expanded mirrors it.
 * The old code toggled inline display and then read `style.display`, so the
 * first click stayed hidden and the second looked visible while hidden. */
function toggleSearchFilters() {
  var filters = document.getElementById("search-filters");
  if (!filters) return;
  var shouldShow = !!filters.hidden;
  filters.hidden = !shouldShow;
  filters.style.display = "";
  var toggle = document.querySelector('[aria-controls="search-filters"]');
  if (toggle) toggle.setAttribute("aria-expanded", String(shouldShow));
}

function mailT(key, fallback, params) {
  return typeof window.gbT === "function" ? window.gbT(key, fallback, params) : fallback;
}

function currentSearchAccount() {
  var select = document.getElementById("mail-account-select");
  if (select && select.value) return select.value;
  return mailSearchState.account || "";
}

function currentSearchFolder() {
  if (typeof currentFolder === "string" && currentFolder) return currentFolder;
  var active = document.querySelector("#mail-folders .nav-item.active");
  if (active) return active.getAttribute("data-folder") || "inbox";
  return mailSearchState.folder || "inbox";
}

function readSearchState(query) {
  var qInput = document.getElementById("email-search");
  var from = document.getElementById("filter-from");
  var unread = document.getElementById("filter-unread");
  var attachment = document.getElementById("filter-has-attachment");
  var date = document.getElementById("filter-date");
  return normalizeSearchState({
    text: query == null ? (qInput ? qInput.value : "") : query,
    from: from ? from.value : "",
    folder: currentSearchFolder(),
    unread: !!(unread && unread.checked),
    attachment: !!(attachment && attachment.checked),
    dateFrom: date ? date.value : "",
    account: currentSearchAccount(),
  });
}

function applySearchStateToControls(state) {
  var normalized = normalizeSearchState(state);
  var qInput = document.getElementById("email-search");
  if (qInput) qInput.value = normalized.text;
  var from = document.getElementById("filter-from");
  if (from) from.value = normalized.from;
  var unread = document.getElementById("filter-unread");
  if (unread) unread.checked = normalized.unread;
  var attachment = document.getElementById("filter-has-attachment");
  if (attachment) attachment.checked = normalized.attachment;
  var date = document.getElementById("filter-date");
  if (date) date.value = normalized.dateFrom;
  var folder = document.querySelector('#mail-folders .nav-item[data-folder="' + normalized.folder + '"]');
  if (folder) {
    document.querySelectorAll("#mail-folders .nav-item").forEach(function (item) {
      item.classList.remove("active");
    });
    folder.classList.add("active");
  }
  var select = document.getElementById("mail-account-select");
  if (select && normalized.account) {
    var options = select.options || [];
    for (var i = 0; i < options.length; i += 1) {
      if (options[i].value === normalized.account) {
        select.value = normalized.account;
        break;
      }
    }
  }
}

function hasSearchCriteria(state) {
  var value = normalizeSearchState(state);
  return !!(value.text || value.from || value.unread || value.attachment || value.dateFrom ||
    value.dateTo || (value.folder && value.folder !== "inbox" && value.folder !== "unified" &&
      value.folder !== "all"));
}

/* Every chip maps to one real query field. Booleans use the agreed
 * true/false spelling; the server still accepts legacy 1/0. */
function searchParams(queryOrState) {
  var state = typeof queryOrState === "string"
    ? readSearchState(queryOrState)
    : normalizeSearchState(queryOrState || mailSearchState);
  var params = new URLSearchParams();
  if (state.text) params.set("q", state.text);
  if (state.from) params.set("from", state.from);
  if (state.folder) params.set("folder", state.folder);
  if (state.account) params.set("account", state.account);
  if (state.unread) params.set("unread_only", "true");
  if (state.attachment) params.set("has_attachment", "true");
  if (state.dateFrom) params.set("date_from", state.dateFrom);
  if (state.dateTo) params.set("date_to", state.dateTo);
  params.set("limit", String(MAIL_SEARCH_LIMIT));
  return params;
}

function appendSearchChip(host, label, onRemove) {
  var chip = document.createElement("button");
  chip.type = "button";
  chip.className = "mail-chip";
  chip.textContent = label + " \u00d7";
  chip.setAttribute("aria-label", mailT("action-remove", "Remove") + ": " + label);
  chip.addEventListener("click", onRemove);
  host.appendChild(chip);
}

function renderSearchChips(queryOrState) {
  var host = document.getElementById("mail-search-chips");
  if (!host) return;
  var state = typeof queryOrState === "string"
    ? normalizeSearchState({ text: queryOrState, folder: currentSearchFolder(), account: currentSearchAccount() })
    : normalizeSearchState(queryOrState || mailSearchState);
  while (host.firstChild) host.removeChild(host.firstChild);
  if (!hasSearchCriteria(state)) {
    host.hidden = true;
    return;
  }
  host.hidden = false;
  function remove(field) {
    var next = normalizeSearchState(state);
    next[field] = field === "unread" || field === "attachment" ? false : "";
    if (field === "folder") next.folder = "inbox";
    commitSearchState(next);
  }
  if (state.text) appendSearchChip(host, state.text, function () { remove("text"); });
  if (state.from) {
    appendSearchChip(host, mailT("mail-filter-from", "From") + ": " + state.from,
      function () { remove("from"); });
  }
  if (state.folder) {
    appendSearchChip(host, mailT("mail-chat-folder", "Folder") + ": " + state.folder,
      function () { remove("folder"); });
  }
  if (state.unread) {
    appendSearchChip(host, mailT("mail-filter-unread", "Unread"),
      function () { remove("unread"); });
  }
  if (state.attachment) {
    appendSearchChip(host, mailT("mail-filter-attachment", "Has attachment"),
      function () { remove("attachment"); });
  }
  if (state.dateFrom) {
    appendSearchChip(host, mailT("mail-filter-date", "Since") + " " + state.dateFrom,
      function () { remove("dateFrom"); });
  }
  if (state.dateTo) {
    appendSearchChip(host, mailT("mail-filter-date", "Since") + " \u2264 " + state.dateTo,
      function () { remove("dateTo"); });
  }
  var clear = document.createElement("button");
  clear.type = "button";
  clear.className = "mail-chip-clear";
  clear.textContent = mailT("mail-category-clear", "Clear filter");
  clear.addEventListener("click", function () {
    if (typeof window.mailClearSearch === "function") window.mailClearSearch();
    else clearSearchState();
  });
  host.appendChild(clear);
}

function applySearchFilters() {
  var qInput = document.getElementById("email-search");
  searchAllAccounts(qInput ? qInput.value : "");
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

function performSearch(state, cursor, append) {
  if (typeof htmx === "undefined") return false;
  var params = searchParams(state);
  if (cursor) params.set("cursor", cursor);
  htmx.ajax("GET", "/api/ui/email/search-all?" + params.toString(), {
    target: append ? "#mail-list .search-results" : "#mail-list",
    swap: append ? "beforeend" : "innerHTML",
    source: "#email-search",
  });
  return true;
}

function commitSearchState(state) {
  mailSearchState = normalizeSearchState(state);
  applySearchStateToControls(mailSearchState);
  persistSearch(mailSearchState);
  renderSearchChips(mailSearchState);
  if (!hasSearchCriteria(mailSearchState)) {
    forgetStoredSearch();
    loadUnifiedInbox();
    return;
  }
  performSearch(mailSearchState, "", false);
}

function searchAllAccounts(query) {
  var state = readSearchState(query);
  if (!state.account) state.account = mailSearchState.account || "";
  mailSearchState = state;
  if (!hasSearchCriteria(state)) {
    forgetStoredSearch();
    renderSearchChips(state);
    loadUnifiedInbox();
    return;
  }
  persistSearch(state);
  renderSearchChips(state);
  performSearch(state, "", false);
}

/* #3746 — continuation keeps the same typed state and only changes the cursor.
 * The sentinel is removed before the append so a second click cannot replay
 * page 2 and duplicate rows. */
function loadMoreSearch(cursor, sentinel) {
  if (!cursor || typeof htmx === "undefined") return false;
  var state = hasSearchCriteria(mailSearchState) ? normalizeSearchState(mailSearchState) : readSearchState();
  if (!hasSearchCriteria(state)) return false;
  mailSearchState = state;
  if (sentinel && sentinel.parentNode) sentinel.parentNode.removeChild(sentinel);
  return performSearch(state, cursor, true);
}

function restoreSearchState() {
  var stored = readStoredSearch();
  if (!stored || !hasSearchCriteria(stored)) {
    forgetStoredSearch();
    return false;
  }
  mailSearchState = stored;
  applySearchStateToControls(stored);
  renderSearchChips(stored);
  performSearch(stored, "", false);
  return true;
}

function clearSearchState(options) {
  var folder = currentSearchFolder();
  var account = currentSearchAccount();
  mailSearchState = normalizeSearchState({ folder: folder, account: account });
  applySearchStateToControls(mailSearchState);
  forgetStoredSearch();
  renderSearchChips(mailSearchState);
  if (options && options.reload === false) return;
  if (typeof htmx === "undefined") return;
  htmx.ajax("GET", "/api/ui/email/list?folder=" + encodeURIComponent(folder), {
    target: "#mail-list",
    swap: "innerHTML",
  });
}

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
        mailSearchState = normalizeSearchState({ folder: currentFolder, account: currentSearchAccount() });
        applySearchStateToControls(mailSearchState);
        forgetStoredSearch();
        renderSearchChips(mailSearchState);
      });
    });

  var searchInput = document.getElementById("email-search");
  if (searchInput) {
    searchInput.removeEventListener("input", handleSearchInput);
    searchInput.addEventListener("input", handleSearchInput);
  }

  if (!window.__gbMailSearchBound) {
    window.__gbMailSearchBound = true;
    document.addEventListener("click", function (event) {
      var target = event.target;
      if (!target || !target.closest) return;
      var button = target.closest("[data-search-more]");
      if (!button) return;
      event.preventDefault();
      loadMoreSearch(button.getAttribute("data-cursor"), button.parentNode || button);
    });
  }
}

window.GBMailSearch = {
  limit: MAIL_SEARCH_LIMIT,
  state: function () { return normalizeSearchState(mailSearchState); },
  params: function () { return searchParams(mailSearchState).toString(); },
  hasCriteria: function () { return hasSearchCriteria(mailSearchState); },
  search: searchAllAccounts,
  loadMore: loadMoreSearch,
  restore: restoreSearchState,
  render: renderSearchChips,
  commit: commitSearchState,
  clear: clearSearchState,
  toggleFilters: toggleSearchFilters,
};
