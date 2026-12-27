"use strict";

// #3712 — the AI delta adapter used to resolve the deck and the slide text at
// reply time. A generation that started on deck A could therefore append to
// deck B after a deck switch, dropped the computed heading/body, refreshed the
// wrong preview and announced "Generation complete" while the inserts were
// still pending. The operation now binds the target deck once, sends the typed
// heading/body, runs the inserts in order, and only reports success after the
// last durable reply (and never refreshes a deck that is no longer on screen).
(function () {
  var batches = Object.create(null);
  var batchSeq = 0;

  var deltaHelpers = window.GBSlidesDeltaHelpers;
  var t = deltaHelpers.t;
  var toast = deltaHelpers.toast;
  var clean = deltaHelpers.clean;
  var resolveDeck = deltaHelpers.resolveDeck;
  var stillOnDeck = deltaHelpers.stillOnDeck;
  var positionOf = deltaHelpers.positionOf;
  var request = deltaHelpers.request;

  function createContext(payload) {
    batchSeq += 1;
    var data = payload || {};
    return {
      deckId: resolveDeck(data),
      batchId: clean(data.batch_id || data.id) ||
        ("delta-" + Date.now().toString(36) + "-" + batchSeq),
      chain: Promise.resolve(),
      seq: 0,
      slidesTotal: 0,
      slidesSaved: 0,
      failedItems: [],
      lastError: null,
      refreshed: false,
      lastPosition: undefined,
      cancelled: false,
      // #3712 - the deck revision the last acknowledged insert returned. Each
      // following insert of the same generation is frozen against it, so the
      // service can refuse a write that belongs to an older deck snapshot.
      revision: null,
      staleRevision: false,
      halted: false,
      finalize: false
    };
  }

  function operationId(ctx, kind) {
    ctx.seq += 1;
    return ctx.batchId + ":" + kind + ":" + ctx.seq;
  }

  function noteFailure(ctx, item, error) {
    ctx.failedItems.push(item);
    ctx.lastError = error;
    // #3712 - a stale revision means another writer owns the deck. Stop the
    // rest of the queue and report once, instead of appending 99 more slides
    // to a snapshot that is no longer current.
    if (error && error.code === "stale_revision") {
      ctx.staleRevision = true;
      // `halted`, not `cancelled`: the batch still has to report the refusal
      // once, while no further insert may leave for the stale snapshot.
      ctx.halted = true;
    } else if (error && error.code === "cancelled") {
      // The user cancelled saving the local deck: stop the batch instead of
      // opening the destination prompt once per queued slide.
      ctx.halted = true;
    }
    if (window.console && window.console.error) {
      window.console.error("[gb-slides] Delta insert failed:", error);
    }
  }

  function refresh(ctx) {
    if (ctx.refreshed || !stillOnDeck(ctx.deckId)) return;
    ctx.refreshed = true;
    if (typeof window.refreshSlideView === "function") {
      window.refreshSlideView(ctx.lastPosition);
    }
  }

  function commitSlide(ctx, item) {
    var body = {
      presentation_id: ctx.deckId,
      layout: item.layout || "two_column",
      batch_id: ctx.batchId,
      operation_id: item.operationId
    };
    if (ctx.revision !== null && ctx.revision !== undefined) {
      body.revision = ctx.revision;
    }
    if (item.position !== null && item.position !== undefined) body.position = item.position;
    if (item.title) body.title = item.title;
    if (item.body) body.body = item.body;
    return request("/api/slides/slide/add", body).then(function (saved) {
      ctx.slidesSaved += 1;
      if (saved && typeof saved.revision === "number") {
        ctx.revision = saved.revision;
      }
      if (item.position !== null && item.position !== undefined) {
        ctx.lastPosition = item.position;
        if (stillOnDeck(ctx.deckId) && window.SlidesAnchors) {
          // #3210 — an element anchor above the insert moves with the slide.
          window.SlidesAnchors.shift("insertSpace", item.position);
        }
      }
      return saved;
    });
  }

  function commitTitle(ctx, item) {
    return request("/api/slides/rename", {
      presentation_id: ctx.deckId,
      title: item.title,
      batch_id: ctx.batchId,
      operation_id: item.operationId
    }).then(function (saved) {
      if (stillOnDeck(ctx.deckId)) {
        var input = document.getElementById("deck-title") ||
          document.querySelector("#presentation-title, .presentation-title, [data-presentation-title]");
        if (input) {
          if ("value" in input) input.value = item.title;
          else input.textContent = item.title;
        }
        // #3270 — renaming rewrites the .gbslides.pptx sibling; keep the
        // fidelity report attached to the deck that is still on screen.
        if (window.GBOfficeSaveNotice) {
          window.GBOfficeSaveNotice.show(saved, { app: "slides", dedupe: true });
        }
      }
      return saved;
    });
  }

  function commit(ctx, item) {
    if (!item) return Promise.resolve(null);
    if (!item.operationId) {
      item.operationId = operationId(ctx, item.kind === "title" ? "rename" : "insert");
      if (item.kind !== "title") ctx.slidesTotal += 1;
    }
    if (item.kind === "title") return commitTitle(ctx, item);
    return commitSlide(ctx, item);
  }

  function enqueue(ctx, item) {
    ctx.chain = ctx.chain.then(function () {
      if (ctx.cancelled || ctx.halted) return null;
      return commit(ctx, item).catch(function (error) {
        noteFailure(ctx, item, error);
      });
    });
    return ctx.chain;
  }

  function itemFromOp(op) {
    return {
      kind: "slide",
      layout: (op && op.layout) || "two_column",
      position: positionOf(op),
      title: clean(op && op.title),
      body: clean(op && op.body)
    };
  }

  function firstLine(text) {
    return String(text == null ? "" : text).split("\n")[0].slice(0, 80);
  }

  function slideItem(entry) {
    if (entry && typeof entry === "object" && !Array.isArray(entry)) {
      var body = clean(entry.body !== undefined ? entry.body : entry.text);
      var title = clean(entry.title !== undefined ? entry.title
        : (entry.heading !== undefined ? entry.heading : firstLine(body)));
      return {
        kind: "slide",
        layout: entry.layout || "title_content",
        position: positionOf(entry),
        title: title,
        body: body
      };
    }
    var text = clean(entry);
    return {
      kind: "slide",
      layout: "title_content",
      position: null,
      title: firstLine(text),
      body: text
    };
  }

  function splitSlides(value) {
    if (Array.isArray(value)) return value;
    var text = String(value == null ? "" : value);
    var parts = text.split(/\n{2,}/).filter(function (part) { return part.trim(); });
    return parts.length ? parts : [text];
  }

  // Inserts run in the order the generator listed them. They are sequential on
  // purpose: a position is relative to the deck after the previous insert, and
  // a burst of parallel writes could reorder the generated slides.
  function fillSlides(ctx, value) {
    var items = splitSlides(value).map(slideItem);
    items.forEach(function (item) {
      enqueue(ctx, item);
    });
    return ctx.chain;
  }

  function fillTitle(ctx, value) {
    return enqueue(ctx, { kind: "title", title: clean(value) });
  }

  function failureMessage(ctx) {
    var reason = ctx.lastError && ctx.lastError.message ? ctx.lastError.message : "";
    var failed = ctx.failedItems.length;
    var label = failed === 1 ? "1 change" : (failed + " changes");
    if (!reason) reason = label;
    else if (ctx.slidesTotal > 1 || failed > 1) reason = label + " — " + reason;
    return t("slides-insert-status-failed", "Insert failed: {error}", { error: reason });
  }

  function finalize(ctx) {
    refresh(ctx);
    if (ctx.failedItems.length) {
      toast(failureMessage(ctx), "error");
    } else if (ctx.finalize) {
      toast(t("slides-deck-generated", "Generated {count} slides.", {
        count: ctx.slidesSaved
      }), "success");
    }
  }

  function retry(batchId) {
    var ctx = batches[batchId];
    if (!ctx || ctx.cancelled || !ctx.failedItems.length) return Promise.resolve(ctx);
    var items = ctx.failedItems.slice();
    ctx.failedItems = [];
    ctx.lastError = null;
    // A recovery commits slides after the first finalize already refreshed the
    // partial deck, so let the retry's finalize repaint once more.
    ctx.refreshed = false;
    var chain = Promise.resolve();
    items.forEach(function (item) {
      chain = chain.then(function () {
        if (ctx.cancelled) return null;
        return commit(ctx, item).catch(function (error) {
          noteFailure(ctx, item, error);
        });
      });
    });
    return chain.then(function () {
      if (!ctx.cancelled) finalize(ctx);
      return ctx;
    });
  }

  function apply(payload) {
    var explicitTarget = payload && payload.file;
    var ctx = createContext(payload);
    batches[ctx.batchId] = ctx;
    if (!explicitTarget || !ctx.deckId) {
      // A generated batch must name its deck. Falling back to whichever deck
      // happens to be open would write an unbound result into the wrong file.
      toast(t("slides-deck-error", "The deck could not be generated."), "error");
      return Promise.resolve(ctx);
    }
    var ops = payload && Array.isArray(payload.ops) ? payload.ops : [];
    ops.forEach(function (op) {
      if (!op) return;
      if (op.op === "add_slide") {
        enqueue(ctx, itemFromOp(op));
      } else if (op.op === "finalize") {
        ctx.finalize = true;
      } else if (op.op === "fill") {
        var field = String(op.field || "").toLowerCase();
        if (field.indexOf("title") >= 0) {
          fillTitle(ctx, op.value);
        } else if (field.indexOf("body") >= 0 || field.indexOf("slide") >= 0) {
          fillSlides(ctx, op.value);
        }
      }
    });
    // The completion notice is always last: every queued insert (and its
    // committed reply) has to settle first.
    ctx.chain = ctx.chain.then(function () {
      if (!ctx.cancelled) finalize(ctx);
    });
    return ctx.chain.then(function () { return ctx; });
  }

  function cancel(batchId) {
    var ctx = batches[batchId];
    if (!ctx) return null;
    ctx.cancelled = true;
    return ctx;
  }

  function addSlide(op, payload) {
    var ctx = createContext(payload);
    batches[ctx.batchId] = ctx;
    if (!ctx.deckId) {
      toast(t("slides-deck-error", "The deck could not be generated."), "error");
      return Promise.resolve(ctx);
    }
    var item = itemFromOp(op);
    return commit(ctx, item).then(function () {
      refresh(ctx);
      return ctx;
    }, function (error) {
      noteFailure(ctx, item, error);
      toast(failureMessage(ctx), "error");
      return ctx;
    });
  }

  window.SlidesEditor = window.SlidesEditor || {};
  window.SlidesEditor.addSlide = addSlide;
  window.addSlide = addSlide;
  window.GBSlidesDelta = {
    apply: apply,
    addSlide: addSlide,
    retry: retry,
    cancel: cancel,
    batches: batches
  };

  (function () {
    function registerWhenReady(attempt) {
      if (window.GBDocDelta && typeof window.GBDocDelta.register === "function") {
        window.GBDocDelta.register("slides", apply);
        return;
      }
      if ((attempt || 0) >= 20) return;
      setTimeout(function () { registerWhenReady((attempt || 0) + 1); }, 250);
    }

    registerWhenReady(0);
    if (!window.GBDocDelta) {
      document.addEventListener("gb-doc-delta", function (e) {
        apply((e && e.detail) || {});
      });
    }
  })();
})();
