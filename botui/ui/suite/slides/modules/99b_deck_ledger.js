"use strict";

// #4194 — explicit dirty-property ledger and save/export destination status.
// Keeps a snapshot of the deck model loaded from the server, diffs it by slide
// part and stable source element id, and renders destination, last successful
// revision and outstanding changes beside the deck header. Export headers are
// mapped to affected slides and human-readable features before a lossy copy is
// downloaded.
(function (window) {
  if (!window || !window.document) return;
  var doc = window.document;

  var state = window.__gbSlidesLedgerState = window.__gbSlidesLedgerState || {
    deckId: "",
    baseline: null,
    current: null,
    baselineRevision: null,
    lastRevision: null,
    modelSaved: false,
    modelPending: false,
    exportState: "",
    exportDetail: "",
    exportWarnings: [],
    lastExportRevision: null,
    exportFailed: false,
    flushPending: false,
    lastSaveReceipt: null,
    fetchedAt: 0,
    applying: false
  };
  if (state.flushPending === undefined) state.flushPending = false;

  function tr(key, fallback, params) {
    var text = typeof window.gbT === "function" ? window.gbT(key, fallback, params) : fallback;
    if (text === null || text === undefined || text === key) text = fallback || key;
    if (params) {
      Object.keys(params).forEach(function (name) {
        text = String(text).split("{" + name + "}").join(String(params[name]));
      });
    }
    return text;
  }

  function validDeckId() {
    var id = "";
    try {
      if (typeof window.getSlidesPresentationId === "function") id = window.getSlidesPresentationId();
    } catch (_) { id = ""; }
    if (!id) id = window.__SLIDES_PRESENTATION_ID || "";
    id = String(id || "");
    return id && id !== "current" && id !== "new" ? id : "";
  }

  function clone(value) {
    if (value === undefined) return null;
    return JSON.parse(JSON.stringify(value));
  }

  function authHeaders(extra) {
    var headers = Object.assign({ Accept: "application/json" }, extra || {});
    var security = window.GBSecurity;
    if (security && typeof security.buildAuthHeaders === "function") {
      headers = security.buildAuthHeaders(headers);
    }
    if (!headers["X-CSRF-Token"] && !headers["x-csrf-token"]) {
      var match = String(doc.cookie || "").match(/(?:^|;\s*)csrf_token=([^;]+)/);
      if (match) headers["X-CSRF-Token"] = decodeURIComponent(match[1]);
    }
    return headers;
  }

  function headerValue(headers, name) {
    if (!headers) return "";
    if (typeof headers.get === "function") return headers.get(name) || "";
    var wanted = String(name).toLowerCase();
    var keys = Object.keys(headers);
    for (var i = 0; i < keys.length; i += 1) {
      if (String(keys[i]).toLowerCase() === wanted) return headers[keys[i]] || "";
    }
    return "";
  }

  function canonical(value) {
    if (value === null || value === undefined) return "";
    if (typeof value === "string") {
      var text = value.trim();
      if (/^#[0-9a-f]{3,8}$/i.test(text)) return text.toLowerCase();
      if (/^\d{1,3}$/.test(text)) return text;
      return text;
    }
    if (typeof value === "number") {
      return isFinite(value) ? String(Math.round(value * 1000) / 1000) : String(value);
    }
    try { return JSON.stringify(value); } catch (_) { return String(value); }
  }

  var ELEMENT_FIELDS = [
    "element_type", "x", "y", "width", "height", "rotation", "locked",
    "z_index", "animations"
  ];
  var STYLE_FIELDS = [
    "fill", "stroke", "stroke_width", "opacity", "shadow", "font_family",
    "font_size", "font_weight", "font_style", "text_align", "vertical_align",
    "color", "line_height", "border_radius"
  ];

  function elementProps(before, after) {
    var changed = [];
    if (!before || !after) return changed;
    ELEMENT_FIELDS.forEach(function (field) {
      if (canonical(before[field]) !== canonical(after[field])) changed.push(field);
    });
    var beforeStyle = before.style || {};
    var afterStyle = after.style || {};
    STYLE_FIELDS.forEach(function (field) {
      if (canonical(beforeStyle[field]) !== canonical(afterStyle[field])) changed.push("style." + field);
    });
    var beforeContent = before.content || {};
    var afterContent = after.content || {};
    ["text", "html", "src", "shape_type", "crop", "chart_data", "table_data"].forEach(function (field) {
      if (canonical(beforeContent[field]) !== canonical(afterContent[field])) {
        changed.push("content." + field);
      }
    });
    return changed;
  }

  function slideKeyFor(index, slide) {
    try {
      var canvas = doc.getElementById("slide-canvas");
      if (canvas && String(canvas.dataset.slideId) === String(index) && canvas.dataset.slideKey) {
        return canvas.dataset.slideKey;
      }
      var thumbs = doc.querySelectorAll(".sl-thumb");
      for (var i = 0; i < thumbs.length; i += 1) {
        if (String(thumbs[i].dataset.index) === String(index) && thumbs[i].dataset.slideKey) {
          return thumbs[i].dataset.slideKey;
        }
      }
    } catch (_) { /* fall through */ }
    return "slide-" + (index + 1);
  }

  function diffDecks(baseline, current) {
    var out = [];
    var baseSlides = (baseline && baseline.slides) || [];
    var curSlides = (current && current.slides) || [];
    var maxSlides = Math.max(baseSlides.length, curSlides.length);
    for (var si = 0; si < maxSlides; si += 1) {
      var beforeSlide = baseSlides[si] || { elements: [] };
      var afterSlide = curSlides[si] || { elements: [] };
      var key = slideKeyFor(si, afterSlide);
      ["layout", "notes", "transition"].forEach(function (field) {
        if (canonical(beforeSlide[field]) !== canonical(afterSlide[field])) {
          out.push({
            slideIndex: si, slideKey: key, elementId: "slide", elementType: "slide",
            change: "changed", props: [field]
          });
        }
      });
      if (canonical(beforeSlide.background) !== canonical(afterSlide.background)) {
        out.push({
          slideIndex: si, slideKey: key, elementId: "slide", elementType: "background",
          change: "changed", props: ["background"]
        });
      }
      var beforeEls = {};
      (beforeSlide.elements || []).forEach(function (element) { beforeEls[element.id] = element; });
      var afterEls = {};
      (afterSlide.elements || []).forEach(function (element) { afterEls[element.id] = element; });
      Object.keys(afterEls).forEach(function (id) {
        var before = beforeEls[id];
        var after = afterEls[id];
        if (!before) {
          out.push({
            slideIndex: si, slideKey: key, elementId: id,
            elementType: after.element_type || "element", change: "added", props: ["new"]
          });
          return;
        }
        var props = elementProps(before, after);
        if (props.length) {
          out.push({
            slideIndex: si, slideKey: key, elementId: id,
            elementType: after.element_type || before.element_type || "element",
            change: "changed", props: props
          });
        }
      });
      Object.keys(beforeEls).forEach(function (id) {
        if (!afterEls[id]) {
          out.push({
            slideIndex: si, slideKey: key, elementId: id,
            elementType: beforeEls[id].element_type || "element", change: "removed", props: ["removed"]
          });
        }
      });
    }
    return out;
  }

  function dirty() {
    if (!state.baseline || !state.current) return [];
    return diffDecks(state.baseline, state.current);
  }

  function refresh() {
    var deckId = validDeckId();
    if (!deckId) {
      state.deckId = "";
      state.baseline = null;
      state.current = null;
      render();
      return Promise.resolve(null);
    }
    if (state.applying) {
      state.pendingRefresh = true;
      return Promise.resolve(null);
    }
    state.applying = true;
    return window.fetch("/api/slides/load?id=" + encodeURIComponent(deckId), {
      credentials: "same-origin",
      headers: authHeaders()
    }).then(function (response) {
      if (!response.ok) throw new Error("HTTP " + response.status);
      return response.json();
    }).then(function (deck) {
      if (validDeckId() !== deckId) return null;
      if (state.deckId !== deckId || !state.baseline) {
        state.deckId = deckId;
        state.baseline = clone(deck);
        state.baselineRevision = deck && deck.updated_at ? deck.updated_at : null;
      }
      state.current = clone(deck);
      state.lastRevision = deck && deck.updated_at ? deck.updated_at : state.lastRevision;
      if (typeof window.gbSlidesDeckMeta === "function") {
        var meta = window.gbSlidesDeckMeta();
        if (meta && (!meta.id || meta.id === deckId)) {
          var revision = window.GBSlidesClose &&
            typeof window.GBSlidesClose.revisionOf === "function"
            ? window.GBSlidesClose.revisionOf(deck)
            : null;
          if (revision !== null && revision !== undefined) meta.revision = revision;
        }
      }
      state.fetchedAt = Date.now();
      render();
      return deck;
    }).catch(function () {
      render();
      return null;
    }).then(function (result) {
      state.applying = false;
      if (state.pendingRefresh) {
        state.pendingRefresh = false;
        scheduleRefresh(20);
      }
      return result;
    });
  }

  var refreshTimer = null;
  function scheduleRefresh(delay) {
    if (refreshTimer) window.clearTimeout(refreshTimer);
    refreshTimer = window.setTimeout(function () {
      refreshTimer = null;
      refresh();
    }, delay === undefined ? 120 : delay);
  }

  function formatRevision(value) {
    if (!value) return tr("slides-ledger-revision-none", "not saved yet");
    var date = new Date(value);
    if (isNaN(date.getTime())) return String(value);
    return date.toISOString();
  }

  function destinationText() {
    var meta = (typeof window.gbSlidesDeckMeta === "function" && window.gbSlidesDeckMeta()) || {};
    var target = meta.saveTarget || {};
    var path = target.path || target.bucket || "";
    if (!path) return tr("slides-ledger-destination-none", "Not saved to a destination yet");
    return (target.bucket && target.bucket !== path ? target.bucket + "/" : "") + path;
  }

  function exportStatusText() {
    if (state.exportFailed || state.exportState === "failed") {
      return tr("slides-ledger-export-failed", "Export failed — the deck is unchanged");
    }
    if (state.exportState === "write-failed") {
      return tr("slides-ledger-write-failed",
        "PPTX original not updated ({reason}) — the editor model is saved and changes are kept", {
          reason: state.exportDetail || "write failed"
        });
    }
    if (state.exportState === "preserved") {
      return tr("slides-ledger-export-preserved", "PPTX original preserved (nothing needed rewriting)");
    }
    if (state.exportState === "regenerated") {
      return tr("slides-ledger-export-copy", "New PPTX copy generated from the editor model — the named original is not updated");
    }
    if (state.exportState === "local-copy") {
      return tr("slides-ledger-export-local", "New copy chosen — saved separately from the named deck");
    }
    if (state.exportState === "updated") {
      return tr("slides-ledger-export-updated", "Original updated");
    }
    if (state.exportState === "model-only") {
      return tr("slides-ledger-export-model-only", "Model saved only — no source PPTX package was updated");
    }
    return tr("slides-ledger-export-never", "No PPTX export in this session yet");
  }

  function propLabel(prop) {
    var labels = {
      rotation: "rotation", x: "position x", y: "position y", width: "width", height: "height",
      "style.fill": "fill", "style.color": "text colour", "style.font_weight": "font weight",
      "style.font_style": "font style", "style.text_align": "text alignment",
      "style.font_size": "font size", "style.font_family": "font family",
      "content.text": "text", "content.src": "media source", "content.chart_data": "chart data",
      "content.table_data": "table data", "content.shape_type": "shape type",
      "content.crop": "image crop", notes: "notes", background: "background",
      layout: "layout", transition: "transition", removed: "removed", new: "added"
    };
    return labels[prop] || prop.replace(/^style\./, "").replace(/^content\./, "");
  }

  function featureLabel(code) {
    var labels = {
      shape_rotation_unsupported: "Shape rotation",
      picture_transform_unsupported: "Picture move / resize / replace",
      element_removed: "Removed picture / chart / object",
      element_added: "Added object",
      shape_fill_unsupported: "Shape fill / colour",
      shape_stroke_unsupported: "Shape outline",
      shape_geometry_unsupported: "Shape geometry",
      run_formatting_unsupported: "Text run formatting",
      paragraph_unanchored: "Paragraph formatting",
      paragraph_insert_unanchored: "Added paragraph",
      native_graph_incomplete: "Native chart / table content",
      media_added_unsupported: "Added media",
      media_replaced_unsupported: "Replaced media",
      notes_unanchored: "Speaker notes"
    };
    return labels[code] || String(code || tr("slides-ledger-feature", "unsupported change")).replace(/_/g, " ");
  }

  function matchingDirty(code) {
    var list = dirty();
    var match = function (entry) {
      var type = String(entry.elementType || "").toLowerCase();
      var props = entry.props || [];
      switch (code) {
        case "shape_rotation_unsupported":
          return type !== "image" && props.indexOf("rotation") >= 0;
        case "picture_transform_unsupported":
          return type === "image" && props.some(function (p) {
            return p === "x" || p === "y" || p === "width" || p === "height" ||
              p === "rotation" || p === "content.src" || p === "content.crop";
          });
        case "element_removed":
          return entry.change === "removed";
        case "element_added":
          return entry.change === "added";
        case "shape_fill_unsupported":
          return props.indexOf("style.fill") >= 0 || props.indexOf("style.color") >= 0;
        case "run_formatting_unsupported":
        case "paragraph_unanchored":
        case "paragraph_insert_unanchored":
          return props.indexOf("content.text") >= 0;
        case "media_added_unsupported":
          return entry.change === "added" && (type === "image" || type === "video");
        case "media_replaced_unsupported":
          return type === "image" && props.indexOf("content.src") >= 0;
        case "notes_unanchored":
          return props.indexOf("notes") >= 0;
        default:
          return true;
      }
    };
    var selected = list.filter(match);
    return selected.length ? selected : list;
  }

  function warningDetails(codes) {
    var codeList = String(codes || "").split(",").map(function (code) {
      return code.trim();
    }).filter(Boolean);
    var lines = [];
    var seen = {};
    var slides = {};
    if (!codeList.length) {
      var all = dirty();
      all.forEach(function (entry) {
        slides[entry.slideIndex + 1] = true;
        var key = "slide:" + entry.slideIndex + ":" + entry.elementId;
        if (!seen[key]) {
          seen[key] = true;
          lines.push({
            slide: entry.slideIndex + 1,
            slideKey: entry.slideKey,
            elementId: entry.elementId,
            features: entry.props.map(propLabel)
          });
        }
      });
      return { codes: [], lines: lines, slides: Object.keys(slides).map(Number), text: lines.map(function (line) {
        return tr("slides-ledger-warning-line", "Slide {slide} ({element}): {features}", {
          slide: line.slide, element: line.elementId, features: line.features.join(", ")
        });
      }).join("; ") };
    }
    codeList.forEach(function (code) {
      var entries = matchingDirty(code);
      var slidesForCode = [];
      entries.forEach(function (entry) {
        var slideNo = entry.slideIndex + 1;
        if (slidesForCode.indexOf(slideNo) < 0) slidesForCode.push(slideNo);
        slides[slideNo] = true;
        var key = code + ":" + slideNo;
        if (!seen[key]) {
          seen[key] = true;
          lines.push({
            code: code,
            feature: featureLabel(code),
            slide: slideNo,
            slideKey: entry.slideKey,
            elementId: entry.elementId,
            props: (entry.props || []).map(propLabel)
          });
        }
      });
      if (!slidesForCode.length) {
        var key = code + ":unknown";
        if (!seen[key]) {
          seen[key] = true;
          lines.push({ code: code, feature: featureLabel(code), slide: null });
        }
      }
    });
    var text = lines.map(function (line) {
      var feature = line.feature + (line.code ? " (" + line.code + ")" : "");
      if (line.slide) {
        return tr("slides-ledger-warning-code-line",
          "Slide {slide} · {element} · {features}", {
            slide: line.slide,
            element: line.elementId || tr("slides-ledger-slide-level", "slide"),
            features: feature
          });
      }
      return feature;
    }).join("; ");
    return {
      codes: codeList,
      lines: lines,
      slides: Object.keys(slides).map(Number),
      text: text
    };
  }

  function markExported(headers) {
    var fidelity = headerValue(headers, "x-gb-pptx-fidelity") || "preserved";
    var reason = headerValue(headers, "x-gb-pptx-fidelity-reason") || "";
    var codes = headerValue(headers, "x-gb-pptx-warning-codes") || "none";
    state.exportFailed = false;
    state.exportWarnings = codes && codes !== "none" ? codes.split(",") : [];
    state.exportDetail = reason || "";
    state.exportState = fidelity === "preserved" ? "preserved" : "regenerated";
    state.lastExportRevision = state.lastRevision;
    if (state.current) state.baseline = clone(state.current);
    render();
  }

  function markExportFailed(error, headers) {
    state.exportFailed = true;
    state.exportState = "failed";
    state.flushPending = false;
    state.exportDetail = error && error.message ? error.message : "";
    if (headers) {
      var fidelity = headerValue(headers, "x-gb-pptx-fidelity") || "";
      if (fidelity) state.exportState = fidelity;
    }
    render();
  }

  function markFlushPending(value) {
    state.flushPending = value !== false;
    render();
  }

  function applySaveReceipt(body) {
    if (!body) return;
    state.lastSaveReceipt = body;
    if (body.model_revision) state.lastRevision = body.model_revision;
    var writeBack = body.write_back;
    if (writeBack) {
      if (writeBack.state === "ok") {
        state.exportFailed = false;
        state.exportState = writeBack.in_place ? "updated" : "local-copy";
        state.exportDetail = writeBack.path || writeBack.reason || "";
      } else {
        state.exportFailed = false;
        state.exportState = writeBack.state === "not_written" ? "write-failed" : "regenerated";
        state.exportDetail = writeBack.reason || writeBack.state || "";
      }
      return;
    }
    var fidelity = body.fidelity ? String(body.fidelity) : "";
    if (!fidelity) return;
    var target = body.target || {};
    state.exportDetail = body.reason || body.code || target.path || "";
    if (fidelity === "not_written") {
      state.exportFailed = false;
      state.exportState = "write-failed";
    } else if (fidelity === "model_only") {
      state.exportFailed = false;
      state.exportState = "model-only";
    } else if (target && target.in_place) {
      state.exportFailed = false;
      state.exportState = "updated";
    } else if (target && (target.path || target.bucket)) {
      state.exportFailed = false;
      state.exportState = "local-copy";
    } else if (fidelity === "preserved") {
      state.exportFailed = false;
      state.exportState = "preserved";
    } else if (fidelity === "regenerated" || fidelity === "regenerated+theme") {
      state.exportFailed = false;
      state.exportState = "regenerated";
    }
  }

  function statusClass(value) {
    return value ? "is-active" : "";
  }

  function render() {
    var host = doc.querySelector(".sl-view-header");
    if (!host) return;
    var stale = doc.querySelectorAll("[data-slides-ledger]");
    for (var si = 0; si < stale.length; si += 1) {
      if (stale[si].parentNode !== host && stale[si].parentNode && stale[si].parentNode.removeChild) {
        stale[si].parentNode.removeChild(stale[si]);
      }
    }
    var node = host.querySelector("[data-slides-ledger]");
    if (!node) {
      node = doc.createElement("div");
      node.className = "sl-deck-ledger";
      node.setAttribute("data-slides-ledger", "1");
      node.setAttribute("role", "status");
      node.setAttribute("aria-live", "polite");
      var stateNode = host.querySelector(".sl-deck-state") || host.querySelector(".sl-deck-warning");
      if (stateNode && stateNode.parentNode) {
        stateNode.parentNode.insertBefore(node, stateNode.nextSibling);
      } else {
        host.appendChild(node);
      }
    }
    var list = dirty();
    var meta = (typeof window.gbSlidesDeckMeta === "function" && window.gbSlidesDeckMeta()) || {};
    var saveState = doc.getElementById("slidesSaveState");
    var saveLabel = saveState ? String(saveState.getAttribute("data-state") || saveState.innerText || "").trim().toLowerCase() : "";
    if (state.flushPending) {
      state.modelSaved = false;
    } else if (state.modelPending) {
      state.modelSaved = false;
    } else if (state.lastRevision && (saveLabel === "saved" || saveLabel === "drive" || state.modelSaved || state.current)) {
      state.modelSaved = true;
    } else if (saveLabel === "failed" || saveLabel === "local") {
      state.modelSaved = false;
    }
    node.innerHTML = "";
    var lines = [];
    lines.push({ cls: "sl-ledger-destination", text: tr("slides-ledger-destination", "Destination: {path}", {
      path: destinationText()
    }) });
    lines.push({ cls: "sl-ledger-revision", text: tr("slides-ledger-revision",
      "Last successful model revision: {revision}", { revision: formatRevision(state.lastRevision) }) });
    lines.push({ cls: "sl-ledger-save-state", text: tr("slides-ledger-model-state",
      "Model: {model} · PPTX: {pptx}", {
        model: state.flushPending ? tr("slides-ledger-model-flushing", "saving pending changes…") :
          (state.modelSaved ? tr("slides-ledger-model-saved", "saved") :
            tr("slides-ledger-model-pending", "pending / not saved")),
        pptx: exportStatusText()
      }) });
    lines.push({ cls: "sl-ledger-outstanding", text: tr("slides-ledger-outstanding",
      "Outstanding changes: {count}", { count: list.length }) });
    lines.forEach(function (line) {
      var div = doc.createElement("div");
      div.className = "sl-ledger-line " + line.cls;
      div.textContent = line.text;
      node.appendChild(div);
    });
    if (list.length) {
      var ul = doc.createElement("ul");
      ul.className = "sl-ledger-list";
      list.forEach(function (entry) {
        var li = doc.createElement("li");
        li.setAttribute("data-slide", String(entry.slideIndex + 1));
        li.setAttribute("data-slide-key", entry.slideKey || "");
        li.setAttribute("data-element-id", entry.elementId);
        li.textContent = tr("slides-ledger-entry",
          "Slide {slide} ({part}) · {type} {id}: {props}", {
            slide: entry.slideIndex + 1,
            part: entry.slideKey,
            type: entry.elementType,
            id: entry.elementId,
            props: (entry.props || []).map(propLabel).join(", ")
          });
        ul.appendChild(li);
      });
      node.appendChild(ul);
    } else {
      var ok = doc.createElement("div");
      ok.className = "sl-ledger-clean";
      ok.textContent = tr("slides-ledger-clean", "No outstanding changes — the deck matches the last saved snapshot.");
      node.appendChild(ok);
    }
    node.setAttribute("data-outstanding", String(list.length));
    node.setAttribute("data-last-revision", state.lastRevision ? String(state.lastRevision) : "");
    node.setAttribute("data-export-state", state.exportState || "none");
  }

  function interceptFetch() {
    if (typeof window.fetch !== "function" || window.__gbSlidesLedgerFetchWrapped) return;
    window.__gbSlidesLedgerFetchWrapped = true;
    var nativeFetch = window.fetch;
    window.fetch = function (input, init) {
      var url = typeof input === "string" ? input : (input && input.url) || "";
      var method = String((init && init.method) || "GET").toUpperCase();
      var isMutation = /\/api\/slides\/(element|slides?\/|theme|presentation|save|import|delete)/.test(url) &&
        method !== "GET";
      var isExport = /\/api\/slides\/export(?:[?/]|$)/.test(url);
      var isSave = /\/api\/slides\/save(?:[?/]|$)/.test(url);
      if (isMutation && !isExport) {
        state.modelPending = true;
        state.exportFailed = false;
      }
      var result = nativeFetch.apply(window, arguments);
      if ((isMutation || isExport) && result && typeof result.then === "function") {
        result.then(function (response) {
          if (isExport) {
            if (!response.ok) {
              state.exportFailed = true;
              state.exportState = "failed";
            }
          } else if (isMutation) {
            state.modelPending = false;
            if (response && response.ok) state.modelSaved = true;
            if (isSave && response && typeof response.clone === "function") {
              response.clone().json().then(function (body) {
                applySaveReceipt(body);
                render();
              }).catch(function () {});
            }
            scheduleRefresh(80);
          }
        }, function () {
          if (isMutation) state.modelPending = false;
          if (isExport) { state.exportFailed = true; state.exportState = "failed"; }
          render();
        });
      }
      return result;
    };
  }

  function bindEvents() {
    doc.addEventListener("htmx:afterSwap", function () { scheduleRefresh(30); });
    doc.addEventListener("gb:slides-deck-open", function () {
      state.deckId = "";
      state.baseline = null;
      state.current = null;
      state.exportFailed = false;
      state.exportState = "";
      scheduleRefresh(30);
    });
    doc.addEventListener("htmx:afterRequest", function (event) {
      var detail = event && event.detail || {};
      var path = detail.path || (detail.pathInfo && detail.pathInfo.requestPath) || "";
      if (/\/api\/slides\/save/.test(String(path))) {
        state.modelSaved = !!detail.successful;
        scheduleRefresh(60);
      }
    });
  }

  function boot() {
    interceptFetch();
    bindEvents();
    // Bind to the page's deck once it is open; the header is re-rendered on
    // fragment swaps, so the render call recreates the ledger there.
    if (doc.readyState === "loading") {
      doc.addEventListener("DOMContentLoaded", function () { scheduleRefresh(50); });
    } else {
      scheduleRefresh(50);
    }
    var observer = null;
    if (typeof window.MutationObserver === "function") {
      observer = new window.MutationObserver(function () {
        if (doc.querySelector(".sl-view-header") && !doc.querySelector("[data-slides-ledger]")) {
          render();
        }
      });
      observer.observe(doc.body || doc.documentElement, { childList: true, subtree: true });
    }
    if (typeof window.setInterval === "function") {
      window.setInterval(function () {
        if (!doc.querySelector("[data-slides-ledger]")) render();
      }, 1200);
    }
  }

  window.GBSlidesLedger = {
    refresh: refresh,
    scheduleRefresh: scheduleRefresh,
    dirty: dirty,
    state: state,
    destinationText: destinationText,
    warningDetails: warningDetails,
    markExported: markExported,
    markExportFailed: markExportFailed,
    markFlushPending: markFlushPending,
    applySaveReceipt: applySaveReceipt,
    render: render
  };
  window.GBSlidesExportWarningDetails = function (codes) {
    try {
      return warningDetails(codes);
    } catch (_) {
      return { codes: [], lines: [], slides: [], text: "" };
    }
  };
  window.GBSlidesMarkExported = function (headers) {
    try { markExported(headers); } catch (_) { /* optional */ }
  };

  boot();
})(typeof window !== "undefined" ? window : null);
