"use strict";
/*
 * #4845 — host bridge for editing text across two formatted PPTX runs.
 *
 * The host owns DOM, focus, IME, clipboard and caret restoration. It captures
 * the selected runs and UTF-16 range from the active slide, asks the shared
 * worker rules for a preview, splices only the leading/trailing `.sl-run`
 * spans, and records the explicit selection that the server reruns against
 * the source paragraph. A worker preview never reports a saved edit.
 */
(function (window) {
  if (!window || !window.document) return;
  var doc = window.document;
  var editSequence = 0;
  var client = null;

  function rules() {
    return window.GBSlidesFormattedRangeRules || null;
  }
  function currentRevision() {
    if (window.GBSlidesClose) {
      var reader = typeof window.GBSlidesClose.revision === "function"
        ? window.GBSlidesClose.revision
        : (typeof window.GBSlidesClose.currentRevision === "function"
          ? window.GBSlidesClose.currentRevision : null);
      if (reader) {
        var direct = reader();
        if (typeof direct === "number" && isFinite(direct) && direct >= 0) return direct;
      }
    }
    if (typeof window.gbSlidesDeckMeta === "function") {
      var meta = window.gbSlidesDeckMeta();
      if (meta && typeof meta.revision === "number" && isFinite(meta.revision) && meta.revision >= 0) {
        return meta.revision;
      }
    }
    return null;
  }
  function editableHost(node) {
    if (!node || !node.closest) return null;
    var host = node.closest('[contenteditable="true"]');
    if (!host) return null;
    var element = host.closest(".sl-element");
    if (!element) return null;
    return { host: host, element: element };
  }
  function paragraphOf(node, host) {
    if (!node) return null;
    var element = node.nodeType === 1 ? node : node.parentElement;
    if (!element || !element.closest) return null;
    var paragraph = element.closest("p, h1, h2, h3, li");
    if (!paragraph || !host.contains(paragraph)) return null;
    if (paragraph.classList && paragraph.classList.contains("sl-bullet")) return null;
    return paragraph;
  }
  function offsetInParagraph(paragraph, container, offset) {
    if (!paragraph || !container) return null;
    var bullet = paragraph.querySelector ? paragraph.querySelector(".sl-bullet") : null;
    var bulletLength = bullet ? String(bullet.textContent || "").length : 0;
    try {
      var range = doc.createRange();
      range.setStart(paragraph, 0);
      range.setEnd(container, offset);
      var length = range.toString().length;
      return length < bulletLength ? null : length - bulletLength;
    } catch (error) {
      return null;
    }
  }
  function spanRuns(paragraph) {
    var spans = paragraph.querySelectorAll ? paragraph.querySelectorAll(".sl-run") : [];
    var runs = [];
    for (var i = 0; i < spans.length; i += 1) {
      var span = spans[i];
      var text = String(span.textContent || "");
      var style = span.getAttribute ? (span.getAttribute("style") || "") : "";
      var bold = span.getAttribute ? (span.getAttribute("data-bold") || "") : "";
      runs.push({
        id: i,
        el: span,
        text: text,
        style_id: (span.getAttribute && span.getAttribute("data-run-id")) || ("dom-run-" + i + ":" + bold + ":" + style)
      });
    }
    return runs;
  }
  function locateRun(runs, offset, isEnd) {
    var cursor = 0;
    for (var i = 0; i < runs.length; i += 1) {
      var next = cursor + runs[i].text.length;
      var hit = isEnd ? (offset <= next) : (offset < next);
      if (hit && (offset >= cursor || i === 0)) {
        return { index: i, local: Math.max(0, offset - cursor) };
      }
      cursor = next;
    }
    return null;
  }
  function selectionContext(host, range) {
    var paragraph = paragraphOf(range.startContainer, host);
    var endParagraph = paragraphOf(range.endContainer, host);
    if (!paragraph || paragraph !== endParagraph) return null;
    if (paragraph.querySelector && paragraph.querySelector("br")) return null;
    var runs = spanRuns(paragraph);
    if (!runs.length) return null;
    var start = offsetInParagraph(paragraph, range.startContainer, range.startOffset);
    var end = offsetInParagraph(paragraph, range.endContainer, range.endOffset);
    if (start === null || end === null || start === end) return null;
    var startRun = locateRun(runs, start, false);
    var endRun = locateRun(runs, end, true);
    if (!startRun || !endRun) return null;
    return {
      paragraph: paragraph,
      runs: runs,
      start: start,
      end: end,
      startRun: startRun.index,
      endRun: endRun.index
    };
  }
  function paragraphIndex(host, paragraph) {
    var nodes = host.querySelectorAll ? host.querySelectorAll("p, h1, h2, h3, li") : [];
    for (var i = 0; i < nodes.length; i += 1) {
      if (nodes[i] === paragraph) return i;
    }
    return host === paragraph ? 0 : -1;
  }
  function placeCaret(host, leading, trailing, offset) {
    if (!window.getSelection || !doc.createRange) return;
    var range = doc.createRange();
    var bounded = Math.max(0, Math.min(offset, String(leading.textContent || "").length));
    if (leading.firstChild && leading.firstChild.nodeType === 3) {
      range.setStart(leading.firstChild, bounded);
    } else if (leading.textContent) {
      range.setStart(leading, 0);
    } else if (trailing && trailing.firstChild && trailing.firstChild.nodeType === 3) {
      range.setStart(trailing.firstChild, 0);
    } else {
      range.setStart(leading, 0);
    }
    range.collapse(true);
    var selection = window.getSelection();
    selection.removeAllRanges();
    selection.addRange(range);
    if (doc.activeElement !== host && typeof host.focus === "function") {
      try { host.focus(); } catch (error) { /* host keeps focus */ }
    }
  }
  function applyFragments(el, context, result, replacement) {
    if (!result || result.status !== "ok" || !result.result) return false;
    var fragments = result.result.fragments || [];
    if (!fragments.length) return false;
    var leading = context.runs[context.startRun];
    var trailing = context.runs[context.endRun];
    var leadingText = leading.text;
    var trailingText = trailing.text;
    for (var i = 0; i < fragments.length; i += 1) {
      if (fragments[i].run_id === leading.id) leadingText = fragments[i].text;
      if (fragments[i].run_id === trailing.id) trailingText = fragments[i].text;
    }
    var prefix = leading.text.slice(0, context.start - runStart(context.runs, context.startRun));
    var suffix = trailing.text.slice(context.end - runStart(context.runs, context.endRun));
    leading.el.textContent = leadingText;
    if (trailing.id !== leading.id) trailing.el.textContent = trailingText;
    var caret = prefix.length + String(replacement || "").length;
    placeCaret(context.host, leading.el, trailing.el, caret);
    return { leadingText: leadingText, trailingText: trailingText, prefix: prefix, suffix: suffix, caret: caret };
  }
  function runStart(runs, index) {
    var cursor = 0;
    for (var i = 0; i < index; i += 1) cursor += runs[i].text.length;
    return cursor;
  }
  function clientFor() {
    if (client) return client;
    if (!window.GBSlidesFormattedRange || typeof window.GBSlidesFormattedRange.createClient !== "function") {
      return null;
    }
    var worker = null;
    if (typeof window.Worker === "function") {
      try { worker = new window.Worker("/suite/slides/slides-formatted-range-worker.js"); } catch (error) { worker = null; }
    }
    client = window.GBSlidesFormattedRange.createClient({ worker: worker, disabled: !worker });
    return client;
  }
  function rememberRevision(body) {
    if (body && window.GBSlidesClose && typeof window.GBSlidesClose.rememberRevision === "function") {
      try { window.GBSlidesClose.rememberRevision(body); } catch (error) { /* optional */ }
    }
  }
  function handleRangeEdit(host, element, context, replacement, event) {
    var api = rules();
    if (!api || context.startRun === context.endRun) return false;
    if (context.endRun > context.startRun + 1) return true;
    var revision = currentRevision();
    var request = {
      runs: context.runs.map(function (run) {
        return {
          run_id: run.id,
          style_id: run.style_id,
          text: run.text,
          field: false,
          link: false,
          line_break_before: false
        };
      }),
      start_run: context.startRun,
      end_run: context.endRun,
      start_utf16: context.start,
      end_utf16: context.end,
      replacement: String(replacement || ""),
      expected_revision: revision,
      current_revision: revision
    };
    var local = api.replaceFormattedRange(request);
    if (!local || local.status !== "ok" || !local.result) {
      if (event && typeof event.preventDefault === "function") event.preventDefault();
      return true;
    }
    var applied = applyFragments(element, context, local, replacement);
    if (!applied) return false;
    editSequence += 1;
    var token = editSequence;
    element._gbRangeEdit = {
      token: token,
      host: host,
      paragraph: paragraphIndex(host, context.paragraph),
      run: context.runs[context.startRun].id,
      leading_run: context.startRun,
      end_run: context.runs[context.endRun].id,
      start_utf16: context.start,
      end_utf16: context.end,
      replacement: String(replacement || ""),
      prefix: applied.prefix,
      suffix: applied.suffix,
      expected_revision: revision,
      expectedText: local.result.combined_text,
      paragraph_before: context.runs.map(function (run) { return run.text; }).join(""),
      fragments: local.result.fragments || [],
      caret: applied.caret,
      source: "local",
      saved: false
    };
    var previewClient = clientFor();
    if (previewClient && typeof previewClient.preview === "function") {
      previewClient.preview(request, revision || 0, function (record) {
        applyWorkerPreview(element, host, token, record);
      });
    }
    return true;
  }
  function applyWorkerPreview(element, host, token, record) {
    var current = element._gbRangeEdit;
    if (!current || current.token !== token || !record || record.saved) return;
    if (!host || !host.isConnected) return;
    current.source = record.source || "fallback";
    current.workerRefusal = record.refusal || null;
    current.saved = false;
    if (record.source !== "worker" || record.ok !== true || !Array.isArray(record.fragments)) return;
    var paragraphs = host.querySelectorAll ? host.querySelectorAll("p, h1, h2, h3, li") : [];
    var paragraph = paragraphs[current.paragraph];
    if (!paragraph) return;
    var spans = paragraph.querySelectorAll ? paragraph.querySelectorAll(".sl-run") : [];
    var combined = "";
    for (var i = 0; i < spans.length; i += 1) combined += String(spans[i].textContent || "");
    if (combined !== current.expectedText) return;
    for (var f = 0; f < record.fragments.length; f += 1) {
      var fragment = record.fragments[f];
      if (fragment.run_id >= 0 && fragment.run_id < spans.length) {
        spans[fragment.run_id].textContent = fragment.text;
      }
    }
    var leadingIndex = current.leading_run === undefined ? current.run : current.leading_run;
    var leadingSpan = spans[leadingIndex] || spans[0];
    if (leadingSpan) placeCaret(host, leadingSpan, leadingSpan, current.caret);
  }
  function handleEvent(event, replacement) {
    if (!event || event.isComposing) return;
    var target = event.target;
    var contexts = editableHost(target);
    if (!contexts || !window.getSelection) return;
    var selection = window.getSelection();
    if (!selection || !selection.rangeCount || selection.isCollapsed) return;
    var range = selection.getRangeAt(0);
    if (!contexts.host.contains(range.commonAncestorContainer)) return;
    var context = selectionContext(contexts.host, range);
    if (!context) return;
    context.host = contexts.host;
    if (context.startRun === context.endRun) return;
    var handled = handleRangeEdit(contexts.host, contexts.element, context, replacement, event);
    if (handled && event.type === "beforeinput" && typeof event.preventDefault === "function") {
      event.preventDefault();
    }
  }
  doc.addEventListener("beforeinput", function (event) {
    if (!event) return;
    var type = String(event.inputType || "");
    if (/^insertComposition/.test(type)) return;
    var replacement = null;
    if (type === "insertText" || type === "insertReplacementText") {
      replacement = typeof event.data === "string" ? event.data : "";
    } else if (/^delete/.test(type)) {
      replacement = "";
    } else {
      return;
    }
    handleEvent(event, replacement);
  }, true);
  doc.addEventListener("paste", function (event) {
    var target = event && event.target;
    var contexts = editableHost(target);
    if (!contexts) return;
    var clipboard = event.clipboardData || window.clipboardData;
    if (!clipboard || typeof clipboard.getData !== "function") return;
    var text = clipboard.getData("text/plain");
    if (text === null || text === undefined) return;
    var selection = window.getSelection();
    if (!selection || !selection.rangeCount || selection.isCollapsed) return;
    var range = selection.getRangeAt(0);
    var context = selectionContext(contexts.host, range);
    if (!context || context.startRun === context.endRun) return;
    context.host = contexts.host;
    if (handleRangeEdit(contexts.host, contexts.element, context, String(text).replace(/\r\n?/g, "\n"), event)) {
      event.preventDefault();
      if (typeof event.stopPropagation === "function") event.stopPropagation();
    }
  }, true);

  function plainParagraph(paragraph) {
    if (!paragraph) return "";
    return (paragraph.runs || []).map(function (run) { return run.text || ""; }).join("");
  }
  function cloneSelection(selection) {
    if (!selection || typeof selection !== "object") return null;
    var out = { paragraph: selection.paragraph, run: selection.run };
    if (selection.end_run !== undefined) out.end_run = selection.end_run;
    if (selection.start_utf16 !== undefined) out.start_utf16 = selection.start_utf16;
    if (selection.end_utf16 !== undefined) out.end_utf16 = selection.end_utf16;
    if (typeof selection.replacement === "string") out.replacement = selection.replacement;
    if (selection.expected_revision !== undefined) out.expected_revision = selection.expected_revision;
    return out;
  }
  function selectionFromRecord(el, content) {
    var record = el && el._gbRangeEdit;
    if (!record) return null;
    var paragraphs = content && Array.isArray(content.paragraphs) ? content.paragraphs : [];
    var paragraph = paragraphs[record.paragraph];
    if (!paragraph) return null;
    var finalText = plainParagraph(paragraph);
    var before = typeof record.paragraph_before === "string" ? record.paragraph_before : null;
    var replacement;
    if (before !== null) {
      var expectedPrefix = before.slice(0, record.start_utf16);
      var expectedSuffix = before.slice(record.end_utf16);
      if (finalText.indexOf(expectedPrefix) !== 0 ||
          finalText.length < expectedPrefix.length + expectedSuffix.length ||
          finalText.slice(finalText.length - expectedSuffix.length) !== expectedSuffix) {
        return null;
      }
      replacement = finalText.slice(expectedPrefix.length, finalText.length - expectedSuffix.length);
    } else {
      if (finalText.indexOf(record.prefix) !== 0 || finalText.length < record.prefix.length + record.suffix.length ||
          finalText.slice(finalText.length - record.suffix.length) !== record.suffix) {
        return null;
      }
      replacement = finalText.slice(record.prefix.length, finalText.length - record.suffix.length);
    }
    return {
      paragraph: record.paragraph,
      run: record.run,
      end_run: record.end_run,
      start_utf16: record.start_utf16,
      end_utf16: record.end_utf16,
      replacement: replacement,
      expected_revision: record.expected_revision
    };
  }
  /** Cross-run selection metadata for a snapshot or save payload (#4845). */
  function textRunFor(el, content) {
    if (el && el._gbRangeEdit) return selectionFromRecord(el, content);
    return cloneSelection(el && el._gbTextRun);
  }
  function attachPayload(payload, el, text) {
    if (!payload || !el || typeof text !== "string") return payload;
    var record = el._gbRangeEdit;
    if (!record) return payload;
    var undo = window.SlidesUndoPayload;
    if (!undo || typeof undo.contentFromElement !== "function") return payload;
    var content = undo.contentFromElement(el);
    var paragraphs = content && Array.isArray(content.paragraphs) ? content.paragraphs : [];
    var selection = selectionFromRecord(el, content);
    if (!selection) {
      el._gbRangeEdit = null;
      el._gbTextRun = null;
      return payload;
    }
    payload.paragraphs = paragraphs;
    payload.text_run = selection;
    el._gbRangeEdit = null;
    el._gbTextRun = cloneSelection(selection);
    return payload;
  }

  window.GBSlidesFormattedRangeUi = {
    attachPayload: attachPayload,
    applyWorkerPreview: applyWorkerPreview,
    rememberRevision: rememberRevision,
    currentRevision: currentRevision,
    handleRangeEdit: handleRangeEdit,
    textRunFor: textRunFor
  };
})(typeof window !== "undefined" ? window : globalThis);
