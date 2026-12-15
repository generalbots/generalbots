"use strict";
/* #3709 — revisioned model feed for the real Docs editor. The canonical model
 * carries a revision; a whole-body update (collab html event, history restore,
 * translation, innerHTML assignment) is applied as a prefix/suffix block diff.
 * Unchanged blocks keep their object identity, so comment anchors, measured
 * heights, the caret block and the scroll anchor survive a remote update
 * instead of a full replaceFromHtml that re-indexes every paragraph. */
(function (window) {
  var NS = (window.DocsLarge = window.DocsLarge || {});
  var V = (NS.Virtual = NS.Virtual || {});
  var M = V.Model;
  var C = (V.Editor = V.Editor || {});
  if (!M || !C) return;
  var D = C.Dom || {};

  M.REVISION = M.REVISION || 1;

  /* The base model predates revisions; stamp every model and block here so the
   * canonical build is revisioned without touching the shared model module. */
  var buildModel = M.build;
  if (typeof buildModel === "function" && !buildModel.__docsRevisioned) {
    M.build = function (html, options) {
      var model = buildModel.call(M, html, options);
      if (!model) return model;
      if (!model.revision) model.revision = M.REVISION;
      (model.blocks || []).forEach(function (block) {
        block.rev = model.revision;
        if (block.anchorId == null) block.anchorId = "";
        if (block.measured == null) block.measured = false;
      });
      return model;
    };
    M.build.__docsRevisioned = true;
  }

  function clamp(value, low, high) {
    var number = Number(value);
    if (!isFinite(number)) number = low;
    return Math.max(low, Math.min(number, high));
  }

  function shortHash(text) {
    var hash = 2166136261;
    var value = String(text == null ? "" : text);
    for (var i = 0; i < value.length; i += 1) {
      hash ^= value.charCodeAt(i);
      hash = Math.imul ? Math.imul(hash, 16777619) : ((hash << 1) + hash + (hash >> 15)) | 0;
    }
    return (hash >>> 0).toString(36);
  }
  M.shortHash = shortHash;

  function bump(model, reason) {
    if (!model) return 0;
    model.revision = (Number(model.revision) || 0) + 1;
    model.revisionReason = reason || "edit";
    return model.revision;
  }
  M.bump = bump;

  /* Linear on purpose: ids are model order and a diff only rewrites the middle
   * of a 400-page body, not the whole index. */
  function indexOfId(model, id, fallback) {
    var blocks = (model && model.blocks) || [];
    if (!id) return clamp(fallback, 0, Math.max(0, blocks.length - 1));
    for (var i = 0; i < blocks.length; i += 1) {
      if (blocks[i].id === id) return i;
    }
    return clamp(fallback, 0, Math.max(0, blocks.length - 1));
  }
  M.indexOfId = indexOfId;

  function blockFor(model, index) {
    var blocks = (model && model.blocks) || [];
    if (!blocks.length) return null;
    return blocks[indexOfId(model, null, index)] || null;
  }

  function blockFromHtml(segment, index) {
    var built = M.makeBlock && typeof M.makeBlock === "function" ? M.makeBlock(segment, index) : null;
    if (built) return built;
    var blocks = M.build(segment).blocks;
    if (blocks[0]) return blocks[0];
    var empty = M.build("<span></span>").blocks[0];
    if (!empty) return null;
    empty.html = String(segment == null ? "" : segment);
    empty.kind = M.kindOf(empty.html);
    empty.text = M.flatText(empty.html);
    empty.height = M.estimateHeight(empty.html, empty.kind);
    return empty;
  }

  /* Diff the incoming body against the model. Matching HTML at the head and the
   * tail is kept by reference; only the changed middle is re-parsed, and a
   * changed middle block keeps the previous block id so anchors and comment
   * offsets attached to that paragraph keep resolving. */
  function applySnapshot(model, html, revision) {
    var next = M.splitTopLevel(html);
    var old = model.blocks || [];
    var max = Math.min(old.length, next.length);
    var prefix = 0;
    while (prefix < max && old[prefix].html === next[prefix]) prefix += 1;
    var suffix = 0;
    while (suffix < max - prefix &&
      old[old.length - 1 - suffix].html === next[next.length - 1 - suffix]) suffix += 1;
    var head = old.slice(0, prefix);
    var tail = suffix ? old.slice(old.length - suffix) : [];
    var middle = [];
    var changed = [];
    var from = prefix;
    var to = next.length - suffix;
    for (var i = from; i < to; i += 1) {
      var segment = next[i];
      var previous = old[i];
      var block = blockFromHtml(segment, i);
      if (!block) continue;
      if (previous && previous.id) block.id = previous.id;
      /* The paragraph changed but it is still the same paragraph: keep its
       * comment anchor so threads on it re-resolve by quote, not by index. */
      if (previous && previous.anchorId) block.anchorId = previous.anchorId;
      middle.push(block);
      changed.push(i);
    }
    model.blocks = head.concat(middle, tail);
    var nextRevision = revision == null ? bump(model, "remote") : Number(revision);
    model.revision = isFinite(nextRevision) ? nextRevision : bump(model, "remote");
    model.blocks.forEach(function (block) {
      block.rev = model.revision;
    });
    M.reindex(model);
    return {
      revision: model.revision,
      applied: true,
      changed: changed,
      changedFrom: from,
      changedTo: to,
      reused: head.length + tail.length,
      added: Math.max(0, next.length - old.length),
      removed: Math.max(0, old.length - next.length),
      blocks: model.blocks.length
    };
  }
  M.applySnapshot = applySnapshot;

  function settle(ctrl, contentTop) {
    var host = ctrl.host;
    if (!host) return;
    var offset = D.articleOffset ? D.articleOffset(ctrl.article, host) : 0;
    var target = Math.max(0, contentTop + offset);
    if (host.scrollTo) host.scrollTo({ top: target, behavior: "auto" });
    else host.scrollTop = target;
    ctrl.lastScrollTop = host.scrollTop || 0;
  }
  C.settleScrollTop = settle;

  function remapSelection(model, selection, startId, endId) {
    if (!selection) return null;
    var start = indexOfId(model, startId, selection.startBlock);
    var end = indexOfId(model, endId, selection.endBlock);
    var startBlock = model.blocks[start];
    var endBlock = model.blocks[end];
    if (!startBlock || !endBlock) return null;
    var startLocal = clamp(selection.startLocal, 0, startBlock.text.length);
    var endLocal = clamp(selection.endLocal, 0, endBlock.text.length);
    return {
      anchorBlock: start, anchorLocal: startLocal,
      anchorGlobal: M.globalOffset(model, start, startLocal),
      focusBlock: end, focusLocal: endLocal,
      focusGlobal: M.globalOffset(model, end, endLocal),
      startBlock: start, startLocal: startLocal,
      startGlobal: M.globalOffset(model, start, startLocal),
      endBlock: end, endLocal: endLocal,
      endGlobal: M.globalOffset(model, end, endLocal),
      backward: !!selection.backward
    };
  }
  M.remapSelection = remapSelection;

  /* Apply a whole body to a live virtual editor. Returns the diff summary;
   * `applied: false` when the incoming revision and body are already current. */
  function applyRemote(article, html, revision) {
    var ctrl = article && article.__docsVirtualCtrl;
    if (!ctrl || !ctrl.model) return null;
    var incoming = String(html == null ? "" : html);
    var model = ctrl.model;
    if (ctrl.syncMounted) ctrl.syncMounted();
    if (revision != null && Number(revision) === Number(model.revision) &&
        M.serialize(model) === incoming) {
      return { applied: false, revision: model.revision, changed: [], blocks: model.blocks.length };
    }
    var host = ctrl.host;
    var offset = D.articleOffset ? D.articleOffset(article, host) : 0;
    var contentTop = Math.max(0, (host ? host.scrollTop || 0 : 0) - offset);
    var anchor = blockFor(model, M.blockAtY(model, contentTop));
    var delta = anchor ? Math.max(0, contentTop - anchor.startY) : 0;
    var selection = ctrl.captureSelection ? ctrl.captureSelection() : null;
    var startId = selection && model.blocks[selection.startBlock]
      ? model.blocks[selection.startBlock].id : null;
    var endId = selection && model.blocks[selection.endBlock]
      ? model.blocks[selection.endBlock].id : null;
    var summary = applySnapshot(model, incoming, revision);
    ctrl.revision = model.revision;
    var kept = anchor ? blockFor(model, indexOfId(model, anchor.id, anchor.index)) : null;
    var top = kept ? Math.max(0, kept.startY + Math.min(delta, Math.max(0, kept.height))) : contentTop;
    if (ctrl.render) {
      ctrl.skipSyncOnce = true;
      ctrl.render(top + offset, { anchor: false });
    }
    settle(ctrl, top);
    var mapped = remapSelection(model, selection, startId, endId);
    if (mapped && ctrl.restoreSelection) ctrl.restoreSelection(mapped, { remount: false });
    return summary;
  }
  C.applyRemote = applyRemote;
  V.applyRemote = applyRemote;
  V.revision = function (article) {
    return article && article.__docsVirtualCtrl ? article.__docsVirtualCtrl.revision : 0;
  };

  /* Any whole-body assignment now moves the model through the diff instead of
   * rebuilding the document. getter still serializes every page for save. */
  function installSetter(ctrl) {
    try {
      Object.defineProperty(ctrl.article, "innerHTML", {
        configurable: true,
        enumerable: false,
        get: function () { return ctrl.serialize(); },
        set: function (value) { applyRemote(ctrl.article, value, null); }
      });
    } catch (error) {
      ctrl.article.__docsVirtualSerialize = ctrl.serialize;
    }
  }

  function wrapMethod(ctrl, name, after) {
    var original = ctrl[name];
    if (typeof original !== "function" || original.__docsRevisionWrapped) return;
    var wrapped = function () {
      var result = original.apply(ctrl, arguments);
      after(result);
      return result;
    };
    wrapped.__docsRevisionWrapped = true;
    ctrl[name] = wrapped;
  }

  function stamp(ctrl) {
    ctrl.revision = ctrl.model ? ctrl.model.revision : 0;
  }

  function decorate(ctrl) {
    if (!ctrl || ctrl.__docsRevision) return ctrl;
    ctrl.__docsRevision = true;
    stamp(ctrl);
    installSetter(ctrl);
    wrapMethod(ctrl, "commitInput", function (changed) {
      if (changed) bump(ctrl.model, "edit");
      stamp(ctrl);
    });
    wrapMethod(ctrl, "undo", function (changed) {
      if (changed) bump(ctrl.model, "undo");
      stamp(ctrl);
    });
    wrapMethod(ctrl, "redo", function (changed) {
      if (changed) bump(ctrl.model, "redo");
      stamp(ctrl);
    });
    wrapMethod(ctrl, "formatTransaction", function () {
      bump(ctrl.model, "format");
      stamp(ctrl);
    });
    wrapMethod(ctrl, "replaceFromHtml", function () {
      bump(ctrl.model, "replace");
      stamp(ctrl);
    });
    return ctrl;
  }
  V.decorateRevision = decorate;

  var attach = C.attach;
  if (typeof attach === "function") {
    C.attach = function (article, options) {
      return decorate(attach.call(this, article, options));
    };
  }

  V.Revision = {
    bump: bump,
    applySnapshot: applySnapshot,
    applyRemote: applyRemote,
    indexOfId: indexOfId,
    remapSelection: remapSelection
  };
})(typeof window !== "undefined" ? window : globalThis);
