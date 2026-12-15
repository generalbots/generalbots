"use strict";

(function (window) {
  if (window.GBJukeboxLibrary) return;

  var PREFIX = "gb-jukebox-recordings-v1:";

  function scopeKey() {
    var guard = window.GBAuthGuard;
    if (guard && !guard.isAuthenticated()) return null;
    var session = window.__GB_SESSION__ || {};
    var user = (guard && guard.getUser()) || (window.GBSession && window.GBSession.user) || {};
    var id = session.user_id || user.id || user.user_id;
    if (!id) return null;
    var organization = session.organization_id || user.org_id || user.organizationId || window.__GB_ORGANIZATION_ID__ || "";
    return PREFIX + JSON.stringify([String(id), String(organization), String(session.branch_id || "")]);
  }

  function emptyLibrary() {
    return { nextNumber: 1, recent: [], favorites: [] };
  }

  function isRecording(row) {
    return row && typeof row.path === "string" &&
      (/^\//.test(row.path) || /^[a-z]:[\\/]/i.test(row.path)) && row.path.length <= 4096 &&
      typeof row.title === "string" && typeof row.genre === "string" && Number.isSafeInteger(row.number);
  }

  function readLibrary(key) {
    if (!key) return emptyLibrary();
    try {
      var stored = JSON.parse(localStorage.getItem(key));
      if (stored && Array.isArray(stored.recent) && Array.isArray(stored.favorites)) {
        return {
          nextNumber: Number.isSafeInteger(stored.nextNumber) && stored.nextNumber > 0 ? stored.nextNumber : 1,
          recent: stored.recent.filter(isRecording),
          favorites: stored.favorites.filter(isRecording)
        };
      }
    } catch (_) { /* A blocked or invalid store starts with an empty library. */ }
    return emptyLibrary();
  }

  function findRecording(list, track) {
    return list.find(function (row) { return row.path === track.path; });
  }

  function create(deps) {
    var root = deps.root;
    var document = root.ownerDocument;
    var t = deps.translate;
    var queue = root.querySelector("#jukeboxUpcoming");
    var panel = root.querySelector("#jukeboxLibrary");
    var list = root.querySelector("#jukeboxLibraryList");
    var empty = root.querySelector("#jukeboxLibraryEmpty");
    var clear = root.querySelector("#jukeboxClearHistory");
    var undo = root.querySelector("#jukeboxUndoFavorite");
    var status = root.querySelector("#jukeboxLibraryStatus");
    var navigation = Array.from(root.querySelectorAll("[data-jukebox-view]"));
    var recordedUrls = new Set();
    var availability = new Map();
    var view = "queue";
    var key = scopeKey();
    var library = readLibrary(key);
    var undoEntry = null;
    var disposed = false;

    function announce(message) {
      status.hidden = !message;
      status.textContent = message;
    }

    function refreshScope() {
      var active = scopeKey();
      if (active === key) return false;
      key = active;
      library = readLibrary(key);
      availability.clear();
      undoEntry = null;
      announce("");
      return true;
    }

    function save(message) {
      if (key) {
        try {
          localStorage.setItem(key, JSON.stringify(library));
          announce(message);
          return;
        } catch (_) { /* Keep in-memory edits available if storage is full or blocked. */ }
      }
      announce(t("jukebox-library-window-only", "Changes are saved for this window only."));
    }

    function actionButton(row, action, caption) {
      var button = document.createElement("button");
      button.type = "button";
      button.dataset.recording = String(row.number);
      button.dataset.libraryAction = action;
      button.textContent = caption;
      button.setAttribute("aria-describedby", "jukebox-recording-" + row.number);
      return button;
    }

    function renderRow(row) {
      var item = document.createElement("li");
      item.className = "jukebox-library-row";
      var description = document.createElement("div");
      description.id = "jukebox-recording-" + row.number;
      var title = document.createElement("strong");
      title.textContent = row.title;
      var meta = document.createElement("span");
      var genre = deps.genres[row.genre];
      var station = genre ? t("jukebox-genre-" + row.genre, genre.label) : row.genre;
      var duration = Number.isFinite(row.duration) ? deps.formatTime(row.duration)
        : t("jukebox-library-duration-unknown", "Duration unknown");
      var availabilityLabel = {
        expired: t("jukebox-library-expired-short", "Expired or removed"),
        available: t("jukebox-library-available", "Played in this session")
      }[availability.get(row.path)] || t("jukebox-library-check", "Availability checked on replay");
      meta.textContent = [t("jukebox-library-recording", "Recording {number}", { number: row.number }),
        station, duration, availabilityLabel].join(" · ");
      description.appendChild(title);
      description.appendChild(meta);
      item.appendChild(description);

      var actions = document.createElement("div");
      actions.className = "jukebox-library-actions";
      var replay = actionButton(row, "replay", t("jukebox-library-replay", "Replay"));
      replay.disabled = !deps.canReplay();
      actions.appendChild(replay);
      var favorite = actionButton(row, "favorite", t("jukebox-library-favorite", "Favorite"));
      favorite.setAttribute("aria-pressed", String(!!findRecording(library.favorites, row)));
      actions.appendChild(favorite);
      if (view === "recent" && availability.get(row.path) === "expired") {
        actions.appendChild(actionButton(row, "remove", t("jukebox-library-remove", "Remove recording")));
      }
      item.appendChild(actions);
      return item;
    }

    function render() {
      var focused = document.activeElement;
      var oldButton = focused && list.contains(focused) ? focused.dataset : null;
      navigation.forEach(function (button) {
        button.setAttribute("aria-pressed", String(button.dataset.jukeboxView === view));
      });
      queue.hidden = view !== "queue";
      panel.hidden = view === "queue";
      if (view === "queue") return;
      var rows = library[view];
      list.replaceChildren();
      rows.forEach(function (row) { list.appendChild(renderRow(row)); });
      empty.hidden = rows.length !== 0;
      empty.textContent = view === "recent" ? t("jukebox-library-no-recent", "No recordings played yet.")
        : t("jukebox-library-no-favorites", "No favorites yet.");
      clear.hidden = view !== "recent" || !rows.length;
      undo.hidden = !undoEntry;
      if (oldButton) {
        var replacement = list.querySelector('[data-recording="' + oldButton.recording +
          '"][data-library-action="' + oldButton.libraryAction + '"]');
        var selected = navigation.find(function (button) { return button.dataset.jukeboxView === view; });
        (replacement && !replacement.disabled ? replacement : !undo.hidden ? undo : selected).focus();
      }
    }

    function toggleFavorite(row) {
      var existing = findRecording(library.favorites, row);
      if (existing) {
        undoEntry = existing;
        library.favorites = library.favorites.filter(function (favorite) { return favorite !== existing; });
        save(t("jukebox-library-favorite-removed", "Favorite removed."));
      } else {
        if (undoEntry && undoEntry.path === row.path) undoEntry = null;
        library.favorites.unshift(row);
        save(t("jukebox-library-favorite-added", "Favorite saved."));
      }
      render();
    }

    root.addEventListener("click", async function (event) {
      var selector = event.target.closest("[data-jukebox-view]");
      if (selector && root.contains(selector)) {
        refreshScope();
        view = selector.dataset.jukeboxView;
        render();
        return;
      }
      var button = event.target.closest("[data-library-action]");
      if (!button || !list.contains(button) || view === "queue") return;
      if (refreshScope()) { render(); return; }
      var row = library[view].find(function (entry) { return String(entry.number) === button.dataset.recording; });
      if (!row) return;
      switch (button.dataset.libraryAction) {
        case "favorite": toggleFavorite(row); break;
        case "remove":
          library.recent = library.recent.filter(function (entry) { return entry !== row; });
          save(t("jukebox-library-recording-removed", "Recording removed from history."));
          render();
          break;
        case "replay": {
          var requestScope = key;
          var result = await deps.replay(row);
          if (disposed || refreshScope() || requestScope !== key) return;
          if (result) { availability.set(row.path, result); render(); }
          break;
        }
      }
    });

    clear.addEventListener("click", function () {
      if (refreshScope()) { render(); return; }
      library.recent = [];
      save(t("jukebox-library-cleared", "History cleared. Favorites kept."));
      render();
      navigation.find(function (button) { return button.dataset.jukeboxView === "recent"; }).focus();
    });
    undo.addEventListener("click", function () {
      if (refreshScope()) { render(); return; }
      if (!undoEntry) return;
      library.favorites.unshift(undoEntry);
      undoEntry = null;
      save(t("jukebox-library-favorite-added", "Favorite saved."));
      render();
      navigation.find(function (button) { return button.dataset.jukeboxView === view; }).focus();
    });

    function onStorage(event) {
      if (refreshScope()) render();
      else if (key && (event.key === key || event.key === null)) {
        library = readLibrary(key);
        undoEntry = null;
        render();
      }
    }

    window.addEventListener("storage", onStorage);
    return {
      recordPlayed: function (track, duration, objectUrl) {
        if (disposed || recordedUrls.has(objectUrl) || !track.path) return;
        recordedUrls.add(objectUrl);
        refreshScope();
        var previous = findRecording(library.recent, track) || findRecording(library.favorites, track);
        var row = {
          path: track.path, title: track.title, genre: track.genre,
          duration: Number.isFinite(duration) && duration > 0 ? duration : track.duration,
          number: previous ? previous.number : library.nextNumber++
        };
        if (!isRecording(row)) return;
        library.recent = [row].concat(library.recent.filter(function (entry) { return entry.path !== row.path; })).slice(0, 50);
        availability.set(row.path, "available");
        save("");
        render();
      },
      updateControls: function () {
        if (refreshScope()) render();
        list.querySelectorAll('[data-library-action="replay"]').forEach(function (button) {
          button.disabled = !deps.canReplay();
        });
      },
      dispose: function () {
        disposed = true;
        window.removeEventListener("storage", onStorage);
      }
    };
  }

  window.GBJukeboxLibrary = { create: create };
})(window);
