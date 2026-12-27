"use strict";
(function (window) {
  var root = (function (el) {
    return (el && el.closest &&
      (el.closest('[data-app-id], [data-gb-window-app], [id^="window-body-"], .gb-app'))) || document;
  })(document.currentScript);
  var currentId = "";
  var selectedVersion = "";
  var currentVersions = [];

  function t(key, fallback, params) {
    return typeof window.gbT === "function" ? window.gbT(key, fallback, params) : fallback;
  }

  function q(id) {
    if (root && root !== document && root.querySelector) {
      if (root.id === id) return root;
      return root.querySelector("#" + id);
    }
    return document.getElementById ? document.getElementById(id) : null;
  }

  function owns(target) {
    return !root || root === document || !root.contains || root.contains(target);
  }

  function noteId() {
    var app = q("paper-app");
    return app ? app.getAttribute("data-note-id") || "" : "";
  }

  function setStatus(message) {
    var node = q("paper-history-status");
    if (node) node.textContent = message || "";
  }

  function setRestoreEnabled(on) {
    var button = q("paper-history-restore");
    if (button) button.disabled = !on;
  }

  function formatDate(value) {
    if (!value) return "";
    var date = new Date(value);
    if (isNaN(date.getTime())) return String(value);
    try {
      return date.toLocaleString([], {
        year: "numeric", month: "short", day: "2-digit", hour: "2-digit", minute: "2-digit",
      });
    } catch (error) {
      return date.toISOString();
    }
  }

  function renderVersions(versions) {
    var list = q("paper-history-list");
    if (!list) return;
    list.textContent = "";
    if (!versions || !versions.length) {
      var empty = document.createElement("p");
      empty.className = "paper-history-empty";
      empty.setAttribute("role", "status");
      empty.textContent = t("paper-history-empty", "No saved versions yet. Save the document to create one.");
      list.appendChild(empty);
      return;
    }
    versions.forEach(function (version) {
      var button = document.createElement("button");
      button.type = "button";
      button.className = "paper-history-item";
      button.setAttribute("role", "listitem");
      button.setAttribute("data-version", version.version);
      var time = document.createElement("span");
      time.className = "paper-history-item-time";
      time.textContent = formatDate(version.saved_at);
      var meta = document.createElement("span");
      meta.className = "paper-history-item-meta";
      meta.textContent = t("paper-history-words", "{count} words", { count: version.word_count || 0 });
      var preview = document.createElement("span");
      preview.className = "paper-history-item-preview";
      preview.textContent = version.preview || version.title || "";
      button.appendChild(time);
      button.appendChild(meta);
      button.appendChild(preview);
      button.addEventListener("click", function () {
        selectVersion(version.version);
      });
      list.appendChild(button);
    });
  }

  function markSelected(version) {
    var list = q("paper-history-list");
    if (!list || !list.querySelectorAll) return;
    list.querySelectorAll(".paper-history-item").forEach(function (item) {
      item.classList.toggle("is-active", item.getAttribute("data-version") === version);
    });
  }

  function selectVersion(version) {
    selectedVersion = version;
    markSelected(version);
    setRestoreEnabled(false);
    var preview = q("paper-history-preview");
    if (preview) {
        preview.removeAttribute("data-i18n");
        preview.textContent = t("paper-history-loading", "Loading version…");
    }
    fetch("/api/ui/paper/version/" + encodeURIComponent(currentId) + "/" + encodeURIComponent(version), {
      method: "GET",
      headers: { Accept: "application/json" },
      credentials: "same-origin",
    }).then(function (resp) {
      if (!resp.ok) throw new Error("HTTP " + resp.status);
      return resp.json();
    }).then(function (data) {
      if (preview) {
        preview.removeAttribute("data-i18n");
        preview.textContent = data.content || "";
      }
      setRestoreEnabled(true);
      setStatus("");
    }).catch(function (error) {
      console.warn("[paper] version preview failed:", error);
      if (preview) preview.textContent = t("paper-history-preview-empty", "Select a version to preview it.");
      setStatus(t("paper-history-load-failed", "Could not load version history."));
    });
  }

  function loadHistory() {
    currentId = noteId();
    selectedVersion = "";
    setRestoreEnabled(false);
    var preview = q("paper-history-preview");
    if (preview) {
        preview.removeAttribute("data-i18n");
        preview.textContent = t("paper-history-preview-empty", "Select a version to preview it.");
    }
    var list = q("paper-history-list");
    if (list) list.textContent = "";
    setStatus("");
    if (!currentId) {
      setStatus(t("paper-history-save-first", "Save the document before viewing its version history."));
      return;
    }
    fetch("/api/ui/paper/history/" + encodeURIComponent(currentId), {
      method: "GET",
      headers: { Accept: "application/json" },
      credentials: "same-origin",
    }).then(function (resp) {
      if (!resp.ok) throw new Error("HTTP " + resp.status);
      return resp.json();
    }).then(function (versions) {
      currentVersions = Array.isArray(versions) ? versions : [];
      renderVersions(currentVersions);
    }).catch(function (error) {
      console.warn("[paper] history load failed:", error);
      setStatus(t("paper-history-load-failed", "Could not load version history."));
    });
  }

  function openHistory() {
    var modal = q("history-modal");
    if (modal) modal.classList.remove("hidden");
    loadHistory();
  }

  function restoreSelected() {
    if (!currentId || !selectedVersion) return;
    var button = q("paper-history-restore");
    if (button) button.disabled = true;
    setStatus(t("paper-history-restoring", "Restoring…"));
    fetch("/api/ui/paper/restore/" + encodeURIComponent(currentId) + "/" + encodeURIComponent(selectedVersion), {
      method: "POST",
      headers: { Accept: "application/json" },
      credentials: "same-origin",
    }).then(function (resp) {
      return resp.json().catch(function () { return {}; }).then(function (data) {
        if (!resp.ok || !data.ok) {
          var key = data && data.error_key ? data.error_key : "";
          var failure = new Error(key ? t(key, data.error || t("paper-history-restore-failed", "Could not restore this version."))
            : t("paper-history-restore-failed", "Could not restore this version."));
          failure.localized = true;
          throw failure;
        }
        return data;
      });
    }).then(function (data) {
      if (window.__gbPaper && typeof window.__gbPaper.applyDocument === "function" && data.document) {
        window.__gbPaper.applyDocument(data.document);
      } else if (window.__gbPaper && typeof window.__gbPaper.openDocument === "function") {
        window.__gbPaper.openDocument(currentId);
      }
      if (window.__gbPaper && typeof window.__gbPaper.refreshList === "function") {
        window.__gbPaper.refreshList();
      }
      setStatus(t("paper-history-restored", "Version restored."));
      loadHistory();
    }).catch(function (error) {
      console.warn("[paper] restore failed:", error);
      setStatus(error && error.localized ? error.message : t("paper-history-restore-failed", "Could not restore this version."));
      setRestoreEnabled(Boolean(selectedVersion));
    });
  }

  function saveCopy() {
    var app = q("paper-app");
    var editor = q("editor-content");
    var titleNode = q("paper-title");
    var baseTitle = titleNode && titleNode.innerText ? titleNode.innerText.trim() : "";
    baseTitle = baseTitle || t("paper-untitled", "Untitled");
    var defaultTitle = t("paper-save-copy-default", "{title} copy", { title: baseTitle });
    var doSave = function (copyTitle) {
      var finalTitle = String(copyTitle || "").trim() || defaultTitle;
      var copyId = window.__gbPaper && typeof window.__gbPaper.newId === "function"
        ? window.__gbPaper.newId()
        : "note-" + Date.now().toString(36) + "-" + Math.random().toString(36).slice(2, 8);
      fetch("/api/ui/paper/save", {
        method: "POST",
        headers: { "Content-Type": "application/json", Accept: "application/json" },
        credentials: "same-origin",
        body: JSON.stringify({
          id: copyId,
          title: finalTitle,
          content: editor ? editor.innerHTML : "",
          save_as_named: true,
        }),
      }).then(function (resp) {
        if (!resp.ok) throw new Error("HTTP " + resp.status);
        return resp.json();
      }).then(function (doc) {
        if (window.__gbPaper && typeof window.__gbPaper.applyDocument === "function") {
          window.__gbPaper.applyDocument(doc);
        }
        if (window.__gbPaper && typeof window.__gbPaper.refreshList === "function") {
          window.__gbPaper.refreshList();
        }
        if (window.__gbPaper && typeof window.__gbPaper.setSaveStatus === "function") {
          window.__gbPaper.setSaveStatus("saved", t("paper-save-copy-done", "Copy saved."));
        }
      }).catch(function (error) {
        console.warn("[paper] save copy failed:", error);
        if (window.__gbPaper && typeof window.__gbPaper.setSaveStatus === "function") {
          window.__gbPaper.setSaveStatus("error", t("paper-save-copy-failed", "Could not save the copy."));
        }
      });
    };
    if (window.GBModal && typeof window.GBModal.prompt === "function") {
      window.GBModal.prompt(
        t("paper-save-copy-title", "Save a copy as"),
        defaultTitle,
        t("paper-save-copy-confirm", "Save copy"),
        doSave,
      );
    } else {
      doSave(defaultTitle);
    }
    if (app) app.setAttribute("data-paper-copy", "1");
  }

  document.addEventListener("click", function (event) {
    var target = event.target;
    if (!target || !target.closest || !owns(target)) return;
    if (target.closest("#history-btn")) {
      event.preventDefault();
      openHistory();
      return;
    }
    if (target.closest("#save-copy-btn")) {
      event.preventDefault();
      saveCopy();
      return;
    }
    if (target.closest("#paper-history-restore")) {
      event.preventDefault();
      restoreSelected();
      return;
    }
    if (target.closest("#history-modal .close-modal")) {
      var modal = q("history-modal");
      if (modal) modal.classList.add("hidden");
    }
  });

  window.__gbPaperHistory = {
    open: openHistory,
    load: loadHistory,
    restore: restoreSelected,
  };
})(window);
