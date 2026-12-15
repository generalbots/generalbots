"use strict";

/*
 * Mail search, account switching and the shared checkboxes (#3466/#3746/#3765).
 * #3746 — one typed model serializes each active criterion to its own server
 * parameter and restores the chips on reload. A page never claims to be the
 * total; the server returns a cursor and "Load more" appends the next page.
 * #3765 — a rejected continuation keeps the loaded rows and footer, and turns
 * the same button into a Retry for the same cursor and filters.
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
  /* This row is owned by search alone (#3746). The category chip renders into
   * #mail-category-chips, so applying a label no longer erases the chips here.
   * textContent clears every platform, unlike walking firstChild. */
  host.textContent = "";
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
  cancelContinuation();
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
  if (!append) cancelContinuation();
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

/* #3765 — a failed continuation must leave the loaded rows and the footer in
 * place. The old sentinel is removed only when a page really swaps; a rejected
 * request turns the same button into a Retry that keeps the cursor/filters. */
var mailSearchContinuation = null;
var mailSearchContinuationSeq = 0;
var MAIL_CONTINUATION_EVENTS = [
  "htmx:beforeSwap",
  "htmx:afterRequest",
  "htmx:responseError",
  "htmx:sendError",
  "htmx:timeout",
  "htmx:sendAbort",
];

function searchQueryKey(state) {
  return searchParams(state).toString();
}

function isCurrentSearch(key) {
  return hasSearchCriteria(mailSearchState) && searchQueryKey(mailSearchState) === key;
}

function findContinuationButton(node) {
  if (!node) return null;
  if (node.getAttribute && node.getAttribute("data-search-more") != null) return node;
  var children = node.children || [];
  for (var i = 0; i < children.length; i += 1) {
    var found = findContinuationButton(children[i]);
    if (found) return found;
  }
  return null;
}

function findContinuationStatus(node) {
  if (!node) return null;
  var children = node.children || [];
  for (var i = 0; i < children.length; i += 1) {
    if ((" " + children[i].className + " ").indexOf(" search-more-status ") >= 0) {
      return children[i];
    }
  }
  return null;
}

function continuationFooter(sentinel) {
  if (!sentinel) return null;
  if (sentinel.getAttribute && sentinel.getAttribute("data-search-more") != null) {
    return sentinel.parentNode || null;
  }
  return sentinel;
}

function setContinuationState(footer, mode) {
  if (!footer) return;
  var button = findContinuationButton(footer);
  var status = findContinuationStatus(footer);
  var loading = mode === "loading";
  if (!status) {
    status = document.createElement("span");
    status.className = "search-more-status mail-status";
    status.setAttribute("role", "status");
    status.setAttribute("aria-live", "polite");
    footer.appendChild(status);
  }
  footer.setAttribute("aria-busy", loading ? "true" : "false");
  if (button) {
    button.disabled = loading;
    if (loading) {
      button.textContent = mailT("mail-search-load-more", "Load more");
      button.setAttribute("data-i18n", "mail-search-load-more");
    } else {
      button.textContent = mailT("action-retry", "Retry");
      button.setAttribute("data-i18n", "action-retry");
    }
  }
  if (loading) {
    status.className = "search-more-status mail-status";
    status.textContent = mailT("mail-state-loading", "Loading emails\u2026");
  } else {
    status.className = "search-more-status mail-status is-error";
    status.textContent = mailT(
      "mail-list-error-desc",
      "There was an error. Please try again later."
    );
  }
}

function removeContinuationFooter(record) {
  var footer = record && record.footer;
  if (footer && footer.parentNode) footer.parentNode.removeChild(footer);
}

function detachContinuationListeners(record) {
  if (!record || !record.listeners) return;
  MAIL_CONTINUATION_EVENTS.forEach(function (name) {
    var handler = record.listeners[name];
    if (handler) document.removeEventListener(name, handler);
  });
  record.listeners = null;
}

function eventMatchesContinuation(record, event) {
  var detail = event && event.detail;
  if (!detail) return true;
  var config = detail.requestConfig || {};
  var headers = config.headers || {};
  var token = headers["X-GB-Mail-More"] || headers["x-gb-mail-more"];
  if (token != null) return String(token) === String(record.id);
  var path = "";
  if (detail.pathInfo) path = detail.pathInfo.requestPath || detail.pathInfo.responsePath || "";
  if (!path && config.path) path = config.path;
  if (path) {
    return path.indexOf("cursor=") >= 0 && path.indexOf(encodeURIComponent(record.cursor)) >= 0;
  }
  var source = document.getElementById("email-search");
  return !detail.elt || !source || detail.elt === source;
}

function finishContinuation(record, failed) {
  if (!record || record.settled) return;
  record.settled = true;
  record.loading = false;
  detachContinuationListeners(record);
  if (mailSearchContinuation === record) mailSearchContinuation = null;
  if (!failed) {
    removeContinuationFooter(record);
    return;
  }
  if (!isCurrentSearch(record.key)) return;
  var footer = record.footer;
  if (!footer || !footer.parentNode) return;
  setContinuationState(footer, "retry");
}

function onContinuationEvent(name, event, record) {
  if (!record || record.settled || !eventMatchesContinuation(record, event)) return;
  var detail = (event && event.detail) || {};
  if (name === "htmx:beforeSwap") {
    var xhr = detail.xhr || {};
    if (detail.isError || detail.shouldSwap === false) return;
    if (typeof xhr.status === "number" && (xhr.status < 200 || xhr.status >= 300)) return;
    removeContinuationFooter(record);
    return;
  }
  if (name === "htmx:afterRequest") {
    if (detail.successful === false) {
      finishContinuation(record, true);
      return;
    }
    if (detail.successful === true) {
      finishContinuation(record, false);
      return;
    }
    var response = detail.xhr || {};
    var failed = typeof response.status === "number" &&
      (response.status < 200 || response.status >= 300);
    finishContinuation(record, failed);
    return;
  }
  finishContinuation(record, true);
}

function attachContinuationListeners(record) {
  record.listeners = {};
  MAIL_CONTINUATION_EVENTS.forEach(function (name) {
    var handler = function (event) { onContinuationEvent(name, event, record); };
    record.listeners[name] = handler;
    document.addEventListener(name, handler);
  });
}

function cancelContinuation() {
  var record = mailSearchContinuation;
  if (!record) return;
  record.settled = true;
  record.cancelled = true;
  detachContinuationListeners(record);
  mailSearchContinuation = null;
}

function requestContinuation(record, state) {
  var params = searchParams(state);
  params.set("cursor", record.cursor);
  var headers = {};
  headers["X-GB-Mail-More"] = String(record.id);
  var request;
  try {
    request = htmx.ajax("GET", "/api/ui/email/search-all?" + params.toString(), {
      target: "#mail-list .search-results",
      swap: "beforeend",
      source: "#email-search",
      headers: headers,
    });
  } catch (error) {
    finishContinuation(record, true);
    return true;
  }
  if (request && typeof request.then === "function") {
    request.then(function () {
      /* HTTP errors resolve too; the HTMX events decide whether it swapped. */
    }, function () {
      finishContinuation(record, true);
    });
  }
  return true;
}

function loadMoreSearch(cursor, sentinel) {
  if (!cursor || typeof htmx === "undefined") return false;
  var state = hasSearchCriteria(mailSearchState) ? normalizeSearchState(mailSearchState) : readSearchState();
  if (!hasSearchCriteria(state)) return false;
  var key = searchQueryKey(state);
  var footer = continuationFooter(sentinel);
  if (!footer) return false;
  if (mailSearchContinuation && !mailSearchContinuation.settled) {
    if (mailSearchContinuation.cursor === cursor && mailSearchContinuation.key === key) return false;
    cancelContinuation();
  }
  mailSearchState = state;
  var record = {
    id: ++mailSearchContinuationSeq,
    cursor: cursor,
    key: key,
    footer: footer,
    settled: false,
    loading: true,
    listeners: null,
  };
  mailSearchContinuation = record;
  attachContinuationListeners(record);
  setContinuationState(footer, "loading");
  return requestContinuation(record, state);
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
  cancelContinuation();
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
  // Delegated: the rail is re-rendered by htmx after boot, so binding the
  // current nodes once left late-rendered folders inert and pinned
  // currentFolder to "inbox" (#3746).
  if (!window.__gbMailFolderBound) {
    window.__gbMailFolderBound = true;
    document.addEventListener("click", function (event) {
      var item = event.target && event.target.closest
        ? event.target.closest("#mail-folders .nav-item[data-folder]")
        : null;
      if (!item) return;
      document.querySelectorAll(".nav-item").forEach(function (i) {
        i.classList.remove("active");
      });
      item.classList.add("active");
      currentFolder = item.dataset.folder;
      var title = document.getElementById("folder-title");
      if (title) {
        var label = item.textContent ? item.textContent.trim() : "";
        if (label) title.textContent = label;
      }
      cancelContinuation();
      mailSearchState = normalizeSearchState({ folder: currentFolder, account: currentSearchAccount() });
      applySearchStateToControls(mailSearchState);
      forgetStoredSearch();
      renderSearchChips(mailSearchState);
    });
  }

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
