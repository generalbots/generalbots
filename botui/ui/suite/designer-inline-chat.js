(function () {
  "use strict";

  var S = window.GBDesignerState;
  var handle = null;
  var mount = null;

  function t(key, fallback, params) {
    var text = window.gbT ? window.gbT(key, fallback) : fallback;
    Object.keys(params || {}).forEach(function (name) {
      text = text.split("{" + name + "}").join(String(params[name]));
    });
    return text;
  }

  function primary() {
    return window.GBDesignerGuides ? window.GBDesignerGuides.primary() : null;
  }

  function measure(node) {
    return window.GBDesignerGuides ? window.GBDesignerGuides.measure(node) : { w: 160, h: 90 };
  }

  function previewApi() {
    var box = document.getElementById("designer-align-preview");
    function render(preview) {
      if (!box) return;
      box.innerHTML = "";
      box.hidden = !preview;
      if (!preview) return;
      var text = document.createElement("p");
      text.className = "designer-align-preview-text";
      text.textContent = preview.message || "";
      box.appendChild(text);
      if (preview.onApply) {
        var apply = document.createElement("button");
        apply.type = "button";
        apply.className = "designer-align-apply";
        apply.textContent = preview.applyLabel || t("entity-chat-apply-preview", "Apply preview");
        apply.addEventListener("click", function () { preview.onApply(); render(null); });
        box.appendChild(apply);
      }
      if (preview.onDiscard) {
        var discard = document.createElement("button");
        discard.type = "button";
        discard.className = "designer-align-discard";
        discard.textContent = t("entity-chat-discard-preview", "Discard");
        discard.addEventListener("click", function () { preview.onDiscard(); render(null); });
        box.appendChild(discard);
      }
    }
    return { showPreview: render };
  }

  function contextString() {
    var node = S.nodes.get(primary());
    if (!node) return t("designer-context-none", "No component selected");
    return t("designer-context-line", "Designer component {type} {id} at x={x}, y={y}, revision {rev}", {
      type: node.type, id: node.id, x: Math.round(node.x), y: Math.round(node.y), rev: S.historyIndex
    });
  }

  function mountChat() {
    if (!window.GBEntityChat || !window.GBEntityChat.attach) return;
    mount = document.getElementById("designer-chat-mount");
    if (!mount || mount.__gbChatBound) return;
    mount.__gbChatBound = true;
    mount.innerHTML = "";
    var wrap = document.createElement("div");
    wrap.className = "designer-chat-inline";
    var actions = document.createElement("div");
    actions.className = "designer-chat-actions";
    var suggest = document.createElement("button");
    suggest.type = "button";
    suggest.className = "designer-align-suggest";
    suggest.textContent = t("designer-suggest-alignment", "Suggest a better alignment");
    suggest.addEventListener("click", function () {
      if (window.GBDesignerGuides) window.GBDesignerGuides.suggestAlignment(previewApi());
    });
    actions.appendChild(suggest);
    var preview = document.createElement("div");
    preview.id = "designer-align-preview";
    preview.className = "designer-align-preview";
    preview.hidden = true;
    preview.setAttribute("role", "status");
    preview.setAttribute("aria-live", "polite");
    var target = document.createElement("div");
    wrap.appendChild(actions);
    wrap.appendChild(target);
    wrap.appendChild(preview);
    mount.appendChild(wrap);
    var config = {
      id: "designer",
      entity: { type: "app", id: "designer", name: "Designer" },
      question: t("designer-chat-question", "Suggest a better alignment for this component."),
      recheck: function () {
        if (!S.nodes.get(primary())) {
          return { allowed: false, message: t("designer-context-unavailable", "This component is no longer available. Select it again.") };
        }
        return { allowed: true };
      }
    };
    Object.defineProperty(config, "context", { get: contextString });
    handle = window.GBEntityChat.attach(target, config);
  }

  function updateChat() {
    if (!handle) return;
    var node = S.nodes.get(primary());
    handle.update({
      entity: { name: node ? ("Designer · " + node.type + " " + node.id) : "Designer" },
      // Keep the context getter live while toggling the selection chip.
      context: Boolean(node)
    });
  }

  function layoutKey() {
    var input = document.getElementById("current-filename");
    return "gb.designer.layout." + ((input && input.value) || "untitled");
  }

  function saveLayout() {
    var nodes = Array.from(S.nodes.values()).map(function (node) {
      var box = measure(node);
      return { type: node.type, x: node.x, y: node.y, w: box.w, h: box.h, locked: !!node.locked };
    });
    try {
      window.localStorage.setItem(layoutKey(), JSON.stringify(nodes));
    } catch (e) {
      window.gbLogError && window.gbLogError(e, "designer.saveLayout");
    }
  }

  function restoreLayout() {
    var raw = null;
    try {
      raw = window.localStorage.getItem(layoutKey());
    } catch (e) {
      raw = null;
    }
    if (!raw) return;
    var saved = null;
    try {
      saved = JSON.parse(raw);
    } catch (e) {
      return;
    }
    if (!Array.isArray(saved)) return;
    Array.from(S.nodes.values()).forEach(function (node, index) {
      var item = saved[index];
      if (!item || item.type !== node.type) return;
      node.x = Number(item.x) || 0;
      node.y = Number(item.y) || 0;
      if (item.w) node.w = Number(item.w);
      if (item.h) node.h = Number(item.h);
      node.locked = !!item.locked;
      var el = window.GBDesignerGuides.nodeEl(node.id);
      if (el) {
        el.style.left = node.x + "px";
        el.style.top = node.y + "px";
        if (node.w) el.style.width = node.w + "px";
        if (node.h) el.style.height = node.h + "px";
      }
    });
    updateConnections();
    if (window.GBDesignerGuides) window.GBDesignerGuides.renderHierarchy();
  }

  var baseSave = window.saveDesign;
  if (typeof baseSave === "function") {
    window.saveDesign = function () {
      saveLayout();
      return baseSave.apply(this, arguments);
    };
  }
  var baseParse = window.parseBasicCodeToNodes;
  if (typeof baseParse === "function") {
    window.parseBasicCodeToNodes = function () {
      var result = baseParse.apply(this, arguments);
      restoreLayout();
      return result;
    };
  }

  window.GBDesignerChat = {
    mount: mountChat,
    update: updateChat,
    preview: previewApi,
    saveLayout: saveLayout,
    restoreLayout: restoreLayout
  };

  if (document.readyState !== "loading") mountChat();
})();
