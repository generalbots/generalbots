/* #4061 — counting panel: editable markers over the delivery photo.
 *
 * Rows and overlay markers share one selection, every control has a keyboard
 * path (add at centre, nudge with arrows, accept/reject/undo/zoom keys) and the
 * marker buttons are 44 px touch targets. Selecting a row highlights its marker
 * and the reverse. The panel never writes inventory or submits an order.
 */
(function (global) {
  "use strict";

  var api = global.GBVisionCount || (global.GBVisionCount = {});
  var STATE = api.STATE;

  function t(key, fallback, params) {
    var text;
    try {
      text = global.gbT ? global.gbT(key, fallback, params) : fallback;
    } catch (error) {
      text = fallback;
    }
    if (text == null || text === "") text = fallback;
    Object.keys(params || {}).forEach(function (name) {
      text = text.split("{" + name + "}").join(String(params[name]));
    });
    return text;
  }

  function stateLabel(state) {
    if (state === STATE.accepted) return t("vision-count-state-accepted", "Accepted");
    if (state === STATE.rejected) return t("vision-count-state-rejected", "Rejected");
    return t("vision-count-state-suggested", "Unreviewed");
  }

  function originLabel(origin) {
    return origin === api.ORIGIN.suggested
      ? t("vision-count-origin-suggested", "Suggested")
      : t("vision-count-origin-manual", "Added by you");
  }

  function markerLabel(index, marker) {
    return t("vision-count-marker", "Marker {index}", { index: index + 1 }) + " · " +
      stateLabel(marker.state) + " · " + originLabel(marker.origin);
  }

  function isDuplicate(session, id) {
    var summary = api.counts(session);
    var wanted = String(id);
    return summary.duplicates.concat(summary.suggestedDuplicates).some(function (ids) {
      return ids.some(function (entry) { return String(entry) === wanted; });
    });
  }

  function styleFor(marker) {
    return "left:" + (marker.x * 100).toFixed(2) + "%;top:" + (marker.y * 100).toFixed(2) + "%";
  }

  function renderCounts(session) {
    var summary = api.counts(session);
    var proposed = summary.proposed == null
      ? t("vision-count-detector-none", "Unavailable")
      : String(summary.proposed);
    var difference = summary.difference == null
      ? t("vision-count-not-available", "n/a")
      : (summary.difference > 0 ? "+" : "") + summary.difference;
    var cells = [
      [t("vision-count-proposed", "Unreviewed suggestions"), proposed, "proposed"],
      [t("vision-count-accepted", "Reviewed markers"), String(summary.accepted), "accepted"],
      [t("vision-count-expected", "Expected quantity"),
        summary.expected == null ? t("vision-count-not-set", "Not set") : String(summary.expected), "expected"],
      [t("vision-count-difference", "Difference"), difference, "difference"]
    ];
    return '<div class="vision-count-counts">' + cells.map(function (cell) {
      return '<div class="vision-count-count"><span class="vision-count-count-label">' + api.esc(cell[0]) +
        '</span><strong data-count="' + cell[2] + '">' + api.esc(cell[1]) + "</strong></div>";
    }).join("") + "</div>";
  }

  function renderOverlay(session) {
    if (!session.markers.length) {
      return '<p class="vision-count-empty">' + api.esc(t("vision-count-empty", "No markers yet.")) + "</p>";
    }
    return session.markers.map(function (marker, index) {
      var selected = String(marker.id) === String(session.selectedId);
      var duplicate = isDuplicate(session, marker.id);
      var classes = "vision-count-marker state-" + api.esc(marker.state) + (selected ? " selected" : "") +
        (duplicate ? " duplicate" : "");
      return '<button type="button" class="' + classes + '" data-marker-id="' + api.esc(marker.id) +
        '" style="' + styleFor(marker) + '" aria-pressed="' + (selected ? "true" : "false") +
        '" aria-label="' + api.esc(markerLabel(index, marker) + (duplicate
          ? " · " + t("vision-count-duplicate", "Duplicate") : "")) + '"' +
        (session.annotationsVisible ? "" : " hidden") + ">" +
        '<span class="vision-count-dot" aria-hidden="true"></span></button>';
    }).join("");
  }

  function renderList(session) {
    if (!session.markers.length) {
      return '<p class="vision-count-empty">' + api.esc(t("vision-count-empty", "No markers yet.")) + "</p>";
    }
    var rows = session.markers.map(function (marker, index) {
      var selected = String(marker.id) === String(session.selectedId);
      var duplicate = isDuplicate(session, marker.id);
      return '<li><button type="button" class="vision-count-row' + (selected ? " selected" : "") +
        '" data-marker-id="' + api.esc(marker.id) + '" aria-pressed="' + (selected ? "true" : "false") +
        '"' + (selected ? ' aria-current="true"' : "") + ">" +
        '<span class="vision-count-row-index">' + api.esc("#" + (index + 1)) + "</span>" +
        '<span class="vision-count-row-state state-' + api.esc(marker.state) + '">' +
        api.esc(stateLabel(marker.state)) + "</span>" +
        '<span class="vision-count-row-origin">' + api.esc(originLabel(marker.origin)) + "</span>" +
        (duplicate ? '<span class="vision-count-row-duplicate">' +
          api.esc(t("vision-count-duplicate", "Duplicate")) + "</span>" : "") + "</button></li>";
    });
    return '<ul class="vision-count-list" aria-label="' +
      api.esc(t("vision-count-list", "Markers")) + '">' + rows.join("") + "</ul>";
  }

  function renderToolbar(session) {
    var summary = api.counts(session);
    var hasSelection = Boolean(api.findMarker(session, session.selectedId));
    var button = function (action, key, fallback, disabled) {
      return '<button type="button" class="btn btn-sm vision-count-action" data-count-action="' + action +
        '"' + (disabled ? " disabled" : "") + ">" + api.esc(t(key, fallback)) + "</button>";
    };
    return '<div class="vision-count-toolbar" role="toolbar" aria-label="' +
      api.esc(t("vision-count-title", "Count items")) + '">' +
      button("add", "vision-count-add", "Add marker", false) +
      button("accept", "vision-count-accept", "Accept", !hasSelection) +
      button("reject", "vision-count-reject", "Reject", !hasSelection) +
      button("remove", "vision-count-remove", "Remove", !hasSelection) +
      button("accept-all", "vision-count-accept-all", "Accept all suggestions", summary.suggested === 0) +
      button("undo", "vision-count-undo", "Undo", !session.history.length) +
      button("redo", "vision-count-redo", "Redo", !session.redo.length) +
      '<label class="vision-count-expected"><span>' + api.esc(t("vision-count-expected", "Expected quantity")) +
      '</span><input type="number" min="0" step="1" inputmode="numeric" data-count-expected value="' +
      (session.expectedQuantity == null ? "" : session.expectedQuantity) + '"></label>' +
      '<button type="button" class="btn btn-sm vision-count-action" data-count-action="toggle">' +
      api.esc(session.annotationsVisible
        ? t("vision-count-hide", "Hide marks") : t("vision-count-show", "Show marks")) + "</button>" +
      button("zoom-in", "vision-count-zoom-in", "Zoom in", false) +
      button("zoom-out", "vision-count-zoom-out", "Zoom out", false) +
      button("zoom-reset", "vision-count-zoom-reset", "Reset view", false) +
      button("pan-left", "vision-count-pan-left", "Pan left", false) +
      button("pan-right", "vision-count-pan-right", "Pan right", false) +
      button("pan-up", "vision-count-pan-up", "Pan up", false) +
      button("pan-down", "vision-count-pan-down", "Pan down", false) +
      button("copy", "vision-count-copy", "Copy reviewed count", false) +
      "</div>";
  }

  function renderPanel(session, options) {
    var settings = options || {};
    var image = settings.imageUrl
      ? '<img class="vision-count-image" src="' + api.esc(settings.imageUrl) + '" alt="' +
        api.esc(t("vision-count-image-alt", "Delivery photo")) + '">'
      : '<div class="vision-count-image-empty">' +
        api.esc(t("vision-count-no-image", "Choose a delivery photo to start counting.")) + "</div>";
    var layerStyle = "transform:translate(" + session.panX + "px," + session.panY +
      "px) scale(" + session.zoom + ") rotate(" + session.rotation + "deg)";
    return '<section class="vision-count-panel" data-gb-vision-count aria-labelledby="visionCountTitle">' +
      '<div class="vision-count-header"><h3 id="visionCountTitle">' +
      api.esc(t("vision-count-title", "Count items")) + '</h3><p class="vision-count-hint">' +
      api.esc(t("vision-count-hint", "Mark each carton once. Review suggested markers before trusting the count.")) +
      "</p></div>" + renderToolbar(session) +
      '<p class="vision-count-live" role="status" aria-live="polite" data-count-summary>' +
      api.esc(api.summaryText(session)) + "</p>" +
      '<div class="vision-count-body"><div class="vision-count-stage" tabindex="0" role="group" aria-label="' +
      api.esc(t("vision-count-region", "Photo with markers")) + '"><div class="vision-count-frame">' +
      '<div class="vision-count-layer" style="' + layerStyle + '">' + image +
      '<div class="vision-count-overlay">' + renderOverlay(session) + "</div></div></div></div>" +
      '<div class="vision-count-side">' + renderCounts(session) + renderList(session) + "</div></div>" +
      "</section>";
  }

  function copyReceipt(session) {
    var text = api.receipt(session);
    if (global.navigator && global.navigator.clipboard &&
        typeof global.navigator.clipboard.writeText === "function") {
      return global.navigator.clipboard.writeText(text);
    }
    return Promise.reject(new Error(t("vision-count-copy-failed", "Could not copy the count")));
  }

  function mount(root, session, options) {
    if (!root || !session) return null;
    var settings = options || {};
    var rerender = function () { root.innerHTML = renderPanel(session, settings); };
    rerender();
    root.addEventListener("click", function (event) {
      var target = event.target;
      var marker = target.closest && target.closest("[data-marker-id]");
      if (marker) {
        api.select(session, marker.getAttribute("data-marker-id"));
        rerender();
        return;
      }
      var action = target.closest && target.closest("[data-count-action]");
      if (!action) return;
      var name = action.getAttribute("data-count-action");
      var selected = session.selectedId;
      if (name === "add") api.addAtCenter(session);
      else if (name === "accept") api.accept(session, selected);
      else if (name === "reject") api.reject(session, selected);
      else if (name === "remove") api.removeMarker(session, selected);
      else if (name === "accept-all") api.acceptPending(session);
      else if (name === "undo") api.undo(session);
      else if (name === "redo") api.redo(session);
      else if (name === "toggle") api.toggleAnnotations(session);
      else if (name === "zoom-in") api.zoomIn(session);
      else if (name === "zoom-out") api.zoomOut(session);
      else if (name === "zoom-reset") api.resetView(session);
      else if (name === "pan-left") api.panBy(session, -30, 0);
      else if (name === "pan-right") api.panBy(session, 30, 0);
      else if (name === "pan-up") api.panBy(session, 0, -30);
      else if (name === "pan-down") api.panBy(session, 0, 30);
      else if (name === "copy") {
        copyReceipt(session).catch(function () {
          var live = root.querySelector("[data-count-summary]");
          if (live) live.textContent = t("vision-count-copy-failed", "Could not copy the count");
        });
        return;
      }
      rerender();
    });
    root.addEventListener("change", function (event) {
      if (!event.target.matches || !event.target.matches("[data-count-expected]")) return;
      api.setExpected(session, event.target.value);
      rerender();
    });
    root.addEventListener("keydown", function (event) {
      if (event.target.matches && event.target.matches("[data-count-expected]")) return;
      var step = event.shiftKey ? 0.02 : 0.005;
      var selected = session.selectedId;
      var handled = true;
      switch (event.key) {
        case "ArrowLeft":
          if (selected && !event.shiftKey) api.nudge(session, selected, -step, 0);
          else api.panBy(session, 20, 0);
          break;
        case "ArrowRight":
          if (selected && !event.shiftKey) api.nudge(session, selected, step, 0);
          else api.panBy(session, -20, 0);
          break;
        case "ArrowUp":
          if (selected && !event.shiftKey) api.nudge(session, selected, 0, -step);
          else api.panBy(session, 0, 20);
          break;
        case "ArrowDown":
          if (selected && !event.shiftKey) api.nudge(session, selected, 0, step);
          else api.panBy(session, 0, -20);
          break;
        case "Delete":
        case "Backspace": api.removeMarker(session, selected); break;
        case "a":
        case "A": api.accept(session, selected); break;
        case "r":
        case "R": api.reject(session, selected); break;
        case "u":
        case "U": api.undo(session); break;
        case "+":
        case "=": api.zoomIn(session); break;
        case "-": api.zoomOut(session); break;
        case "0": api.resetView(session); break;
        default: handled = false;
      }
      if (!handled) return;
      event.preventDefault();
      rerender();
    });
    return session;
  }

  function ensureStyles(doc) {
    if (!doc || !doc.head || doc.getElementById("visionCountStyles")) return;
    var link = doc.createElement("link");
    link.id = "visionCountStyles";
    link.rel = "stylesheet";
    link.href = "/suite/vision/vision-count.css?v=1";
    doc.head.appendChild(link);
  }

  function open(options) {
    var settings = options || {};
    var doc = settings.document || global.document;
    if (!doc || !doc.createElement) return null;
    ensureStyles(doc);
    var scope = settings.root || doc.querySelector('[data-gb-app="vision"] .content') ||
      doc.querySelector('[data-gb-app="vision"]');
    if (!scope) return null;
    var host = scope.querySelector(".vision-count-host");
    if (!host) {
      host = doc.createElement("div");
      host.className = "vision-count-host";
      scope.appendChild(host);
    }
    var preview = doc.getElementById("previewImage");
    var meta = doc.getElementById("previewMeta");
    var metaParts = meta && meta.textContent ? String(meta.textContent).split(" · ") : [];
    var session = api.createSession({
      sourceId: settings.sourceId || metaParts[1] || "vision-upload",
      expectedQuantity: settings.expectedQuantity,
      detectionAvailable: settings.detectionAvailable === true,
      suggestions: settings.suggestions || settings.record
    });
    mount(host, session, { imageUrl: settings.imageUrl || (preview && preview.src) || "" });
    return session;
  }

  function install(scope) {
    var doc = scope || global.document;
    if (!doc || !doc.querySelector || !doc.createElement) return false;
    if (doc.querySelector("[data-vision-count-open]")) return true;
    var actions = doc.querySelector('[data-gb-app="vision"] .vision-start-actions');
    if (!actions) return false;
    var appRoot = (actions.closest && actions.closest('[data-gb-app="vision"]')) || doc;
    var button = doc.createElement("button");
    button.type = "button";
    button.className = "btn";
    button.setAttribute("data-vision-count-open", "1");
    button.setAttribute("data-i18n", "vision-count-open");
    button.textContent = t("vision-count-open", "Count items");
    button.addEventListener("click", function () {
      open({ document: doc, root: appRoot.querySelector(".content") || appRoot });
    });
    actions.appendChild(button);
    return true;
  }

  api.styleFor = styleFor;
  api.renderPanel = renderPanel;
  api.renderCounts = renderCounts;
  api.renderOverlay = renderOverlay;
  api.renderList = renderList;
  api.mount = mount;
  api.install = install;
  api.open = open;
  api.copyReceipt = copyReceipt;

  if (global.document && typeof global.document.querySelector === "function") install(global.document);
})(window);
