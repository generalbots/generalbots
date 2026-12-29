"use strict";
/*
 * #4851 — shared named-section model: strict validation, the worker/native
 * membership planner, late-response cancellation and server persistence.
 * The planner never writes: only the explicit /api/slides/save call persists.
 */
(function (window) {
  var requestSeq = 0;
  var pending = {};
  var saveChains = {};
  var lastError = null;

  function cloneList(list) {
    return (list || []).map(function (section) {
      return {
        id: String(section.id || ""),
        name: String(section.name || ""),
        start: Number(section.start) || 0,
        startKey: String(section.startKey || section.start_key || ""),
        slideIds: (section.slideIds || section.slide_ids || section.slides || []).slice()
      };
    });
  }

  function attr(node, name) {
    return node && typeof node.getAttribute === "function" ? node.getAttribute(name) : null;
  }

  function slideKeys(O) {
    var slides = (O && typeof O.slides === "function" ? O.slides() : [])
      .slice()
      .sort(function (left, right) { return left.index - right.index; });
    return slides.map(function (slide, position) {
      var thumb = slide.thumb;
      var key = attr(thumb, "data-thumb-key") || attr(thumb, "data-slide-key");
      if (key) return String(key);
      var index = isFinite(slide.index) ? slide.index : position;
      return typeof O.slideKeyAt === "function" ? String(O.slideKeyAt(index)) : "s:" + index;
    });
  }

  function revisionOf(value) {
    if (value === null || value === undefined || value === "") return null;
    if (typeof value === "number" && isFinite(value) && value >= 0) return Math.floor(value);
    if (typeof value === "string") {
      if (/^\d+$/.test(value.trim())) return Math.floor(Number(value.trim()));
      var millis = Date.parse(value);
      if (isFinite(millis) && millis >= 0) return Math.floor(millis);
    }
    return null;
  }

  function currentRevision() {
    try {
      if (typeof window.gbSlidesDeckMeta === "function") {
        var meta = window.gbSlidesDeckMeta() || {};
        var fromMeta = revisionOf(meta.revision);
        if (fromMeta !== null) return fromMeta;
      }
      var deck = window.__SLIDES_PRESENTATION__ || window.__SLIDES_CURRENT_DECK__;
      if (deck) {
        var direct = revisionOf(deck.model_revision);
        if (direct !== null) return direct;
        return revisionOf(deck.updated_at);
      }
    } catch (error) { /* optional metadata */ }
    return null;
  }

  function headers() {
    var out = { "Content-Type": "application/json" };
    try {
      if (window.GBShared && window.GBShared.auth && typeof window.GBShared.auth.headers === "function") {
        out = window.GBShared.auth.headers(out) || out;
      } else if (window.GBSidebarConvos && typeof window.GBSidebarConvos.authHeaders === "function") {
        out = Object.assign(out, window.GBSidebarConvos.authHeaders());
      }
    } catch (error) { /* cookie fallback */ }
    if (!out["X-CSRF-Token"] && !out["x-csrf-token"]) {
      try {
        var cookie = String((window.document && window.document.cookie) ||
          (typeof document !== "undefined" ? document.cookie : "") || "");
        var match = cookie.match(/(?:^|;\s*)csrf_token=([^;]+)/);
        if (match) out["X-CSRF-Token"] = decodeURIComponent(match[1]);
      } catch (error) { /* no cookie access */ }
    }
    return out;
  }

  function normalize(raw, deckId, keys, O) {
    if (!Array.isArray(raw)) throw new Error("invalid-section-list");
    var allowed = {};
    (keys || []).forEach(function (key) { allowed[String(key)] = true; });
    var indexOfKey = function (key) {
      var found = (keys || []).indexOf(String(key));
      if (found >= 0) return found;
      if (O && typeof O.slideIndexForKey === "function") return O.slideIndexForKey(String(key));
      return -1;
    };
    var count = (keys || []).length;
    var max = Math.max(0, count - 1);
    var seen = {};
    var seenSlides = {};
    var entries = [];
    raw.forEach(function (item, position) {
      if (!item || typeof item !== "object") throw new Error("invalid-section");
      var id = String(item.id || "").trim();
      if (!id) throw new Error("invalid-section-id");
      if (seen[id]) throw new Error("duplicate-section-id");
      seen[id] = true;
      var name = String(item.name === null || item.name === undefined ? "" : item.name).trim();
      if (!name) throw new Error("empty-section-name");
      var slideIds = Array.isArray(item.slide_ids) ? item.slide_ids
        : (Array.isArray(item.slideIds) ? item.slideIds : (Array.isArray(item.slides) ? item.slides : []));
      slideIds.forEach(function (rawSlide) {
        var slide = String(rawSlide || "");
        if (!slide || indexOfKey(slide) < 0) throw new Error("unknown-slide-id");
        if (seenSlides[slide]) throw new Error("duplicate-slide-id");
        seenSlides[slide] = true;
      });
      var key = String(item.startKey || item.start_key || "").trim();
      var start = -1;
      if (slideIds.length) {
        var first = String(slideIds[0] || "");
        start = indexOfKey(first);
        if (start < 0) throw new Error("unknown-slide-id");
        key = first;
      } else if (key) {
        start = indexOfKey(key);
        if (start < 0) throw new Error("unknown-slide-id");
      } else {
        start = typeof item.start === "number" ? Math.floor(item.start) : parseInt(item.start, 10);
        if (!isFinite(start) || start < 0 || start > max) {
          if (!count && position === 0) start = 0;
          else throw new Error("unknown-slide-id");
        }
      }
      if (start > max && count) throw new Error("unknown-slide-id");
      entries.push({ id: id, name: name, start: start, startKey: key || (keys && keys[start]) || ("s:" + start) });
    });
    entries.sort(function (a, b) {
      return (a.start - b.start) || a.id.localeCompare(b.id);
    });
    var used = {};
    entries.forEach(function (entry) {
      if (used[entry.start]) throw new Error("duplicate-slide-id");
      used[entry.start] = true;
    });
    if (!entries.length) {
      return [{
        id: "default",
        name: O && typeof O.t === "function" ? O.t("slides-outline-section-default", "Default section") : "Default section",
        start: 0,
        startKey: (keys && keys[0]) || "s:0",
        slideIds: (keys || []).slice(0, count)
      }];
    }
    if (entries[0].start > 0) {
      entries.unshift({
        id: "default",
        name: O && typeof O.t === "function" ? O.t("slides-outline-section-default", "Default section") : "Default section",
        start: 0,
        startKey: (keys && keys[0]) || "s:0"
      });
    }
    return entries.map(function (entry, position) {
      var end = position + 1 < entries.length ? entries[position + 1].start : count;
      var ids = (keys || []).slice(entry.start, Math.max(entry.start + 1, end));
      return {
        id: entry.id,
        name: entry.name,
        start: entry.start,
        startKey: (keys && keys[entry.start]) || entry.startKey,
        slideIds: ids
      };
    });
  }

  function groupsFromList(list, keys) {
    var ordered = cloneList(list).sort(function (a, b) { return a.start - b.start; });
    return ordered.map(function (section, position) {
      var end = position + 1 < ordered.length ? ordered[position + 1].start : keys.length;
      return {
        id: section.id,
        name: section.name,
        slide_ids: keys.slice(section.start, Math.max(section.start, end))
      };
    });
  }

  function fallbackPlan(input) {
    var F = window.GBSlidesSectionsFallback;
    if (!F || typeof F.plan !== "function") throw new Error("planner-unavailable");
    return F.plan(input);
  }

  function signature(keys) {
    return keys.join("\u001f");
  }

  function plannerInput(list, keys, edit) {
    return {
      order: keys.slice(),
      sections: groupsFromList(list, keys),
      edit: edit
    };
  }

  function plan(O, edit, list, keys) {
    var deckId = O.deckId();
    var orderKeys = keys || slideKeys(O);
    var input = plannerInput(list, orderKeys, edit);
    var sig = signature(orderKeys);
    pending[deckId] = { signature: sig };
    var core = window.GBSlidesCore;
    var validateCurrent = function () {
      var current = pending[deckId];
      if (!current || current.signature !== sig || signature(slideKeys(O)) !== sig) {
        throw new Error("stale-response");
      }
      return current;
    };
    if (!core || typeof core.preview !== "function") {
      return Promise.resolve().then(function () {
        var result = fallbackPlan(input);
        validateCurrent();
        return result;
      });
    }
    var context = {
      sessionId: String(deckId || "slides").slice(0, 128) || "slides",
      revision: currentRevision() === null ? 0 : currentRevision(),
      sequence: ++requestSeq
    };
    return Promise.resolve().then(function () {
      return core.preview("plan_section_membership", input, context);
    }).then(function (result) {
      validateCurrent();
      return result;
    }, function (error) {
      var code = error && error.message ? error.message : "";
      if (/stale-response|cancelled/.test(code)) throw error;
      validateCurrent();
      return fallbackPlan(input);
    });
  }

  function persist(list, deckId) {
    if (typeof window.fetch !== "function" || !deckId || deckId === "current" || deckId === "new") {
      return Promise.resolve(null);
    }
    var meta = typeof window.gbSlidesDeckMeta === "function" ? (window.gbSlidesDeckMeta() || {}) : {};
    if (meta.persisted === false) return Promise.resolve(null);
    var payload = {
      id: deckId,
      sections: cloneList(list).map(function (section) {
        return {
          id: section.id,
          name: section.name,
          start: section.start,
          start_key: section.startKey,
          slide_ids: section.slideIds
        };
      })
    };
    var revision = revisionOf(meta.revision);
    if (revision !== null) payload.revision = revision;
    return window.fetch("/api/slides/save", {
      method: "POST",
      credentials: "same-origin",
      headers: headers(),
      body: JSON.stringify(payload)
    }).then(function (response) {
      return response.json().catch(function () { return null; }).then(function (body) {
        if (!response.ok || !body || body.success === false) {
          var error = new Error((body && (body.code || body.error)) || ("HTTP " + response.status));
          error.status = response.status;
          error.code = body && body.code;
          error.body = body;
          throw error;
        }
        var deck = window.__SLIDES_PRESENTATION__ || window.__SLIDES_CURRENT_DECK__;
        if (deck && deck.id === deckId) {
          deck.sections = cloneList(list).map(function (section) {
            return {
              id: section.id, name: section.name, start: section.start,
              start_key: section.startKey, slide_ids: section.slideIds
            };
          });
        }
        if (window.GBSlidesClose && typeof window.GBSlidesClose.rememberRevision === "function") {
          try { window.GBSlidesClose.rememberRevision(body); } catch (error) { /* optional */ }
        }
        lastError = null;
        return body;
      });
    }).catch(function (error) {
      lastError = error;
      throw error;
    });
  }

  function save(list, deckId) {
    var id = deckId || "current";
    var previous = saveChains[id] || Promise.resolve();
    var run = previous.catch(function () { return null; }).then(function () {
      return persist(list, id);
    });
    saveChains[id] = run;
    return run;
  }

  function invalidate(deckId) {
    if (deckId) pending[deckId] = null;
    else pending = {};
  }

  window.GBSlidesSectionsModel = {
    normalize: normalize,
    cloneList: cloneList,
    slideKeys: slideKeys,
    groupsFromList: groupsFromList,
    plannerInput: plannerInput,
    fallbackPlan: fallbackPlan,
    plan: plan,
    persist: persist,
    save: save,
    invalidate: invalidate,
    currentRevision: currentRevision,
    lastError: function () { return lastError; }
  };
})(window);
