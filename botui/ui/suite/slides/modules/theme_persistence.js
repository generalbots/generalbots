"use strict";
// #4848: previews and pending drafts never constitute a durable write receipt.
(function (window) {
  var M = window.GBSlidesMasters = window.GBSlidesMasters || {};
  var generation = 0;
  var currentDeck = null;
  var snapshot = null;
  var snapshotToken = "accent1", snapshotTheme = null;
  var pending = {};
  function draftKey(deck) { return "slides:theme:pending:v1:" + deck; }
  function remember(deck) {
    try { window.localStorage.setItem(draftKey(deck), JSON.stringify(pending)); } catch (_) { }
  }
  function headers() {
    var h = { "Content-Type": "application/json" };
    var csrf = typeof document !== "undefined" && document.cookie && document.cookie.split("; ").find(function (v) { return v.indexOf("csrf_token=") === 0; });
    if (csrf) h["X-CSRF-Token"] = decodeURIComponent(csrf.slice(11));
    if (window.GBAuth && typeof window.GBAuth.getAuthHeaders === "function") {
      Object.assign(h, window.GBAuth.getAuthHeaders());
    }
    return h;
  }
  function valid(deck, seq) { return currentDeck === deck && M.deckId() === deck && generation === seq; }
  function stale() { throw new Error("stale_theme_response"); }
  async function json(url, options) {
    var response = await window.fetch(url, Object.assign({ credentials: "same-origin", headers: headers() }, options));
    if (!response.ok) throw new Error("theme_http_" + response.status);
    return response.json();
  }
  function adopt(graph, slideOrder) {
    if (!Array.isArray(slideOrder) || slideOrder.length !== Object.keys(graph.slides).length ||
        new Set(slideOrder).size !== slideOrder.length ||
        slideOrder.some(function (id) { return !Object.prototype.hasOwnProperty.call(graph.slides, id); })) {
      throw new Error("invalid_theme_slide_order");
    }
    snapshot = graph;
    var state = M.fresh();
    state.slideOrder = slideOrder.slice();
    state.themes = {};
    state.layouts = [];
    state.slides = {};
    Object.keys(graph.themes).forEach(function (id) {
      var flat = {};
      Object.keys(graph.themes[id]).forEach(function (token) { flat["color." + token] = graph.themes[id][token]; });
      state.themes[id] = { id: id, name: id, followIdentity: false, flat: flat };
    });
    state.master.defaultThemeId = Object.keys(graph.themes).sort()[0];
    Object.keys(graph.layouts).forEach(function (id) {
      var source = graph.layouts[id], overrides = {};
      Object.keys(source.overrides || {}).forEach(function (token) { overrides["color." + token] = source.overrides[token]; });
      state.layouts.push({ id: id, name: id, themeOverrides: overrides, placeholders: {} });
    });
    Object.keys(graph.slides).forEach(function (id) {
      var slide = graph.slides[id], layout = graph.layouts[slide.layout_id];
      var master = layout && graph.masters[layout.master_id], overrides = {};
      Object.keys(slide.overrides || {}).forEach(function (token) { overrides["color." + token] = slide.overrides[token]; });
      state.slides[id] = { themeId: master && master.theme_id, layoutId: slide.layout_id, overrides: overrides, usedTokens: slide.used_tokens };
    });
    M.state = state;
    M.save();
  }
  M.loadThemeSource = async function (token, themeId) {
    var deck = M.deckId(), seq = ++generation;
    if (currentDeck !== deck) M.state = M.load ? M.load() : M.fresh();
    currentDeck = deck;
    snapshot = null;
    pending = {};
    try { pending = JSON.parse(window.localStorage.getItem(draftKey(deck)) || "{}"); } catch (_) { }
    var result = await json("/api/slides/theme/accent?presentation_id=" + encodeURIComponent(deck) + "&token=" + encodeURIComponent(token || "accent1") + (themeId ? "&theme_id=" + encodeURIComponent(themeId) : ""));
    if (!valid(deck, seq)) return stale();
    if (!result.snapshot || !Number.isSafeInteger(result.snapshot.revision)) throw new Error("invalid_theme_snapshot");
    adopt(result.snapshot, result.slide_order);
    snapshotToken = result.token || token || "accent1";
    snapshotTheme = result.theme_id || themeId || Object.keys(result.snapshot.themes).sort()[0];
    return result;
  };
  M.themeSourceReady = function () { return !!snapshot && currentDeck === M.deckId(); };
  M.pendingThemeEdits = function () { return M.clone(pending); };
  M.pendingThemeValue = function (themeId, key) {
    var edit = pending[themeId + ":" + key];
    return edit ? edit.color : undefined;
  };
  M.previewThemeToken = async function (themeId, key, color, clearSlideId) {
    if (!M.themeSourceReady()) throw new Error("theme_snapshot_unavailable");
    var token = key.replace(/^color\./, "");
    if (snapshotToken !== token || snapshotTheme !== themeId) {
      pending[themeId + ":" + key] = { theme_id: themeId, token: token, color: color };
      remember(currentDeck);
      await M.loadThemeSource(token, themeId);
    }
    var deck = currentDeck, seq = ++generation;
    var edit = { revision: snapshot.revision, theme_id: themeId, token: key.replace(/^color\./, ""), color: color };
    if (clearSlideId) edit.clear_slide_override = clearSlideId;
    pending[themeId + ":" + key] = edit;
    remember(deck);
    if (!window.GBSlidesCore) throw new Error("theme_preview_unavailable");
    var preview = await window.GBSlidesCore.preview("theme", { snapshot: snapshot, edit: edit },
      { sessionId: deck, revision: snapshot.revision, sequence: seq });
    if (!valid(deck, seq)) return stale();
    if (!preview || preview.saved !== false || preview.revision !== snapshot.revision || !Array.isArray(preview.affected_slide_ids)) {
      throw new Error("invalid_theme_preview");
    }
    return { edit: edit, preview: preview, deck: deck, sequence: seq };
  };
  M.persistThemeToken = async function (proposal) {
    if (!valid(proposal.deck, proposal.sequence) || !snapshot || snapshot.revision !== proposal.edit.revision) return stale();
    var result = await json("/api/slides/theme/accent", { method: "POST", body: JSON.stringify({
      presentation_id: proposal.deck, edit: proposal.edit, shared_master_ids: proposal.preview.shared_master_ids
    }) });
    if (!valid(proposal.deck, proposal.sequence)) return stale();
    if (!result.success || !result.snapshot || !result.target || !result.target.path || result.fidelity === "not_written") {
      throw new Error("theme_not_persisted");
    }
    delete pending[proposal.edit.theme_id + ":color." + proposal.edit.token];
    remember(proposal.deck);
    adopt(result.snapshot, result.slide_order);
    snapshotToken = result.token || proposal.edit.token;
    snapshotTheme = result.theme_id || proposal.edit.theme_id;
    if (typeof window.applyOpenedDeck === "function" && result.presentation) {
      window.applyOpenedDeck(result.presentation, proposal.deck, { persisted: true, saveTarget: result.target });
    }
    M.emit("theme-persisted", { receipt: result, preview: proposal.preview });
    return result;
  };
})(typeof window !== "undefined" ? window : globalThis);
