/* #4062 — inspection summary, report projection and local draft storage.
 *
 * Loaded after 26_vision_inspection.js; extends the same GBVisionInspection
 * namespace. The projection keeps human observations apart from analysis
 * suggestions and never adds a liability, cost or decision field.
 */
(function (global) {
  "use strict";

  var api = global.GBVisionInspection;
  if (!api) return;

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

  function iso() { return new Date().toISOString(); }

  function analysisOf(draft) {
    var analysis = draft && draft.analysis ? draft.analysis : {};
    return {
      available: analysis.available === true,
      status: String(analysis.status || (analysis.available === true ? "completed" : "unavailable")),
      engine: String(analysis.engine || "none"),
      manual: analysis.available !== true
    };
  }

  function sourceOf(draft, sourceId) {
    return (draft.sources || []).filter(function (source) {
      return String(source.id) === String(sourceId);
    })[0] || null;
  }

  function roleLabel(role) {
    if (role === "front") return t("vision-inspect-role-front", "Front view");
    if (role === "side") return t("vision-inspect-role-side", "Side view");
    return t("vision-inspect-role-other", "Other view");
  }

  function numberedMarks(draft) {
    var list = [];
    (draft.sources || []).forEach(function (source) {
      (draft.marks || []).forEach(function (mark) {
        if (String(mark.source_id) !== String(source.id)) return;
        list.push({ number: list.length + 1, mark: mark, source: source });
      });
    });
    return list;
  }

  function summary(draft) {
    var sources = draft.sources || [];
    var pendingList = api.pending(draft);
    var confirmedList = api.confirmed(draft);
    var reviewedViews = sources.filter(function (source) {
      return source.review === api.SOURCE_REVIEW.reviewed;
    }).length;
    return {
      id: draft.id,
      reference: draft.reference || draft.id,
      observations: (draft.observations || []).length,
      pending: pendingList.length,
      confirmed: confirmedList.length,
      views: sources.length,
      viewsReviewed: reviewedViews,
      complete: sources.length > 0 && reviewedViews === sources.length && pendingList.length === 0,
      analysis: analysisOf(draft)
    };
  }

  function calloutText(mark, source) {
    var label = mark.label || t("vision-inspect-observation", "Observation");
    var rect = mark.rect || { x: 0, y: 0, width: 0, height: 0 };
    return t("vision-inspect-callout", "Mark {number}: {text}", {
      number: mark.number == null ? "" : mark.number,
      text: label
    }) + " · " + (source ? roleLabel(source.role) : "") + " · " +
      Math.round(rect.x * 100) + "% / " + Math.round(rect.y * 100) + "% · " +
      Math.round(rect.width * 100) + "% × " + Math.round(rect.height * 100) + "%";
  }

  function observationView(draft, entry) {
    var source = sourceOf(draft, entry.source_id);
    var number = null;
    if (entry.mark_id) {
      numberedMarks(draft).forEach(function (item) {
        if (item.mark.id === entry.mark_id) number = item.number;
      });
    }
    return {
      id: entry.id,
      text: entry.text,
      author: entry.author,
      review: entry.review,
      origin: entry.origin,
      mark_id: entry.mark_id,
      mark_number: number,
      view_id: source ? source.id : null,
      view: source ? roleLabel(source.role) : "",
      view_name: source ? source.name : ""
    };
  }

  function toReport(draft) {
    var state = summary(draft);
    var marks = numberedMarks(draft).map(function (item) {
      return {
        id: item.mark.id,
        number: item.number,
        source_id: item.mark.source_id,
        rect: item.mark.rect,
        label: item.mark.label,
        origin: item.mark.origin,
        state: item.mark.state
      };
    });
    var views = (draft.sources || []).map(function (source) {
      return {
        id: source.id,
        name: source.name,
        role: source.role,
        role_label: roleLabel(source.role),
        original: source.data_url,
        rotation: source.rotation,
        review: source.review,
        marks: marks.filter(function (mark) {
          return String(mark.source_id) === String(source.id);
        })
      };
    });
    return {
      id: draft.id,
      reference: state.reference,
      generated_at: iso(),
      complete: state.complete,
      summary: state,
      analysis: state.analysis,
      views: views,
      marks: marks,
      reviewed: api.confirmed(draft).map(function (entry) { return observationView(draft, entry); }),
      pending: api.pending(draft).map(function (entry) { return observationView(draft, entry); })
    };
  }

  function persistable(draft) {
    return {
      version: api.VERSION,
      id: draft.id,
      reference: draft.reference,
      title: draft.title,
      created_at: draft.created_at,
      updated_at: draft.updated_at,
      sources: draft.sources,
      marks: draft.marks,
      observations: draft.observations,
      sequence: draft.sequence,
      analysis: draft.analysis
    };
  }

  function readIndex(storage) {
    try {
      var list = JSON.parse(storage.getItem("gb-vision-inspection:index") || "[]");
      return Array.isArray(list) ? list : [];
    } catch (error) {
      return [];
    }
  }

  function writeIndex(storage, draft) {
    var list = readIndex(storage).filter(function (item) {
      return String(item.id) !== String(draft.id);
    });
    list.unshift({ id: draft.id, reference: draft.reference || draft.id, updated_at: draft.updated_at });
    storage.setItem("gb-vision-inspection:index", JSON.stringify(list.slice(0, 20)));
  }

  function saveDraft(storage, draft) {
    if (!storage || typeof storage.setItem !== "function" || !draft) {
      return { ok: false, reason: "storage" };
    }
    try {
      storage.setItem(api.STORAGE_PREFIX + draft.id, JSON.stringify(persistable(draft)));
      writeIndex(storage, draft);
      return { ok: true };
    } catch (error) {
      return { ok: false, reason: "quota" };
    }
  }

  function loadDraft(storage, id) {
    if (!storage || typeof storage.getItem !== "function" || !id) return null;
    try {
      var draft = JSON.parse(storage.getItem(api.STORAGE_PREFIX + id) || "null");
      if (!draft || draft.version !== api.VERSION || !Array.isArray(draft.sources)) return null;
      draft.history = [];
      draft.future = [];
      draft.marks = Array.isArray(draft.marks) ? draft.marks : [];
      draft.observations = Array.isArray(draft.observations) ? draft.observations : [];
      draft.sequence = draft.sequence || {
        source: draft.sources.length,
        mark: draft.marks.length,
        observation: draft.observations.length
      };
      return draft;
    } catch (error) {
      return null;
    }
  }

  function listDrafts(storage) {
    return readIndex(storage).sort(function (left, right) {
      return String(right.updated_at).localeCompare(String(left.updated_at));
    });
  }

  function latestDraft(storage) {
    return listDrafts(storage)[0] || null;
  }

  api.summary = summary;
  api.roleLabel = roleLabel;
  api.calloutText = calloutText;
  api.numberedMarks = numberedMarks;
  api.toReport = toReport;
  api.saveDraft = saveDraft;
  api.loadDraft = loadDraft;
  api.listDrafts = listDrafts;
  api.latestDraft = latestDraft;
})(typeof window !== "undefined" ? window : globalThis);
