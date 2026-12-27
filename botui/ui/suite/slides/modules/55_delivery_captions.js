"use strict";
(function (window) {
  var D = window.GBSlidesDelivery;
  var OVERLAY_ID = "sd-caption-overlay";

  function state() { return D.load().captions; }
  function isOn() { return !!state().on; }

  function safeColor(value, fallback) {
    return /^(#[0-9a-f]{3,8}|rgba?\([0-9.,\s%]+\))$/i.test(String(value || "")) ? value : fallback;
  }
  function tokenPair() {
    var T = window.GBIdentityTokens;
    var ink = T && T.color ? T.color("ink") : "";
    var surface = T && T.color ? T.color("surface") : "";
    return { ink: ink, surface: surface };
  }
  function style() {
    var stored = state().style || {};
    var size = parseInt(stored.size, 10);
    return {
      color: safeColor(stored.color, tokenPair().surface),
      background: safeColor(stored.background, tokenPair().ink),
      size: Math.max(10, Math.min(48, isFinite(size) ? size : 20))
    };
  }
  function apply() {
    var on = isOn();
    var overlay = document.getElementById(OVERLAY_ID);
    if (!on) {
      if (overlay && overlay.parentNode) overlay.parentNode.removeChild(overlay);
      return false;
    }
    if (!overlay) {
      overlay = document.createElement("div");
      overlay.id = OVERLAY_ID;
      overlay.className = "sd-caption-overlay";
      var cue = document.createElement("span");
      cue.className = "stm-transcript-cue sd-caption-cue";
      cue.textContent = "";
      overlay.appendChild(cue);
      document.body.appendChild(overlay);
    }
    var css = style();
    overlay.style.color = css.color;
    overlay.style.background = css.background;
    overlay.style.fontSize = css.size + "px";
    if (D.console) D.console.render();
    return true;
  }
  function toggle() {
    var next = !isOn();
    D.patch(function (data) { data.captions.on = next; });
    apply();
    document.querySelectorAll(".sd-scene-viewport video,.sd-scene-viewport audio").forEach(function (node) { node.dispatchEvent(new Event("captionschange")); });
    D.status(next ? "slides-delivery-captions-on" : "slides-delivery-captions-off",
      next ? "Captions on" : "Captions off");
    return next;
  }
  function setStyle(patch) {
    D.patch(function (data) {
      data.captions.style = Object.assign(data.captions.style || {}, patch || {});
    });
    apply();
    return style();
  }

  function open() {
    var dialog = D.openDialog({
      titleKey: "slides-delivery-captions-title",
      titleFallback: "Captions",
      onBuild: function (api) {
        api.body.appendChild(D.localNote());
        api.body.appendChild(D.el("p", "sd-hint", "slides-delivery-captions-note",
          "Speech recognition is not available in this local preview."));
        var toggleButton = D.button("slides-delivery-captions-toggle", "Show captions", function () {
          toggle();
          D.labelled(toggleButton, "data-i18n", isOn()
            ? "slides-delivery-captions-on" : "slides-delivery-captions-toggle",
            isOn() ? "Captions on" : "Show captions");
          D.labelled(previewLabel, "data-i18n", isOn()
            ? "slides-delivery-captions-preview" : "slides-delivery-captions-off",
            isOn() ? "Caption preview" : "Captions off");
        }, "primary");
        api.body.appendChild(toggleButton);
        D.labelled(toggleButton, "data-i18n", isOn()
          ? "slides-delivery-captions-on" : "slides-delivery-captions-toggle",
          isOn() ? "Captions on" : "Show captions");

        var controls = D.el("div", "sd-caption-controls");
        var colorField = D.field("slides-delivery-captions-color", "Text colour", style().color);
        colorField.controlNode.type = "color";
        var backgroundField = D.field("slides-delivery-captions-background", "Background", style().background);
        backgroundField.controlNode.type = "color";
        var sizeField = D.field("slides-delivery-captions-size", "Size", style().size);
        sizeField.controlNode.type = "number";
        sizeField.controlNode.min = "10";
        sizeField.controlNode.max = "48";
        [colorField, backgroundField, sizeField].forEach(function (field) {
          field.controlNode.addEventListener("change", function () {
            setStyle({
              color: colorField.controlNode.value,
              background: backgroundField.controlNode.value,
              size: sizeField.controlNode.value
            });
            api.setStatus("slides-delivery-captions-saved", "Caption style saved locally");
          });
          controls.appendChild(field);
        });
        api.body.appendChild(controls);

        var previewLabel = D.el("h3", "sd-subhead", "slides-delivery-captions-preview", "Caption preview");
        api.body.appendChild(previewLabel);
        if (!isOn()) D.labelled(previewLabel, "data-i18n", "slides-delivery-captions-off", "Captions off");
        var sample = D.el("div", "sd-caption-sample stm-transcript-cue", "slides-delivery-captions-sample",
          "Caption text appears here during a local preview.");
        var css = style();
        sample.style.color = css.color;
        sample.style.background = css.background;
        sample.style.fontSize = css.size + "px";
        api.body.appendChild(sample);
        api.addButton("slides-delivery-close", "Close", function () { api.close(); });
      }
    });
    return dialog;
  }

  D.captions = {
    state: state,
    style: style,
    isOn: isOn,
    toggle: toggle,
    setStyle: setStyle,
    apply: apply,
    open: open,
    renderMedia: renderMedia
  };

  // Thumbnail scenes omit media. Load it for the actual audience slide even
  // when the editor has not yet fetched that slide's media overlay.
  function renderMedia(scene, info) {
    var STM = window.SlidesTableMedia;
    if (!STM || !info.deck || info.deck === "current" || info.deck === "new" ||
        (window.gbSlidesDeckIsLocal && window.gbSlidesDeckIsLocal())) return;
    function current() {
      return scene.isConnected && info.deck === D.deck() && String(info.revision) === D.revision();
    }
    var cloned = scene.querySelector(".stm-media-layer");
    if (cloned) cloned.remove();
    STM.getJson("/api/slides/media/list?presentation_id=" + encodeURIComponent(info.deck) +
      "&slide_index=" + encodeURIComponent(info.index)).then(function (data) {
      if (!current() || !data || !Array.isArray(data.media)) return;
      var layer = document.createElement("div");
      layer.className = "stm-media-layer";
      data.media.forEach(function (item) {
        if (item.media_type !== "video" && item.media_type !== "audio" && item.media_type !== "image") return;
        var frame = document.createElement("div");
        frame.className = "stm-media-frame";
        frame.style.left = item.x + "px";
        frame.style.top = item.y + "px";
        frame.style.width = item.width + "px";
        frame.style.height = item.height + "px";
        var node = document.createElement(item.media_type === "image" ? "img" : item.media_type);
        node.className = "stm-media-node";
        node.style.pointerEvents = "auto";
        if (item.media_type !== "image") {
          node.controls = item.controls !== false;
          node.preload = "metadata";
          node.muted = item.muted !== false;
          if (item.poster && item.media_type === "video") node.poster = item.poster;
        }
        node.src = item.src;
        frame.appendChild(node);
        layer.appendChild(frame);
        if (item.captions) STM.bindCaptions(node, item, { current: current, revision: data.updated_at });
      });
      scene.appendChild(layer);
    }).catch(function () {
      if (current()) STM.status("slides-delivery-static-fallback", "Media could not be loaded.");
    });
  }
})(window);
