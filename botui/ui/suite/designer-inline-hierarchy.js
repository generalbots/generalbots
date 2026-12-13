(function () {
  "use strict";

  var S = window.GBDesignerState;
  if (!S) return;

  function t(key, fallback) {
    return window.gbT ? window.gbT(key, fallback) : fallback;
  }

  function selectedIds() {
    return S.selectedNodes ? Array.from(S.selectedNodes) : [];
  }

  function syncToolbar() {
    var toolbar = document.getElementById("designer-align-toolbar");
    if (!toolbar) return;
    var active = selectedIds().length >= 2;
    toolbar.setAttribute("data-active", active ? "true" : "false");
    Array.prototype.forEach.call(toolbar.querySelectorAll(".designer-align-btn"), function (button) {
      button.disabled = !active;
      button.setAttribute("aria-disabled", active ? "false" : "true");
    });
  }

  function render() {
    var list = document.getElementById("designer-hierarchy");
    if (!list) return;
    syncToolbar();
    var nodes = Array.from(S.nodes.values()).sort(function (a, b) {
      return (a.y - b.y) || (a.x - b.x) || a.id.localeCompare(b.id);
    });
    list.innerHTML = "";
    if (!nodes.length) {
      var empty = document.createElement("p");
      empty.className = "designer-hierarchy-empty";
      empty.textContent = t("designer-hierarchy-empty", "No components yet");
      list.appendChild(empty);
      return;
    }
    nodes.forEach(function (node) {
      var selected = selectedIds().indexOf(node.id) !== -1;
      var row = document.createElement("button");
      row.type = "button";
      row.className = "designer-hierarchy-row" + (selected ? " is-selected" : "");
      row.setAttribute("data-node-id", node.id);
      row.setAttribute("aria-pressed", selected ? "true" : "false");
      row.innerHTML = '<span class="designer-hierarchy-type"></span><span class="designer-hierarchy-id"></span><span class="designer-hierarchy-lock" aria-hidden="true"></span>';
      row.querySelector(".designer-hierarchy-type").textContent = node.type;
      row.querySelector(".designer-hierarchy-id").textContent = node.id;
      row.querySelector(".designer-hierarchy-lock").textContent = node.locked ? "🔒" : "";
      row.addEventListener("click", function (event) {
        if (typeof window.selectNode === "function") window.selectNode(node.id, event.ctrlKey || event.metaKey || event.shiftKey);
      });
      list.appendChild(row);
    });
  }

  window.GBDesignerHierarchy = { render: render, syncToolbar: syncToolbar };
})();
