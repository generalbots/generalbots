(function () {
  "use strict";

  var S = window.GBDesignerState;
  var G = window.GBDesignerGeometry;
  if (!S || !G) return;

  var MIN_W = 180;
  var MIN_H = 60;

  function t(key, fallback, params) {
    var text = window.gbT ? window.gbT(key, fallback) : fallback;
    Object.keys(params || {}).forEach(function (name) {
      text = text.split("{" + name + "}").join(String(params[name]));
    });
    return text;
  }

  function numeric(value, fallback) {
    var number = Number(value);
    return isFinite(number) ? number : fallback;
  }

  function selected() {
    return window.GBDesignerGuides ? window.GBDesignerGuides : null;
  }

  function current() {
    var guide = selected();
    return guide ? S.nodes.get(guide.primary()) : null;
  }

  function persistLayout() {
    if (window.GBDesignerChat && window.GBDesignerChat.saveLayout) window.GBDesignerChat.saveLayout();
  }

  function save(message) {
    updateConnections();
    saveToHistory();
    persistLayout();
    if (window.GBDesignerGuides) window.GBDesignerGuides.renderHierarchy();
    refresh();
    if (message) {
      var status = document.getElementById("save-status");
      if (status) status.textContent = message;
    }
  }

  function setInputValue(input, value) {
    if (!input || document.activeElement === input) return;
    input.value = String(Math.round(value));
  }

  function setDisabled(group, locked) {
    Array.prototype.forEach.call(group.querySelectorAll("[data-geo]"), function (input) {
      if (input.getAttribute("data-geo") === "locked") return;
      input.disabled = locked;
    });
  }

  function refresh() {
    var guide = selected();
    var node = current();
    if (!guide || !node) return;
    var content = document.getElementById("properties-content");
    if (!content) return;
    var box = guide.measure(node);
    setInputValue(content.querySelector('[data-geo="x"]'), box.x);
    setInputValue(content.querySelector('[data-geo="y"]'), box.y);
    setInputValue(content.querySelector('[data-geo="w"]'), box.w);
    setInputValue(content.querySelector('[data-geo="h"]'), box.h);
    var locked = content.querySelector('[data-geo="locked"]');
    if (locked && document.activeElement !== locked) locked.checked = Boolean(node.locked);
    var group = document.getElementById("designer-geometry-group");
    if (group) setDisabled(group, Boolean(node.locked));
  }

  function applySize(node, key, value) {
    if (key === "w") node.w = Math.max(MIN_W, Math.round(value));
    else node.h = Math.max(MIN_H, Math.round(value));
    var el = window.GBDesignerGuides.nodeEl(node.id);
    if (el) {
      if (key === "w") {
        el.style.width = node.w + "px";
        el.style.maxWidth = "none";
      } else {
        el.style.height = node.h + "px";
      }
    }
  }

  function applyPosition(key, value) {
    var guide = selected();
    var node = current();
    if (!guide || !node) return;
    var box = guide.measure(node);
    var delta = Math.round(value - box[key]);
    if (!delta) return;
    var ids = S.selectedNodes ? Array.from(S.selectedNodes) : [node.id];
    ids.forEach(function (id) {
      var target = S.nodes.get(id);
      if (!target || target.locked) return;
      target[key] = Math.round(target[key] + delta);
      var el = guide.nodeEl(id);
      if (!el) return;
      if (key === "x") el.style.left = target[key] + "px";
      else el.style.top = target[key] + "px";
    });
  }

  function onChange(input) {
    var node = current();
    if (!node) return;
    var key = input.getAttribute("data-geo");
    if (key === "locked") {
      node.locked = input.checked;
      save();
      return;
    }
    var value = numeric(input.value, key === "w" ? MIN_W : key === "h" ? MIN_H : 0);
    if (node.locked) {
      refresh();
      return;
    }
    if (key === "x" || key === "y") applyPosition(key, value);
    else applySize(node, key, value);
    if (key === "w" || key === "h") {
      input.value = String(Math.round(node[key]));
    } else {
      var box = selected().measure(current());
      input.value = String(Math.round(box[key]));
    }
    save();
  }

  function buildGeometry(node, box) {
    var locked = Boolean(node.locked);
    var group = document.createElement("div");
    group.className = "property-group";
    group.id = "designer-geometry-group";
    group.innerHTML = '<div class="property-group-title">' + t("designer-geometry", "Geometry") + '</div>'
      + '<div class="property-field property-field-grid">'
      + '<label class="property-label">X<input type="number" inputmode="numeric" step="1" class="property-input" data-geo="x" value="' + Math.round(box.x) + '"' + (locked ? " disabled" : "") + '></label>'
      + '<label class="property-label">Y<input type="number" inputmode="numeric" step="1" class="property-input" data-geo="y" value="' + Math.round(box.y) + '"' + (locked ? " disabled" : "") + '></label>'
      + '<label class="property-label">W<input type="number" inputmode="numeric" step="1" min="' + MIN_W + '" class="property-input" data-geo="w" value="' + Math.round(box.w) + '"' + (locked ? " disabled" : "") + '></label>'
      + '<label class="property-label">H<input type="number" inputmode="numeric" step="1" min="' + MIN_H + '" class="property-input" data-geo="h" value="' + Math.round(box.h) + '"' + (locked ? " disabled" : "") + '></label>'
      + '</div>'
      + '<label class="property-lock"><input type="checkbox" data-geo="locked"' + (locked ? " checked" : "") + '> '
      + t("designer-lock", "Lock position") + '</label>';
    Array.prototype.forEach.call(group.querySelectorAll("[data-geo]"), function (input) {
      input.addEventListener("change", function () { onChange(input); });
    });
    return group;
  }

  function install() {
    var base = window.updatePropertiesPanel;
    if (typeof base !== "function" || base.__gbGeometryWrapped) return;
    var wrapped = function () {
      base();
      var guide = selected();
      var node = current();
      var content = document.getElementById("properties-content");
      if (!guide || !node || !content) return;
      content.appendChild(buildGeometry(node, guide.measure(node)));
    };
    wrapped.__gbGeometryWrapped = true;
    window.updatePropertiesPanel = wrapped;
  }

  function nudge(dx, dy) {
    var guide = selected();
    var ids = S.selectedNodes ? Array.from(S.selectedNodes) : [];
    if (!guide || !ids.length || (!dx && !dy)) return;
    var moved = false;
    ids.forEach(function (id) {
      var node = S.nodes.get(id);
      if (!node || node.locked) return;
      var box = G.clamp({ x: node.x + dx, y: node.y + dy, w: guide.measure(node).w, h: guide.measure(node).h }, size());
      node.x = Math.round(box.x);
      node.y = Math.round(box.y);
      var el = guide.nodeEl(id);
      if (el) {
        el.style.left = node.x + "px";
        el.style.top = node.y + "px";
      }
      moved = true;
    });
    if (!moved) {
      var status = document.getElementById("save-status");
      if (status) status.textContent = t("designer-locked", "Locked elements cannot be moved");
      return;
    }
    save();
  }

  function size() {
    var inner = document.getElementById("canvas-inner");
    return { w: inner ? inner.offsetWidth : 3000, h: inner ? inner.offsetHeight : 2000 };
  }

  window.GBDesignerProperties = {
    install: install,
    refresh: refresh,
    nudge: nudge
  };

  install();
})();
