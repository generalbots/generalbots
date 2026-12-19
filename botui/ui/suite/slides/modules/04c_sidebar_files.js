"use strict";

/*
 * #4133 — the Files tab is the deck catalogue of THIS Slides window.
 *
 * #4200 — the same panel is now the compact file browser: visible New / Open
 * from device / Open from Drive / Recent actions on first use and in File,
 * searchable cards with source / last opened / location / preview, a file
 * menu for destructive actions, and explicit empty / permission / unavailable
 * / read-failure states with Sign in, Retry or Browse.
 */
(function () {
  if (window.GBSlidesFiles && window.GBSlidesFiles.initSidebar) {
    window.initSidebar = window.GBSlidesFiles.initSidebar;
    return;
  }

  var LIST_URL = "/suite/slides/fragments/presentation-list";
  var RECENT_URL = "/suite/slides/fragments/recent";
  var DRIVE_URL = "/api/files/list?scope=user";
  var PANEL_SELECTOR = '[data-sidebar-content="files"]';
  var DECK_MARKERS = ".sl-sidebar, .sl-metadata-card, .sl-empty";
  var OFFICE_FILE = /\.(pptx|ppt|odp|key|pdf)$/i;
  var IMPORTABLE_FILE = /\.(pptx|md|json)$/i;
  var requestSeq = 0;
  var browserMode = "all";

  function t(key, fallback, params) {
    var text = typeof window.gbT === "function" ? window.gbT(key, fallback, params) : fallback;
    if (text == null || text === key) text = fallback || key;
    if (params && typeof text === "string") {
      Object.keys(params).forEach(function (name) {
        text = String(text).split("{" + name + "}").join(String(params[name]))
          .split("{ $ " + name + " }").join(String(params[name]));
      });
    }
    return text;
  }

  function esc(value) {
    return String(value == null ? "" : value)
      .replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;")
      .replace(/"/g, "&quot;").replace(/'/g, "&#39;");
  }

  function slidesRoot() {
    return document.getElementById("slides-app");
  }

  function windowHost() {
    var root = slidesRoot();
    if (!root) return null;
    if (root.closest) {
      var host = root.closest('[id^="window-body-"]');
      if (host) return host;
    }
    return root.parentNode || root;
  }

  function filesPanel() {
    var host = windowHost();
    if (!host || typeof host.querySelector !== "function") return null;
    var panel = host.querySelector(PANEL_SELECTOR);
    if (!panel || panel.isConnected === false) return null;
    return panel;
  }

  function isDeckCatalogue(panel) {
    if (!panel) return false;
    if (!panel.children || panel.children.length === 0) return true;
    return !!(panel.querySelector && panel.querySelector(DECK_MARKERS));
  }

  function clearForeign(panel) {
    if (!panel || isDeckCatalogue(panel)) return false;
    panel.innerHTML = "";
    return true;
  }

  function actionButtons() {
    var style = 'min-height:44px;padding:6px 10px;';
    return '' +
      '<button type="button" class="sl-file-action" style="' + style + '" data-slides-files-action="new">' +
        esc(t("slides-files-new", "New presentation")) + '</button>' +
      '<button type="button" class="sl-file-action" style="' + style + '" data-slides-files-action="device">' +
        esc(t("slides-open-device", "Open from device")) + '</button>' +
      '<button type="button" class="sl-file-action" style="' + style + '" data-slides-files-action="drive">' +
        esc(t("slides-open-drive", "Open from Drive")) + '</button>' +
      '<button type="button" class="sl-file-action" style="' + style + '" data-slides-files-action="recent">' +
        esc(t("slides-open-recent", "Recent")) + '</button>';
  }

  function actionBarHtml() {
    return '<div class="sl-file-actions" role="toolbar" data-slides-file-actions="1" ' +
      'aria-label="' + esc(t("slides-files-actions", "Presentation actions")) + '" ' +
      'style="display:flex;flex-wrap:wrap;gap:6px;padding:8px;">' + actionButtons() + '</div>';
  }

  function browserShellHtml() {
    return '<div class="sl-files-browser" data-slides-files-browser="1" style="display:flex;flex-direction:column;gap:8px;">' +
      '<div class="sl-file-actions" role="toolbar" data-slides-file-actions="1" ' +
        'aria-label="' + esc(t("slides-files-actions", "Presentation actions")) + '" ' +
        'style="display:flex;flex-wrap:wrap;gap:6px;">' + actionButtons() + '</div>' +
      '<label class="sl-files-search-label" style="display:flex;flex-direction:column;gap:2px;">' +
        '<span class="gb-visually-hidden">' + esc(t("slides-files-search-label", "Search presentations")) + '</span>' +
        '<input type="search" class="sl-files-search" data-slides-files-search="1" autocomplete="off" ' +
          'placeholder="' + esc(t("slides-files-search-placeholder", "Search presentations")) + '" ' +
          'aria-label="' + esc(t("slides-files-search-label", "Search presentations")) + '" />' +
      '</label>' +
      '<div class="sl-files-status" data-slides-files-status="1" role="status" aria-live="polite"></div>' +
      '<div class="sl-files-list" data-slides-files-list="1"></div>' +
    '</div>';
  }

  function ensureStartActions() {
    var root = slidesRoot();
    if (!root || typeof root.querySelector !== "function") return null;
    var existing = root.querySelector('[data-slides-start-actions="1"]');
    if (existing) return existing;
    if (typeof document.createElement !== "function" || typeof root.appendChild !== "function") return null;
    var bar = document.createElement("div");
    bar.className = "sl-file-actions sl-file-start-actions";
    bar.setAttribute("data-slides-start-actions", "1");
    bar.setAttribute("data-slides-file-actions", "1");
    bar.setAttribute("role", "toolbar");
    bar.setAttribute("aria-label", t("slides-files-actions", "Presentation actions"));
    bar.innerHTML = actionButtons();
    bar.style.cssText = "display:flex;flex-wrap:wrap;gap:6px;padding:6px 10px;" +
      "border-bottom:1px solid var(--id-line);background:var(--id-surface-solid);";
    var main = root.querySelector(".slides-main");
    if (main && main.parentNode && typeof main.parentNode.insertBefore === "function") {
      main.parentNode.insertBefore(bar, main);
    } else {
      root.insertBefore ? root.insertBefore(bar, root.firstChild) : root.appendChild(bar);
    }
    return bar;
  }

  function setStatus(panel, kind, message, action) {
    if (!panel || !panel.querySelector) return;
    var host = panel.querySelector('[data-slides-files-status]');
    if (!host) return;
    host.textContent = "";
    host.setAttribute("data-state", kind || "info");
    if (!message) return;
    var text = document.createElement("span");
    text.className = "sl-files-status-text";
    text.textContent = message;
    host.appendChild(text);
    if (action) {
      var button = document.createElement("button");
      button.type = "button";
      button.className = "sl-file-action sl-files-state-action";
      button.textContent = action.label;
      button.setAttribute("data-slides-files-action", action.action);
      button.style.minHeight = "44px";
      button.style.minWidth = "44px";
      host.appendChild(button);
      if (action.secondLabel) {
        var second = document.createElement("button");
        second.type = "button";
        second.className = "sl-file-action sl-files-state-action";
        second.textContent = action.secondLabel;
        second.setAttribute("data-slides-files-action", action.secondAction);
        second.style.minHeight = "44px";
        second.style.minWidth = "44px";
        host.appendChild(second);
      }
    }
  }

  function renderState(panel, kind) {
    if (!panel) return;
    if (kind === "empty-recent") {
      setStatus(panel, "empty", t("slides-files-empty-recent", "No recent presentations."),
        { label: t("slides-files-browse", "Browse"), action: "browse" });
    } else if (kind === "empty") {
      setStatus(panel, "empty",
        t("slides-files-empty", "No presentations yet. Create a new one or open a PowerPoint file from this device or Drive."),
        { label: t("slides-files-new", "New presentation"), action: "new",
          secondLabel: t("slides-files-browse", "Browse"), secondAction: "browse" });
    } else if (kind === "permission") {
      setStatus(panel, "permission",
        t("slides-files-permission", "Sign in to see your presentations."),
        { label: t("sidebar-sign-in", "Sign in"), action: "signin",
          secondLabel: t("slides-files-browse", "Browse"), secondAction: "browse" });
    } else if (kind === "unavailable") {
      setStatus(panel, "unavailable",
        t("slides-files-unavailable", "Presentations are unavailable right now. Check your connection and try again."),
        { label: t("slides-retry-action", "Try again"), action: "retry",
          secondLabel: t("slides-files-browse", "Browse"), secondAction: "browse" });
    } else if (kind === "read-failure") {
      setStatus(panel, "read-failure",
        t("slides-files-read-failure", "The presentation list could not be read. Try again."),
        { label: t("slides-retry-action", "Try again"), action: "retry",
          secondLabel: t("slides-files-browse", "Browse"), secondAction: "browse" });
    } else {
      setStatus(panel, "info", "");
    }
  }

  function cardName(card) {
    if (!card) return "";
    if (card.dataset && card.dataset.fileName) return card.dataset.fileName;
    var first = card.children && card.children[0];
    var name = first && first.textContent ? first.textContent.trim() : "";
    return name || card.textContent.trim();
  }

  function decorateCards(panel) {
    if (!panel || typeof panel.querySelectorAll !== "function") return;
    var cards = panel.querySelectorAll(".sl-metadata-card");
    for (var i = 0; i < cards.length; i += 1) {
      var card = cards[i];
      var id = card.getAttribute ? (card.getAttribute("data-slides-deck-id") || "") : "";
      var metaLine = card.children && card.children[1] && card.children[1].textContent
        ? card.children[1].textContent.trim() : "";
      var when = (metaLine.match(/(?:Atualizado|Updated|Last opened)\s*([^•\n]+)/i) || [])[1] || "";
      when = when.trim() || t("slides-file-last-opened-unknown", "unknown");
      if (card.dataset) {
        card.dataset.fileName = cardName(card);
        card.dataset.fileSource = "drive";
        card.dataset.fileLastOpened = when;
        card.dataset.fileLocation = "My Drive";
      }
      // Destructive actions live behind the file menu, not on the card face.
      var buttons = card.querySelectorAll ? card.querySelectorAll("button") : [];
      for (var b = 0; b < buttons.length; b += 1) {
        var text = String(buttons[b].textContent || "");
        var onclick = String(buttons[b].getAttribute ? (buttons[b].getAttribute("onclick") || "") : "");
        if (/delete|excluir|remover|🗑/i.test(text) || /deletePresentation/i.test(onclick)) {
          if (buttons[b].remove) buttons[b].remove();
          else if (buttons[b].parentNode && buttons[b].parentNode.removeChild) {
            buttons[b].parentNode.removeChild(buttons[b]);
          }
        }
      }
      if (!card.querySelector(".sl-file-preview") && document.createElement) {
        var preview = document.createElement("div");
        preview.className = "sl-file-preview";
        preview.setAttribute("data-slides-file-preview", "1");
        preview.setAttribute("aria-hidden", "true");
        preview.textContent = "▤";
        preview.style.cssText = "position:absolute;right:8px;top:8px;width:32px;height:22px;" +
          "display:flex;align-items:center;justify-content:center;border:1px solid var(--id-line);" +
          "border-radius:var(--id-radius-sm);background:var(--id-surface-solid);color:var(--id-muted);";
        if (card.style) card.style.position = "relative";
        card.appendChild(preview);
      }
      if (!card.querySelector(".sl-file-meta") && document.createElement) {
        var meta = document.createElement("div");
        meta.className = "sl-file-meta";
        meta.setAttribute("data-slides-file-meta", "1");
        meta.style.cssText = "font-size:11px;color:var(--id-muted);margin-top:4px;";
        meta.textContent = t("slides-file-meta", "Source: Drive · Last opened: {when} · Location: My Drive",
          { when: when });
        card.appendChild(meta);
      }
      if (!card.querySelector(".sl-file-menu-trigger") && document.createElement) {
        var menu = document.createElement("button");
        menu.type = "button";
        menu.className = "sl-file-menu-trigger";
        menu.setAttribute("data-slides-file-menu", id);
        menu.setAttribute("aria-haspopup", "menu");
        menu.setAttribute("aria-expanded", "false");
        menu.setAttribute("aria-label", t("slides-file-actions-menu", "File actions"));
        menu.textContent = "⋯";
        menu.style.minHeight = "44px";
        menu.style.minWidth = "44px";
        card.appendChild(menu);
        var list = document.createElement("div");
        list.className = "sl-file-menu";
        list.setAttribute("role", "menu");
        list.setAttribute("data-slides-file-menu-list", id);
        list.hidden = true;
        var del = document.createElement("button");
        del.type = "button";
        del.className = "sl-file-menu-delete";
        del.setAttribute("role", "menuitem");
        del.setAttribute("data-slides-file-delete", id);
        del.textContent = t("slides-delete-action", "Delete presentation");
        del.style.minHeight = "44px";
        list.appendChild(del);
        card.appendChild(list);
      }
    }
  }

  function filterCards(panel, query) {
    if (!panel || typeof panel.querySelectorAll !== "function") return;
    var needle = String(query || "").trim().toLowerCase();
    var cards = panel.querySelectorAll(".sl-metadata-card");
    var shown = 0;
    for (var i = 0; i < cards.length; i += 1) {
      var name = (cards[i].dataset && cards[i].dataset.fileName) || cardName(cards[i]);
      var match = !needle || String(name).toLowerCase().indexOf(needle) >= 0;
      cards[i].hidden = !match;
      if (match) shown += 1;
    }
    if (!cards.length) return;
    if (shown === 0) setStatus(panel, "empty", t("slides-files-search-empty", "No presentations match your search."),
      { label: t("slides-files-browse", "Browse"), action: "browse" });
    else setStatus(panel, "info", "");
  }

  function handleListError(panel, response) {
    var status = response && response.status ? response.status : 0;
    if (status === 401 || status === 403) {
      renderState(panel, "permission");
      return;
    }
    if (!status || status === 408 || status === 429 || status >= 500) {
      renderState(panel, "unavailable");
      return;
    }
    renderState(panel, "read-failure");
  }

  function fetchList(url, mode) {
    browserMode = mode || "all";
    var panel = filesPanel();
    if (!panel) return false;
    clearForeign(panel);
    requestSeq += 1;
    var seq = requestSeq;
    panel.innerHTML = browserShellHtml();
    panel.setAttribute("data-files-mode", browserMode);
    fetch(url, { credentials: "same-origin" }).then(function (response) {
      if (!response.ok) {
        if (seq !== requestSeq || filesPanel() !== panel) return;
        handleListError(panel, response);
        return null;
      }
      return response.text().then(function (html) {
        if (seq !== requestSeq || filesPanel() !== panel) return;
        var list = panel.querySelector('[data-slides-files-list]');
        if (!list) return;
        list.innerHTML = html;
        decorateCards(panel);
        if (typeof window.htmx !== "undefined" && window.htmx && typeof window.htmx.process === "function") {
          window.htmx.process(list);
        }
        var cards = panel.querySelectorAll ? panel.querySelectorAll(".sl-metadata-card") : [];
        if (!cards.length) renderState(panel, mode === "recent" ? "empty-recent" : "empty");
        else setStatus(panel, "info", "");
      });
    }).catch(function (error) {
      if (seq !== requestSeq || filesPanel() !== panel) return;
      if (window.gbLogError) window.gbLogError(error, "slidesFiles");
      // Distinguish a transport/unavailable service from a malformed read.
      renderState(panel, /HTTP\s+(4\d\d)/.test(String(error && error.message)) ? "read-failure" : "unavailable");
    });
    return true;
  }

  function refresh() {
    return fetchList(LIST_URL, "all");
  }

  function openDrivePicker() {
    var panel = filesPanel();
    if (!panel) return false;
    clearForeign(panel);
    requestSeq += 1;
    var seq = requestSeq;
    panel.innerHTML = browserShellHtml();
    panel.setAttribute("data-files-mode", "drive");
    var list = panel.querySelector('[data-slides-files-list]');
    var title = document.createElement("h3");
    title.textContent = t("slides-open-drive", "Open from Drive");
    if (list) list.appendChild(title);
    setStatus(panel, "info", t("slides-drive-loading", "Loading files from Drive…"));
    var headers = {};
    if (window.GBSidebarConvos && typeof window.GBSidebarConvos.authHeaders === "function") {
      headers = window.GBSidebarConvos.authHeaders();
    }
    fetch(DRIVE_URL, { credentials: "same-origin", headers: headers }).then(function (response) {
      if (!response.ok) {
        if (seq !== requestSeq || filesPanel() !== panel) return null;
        if (response.status === 401 || response.status === 403) renderState(panel, "permission");
        else handleListError(panel, response);
        return null;
      }
      return response.json().then(function (payload) {
        if (seq !== requestSeq || filesPanel() !== panel) return;
        var items = Array.isArray(payload) ? payload : ((payload && (payload.files || payload.items)) || []);
        var files = items.filter(function (item) {
          return item && !item.is_dir && IMPORTABLE_FILE.test(String(item.name || item.path || ""));
        });
        if (!files.length) {
          renderState(panel, "empty");
          setStatus(panel, "empty", t("slides-drive-empty", "No PowerPoint files in Drive."),
            { label: t("slides-files-browse", "Browse"), action: "browse" });
          return;
        }
        files.forEach(function (item) {
          var path = String(item.path || item.name || "");
          var bucket = String(item.bucket || "");
          var row = document.createElement("button");
          row.type = "button";
          row.className = "sl-drive-file";
          row.setAttribute("data-slides-drive-open", path);
          row.setAttribute("data-slides-drive-bucket", bucket);
          row.setAttribute("data-slides-drive-source", "drive");
          row.style.cssText = "display:flex;flex-direction:column;align-items:flex-start;gap:2px;" +
            "width:100%;text-align:left;padding:8px;border:1px solid var(--id-line);" +
            "border-radius:var(--id-radius-sm);background:var(--id-surface-solid);color:var(--id-text);min-height:44px;";
          var name = document.createElement("strong");
          name.textContent = String(item.name || path.split("/").pop() || path);
          var where = document.createElement("span");
          where.textContent = t("slides-drive-file-meta", "Drive · {location}",
            { location: bucket ? (bucket + " / " + path) : path });
          where.style.cssText = "font-size:11px;color:var(--id-muted);";
          row.appendChild(name);
          row.appendChild(where);
          if (list) list.appendChild(row);
        });
        setStatus(panel, "info", "");
      });
    }).catch(function (error) {
      if (seq !== requestSeq || filesPanel() !== panel) return;
      if (window.gbLogError) window.gbLogError(error, "slidesDrivePicker");
      renderState(panel, "unavailable");
    });
    return true;
  }

  function signIn() {
    var login = window.GB_LOGIN_URL || "/login";
    var here = (window.location && window.location.href) || "";
    if (here) login += (login.indexOf("?") >= 0 ? "&" : "?") + "return_to=" + encodeURIComponent(here);
    if (window.location) window.location.href = login;
  }

  function openDevice() {
    if (typeof window.gbSlidesOpenFromDevicePicker === "function") {
      window.gbSlidesOpenFromDevicePicker();
      return;
    }
    var scope = windowHost() || document;
    if (!scope || typeof scope.querySelector !== "function") return;
    var input = scope.querySelector('input[type="file"]');
    if (!input && document.createElement && typeof scope.appendChild === "function") {
      input = document.createElement("input");
      input.type = "file";
      input.setAttribute("accept", ".pptx,.md,.json");
      input.setAttribute("aria-label", t("slides-open-device", "Open from device"));
      input.style.display = "none";
      input.addEventListener("change", function () {
        var files = input.files;
        if (files && files[0] && typeof window.gbSlidesOpenFromDevice === "function") {
          window.gbSlidesOpenFromDevice(files[0]);
        }
      });
      scope.appendChild(input);
    }
    if (input && typeof input.click === "function") input.click();
  }

  function startNewDeck() {
    if (typeof window.gbSlidesNewDeck === "function") window.gbSlidesNewDeck();
    else if (typeof window.loadNewBlankDeck === "function") window.loadNewBlankDeck();
  }

  function deleteDeck(id) {
    if (!id) return;
    if (typeof window.deletePresentation === "function") {
      window.deletePresentation(id);
      return;
    }
    if (window.GBModal && typeof window.GBModal.confirm === "function") {
      new Promise(function (resolve) {
        var answered = false;
        function finish(value) {
          if (answered) return;
          answered = true;
          resolve(value === true);
        }
        var result = window.GBModal.confirm(t("slides-delete-confirm", "Delete this presentation?"), {
          title: t("slides-delete-title", "Delete presentation?"),
          confirmLabel: t("slides-delete-action", "Delete presentation"),
          cancelLabel: t("slides-delete-cancel", "Keep presentation"),
          destructive: true
        }, function () { finish(true); }, function () { finish(false); });
        if (result && typeof result.then === "function") {
          result.then(finish, function () { finish(false); });
        }
      }).then(function (confirmed) {
        if (confirmed !== true) return;
        fetch("/api/slides/delete", {
          method: "POST",
          headers: Object.assign({ "Content-Type": "application/json" },
            (window.GBSidebarConvos && window.GBSidebarConvos.authHeaders)
              ? window.GBSidebarConvos.authHeaders() : {}),
          body: JSON.stringify({ id: id })
        }).then(function (response) {
          if (!response || response.ok) refresh();
          else handleListError(filesPanel(), response);
        }, function () {
          renderState(filesPanel(), "unavailable");
        });
      });
    }
  }

  function handleAction(action) {
    if (action === "new") startNewDeck();
    else if (action === "device" || action === "browse") openDevice();
    else if (action === "drive") openDrivePicker();
    else if (action === "recent") fetchList(RECENT_URL, "recent");
    else if (action === "retry") {
      if (browserMode === "recent") fetchList(RECENT_URL, "recent");
      else if (browserMode === "drive") openDrivePicker();
      else refresh();
    } else if (action === "signin") signIn();
  }

  function selectTab(tab) {
    var host = windowHost();
    if (!host || !tab || (host.contains && !host.contains(tab))) return;
    var which = tab.dataset ? tab.dataset.sidebarTab : "";
    Array.prototype.forEach.call(host.querySelectorAll(".sidebar-tab"), function (button) {
      button.classList.toggle("active", button === tab);
      if (button.style) {
        button.style.background = button === tab ? "var(--id-surface-alt)" : "var(--id-surface-solid)";
        button.style.color = button === tab ? "var(--id-text)" : "var(--id-muted)";
      }
    });
    Array.prototype.forEach.call(host.querySelectorAll(".sidebar-content"), function (content) {
      content.style.display = content.dataset.sidebarContent === which ? "flex" : "none";
    });
    try { sessionStorage.setItem(TAB_KEY(), which); } catch (error) {
      if (window.gbLogError) window.gbLogError(error, "slidesSidebar");
    }
    if (which === "files") refresh();
  }

  function TAB_KEY() {
    return window.SIDEBAR_TAB_KEY || "slides_sidebar_tab";
  }

  function initSidebar() {
    ensureStartActions();
    var saved = null;
    try { saved = sessionStorage.getItem(TAB_KEY()); } catch (error) {
      if (window.gbLogError) window.gbLogError(error, "initSidebar");
    }
    if (!saved) return;
    var host = windowHost();
    if (!host || typeof host.querySelector !== "function") return;
    var button = host.querySelector('[data-sidebar-tab="' + saved + '"]');
    if (button) button.click();
  }

  function install() {
    ensureStartActions();
    document.addEventListener("click", function (event) {
      var target = event.target;
      var tab = target && target.closest ? target.closest("[data-sidebar-tab]") : null;
      if (tab && tab.closest && tab.closest('[data-sidebar-content="files"]') === null) {
        // A tab click inside the Files panel itself is not a sidebar tab.
      }
      if (tab) {
        selectTab(tab);
        return;
      }
      var driveOpen = target && target.closest ? target.closest("[data-slides-drive-open]") : null;
      if (driveOpen) {
        event.preventDefault && event.preventDefault();
        var path = driveOpen.getAttribute("data-slides-drive-open");
        var bucket = driveOpen.getAttribute("data-slides-drive-bucket") || "";
        if (typeof window.gbSlidesOpenFromDrive === "function") {
          window.gbSlidesOpenFromDrive({ file: path, bucket: bucket });
        }
        return;
      }
      var del = target && target.closest ? target.closest("[data-slides-file-delete]") : null;
      if (del) {
        event.preventDefault && event.preventDefault();
        deleteDeck(del.getAttribute("data-slides-file-delete"));
        return;
      }
      var menuButton = target && target.closest ? target.closest("[data-slides-file-menu]") : null;
      if (menuButton) {
        event.preventDefault && event.preventDefault();
        var panel = filesPanel();
        var id = menuButton.getAttribute("data-slides-file-menu");
        if (panel && panel.querySelector) {
          var menu = panel.querySelector('[data-slides-file-menu-list="' + id + '"]');
          if (menu) menu.hidden = !menu.hidden;
          if (menuButton.setAttribute) {
            menuButton.setAttribute("aria-expanded", menu && !menu.hidden ? "true" : "false");
          }
        }
        return;
      }
      var actionButton = target && target.closest ? target.closest("[data-slides-files-action]") : null;
      if (actionButton) {
        event.preventDefault && event.preventDefault();
        handleAction(actionButton.getAttribute("data-slides-files-action"));
      }
    });
    document.addEventListener("input", function (event) {
      var input = event.target;
      if (!input || !input.getAttribute || !input.getAttribute("data-slides-files-search")) return;
      var panel = filesPanel();
      if (panel) filterCards(panel, input.value);
    });
  }

  window.GBSlidesFiles = {
    panel: filesPanel,
    isDeckCatalogue: isDeckCatalogue,
    refresh: refresh,
    initSidebar: initSidebar,
    ensureActions: ensureStartActions,
    openDrivePicker: openDrivePicker,
    renderState: renderState
  };
  window.initSidebar = initSidebar;
  install();
})();
