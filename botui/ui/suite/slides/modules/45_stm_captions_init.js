"use strict";
(function () {
  var STM = window.SlidesTableMedia = window.SlidesTableMedia || {};
  var captionSequence = 0;
  var captionSessions = new Map();
  STM.captionPreview = function (item, text, language, purpose, atMs, timelineId, playback) {
    if (!window.GBSlidesCore) return Promise.reject(Error("worker_unavailable"));
    var identity = playback ? timelineId : JSON.stringify([STM.deck(), STM.mediaSlideId, item.id, purpose || "edit"]);
    if (!captionSessions.has(identity)) {
      if (captionSessions.size >= 128) captionSessions.clear();
      captionSessions.set(identity, "captions-" + (++captionSequence));
    }
    var input = atMs != null && timelineId ? {timeline_id:timelineId, at_ms:atMs} : {
      text:text, language:language, trim_start_ms:Math.round((item.start_time || 0)*1000),
      trim_end_ms:item.end_time == null ? null : Math.round(item.end_time*1000),
      at_ms:atMs == null ? null : atMs, timeline_id:timelineId || null
    };
    return window.GBSlidesCore.preview("captions", input, {sessionId:captionSessions.get(identity),
      revision:Date.parse(playback ? playback.revision : STM.mediaRevision) || 0, sequence:++captionSequence});
  };
  STM.bindCaptions = function (node, item, playback) {
    var track = item.captions;
    if (!track) return;
    node.setAttribute("data-caption-track", JSON.stringify(track));
    node.setAttribute("data-caption-start", String(item.start_time || 0));
    if (item.end_time != null) node.setAttribute("data-caption-end", String(item.end_time));
    var deck = STM.deck(), slide = STM.slide();
    function current() {
      return deck === STM.deck() && (playback ? playback.current() : slide === STM.slide());
    }
    var timelineId = window.crypto.randomUUID();
    STM.captionPreview(item, track.webvtt, track.language, "play", null, timelineId, playback).then(function (result) {
      if (!current()) return;
      var overlay = document.createElement("span");
      overlay.className = "stm-transcript-cue";
      overlay.style.whiteSpace = "pre-wrap";
      if (playback) {
        overlay.style.position = "absolute";
        overlay.style.bottom = "42px";
        overlay.style.left = "0";
        overlay.style.right = "0";
        overlay.style.justifyContent = "center";
        overlay.style.pointerEvents = "none";
        overlay.style.display = "none";
      }
      var playbackSequence = 0;
      function update() {
        if (!node.isConnected || !node.parentNode || !current()) { overlay.textContent = ""; return; }
        if (!overlay.parentNode) node.parentNode.appendChild(overlay);
        var ms = Math.round(node.currentTime * 1000);
        var seq = ++playbackSequence;
        overlay.textContent = "";
        if (playback) overlay.style.display = "none";
        STM.captionPreview(item, track.webvtt, track.language, "lookup", ms, timelineId, playback).then(function (lookup) {
          if (seq !== playbackSequence || !node.isConnected || !current()) return;
          if (node.hasAttribute && node.hasAttribute("data-captions-hidden")) return;
          if (playback && window.GBSlidesDelivery && !window.GBSlidesDelivery.captions.isOn()) return;
          overlay.textContent = result.cues.filter(function (cue) {return lookup.active_ids.indexOf(cue.id) !== -1;}).map(function(cue){return cue.text;}).join("\n");
          if (playback && overlay.textContent) {
            var style = window.GBSlidesDelivery.captions.style();
            overlay.style.color = style.color;
            overlay.style.background = style.background;
            overlay.style.fontSize = style.size + "px";
            overlay.style.display = "flex";
          }
        }).catch(function () { /* No timing approximation when the shared operation is unavailable. */ });
        if (item.end_time != null && node.currentTime >= item.end_time) node.pause();
      }
      ["timeupdate","seeking","seeked","pause","play","ended"].forEach(function (event) {node.addEventListener(event, update);});
      node.addEventListener("captionschange", update);
      node.addEventListener("loadedmetadata", function () {node.currentTime = item.start_time || 0; update();});
      if (node.readyState >= 1 && node.currentTime < (item.start_time || 0)) {
        node.currentTime = item.start_time;
      }
      update();
    }).catch(function () { /* Keep the verified track; unavailable preview never saves. */ });
  };

  function timestamp(seconds) {
    var ms = Math.max(0, Math.round((Number(seconds) || 0) * 1000));
    var hours = Math.floor(ms / 3600000);
    var minutes = Math.floor((ms % 3600000) / 60000);
    var secs = Math.floor((ms % 60000) / 1000);
    var millis = ms % 1000;
    return String(hours).padStart(2, "0") + ":" + String(minutes).padStart(2, "0") + ":" +
      String(secs).padStart(2, "0") + "." + String(millis).padStart(3, "0");
  }
  STM.captionTokens = function () {
    var T = window.GBIdentityTokens;
    var ink = T && typeof T.color === "function" ? T.color("ink") : "";
    var surface = T && typeof T.color === "function" ? T.color("surface") : "";
    return { ink: ink, surface: surface };
  };

  STM.captionCssText = function (css) {
    var safe = css || {};
    function color(value, fallback) { return /^#[0-9a-f]{3,8}$/i.test(value || "") ? value : fallback; }
    var palette = STM.captionTokens();
    var size = parseInt(safe.size, 10) || 18;
    return "video::cue{color:" + color(safe.color, palette.surface) +
      ";background-color:" + color(safe.background, palette.ink) +
      ";font-size:" + Math.max(10, Math.min(48, size)) + "px;}" +
      ".stm-transcript-cue{color:" + color(safe.color, palette.surface) +
      ";background:" + color(safe.background, palette.ink) +
      ";font-size:" + Math.max(10, Math.min(48, size)) + "px;}";
  };

  STM.applyCaptionStyle = function (css) {
    var style = document.getElementById("stm-caption-css");
    if (!style) {
      style = document.createElement("style");
      style.id = "stm-caption-css";
      document.head.appendChild(style);
    }
    style.textContent = STM.captionCssText(css);
  };

  STM.openCaptions = function (id) {
    var item = STM.findMedia(id);
    if (!item) { STM.status("slides-stm-controls-select-media", "Select a media item on the slide first."); return; }
    var existing = STM.load();
    var vtt = existing.captions[id] !== undefined ? existing.captions[id] : ((item.captions && item.captions.webvtt) || "");
    var deck = STM.deck(), slideIndex = STM.slide(), slideId = STM.mediaSlideId;
    var revision = STM.mediaRevision;
    var palette = STM.captionTokens();
    var css = Object.assign({ color: palette.surface, background: palette.ink, size: 18 },
      (existing.media[id] || {}).captionCss || {});
    var dialog = STM.openDialog({
      titleKey: "slides-stm-captions-title",
      titleFallback: "Captions and transcript",
      onBuild: function (api) {
        var language = document.createElement("input");
        language.value = (existing.media[id] && existing.media[id].captionLanguage) || (item.captions && item.captions.language) || document.documentElement.lang || "en";
        STM.labelled(language, "data-i18n-aria-label", "slides-stm-captions-language", "Caption language (BCP 47)");
        api.body.appendChild(language);
        var fileLabel = document.createElement("label");
        fileLabel.className = "stm-field-label";
        STM.labelled(fileLabel, "data-i18n", "slides-stm-captions-upload", "Upload WebVTT");
        var file = document.createElement("input");
        file.type = "file";
        file.accept=".vtt,text/vtt";
        fileLabel.appendChild(file);
        api.body.appendChild(fileLabel);
        file.addEventListener("change", function () {
          var chosen = file.files && file.files[0];
          if (!chosen) return;
          if (chosen.size > 262144) { api.setStatus("slides-stm-captions-invalid", "Not a valid WebVTT file."); return; }
          var reader = new FileReader();
          reader.onload = function () {
            var text;
            try { text = new TextDecoder("utf-8", {fatal:true}).decode(reader.result); } catch (_) {
              api.setStatus("slides-stm-captions-invalid", "Not a valid WebVTT file.");
              return;
            }
            area.value = text;
            render(true);
          };
          reader.onerror = function () { api.setStatus("slides-stm-captions-invalid", "Not a valid WebVTT file."); };
          reader.readAsArrayBuffer(chosen);
        });

        var area = document.createElement("textarea");
        area.rows = 5;
        area.value = vtt;
        STM.labelled(area, "data-i18n-aria-label", "slides-stm-captions-text", "Caption text");
        STM.labelled(area, "data-i18n-placeholder", "slides-stm-captions-placeholder", "WEBVTT then timed cues");
        api.body.appendChild(area);

        var transcript = document.createElement("div");
        transcript.className = "stm-transcript";
        transcript.setAttribute("role", "log");
        transcript.setAttribute("aria-live", "polite");
        api.body.appendChild(transcript);
        var renderSequence = 0;
        function render(fromUpload) {
          transcript.textContent = "";
          var seq = ++renderSequence;
          function showEmpty() {
            var empty = document.createElement("p");
            STM.labelled(empty, "data-i18n", "slides-stm-captions-empty", "No captions loaded.");
            transcript.appendChild(empty);
          }
          if (!area.value.trim()) {
            showEmpty();
            return;
          }
          STM.captionPreview(item, area.value, language.value).then(function (result) {
            if (seq !== renderSequence || !transcript.isConnected) return;
            if (!result.cues.length) showEmpty();
            result.cues.forEach(function (cue) {
              var row = document.createElement("div");
              row.className = "stm-transcript-cue";
              var time = document.createElement("span");
              time.className = "stm-cue-time";
              time.textContent = timestamp(cue.start_ms / 1000) + " – " + timestamp(cue.end_ms / 1000);
              var text = document.createElement("span");
              text.textContent = cue.text;
              row.appendChild(time);
              row.appendChild(text);
              transcript.appendChild(row);
            });
            if (fromUpload === true) {
              api.setStatus("slides-stm-captions-loaded", "Loaded { $n } captions", { n: result.cues.length });
            }
          }).catch(function () {
            if (seq === renderSequence && transcript.isConnected) {
              api.setStatus("slides-stm-captions-invalid", "Not a valid WebVTT file.");
            }
          });
        }
        area.addEventListener("input", render);
        render();

        var styles = document.createElement("div");
        styles.className = "stm-caption-styles";
        api.body.appendChild(styles);
        [["color", "slides-stm-captions-style-color", "Text colour", "color"],
          ["background", "slides-stm-captions-style-bg", "Background", "color"],
          ["size", "slides-stm-captions-style-size", "Size", "number"]].forEach(function (entry) {
          var label = document.createElement("label");
          label.className = "stm-field-label";
          STM.labelled(label, "data-i18n", entry[1], entry[2]);
          var input = document.createElement("input");
          input.type = entry[3];
          if (entry[3] === "number") { input.min = "10"; input.max = "48"; }
          input.value = String(css[entry[0]]);
          input.addEventListener("change", function () {
            css[entry[0]] = entry[3] === "number" ? Number(input.value) : input.value;
            STM.applyCaptionStyle(css);
          });
          label.appendChild(input);
          styles.appendChild(label);
        });
        STM.applyCaptionStyle(css);

        api.addButton("slides-stm-cancel", "Cancel", function () { api.close(); });
        api.addButton("slides-stm-apply", "Apply", function () {
          var text = area.value;
          STM.patch(function (data) {
            data.captions[id] = text;
            data.media[id] = Object.assign({}, data.media[id], { captionCss: css, captionLanguage:language.value, local: true });
          });
          var track = {webvtt: text || "WEBVTT\n\n", language:language.value};
          STM.captionPreview(item, track.webvtt, track.language, "save").then(function () {
            if (deck !== STM.deck() || slideIndex !== STM.slide()) throw Error("stale_session");
            return STM.postJson("/api/slides/media/update", {
              presentation_id:deck, slide_index:slideIndex, slide_id:slideId,
              media_id:id, expected_updated_at:revision, captions:track
            });
          }).then(function (result) {
            if (!result || result.success !== true) throw Error("not_saved");
            item.captions = track; STM.mediaRevision = result.updated_at;
            STM.patch(function (data) { delete data.captions[id]; });
            api.close(); STM.refresh();
          }).catch(function () { api.setStatus("slides-stm-status-failed", "Could not save; change kept locally."); });
        }, "primary");
      }
    });
    return dialog;
  };

  STM.accessibilityGaps = function () {
    var data = STM.load();
    return STM.slideMedia.filter(function (item) {
      return item.media_type === "video" || item.media_type === "audio";
    }).filter(function (item) {
      var hasCaptions = !!(item.captions && item.captions.webvtt.trim());
      var hasAlt = !!((data.media[item.id] || {}).alt || "").trim();
      return !hasCaptions || !hasAlt;
    });
  };

  STM.openAccessibleExportCheck = function () {
    var gaps = STM.accessibilityGaps();
    return STM.openDialog({
      titleKey: "slides-stm-export-title",
      titleFallback: "Accessible export check",
      onBuild: function (api) {
        var summary = document.createElement("p");
        var omission = document.createElement("p");
        omission.textContent = STM.tr("slides-stm-captions-export-omitted", "PPTX and PDF exports omit timed captions; the saved presentation retains the track.");
        api.body.appendChild(omission);
        STM.labelled(summary, "data-i18n", "slides-stm-export-missing", "{ $n } media items are missing captions or alt text.");
        summary.setAttribute("data-i18n-params", JSON.stringify({ n: gaps.length }));
        summary.textContent = STM.tr("slides-stm-export-missing", "{ $n } media items are missing captions or alt text.", { n: gaps.length });
        api.body.appendChild(summary);
        var list = document.createElement("ul");
        gaps.forEach(function (item) {
          var row = document.createElement("li");
          row.textContent = (item.src || "").split("/").pop();
          list.appendChild(row);
        });
        api.body.appendChild(list);
        api.addButton("slides-stm-export-cancel", "Back to editing", function () { api.close(); });
        api.addButton("slides-stm-export-action", "Export anyway", function () {
          api.close();
          var button = document.getElementById("exportBtn");
          if (button) button.click();
        }, "primary");
      }
    });
  };

  STM.openHub = function () {
    return STM.openDialog({
      titleKey: "slides-stm-title",
      titleFallback: "Table and media",
      onBuild: function (api) {
        api.body.appendChild(api.localNote());
        api.addButton("slides-stm-table-title", "Table editing", function () {
          api.close(); STM.openTableEditor();
        });
        api.addButton("slides-stm-media-title", "Media browser", function () {
          api.close(); STM.openMediaBrowser();
        });
        api.addButton("slides-stm-captions-title", "Captions and transcript", function () {
          api.close();
          if (!STM.slideMedia.length) {
            STM.loadSlideMedia().then(function () {
              STM.openCaptions(STM.slideMedia[0] && STM.slideMedia[0].id);
            });
          } else {
            STM.openCaptions(STM.slideMedia[0] && STM.slideMedia[0].id);
          }
        });
        api.addButton("slides-stm-export-title", "Accessible export check", function () {
          api.close(); STM.openAccessibleExportCheck();
        });
        api.addButton("slides-stm-close", "Close", function () { api.close(); });
      }
    });
  };

  function isSlidesNode(node) {
    return !!(node && node.closest &&
      node.closest('#slides-app, [data-gb-app="slides"]'));
  }

  function slidesMounted() {
    return isSlidesNode(document.getElementById("slides-app"));
  }

  function refreshAll() {
    if (!slidesMounted()) return;
    var canvas = STM.canvas();
    var deck = STM.deck();
    if (!canvas) return;
    STM.tableElements().forEach(function (table) { STM.restoreTable(table); });
    var load = STM.loadSlideMedia();
    var sequence = STM.mediaLoadSequence;
    load.then(function () {
      if (canvas === STM.canvas() && deck === STM.deck() && sequence === STM.mediaLoadSequence) {
        STM.renderMediaOverlay();
      }
    });
  }
  STM.refreshContent = refreshAll;

  function bind() {
    var button = document.getElementById("slTableMediaBtn");
    if (button) button.addEventListener("click", function (event) {
      event.preventDefault();
      STM.openHub();
    });
    if (!STM.captionsSwapBound) {
      STM.captionsSwapBound = true;
      document.body.addEventListener("htmx:afterSwap", function (event) {
        var target = (event && event.detail && event.detail.target) ||
          (event && event.target);
        if (!isSlidesNode(target)) return;
        window.setTimeout(refreshAll, 0);
      });
    }
    refreshAll();
  }

  if (document.readyState === "loading") document.addEventListener("DOMContentLoaded", bind);
  else bind();
})();
