(function () {
  "use strict";

  var C = window.GBDesignerCore;
  var G = window.GBDesignerGraph;
  if (!C || !G) return;

  var t = C.t;
  var el = C.el;
  var setStatus = C.setStatus;
  var setHiddenValue = C.setHiddenValue;
  var currentDialogId = C.currentDialogId;
  var currentName = C.currentName;
  var safeFileName = C.safeFileName;
  var snapshot = C.snapshot;
  var generateBasCode = C.generateBasCode;
  var showValidation = C.showValidation;
  var applyDocument = C.applyDocument;
  var requestJson = C.requestJson;
  var postJson = C.postJson;
  var GRAPH_ENDPOINT = C.graphEndpoint;
  var FILES_ENDPOINT = "/api/ui/designer/files?format=json";
  var selectedEntry = null;
  var filesCache = null;

  function fileItem(kind, label, meta, attrs) {
    var item = document.createElement("div");
    item.className = "file-item";
    item.setAttribute("role", "button");
    item.setAttribute("tabindex", "0");
    Object.keys(attrs || {}).forEach(function (name) {
      item.dataset[name] = attrs[name] || "";
    });
    item.dataset.kind = kind;
    var info = document.createElement("div");
    info.className = "file-info";
    var name = document.createElement("span");
    name.className = "file-name";
    name.textContent = label;
    var sub = document.createElement("span");
    sub.className = "file-time";
    sub.textContent = meta || "";
    info.appendChild(name);
    info.appendChild(sub);
    item.appendChild(info);
    item.addEventListener("click", function () {
      selectedEntry = {
        kind: kind,
        id: item.dataset.id || "",
        path: item.dataset.path || "",
        template: item.dataset.template || "",
        bucket: item.dataset.bucket || "",
        name: label
      };
      Array.prototype.forEach.call(document.querySelectorAll("#file-list-content .file-item"), function (row) {
        row.classList.remove("selected");
      });
      item.classList.add("selected");
      setHiddenValue("selected-file", selectedEntry.id || selectedEntry.path || selectedEntry.template);
    });
    item.addEventListener("dblclick", function () { openSelectedFile(); });
    return item;
  }

  function renderFiles(data) {
    var host = el("file-list-content");
    if (!host) return;
    host.innerHTML = "";
    filesCache = data || {};
    var templates = filesCache.templates || [];
    var scripts = filesCache.scripts || [];
    var dialogs = filesCache.dialogs || [];
    var total = templates.length + scripts.length + dialogs.length;
    if (!total) {
      var empty = document.createElement("div");
      empty.className = "empty-state";
      empty.textContent = t("designer-files-empty", "No dialogs yet. Create a new dialog or load sample data.");
      host.appendChild(empty);
      return;
    }
    function addSection(titleKey, titleFallback, rows) {
      if (!rows.length) return;
      var heading = document.createElement("div");
      heading.className = "file-section-title";
      heading.textContent = t(titleKey, titleFallback);
      host.appendChild(heading);
      rows.forEach(function (item) { host.appendChild(item); });
    }
    addSection("designer-files-templates", "Templates", templates.map(function (template) {
      return fileItem("template", template.name, template.description, { template: template.key });
    }));
    addSection("designer-files-dialogs", "Saved dialogs", dialogs.map(function (dialog) {
      return fileItem("dialog", dialog.name, dialog.updated_at || "", { id: dialog.id, path: dialog.id });
    }));
    addSection("designer-files-drive", "Scripts in bot folder", scripts.map(function (script) {
      return fileItem("drive", script.name, ".gbdialog", { path: script.path, bucket: script.bucket });
    }));
  }

  function openFileDialog() {
    if (typeof window.showModal === "function") window.showModal("open-modal");
    var host = el("file-list-content");
    if (host) host.textContent = t("designer-files-loading", "Loading dialogs…");
    selectedEntry = null;
    fetch(FILES_ENDPOINT, { credentials: "same-origin", headers: { "Accept": "application/json" } })
      .then(function (response) {
        if (!response.ok) throw new Error("files");
        return response.json();
      })
      .then(renderFiles)
      .catch(function () {
        if (!host) return;
        host.innerHTML = "";
        var error = document.createElement("div");
        error.className = "empty-state";
        error.textContent = t("designer-files-error", "Could not load the dialog list.");
        host.appendChild(error);
      });
  }

  function openSelectedFile() {
    if (!selectedEntry) {
      var selected = document.querySelector("#file-list-content .file-item.selected");
      if (selected && selected.dataset) {
        selectedEntry = {
          kind: selected.dataset.kind || "",
          id: selected.dataset.id || "",
          path: selected.dataset.path || "",
          template: selected.dataset.template || "",
          bucket: selected.dataset.bucket || ""
        };
      }
    }
    if (!selectedEntry) return;
    var params = new URLSearchParams();
    if (selectedEntry.template) params.set("template", selectedEntry.template);
    else if (selectedEntry.id) params.set("id", selectedEntry.id);
    else if (selectedEntry.path) {
      params.set("path", selectedEntry.path);
      if (selectedEntry.bucket) params.set("bucket", selectedEntry.bucket);
    } else return;
    requestJson(GRAPH_ENDPOINT + "?" + params.toString())
      .then(function (result) {
        if (!result.ok) throw new Error(result.body.error_code || "open_failed");
        applyDocument(result.body);
        if (typeof window.hideModal === "function") window.hideModal("open-modal");
        setStatus(t("designer-open-success", "Opened {name}", { name: result.body.name || "" }));
      })
      .catch(function () {
        setStatus(t("designer-open-failed", "Could not open the dialog."), true);
      });
  }

  function deployFlow() {
    var graph = snapshot();
    var content = generateBasCode(graph);
    return postJson("/api/ui/designer/deploy", {
      id: currentDialogId() || undefined,
      name: graph.name,
      content: content,
      nodes: graph.nodes,
      connections: graph.connections,
      path: window.GBDesignerState && window.GBDesignerState.driveSource ? window.GBDesignerState.driveSource.path : undefined
    }).then(function (result) {
      if (result.ok) {
        setHiddenValue("dialog-id", result.body.id || currentDialogId());
        setHiddenValue("dialog-name", result.body.name || graph.name);
        setHiddenValue("current-filename", safeFileName(result.body.name || graph.name));
        var fileName = el("file-name");
        if (fileName) fileName.textContent = safeFileName(result.body.name || graph.name);
        if (result.body.validation) showValidation(result.body.validation);
        setStatus(t("designer-deploy-success", "Deployed to {path}", { path: result.body.path || "" }));
        return result.body;
      }
      if (result.body && result.body.validation) showValidation(result.body.validation);
      if (result.body && result.body.error_code === "validation_failed") {
        setStatus(t("designer-deploy-invalid", "Fix validation errors before deploying"), true);
      } else if (result.body && result.body.error_code === "forbidden") {
        setStatus(t("designer-deploy-forbidden", "Deployment path is not allowed"), true);
      } else if (result.body && result.body.error_code === "drive_unavailable") {
        setStatus(t("designer-deploy-drive-unavailable", "Bot storage is unavailable"), true);
      } else {
        setStatus(t("designer-deploy-failed", "Deploy failed"), true);
      }
      return null;
    }).catch(function () {
      setStatus(t("designer-deploy-failed", "Deploy failed"), true);
      return null;
    });
  }

  function loadFixture() {
    return postJson("/api/ui/designer/fixture", {}).then(function (result) {
      if (result.ok) {
        setStatus(t("designer-fixture-ready", "Sample dialog loaded"));
        if (typeof window.showModal === "function" && el("open-modal") && el("open-modal").classList.contains("visible")) {
          openFileDialog();
        }
        return result.body;
      }
      if (result.status === 403) {
        setStatus(t("designer-fixture-forbidden", "Sample data is only available in the sample workspace"), true);
      } else {
        setStatus(t("designer-fixture-failed", "Could not load sample data"), true);
      }
      return null;
    }).catch(function () {
      setStatus(t("designer-fixture-failed", "Could not load sample data"), true);
      return null;
    });
  }

  function ensureHistoryPanel() {
    var panel = el("versions-panel");
    if (panel) return panel;
    panel = document.createElement("div");
    panel.id = "versions-panel";
    panel.className = "magic-panel";
    var header = document.createElement("div");
    header.className = "magic-header";
    var title = document.createElement("span");
    title.textContent = t("designer-history-title", "Version history");
    var close = document.createElement("button");
    close.type = "button";
    close.className = "magic-close";
    close.setAttribute("aria-label", t("action-close", "Close"));
    close.textContent = "×";
    close.addEventListener("click", hideVersionsPanel);
    header.appendChild(title);
    header.appendChild(close);
    var content = document.createElement("div");
    content.id = "versions-content";
    content.setAttribute("role", "status");
    content.setAttribute("aria-live", "polite");
    content.style.padding = "12px";
    content.style.maxHeight = "400px";
    content.style.overflowY = "auto";
    panel.appendChild(header);
    panel.appendChild(content);
    document.body.appendChild(panel);
    return panel;
  }

  function showVersionsPanel() {
    var panel = ensureHistoryPanel();
    panel.classList.add("visible");
    loadHistory();
  }

  function hideVersionsPanel() {
    var panel = el("versions-panel");
    if (panel) panel.classList.remove("visible");
  }

  function historyLabel(item, index, total) {
    var label = t("designer-history-version", "Version {n}", { n: total - index });
    if (item.deployed_path) label += " · " + t("designer-history-deployed", "Deployed");
    else label += " · " + t("designer-history-saved", "Saved");
    if (index === 0) label += " · " + t("designer-history-current", "Current");
    return label;
  }

  function loadHistory() {
    var content = el("versions-content");
    if (!content) return;
    content.textContent = t("designer-history-loading", "Loading history…");
    var dialogId = currentDialogId();
    var path = window.GBDesignerState && window.GBDesignerState.driveSource ? window.GBDesignerState.driveSource.path : "";
    if (!dialogId && !path) {
      content.textContent = t("designer-history-empty", "No history yet. Save the dialog to create a version.");
      return;
    }
    var params = new URLSearchParams();
    if (dialogId) params.set("id", dialogId);
    else params.set("path", path);
    requestJson("/api/ui/designer/history?" + params.toString())
      .then(function (result) {
        if (!result.ok) throw new Error(result.body.error_code || "history");
        var items = result.body.items || [];
        content.innerHTML = "";
        if (!items.length) {
          content.textContent = t("designer-history-empty", "No history yet. Save the dialog to create a version.");
          return;
        }
        items.forEach(function (item, index) {
          var row = document.createElement("button");
          row.type = "button";
          row.className = "file-item";
          row.style.width = "100%";
          row.style.textAlign = "left";
          var info = document.createElement("div");
          info.className = "file-info";
          var name = document.createElement("span");
          name.className = "file-name";
          name.textContent = historyLabel(item, index, items.length);
          var meta = document.createElement("span");
          meta.className = "file-time";
          meta.textContent = item.created_at || item.preview || "";
          info.appendChild(name);
          info.appendChild(meta);
          row.appendChild(info);
          row.addEventListener("click", function () { restoreVersion(item.id); });
          content.appendChild(row);
        });
      })
      .catch(function () {
        content.textContent = t("designer-history-error", "Could not load history.");
      });
  }

  function restoreVersion(changeId) {
    var confirmText = t("designer-history-restore-confirm", "Restore this version? Current unsaved changes will be lost.");
    var run = function () {
      return postJson("/api/ui/designer/history/restore", {
        change_id: changeId,
        dialog_id: currentDialogId() || undefined
      }).then(function (result) {
        if (!result.ok) throw new Error(result.body.error_code || "restore");
        applyDocument(result.body);
        setStatus(t("designer-history-restored", "Version restored"));
        hideVersionsPanel();
      }).catch(function () {
        setStatus(t("designer-history-restore-failed", "Could not restore version"), true);
      });
    };
    if (window.GBModal && typeof window.GBModal.confirm === "function") {
      window.GBModal.confirm(confirmText, run);
    } else if (window.confirm && window.confirm(confirmText)) {
      run();
    }
  }

  Object.assign(G, {
    openFileDialog: openFileDialog,
    openSelectedFile: openSelectedFile,
    deployFlow: deployFlow,
    loadFixture: loadFixture,
    showVersionsPanel: showVersionsPanel,
    hideVersionsPanel: hideVersionsPanel,
    loadHistory: loadHistory,
    restoreVersion: restoreVersion
  });

  window.openDesignerFiles = openFileDialog;
  window.openSelectedFile = openSelectedFile;
  window.selectDesignerFile = function (node) {
    selectedEntry = {
      kind: node.dataset.template ? "template" : (node.dataset.path && node.dataset.path.indexOf(".gbdialog/") !== -1 ? "drive" : "dialog"),
      id: node.dataset.id || "",
      path: node.dataset.path || "",
      template: node.dataset.template || "",
      bucket: node.dataset.bucket || ""
    };
    Array.prototype.forEach.call(document.querySelectorAll("#file-list-content .file-item"), function (row) {
      row.classList.remove("selected");
    });
    node.classList.add("selected");
    setHiddenValue("selected-file", selectedEntry.id || selectedEntry.path || selectedEntry.template);
  };
  window.deployFlow = deployFlow;
  window.showVersionsPanel = showVersionsPanel;
  window.restoreVersion = restoreVersion;
  window.openDesignerFixture = loadFixture;
  window.GBDesignerFiles = { open: openFileDialog, render: renderFiles, cache: function () { return filesCache; } };
})();
