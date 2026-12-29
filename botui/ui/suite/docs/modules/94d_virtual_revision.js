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
  var saveSeq = 0;

  function nextSaveId() {
    saveSeq += 1;
    return "vs-" + saveSeq.toString(36);
  }

  function ensureSaveIds(model) {
    var blocks = (model && model.blocks) || [];
    for (var i = 0; i < blocks.length; i += 1) {
      if (!blocks[i].saveId) blocks[i].saveId = nextSaveId();
    }
    return blocks;
  }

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
        if (!block.saveId) block.saveId = nextSaveId();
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
    var tailStart = old.length - suffix;
    var tail = suffix ? old.slice(tailStart) : [];
    var middle = [];
    var changed = [];
    var from = prefix;
    var to = next.length - suffix;
    for (var i = from; i < to; i += 1) {
      var segment = next[i];
      var previous = i < tailStart ? old[i] : null;
      var block = blockFromHtml(segment, i);
      if (!block) continue;
      if (previous && previous.id) block.id = previous.id;
      /* The paragraph changed but it is still the same paragraph: keep its
       * comment anchor and save identity so a delta save replaces it in place.
       * Never steal the identity of an unchanged tail block shifted by an
       * insertion (for example the stored page-setup block). */
      if (previous && previous.anchorId) block.anchorId = previous.anchorId;
      if (previous && previous.saveId) block.saveId = previous.saveId;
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
    /* A remote revision is the new base for delta saves; a local whole-body
     * assignment (revision == null) keeps the baseline so its edit is sent. */
    if (revision != null) {
      captureSaveBase(model);
      var remoteVersion = Number(revision);
      if (isFinite(remoteVersion)) model.savedVersion = remoteVersion;
    }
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

  function stamp(ctrl) { ctrl.revision = ctrl.model ? ctrl.model.revision : 0; }

  /* #4833 — a loaded document establishes its revision after the virtual
   * controller was attached (the conflict guard adopts the load reply). Stamp
   * that revision on the model so the first block patch is sent with the same
   * base the conflict guard tracks. */
  function bindLoadedVersion(article, version) {
    var ctrl = article && article.__docsVirtualCtrl;
    if (!ctrl || !ctrl.model) return null;
    if (version === null || version === undefined) return null;
    if (typeof version === "string" && !version.trim()) return null;
    var numeric = Number(version);
    if (!isFinite(numeric) || numeric < 0) return null;
    ctrl.model.savedVersion = numeric;
    if (ctrl.model.__saveBase) ctrl.model.__saveBase.revision = ctrl.model.revision;
    stamp(ctrl);
    return numeric;
  }
  M.bindLoadedVersion = bindLoadedVersion;

  /* #4833 — block-aligned save baseline. The virtual editor already keeps every
   * top-level block in the model; a save only needs the blocks changed since
   * the stored version, addressed by their position in that base body. */
  function blockSnapshot(model) {
    ensureSaveIds(model);
    return ((model && model.blocks) || []).map(function (block) {
      return { id: block.saveId, html: String(block.html == null ? "" : block.html) };
    });
  }
  function captureSaveBase(model, version) {
    if (!model) return null;
    model.__saveBase = { revision: model.revision, blocks: blockSnapshot(model) };
    var numeric = version == null ? NaN : Number(version);
    if (isFinite(numeric)) model.savedVersion = numeric;
    return model.__saveBase;
  }
  function ensureSaveBase(model) { if (!model.__saveBase) captureSaveBase(model); return model.__saveBase; }
  function markSaved(model, version) { return captureSaveBase(model, version); }

  function diffBlockSnapshotsMeta(oldBlocks, newBlocks) {
    oldBlocks = oldBlocks || [];
    newBlocks = newBlocks || [];
    var oldById = {};
    oldBlocks.forEach(function (block, index) {
      if (!Object.prototype.hasOwnProperty.call(oldById, block.id)) oldById[block.id] = index;
    });
    var anchors = [];
    var lastOld = -1;
    newBlocks.forEach(function (block, index) {
      var oldIndex = Object.prototype.hasOwnProperty.call(oldById, block.id) ? oldById[block.id] : -1;
      if (oldIndex > lastOld && oldBlocks[oldIndex].html === block.html) {
        anchors.push({ oldIndex: oldIndex, newIndex: index });
        lastOld = oldIndex;
      }
    });
    anchors.push({ oldIndex: oldBlocks.length, newIndex: newBlocks.length });
    var ops = [];
    var meta = [];
    var previousOld = -1;
    var previousNew = -1;
    anchors.forEach(function (anchor) {
      var oldStart = previousOld + 1;
      var newStart = previousNew + 1;
      if (anchor.oldIndex > oldStart || anchor.newIndex > newStart) {
        var inserted = newBlocks.slice(newStart, anchor.newIndex);
        var removed = Math.max(0, anchor.oldIndex - oldStart);
        ops.push({
          index: oldStart,
          delete: removed,
          blocks: inserted.map(function (block) { return block.html; })
        });
        meta.push({
          index: oldStart,
          delete: removed,
          ids: inserted.map(function (block) { return block.id; })
        });
      }
      previousOld = anchor.oldIndex;
      previousNew = anchor.newIndex;
    });
    return { ops: ops, meta: meta };
  }

  function diffBlockSnapshots(oldBlocks, newBlocks) {
    return diffBlockSnapshotsMeta(oldBlocks, newBlocks).ops;
  }

  function applyBlockOps(htmls, ops) {
    var list = (htmls || []).slice();
    (ops || []).slice().sort(function (a, b) {
      return (Number(b.index) || 0) - (Number(a.index) || 0);
    }).forEach(function (op) {
      var index = Number(op.index) || 0;
      var remove = Math.max(0, Number(op.delete) || 0);
      var insert = Array.isArray(op.blocks) ? op.blocks.slice() : [];
      if (index < 0 || index > list.length) return;
      list.splice.apply(list, [index, Math.min(remove, list.length - index)].concat(insert));
    });
    return list;
  }

  function utf8ByteLength(value) {
    var text = String(value == null ? "" : value);
    var bytes = 0;
    for (var i = 0; i < text.length; i += 1) {
      var code = text.charCodeAt(i);
      if (code <= 0x7f) bytes += 1;
      else if (code <= 0x7ff) bytes += 2;
      else if (code >= 0xd800 && code <= 0xdbff && i + 1 < text.length &&
          text.charCodeAt(i + 1) >= 0xdc00 && text.charCodeAt(i + 1) <= 0xdfff) {
        bytes += 4;
        i += 1;
      } else bytes += 3;
    }
    return bytes;
  }

  /* Returns the compact payload for one save flush. `null` means the caller
   * must fall back to the existing whole-body save (no expected version, or an
   * irreversible model change the block diff cannot verify). */
  function savePatch(model, options) {
    if (!model) return null;
    var opts = options || {};
    if (opts.expectedVersion == null) return null;
    var expectedVersion = Number(opts.expectedVersion);
    if (!isFinite(expectedVersion) || expectedVersion < 0 ||
        Math.floor(expectedVersion) !== expectedVersion) return null;
    var base = ensureSaveBase(model);
    var current = blockSnapshot(model);
    var diff = diffBlockSnapshotsMeta(base.blocks, current);
    var ops = diff.ops;
    var fullBytes = 0;
    ((model && model.blocks) || []).forEach(function (block) {
      fullBytes += utf8ByteLength(block.html);
    });
    var summary = {
      changed: ops.length > 0, ops: ops, payload: null, bytes: 0, fullBytes: fullBytes,
      savedBytes: 0, ratio: 0, blocks: current.length,
      baseRevision: base.revision, modelRevision: model.revision
    };
    if (!ops.length) return summary;
    var rebuilt = applyBlockOps(base.blocks.map(function (block) { return block.html; }), ops);
    var valid = rebuilt.length === current.length;
    for (var i = 0; valid && i < current.length; i += 1) {
      if (rebuilt[i] !== current[i].html) valid = false;
    }
    if (!valid) return null;
    var actor = opts.actor != null ? String(opts.actor)
      : (model.actor != null ? String(model.actor) : "local");
    var seq = Math.max(1, Number(model.revision) || 1);
    var pendingEntries = [];
    ops.forEach(function (op, opIndex) {
      var info = diff.meta[opIndex] || {};
      (op.blocks || []).forEach(function (html, blockIndex) {
        pendingEntries.push({
          block_id: (info.ids && info.ids[blockIndex]) || ("block-" + op.index + "-" + blockIndex),
          actor: actor,
          base_version: expectedVersion,
          seq: seq,
          html: String(html)
        });
      });
    });
    var payload = {
      expected_version: expectedVersion,
      block_patch: { ops: ops, client_revision: model.revision }
    };
    if (opts.id != null && opts.id !== "") payload.id = String(opts.id);
    if (typeof opts.title === "string") payload.title = opts.title;
    if (opts.allowRegenerate === true) payload.allow_regenerate = true;
    summary.payload = payload;
    summary.bytes = utf8ByteLength(JSON.stringify(payload));
    summary.savedBytes = Math.max(0, fullBytes - summary.bytes);
    summary.ratio = fullBytes > 0 ? summary.bytes / fullBytes : 0;
    summary.opMeta = diff.meta;
    summary.pendingEntries = pendingEntries;
    summary.actor = actor;
    return summary;
  }

  /* #4833 — an acknowledgement clears only the blocks the server persisted.
   * Newer edits made while the request was in flight stay ahead of the new
   * baseline, so the next diff still carries them. */
  function markSavedPatch(model, summary, version) {
    if (!model || !summary || !Array.isArray(summary.ops) || !model.__saveBase) {
      return markSaved(model, version);
    }
    var base = model.__saveBase.blocks || [];
    var htmls = base.map(function (block) { return String(block.html); });
    var ids = base.map(function (block) { return block.id; });
    var meta = summary.opMeta || [];
    var copy = summary.ops.slice();
    copy.sort(function (a, b) { return (Number(b.index) || 0) - (Number(a.index) || 0); });
    copy.forEach(function (op) {
      var originalIndex = summary.ops.indexOf(op);
      var info = meta[originalIndex] || {};
      var index = Number(op.index) || 0;
      var remove = Math.max(0, Number(op.delete) || 0);
      if (index < 0 || index > htmls.length) return;
      var count = Math.min(remove, htmls.length - index);
      var inserted = (op.blocks || []).map(function (html, blockIndex) {
        return {
          id: (info.ids && info.ids[blockIndex]) || nextSaveId(),
          html: String(html)
        };
      });
      htmls.splice.apply(htmls, [index, count].concat(inserted.map(function (block) { return block.html; })));
      ids.splice.apply(ids, [index, count].concat(inserted.map(function (block) { return block.id; })));
    });
    model.__saveBase = {
      revision: model.revision,
      blocks: htmls.map(function (html, index) { return { id: ids[index], html: html }; })
    };
    if (version != null) {
      var numeric = Number(version);
      if (isFinite(numeric)) model.savedVersion = numeric;
    }
    return model.__saveBase;
  }

  function decorate(ctrl) {
    if (!ctrl || ctrl.__docsRevision) return ctrl;
    ctrl.__docsRevision = true;
    if (ctrl.model) {
      ensureSaveIds(ctrl.model);
      if (!ctrl.model.__saveBase) captureSaveBase(ctrl.model);
      if (ctrl.article && ctrl.article.dataset) {
        var rawVersion = ctrl.article.dataset.serverVersion;
        if (rawVersion !== undefined && rawVersion !== null && String(rawVersion).trim() !== "") {
          var serverVersion = Number(rawVersion);
          if (isFinite(serverVersion) && serverVersion >= 0) ctrl.model.savedVersion = serverVersion;
        }
      }
    }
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

  M.ensureSaveIds = ensureSaveIds;
  M.blockSnapshot = blockSnapshot;
  M.captureSaveBase = captureSaveBase;
  M.markSaved = markSaved;
  M.markSavedPatch = markSavedPatch;
  M.diffBlockSnapshots = diffBlockSnapshots;
  M.applyBlockOps = applyBlockOps;
  M.savePatch = savePatch;

  V.Revision = {
    bump: bump,
    applySnapshot: applySnapshot,
    applyRemote: applyRemote,
    indexOfId: indexOfId,
    remapSelection: remapSelection,
    markSaved: markSaved,
    markSavedPatch: markSavedPatch,
    bindLoadedVersion: bindLoadedVersion,
    diffBlockSnapshots: diffBlockSnapshots,
    applyBlockOps: applyBlockOps,
    savePatch: savePatch
  };
})(typeof window !== "undefined" ? window : globalThis);
