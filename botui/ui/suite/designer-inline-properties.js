(function () {
  "use strict";

  var S = window.GBDesignerState;

  function t(key, fallback, params) {
    var text = window.gbT ? window.gbT(key, fallback) : fallback;
    Object.keys(params || {}).forEach(function (name) {
      text = text.split("{" + name + "}").join(String(params[name]));
    });
    return text;
  }

  function install() {
    var base = window.updatePropertiesPanel;
    if (typeof base !== "function" || base.__gbGeometryWrapped) return;
    var wrapped = function () {
      base();
      var guide = window.GBDesignerGuides;
      var node = guide ? S.nodes.get(guide.primary()) : null;
      var content = document.getElementById("properties-content");
      if (!content || !node) return;
      var box = guide.measure(node);
      var group = document.createElement("div");
      group.className = "property-group";
      group.innerHTML = '<div class="property-group-title">' + t("designer-geometry", "Geometry") + '</div>'
        + '<div class="property-field property-field-grid">'
        + '<label class="property-label">X<input type="number" class="property-input" data-geo="x" value="' + Math.round(box.x) + '"></label>'
        + '<label class="property-label">Y<input type="number" class="property-input" data-geo="y" value="' + Math.round(box.y) + '"></label>'
        + '<label class="property-label">W<input type="number" class="property-input" data-geo="w" min="40" value="' + Math.round(box.w) + '"></label>'
        + '<label class="property-label">H<input type="number" class="property-input" data-geo="h" min="30" value="' + Math.round(box.h) + '"></label>'
        + '</div>'
        + '<label class="property-lock"><input type="checkbox" data-geo="locked"' + (node.locked ? " checked" : "") + '> '
        + t("designer-lock", "Lock position") + '</label>';
      content.appendChild(group);
      group.querySelectorAll("[data-geo]").forEach(function (input) {
        input.addEventListener("change", function () {
          var current = S.nodes.get(guide.primary());
          if (!current) return;
          var key = input.getAttribute("data-geo");
          if (key === "locked") current.locked = input.checked;
          else if (key === "w" || key === "h") {
            current[key] = Math.max(key === "w" ? 40 : 30, parseInt(input.value, 10) || 0);
            var sizeEl = guide.nodeEl(current.id);
            if (sizeEl) sizeEl.style[key === "w" ? "width" : "height"] = current[key] + "px";
          } else current[key] = parseInt(input.value, 10) || 0;
          var el = guide.nodeEl(current.id);
          if (el && key !== "w" && key !== "h") {
            el.style.left = current.x + "px";
            el.style.top = current.y + "px";
          }
          updateConnections();
          saveToHistory();
          guide.renderHierarchy();
        });
      });
    };
    wrapped.__gbGeometryWrapped = true;
    window.updatePropertiesPanel = wrapped;
  }

  function nudge(dx, dy) {
    var ids = S.selectedNodes ? Array.from(S.selectedNodes) : [];
    if (!ids.length) return;
    var moved = false;
    ids.forEach(function (id) {
      var node = S.nodes.get(id);
      if (!node || node.locked) return;
      node.x += dx;
      node.y += dy;
      var el = window.GBDesignerGuides.nodeEl(id);
      if (el) {
        el.style.left = node.x + "px";
        el.style.top = node.y + "px";
      }
      moved = true;
    });
    var status = document.getElementById("save-status");
    if (!moved) {
      if (status) status.textContent = t("designer-locked", "Locked elements cannot be moved");
      return;
    }
    updateConnections();
    saveToHistory();
    updatePropertiesPanel();
    window.GBDesignerGuides.renderHierarchy();
  }

  install();
  if (window.GBDesignerGuides) window.GBDesignerGuides.nudge = nudge;
})();
