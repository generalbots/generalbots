"use strict";
(function () {
  var A = window.GBTranslation;
  if (!A) return;
  var api = A.api;
  var render = A.render;

  // A streamed frame replaces one row in place: no full re-render per frame, so
  // a reviewer can keep typing while the rest of the document arrives.
  function isCurrentDraft(id, loadSequence) {
    return String(A.state.activeDraftId || "") === String(id) &&
      A.state.loadSequence === loadSequence &&
      A.state.draft && String(A.state.draft.id) === String(id);
  }

  function patchSegment(frame, id, loadSequence) {
    if (!isCurrentDraft(id, loadSequence)) return;
    var segments = (A.state.draft && A.state.draft.segments) || [];
    var dirty = (A.state.dirtySegments || {})[frame.id];
    var found = null;
    segments.forEach(function (segment) {
      if (segment.id !== frame.id) return;
      if (dirty === undefined) segment.target = frame.target;
      segment.status = frame.status;
      segment.glossary_hits = frame.glossary_hits || [];
      segment.glossary_differences = frame.glossary_differences || [];
      found = segment;
    });
    if (!found) {
      render.segments(A.state.draft);
      return;
    }
    var row = document.querySelector('[data-segment-id="' + frame.id + '"]');
    if (!row) {
      render.segments(A.state.draft);
      return;
    }
    var box = row.querySelector(".gb-tr-seg-target");
    if (box && frame.status !== "pending" && dirty === undefined && box !== document.activeElement) {
      box.value = frame.target;
    }
    var card = row.querySelector(".gb-tr-badge");
    if (card) card.textContent = A.statusLabel(frame.status, A.SEGMENT_STATUS);
    var terms = row.querySelector('[data-role="terms"]');
    if (terms) terms.textContent = (frame.glossary_hits || []).join(" · ");
    var differences = row.querySelector('[data-role="diffs"]');
    if (differences && typeof A.render.differences === "function") {
      differences.innerHTML = A.render.differences(found);
    }
    if (A.render && typeof A.render.estimate === "function") A.render.estimate();
    if (A.render && typeof A.render.syncReview === "function") A.render.syncReview();
  }

  function restoreDirty() {
    var draft = A.state.draft;
    if (!draft) return;
    var dirty = A.state.dirtySegments || {};
    (draft.segments || []).forEach(function (segment) {
      if (dirty[segment.id] !== undefined) segment.target = dirty[segment.id];
    });
    var host = document.getElementById("trSegments");
    if (!host) return;
    Object.keys(dirty).forEach(function (id) {
      var row = host.querySelector('[data-segment-id="' + id + '"]');
      var box = row ? row.querySelector(".gb-tr-seg-target") : null;
      if (!box) return;
      box.value = dirty[id];
      box.dataset.dirty = "1";
    });
  }

  function resetDirty(draftId) {
    var state = A.state;
    if (!state.dirtyDraftId) {
      state.dirtyDraftId = draftId || null;
      return;
    }
    if (String(state.dirtyDraftId) !== String(draftId)) {
      state.dirtySegments = {};
      state.dirtyDraftId = draftId || null;
    }
  }

  function clearDirty(segmentId) {
    if (!A.state.dirtySegments) return;
    delete A.state.dirtySegments[segmentId];
  }

  A.dirty = { restore: restoreDirty, resetFor: resetDirty, clear: clearDirty };

  function readStream(response, id, loadSequence) {
    var reader = response.body.getReader();
    var decoder = new TextDecoder("utf-8");
    var buffer = "";

    function handle(block) {
      var event = "message";
      var data = [];
      block.split("\n").forEach(function (line) {
        if (line.indexOf("event:") === 0) event = line.slice(6).trim();
        else if (line.indexOf("data:") === 0) data.push(line.slice(5).trim());
      });
      if (!data.length) return;
      var payload = {};
      try {
        payload = JSON.parse(data.join("\n"));
      } catch (err) {
        return;
      }
      if (!isCurrentDraft(id, loadSequence)) return;
      if (event === "segment") {
        patchSegment(payload, id, loadSequence);
      } else if (event === "budget") {
        render.budget({
          cap_micro: payload.cap_micro,
          spent_micro: payload.spent_micro,
          remaining_micro: payload.cap_micro ? payload.cap_micro - payload.spent_micro : 0,
          cap_reached: payload.cap_micro > 0 && payload.spent_micro >= payload.cap_micro
        });
      } else if (event === "error") {
        var errorMessage = A.actions && typeof A.actions.messageForCode === "function"
          ? A.actions.messageForCode(payload.code)
          : A.t("translation-error-generic");
        A.setStatus(errorMessage, "error");
      } else if (event === "done") {
        A.setStatus(A.t("translation-notice-translated"), "busy");
        if (isCurrentDraft(id, loadSequence)) A.actions.openDraft(id);
      }
    }

    function pump() {
      return reader.read().then(function (chunk) {
        if (chunk.done) {
          if (buffer.trim()) handle(buffer);
          return;
        }
        buffer += decoder.decode(chunk.value, { stream: true });
        // EventSource streams may use CRLF line endings. Normalize the whole
        // buffer so a CR and LF split across reader chunks still form a frame
        // separator before we look for the next event.
        buffer = buffer.replace(/\r\n/g, "\n");
        var split = buffer.indexOf("\n\n");
        while (split !== -1) {
          handle(buffer.slice(0, split));
          buffer = buffer.slice(split + 2);
          split = buffer.indexOf("\n\n");
        }
        return pump();
      });
    }

    return pump();
  }

  function applyRunDraft(draft, draftId, loadSequence) {
    if (!isCurrentDraft(draftId, loadSequence)) return;
    A.state.draft = draft;
    render.draftMeta(draft);
    render.segments(draft);
    A.setStatus(A.t("translation-notice-translated"), "busy");
  }

  function translate() {
    var draft = A.state.draft;
    if (!draft) return;
    var draftId = String(draft.id);
    var loadSequence = A.state.loadSequence;
    A.actions.setBusy(true);
    A.setStatus(A.t("translation-notice-translating"), "busy");
    var controller = typeof AbortController === "function" ? new AbortController() : null;
    A.state.controller = controller;
    api
      .stream(draft.id, controller ? controller.signal : undefined)
      .then(function (response) {
        var contentType = response.headers && typeof response.headers.get === "function"
          ? response.headers.get("content-type") || ""
          : "";
        if (response.ok && response.body && contentType.indexOf("text/event-stream") !== -1) {
          return readStream(response, draftId, loadSequence);
        }
        // A draft with nothing pending answers 200 with a typed code instead
        // of opening a stream; a refused run uses the same JSON error shape as
        // every other workspace route, so it is read here rather than retried.
        return response.text().then(function (text) {
          var payload = {};
          try {
            payload = text ? JSON.parse(text) : {};
          } catch (err) {
            payload = {};
          }
          if (response.ok && payload.code === "translation_nothing_pending") {
            if (isCurrentDraft(draftId, loadSequence)) {
              A.setStatus(A.actions.messageForCode(payload.code), "busy");
            }
            return;
          }
          if (response.ok && payload.draft) {
            applyRunDraft(payload.draft, draftId, loadSequence);
            return;
          }
          if (!response.ok) {
            var error = new Error(payload.error || payload.message || "");
            error.code = payload.code || "";
            error.status = response.status;
            error.reason = payload.reason || "";
            throw error;
          }
          return api.translate(draft.id, {}).then(function (data) {
            applyRunDraft(data.draft, draftId, loadSequence);
          });
        });
      })
      .catch(function (error) {
        if (error && error.name === "AbortError") return;
        if (isCurrentDraft(draftId, loadSequence)) A.actions.fail(error);
      })
      .then(function () {
        if (A.state.controller === controller) A.state.controller = null;
        if (isCurrentDraft(draftId, loadSequence)) A.actions.setBusy(false);
      });
  }

  function fileName(suffix) {
    var title = (A.state.draft && A.state.draft.title) || "translation";
    var slug = title
      .toLowerCase()
      .replace(/[^a-z0-9]+/g, "-")
      .replace(/^-|-$/g, "");
    return (slug || "translation") + suffix;
  }

  function download(content, name, type) {
    var blob = new Blob([content], { type: type });
    var href = URL.createObjectURL(blob);
    var link = document.createElement("a");
    link.href = href;
    link.download = name;
    document.body.appendChild(link);
    link.click();
    link.remove();
    setTimeout(function () {
      URL.revokeObjectURL(href);
    }, 2000);
  }

  function csvCell(value) {
    var text = String(value == null ? "" : value);
    // Translation sources and targets are user-controlled. Keep spreadsheet
    // apps from evaluating a cell as a formula when an exported CSV is opened.
    if (/^[\s\uFEFF]*[=+\-@]/.test(text)) text = "'" + text;
    return '"' + text.replace(/"/g, '""') + '"';
  }

  function visibleTargets() {
    var host = document.getElementById("trSegments");
    var targets = {};
    if (!host) return targets;
    Array.prototype.slice.call(host.querySelectorAll("[data-segment-id]")).forEach(function (row) {
      var box = row.querySelector(".gb-tr-seg-target");
      if (!box) return;
      targets[row.getAttribute("data-segment-id")] = box.value;
    });
    return targets;
  }

  function segmentsOrEmpty() {
    var segments = (A.state.draft && A.state.draft.segments) || [];
    if (!segments.length) {
      A.setStatus(A.t("translation-export-empty"), "error");
      return null;
    }
    var visible = visibleTargets();
    var dirty = A.state.dirtySegments || {};
    var dirtyDraft = A.state.dirtyDraftId;
    var draftId = A.state.draft && A.state.draft.id;
    var useDirty = dirtyDraft !== null && dirtyDraft !== undefined && String(dirtyDraft) === String(draftId);
    return segments.map(function (segment) {
      var copy = Object.assign({}, segment);
      if (Object.prototype.hasOwnProperty.call(visible, segment.id)) {
        copy.target = visible[segment.id];
      } else if (useDirty && Object.prototype.hasOwnProperty.call(dirty, segment.id)) {
        copy.target = dirty[segment.id];
      }
      return copy;
    });
  }

  function exportCsv() {
    var segments = segmentsOrEmpty();
    if (!segments) return;
    var header = [
      A.t("translation-col-position"),
      A.t("translation-col-source"),
      A.t("translation-col-target"),
      A.t("translation-col-status")
    ];
    var lines = [header.map(csvCell).join(",")];
    segments.forEach(function (segment) {
      lines.push(
        [
          csvCell(segment.position + 1),
          csvCell(segment.source),
          csvCell(segment.target),
          csvCell(A.statusLabel(segment.status, A.SEGMENT_STATUS))
        ].join(",")
      );
    });
    download(lines.join("\n"), fileName(".csv"), "text/csv;charset=utf-8");
  }

  function exportText() {
    var segments = segmentsOrEmpty();
    if (!segments) return;
    var body = segments
      .map(function (segment) {
        return segment.target || "";
      })
      .join("\n\n");
    download(body, fileName(".txt"), "text/plain;charset=utf-8");
  }

  Object.assign(A.actions, {
    translate: translate,
    exportCsv: exportCsv,
    exportText: exportText
  });
})();
