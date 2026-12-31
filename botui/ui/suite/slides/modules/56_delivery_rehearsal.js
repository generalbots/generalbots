"use strict";
(function (window) {
  var D = window.GBSlidesDelivery;
  var accumulated = 0;
  var startedAt = 0;
  var running = false;
  var lastSlide = null;
  var lastSlideKey = "";
  var lastLapAt = 0;
  var timeNode = null;
  function rehearsal() { return D.load().rehearsal; }
  function targets() { return rehearsal().targets || {}; }
  function actual() { return rehearsal().actual || {}; }
  function targetKeys() { return rehearsal().targetKeys || {}; }
  function actualKeys() { return rehearsal().actualKeys || {}; }
  function stableKeyOf(index) {
    if (typeof D.slideKey !== "function") return "";
    var key = D.slideKey(index);
    return key ? String(key) : "";
  }
  function isFallbackKey(key) {
    return !key || /^s:\d+$/.test(String(key));
  }
  function targetFor(index) {
    var data = rehearsal();
    var key = stableKeyOf(index);
    if (key && data.targetKeys && Object.prototype.hasOwnProperty.call(data.targetKeys, key)) {
      return Number(data.targetKeys[key]);
    }
    return data.targets && Object.prototype.hasOwnProperty.call(data.targets, String(index))
      ? Number(data.targets[String(index)]) : undefined;
  }
  function setTarget(index, seconds) {
    var info = typeof D.resolveSlide === "function" ? D.resolveSlide(index) : null;
    var numeric = info ? info.index : Number(index);
    if (!isFinite(numeric) || numeric < 0) numeric = 0;
    var key = info ? info.key : stableKeyOf(numeric);
    var value = Math.max(0, Math.floor(Number(seconds) || 0));
    D.patch(function (data) {
      if (!data.rehearsal.targets || typeof data.rehearsal.targets !== "object") {
        data.rehearsal.targets = {};
      }
      if (!data.rehearsal.targetKeys || typeof data.rehearsal.targetKeys !== "object") {
        data.rehearsal.targetKeys = {};
      }
      if (!isFallbackKey(key)) {
        data.rehearsal.targetKeys[key] = value;
        delete data.rehearsal.targets[numeric];
      } else {
        data.rehearsal.targets[numeric] = value;
        if (key) data.rehearsal.targetKeys[key] = value;
      }
    });
    return value;
  }
  function elapsed() {
    return accumulated + (running ? Date.now() - startedAt : 0);
  }
  function start() {
    if (running) return;
    running = true;
    startedAt = Date.now();
    if (lastSlide === null) {
      lastSlide = D.currentSlide();
      lastSlideKey = stableKeyOf(lastSlide);
      lastLapAt = Date.now();
    }
  }
  function pause() {
    if (!running) return;
    accumulated = elapsed();
    running = false;
    startedAt = 0;
  }
  function reset() {
    accumulated = 0;
    startedAt = running ? Date.now() : 0;
    lastSlide = D.currentSlide();
    lastSlideKey = stableKeyOf(lastSlide);
    lastLapAt = Date.now();
    paint();
  }
  function lap() {
    var now = Date.now();
    var current = D.currentSlide();
    if (lastSlide !== null && lastLapAt > 0) {
      var recordedSlide = lastSlide;
      var recordedKey = lastSlideKey || stableKeyOf(recordedSlide);
      var seconds = Math.max(0, Math.round((now - lastLapAt) / 1000));
      D.patch(function (data) {
        if (!data.rehearsal.actual || typeof data.rehearsal.actual !== "object") {
          data.rehearsal.actual = {};
        }
        if (!data.rehearsal.actualKeys || typeof data.rehearsal.actualKeys !== "object") {
          data.rehearsal.actualKeys = {};
        }
        if (!isFallbackKey(recordedKey)) {
          data.rehearsal.actualKeys[recordedKey] =
            (Number(data.rehearsal.actualKeys[recordedKey]) || 0) + seconds;
          delete data.rehearsal.actual[String(recordedSlide)];
        } else {
          var key = String(recordedSlide);
          data.rehearsal.actual[key] = (Number(data.rehearsal.actual[key]) || 0) + seconds;
          if (recordedKey) {
            data.rehearsal.actualKeys[recordedKey] =
              (Number(data.rehearsal.actualKeys[recordedKey]) || 0) + seconds;
          }
        }
      });
    }
    lastSlide = current;
    lastSlideKey = stableKeyOf(current);
    lastLapAt = now;
    paint();
    return now;
  }
  function rows() {
    var targetMap = targets();
    var actualMap = actual();
    var targetKeyMap = targetKeys();
    var actualKeyMap = actualKeys();
    var byIndex = {};
    var order = [];
    function ensure(index) {
      if (!byIndex[index]) {
        byIndex[index] = { target: null, actual: null };
        order.push(index);
      }
      return byIndex[index];
    }
    function applyNumeric(map, field) {
      Object.keys(map || {}).forEach(function (key) {
        var index = Number(key);
        if (!isFinite(index) || index < 0) return;
        var row = ensure(index);
        var value = Number(map[key]);
        if (isFinite(value)) row[field] = value;
      });
    }
    function applyStable(map, field) {
      Object.keys(map || {}).forEach(function (key) {
        var index = typeof D.slideIndex === "function" ? D.slideIndex(key) : -1;
        if (index < 0) {
          var fallback = /^s:(\d+)$/.exec(String(key));
          if (fallback) index = parseInt(fallback[1], 10);
        }
        if (index < 0) return;
        var row = ensure(index);
        var value = Number(map[key]);
        if (isFinite(value)) row[field] = value;
      });
    }
    applyNumeric(targetMap, "target");
    applyNumeric(actualMap, "actual");
    applyStable(targetKeyMap, "target");
    applyStable(actualKeyMap, "actual");
    order.sort(function (a, b) { return a - b; });
    return order.map(function (index) {
      var row = byIndex[index];
      var hasTarget = row.target !== null;
      var hasActual = row.actual !== null;
      var delta = hasTarget && hasActual ? row.actual - row.target : 0;
      return {
        index: index,
        target: row.target,
        actual: row.actual,
        delta: delta,
        status: !hasTarget || !hasActual ? "missing" : (delta > 0 ? "over" : (delta < 0 ? "under" : "on"))
      };
    });
  }
  function apply() {
    D.patch(function (data) { data.rehearsal.appliedAt = Date.now(); });
    D.status("slides-delivery-rehearsal-applied",
      "Timings stored locally — server timing export is not available");
    return true;
  }
  function paint() {
    if (timeNode) timeNode.textContent = D.formatTime(elapsed());
  }
  function open() {
    var dialog = D.openDialog({
      titleKey: "slides-delivery-rehearsal-title",
      titleFallback: "Rehearsal",
      onBuild: function (api) {
        api.body.appendChild(D.localNote());
        var current = D.currentSlide();
        var existingTarget = targetFor(current);
        var targetField = D.field("slides-delivery-rehearsal-target", "Target (s)",
          existingTarget === undefined ? "" : existingTarget);
        targetField.controlNode.type = "number";
        targetField.controlNode.min = "0";
        D.labelled(targetField.controlNode, "data-i18n-placeholder",
          "slides-delivery-rehearsal-target-placeholder", "60");
        api.body.appendChild(targetField);
        api.addButton("slides-delivery-rehearsal-save", "Save target", function () {
          setTarget(current, targetField.controlNode.value);
          api.setStatus("slides-delivery-saved", "Saved locally");
          renderRows();
        }, "primary");
        var timer = D.el("div", "sd-rehearsal-timer");
        timer.appendChild(D.el("span", "sd-timer-label", "slides-delivery-rehearsal-timer", "Practice timer"));
        timeNode = D.el("strong", "sd-timer-value");
        paint();
        timer.appendChild(timeNode);
        timer.appendChild(D.button("slides-delivery-rehearsal-start", "Start", start));
        timer.appendChild(D.button("slides-delivery-rehearsal-pause", "Pause", pause));
        timer.appendChild(D.button("slides-delivery-rehearsal-lap", "Record slide timing", function () {
          lap();
          api.setStatus("slides-delivery-rehearsal-lap-done", "Slide timing recorded locally");
          renderRows();
        }));
        timer.appendChild(D.button("slides-delivery-console-reset", "Reset timer", reset));
        api.body.appendChild(timer);
        api.body.appendChild(D.el("h3", "sd-subhead", "slides-delivery-rehearsal-summary", "Timing summary"));
        var list = D.el("div", "sd-rehearsal-list");
        list.id = "sd-rehearsal-list";
        api.body.appendChild(list);
        function statusText(row) {
          if (row.status === "over") {
            return D.tr("slides-delivery-rehearsal-over", "Over target by { $n } s", { n: row.delta });
          }
          if (row.status === "under") {
            return D.tr("slides-delivery-rehearsal-under", "Under target by { $n } s", { n: Math.abs(row.delta) });
          }
          if (row.status === "on") {
            return D.tr("slides-delivery-rehearsal-on-target", "On target");
          }
          return D.tr("slides-delivery-rehearsal-missing", "Not rehearsed yet");
        }
        function renderRows() {
          list.textContent = "";
          var data = rows();
          if (!data.length) {
            list.appendChild(D.el("p", "sd-hint", "slides-delivery-rehearsal-none", "No timings recorded yet."));
            return;
          }
          data.forEach(function (row) {
            var line = D.el("div", "sd-rehearsal-row sd-rehearsal-" + row.status);
            var label = D.el("span", "sd-rehearsal-slide");
            label.textContent = D.tr("slides-delivery-slide", "Slide { $n }", { n: row.index + 1 });
            line.appendChild(label);
            var detail = D.el("span", "sd-rehearsal-detail");
            detail.textContent = (row.target === null ? "—" : row.target + "s") + " / " +
              (row.actual === null ? "—" : row.actual + "s") + " · " + statusText(row);
            line.appendChild(detail);
            list.appendChild(line);
          });
        }
        renderRows();
        api.addButton("slides-delivery-rehearsal-apply", "Apply timings (local)", function () {
          apply();
          api.setStatus("slides-delivery-rehearsal-applied",
            "Timings stored locally — server timing export is not available");
        }, "primary");
        api.addButton("slides-delivery-close", "Close", function () {
          if (timeNode) timeNode = null;
          api.close();
        });
      }
    });
    return dialog;
  }
  // Stable-keyed speaker notes shared by the delivery console and presenter.
  var notesToken = 0;
  var notesController = null;
  var notesKey = "";
  var notesText = "";
  function notesFetch() {
    if (typeof window.fetch === "function") return window.fetch;
    if (typeof fetch === "function") return fetch;
    return null;
  }
  function notesAbort() {
    if (notesController && typeof notesController.abort === "function") {
      try { notesController.abort(); } catch (error) { /* finished */ }
    }
    notesController = null;
  }
  function notesApply(text, info, force) {
    notesText = String(text === undefined || text === null ? "" : text);
    if (info) notesKey = info.key;
    var area = document.getElementById("sd-console-notes");
    if (area) {
      if (info) area.setAttribute("data-slide-key", info.key);
      if (force || document.activeElement !== area) area.value = notesText;
    }
    var empty = document.getElementById("sd-console-notes-empty");
    if (empty) empty.style.display = notesText ? "none" : "";
    return notesText;
  }
  function notesCancel() {
    notesToken += 1;
    notesAbort();
  }
  function notesLoad(info) {
    notesCancel();
    if (!info) return;
    var token = notesToken;
    var key = info.key;
    var deck = D.deck();
    var rev = D.revision();
    notesKey = key;
    var local = D.noteFor(info);
    notesApply(typeof local === "string" ? local : "", info, true);
    var fetchFn = notesFetch();
    if (!fetchFn || !deck || deck === "current" || deck === "new") return;
    var Ctor = typeof window.AbortController === "function" ? window.AbortController
      : (typeof AbortController !== "undefined" ? AbortController : null);
    var controller = Ctor ? new Ctor() : null;
    notesController = controller;
    var url = "/api/slides/presenter/notes?presentation_id=" + encodeURIComponent(deck) +
      "&slide_index=" + encodeURIComponent(info.index) +
      "&slide_id=" + encodeURIComponent(key) +
      "&revision=" + encodeURIComponent(rev);
    var options = { credentials: "same-origin" };
    if (controller) options.signal = controller.signal;
    var request;
    try { request = fetchFn(url, options); } catch (error) { return; }
    Promise.resolve(request).then(function (response) {
      if (!response || response.ok !== true) throw new Error("notes request failed");
      return response.json();
    }).then(function (data) {
      if (token !== notesToken || key !== notesKey) return;
      if (D.deck() !== deck || D.revision() !== rev) return;
      if (!data) return;
      if (typeof data.slide_index === "number" && data.slide_index !== info.index) return;
      var server = data.notes === null || data.notes === undefined ? "" : String(data.notes);
      var localNow = D.noteFor(info);
      notesApply(typeof localNow === "string" ? localNow : server, info, false);
    }).catch(function () { /* keep the last good notes on failure */ });
  }
  function notesSave(info) {
    var area = document.getElementById("sd-console-notes");
    if (!area || !info) return false;
    var value = String(area.value || "");
    var key = D.saveNote(info, value);
    notesApply(value, info, true);
    if (D.presenter && typeof D.presenter.refreshNotes === "function") D.presenter.refreshNotes();
    D.status("slides-delivery-console-notes-saved", "Speaker notes saved");
    var deck = D.deck();
    var fetchFn = notesFetch();
    if (!fetchFn || !deck || deck === "current" || deck === "new") return key;
    fetchFn("/api/slides/slide/notes", {
      method: "POST",
      headers: D.authHeaders ? D.authHeaders(true) : { "Content-Type": "application/json" },
      credentials: "same-origin",
      body: JSON.stringify({
        presentation_id: deck,
        slide_index: info.index,
        slide_id: info.key,
        revision: D.revision(),
        notes: value
      })
    }).then(function (response) {
      if (!response || response.ok !== true) {
        var error = new Error("notes save failed");
        error.status = response ? response.status : 0;
        throw error;
      }
      D.status("slides-delivery-console-notes-saved", "Speaker notes saved");
    }).catch(function (error) {
      if (error && Number(error.status) === 409) {
        D.status("slides-delivery-console-notes-local",
          "Speaker notes saved locally; the slide moved, so reopen it and save again.");
        return;
      }
      D.status("slides-delivery-console-notes-local", "Speaker notes saved locally");
    });
    return key;
  }
  function pText(key, fallback, params) {
    var text = D.tr(key, fallback, params);
    text = String(text === undefined || text === null ? fallback : text);
    return params ? text.replace(/\{(\w+)\}/g, function (token, name) {
      return Object.prototype.hasOwnProperty.call(params, name) ? String(params[name]) : token;
    }) : text;
  }
  function mediaFamily(value) {
    var kind = String(value || "").toLowerCase();
    if (!kind) return "media";
    if (kind.indexOf("video") >= 0 || kind.indexOf("quicktime") >= 0 ||
        kind.indexOf("movie") >= 0) return "video";
    if (kind.indexOf("audio") >= 0 || kind.indexOf("sound") >= 0 || kind === "wav") return "audio";
    if (kind.indexOf("iframe") >= 0) return "iframe";
    if (kind.indexOf("embedded") >= 0 || kind.indexOf("ole") >= 0 || kind === "object") {
      return "embedded_object";
    }
    if (kind === "media" || kind === "preserved" || kind === "unknown") return "media";
    return kind;
  }
  function mergeMediaList(target, incoming) {
    var out = [];
    var byElement = {};
    var bySlideFamily = {};
    var bySlideGeneric = {};
    var slideHas = {};
    function clone(item) {
      var copy = {};
      Object.keys(item).forEach(function (key) {
        if (key !== "__key") copy[key] = item[key];
      });
      return copy;
    }
    function add(item) {
      if (!item || typeof item !== "object") return;
      var copy = clone(item);
      var slide = Number(copy.slide || 0) || 0;
      copy.slide = slide;
      var family = mediaFamily(copy.type || copy.kind || "");
      copy.type = copy.type || copy.kind || family;
      var element = copy.element ? String(copy.element) : "";
      if (element) copy.element = element;
      else if (Object.prototype.hasOwnProperty.call(copy, "element")) delete copy.element;
      if (element) {
        var idKey = slide + "|" + element;
        if (Object.prototype.hasOwnProperty.call(byElement, idKey)) {
          var existingIndex = byElement[idKey];
          var existingFamily = mediaFamily(out[existingIndex].type || out[existingIndex].kind || "");
          if (existingFamily === "media" && family !== "media") {
            out[existingIndex].type = copy.type;
            bySlideFamily[slide + "|" + family] = existingIndex;
            delete bySlideGeneric[slide];
          }
          return;
        }
        var index = out.length;
        out.push(copy);
        byElement[idKey] = index;
        bySlideFamily[slide + "|" + family] = index;
        if (family === "media") bySlideGeneric[slide] = index;
        slideHas[slide] = true;
        return;
      }
      if (family === "media") {
        if (slideHas[slide]) return;
        var genericKey = slide + "|media";
        if (Object.prototype.hasOwnProperty.call(bySlideFamily, genericKey)) return;
        var genericIndex = out.length;
        out.push(copy);
        bySlideFamily[genericKey] = genericIndex;
        bySlideGeneric[slide] = genericIndex;
        slideHas[slide] = true;
        return;
      }
      var familyKey = slide + "|" + family;
      if (Object.prototype.hasOwnProperty.call(bySlideFamily, familyKey)) return;
      if (Object.prototype.hasOwnProperty.call(bySlideGeneric, slide) &&
          !out[bySlideGeneric[slide]].element) {
        var upgradeIndex = bySlideGeneric[slide];
        out[upgradeIndex].type = copy.type;
        bySlideFamily[familyKey] = upgradeIndex;
        delete bySlideGeneric[slide];
        return;
      }
      var added = out.length;
      out.push(copy);
      bySlideFamily[familyKey] = added;
      slideHas[slide] = true;
    }
    (Array.isArray(target) ? target : []).forEach(add);
    var incomingList = (Array.isArray(incoming) ? incoming : []).slice();
    incomingList.sort(function (a, b) {
      return (b && b.element ? 1 : 0) - (a && a.element ? 1 : 0);
    });
    incomingList.forEach(add);
    return out;
  }
  function pModel() {
    var model = window.__SLIDES_PRESENTATION__ || window.__SLIDES_DECK__ ||
      window.__SLIDES_CURRENT_DECK__ || window.SlidesDeckModel;
    return model && typeof model === "object" ? model : null;
  }
  function pSummary(model) {
    var source = model || pModel() || {};
    var slides = Array.isArray(source.slides) ? source.slides : [];
    var out = {
      slides: slides.length, builds: [], animations: [], transitions: [], media: [], timing: []
    };
    var supported = { none: 1, fade: 1, wipe: 1, push: 1, cover: 1, dissolve: 1 };
    function timingPresent(value) {
      if (value === undefined || value === null || value === false || value === "") return false;
      if (typeof value === "object" && !Array.isArray(value)) return Object.keys(value).length > 0;
      return true;
    }
    function add(list, key, item) {
      for (var i = 0; i < list.length; i += 1) if (list[i].__key === key) return;
      item.__key = key;
      list.push(item);
    }
    function addTiming(index, kind) {
      add(out.timing, index + "|" + (kind || "original"),
        { slide: index, type: kind || "original", preserved: true });
    }
    function transitionReasons(transition, type) {
      var reasons = [];
      function pushReason(value) {
        if (value && reasons.indexOf(value) < 0) reasons.push(value);
      }
      if (!type || !Object.prototype.hasOwnProperty.call(supported, type) ||
          supported[type] !== 1) pushReason(type || "unknown");
      if (type === "morph" || transition.morph) pushReason("morph");
      if (transition.sound) pushReason("sound");
      if (transition.unsupported) pushReason("unsupported");
      if (transition.effects && (!Array.isArray(transition.effects) ||
          transition.effects.length)) pushReason("effects");
      if (timingPresent(transition.advance_after_time) ||
          timingPresent(transition.advanceAfterTime)) pushReason("auto-advance");
      if (transition.advance_on_click === false) pushReason("auto-advance");
      return reasons;
    }
    slides.forEach(function (slide, index) {
      if (!slide || typeof slide !== "object") return;
      var slideIndex = typeof slide.index === "number" ? slide.index : index;
      if (slide.builds && slide.builds.length) {
        add(out.builds, slideIndex + "|slide-builds", { slide: slideIndex, count: slide.builds.length });
      }
      if (timingPresent(slide.timing) || timingPresent(slide.original_timing) ||
          timingPresent(slide.raw_timing) || timingPresent(slide.timing_raw) ||
          timingPresent(slide.advance_after_time) || timingPresent(slide.advanceAfterTime)) {
        addTiming(slideIndex, "original");
      }
      var transition = slide.transition_config || slide.transition;
      if (transition) {
        var type = String(transition.transition_type || transition.type || "").toLowerCase();
        var reasons = transitionReasons(transition, type);
        if (reasons.length) {
          add(out.transitions, slideIndex + "|" + (type || "unknown"),
            { slide: slideIndex, type: type || "unknown", reasons: reasons });
        }
        if ((timingPresent(transition.advance_after_time) ||
             timingPresent(transition.advanceAfterTime)) && transition.advance_on_click !== true) {
          addTiming(slideIndex, "auto-advance");
        } else if (timingPresent(transition.advance_after_time) ||
            timingPresent(transition.advanceAfterTime)) {
          addTiming(slideIndex, "auto-advance");
        }
      }
      (Array.isArray(slide.elements) ? slide.elements : []).forEach(function (el, elIndex) {
        if (!el || typeof el !== "object") return;
        if (el.builds && el.builds.length) {
          add(out.builds, slideIndex + "|" + (el.id || "") + "|builds",
            { slide: slideIndex, element: el.id || "" });
        }
        (Array.isArray(el.animations) ? el.animations : []).forEach(function (anim) {
          if (!anim) return;
          var kind = String(anim.animation_type || anim.effect || "").toLowerCase();
          var trigger = String(anim.trigger || "").toLowerCase();
          var item = {
            slide: slideIndex, element: el.id || "", type: kind || "animation", trigger: trigger
          };
          add(out.animations, slideIndex + "|" + (el.id || "") + "|" + kind + "|" + trigger, item);
          if (kind.indexOf("paragraph") >= 0 || kind.indexOf("build") >= 0 ||
              trigger.indexOf("paragraph") >= 0 || trigger.indexOf("build") >= 0) {
            add(out.builds, slideIndex + "|" + (el.id || "") + "|" + kind + "|" + trigger,
              { slide: slideIndex, element: el.id || "", type: kind || trigger });
          }
        });
        var kindEl = String(el.element_type || el.type || "").toLowerCase();
        var content = el.content && typeof el.content === "object" ? el.content : {};
        var mediaType = el.media
          ? String(el.media.media_type || el.media.type || kindEl || "").toLowerCase() : "";
        var shapeType = String(content.shape_type || "").toLowerCase();
        var contentText = String(content.text || "").toLowerCase();
        var mediaKind = "";
        if (kindEl === "video" || kindEl === "audio" || kindEl === "iframe") {
          mediaKind = kindEl;
        } else if (kindEl === "media") {
          mediaKind = shapeType || "media";
        } else if (kindEl === "unsupported" &&
            (shapeType === "embedded_object" || contentText.indexOf("embedded object") >= 0 ||
             contentText.indexOf("ole object") >= 0)) {
          mediaKind = "embedded_object";
        } else if (el.media && mediaType !== "image") {
          mediaKind = mediaType || kindEl || "media";
        }
        if (mediaKind) {
          var mediaId = el.id || ("#" + elIndex);
          add(out.media, slideIndex + "|" + mediaId + "|" + mediaFamily(mediaKind),
            { slide: slideIndex, element: el.id || "", type: mediaKind });
        }
      });
      var mediaList = Array.isArray(slide.media) ? slide.media
        : (slide.media && typeof slide.media === "object" ? [slide.media] : []);
      mediaList.forEach(function (item, mediaIndex) {
        var mediaType = String((item && (item.media_type || item.type)) || "media").toLowerCase();
        if (mediaType === "image") return;
        var mediaId = (item && item.id) || ("#" + mediaIndex);
        add(out.media, slideIndex + "|" + mediaId + "|" + mediaFamily(mediaType),
          { slide: slideIndex, element: (item && item.id) || "", type: mediaType });
      });
    });
    if (!out.media.length && document.querySelectorAll) {
      Array.prototype.slice.call(document.querySelectorAll("#slide-canvas video, #slide-canvas audio, #slide-canvas iframe"))
        .forEach(function (node) {
          var tag = String((node && node.tagName) || "media").toLowerCase();
          var holder = node && node.closest ? node.closest(".sl-element") : null;
          var nodeId = holder && holder.getAttribute
            ? (holder.getAttribute("data-id") || holder.getAttribute("data-preview-id") || "") : "";
          add(out.media, D.currentSlide() + "|" + nodeId + "|" + mediaFamily(tag),
            { slide: D.currentSlide(), element: nodeId, type: tag });
        });
    }
    var A = window.SlidesAnimation;
    if (A && typeof A.effects === "function" && (!slides.length || !out.animations.length)) {
      try {
        (A.effects() || []).forEach(function (fx) {
          if (!fx) return;
          add(out.animations, D.currentSlide() + "|" + (fx.id || "") + "|" + (fx.effect || ""),
            { slide: D.currentSlide(), type: fx.effect || "animation" });
          if (fx.category === "build") out.builds.push({ slide: D.currentSlide(), type: fx.effect });
        });
      } catch (error) { /* no deck animation state */ }
    }
    out.unsupported = out.builds.length + out.animations.length + out.transitions.length +
      out.media.length + out.timing.length > 0;
    out.staticFallback = out.unsupported || D.reducedMotion();
    return out;
  }
  function pSummaryDetail(list) {
    var items = [];
    list.slice(0, 3).forEach(function (item) {
      var type = item.type || item.kind || "";
      var reasons = Array.isArray(item.reasons) ? item.reasons.filter(Boolean) : [];
      if (reasons.length) {
        var onlyPreserved = reasons.every(function (reason) {
          return reason === "preserved" || reason === "static-fallback";
        });
        if (!type || !onlyPreserved) type = reasons.join("+");
      }
      items.push(type ? pText("slides-presenter-summary-detail", "slide {n}: {type}",
        { n: Number(item.slide || 0) + 1, type: type }) : String(Number(item.slide || 0) + 1));
    });
    if (list.length > 3) items.push("\u2026");
    return items.join(", ");
  }
  function pPaintSummary(P) {
    if (!P.summaryNode || !P.summary) return;
    var parts = [];
    function detail(list) {
      var text = pSummaryDetail(list);
      return text ? " (" + text + ")" : "";
    }
    if (P.summary.builds.length) parts.push(pText("slides-presenter-summary-builds",
      "Unsupported builds: {n} — static fallback", { n: P.summary.builds.length }) +
      detail(P.summary.builds));
    if (P.summary.animations.length) parts.push(pText("slides-presenter-summary-animations",
      "Unsupported animations: {n} — static fallback", { n: P.summary.animations.length }) +
      detail(P.summary.animations));
    if (P.summary.transitions.length) parts.push(pText("slides-presenter-summary-transitions",
      "Unsupported transitions: {n} — static fallback", { n: P.summary.transitions.length }) +
      detail(P.summary.transitions));
    if (P.summary.media.length) parts.push(pText("slides-presenter-summary-media",
      "Unsupported media: {n} — static fallback", { n: P.summary.media.length }) +
      detail(P.summary.media));
    if (P.summary.timing.length) parts.push(pText("slides-presenter-summary-timing",
      "Original timing preserved; static fallback"));
    if (D.reducedMotion()) parts.push(pText("slides-presenter-summary-reduced",
      "Reduced motion — showing final states immediately"));
    P.summaryNode.textContent = parts.length ? parts.join(" \u00b7 ")
      : pText("slides-presenter-summary-ready", "Ready to present");
    P.summaryNode.setAttribute("data-unsupported-counts", JSON.stringify({
      builds: P.summary.builds.length,
      animations: P.summary.animations.length,
      transitions: P.summary.transitions.length,
      media: P.summary.media.length,
      timing: P.summary.timing.length
    }));
  }
  function pMergeList(target, list, keyOf) {
    var seen = {};
    (target || []).forEach(function (item) { if (item) seen[keyOf(item)] = true; });
    (Array.isArray(list) ? list : []).forEach(function (item) {
      if (!item || typeof item !== "object") return;
      var key = keyOf(item);
      if (seen[key]) return;
      seen[key] = true;
      target.push(item);
    });
  }
  function pMergeSummary(target, data) {
    var merged = target || { builds: [], animations: [], transitions: [], media: [], timing: [] };
    ["builds", "animations", "transitions", "timing"].forEach(function (field) {
      if (!Array.isArray(merged[field])) merged[field] = [];
      pMergeList(merged[field], data && data[field], function (item) {
        return String(item.slide) + "|" + String(item.type || item.kind || "") + "|" +
          String(item.element || "");
      });
    });
    merged.media = mergeMediaList(merged.media, data && data.media);
    merged.unsupported = merged.builds.length + merged.animations.length +
      merged.transitions.length + merged.media.length + merged.timing.length > 0;
    merged.staticFallback = merged.unsupported || D.reducedMotion();
    return merged;
  }
  function pRefreshSummary(P) {
    var deck = D.deck();
    var rev = D.revision();
    var fetchFn = typeof window.fetch === "function" ? window.fetch
      : (typeof fetch === "function" ? fetch : null);
    if (!fetchFn || !deck || deck === "current" || deck === "new") return false;
    var url = "/api/slides/presenter/summary?presentation_id=" + encodeURIComponent(deck) +
      "&revision=" + encodeURIComponent(rev);
    var request;
    try { request = fetchFn(url, { credentials: "same-origin" }); } catch (error) { return false; }
    Promise.resolve(request).then(function (response) {
      if (!response || response.ok !== true) throw new Error("summary request failed");
      return response.json();
    }).then(function (data) {
      if (!P.active || !data || D.deck() !== deck || D.revision() !== rev) return;
      P.summary = pMergeSummary(P.summary, data);
      P.staticFallback = P.summary.staticFallback;
      if (P.audience && P.audience.setAttribute) {
        if (P.staticFallback) {
          P.audience.setAttribute("data-static-fallback", "true");
          P.audience.className = "sd-presenter-audience sd-audience-output sd-static-fallback";
        } else {
          P.audience.removeAttribute("data-static-fallback");
          P.audience.className = "sd-presenter-audience sd-audience-output";
        }
      }
      pPaintSummary(P);
    }).catch(function () { /* keep the local summary */ });
    return true;
  }
  function pCancelNotes(P) {
    P.notesToken += 1;
    if (P.notesController && typeof P.notesController.abort === "function") {
      try { P.notesController.abort(); } catch (error) { /* finished */ }
    }
    P.notesController = null;
  }
  function pSetNotes(P, text, info, state) {
    if (!P.notesNode) return;
    P.notesNode.textContent = String(text === undefined || text === null ? "" : text);
    if (info) {
      P.notesNode.setAttribute("data-slide-key", info.key);
      P.notesNode.setAttribute("data-slide-index", String(info.index));
    }
    if (state) P.notesNode.setAttribute("data-notes-state", state);
    if (P.notesNode.setAttribute) P.notesNode.setAttribute("aria-busy", state === "loading" ? "true" : "false");
  }
  function pLoadNotes(P, info) {
    pCancelNotes(P);
    if (!info) {
      if (P.notesNode) {
        P.notesNode.textContent = "";
        P.notesNode.removeAttribute("data-slide-key");
        P.notesNode.setAttribute("data-notes-state", "empty");
      }
      return;
    }
    var token = P.notesToken;
    var key = info.key;
    var deck = D.deck();
    var rev = D.revision();
    var local = D.noteFor(info);
    var hasLocal = typeof local === "string";
    pSetNotes(P, hasLocal ? local : "", info, hasLocal ? "local" : "loading");
    var fetchFn = typeof window.fetch === "function" ? window.fetch
      : (typeof fetch === "function" ? fetch : null);
    if (!fetchFn || !deck || deck === "current" || deck === "new") {
      if (!hasLocal) pSetNotes(P, "", info, "ready");
      return;
    }
    var Ctor = typeof window.AbortController === "function" ? window.AbortController
      : (typeof AbortController !== "undefined" ? AbortController : null);
    var controller = Ctor ? new Ctor() : null;
    P.notesController = controller;
    var url = "/api/slides/presenter/notes?presentation_id=" + encodeURIComponent(deck) +
      "&slide_index=" + encodeURIComponent(info.index) +
      "&slide_id=" + encodeURIComponent(key) +
      "&revision=" + encodeURIComponent(rev);
    var options = { credentials: "same-origin" };
    if (controller) options.signal = controller.signal;
    var request;
    try { request = fetchFn(url, options); } catch (error) {
      pSetNotes(P, hasLocal ? local : "", info, "error");
      return;
    }
    Promise.resolve(request).then(function (response) {
      if (!response || response.ok !== true) throw new Error("notes request failed");
      return response.json();
    }).then(function (data) {
      if (token !== P.notesToken || !P.current || P.current.key !== key) return;
      if (D.deck() !== deck || D.revision() !== rev || !data) return;
      if (typeof data.slide_index === "number" && data.slide_index !== info.index) return;
      var server = data.notes === null || data.notes === undefined ? "" : String(data.notes);
      var localNow = D.noteFor(info);
      var text = typeof localNow === "string" ? localNow : server;
      pSetNotes(P, text, info, text ? "ready" : "empty");
    }).catch(function (error) {
      if (error && error.name === "AbortError") return;
      if (token !== P.notesToken || !P.current || P.current.key !== key) return;
      pSetNotes(P, hasLocal ? local : "", info, "error");
    });
  }
  function pNextInfo(info) {
    if (!info) return null;
    var activeShow = D.customShows && typeof D.customShows.isActive === "function" && D.customShows.isActive();
    var index = activeShow ? D.customShows.nextIndex(info.index)
      : Math.min(D.slideCount() - 1, info.index + 1);
    if (!activeShow && index === info.index) return null;
    var next = D.resolveSlide(index);
    if (!next) return null;
    if (next.index === info.index && !activeShow) return null;
    return next;
  }
  function pPreloadAdjacent(info) {
    if (!info) return;
    [-1, 1].forEach(function (delta) {
      var index = info.index + delta;
      if (index < 0 || index >= D.slideCount()) return;
      var target = D.resolveSlide(index);
      if (target) D.preloadScene(target);
    });
  }
  D.presenterSupport = {
    summary: pSummary,
    paintSummary: pPaintSummary,
    refreshSummary: pRefreshSummary,
    mergeSummary: pMergeSummary,
    cancelNotes: pCancelNotes,
    loadNotes: pLoadNotes,
    nextInfo: pNextInfo,
    preloadAdjacent: pPreloadAdjacent
  };
  D.notes = {
    text: function () { return notesText; },
    key: function () { return notesKey; },
    cancel: notesCancel,
    apply: notesApply,
    load: notesLoad,
    save: notesSave
  };
  D.rehearsal = {
    targets: targets,
    actual: actual,
    setTarget: setTarget,
    elapsed: elapsed,
    start: start,
    pause: pause,
    reset: reset,
    lap: lap,
    rows: rows,
    apply: apply,
    open: open
  };
})(window);
